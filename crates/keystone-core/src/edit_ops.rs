//! Model-editing operations: move, replicate (linear / radial / mirror), divide,
//! join, merge, extrude and delete. Everything is SI and operates on [`Model`] in place.
//!
//! Conventions
//! * Replication skips a frame (or area) when an identical one already exists
//!   between the same joints, so wrapping a radial pattern around 360° or
//!   replicating a portal bay by bay never produces duplicate members.
//! * Joints created by an operation reuse existing coincident joints
//!   ([`Model::merge_tolerance`]).
//! * Frame local axes follow the solver convention (local 1 from i to j; local 2
//!   in the vertical plane pointing up; `angle` rotates 2 and 3 about 1). The
//!   convention is reproduced here in [`default_axes`]; keep the two in sync.

use crate::ids::*;
use crate::loads::{FrameLoadKind, JointDisplacement, JointLoad, LoadDirection};
use crate::mesh;
use crate::model::{Model, distance, polygon_area};
use crate::shell::AreaLoadKind;
use std::collections::{BTreeMap, BTreeSet};

type V3 = [f64; 3];
type M3 = [[f64; 3]; 3];

/// A set of model objects. Frames and areas implicitly include their joints.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    pub joints: BTreeSet<JointId>,
    pub frames: BTreeSet<FrameId>,
    pub areas: BTreeSet<AreaId>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.joints.is_empty() && self.frames.is_empty() && self.areas.is_empty()
    }

    /// Every joint selected directly or used by a selected frame or area.
    pub fn all_joints(&self, model: &Model) -> BTreeSet<JointId> {
        let mut out = self.joints.clone();
        for f in &self.frames {
            if let Some(f) = model.frames.get(*f) {
                out.insert(f.joint_i);
                out.insert(f.joint_j);
            }
        }
        for a in &self.areas {
            if let Some(a) = model.areas.get(*a) {
                out.extend(a.joints.iter().copied());
            }
        }
        out
    }
}

/// Rotation axis for radial replication.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Axis {
    X,
    Y,
    #[default]
    Z,
}

/// A mirror plane through `point` with the given (not necessarily unit) `normal`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MirrorPlane {
    pub point: V3,
    pub normal: V3,
}

/// What replication copies besides geometry and section/offset/release data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplicateOptions {
    /// Restraints, springs, masses and diaphragm of explicitly selected joints.
    pub copy_joint_assignments: bool,
    /// Joint (explicitly selected joints only), frame and area loads, all patterns.
    pub copy_loads: bool,
}

impl Default for ReplicateOptions {
    fn default() -> Self {
        Self { copy_joint_assignments: true, copy_loads: true }
    }
}

// ---- small vector helpers -----------------------------------------------------

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: V3) -> V3 {
    scale(a, 1.0 / norm(a))
}
fn lerp(a: V3, b: V3, t: f64) -> V3 {
    add(a, scale(sub(b, a), t))
}

/// Default (angle 0) local axes of a member, matching the solver convention.
fn default_axes(pi: V3, pj: V3) -> Option<(V3, V3, V3)> {
    let d = sub(pj, pi);
    let len = norm(d);
    if !(len > 0.0 && len.is_finite()) {
        return None;
    }
    let e1 = scale(d, 1.0 / len);
    let horizontal = (e1[0] * e1[0] + e1[1] * e1[1]).sqrt();
    let reference = if horizontal < 1.0e-3 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let e3 = unit(cross(e1, reference));
    let e2 = cross(e3, e1);
    Some((e1, e2, e3))
}

/// Local axes (1, 2, 3) of a member with the given rotation angle in degrees.
fn axes(pi: V3, pj: V3, angle_deg: f64) -> Option<(V3, V3, V3)> {
    let (e1, d2, d3) = default_axes(pi, pj)?;
    let (s, c) = angle_deg.to_radians().sin_cos();
    Some((e1, add(scale(d2, c), scale(d3, s)), add(scale(d2, -s), scale(d3, c))))
}

/// The angle that makes local axis 2 of member `pi → pj` point along `e2`.
fn angle_for_e2(pi: V3, pj: V3, e2: V3) -> Option<f64> {
    let (_, d2, d3) = default_axes(pi, pj)?;
    Some(dot(e2, d3).atan2(dot(e2, d2)).to_degrees())
}

// ---- affine transform used by the replicate operations ------------------------

/// `p' = origin + M (p - origin) + t`.
#[derive(Debug, Clone, Copy)]
struct Xform {
    m: M3,
    origin: V3,
    t: V3,
    /// `true` for improper transforms (mirror).
    reflects: bool,
}

impl Xform {
    fn translate(t: V3) -> Self {
        Self { m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], origin: [0.0; 3], t, reflects: false }
    }

    fn rotate(origin: V3, axis: Axis, angle_deg: f64) -> Self {
        let (s, c) = angle_deg.to_radians().sin_cos();
        let m = match axis {
            Axis::Z => [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]],
            Axis::X => [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]],
            Axis::Y => [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]],
        };
        Self { m, origin, t: [0.0; 3], reflects: false }
    }

    fn mirror(plane: MirrorPlane) -> Self {
        let n = unit(plane.normal);
        let mut m = [[0.0; 3]; 3];
        for (r, row) in m.iter_mut().enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                *v = if r == c { 1.0 } else { 0.0 } - 2.0 * n[r] * n[c];
            }
        }
        Self { m, origin: plane.point, t: [0.0; 3], reflects: true }
    }

    fn vector(&self, v: V3) -> V3 {
        [dot(self.m[0], v), dot(self.m[1], v), dot(self.m[2], v)]
    }

    fn point(&self, p: V3) -> V3 {
        add(add(self.origin, self.vector(sub(p, self.origin))), self.t)
    }

    fn is_translation(&self) -> bool {
        !self.reflects && self.m == Xform::translate([0.0; 3]).m
    }

    /// Components that a load of unit magnitude in `dir` has after the transform.
    /// `flip_local3` negates `Local3` (frames under reflection).
    fn direction(&self, dir: LoadDirection, flip_local3: bool) -> Vec<(LoadDirection, f64)> {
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

    fn joint_values(&self, v: [f64; 6]) -> [f64; 6] {
        let f = self.vector([v[0], v[1], v[2]]);
        // Moments are pseudovectors: they pick up the determinant.
        let s = if self.reflects { -1.0 } else { 1.0 };
        let m = scale(self.vector([v[3], v[4], v[5]]), s);
        [f[0], f[1], f[2], m[0], m[1], m[2]]
    }
}

fn xform_frame_kind(kind: &FrameLoadKind, xf: &Xform) -> Vec<FrameLoadKind> {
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
    }
}

fn xform_area_kind(kind: &AreaLoadKind, xf: &Xform) -> Vec<AreaLoadKind> {
    match kind {
        // Mirrored areas have their joint order reversed, so Local3 needs no flip.
        AreaLoadKind::Uniform { direction, value } => xf
            .direction(*direction, false)
            .into_iter()
            .map(|(d, s)| AreaLoadKind::Uniform { direction: d, value: value * s })
            .collect(),
        AreaLoadKind::Temperature { delta } => vec![AreaLoadKind::Temperature { delta: *delta }],
    }
}

// ---- 1. move ------------------------------------------------------------------

/// Moves every joint that is selected or used by a selected frame/area by `delta`
/// and then merges joints that now coincide. Frames attached to a moved joint but
/// not selected stretch with it. Returns the number of joints merged.
pub fn move_objects(model: &mut Model, sel: &Selection, delta: V3) -> usize {
    for j in sel.all_joints(model) {
        if let Some(j) = model.joints.get_mut(j) {
            j.position = add(j.position, delta);
        }
    }
    let tol = model.merge_tolerance();
    merge_joints(model, tol)
}

// ---- 2. replicate ---------------------------------------------------------------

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

fn replicate(model: &mut Model, sel: &Selection, xforms: &[Xform], opts: &ReplicateOptions) -> Selection {
    let tol = model.merge_tolerance();
    let used = sel.all_joints(model);
    let mut out = Selection::default();
    // Snapshot the sources so that earlier copies (merged into source joints) never feed later ones.
    let sources: BTreeMap<JointId, crate::model::Joint> =
        used.iter().filter_map(|&j| model.joints.get(j).map(|s| (j, s.clone()))).collect();
    for xf in xforms {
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
            if opts.copy_joint_assignments {
                let j = &mut model.joints[id];
                if existing.is_none() {
                    j.restraint = src.restraint;
                    j.spring = src.spring;
                    j.mass = src.mass;
                    j.diaphragm = src.diaphragm;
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
                }
            }
            if opts.copy_loads && existing.is_none() {
                let jl: Vec<JointLoad> = model.joint_loads.iter().filter(|l| l.joint == old).cloned().collect();
                for l in jl {
                    model.joint_loads.push(JointLoad { pattern: l.pattern, joint: id, values: xf.joint_values(l.values) });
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
            let nf = model.add_frame(ni, nj, src.section);
            let f = &mut model.frames[nf];
            f.angle = angle;
            f.releases = src.releases;
            f.offsets = src.offsets;
            out.frames.insert(nf);
            if opts.copy_loads {
                let fl: Vec<_> = model.frame_loads.iter().filter(|l| l.frame == fid).cloned().collect();
                for l in fl {
                    for kind in xform_frame_kind(&l.kind, xf) {
                        model.add_frame_load(l.pattern, nf, kind);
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
            let na = model.add_area(joints, src.section);
            out.areas.insert(na);
            if opts.copy_loads {
                let al: Vec<_> = model.area_loads.iter().filter(|l| l.area == aid).cloned().collect();
                for l in al {
                    for kind in xform_area_kind(&l.kind, xf) {
                        model.add_area_load(l.pattern, na, kind);
                    }
                }
            }
        }
    }
    out
}

// ---- 3. divide --------------------------------------------------------------------

/// Divides a frame into `parts` equal pieces (loads redistributed by
/// [`mesh::split_frame`]). Returns the pieces ordered from joint i to joint j; the
/// first is the original frame id.
pub fn divide_frame(model: &mut Model, frame: FrameId, parts: usize) -> Vec<FrameId> {
    let parts = parts.max(1);
    let (a, b) = model.frame_endpoints(frame);
    let tol = model.merge_tolerance();
    let mut out = vec![frame];
    let mut current = frame;
    for k in 1..parts {
        let p = lerp(a, b, k as f64 / parts as f64);
        let j = model.joint_at_or_add(p, tol);
        let t = 1.0 / (parts - k + 1) as f64;
        current = mesh::split_frame(model, current, j, t);
        out.push(current);
    }
    out
}

/// Splits the selected frames where they cross each other and where they pass
/// through existing joints (within the merge tolerance). Crossings are only
/// detected between selected frames; existing joints anywhere in the model split
/// the frames they lie on. Returns the newly created frames.
pub fn divide_frames_at_intersections(model: &mut Model, frames: &BTreeSet<FrameId>) -> Vec<FrameId> {
    let tol = model.merge_tolerance();
    let ids: Vec<FrameId> = frames.iter().copied().filter(|f| model.frames.contains(*f)).collect();
    // frame -> list of (t, joint)
    let mut cuts: BTreeMap<FrameId, Vec<(f64, JointId)>> = BTreeMap::new();
    let interior = |t: f64, len: f64| t * len > tol && (1.0 - t) * len > tol;
    // Existing joints lying on a frame.
    for &f in &ids {
        let (a, b) = model.frame_endpoints(f);
        let len = distance(a, b);
        let d = sub(b, a);
        for (jid, j) in model.joints.iter() {
            let t = dot(sub(j.position, a), d) / (len * len);
            if interior(t, len) && distance(lerp(a, b, t), j.position) <= tol {
                cuts.entry(f).or_default().push((t, jid));
            }
        }
    }
    // Crossings between selected frames.
    for (n, &f) in ids.iter().enumerate() {
        for &g in &ids[n + 1..] {
            let (p0, p1) = model.frame_endpoints(f);
            let (q0, q1) = model.frame_endpoints(g);
            let (d1, d2, r) = (sub(p1, p0), sub(q1, q0), sub(p0, q0));
            let (a, b, c, d, e) = (dot(d1, d1), dot(d1, d2), dot(d2, d2), dot(d1, r), dot(d2, r));
            let den = a * c - b * b;
            if den <= 1e-12 * a * c {
                continue; // parallel
            }
            let s = ((b * e - c * d) / den).clamp(0.0, 1.0);
            let u = ((a * e - b * d) / den).clamp(0.0, 1.0);
            let (cp, cq) = (lerp(p0, p1, s), lerp(q0, q1, u));
            if distance(cp, cq) > tol {
                continue;
            }
            let j = model.joint_at_or_add(lerp(cp, cq, 0.5), tol);
            for (frame, t) in [(f, s), (g, u)] {
                let (a, b) = model.frame_endpoints(frame);
                if interior(t, distance(a, b)) {
                    cuts.entry(frame).or_default().push((t, j));
                }
            }
        }
    }
    let mut created = Vec::new();
    for (f, mut list) in cuts {
        list.sort_by(|x, y| x.0.total_cmp(&y.0));
        list.dedup_by_key(|c| c.1);
        let mut current = f;
        let mut last_t = 0.0;
        for (t, j) in list {
            let rel = (t - last_t) / (1.0 - last_t);
            current = mesh::split_frame(model, current, j, rel);
            created.push(current);
            last_t = t;
        }
    }
    created
}

// ---- 3b. join ---------------------------------------------------------------------

/// Joins chains of consecutive collinear frames back into single frames (the
/// inverse of dividing a frame). Two of the given frames are joined at a joint
/// when one ends there and the other starts there (same orientation), they are
/// collinear, have the same section, angle and rigid-end factor, neither has a
/// release or end offset at that joint, their temperature loads agree (so a
/// uniform temperature on the joined frame stays exact) and no other of the given
/// frames ends there (so with every frame given, a joint where a column or a
/// cross beam frames in stays a member boundary; frames that are not given do
/// not block a join).
///
/// The joined frame keeps the id, name and i-end releases and offset of the first
/// frame of the chain and the j-end releases and offset of the last. Loads are
/// mapped to the joined frame's relative coordinates exactly; distributed loads
/// that continue across a joint with the same intensity and slope become one
/// load again. Interior joints that nothing else uses (no other frame, area,
/// support, spring, mass, diaphragm or load, and not lying on another frame) are
/// removed; joints that remain are still connected by the analysis (see
/// `AnalysisOptions::auto_mesh_frames`). Returns the number of frames removed.
pub fn join_collinear_frames(model: &mut Model, frames: &BTreeSet<FrameId>) -> usize {
    let tol = model.merge_tolerance();
    let ids: Vec<FrameId> = frames.iter().copied().filter(|f| model.frames.contains(*f)).collect();
    let mut at_joint: BTreeMap<JointId, Vec<FrameId>> = BTreeMap::new();
    for &f in &ids {
        let fr = &model.frames[f];
        if fr.joint_i == fr.joint_j {
            continue;
        }
        at_joint.entry(fr.joint_i).or_default().push(f);
        at_joint.entry(fr.joint_j).or_default().push(f);
    }
    let temperatures = |model: &Model, f: FrameId| -> BTreeMap<PatternId, f64> {
        let mut out: BTreeMap<PatternId, f64> = BTreeMap::new();
        for l in model.frame_loads.iter().filter(|l| l.frame == f) {
            if let FrameLoadKind::Temperature { delta } = l.kind {
                *out.entry(l.pattern).or_default() += delta;
            }
        }
        out.retain(|_, d| *d != 0.0);
        out
    };
    // next[a] = b when a's j end joins b's i end.
    let mut next: BTreeMap<FrameId, FrameId> = BTreeMap::new();
    for (&j, list) in &at_joint {
        if list.len() != 2 {
            continue;
        }
        let (a, b) = if model.frames[list[0]].joint_j == j { (list[0], list[1]) } else { (list[1], list[0]) };
        let (fa, fb) = (&model.frames[a], &model.frames[b]);
        if fa.joint_j != j || fb.joint_i != j {
            continue;
        }
        let compatible = fa.section == fb.section
            && (fa.angle - fb.angle).abs() <= 1e-9
            && fa.releases.j.iter().chain(&fb.releases.i).all(|r| !r)
            && fa.offsets.j == 0.0
            && fb.offsets.i == 0.0
            && fa.offsets.rigid_factor == fb.offsets.rigid_factor
            && temperatures(model, a) == temperatures(model, b);
        if !compatible {
            continue;
        }
        let p = model.joints[fa.joint_i].position;
        let q = model.joints[fb.joint_j].position;
        let m = model.joints[j].position;
        let pq = sub(q, p);
        let len = norm(pq);
        let t = dot(sub(m, p), pq) / (len * len);
        if t * len > tol && (1.0 - t) * len > tol && distance(lerp(p, q, t), m) <= tol {
            next.insert(a, b);
        }
    }
    let has_prev: BTreeSet<FrameId> = next.values().copied().collect();
    let mut removed = 0;
    let mut interior_joints = BTreeSet::new();
    for &head in &ids {
        if has_prev.contains(&head) || !next.contains_key(&head) {
            continue;
        }
        let mut chain = vec![head];
        while let Some(&n) = next.get(chain.last().unwrap()) {
            if chain.contains(&n) {
                break;
            }
            chain.push(n);
        }
        // Positions of the pieces along the chain.
        let lengths: Vec<f64> = chain.iter().map(|&f| model.frame_length(f)).collect();
        let total: f64 = lengths.iter().sum();
        let mut starts = Vec::with_capacity(chain.len());
        let mut s = 0.0;
        for l in &lengths {
            starts.push(s);
            s += l;
        }
        let map = |k: usize, r: f64| (starts[k] + r * lengths[k]) / total;
        let members: BTreeSet<FrameId> = chain.iter().copied().collect();
        let mut loads = Vec::new();
        for l in model.frame_loads.iter().filter(|l| members.contains(&l.frame)) {
            let k = chain.iter().position(|&f| f == l.frame).unwrap();
            let kind = match l.kind {
                FrameLoadKind::Distributed { direction, start, end, value_start, value_end } => {
                    FrameLoadKind::Distributed { direction, start: map(k, start), end: map(k, end), value_start, value_end }
                }
                FrameLoadKind::Point { direction, at, value } => FrameLoadKind::Point { direction, at: map(k, at), value },
                // Equal on every piece (checked above): keep the first piece's.
                FrameLoadKind::Temperature { .. } if k > 0 => continue,
                FrameLoadKind::Temperature { delta } => FrameLoadKind::Temperature { delta },
            };
            loads.push(crate::loads::FrameLoad { pattern: l.pattern, frame: head, kind });
        }
        let loads = merge_continuous_loads(loads);
        model.frame_loads.retain(|l| !members.contains(&l.frame));
        let last = model.frames[*chain.last().unwrap()].clone();
        for &f in &chain[..chain.len() - 1] {
            interior_joints.insert(model.frames[f].joint_j);
        }
        let rest: BTreeSet<FrameId> = chain[1..].iter().copied().collect();
        model.delete_frames(&rest);
        let f = &mut model.frames[head];
        f.joint_j = last.joint_j;
        f.releases.j = last.releases.j;
        f.offsets.j = last.offsets.j;
        model.frame_loads.extend(loads);
        removed += rest.len();
    }

    // Remove interior joints that nothing uses any more.
    let mut used: BTreeSet<JointId> = model.frames.values().flat_map(|f| [f.joint_i, f.joint_j]).collect();
    used.extend(model.areas.values().flat_map(|a| a.joints.iter().copied()));
    used.extend(model.joint_loads.iter().map(|l| l.joint));
    used.extend(model.joint_displacements.iter().map(|l| l.joint));
    let unused: Vec<JointId> = interior_joints
        .into_iter()
        .filter(|&j| {
            let jt = &model.joints[j];
            let assigned = jt.is_supported()
                || jt.spring.iter().chain(&jt.mass).any(|&v| v != 0.0)
                || jt.diaphragm.is_some();
            !used.contains(&j) && !assigned
        })
        .collect();
    let lying_on_frames: Vec<JointId> = unused
        .iter()
        .copied()
        .filter(|&j| {
            let m = model.joints[j].position;
            let on: usize = model
                .frames
                .ids()
                .filter(|&f| {
                    let (p, q) = model.frame_endpoints(f);
                    let pq = sub(q, p);
                    let len = norm(pq);
                    let t = dot(sub(m, p), pq) / (len * len);
                    t * len > tol && (1.0 - t) * len > tol && distance(lerp(p, q, t), m) <= tol
                })
                .count();
            // Each joint lies on the frame it was joined into; a second frame
            // through it would make it a connection point.
            on >= 2
        })
        .collect();
    for j in unused {
        if !lying_on_frames.contains(&j) {
            model.joints.remove(j);
        }
    }
    removed
}

/// Merges distributed loads that continue one another (same pattern and
/// direction, adjacent ranges, equal intensity at the common point and the same
/// slope) into one load. The result is exactly equivalent.
fn merge_continuous_loads(mut loads: Vec<crate::loads::FrameLoad>) -> Vec<crate::loads::FrameLoad> {
    let start_of = |l: &crate::loads::FrameLoad| match l.kind {
        FrameLoadKind::Distributed { start, end, .. } => start.min(end),
        _ => f64::NEG_INFINITY,
    };
    loads.sort_by(|a, b| start_of(a).total_cmp(&start_of(b)));
    let mut out: Vec<crate::loads::FrameLoad> = Vec::with_capacity(loads.len());
    let close = |a: f64, b: f64, scale: f64| (a - b).abs() <= 1e-9 * scale.max(1e-300);
    for l in loads {
        if let FrameLoadKind::Distributed { direction, start, end, value_start, value_end } = l.kind {
            let mut merged = false;
            for prev in out.iter_mut().filter(|p| p.pattern == l.pattern) {
                let FrameLoadKind::Distributed { direction: d0, start: s0, end: e0, value_start: v0, value_end: v1 } = &mut prev.kind else {
                    continue;
                };
                if *d0 != direction || !(end > start && *e0 > *s0) || !close(*e0, start, 1.0) {
                    continue;
                }
                let scale = v0.abs().max(v1.abs()).max(value_start.abs()).max(value_end.abs());
                let slope_prev = (*v1 - *v0) / (*e0 - *s0);
                let slope = (value_end - value_start) / (end - start);
                if close(*v1, value_start, scale) && close(slope_prev, slope, scale) {
                    *e0 = end;
                    *v1 = value_end;
                    merged = true;
                    break;
                }
            }
            if merged {
                continue;
            }
        }
        out.push(l);
    }
    out
}

// ---- 4. merge ---------------------------------------------------------------------

/// Merges joints closer than `tolerance`. The lowest id survives; restraints are
/// OR-ed, springs and masses summed, the first diaphragm kept. Frames, areas, joint
/// loads and displacements are re-pointed. Frames that collapse to zero length are
/// deleted; quads that collapse to triangles become 3-joint areas and areas that
/// become degenerate are deleted. Duplicate frames between the same joints are
/// left alone. Returns the number of joints removed.
pub fn merge_joints(model: &mut Model, tolerance: f64) -> usize {
    let list: Vec<(JointId, V3)> = model.joints.iter().map(|(id, j)| (id, j.position)).collect();
    let n = list.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| list[a].1[0].total_cmp(&list[b].1[0]));
    let mut rank = vec![0; n];
    for (r, &i) in order.iter().enumerate() {
        rank[i] = r;
    }
    let mut merged = vec![false; n];
    let mut remap: BTreeMap<JointId, JointId> = BTreeMap::new();
    for idx in 0..n {
        if merged[idx] {
            continue;
        }
        let r = rank[idx];
        let x = list[idx].1[0];
        let candidates: Vec<usize> = order[r + 1..]
            .iter()
            .take_while(|&&c| list[c].1[0] - x <= tolerance)
            .chain(order[..r].iter().rev().take_while(|&&c| x - list[c].1[0] <= tolerance))
            .copied()
            .collect();
        for c in candidates {
            if !merged[c] && distance(list[idx].1, list[c].1) <= tolerance {
                merged[c] = true;
                remap.insert(list[c].0, list[idx].0);
            }
        }
    }
    if remap.is_empty() {
        return 0;
    }
    for (&dup, &keep) in &remap {
        let d = model.joints.remove(dup).expect("joint exists");
        let k = &mut model.joints[keep];
        for i in 0..6 {
            k.restraint[i] |= d.restraint[i];
            k.spring[i] += d.spring[i];
            k.mass[i] += d.mass[i];
        }
        k.diaphragm = k.diaphragm.or(d.diaphragm);
    }
    let re = |j: JointId| remap.get(&j).copied().unwrap_or(j);
    for (_, f) in model.frames.iter_mut() {
        f.joint_i = re(f.joint_i);
        f.joint_j = re(f.joint_j);
    }
    for l in &mut model.joint_loads {
        l.joint = re(l.joint);
    }
    for l in &mut model.joint_displacements {
        l.joint = re(l.joint);
    }
    let dead_frames: BTreeSet<FrameId> =
        model.frames.iter().filter(|(_, f)| f.joint_i == f.joint_j).map(|(id, _)| id).collect();
    model.delete_frames(&dead_frames);
    let mut dead_areas = BTreeSet::new();
    let tol = model.merge_tolerance();
    let ids: Vec<AreaId> = model.areas.ids().collect();
    for id in ids {
        let mut joints: Vec<JointId> = model.areas[id].joints.iter().map(|&j| re(j)).collect();
        joints.dedup();
        while joints.len() > 1 && joints.first() == joints.last() {
            joints.pop();
        }
        let distinct: BTreeSet<JointId> = joints.iter().copied().collect();
        let pts: Vec<V3> = joints.iter().map(|&j| model.joints[j].position).collect();
        if joints.len() < 3 || distinct.len() != joints.len() || polygon_area(&pts) <= tol * tol {
            dead_areas.insert(id);
        } else {
            model.areas[id].joints = joints;
        }
    }
    model.delete_areas(&dead_areas);
    remap.len()
}

// ---- 5. extrude -------------------------------------------------------------------

/// Sweeps each joint by `delta` `count` times, creating a chain of frames per joint.
pub fn extrude_joints_to_frames(model: &mut Model, joints: &BTreeSet<JointId>, delta: V3, count: usize, section: SectionId) -> Vec<FrameId> {
    let tol = model.merge_tolerance();
    let mut out = Vec::new();
    if norm(delta) <= tol {
        return out;
    }
    for &j in joints {
        let Some(start) = model.joints.get(j).map(|j| j.position) else { continue };
        let mut prev = j;
        for k in 1..=count {
            let next = model.joint_at_or_add(add(start, scale(delta, k as f64)), tol);
            if model.frame_between(prev, next).is_none() {
                out.push(model.add_frame(prev, next, section));
            }
            prev = next;
        }
    }
    out
}

/// Sweeps each frame by `delta` `count` times, creating quads with corners
/// `i, j, j', i'`. The normal (local 3) is therefore (frame direction) × (sweep
/// direction), i.e. the corners run counter-clockwise seen from that side. Frames
/// parallel to the sweep are skipped.
pub fn extrude_frames_to_areas(model: &mut Model, frames: &BTreeSet<FrameId>, delta: V3, count: usize, shell_section: ShellSectionId) -> Vec<AreaId> {
    let tol = model.merge_tolerance();
    let mut out = Vec::new();
    for &f in frames {
        let Some(fr) = model.frames.get(f).cloned() else { continue };
        let (a, b) = model.frame_endpoints(f);
        if polygon_area(&[a, b, add(b, delta), add(a, delta)]) <= tol * tol {
            continue;
        }
        let (mut pi, mut pj) = (fr.joint_i, fr.joint_j);
        for k in 1..=count {
            let step = scale(delta, k as f64);
            let ni = model.joint_at_or_add(add(a, step), tol);
            let nj = model.joint_at_or_add(add(b, step), tol);
            out.push(model.add_area(vec![pi, pj, nj, ni], shell_section));
            (pi, pj) = (ni, nj);
        }
    }
    out
}

// ---- 6. delete --------------------------------------------------------------------

/// Deletes the selected frames, areas and joints (and anything attached to joints).
pub fn delete_objects(model: &mut Model, sel: &Selection) {
    model.delete_frames(&sel.frames);
    model.delete_areas(&sel.areas);
    model.delete_joints(&sel.joints);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loads::PatternType;
    use crate::material::Material;
    use crate::model::Severity;
    use crate::section::{FrameSection, SectionShape};
    use crate::shell::{ShellKind, ShellSection};

    struct Fx {
        m: Model,
        sec: SectionId,
        shell: ShellSectionId,
        pat: PatternId,
    }

    fn fx() -> Fx {
        let mut m = Model::new("t");
        let mat = m.materials.insert(Material::steel("S", 345e6, 450e6));
        let sec = m.sections.insert(FrameSection::new("B", mat, SectionShape::Rectangle { depth: 0.5, width: 0.3 }));
        let shell = m.shell_sections.insert(ShellSection::new("SL", mat, ShellKind::Shell, 0.2));
        let pat = m.add_pattern("D", PatternType::Dead, 0.0);
        Fx { m, sec, shell, pat }
    }

    fn assert_valid(m: &Model) {
        let errs: Vec<_> = m.validate().into_iter().filter(|i| i.severity == Severity::Error).collect();
        assert!(errs.is_empty(), "{errs:?}");
    }

    fn near(a: V3, b: V3) -> bool {
        distance(a, b) < 1e-9
    }

    fn all_frames(m: &Model) -> Selection {
        Selection { frames: m.frames.ids().collect(), ..Default::default() }
    }

    fn portal(f: &mut Fx) -> Selection {
        let (m, s) = (&mut f.m, f.sec);
        let c1 = m.add_frame_between([0.0, 0.0, 0.0], [0.0, 0.0, 3.0], s);
        m.add_frame_between([4.0, 0.0, 0.0], [4.0, 0.0, 3.0], s);
        let b = m.add_frame_between([0.0, 0.0, 3.0], [4.0, 0.0, 3.0], s);
        m.add_frame_load(f.pat, b, FrameLoadKind::uniform(LoadDirection::Gravity, 10e3));
        m.add_frame_load(f.pat, c1, FrameLoadKind::uniform(LoadDirection::GlobalX, 2e3));
        let base = m.joint_at([0.0; 3], 1e-9).unwrap();
        m.joints[base].restraint = [true; 6];
        all_frames(m)
    }

    #[test]
    fn replicate_portal_shares_column_joints() {
        let mut f = fx();
        let mut sel = portal(&mut f);
        sel.joints.extend(f.m.joints.ids());
        let out = replicate_linear(&mut f.m, &sel, [4.0, 0.0, 0.0], 3, &ReplicateOptions::default());
        // 4 bays -> 5 column lines x 2 levels, 5 columns + 4 beams.
        assert_eq!(f.m.joints.len(), 10);
        assert_eq!(f.m.frames.len(), 9);
        assert_eq!(out.frames.len(), 6);
        assert_eq!(out.joints.len(), 8); // distinct joints at x = 4..16, two levels
        let beams = f
            .m
            .frame_loads
            .iter()
            .filter(|l| matches!(l.kind, FrameLoadKind::Distributed { direction: LoadDirection::Gravity, .. }))
            .count();
        assert_eq!(beams, 4);
        let fixed = f.m.joints.values().filter(|j| j.restraint == [true; 6]).count();
        assert_eq!(fixed, 4); // the base joint at x = 0 copied to x = 4 (OR-ed), 8 and 12
        assert_valid(&f.m);
    }

    #[test]
    fn replicate_without_loads_or_assignments() {
        let mut f = fx();
        let mut sel = portal(&mut f);
        sel.joints.extend(f.m.joints.ids());
        let n = f.m.frame_loads.len();
        let opts = ReplicateOptions { copy_joint_assignments: false, copy_loads: false };
        replicate_linear(&mut f.m, &sel, [0.0, 5.0, 0.0], 1, &opts);
        assert_eq!(f.m.frames.len(), 6);
        assert_eq!(f.m.frame_loads.len(), n);
        assert_eq!(f.m.joints.values().filter(|j| j.is_supported()).count(), 1);
    }

    #[test]
    fn radial_beam_four_times_returns_to_start() {
        let mut f = fx();
        let b = f.m.add_frame_between([1.0, 0.0, 0.0], [2.0, 0.0, 0.0], f.sec);
        f.m.add_frame_load(f.pat, b, FrameLoadKind::uniform(LoadDirection::GlobalX, 5.0));
        f.m.add_frame_load(f.pat, b, FrameLoadKind::uniform(LoadDirection::Gravity, 7.0));
        f.m.add_frame_load(f.pat, b, FrameLoadKind::uniform(LoadDirection::Local2, 3.0));
        let sel = all_frames(&f.m);
        let out = replicate_radial(&mut f.m, &sel, [0.0; 3], Axis::Z, 90.0, 4, &ReplicateOptions::default());
        assert_eq!(f.m.frames.len(), 4);
        assert_eq!(f.m.joints.len(), 8);
        assert_eq!(out.frames.len(), 3); // the 360 degree copy coincides with the original
        let c = f
            .m
            .frame_between(f.m.joint_at([0.0, 1.0, 0.0], 1e-9).unwrap(), f.m.joint_at([0.0, 2.0, 0.0], 1e-9).unwrap())
            .unwrap();
        let ys: Vec<_> = f.m.frame_loads.iter().filter(|l| l.frame == c).collect();
        assert!(ys.iter().any(|l| matches!(l.kind, FrameLoadKind::Distributed { direction: LoadDirection::GlobalY, value_start, .. } if (value_start - 5.0).abs() < 1e-9)));
        assert!(ys.iter().any(|l| matches!(l.kind, FrameLoadKind::Distributed { direction: LoadDirection::Gravity, value_start, .. } if value_start == 7.0)));
        assert!(ys.iter().any(|l| matches!(l.kind, FrameLoadKind::Distributed { direction: LoadDirection::Local2, value_start, .. } if value_start == 3.0)));
        assert!(!ys.iter().any(|l| matches!(l.kind, FrameLoadKind::Distributed { direction: LoadDirection::GlobalX, .. })));
        assert_valid(&f.m);
    }

    #[test]
    fn radial_45_degrees_splits_load_into_components() {
        let mut f = fx();
        let b = f.m.add_frame_between([1.0, 0.0, 0.0], [2.0, 0.0, 0.0], f.sec);
        f.m.add_frame_load(f.pat, b, FrameLoadKind::uniform(LoadDirection::GlobalX, 10.0));
        let sel = all_frames(&f.m);
        let out = replicate_radial(&mut f.m, &sel, [0.0; 3], Axis::Z, 45.0, 1, &ReplicateOptions::default());
        let nf = *out.frames.iter().next().unwrap();
        let h = 10.0 * 0.5f64.sqrt();
        let got: Vec<f64> = f
            .m
            .frame_loads
            .iter()
            .filter(|l| l.frame == nf)
            .filter_map(|l| match l.kind {
                FrameLoadKind::Distributed { value_start, .. } => Some(value_start),
                _ => None,
            })
            .collect();
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|g| (g - h).abs() < 1e-9));
    }

    #[test]
    fn radial_about_x_rotates_local_axis_two() {
        let mut f = fx();
        let b = f.m.add_frame_between([0.0, 1.0, 0.0], [3.0, 1.0, 0.0], f.sec);
        f.m.frames[b].angle = 20.0;
        let sel = all_frames(&f.m);
        let out = replicate_radial(&mut f.m, &sel, [0.0; 3], Axis::X, 90.0, 1, &ReplicateOptions::default());
        let nf = *out.frames.iter().next().unwrap();
        let (pi, pj) = f.m.frame_endpoints(nf);
        assert!(near(pi, [0.0, 0.0, 1.0]) && near(pj, [3.0, 0.0, 1.0]));
        let (_, e2, _) = axes([0.0, 1.0, 0.0], [3.0, 1.0, 0.0], 20.0).unwrap();
        let want = Xform::rotate([0.0; 3], Axis::X, 90.0).vector(e2);
        let (_, got, _) = axes(pi, pj, f.m.frames[nf].angle).unwrap();
        assert!(near(want, got));
    }

    #[test]
    fn mirror_inclined_member_reflects_endpoints_and_loads() {
        let mut f = fx();
        let b = f.m.add_frame_between([1.0, 0.0, 0.0], [3.0, 0.0, 4.0], f.sec);
        f.m.frames[b].angle = 30.0;
        f.m.frames[b].releases = crate::model::Releases::PINNED;
        f.m.add_frame_load(f.pat, b, FrameLoadKind::uniform(LoadDirection::GlobalX, 5.0));
        f.m.add_frame_load(f.pat, b, FrameLoadKind::uniform(LoadDirection::Gravity, 2.0));
        f.m.add_frame_load(f.pat, b, FrameLoadKind::Point { direction: LoadDirection::Local3, at: 0.5, value: 4.0 });
        let sel = all_frames(&f.m);
        let plane = MirrorPlane { point: [0.0; 3], normal: [1.0, 0.0, 0.0] };
        let out = replicate_mirror(&mut f.m, &sel, plane, &ReplicateOptions::default());
        assert_eq!(out.frames.len(), 1);
        let nf = *out.frames.iter().next().unwrap();
        let (pi, pj) = f.m.frame_endpoints(nf);
        assert!(near(pi, [-1.0, 0.0, 0.0]) && near(pj, [-3.0, 0.0, 4.0]));
        assert!((f.m.frames[nf].angle + 30.0).abs() < 1e-9, "{}", f.m.frames[nf].angle);
        assert_eq!(f.m.frames[nf].releases, crate::model::Releases::PINNED);
        let (a1, a2, a3) = axes([1.0, 0.0, 0.0], [3.0, 0.0, 4.0], 30.0).unwrap();
        let (b1, b2, b3) = axes(pi, pj, f.m.frames[nf].angle).unwrap();
        let r = Xform::mirror(plane);
        assert!(near(b1, r.vector(a1)) && near(b2, r.vector(a2)) && near(b3, scale(r.vector(a3), -1.0)));
        assert!(near(cross(b1, b2), b3));
        let loads: Vec<_> = f.m.frame_loads.iter().filter(|l| l.frame == nf).map(|l| l.kind.clone()).collect();
        assert!(loads.iter().any(|k| matches!(k, FrameLoadKind::Distributed { direction: LoadDirection::GlobalX, value_start, .. } if *value_start == -5.0)));
        assert!(loads.iter().any(|k| matches!(k, FrameLoadKind::Distributed { direction: LoadDirection::Gravity, value_start, .. } if *value_start == 2.0)));
        assert!(loads.iter().any(|k| matches!(k, FrameLoadKind::Point { direction: LoadDirection::Local3, value, .. } if *value == -4.0)));
        assert_valid(&f.m);
    }

    #[test]
    fn mirror_area_keeps_normal_on_reflected_side() {
        let mut f = fx();
        let js: Vec<JointId> =
            [[1.0, 0.0, 0.0], [3.0, 0.0, 0.0], [3.0, 2.0, 0.0], [1.0, 2.0, 0.0]].iter().map(|&p| f.m.add_joint(p)).collect();
        let a = f.m.add_area(js, f.shell);
        f.m.add_area_load(f.pat, a, AreaLoadKind::Uniform { direction: LoadDirection::GlobalX, value: 3.0 });
        let sel = Selection { areas: BTreeSet::from([a]), ..Default::default() };
        let plane = MirrorPlane { point: [0.0; 3], normal: [1.0, 0.0, 0.0] };
        let out = replicate_mirror(&mut f.m, &sel, plane, &ReplicateOptions::default());
        let na = *out.areas.iter().next().unwrap();
        let pts = f.m.area_points(na);
        let n = cross(sub(pts[1], pts[0]), sub(pts[3], pts[0]));
        assert!(n[2] > 0.0, "reflection across x=0 keeps the +Z normal");
        assert!(f
            .m
            .area_loads
            .iter()
            .any(|l| l.area == na && matches!(l.kind, AreaLoadKind::Uniform { direction: LoadDirection::GlobalX, value } if value == -3.0)));
        assert_eq!(f.m.joints.len(), 8);
        assert_valid(&f.m);
    }

    #[test]
    fn mirror_copies_joint_assignments_and_loads() {
        let mut f = fx();
        let j = f.m.add_joint([2.0, 1.0, 0.0]);
        f.m.joints[j].restraint = [true, true, true, false, false, false];
        f.m.joints[j].mass = [10.0; 6];
        f.m.add_joint_load(f.pat, j, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        let sel = Selection { joints: BTreeSet::from([j]), ..Default::default() };
        let plane = MirrorPlane { point: [0.0; 3], normal: [1.0, 0.0, 0.0] };
        let out = replicate_mirror(&mut f.m, &sel, plane, &ReplicateOptions::default());
        let nj = *out.joints.iter().next().unwrap();
        assert!(near(f.m.joints[nj].position, [-2.0, 1.0, 0.0]));
        assert_eq!(f.m.joints[nj].restraint, f.m.joints[j].restraint);
        assert_eq!(f.m.joints[nj].mass, [10.0; 6]);
        let l = f.m.joint_loads.iter().find(|l| l.joint == nj).unwrap();
        assert_eq!(l.values, [-1.0, 2.0, 3.0, 4.0, -5.0, -6.0]);
    }

    #[test]
    fn merge_joints_repoints_and_sums() {
        let mut f = fx();
        let a = f.m.add_joint([0.0; 3]);
        let b = f.m.add_joint([5.0, 0.0, 0.0]);
        let c = f.m.add_joint([5.0, 0.0, 0.0]);
        let d = f.m.add_joint([5.0, 5.0, 0.0]);
        let e = f.m.add_joint([5.0, 0.0, 1e-9]);
        let f1 = f.m.add_frame(a, b, f.sec);
        let f2 = f.m.add_frame(c, d, f.sec);
        let f3 = f.m.add_frame(b, c, f.sec); // collapses
        f.m.add_frame_load(f.pat, f3, FrameLoadKind::uniform(LoadDirection::Gravity, 1.0));
        f.m.joints[b].mass = [1.0; 6];
        f.m.joints[c].mass = [2.0; 6];
        f.m.joints[c].spring = [3.0; 6];
        f.m.joints[b].spring = [1.0; 6];
        f.m.joints[c].restraint = [true, false, false, false, false, false];
        f.m.joints[e].restraint = [false, true, false, false, false, false];
        f.m.add_joint_load(f.pat, c, [1.0; 6]);
        let diaph = f.m.diaphragms.insert(crate::shell::Diaphragm { name: "D1".into() });
        f.m.joints[c].diaphragm = Some(diaph);
        let n = merge_joints(&mut f.m, 1e-6);
        assert_eq!(n, 2);
        assert_eq!(f.m.joints.len(), 3);
        assert!(f.m.frames.contains(f1) && f.m.frames.contains(f2) && !f.m.frames.contains(f3));
        assert_eq!(f.m.frames[f2].joint_i, b);
        assert!(f.m.frame_loads.is_empty());
        assert_eq!(f.m.joint_loads[0].joint, b);
        assert_eq!(f.m.joints[b].mass, [3.0; 6]);
        assert_eq!(f.m.joints[b].spring, [4.0; 6]);
        assert_eq!(f.m.joints[b].restraint, [true, true, false, false, false, false]);
        assert_eq!(f.m.joints[b].diaphragm, Some(diaph));
        assert_valid(&f.m);
    }

    #[test]
    fn merge_collapses_quad_to_triangle() {
        let mut f = fx();
        let p: Vec<JointId> =
            [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0], [2.0, 2.0, 0.0]].iter().map(|&p| f.m.add_joint(p)).collect();
        let a = f.m.add_area(p, f.shell);
        assert_eq!(merge_joints(&mut f.m, 1e-6), 1);
        assert_eq!(f.m.areas[a].joints.len(), 3);
        assert_valid(&f.m);
    }

    #[test]
    fn move_objects_connects_to_existing() {
        let mut f = fx();
        let c1 = f.m.add_frame_between([0.0; 3], [0.0, 0.0, 3.0], f.sec);
        let b = f.m.add_frame_between([0.0, 0.0, 3.0], [4.0, 0.0, 3.0], f.sec);
        let lone = f.m.add_frame_between([10.0, 0.0, 0.0], [10.0, 0.0, 3.0], f.sec);
        let sel = Selection { frames: BTreeSet::from([lone]), ..Default::default() };
        let merged = move_objects(&mut f.m, &sel, [-5.0, 0.0, 0.0]);
        assert_eq!(merged, 0); // now at x = 5, nothing coincident
        let merged = move_objects(&mut f.m, &sel, [-5.0, 0.0, 0.0]);
        assert_eq!(merged, 2);
        assert_eq!(f.m.joints.len(), 3);
        assert!(f.m.frames.contains(c1) && f.m.frames.contains(b) && f.m.frames.contains(lone));
        assert_eq!(f.m.frames[lone].joint_i, f.m.frames[c1].joint_i);
        assert_valid(&f.m);
    }

    #[test]
    fn divide_frame_into_four_preserves_loads() {
        let mut f = fx();
        let fr = f.m.add_frame_between([0.0; 3], [8.0, 0.0, 0.0], f.sec);
        f.m.add_frame_load(f.pat, fr, FrameLoadKind::Distributed { direction: LoadDirection::Gravity, start: 0.1, end: 0.9, value_start: 2.0, value_end: 10.0 });
        f.m.add_frame_load(f.pat, fr, FrameLoadKind::Point { direction: LoadDirection::Gravity, at: 0.3, value: 9.0 });
        // Exact total: 0.5 * (2 + 10) * 0.8 * 8 = 38.4
        let parts = divide_frame(&mut f.m, fr, 4);
        assert_eq!(parts.len(), 4);
        assert_eq!(f.m.frames.len(), 4);
        assert_eq!(f.m.joints.len(), 5);
        for (k, p) in parts.iter().enumerate() {
            let (a, b) = f.m.frame_endpoints(*p);
            assert!(near(a, [2.0 * k as f64, 0.0, 0.0]) && near(b, [2.0 * (k + 1) as f64, 0.0, 0.0]), "{k}");
        }
        let total: f64 = f
            .m
            .frame_loads
            .iter()
            .filter_map(|l| match l.kind {
                FrameLoadKind::Distributed { start, end, value_start, value_end, .. } => {
                    Some(0.5 * (value_start + value_end) * (end - start) * f.m.frame_length(l.frame))
                }
                _ => None,
            })
            .sum();
        assert!((total - 38.4).abs() < 1e-9, "{total}");
        let points: Vec<f64> = f
            .m
            .frame_loads
            .iter()
            .filter_map(|l| match l.kind {
                FrameLoadKind::Point { at, .. } => {
                    let (a, _) = f.m.frame_endpoints(l.frame);
                    Some(a[0] + at * f.m.frame_length(l.frame))
                }
                _ => None,
            })
            .collect();
        assert_eq!(points.len(), 1);
        assert!((points[0] - 2.4).abs() < 1e-9);
        assert_valid(&f.m);
    }

    #[test]
    fn divide_at_crossing_and_existing_joint() {
        let mut f = fx();
        let d1 = f.m.add_frame_between([0.0; 3], [4.0, 0.0, 4.0], f.sec);
        let d2 = f.m.add_frame_between([4.0, 0.0, 0.0], [0.0, 0.0, 4.0], f.sec);
        let beam = f.m.add_frame_between([0.0, 5.0, 0.0], [6.0, 5.0, 0.0], f.sec);
        f.m.add_joint([3.0, 5.0, 0.0]);
        let sel = BTreeSet::from([d1, d2, beam]);
        let created = divide_frames_at_intersections(&mut f.m, &sel);
        assert_eq!(created.len(), 3);
        assert_eq!(f.m.frames.len(), 6);
        let center = f.m.joint_at([2.0, 0.0, 2.0], 1e-9).unwrap();
        assert_eq!(f.m.frames.values().filter(|fr| fr.joint_i == center || fr.joint_j == center).count(), 4);
        let total: f64 = f.m.frames.ids().map(|x| f.m.frame_length(x)).sum();
        assert!((total - (2.0 * 32f64.sqrt() + 6.0)).abs() < 1e-9);
        assert_valid(&f.m);
        // Running again changes nothing.
        let sel = all_frames(&f.m).frames;
        assert!(divide_frames_at_intersections(&mut f.m, &sel).is_empty());
    }

    /// Resultant of every frame load in `pattern` on frames along global X from
    /// x = 0: (distributed force, its moment about x = 0, point force, its
    /// moment, temperature sum per frame-metre).
    fn load_resultants(m: &Model) -> (f64, f64, f64, f64, f64) {
        let mut r = (0.0, 0.0, 0.0, 0.0, 0.0);
        for l in &m.frame_loads {
            let (a, _) = m.frame_endpoints(l.frame);
            let len = m.frame_length(l.frame);
            match l.kind {
                FrameLoadKind::Distributed { start, end, value_start: w0, value_end: w1, .. } => {
                    let (x0, x1) = (a[0] + start * len, a[0] + end * len);
                    let h = x1 - x0;
                    r.0 += 0.5 * (w0 + w1) * h;
                    // ∫ w(x)·x dx for a linear w over [x0, x1].
                    r.1 += h * (w0 * (2.0 * x0 + x1) + w1 * (x0 + 2.0 * x1)) / 6.0;
                }
                FrameLoadKind::Point { at, value, .. } => {
                    r.2 += value;
                    r.3 += value * (a[0] + at * len);
                }
                FrameLoadKind::Temperature { delta } => r.4 += delta * len,
            }
        }
        r
    }

    #[test]
    fn join_restores_divided_frame_and_conserves_loads() {
        let mut f = fx();
        let fr = f.m.add_frame_between([0.0; 3], [8.0, 0.0, 0.0], f.sec);
        f.m.frames[fr].releases.i = [false, false, false, false, true, true];
        f.m.frames[fr].offsets = crate::model::EndOffsets { i: 0.2, j: 0.3, rigid_factor: 0.5 };
        let g = LoadDirection::Gravity;
        f.m.add_frame_load(f.pat, fr, FrameLoadKind::Distributed { direction: g, start: 0.1, end: 0.9, value_start: 2.0, value_end: 10.0 });
        f.m.add_frame_load(f.pat, fr, FrameLoadKind::uniform(g, 4.0));
        f.m.add_frame_load(f.pat, fr, FrameLoadKind::Point { direction: g, at: 0.3, value: 9.0 });
        f.m.add_frame_load(f.pat, fr, FrameLoadKind::Point { direction: g, at: 0.5, value: 5.0 });
        f.m.add_frame_load(f.pat, fr, FrameLoadKind::Temperature { delta: 25.0 });
        let before = load_resultants(&f.m);
        let parts = divide_frame(&mut f.m, fr, 4);
        assert_eq!(f.m.frames.len(), 4);
        let divided = load_resultants(&f.m);
        let removed = join_collinear_frames(&mut f.m, &parts.iter().copied().collect());
        assert_eq!(removed, 3);
        assert_eq!(f.m.frames.len(), 1);
        assert_eq!(f.m.joints.len(), 2, "interior joints are removed");
        let joined = &f.m.frames[fr];
        assert!((f.m.frame_length(fr) - 8.0).abs() < 1e-12);
        assert_eq!(joined.releases.i, [false, false, false, false, true, true]);
        assert_eq!(joined.releases.j, [false; 6]);
        assert_eq!(joined.offsets, crate::model::EndOffsets { i: 0.2, j: 0.3, rigid_factor: 0.5 });
        let after = load_resultants(&f.m);
        for (x, y, z) in [(before.0, divided.0, after.0), (before.1, divided.1, after.1), (before.2, divided.2, after.2), (before.3, divided.3, after.3), (before.4, divided.4, after.4)] {
            assert!((x - y).abs() < 1e-9 && (x - z).abs() < 1e-9, "{x} {y} {z}");
        }
        // The split pieces of each distributed load become one load again.
        let dist: Vec<_> = f.m.frame_loads.iter().filter(|l| matches!(l.kind, FrameLoadKind::Distributed { .. })).collect();
        assert_eq!(dist.len(), 2);
        assert_eq!(f.m.frame_loads.len(), 5);
        let trapezoid = dist
            .iter()
            .find_map(|l| match l.kind {
                FrameLoadKind::Distributed { start, end, value_start, value_end, .. } if value_start != value_end => {
                    Some((start, end, value_start, value_end))
                }
                _ => None,
            })
            .unwrap();
        let (s, e, w0, w1) = trapezoid;
        assert!((s - 0.1).abs() < 1e-12 && (e - 0.9).abs() < 1e-12 && (w0 - 2.0).abs() < 1e-9 && (w1 - 10.0).abs() < 1e-9);
        assert_valid(&f.m);
    }

    #[test]
    fn join_respects_releases_sections_and_used_joints() {
        let mut f = fx();
        let a = f.m.add_frame_between([0.0; 3], [2.0, 0.0, 0.0], f.sec);
        let b = f.m.add_frame_between([2.0, 0.0, 0.0], [4.0, 0.0, 0.0], f.sec);
        let c = f.m.add_frame_between([4.0, 0.0, 0.0], [6.0, 0.0, 0.0], f.sec);
        let d = f.m.add_frame_between([6.0, 0.0, 0.0], [8.0, 0.0, 0.0], f.sec);
        // A support under the second joint: kept (the analysis connects it).
        let j2 = f.m.joint_at([2.0, 0.0, 0.0], 1e-9).unwrap();
        f.m.joints[j2].restraint = [false, false, true, false, false, false];
        // An interior release between c and d blocks that join.
        f.m.frames[c].releases.j[5] = true;
        let n = join_collinear_frames(&mut f.m, &BTreeSet::from([a, b, c, d]));
        assert_eq!(n, 2);
        assert_eq!(f.m.frames.len(), 2);
        assert!(f.m.joints.contains(j2));
        assert!((f.m.frame_length(a) - 6.0).abs() < 1e-12);
        assert!(f.m.frames[a].releases.j[5]);
        assert!(f.m.frames.contains(d));
        assert_eq!(f.m.joints.len(), 4);

        // A different section, or a non-collinear or reversed frame, is not joined.
        let mut f = fx();
        let other = f.m.sections.insert(FrameSection::new("C", f.m.sections[f.sec].material, SectionShape::Rectangle { depth: 0.4, width: 0.4 }));
        let p = f.m.add_frame_between([0.0; 3], [2.0, 0.0, 0.0], f.sec);
        let q = f.m.add_frame_between([2.0, 0.0, 0.0], [4.0, 0.0, 0.0], other);
        let r = f.m.add_frame_between([4.0, 0.0, 0.0], [6.0, 0.0, 1.0], other);
        let s = f.m.add_frame_between([8.0, 0.0, 2.0], [6.0, 0.0, 1.0], other);
        assert_eq!(join_collinear_frames(&mut f.m, &BTreeSet::from([p, q, r, s])), 0);
        assert_eq!(f.m.frames.len(), 4);
    }

    #[test]
    fn join_stops_where_selected_members_meet_and_keeps_slab_joints() {
        let mut f = fx();
        // Two collinear beams with a column below their common joint.
        let b1 = f.m.add_frame_between([0.0, 0.0, 3.0], [4.0, 0.0, 3.0], f.sec);
        let b2 = f.m.add_frame_between([4.0, 0.0, 3.0], [8.0, 0.0, 3.0], f.sec);
        let col = f.m.add_frame_between([4.0, 0.0, 0.0], [4.0, 0.0, 3.0], f.sec);
        // Everything selected: the column ends at the joint, so it stays a boundary.
        assert_eq!(join_collinear_frames(&mut f.m, &BTreeSet::from([b1, b2, col])), 0);
        // Only the beams selected: they are joined across the column, which stays.
        assert_eq!(join_collinear_frames(&mut f.m, &BTreeSet::from([b1, b2])), 1);
        assert!(f.m.frame_endpoints(b1).1 == [8.0, 0.0, 3.0]);
        assert!(f.m.joint_at([4.0, 0.0, 3.0], 1e-9).is_some());

        // A slab divided with its edge beam split, then joined: the mesh joints stay.
        let mut f = fx();
        let js: Vec<JointId> = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 3.0, 0.0], [0.0, 3.0, 0.0]].iter().map(|&p| f.m.add_joint(p)).collect();
        let area = f.m.add_area(js.clone(), f.shell);
        let beam = f.m.add_frame(js[0], js[1], f.sec);
        f.m.add_frame_load(f.pat, beam, FrameLoadKind::uniform(LoadDirection::Gravity, 3.0));
        mesh::divide_area_with(&mut f.m, area, 4, 3, true);
        assert_eq!(f.m.frames.len(), 4);
        let joints = f.m.joints.len();
        let all = all_frames(&f.m).frames;
        assert_eq!(join_collinear_frames(&mut f.m, &all), 3);
        assert_eq!(f.m.frames.len(), 1);
        assert_eq!(f.m.joints.len(), joints);
        assert_eq!(f.m.frame_loads.len(), 1);
        assert_valid(&f.m);
    }

    #[test]
    fn extrude_joints_makes_columns() {
        let mut f = fx();
        let js: BTreeSet<JointId> =
            [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [8.0, 0.0, 0.0]].iter().map(|&p| f.m.add_joint(p)).collect();
        let out = extrude_joints_to_frames(&mut f.m, &js, [0.0, 0.0, 3.0], 2, f.sec);
        assert_eq!(out.len(), 6);
        assert_eq!(f.m.joints.len(), 9);
        assert!(f.m.joint_at([4.0, 0.0, 6.0], 1e-9).is_some());
        assert_valid(&f.m);
    }

    #[test]
    fn extrude_frames_makes_ccw_quads() {
        let mut f = fx();
        let a = f.m.add_frame_between([0.0; 3], [4.0, 0.0, 0.0], f.sec);
        let b = f.m.add_frame_between([4.0, 0.0, 0.0], [8.0, 0.0, 0.0], f.sec);
        let frames = BTreeSet::from([a, b]);
        let areas = extrude_frames_to_areas(&mut f.m, &frames, [0.0, 4.0, 0.0], 1, f.shell);
        assert_eq!(areas.len(), 2);
        assert_eq!(f.m.joints.len(), 6);
        let p = f.m.area_points(areas[0]);
        assert!(near(p[0], [0.0; 3]) && near(p[1], [4.0, 0.0, 0.0]) && near(p[2], [4.0, 4.0, 0.0]) && near(p[3], [0.0, 4.0, 0.0]));
        for a in &areas {
            let p = f.m.area_points(*a);
            let n = cross(sub(p[1], p[0]), sub(p[3], p[0]));
            assert!(n[2] > 0.0);
            assert!((polygon_area(&p) - 16.0).abs() < 1e-9);
        }
        let none = extrude_frames_to_areas(&mut f.m, &frames, [1.0, 0.0, 0.0], 1, f.shell);
        assert!(none.is_empty());
        assert_valid(&f.m);
    }

    #[test]
    fn delete_objects_removes_everything_selected() {
        let mut f = fx();
        let sel = portal(&mut f);
        let del = Selection {
            frames: BTreeSet::from([*sel.frames.iter().next().unwrap()]),
            joints: BTreeSet::from([f.m.joint_at([4.0, 0.0, 3.0], 1e-9).unwrap()]),
            ..Default::default()
        };
        delete_objects(&mut f.m, &del);
        assert_eq!(f.m.joints.len(), 3);
        assert_eq!(f.m.frames.len(), 0); // the joint took its two frames with it
        assert_valid(&f.m);
    }
}
