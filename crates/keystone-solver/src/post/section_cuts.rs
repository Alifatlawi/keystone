//! Section cut forces: the resultant of the internal forces crossing a cut
//! (definitions in [`keystone_core::model::section_cuts`]).
//!
//! A cut is first resolved against the model into *contributions*
//! ([`CutGeometry`]), then evaluated on any static result:
//! * a frame cut at one of its ends takes the section forces of that end
//!   station (exact: the forces the frame exerts on the joint);
//! * a frame crossed between its ends takes the section forces at the
//!   crossing point: P, V2, V3 and T interpolated linearly between the
//!   neighbouring output stations and the moments carried on from the
//!   nearer station below by the shear (M3' = −V2, M2' = V3, trapezoidal
//!   rule), exact for loads that are uniform between stations (stations sit
//!   at every point load and load end);
//! * an area cut at its joints (a cut joint of a group, or corners lying in a
//!   cut plane with the rest of the area on the summed side) adds the forces
//!   it exerts on those joints (its nodal forces: exact, like a frame end);
//! * an area crossed between its joints adds the integral of its stress
//!   resultants over the crossing segment: the traction N·n, V·n and the
//!   moment M·n on the face whose normal n (in the area's plane, across the
//!   segment) points into the summed side, with the resultants interpolated
//!   from the area's corner values (bilinear) and a three-point Gauss rule.
//!   Shell stress resultants are recovered values, so this is the RFEM
//!   result-section approach: close to, not exactly in, equilibrium (a
//!   bending moment varying along the cut direction is represented by its
//!   element mean). Cuts along element edges are exact.
//!
//! * a joint constraint with joints on both sides of a plane cut (a rigid
//!   link across it) adds the force it passes from the summed side to the
//!   rest: minus the sum of its constraint forces on the summed side's
//!   joints ([`crate::StaticResult::constraint_forces`]; Local constraints,
//!   whose forces balance only in each joint's own axes, are left out);
//! * a rigid floor diaphragm with nodes on both sides of a plane cut adds,
//!   in the same way, minus the sum of its forces on the summed side's nodes
//!   (model joints and mesh joints of areas on the floor,
//!   [`crate::StaticResult::diaphragm_forces`]): a rigid floor passes its
//!   in-plane forces through the constraint, not through the slab (whose
//!   membrane forces are zero under a rigid motion), so a vertical cut
//!   through it would miss them otherwise. Group cuts do not include them.
//!
//! Joint loads exactly at the cut are not internal forces and are not part
//! of a cut.
//!
//! [`cut_forces`] evaluates a cut for a load case or combination: static
//! cases directly, response spectrum cases mode by mode combined with the
//! case's own modal and directional rules, and combinations with the
//! combination rules applied to the cut's components (so envelopes are
//! envelopes of the cut force, not of the member forces). Time history cases
//! keep only envelopes of the member forces, so their cut forces (and
//! combinations that include them) are not available.

use crate::elements::frame::local_axes;
use crate::elements::shell::shell_axes;
use crate::results::{AnalysisMesh, AnalysisResults, CaseResult, MeshNodeId, StaticResult};
use keystone_core::model::storeys::levels::level_tolerance;
use keystone_core::*;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

type V3 = [f64; 3];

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
fn lerp(a: V3, b: V3, t: f64) -> V3 {
    add(a, scale(sub(b, a), t))
}

/// One part of a cut.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Contribution {
    /// A frame cut at distance `x` from its joint i; `toward_j` when the
    /// summed side lies towards joint j.
    Frame { frame: FrameId, x: f64, toward_j: bool, point: V3 },
    /// An area element cut at one of its corners (exact: its nodal force,
    /// entry `slot` of [`crate::AreaResult::nodal`]); `reverse` reports the
    /// opposite sign.
    AreaJoint { area: AreaId, slot: usize, reverse: bool, point: V3 },
    /// An area element crossed along the segment `a`–`b` (`element`: the
    /// mesh element of a meshed area); `normal` (unit, in the element's
    /// plane) points into the summed side; `corners` are the element's.
    Area { area: AreaId, element: Option<usize>, corners: Vec<V3>, a: V3, b: V3, normal: V3 },
    /// A joint on the summed side of a joint constraint that crosses the
    /// cut: minus its constraint force (what the constraint passes on to the
    /// rest).
    Constraint { constraint: ConstraintId, joint: JointId, point: V3 },
    /// A node on the summed side of a rigid floor diaphragm that crosses the
    /// cut: minus the diaphragm's force on it.
    Diaphragm { diaphragm: DiaphragmId, node: MeshNodeId, point: V3 },
}

impl Contribution {
    /// Where the contribution is drawn and labelled: the frame's cut point,
    /// the joint, or the middle of the area segment.
    pub fn point(&self) -> V3 {
        match self {
            Self::Frame { point, .. } | Self::AreaJoint { point, .. } | Self::Constraint { point, .. } | Self::Diaphragm { point, .. } => *point,
            Self::Area { a, b, .. } => lerp(*a, *b, 0.5),
        }
    }
}

/// A cut resolved against the model.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CutGeometry {
    pub contributions: Vec<Contribution>,
    /// Point the moments are taken about.
    pub origin: V3,
    /// Rows: the cut's axes 1, 2, 3 in global components.
    pub axes: [[f64; 3]; 3],
    /// How areas were summed, objects left out, …
    pub notes: Vec<String>,
}

/// The analysis elements of an area: the area itself, or the elements of its
/// analysis mesh.
struct Element {
    /// Mesh element index (`None`: the area is one element).
    index: Option<usize>,
    points: Vec<V3>,
    /// Model joint at each corner (`None` for a joint the mesher made).
    joints: Vec<Option<JointId>>,
    /// Index of each corner's nodal force in [`crate::AreaResult::nodal`].
    slots: Vec<usize>,
}

fn elements(model: &Model, mesh: &AnalysisMesh, area: AreaId) -> Vec<Element> {
    match mesh.areas.get(&area) {
        None => {
            let a = &model.areas[area];
            vec![Element { index: None, points: model.area_points(area), joints: a.joints.iter().map(|&j| Some(j)).collect(), slots: (0..a.joints.len()).collect() }]
        }
        Some(m) => (0..m.elements.len())
            .map(|e| {
                let n = if m.is_triangle(e) { 3 } else { 4 };
                let nodes = &m.elements[e][..n];
                Element {
                    index: Some(e),
                    points: m.element_points(e),
                    joints: nodes
                        .iter()
                        .map(|&k| match m.nodes[k as usize] {
                            MeshNodeId::Joint(j) => Some(j),
                            MeshNodeId::Generated(_) => None,
                        })
                        .collect(),
                    slots: (0..n).map(|k| 4 * e + k).collect(),
                }
            })
            .collect(),
    }
}

/// Resolves `cut` against `model` and the analysis mesh of its meshed areas
/// (see [`crate::analysis_mesh`]; empty when no area is meshed).
pub fn prepare(model: &Model, mesh: &AnalysisMesh, cut: &SectionCut) -> Result<CutGeometry, String> {
    let mut notes = Vec::new();
    let contributions = match &cut.definition {
        CutDefinition::Group { group, reverse } => by_group(model, mesh, *group, *reverse)?,
        CutDefinition::Plane { point, normal, negative, limit } => by_plane(model, mesh, *point, *normal, *negative, limit.as_ref(), &mut notes)?,
    };
    if contributions.is_empty() {
        return Err("The cut passes through no frame or area.".into());
    }
    let origin = match cut.origin {
        CutOrigin::Point(p) => p,
        CutOrigin::Centroid => {
            let n = contributions.len() as f64;
            scale(contributions.iter().fold([0.0; 3], |s, c| add(s, c.point())), 1.0 / n)
        }
    };
    Ok(CutGeometry { contributions, origin, axes: cut.axes.rows(), notes })
}

fn by_group(model: &Model, mesh: &AnalysisMesh, group: GroupId, reverse: bool) -> Result<Vec<Contribution>, String> {
    let g = model.groups.get(group).ok_or("The cut's group was deleted.")?;
    let objects = model.group_objects(group);
    let joints = &objects.joints;
    if joints.is_empty() {
        return Err(format!("Group {} has no joints: add the joints at the cut to it.", g.name));
    }
    let tol = model.merge_tolerance();
    let mut out = Vec::new();
    for f in model.group_frames(group) {
        let frame = &model.frames[f];
        let (pi, pj) = model.frame_endpoints(f);
        if joints.contains(&frame.joint_i) {
            out.push(Contribution::Frame { frame: f, x: 0.0, toward_j: !reverse, point: pi });
        }
        if joints.contains(&frame.joint_j) {
            let x = if model.frame_is_curved(f) { model.frame_length(f) } else { norm(sub(pj, pi)) };
            out.push(Contribution::Frame { frame: f, x, toward_j: reverse, point: pj });
        }
    }
    for &a in &objects.areas {
        // Edges of the area between two cut joints: mesh joints on them are cut too.
        let area = &model.areas[a];
        let n = area.joints.len();
        let edges: Vec<(V3, V3)> = (0..n)
            .filter(|&k| joints.contains(&area.joints[k]) && joints.contains(&area.joints[(k + 1) % n]))
            .map(|k| (model.joints[area.joints[k]].position, model.joints[area.joints[(k + 1) % n]].position))
            .collect();
        let on_cut_edge = |p: V3| {
            edges.iter().any(|&(a, b)| {
                let d = sub(b, a);
                let l2 = dot(d, d);
                let t = if l2 > 0.0 { dot(sub(p, a), d) / l2 } else { 0.0 };
                (0.0..=1.0).contains(&t) && norm(sub(p, lerp(a, b, t))) <= tol
            })
        };
        for el in elements(model, mesh, a) {
            for k in 0..el.points.len() {
                let cut = match el.joints[k] {
                    Some(j) => joints.contains(&j),
                    None => on_cut_edge(el.points[k]),
                };
                if cut {
                    out.push(Contribution::AreaJoint { area: a, slot: el.slots[k], reverse, point: el.points[k] });
                }
            }
        }
    }
    Ok(out)
}

fn by_plane(model: &Model, mesh: &AnalysisMesh, point: V3, normal: V3, negative: bool, limit: Option<&[V3; 2]>, notes: &mut Vec<String>) -> Result<Vec<Contribution>, String> {
    let len = norm(normal);
    if !(len > 0.0) {
        return Err("The cut plane needs a normal direction.".into());
    }
    let side = scale(normal, if negative { -1.0 / len } else { 1.0 / len });
    let tol = level_tolerance(model);
    // Signed distance towards the summed side.
    let dist = |p: V3| dot(sub(p, point), side);
    let within = |p: V3| -> bool {
        let Some([a, b]) = limit else { return true };
        let d = sub(*b, *a);
        let l = norm(d);
        if l <= 0.0 {
            return true;
        }
        let s = dot(sub(p, *a), d) / l;
        s >= -tol && s <= l + tol
    };
    let mut out = Vec::new();
    for (f, _) in model.frames.iter() {
        if model.frame_is_curved(f) {
            // A curved frame may cross the plane anywhere along its segments, more than once.
            let pts = model.frame_points(f);
            let d: Vec<f64> = pts.iter().map(|&p| dist(p)).collect();
            let on = |k: usize| d[k].abs() <= tol;
            let mut x0 = 0.0;
            let last = pts.len() - 1;
            for k in 0..=last {
                if on(k) {
                    // A segment point on the plane: cut there when the frame goes on to the other side.
                    let (before, after) = ((k > 0).then(|| d[k - 1]), (k < last).then(|| d[k + 1]));
                    let off = |v: &f64| v.abs() > tol;
                    let toward_j = match (before.filter(off), after.filter(off)) {
                        // Passing through the plane.
                        (Some(b), Some(n)) => ((b < 0.0) != (n < 0.0)).then_some(n > 0.0),
                        // Starting or ending on it: counted when the frame lies on the summed side.
                        (None, Some(n)) => (n > 0.0).then_some(true),
                        (Some(b), None) => (b > 0.0).then_some(false),
                        (None, None) => None,
                    };
                    if let Some(toward_j) = toward_j.filter(|_| within(pts[k])) {
                        out.push(Contribution::Frame { frame: f, x: x0, toward_j, point: pts[k] });
                    }
                }
                if k < last {
                    let l = norm(sub(pts[k + 1], pts[k]));
                    if !on(k) && !on(k + 1) && (d[k] < 0.0) != (d[k + 1] < 0.0) {
                        let t = d[k] / (d[k] - d[k + 1]);
                        let p = lerp(pts[k], pts[k + 1], t);
                        if within(p) {
                            out.push(Contribution::Frame { frame: f, x: x0 + t * l, toward_j: d[k + 1] > 0.0, point: p });
                        }
                    }
                    x0 += l;
                }
            }
            continue;
        }
        let (pi, pj) = model.frame_endpoints(f);
        let (di, dj) = (dist(pi), dist(pj));
        let (on_i, on_j) = (di.abs() <= tol, dj.abs() <= tol);
        let l = norm(sub(pj, pi));
        let c = if on_i && on_j {
            None
        } else if on_i {
            (dj > 0.0).then_some((0.0, true, pi))
        } else if on_j {
            (di > 0.0).then_some((l, false, pj))
        } else if (di < 0.0) != (dj < 0.0) {
            let t = di / (di - dj);
            Some((t * l, dj > 0.0, lerp(pi, pj, t)))
        } else {
            None
        };
        if let Some((x, toward_j, p)) = c {
            if within(p) {
                out.push(Contribution::Frame { frame: f, x, toward_j, point: p });
            }
        }
    }
    let mut crossed = false;
    for a in model.areas.ids() {
        for el in elements(model, mesh, a) {
            let pts = &el.points;
            let d: Vec<f64> = pts.iter().map(|&p| dist(p)).collect();
            if d.iter().all(|&v| v <= tol) || d.iter().all(|&v| v > tol) {
                // In the plane, on the other side, or wholly on the summed side.
                continue;
            }
            if d.iter().all(|&v| v >= -tol) {
                // On the summed side, touching the plane at corners: its forces there.
                for (k, _) in d.iter().enumerate().filter(|(_, v)| v.abs() <= tol) {
                    if within(pts[k]) {
                        out.push(Contribution::AreaJoint { area: a, slot: el.slots[k], reverse: false, point: pts[k] });
                    }
                }
                continue;
            }
            let n = pts.len();
            let mut cuts: Vec<V3> = Vec::new();
            for k in 0..n {
                if d[k].abs() <= tol {
                    cuts.push(pts[k]);
                }
                let (d0, d1) = (d[k], d[(k + 1) % n]);
                if d0.abs() > tol && d1.abs() > tol && (d0 < 0.0) != (d1 < 0.0) {
                    cuts.push(lerp(pts[k], pts[(k + 1) % n], d0 / (d0 - d1)));
                }
            }
            // The two cut points farthest apart (a convex element meets a plane in one segment).
            let mut best: Option<(V3, V3, f64)> = None;
            for (i, &p) in cuts.iter().enumerate() {
                for &q in &cuts[i + 1..] {
                    let l = norm(sub(q, p));
                    if best.is_none_or(|b| l > b.2) {
                        best = Some((p, q, l));
                    }
                }
            }
            let Some((mut pa, mut pb, l)) = best.filter(|b| b.2 > tol) else { continue };
            let Some(rot) = shell_axes(pts) else { continue };
            let e3 = [rot[(2, 0)], rot[(2, 1)], rot[(2, 2)]];
            let t = scale(sub(pb, pa), 1.0 / l);
            // The side direction within the element's plane, across the segment.
            let mut nrm = sub(side, scale(e3, dot(side, e3)));
            nrm = sub(nrm, scale(t, dot(nrm, t)));
            let nl = norm(nrm);
            if nl <= 1e-9 {
                continue;
            }
            nrm = scale(nrm, 1.0 / nl);
            if let Some([la, lb]) = limit {
                let dir = sub(*lb, *la);
                let ll = norm(dir);
                if ll > 0.0 {
                    let s = |p: V3| dot(sub(p, *la), dir) / ll;
                    let (sa, sb) = (s(pa), s(pb));
                    let (lo, hi) = (-tol, ll + tol);
                    if sa.max(sb) < lo || sa.min(sb) > hi {
                        continue;
                    }
                    if (sb - sa).abs() > 0.0 {
                        let clip = |v: f64| ((v - sa) / (sb - sa)).clamp(0.0, 1.0);
                        let (t0, t1) = (clip(lo.max(sa.min(sb))), clip(hi.min(sa.max(sb))));
                        let (q0, q1) = (lerp(pa, pb, t0), lerp(pa, pb, t1));
                        if norm(sub(q1, q0)) <= tol {
                            continue;
                        }
                        pa = q0;
                        pb = q1;
                    }
                }
            }
            crossed = true;
            out.push(Contribution::Area { area: a, element: el.index, corners: el.points.clone(), a: pa, b: pb, normal: nrm });
        }
    }
    if crossed {
        notes.push("Area elements crossed between their corners are summed from their stress resultants along the cut (recovered values: close to, not exactly in, equilibrium); elements cut at their corners are exact.".into());
    }
    // Joint constraints with joints on both sides: the force they pass across.
    for (cid, c) in model.constraints.iter() {
        if matches!(c.kind, ConstraintKind::Local { .. }) {
            continue;
        }
        let joints = model.constraint_joints(cid);
        let summed: Vec<JointId> = joints.iter().copied().filter(|&j| dist(model.joints[j].position) > tol).collect();
        if summed.is_empty() || summed.len() == joints.len() {
            continue;
        }
        let rest: Vec<V3> = joints.iter().filter(|j| !summed.contains(j)).map(|&j| model.joints[j].position).collect();
        if !rest.iter().chain(summed.iter().map(|&j| &model.joints[j].position)).any(|&p| within(p)) {
            continue;
        }
        for j in summed {
            out.push(Contribution::Constraint { constraint: cid, joint: j, point: model.joints[j].position });
        }
        notes.push(format!("Joint constraint {} crosses the cut: the force it passes across is included.", c.name));
    }
    // Rigid floor diaphragms with nodes on both sides, mesh joints included.
    let mut floors: BTreeMap<DiaphragmId, Vec<(MeshNodeId, V3)>> = BTreeMap::new();
    for (id, j) in model.joints.iter() {
        if let Some(d) = j.diaphragm {
            floors.entry(d).or_default().push((MeshNodeId::Joint(id), j.position));
        }
    }
    let mut seen = BTreeSet::new();
    for (&aid, ma) in &mesh.areas {
        // Mesh joints get the diaphragm all corners of their area share (first area wins).
        let corners = &model.areas[aid].joints;
        let Some(d) = corners.first().and_then(|&j| model.joints[j].diaphragm) else { continue };
        if !corners.iter().all(|&j| model.joints[j].diaphragm == Some(d)) {
            continue;
        }
        for (k, &node) in ma.nodes.iter().enumerate() {
            if matches!(node, MeshNodeId::Generated(_)) && seen.insert(node) {
                floors.entry(d).or_default().push((node, ma.positions[k]));
            }
        }
    }
    for (d, nodes) in floors {
        let summed: Vec<&(MeshNodeId, V3)> = nodes.iter().filter(|(_, p)| dist(*p) > tol).collect();
        if summed.is_empty() || summed.len() == nodes.len() || !nodes.iter().any(|(_, p)| within(*p)) {
            continue;
        }
        for &&(node, point) in &summed {
            out.push(Contribution::Diaphragm { diaphragm: d, node, point });
        }
        notes.push(format!("Diaphragm {} crosses the cut: the force the rigid floor passes across is included.", model.diaphragms.name_of(d)));
    }
    Ok(out)
}

/// Section forces [P, V2, V3, T, M2, M3] of a frame result at `x` (see the
/// module notes for points between stations).
fn frame_forces_at(r: &crate::results::FrameResult, x: f64, length: f64) -> Option<[f64; 6]> {
    let st = &r.stations;
    if st.is_empty() || r.forces.len() != st.len() {
        return None;
    }
    let eps = 1e-9 * length.max(1e-9);
    if x <= st[0] + eps {
        return Some(r.forces[0]);
    }
    let last = st.len() - 1;
    if x >= st[last] - eps {
        return Some(r.forces[last]);
    }
    let b = st.iter().position(|&s| s > x - eps)?;
    if (st[b] - x).abs() <= eps {
        return Some(r.forces[b]);
    }
    let a = b - 1;
    let (fa, fb) = (r.forces[a], r.forces[b]);
    let t = (x - st[a]) / (st[b] - st[a]);
    let mut f = [0.0; 6];
    for k in 0..4 {
        f[k] = fa[k] + t * (fb[k] - fa[k]);
    }
    let dx = x - st[a];
    f[4] = fa[4] + dx * 0.5 * (fa[2] + f[2]);
    f[5] = fa[5] - dx * 0.5 * (fa[1] + f[1]);
    Some(f)
}

/// Shape function values of a 3- or 4-joint area at point `p` (in its plane).
pub(crate) fn area_weights(pts: &[V3], rot: &nalgebra::Matrix3<f64>, p: V3) -> Vec<f64> {
    let n = pts.len();
    if n != 4 {
        return vec![1.0 / n as f64; n];
    }
    let local = |q: V3| -> [f64; 2] {
        let v = nalgebra::Vector3::from(q);
        let l = rot * v;
        [l.x, l.y]
    };
    let xy: Vec<[f64; 2]> = pts.iter().map(|&q| local(q)).collect();
    let target = local(p);
    const XI: [(f64, f64); 4] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let shape = |xi: f64, eta: f64| -> [f64; 4] { std::array::from_fn(|k| 0.25 * (1.0 + XI[k].0 * xi) * (1.0 + XI[k].1 * eta)) };
    let (mut xi, mut eta) = (0.0, 0.0);
    for _ in 0..20 {
        let nv = shape(xi, eta);
        let x: [f64; 2] = std::array::from_fn(|c| (0..4).map(|k| nv[k] * xy[k][c]).sum());
        let r = [target[0] - x[0], target[1] - x[1]];
        // Jacobian d(x, y)/d(xi, eta).
        let mut j = [[0.0; 2]; 2];
        for k in 0..4 {
            let dxi = 0.25 * XI[k].0 * (1.0 + XI[k].1 * eta);
            let deta = 0.25 * XI[k].1 * (1.0 + XI[k].0 * xi);
            for c in 0..2 {
                j[c][0] += dxi * xy[k][c];
                j[c][1] += deta * xy[k][c];
            }
        }
        let det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
        if det.abs() <= f64::MIN_POSITIVE {
            break;
        }
        let dxi = (j[1][1] * r[0] - j[0][1] * r[1]) / det;
        let deta = (-j[1][0] * r[0] + j[0][0] * r[1]) / det;
        xi += dxi;
        eta += deta;
        if dxi.abs() + deta.abs() < 1e-13 {
            break;
        }
    }
    shape(xi.clamp(-1.0, 1.0), eta.clamp(-1.0, 1.0)).to_vec()
}

impl CutGeometry {
    /// Resultant [F1, F2, F3, M1, M2, M3] in the cut's axes, moments about its
    /// origin, for one static result.
    pub fn evaluate(&self, model: &Model, r: &StaticResult) -> [f64; 6] {
        let (mut force, mut moment) = ([0.0; 3], [0.0; 3]);
        let mut push = |p: V3, f: V3, m: V3| {
            force = add(force, f);
            moment = add(moment, add(m, cross(sub(p, self.origin), f)));
        };
        for c in &self.contributions {
            match c {
                Contribution::Frame { frame, x, toward_j, point } => {
                    let (Some(fr), Some(obj)) = (r.frames.get(frame), model.frames.get(*frame)) else { continue };
                    let (pi, pj) = model.frame_endpoints(*frame);
                    let (length, rot) = if model.frame_is_curved(*frame) {
                        // The segment the forces at `x` belong to (at a segment
                        // point, the following one, as the stations are).
                        let length = model.frame_length(*frame);
                        let (_, k) = model.frame_point_at(*frame, (*x + 1e-9 * length).min(length));
                        let (a, b, angle) = model.frame_segments(*frame)[k];
                        (length, local_axes(a, b, angle))
                    } else {
                        (norm(sub(pj, pi)), local_axes(pi, pj, obj.angle))
                    };
                    let (Some(s), Some(rot)) = (frame_forces_at(fr, *x, length), rot) else { continue };
                    let sign = if *toward_j { 1.0 } else { -1.0 };
                    let to_global = |a: f64, b: f64, c: f64| -> V3 {
                        let v = rot.transpose() * nalgebra::Vector3::new(a, b, c);
                        [v.x * sign, v.y * sign, v.z * sign]
                    };
                    push(*point, to_global(s[0], s[1], s[2]), to_global(s[3], s[4], s[5]));
                }
                Contribution::Constraint { joint, point, .. } => {
                    let Some(f) = r.constraint_forces.get(joint) else { continue };
                    push(*point, [-f[0], -f[1], -f[2]], [-f[3], -f[4], -f[5]]);
                }
                Contribution::Diaphragm { node, point, .. } => {
                    let Some(f) = r.diaphragm_forces.get(node) else { continue };
                    push(*point, [-f[0], -f[1], -f[2]], [-f[3], -f[4], -f[5]]);
                }
                Contribution::AreaJoint { area, slot, reverse, point } => {
                    let Some(f) = r.areas.get(area).and_then(|ar| ar.nodal.get(*slot)) else { continue };
                    // The force on the element at the joint; the element exerts the opposite.
                    let s = if *reverse { 1.0 } else { -1.0 };
                    push(*point, [s * f[0], s * f[1], s * f[2]], [s * f[3], s * f[4], s * f[5]]);
                }
                Contribution::Area { area, element, corners, a, b, normal } => {
                    let Some(ar) = r.areas.get(area) else { continue };
                    let values: &[[f64; 8]] = match element {
                        None => &ar.forces[..],
                        Some(e) => {
                            let Some(v) = ar.mesh.as_ref().and_then(|m| m.forces.get(4 * e..4 * e + 4)) else { continue };
                            v
                        }
                    };
                    let pts = corners;
                    let Some(rot) = shell_axes(pts) else { continue };
                    if values.len() < pts.len() {
                        continue;
                    }
                    let row = |k: usize| -> V3 { [rot[(k, 0)], rot[(k, 1)], rot[(k, 2)]] };
                    let (e1, e2, e3) = (row(0), row(1), row(2));
                    let (n1, n2) = (dot(*normal, e1), dot(*normal, e2));
                    let len = norm(sub(*b, *a));
                    let gauss = [(0.5 - 0.5 * 0.6f64.sqrt(), 5.0 / 18.0), (0.5, 8.0 / 18.0), (0.5 + 0.5 * 0.6f64.sqrt(), 5.0 / 18.0)];
                    for (t, w) in gauss {
                        let p = lerp(*a, *b, t);
                        let wts = area_weights(pts, &rot, p);
                        let v: [f64; 8] = std::array::from_fn(|q| wts.iter().zip(values).map(|(w, f)| w * f[q]).sum());
                        let [f11, f22, f12, m11, m22, m12, v13, v23] = v;
                        let f = add(add(scale(e1, f11 * n1 + f12 * n2), scale(e2, f12 * n1 + f22 * n2)), scale(e3, v13 * n1 + v23 * n2));
                        let m = add(scale(e1, -(m12 * n1 + m22 * n2)), scale(e2, m11 * n1 + m12 * n2));
                        let k = w * len;
                        push(p, scale(f, k), scale(m, k));
                    }
                }
            }
        }
        let ax = self.axes;
        [dot(ax[0], force), dot(ax[1], force), dot(ax[2], force), dot(ax[0], moment), dot(ax[1], moment), dot(ax[2], moment)]
    }
}

/// Maximum and minimum of a cut's components for one source (equal for a
/// static case).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct CutForces {
    pub max: [f64; 6],
    pub min: [f64; 6],
}

/// Cut forces of `source`, or `None` when they are not available (time
/// history cases, combinations that include them, missing results).
pub fn cut_forces(model: &Model, results: &AnalysisResults, geometry: &CutGeometry, source: ResultSource) -> Option<CutForces> {
    let mut memo = BTreeMap::new();
    forces_of(model, results, &|r: &StaticResult| geometry.evaluate(model, r), source, &mut memo, &mut BTreeSet::new())
}

/// Six values that are linear in a static result (`eval`), for `source`:
/// static cases directly, response spectrum cases mode by mode combined by
/// the case's rules, combinations by their rules (as [`cut_forces`]).
pub fn linear_response(model: &Model, results: &AnalysisResults, eval: &dyn Fn(&StaticResult) -> [f64; 6], source: ResultSource) -> Option<CutForces> {
    let mut memo = BTreeMap::new();
    forces_of(model, results, eval, source, &mut memo, &mut BTreeSet::new())
}

fn forces_of(
    model: &Model,
    results: &AnalysisResults,
    g: &dyn Fn(&StaticResult) -> [f64; 6],
    source: ResultSource,
    memo: &mut BTreeMap<ResultSource, Option<CutForces>>,
    visiting: &mut BTreeSet<ComboId>,
) -> Option<CutForces> {
    if let Some(f) = memo.get(&source) {
        return *f;
    }
    let out = match source {
        ResultSource::Case(id) => match results.cases.get(&id)? {
            CaseResult::Static(s) => {
                let v = g(s);
                Some(CutForces { max: v, min: v })
            }
            CaseResult::Spectrum(s) => {
                let case = model.cases.get(id)?;
                let LoadCaseKind::ResponseSpectrum { modal_case, .. } = &case.kind else { return None };
                let modal = results.modal(*modal_case)?;
                let shapes: Vec<Vec<f64>> = modal.modes.iter().map(|m| g(&m.shape).to_vec()).collect();
                // The case's scaling and accidental torsion, as its results got them.
                let adjust = s.rules.as_ref().map(|r| crate::analysis::spectrum::Adjust::from_result(r, |t| g(t).to_vec()));
                let peak = crate::analysis::spectrum::spectrum_peaks(model, case, modal, &shapes, adjust.as_ref()).ok()?;
                let max: [f64; 6] = std::array::from_fn(|k| peak.get(k).copied().unwrap_or(0.0));
                Some(CutForces { max, min: max.map(|v| -v) })
            }
            CaseResult::TimeHistory(_) | CaseResult::Modal(_) => None,
        },
        ResultSource::Combo(id) => {
            let combo = model.combos.get(id)?;
            if !visiting.insert(id) {
                return None;
            }
            let (mut max, mut min) = match combo.kind {
                ComboType::Envelope => ([f64::NEG_INFINITY; 6], [f64::INFINITY; 6]),
                _ => ([0.0; 6], [0.0; 6]),
            };
            let mut ok = true;
            for item in &combo.items {
                let Some(f) = forces_of(model, results, g, item.source, memo, visiting) else {
                    ok = false;
                    break;
                };
                let s = item.factor;
                for k in 0..6 {
                    let (hi, lo) = if s >= 0.0 { (s * f.max[k], s * f.min[k]) } else { (s * f.min[k], s * f.max[k]) };
                    match combo.kind {
                        ComboType::LinearAdd => {
                            max[k] += hi;
                            min[k] += lo;
                        }
                        ComboType::Envelope => {
                            max[k] = max[k].max(hi);
                            min[k] = min[k].min(lo);
                        }
                        ComboType::AbsAdd => {
                            let a = hi.abs().max(lo.abs());
                            max[k] += a;
                            min[k] -= a;
                        }
                        ComboType::Srss => {
                            let a = hi.abs().max(lo.abs());
                            max[k] += a * a;
                        }
                    }
                }
            }
            visiting.remove(&id);
            if !ok {
                None
            } else {
                match combo.kind {
                    ComboType::Srss => {
                        for k in 0..6 {
                            max[k] = max[k].sqrt();
                            min[k] = -max[k];
                        }
                    }
                    ComboType::Envelope if combo.items.is_empty() => {
                        max = [0.0; 6];
                        min = [0.0; 6];
                    }
                    _ => {}
                }
                Some(CutForces { max, min })
            }
        }
    };
    memo.insert(source, out);
    out
}

/// Every static case and combination with results (model order), as the
/// results tables list them.
pub fn result_sources(model: &Model, results: &AnalysisResults) -> Vec<ResultSource> {
    let cases = model.cases.ids().filter(|&id| results.envelope(ResultSource::Case(id)).is_some()).map(ResultSource::Case);
    let combos = model.combos.ids().filter(|id| results.combos.contains_key(id)).map(ResultSource::Combo);
    cases.chain(combos).collect()
}

/// The forces of one cut for every source.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CutResult {
    pub cut: SectionCutId,
    pub name: String,
    /// The resolved cut, or why it could not be resolved.
    pub geometry: Result<CutGeometry, String>,
    /// Forces per source (`None`: not available for that source).
    pub forces: Vec<(ResultSource, Option<CutForces>)>,
    /// True for sources with a maximum and a minimum (combinations, spectrum).
    pub envelopes: Vec<bool>,
}

/// Forces of every section cut of the model for every static case and combination.
pub fn section_cut_results(model: &Model, results: &AnalysisResults) -> Vec<CutResult> {
    let sources = result_sources(model, results);
    let mesh = crate::analysis_mesh(model).unwrap_or_default();
    model
        .section_cuts
        .iter()
        .map(|(id, cut)| {
            let geometry = prepare(model, &mesh, cut);
            let forces = match &geometry {
                Ok(g) => {
                    let mut memo = BTreeMap::new();
                    let eval = |r: &StaticResult| g.evaluate(model, r);
                    sources.iter().map(|&s| (s, forces_of(model, results, &eval, s, &mut memo, &mut BTreeSet::new()))).collect()
                }
                Err(_) => Vec::new(),
            };
            let envelopes = forces.iter().map(|(s, _)| results.is_envelope(*s)).collect();
            CutResult { cut: id, name: cut.name.clone(), geometry, forces, envelopes }
        })
        .collect()
}
