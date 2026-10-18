//! Replicating objects (linear, radial, mirror) with the affine transform they use.

use super::*;
use crate::groups::ObjectRef;
use crate::loads::{Distribution, LoadAreaLoad};
use crate::model::{AxesReference, AxesTarget};

/// `p' = origin + M (p - origin) + t`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Xform {
    m: M3,
    origin: V3,
    t: V3,
    /// `true` for improper transforms (mirror).
    reflects: bool,
    /// Scale of positions along Z about `origin` (1 except when copying a
    /// storey to one of another height). Vectors (loads, offsets, axes) are
    /// not scaled.
    stretch: f64,
}

impl Xform {
    pub(super) fn translate(t: V3) -> Self {
        Self { m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], origin: [0.0; 3], t, reflects: false, stretch: 1.0 }
    }

    pub(super) fn rotate(origin: V3, axis: Axis, angle_deg: f64) -> Self {
        let (s, c) = angle_deg.to_radians().sin_cos();
        let m = match axis {
            Axis::Z => [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]],
            Axis::X => [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]],
            Axis::Y => [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]],
        };
        Self { m, origin, t: [0.0; 3], reflects: false, stretch: 1.0 }
    }

    pub(super) fn mirror(plane: MirrorPlane) -> Self {
        let n = unit(plane.normal);
        let mut m = [[0.0; 3]; 3];
        for (r, row) in m.iter_mut().enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                *v = if r == c { 1.0 } else { 0.0 } - 2.0 * n[r] * n[c];
            }
        }
        Self { m, origin: plane.point, t: [0.0; 3], reflects: true, stretch: 1.0 }
    }

    /// Maps the storey from `from` (bottom, top) onto `to` (bottom, top):
    /// positions are moved and stretched along Z, everything else is kept.
    pub(super) fn storey(from: (f64, f64), to: (f64, f64)) -> Self {
        let ratio = (to.1 - to.0) / (from.1 - from.0);
        Self { stretch: ratio, origin: [0.0, 0.0, from.0], ..Self::translate([0.0, 0.0, to.0 - from.0]) }
    }

    pub(super) fn vector(&self, v: V3) -> V3 {
        [dot(self.m[0], v), dot(self.m[1], v), dot(self.m[2], v)]
    }

    pub(super) fn point(&self, p: V3) -> V3 {
        let mut d = sub(p, self.origin);
        d[2] *= self.stretch;
        add(add(self.origin, self.vector(d)), self.t)
    }

    /// The transform's linear part seen in a user system with axes `a`
    /// (rows): directions and joint load components given along the
    /// system's axes map with A·M·Aᵀ (positions are not used).
    pub(super) fn in_system(&self, a: Option<&crate::model::Axes3>) -> Self {
        let Some(a) = a else { return *self };
        let am: M3 = std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| a[r][k] * self.m[k][c]).sum()));
        let m: M3 = std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| am[r][k] * a[c][k]).sum()));
        Self { m, ..*self }
    }

    pub(super) fn is_translation(&self) -> bool {
        !self.reflects && self.m == Xform::translate([0.0; 3]).m
    }

    /// Components that a load of unit magnitude in `dir` has after the transform.
    /// `flip_local3` negates `Local3` (frames under reflection).
    pub(super) fn direction(&self, dir: LoadDirection, flip_local3: bool) -> Vec<(LoadDirection, f64)> {
        let col = |k: usize| [self.m[0][k], self.m[1][k], self.m[2][k]];
        let comps = |k: usize| -> Vec<(LoadDirection, f64)> {
            let c = col(k);
            [LoadDirection::GlobalX, LoadDirection::GlobalY, LoadDirection::GlobalZ]
                .into_iter()
                .zip(c)
                .filter(|(_, s)| s.abs() > 1e-12)
                .collect()
        };
        match dir {
            LoadDirection::GlobalX => comps(0),
            LoadDirection::GlobalY => comps(1),
            LoadDirection::GlobalZ => comps(2),
            LoadDirection::Local3 if flip_local3 && self.reflects => vec![(dir, -1.0)],
            other => vec![(other, 1.0)],
        }
    }

    pub(super) fn joint_values(&self, v: [f64; 6]) -> [f64; 6] {
        let f = self.vector([v[0], v[1], v[2]]);
        // Moments are pseudovectors: they pick up the determinant.
        let s = if self.reflects { -1.0 } else { 1.0 };
        let m = scale(self.vector([v[3], v[4], v[5]]), s);
        [f[0], f[1], f[2], m[0], m[1], m[2]]
    }
}

pub(super) fn xform_frame_kind(kind: &FrameLoadKind, xf: &Xform) -> Vec<FrameLoadKind> {
    match kind {
        FrameLoadKind::Distributed { direction, start, end, value_start, value_end } => xf
            .direction(*direction, true)
            .into_iter()
            .map(|(d, s)| FrameLoadKind::Distributed {
                direction: d,
                start: *start,
                end: *end,
                value_start: value_start * s,
                value_end: value_end * s,
            })
            .collect(),
        FrameLoadKind::Point { direction, at, value } => xf
            .direction(*direction, true)
            .into_iter()
            .map(|(d, s)| FrameLoadKind::Point { direction: d, at: *at, value: value * s })
            .collect(),
        FrameLoadKind::Temperature { delta } => vec![FrameLoadKind::Temperature { delta: *delta }],
        // Moments are pseudovectors: a reflection negates them on top of
        // the direction mapping (which already flips the frame's local 3).
        FrameLoadKind::PointMoment { direction, at, value } => {
            let s = if xf.reflects { -1.0 } else { 1.0 };
            xf.direction(*direction, true).into_iter().map(|(d, c)| FrameLoadKind::PointMoment { direction: d, at: *at, value: value * c * s }).collect()
        }
        // Mirrored frames have local 3 reversed: the + and − faces swap.
        FrameLoadKind::TemperatureGradient { direction, delta } => xf
            .direction(*direction, true)
            .into_iter()
            .map(|(d, s)| FrameLoadKind::TemperatureGradient { direction: d, delta: delta * s })
            .collect(),
        // Curvature about 2 bends in the 1-3 plane: it changes sign with local 3.
        FrameLoadKind::Strain { strain, value } => {
            let across = match strain {
                FrameStrain::Curvature2 => Some(LoadDirection::Local3),
                FrameStrain::Curvature3 => Some(LoadDirection::Local2),
                _ => None,
            };
            let s = across.and_then(|d| xf.direction(d, true).first().map(|x| x.1)).unwrap_or(1.0);
            vec![FrameLoadKind::Strain { strain: *strain, value: value * s }]
        }
    }
}

/// `axes`: the load's user system (directions map in it; the points and
/// levels of linear and hydrostatic loads are global and map with `xf`).
pub(super) fn xform_area_kind(kind: &AreaLoadKind, xf: &Xform, axes: Option<&crate::model::Axes3>) -> Vec<AreaLoadKind> {
    let dx = xf.in_system(axes);
    match kind {
        // Mirrored areas have their joint order reversed, so Local3 needs no flip.
        AreaLoadKind::Uniform { direction, value } => dx
            .direction(*direction, false)
            .into_iter()
            .map(|(d, s)| AreaLoadKind::Uniform { direction: d, value: value * s })
            .collect(),
        AreaLoadKind::Temperature { delta } => vec![AreaLoadKind::Temperature { delta: *delta }],
        // Thickness gradients and strains are in the copy's own local axes
        // (the reversed joint order of a mirrored area keeps its +3 face).
        AreaLoadKind::TemperatureGradient { .. } | AreaLoadKind::Strain { .. } => vec![kind.clone()],
        AreaLoadKind::Linear { direction, points, values } => dx
            .direction(*direction, false)
            .into_iter()
            .map(|(d, s)| AreaLoadKind::Linear { direction: d, points: points.map(|p| xf.point(p)), values: values.map(|v| v * s) })
            .collect(),
        // The free surface moves with the copy (exact for copies that keep Z vertical).
        AreaLoadKind::Hydrostatic { direction, level, unit_weight } => {
            let level = xf.point([0.0, 0.0, *level])[2];
            dx.direction(*direction, false)
                .into_iter()
                .map(|(d, s)| AreaLoadKind::Hydrostatic { direction: d, level, unit_weight: unit_weight * s })
                .collect()
        }
        // The profile's heights move with the copy (kept from the top down).
        AreaLoadKind::ZProfile { direction, points } => {
            let mut moved: Vec<[f64; 2]> = points.iter().map(|p| [xf.point([0.0, 0.0, p[0]])[2], p[1]]).collect();
            if moved.len() > 1 && moved[0][0] < moved[moved.len() - 1][0] {
                moved.reverse();
            }
            xf.direction(*direction, false)
                .into_iter()
                .map(|(d, s)| AreaLoadKind::ZProfile { direction: d, points: moved.iter().map(|p| [p[0], p[1] * s]).collect() })
                .collect()
        }
    }
}

/// The axes of a load area's plane as the distribution uses them
/// (`keystone_loads::area_to_frame::geometry::PlaneFrame`): the upward
/// (Newell) normal, local 1 = global X projected on the plane (global Y
/// when X is nearly normal to it), local 2 = normal × local 1.
fn load_area_axes(pts: &[V3]) -> Option<(V3, V3, V3)> {
    let mut s = [0.0; 3];
    for (k, a) in pts.iter().enumerate() {
        let b = pts[(k + 1) % pts.len()];
        s[0] += (a[1] - b[1]) * (a[2] + b[2]);
        s[1] += (a[2] - b[2]) * (a[0] + b[0]);
        s[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    if !(norm(s) > 0.0) {
        return None;
    }
    let mut n = unit(s);
    if n[2] < -1e-9 {
        n = scale(n, -1.0);
    }
    let project = |a: V3| sub(a, scale(n, dot(a, n)));
    let x = project([1.0, 0.0, 0.0]);
    let e1 = if norm(x) > 0.1 { unit(x) } else { unit(project([0.0, 1.0, 0.0])) };
    Some((n, e1, cross(n, e1)))
}

/// The one-way span direction of a copied load area: the original's span
/// direction carried by the transform, measured in the copy's plane.
fn xform_distribution(d: Distribution, from: &[V3], to: &[V3], xf: &Xform) -> Distribution {
    let Distribution::OneWay { angle } = d else { return d };
    if xf.is_translation() {
        return d;
    }
    let (Some((_, a1, a2)), Some((_, b1, b2))) = (load_area_axes(from), load_area_axes(to)) else { return d };
    let (s, c) = angle.to_radians().sin_cos();
    let span = xf.vector(add(scale(a1, c), scale(a2, s)));
    let mut new = dot(span, b2).atan2(dot(span, b1)).to_degrees();
    // A span is a line: keep the angle in (−90°, 90°], and clean round-off.
    if new > 90.0 + 1e-9 {
        new -= 180.0;
    } else if new <= -90.0 + 1e-9 {
        new += 180.0;
    }
    if (new - new.round()).abs() < 1e-9 {
        new = new.round();
    }
    Distribution::OneWay { angle: new }
}

/// The loads of a copied load area: global directions turn with the copy
/// (split into components when needed), local 3 (the upward normal) keeps
/// its sense relative to the surface, linear pressures move their points.
fn xform_load_area_load(l: &LoadAreaLoad, from: &[V3], to: &[V3], xf: &Xform) -> Vec<LoadAreaLoad> {
    let linear = l.linear.map(|f| f.mapped(|p| xf.point(p)));
    let comps: Vec<(LoadDirection, f64)> = match l.direction {
        LoadDirection::Local3 => {
            let s = match (load_area_axes(from), load_area_axes(to)) {
                (Some((n, ..)), Some((m, ..))) if dot(xf.vector(n), m) < 0.0 => -1.0,
                _ => 1.0,
            };
            vec![(LoadDirection::Local3, s)]
        }
        d => xf.direction(d, false),
    };
    comps
        .into_iter()
        .map(|(direction, s)| LoadAreaLoad {
            direction,
            value: l.value * s,
            linear: linear.map(|mut f| {
                f.values = f.values.map(|v| v * s);
                f
            }),
            ..l.clone()
        })
        .collect()
}

/// Copies the selection `count` times at `delta`, `2·delta`, ... Returns the
/// selection of newly created objects (joints: copies of explicitly selected joints).
pub fn replicate_linear(model: &mut Model, sel: &Selection, delta: V3, count: usize, opts: &ReplicateOptions) -> Selection {
    let xs: Vec<Xform> = (1..=count).map(|k| Xform::translate(scale(delta, k as f64))).collect();
    replicate(model, sel, &xs, opts)
}

/// Copies the selection `count` times, rotating by `angle_deg`, `2·angle_deg`, ...
/// about the line through `axis_point` parallel to `axis`. Joint order of members is
/// kept. Global-direction loads are rotated (a load that is not axis-aligned after
/// rotation is split into global components); local and gravity loads are unchanged.
/// Copies that coincide with existing members (e.g. 360°) are skipped.
pub fn replicate_radial(
    model: &mut Model,
    sel: &Selection,
    axis_point: V3,
    axis: Axis,
    angle_deg: f64,
    count: usize,
    opts: &ReplicateOptions,
) -> Selection {
    let xs: Vec<Xform> = (1..=count).map(|k| Xform::rotate(axis_point, axis, angle_deg * k as f64)).collect();
    replicate(model, sel, &xs, opts)
}

/// Mirrors the selection through `plane` (one copy).
///
/// Frames keep their i/j order, section, releases and offsets. The right-handed
/// local axes cannot be reflected as such, so the mirrored member keeps its local
/// axis 1 and 2 (reflected) and local 3 becomes the reflection of the old 3 with
/// its sign reversed (3 = 1 × 2). `angle` is recomputed so that this holds for any
/// plane; `Local3` frame loads are negated and global vectors are reflected.
/// Areas have their joint order reversed so their normal (local 3) is reflected,
/// leaving `Local3` area loads unchanged. Moments reflect as pseudovectors.
pub fn replicate_mirror(model: &mut Model, sel: &Selection, plane: MirrorPlane, opts: &ReplicateOptions) -> Selection {
    if !(norm(plane.normal) > 0.0) {
        return Selection::default();
    }
    replicate(model, sel, &[Xform::mirror(plane)], opts)
}

pub(super) fn replicate(model: &mut Model, sel: &Selection, xforms: &[Xform], opts: &ReplicateOptions) -> Selection {
    // The openings of the selected areas are copied with them.
    let sel = &sel.with_area_openings(model, true);
    let tol = model.merge_tolerance();
    let load_areas: Vec<LoadAreaId> =
        if opts.copy_load_areas { sel.load_areas.iter().copied().filter(|&a| model.load_areas.contains(a)).collect() } else { Vec::new() };
    let mut used = sel.all_joints(model);
    for &a in &load_areas {
        used.extend(model.load_areas[a].joints.iter().copied().filter(|&j| model.joints.contains(j)));
    }
    let mut out = Selection::default();
    // Snapshot the sources so that earlier copies (merged into source joints) never feed later ones.
    let sources: BTreeMap<JointId, crate::model::Joint> =
        used.iter().filter_map(|&j| model.joints.get(j).map(|s| (j, s.clone()))).collect();
    // (original, copy) pairs whose groups the copy joins (`copy_groups`).
    let mut members: Vec<(ObjectRef, ObjectRef)> = Vec::new();
    for xf in xforms {
        // Loads on a list of frames are copied as a new list per copy.
        let mut lists: BTreeMap<u32, u32> = BTreeMap::new();
        // Joints.
        let mut map: BTreeMap<JointId, JointId> = BTreeMap::new();
        for &old in &used {
            let Some(src) = sources.get(&old).cloned() else { continue };
            let pos = xf.point(src.position);
            let existing = model.joint_at(pos, tol);
            let id = existing.unwrap_or_else(|| model.add_joint(pos));
            map.insert(old, id);
            if !sel.joints.contains(&old) {
                continue;
            }
            out.joints.insert(id);
            if existing.is_none() {
                members.push((ObjectRef::Joint(old), ObjectRef::Joint(id)));
            }
            if opts.copy_joint_assignments {
                // Copies join welds only: a copy in the original's body,
                // equal, … constraint would tie the copies to the original.
                let welds: Vec<ConstraintId> = src
                    .constraints
                    .iter()
                    .copied()
                    .filter(|&c| model.constraints.get(c).is_some_and(|c| matches!(c.kind, crate::model::ConstraintKind::Weld { .. })))
                    .collect();
                let j = &mut model.joints[id];
                if existing.is_none() {
                    j.restraint = src.restraint;
                    j.spring = src.spring;
                    j.mass = src.mass;
                    j.diaphragm = src.diaphragm;
                    j.constraints = welds;
                    // Joint local axes are copied for translations only (a
                    // rotated copy would need its angles transformed).
                    if xf.is_translation() {
                        j.local_axes = src.local_axes;
                    }
                } else {
                    for k in 0..6 {
                        j.restraint[k] |= src.restraint[k];
                        if j.spring[k] == 0.0 {
                            j.spring[k] = src.spring[k];
                        }
                        if j.mass[k] == 0.0 {
                            j.mass[k] = src.mass[k];
                        }
                    }
                    j.diaphragm = j.diaphragm.or(src.diaphragm);
                    for c in welds {
                        if !j.constraints.contains(&c) {
                            j.constraints.push(c);
                        }
                    }
                }
            }
            if opts.copy_loads && existing.is_none() {
                // Generated loads belong to their load area, which is not copied.
                let jl: Vec<JointLoad> = model.joint_loads.iter().filter(|l| l.joint == old && l.generated.is_none()).cloned().collect();
                for l in jl {
                    // Joint local axes are copied unchanged, so local loads are too.
                    // Loads in a user system keep it, their components mapped in it.
                    let axes = model.load_axes(l.system.as_deref()).map(|s| s.axes);
                    let values = if l.local { l.values } else { xf.in_system(axes.as_ref()).joint_values(l.values) };
                    model.joint_loads.push(JointLoad { local: l.local, system: l.system.clone(), ..JointLoad::new(l.pattern, id, values) });
                }
                let jd: Vec<JointDisplacement> =
                    model.joint_displacements.iter().filter(|l| l.joint == old).cloned().collect();
                for l in jd {
                    model.joint_displacements.push(JointDisplacement { pattern: l.pattern, joint: id, values: xf.joint_values(l.values) });
                }
            }
        }
        // Frames.
        for &fid in &sel.frames {
            let Some(src) = model.frames.get(fid).cloned() else { continue };
            let (ni, nj) = (map[&src.joint_i], map[&src.joint_j]);
            if ni == nj || model.frame_between(ni, nj).is_some() {
                continue;
            }
            let (pi, pj) = (model.joints[src.joint_i].position, model.joints[src.joint_j].position);
            let angle = if xf.is_translation() {
                src.angle
            } else {
                axes(pi, pj, src.angle)
                    .and_then(|(_, e2, _)| angle_for_e2(model.joints[ni].position, model.joints[nj].position, xf.vector(e2)))
                    .unwrap_or(src.angle)
            };
            // A curved frame: the rise maps like any vector; the angle keeps
            // local 2 at the middle of the arc where the transform takes it.
            let curve = src.curve.map(|c| c.mapped(|v| xf.vector(v)));
            let curved_angle = match (&src.curve, &curve) {
                (Some(c0), Some(c1)) if !xf.is_translation() => c0.arc(pi, pj).and_then(|arc0| {
                    let e2 = crate::model::curve::middle_axis2(&arc0, src.angle, src.axes_reference.as_ref())?;
                    let arc1 = c1.arc(model.joints[ni].position, model.joints[nj].position)?;
                    crate::model::curve::angle_for_middle_axis2(&arc1, xf.vector(e2))
                }),
                _ => None,
            };
            let angle = curved_angle.unwrap_or(angle);
            let nf = model.add_frame(ni, nj, src.section);
            let f = &mut model.frames[nf];
            f.curve = curve;
            f.angle = if src.axes_reference.is_some() { src.angle } else { angle };
            f.releases = src.releases;
            f.offsets = src.offsets;
            f.modifiers = src.modifiers;
            f.line_spring = src.line_spring;
            f.insertion = src.insertion;
            if !src.insertion.local {
                f.insertion.offset_i = xf.vector(src.insertion.offset_i);
                f.insertion.offset_j = xf.vector(src.insertion.offset_j);
            }
            f.axes_reference = src.axes_reference.map(|r| AxesReference {
                plane: r.plane,
                target: match r.target {
                    AxesTarget::Vector(v) => AxesTarget::Vector(xf.vector(v)),
                    AxesTarget::Point(p) => AxesTarget::Point(xf.point(p)),
                },
            });
            out.frames.insert(nf);
            members.push((ObjectRef::Frame(fid), ObjectRef::Frame(nf)));
            if opts.copy_loads {
                let fl: Vec<_> = model.frame_loads.iter().filter(|l| l.frame == fid && l.generated.is_none()).cloned().collect();
                for l in fl {
                    let list = l.list.map(|x| *lists.entry(x).or_insert_with(|| model.next_frame_load_list()));
                    let axes = model.load_axes(l.system.as_deref()).map(|s| s.axes);
                    for kind in xform_frame_kind(&l.kind, &xf.in_system(axes.as_ref())) {
                        model.frame_loads.push(crate::loads::FrameLoad { frame: nf, kind, list, ..l.clone() });
                    }
                }
            }
        }
        // Areas.
        for &aid in &sel.areas {
            let Some(src) = model.areas.get(aid).cloned() else { continue };
            let mut joints: Vec<JointId> = src.joints.iter().map(|j| map[j]).collect();
            if xf.reflects {
                joints[1..].reverse();
            }
            let key: BTreeSet<JointId> = joints.iter().copied().collect();
            let duplicate = key.len() != joints.len()
                || model
                    .areas
                    .values()
                    .any(|a| a.joints.len() == joints.len() && a.joints.iter().copied().collect::<BTreeSet<_>>() == key);
            if duplicate {
                continue;
            }
            let n = joints.len();
            let na = model.add_area(joints, src.section);
            model.areas[na].modifiers = src.modifiers;
            model.areas[na].springs = src.springs;
            model.areas[na].mesh = src.mesh;
            // Curved edges: the rise maps like a vector; a mirrored area's
            // corners run the other way, so its edge k is the original's
            // edge n − 1 − k (the rise of an arc is the same either way).
            if src.is_curved() {
                model.areas[na].curves = (0..n)
                    .map(|k| {
                        let from = if xf.reflects { n - 1 - k } else { k };
                        src.curve(from).map(|c| c.mapped(|v| xf.vector(v)))
                    })
                    .collect();
            }
            model.areas[na].edges = src.edges.iter().filter_map(|e| Some(crate::model::AreaEdge { joints: [*map.get(&e.joints[0])?, *map.get(&e.joints[1])?], ..*e })).collect();
            out.areas.insert(na);
            members.push((ObjectRef::Area(aid), ObjectRef::Area(na)));
            if opts.copy_loads {
                let al: Vec<_> = model.area_loads.iter().filter(|l| l.area == aid).cloned().collect();
                for l in al {
                    let axes = model.load_axes(l.system.as_deref()).map(|s| s.axes);
                    for kind in xform_area_kind(&l.kind, xf, axes.as_ref()) {
                        model.area_loads.push(crate::loads::AreaLoad { area: na, kind, ..l.clone() });
                    }
                }
            }
        }
        // Floor load areas, with their loads (their frame loads are generated
        // again by the caller).
        for &lid in &load_areas {
            let src = model.load_areas[lid].clone();
            let Some(mut joints) = src.joints.iter().map(|j| map.get(j).copied()).collect::<Option<Vec<JointId>>>() else { continue };
            if xf.reflects {
                joints[1..].reverse();
            }
            let key: BTreeSet<JointId> = joints.iter().copied().collect();
            let duplicate = key.len() != joints.len()
                || model.load_areas.values().any(|a| a.joints.len() == joints.len() && a.joints.iter().copied().collect::<BTreeSet<_>>() == key);
            if duplicate {
                continue;
            }
            let pts = |m: &Model, js: &[JointId]| js.iter().map(|&j| m.joints[j].position).collect::<Vec<V3>>();
            let (from, to) = (pts(model, &src.joints), pts(model, &joints));
            let distribution = xform_distribution(src.distribution, &from, &to, xf);
            let loads = src.loads.iter().flat_map(|l| xform_load_area_load(l, &from, &to, xf)).collect();
            let nl = model.add_load_area(joints, distribution, loads);
            out.load_areas.insert(nl);
            members.push((ObjectRef::LoadArea(lid), ObjectRef::LoadArea(nl)));
        }
        // Openings, after the areas they cut.
        for &oid in &sel.openings {
            if let Some(no) = copy_opening(model, oid, &map, xf.reflects) {
                out.openings.insert(no);
                members.push((ObjectRef::Opening(oid), ObjectRef::Opening(no)));
                if opts.copy_loads {
                    // Global directions turn with the copy; local 3 keeps its
                    // side (a mirrored opening's corners are reversed, as an area's).
                    let ol: Vec<_> = model.opening_loads.iter().filter(|l| l.opening == oid).cloned().collect();
                    for l in ol {
                        for (direction, s) in xf.direction(l.direction, false) {
                            model.opening_loads.push(crate::loads::OpeningLoad { opening: no, direction, value: l.value * s, ..l.clone() });
                        }
                    }
                }
            }
        }
    }
    if opts.copy_groups && !model.groups.is_empty() {
        copy_membership(model, &members);
    }
    out
}

/// Copies opening `src` through the joint `map`. A copy that would repeat
/// an opening, cut no area or overlap another opening is not made (`None`).
/// Unmeshed areas the copy cuts get the automatic mesh (an area with an
/// opening must be meshed).
fn copy_opening(model: &mut Model, src: OpeningId, map: &BTreeMap<JointId, JointId>, reflects: bool) -> Option<OpeningId> {
    let o = model.openings.get(src)?;
    let mut joints: Vec<JointId> = o.joints.iter().map(|j| map.get(j).copied()).collect::<Option<_>>()?;
    if reflects {
        joints[1..].reverse();
    }
    let key: BTreeSet<JointId> = joints.iter().copied().collect();
    if key.len() != joints.len() || model.openings.values().any(|x| x.joints.len() == joints.len() && x.joints.iter().copied().collect::<BTreeSet<_>>() == key) {
        return None;
    }
    let id = model.add_opening(joints);
    let cut = model.opening_areas(id);
    if cut.is_empty() || !model.opening_overlaps(id).is_empty() {
        model.openings.remove(id);
        return None;
    }
    for a in cut {
        if model.area_mesh(a).method.is_none() {
            let mesh = crate::model::auto_mesh(&model.area_points(a));
            model.areas[a].mesh = Some(mesh);
        }
    }
    Some(id)
}

/// Puts each copy in the groups of its original.
fn copy_membership(model: &mut Model, pairs: &[(ObjectRef, ObjectRef)]) {
    let groups: Vec<GroupId> = model.groups.ids().collect();
    for g in groups {
        let add: Vec<ObjectRef> = pairs.iter().filter(|(src, _)| model.groups[g].objects.contains(*src)).map(|&(_, copy)| copy).collect();
        if !add.is_empty() {
            let objects = &mut model.groups[g].objects;
            for o in add {
                objects.insert(o);
            }
        }
    }
}
