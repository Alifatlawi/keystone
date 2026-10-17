//! Applied loads summed from the model's load definitions (independently of
//! the solver's load assembly), floor areas, and the load sanity checks.
//!
//! The resultant of a pattern adds up, as a checker would by hand:
//! * joint loads (forces and moments);
//! * frame distributed loads (trapezoidal, over a relative part of the
//!   member) and point loads, in global, gravity or local directions;
//! * area uniform loads (load per area times the polygon area, at its
//!   centroid), linear and hydrostatic area loads summed over small
//!   triangles, projected loads times their projection factor;
//! * concentrated moments on frames (couples) and joint loads in joint
//!   local axes (turned to global);
//! * self weight: unit weight × section area × weight modifier × length for
//!   frames, unit weight × thickness × area for shells, times the pattern's
//!   multiplier;
//! * notional loads: ratio × the gravity load the analysis assigns to each
//!   joint (AISC 360-16 C2.2b), the one place where the solver's joint
//!   shares are used.
//!
//! Loads generated from floor load areas and by the seismic generator are
//! ordinary frame and joint loads and are included. Temperature loads and
//! imposed displacements have no resultant.

use super::format::{num, percent, quantity};
use super::{Category, ReviewItem, ReviewOptions, Status};
use keystone_core::check::ObjectRef;
use keystone_core::{
    AreaLoadKind, FrameLoadKind, GRAVITY, JointId, LoadDirection, Model, PatternFactor, PatternId, PatternType, Quantity,
};
use keystone_solver::elements::frame::local_axes;
use keystone_solver::elements::shell::shell_axes;
use std::collections::{BTreeMap, BTreeSet, HashSet};

type V3 = [f64; 3];

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(super) fn norm(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// Force and moment (about the global origin) of a set of loads, with the
/// sum of the magnitudes of the individual forces (`gross`, a scale for
/// loads that cancel).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Resultant {
    pub force: V3,
    pub moment: V3,
    pub gross: f64,
}

impl Resultant {
    fn force_at(&mut self, p: V3, f: V3) {
        let m = cross(p, f);
        for k in 0..3 {
            self.force[k] += f[k];
            self.moment[k] += m[k];
        }
        self.gross += norm(f);
    }

    fn couple(&mut self, m: V3) {
        for k in 0..3 {
            self.moment[k] += m[k];
        }
    }

    /// A line load along `e` from `p0` in direction `d`: total `w` and first
    /// moment `wx` = ∫ w(x)·x dx measured from `p0`.
    fn line(&mut self, p0: V3, e: V3, d: V3, w: f64, wx: f64, gross: f64) {
        let a = cross(p0, d);
        let b = cross(e, d);
        for k in 0..3 {
            self.force[k] += d[k] * w;
            self.moment[k] += a[k] * w + b[k] * wx;
        }
        self.gross += gross;
    }

    pub fn add(&mut self, other: &Resultant, factor: f64) {
        for k in 0..3 {
            self.force[k] += factor * other.force[k];
            self.moment[k] += factor * other.moment[k];
        }
        self.gross += factor.abs() * other.gross;
    }

    /// Moment about `point` instead of the origin.
    pub fn moment_about(&self, point: V3) -> V3 {
        sub(self.moment, cross(point, self.force))
    }

    /// Downward (−Z) force.
    pub fn gravity(&self) -> f64 {
        -self.force[2]
    }
}

/// Area and centroid of a planar (or nearly planar) polygon, by triangles
/// fanned from its first corner (signed by the polygon's normal when the
/// polygon is concave, so a fan triangle outside it counts negative).
pub(super) fn polygon(points: &[V3]) -> (f64, V3) {
    let mut area = 0.0;
    let mut c = [0.0; 3];
    let concave = keystone_core::polygon::PolygonPlane::of_polygon(points).filter(|plane| {
        (1..points.len().saturating_sub(1)).any(|k| dot(cross(sub(points[k], points[0]), sub(points[k + 1], points[0])), plane.n) < 0.0)
    });
    for k in 1..points.len().saturating_sub(1) {
        let (a, b, d) = (points[0], points[k], points[k + 1]);
        let t = match &concave {
            Some(plane) => 0.5 * dot(cross(sub(b, a), sub(d, a)), plane.n),
            None => 0.5 * norm(cross(sub(b, a), sub(d, a))),
        };
        area += t;
        for i in 0..3 {
            c[i] += t * (a[i] + b[i] + d[i]) / 3.0;
        }
    }
    if area > 0.0 {
        c = c.map(|v| v / area);
    }
    (area, c)
}

/// Sample points with their areas covering a polygon: each fan triangle
/// divided into 4⁴ = 256 similar triangles, sampled at their centroids
/// (exact for loads varying linearly; the fan assumes a convex polygon,
/// as walls and slabs with varying loads are).
fn fan_samples(points: &[V3]) -> Vec<(V3, f64)> {
    fn split(t: [V3; 3], depth: u32, out: &mut Vec<(V3, f64)>) {
        let mid = |a: V3, b: V3| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0];
        if depth == 0 {
            let c = [(t[0][0] + t[1][0] + t[2][0]) / 3.0, (t[0][1] + t[1][1] + t[2][1]) / 3.0, (t[0][2] + t[1][2] + t[2][2]) / 3.0];
            out.push((c, 0.5 * norm(cross(sub(t[1], t[0]), sub(t[2], t[0])))));
            return;
        }
        let (ab, bc, ca) = (mid(t[0], t[1]), mid(t[1], t[2]), mid(t[2], t[0]));
        for s in [[t[0], ab, ca], [ab, t[1], bc], [ca, bc, t[2]], [ab, bc, ca]] {
            split(s, depth - 1, out);
        }
    }
    let mut out = Vec::new();
    for k in 1..points.len().saturating_sub(1) {
        split([points[0], points[k], points[k + 1]], 4, &mut out);
    }
    out
}

fn row(m: &impl std::ops::Index<(usize, usize), Output = f64>, k: usize) -> V3 {
    [m[(k, 0)], m[(k, 1)], m[(k, 2)]]
}

/// Global unit vector of a load direction for an object with local axes
/// `rot` (rows); X, Y, Z along the axes of the load's user system `axes`.
fn direction(d: LoadDirection, rot: &impl std::ops::Index<(usize, usize), Output = f64>, axes: Option<&keystone_core::Axes3>) -> V3 {
    if let Some(a) = axes {
        match d {
            LoadDirection::GlobalX => return a[0],
            LoadDirection::GlobalY => return a[1],
            LoadDirection::GlobalZ => return a[2],
            _ => {}
        }
    }
    match d {
        LoadDirection::Local1 => row(rot, 0),
        LoadDirection::Local2 => row(rot, 1),
        LoadDirection::Local3 => row(rot, 2),
        LoadDirection::GlobalX => [1.0, 0.0, 0.0],
        LoadDirection::GlobalY => [0.0, 1.0, 0.0],
        LoadDirection::GlobalZ => [0.0, 0.0, 1.0],
        LoadDirection::Gravity => [0.0, 0.0, -1.0],
    }
}

/// End points of a frame (`None` when a joint is missing).
pub(super) fn endpoints(model: &Model, frame: &keystone_core::Frame) -> Option<(V3, V3)> {
    Some((model.joints.get(frame.joint_i)?.position, model.joints.get(frame.joint_j)?.position))
}

/// Corner positions (`None` when a joint is missing).
pub(super) fn corners(model: &Model, joints: &[JointId]) -> Option<Vec<V3>> {
    joints.iter().map(|&j| model.joints.get(j).map(|x| x.position)).collect()
}

/// Area and centroid of area `id` without its openings (the polygon's when
/// no opening cuts it, so models without openings sum exactly as before).
fn net_polygon(model: &Model, id: keystone_core::AreaId, points: &[V3]) -> (f64, V3) {
    // Curved edges: the outline with its arcs.
    let curved = model.areas.get(id).is_some_and(|a| a.is_curved());
    if !model.openings.is_empty() || curved {
        if let Some(net) = model.area_net(id).filter(|n| curved || n.openings > 0.0) {
            return (net.net(), net.centroid);
        }
    }
    polygon(points)
}

/// Adds the resultant of load `l` on a curved frame, segment by segment
/// (each with its own local axes and projection factor), positions measured
/// along the segments as the analysis does.
fn curved_frame_load(model: &Model, l: &keystone_core::FrameLoad, r: &mut Resultant) {
    let segments = model.frame_segments(l.frame);
    let total = model.frame_length(l.frame);
    let axes = model.load_axes(l.system.as_deref()).map(|s| s.axes);
    let axes = axes.as_ref();
    if total <= 0.0 {
        return;
    }
    match l.relative_kind(total) {
        FrameLoadKind::Distributed { direction: dir, start, end, value_start, value_end } => {
            let (mut a, mut b) = (start.clamp(0.0, 1.0), end.clamp(0.0, 1.0));
            let (mut va, mut vb) = (value_start, value_end);
            if b < a {
                std::mem::swap(&mut a, &mut b);
                std::mem::swap(&mut va, &mut vb);
            }
            let value_at = |x: f64| if b > a { va + (vb - va) * (x - a) / (b - a) } else { va };
            let mut x0 = 0.0;
            for (p, q, angle) in segments {
                let len = norm(sub(q, p));
                let (r0, r1) = (x0 / total, (x0 + len) / total);
                x0 += len;
                let (s0, s1) = (a.max(r0), b.min(r1));
                if s1 <= s0 {
                    continue;
                }
                let Some(rot) = local_axes(p, q, angle) else { continue };
                let e = row(&rot, 0);
                let factor = l.intensity_factor_in(e, axes);
                let (w0, w1) = (value_at(s0) * factor, value_at(s1) * factor);
                let (xs, s) = ((s0 - r0) * total, (s1 - s0) * total);
                let w = s * (w0 + w1) / 2.0;
                let wx = s * (xs * (w0 + w1) / 2.0 + s * (w0 / 6.0 + w1 / 3.0));
                r.line(p, e, direction(dir, &rot, axes), w, wx, s * (w0.abs() + w1.abs()) / 2.0);
            }
        }
        FrameLoadKind::Point { direction: dir, at, value } => {
            let (pt, k) = model.frame_point_at(l.frame, at.clamp(0.0, 1.0) * total);
            let (p, q, angle) = segments[k];
            let Some(rot) = local_axes(p, q, angle) else { return };
            r.force_at(pt, direction(dir, &rot, axes).map(|c| c * value));
        }
        FrameLoadKind::PointMoment { direction: dir, at, value } => {
            let (_, k) = model.frame_point_at(l.frame, at.clamp(0.0, 1.0) * total);
            let (p, q, angle) = segments[k];
            let Some(rot) = local_axes(p, q, angle) else { return };
            r.couple(direction(dir, &rot, axes).map(|c| c * value));
        }
        FrameLoadKind::Temperature { .. } | FrameLoadKind::TemperatureGradient { .. } | FrameLoadKind::Strain { .. } => {}
    }
}

/// The resultant of one pattern's loads.
pub(super) fn pattern_resultant(model: &Model, pid: PatternId) -> Resultant {
    let mut r = Resultant::default();
    let Some(pattern) = model.patterns.get(pid) else { return r };
    for l in model.joint_loads.iter().filter(|l| l.pattern == pid) {
        let Some(j) = model.joints.get(l.joint) else { continue };
        let v = model.joint_load_values(l);
        r.force_at(j.position, [v[0], v[1], v[2]]);
        r.couple([v[3], v[4], v[5]]);
    }
    for l in model.frame_loads.iter().filter(|l| l.pattern == pid) {
        let Some(frame) = model.frames.get(l.frame) else { continue };
        let Some((pi, pj)) = endpoints(model, frame) else { continue };
        if model.frame_is_curved(l.frame) {
            curved_frame_load(model, l, &mut r);
            continue;
        }
        let Some(rot) = local_axes(pi, pj, frame.local_angle(pi, pj)) else { continue };
        let length = norm(sub(pj, pi));
        let axes = model.load_axes(l.system.as_deref()).map(|s| s.axes);
        let axes = axes.as_ref();
        let e = row(&rot, 0);
        match l.relative_kind(length) {
            FrameLoadKind::Distributed { direction: dir, start, end, value_start, value_end } => {
                let (mut a, mut b) = (start.clamp(0.0, 1.0), end.clamp(0.0, 1.0));
                // Per projected length: times |e × d| per true length.
                let factor = l.intensity_factor_in(e, axes);
                let (mut wa, mut wb) = (value_start * factor, value_end * factor);
                if b < a {
                    std::mem::swap(&mut a, &mut b);
                    std::mem::swap(&mut wa, &mut wb);
                }
                let (x0, s) = (a * length, (b - a) * length);
                if s <= 0.0 {
                    continue;
                }
                let w = s * (wa + wb) / 2.0;
                let wx = s * (x0 * (wa + wb) / 2.0 + s * (wa / 6.0 + wb / 3.0));
                // Magnitude: exact for loads of one sign, an upper bound otherwise.
                let gross = s * (wa.abs() + wb.abs()) / 2.0;
                r.line(pi, e, direction(dir, &rot, axes), w, wx, gross);
            }
            FrameLoadKind::Point { direction: dir, at, value } => {
                let x = at.clamp(0.0, 1.0) * length;
                let d = direction(dir, &rot, axes);
                let p = [pi[0] + e[0] * x, pi[1] + e[1] * x, pi[2] + e[2] * x];
                r.force_at(p, d.map(|c| c * value));
            }
            FrameLoadKind::PointMoment { direction: dir, value, .. } => {
                // A couple: the same moment about every point.
                r.couple(direction(dir, &rot, axes).map(|c| c * value));
            }
            FrameLoadKind::Temperature { .. } | FrameLoadKind::TemperatureGradient { .. } | FrameLoadKind::Strain { .. } => {}
        }
    }
    // Free loads: summed over their areas net of openings, independently of the mesh.
    for l in model.free_loads.iter().filter(|l| l.pattern == pid && l.problem().is_none()) {
        for (_, p, f) in l.applied_forces(model) {
            r.force_at(p, f);
        }
        for (_, m) in l.applied_moments(model) {
            r.couple(m);
        }
    }
    // Opening loads: the line loads along the opening's edges (q·A in all),
    // for openings that cut an area (the analysis ignores the others).
    for l in model.opening_loads.iter().filter(|l| l.pattern == pid && !model.opening_areas(l.opening).is_empty()) {
        for piece in l.edge_loads(model).pieces {
            let len = piece.length();
            if len <= 0.0 {
                continue;
            }
            let e = sub(piece.b, piece.a).map(|v| v / len);
            let (w, wx) = (0.5 * (piece.wa + piece.wb) * len, len * len * (piece.wa + 2.0 * piece.wb) / 6.0);
            r.line(piece.a, e, piece.dir, w, wx, w.abs());
        }
    }
    for l in model.area_loads.iter().filter(|l| l.pattern == pid) {
        let Some(dir) = l.kind.direction() else { continue };
        let Some(points) = model.areas.get(l.area).and_then(|a| corners(model, &a.joints)) else { continue };
        let Some(rot) = shell_axes(&points) else { continue };
        let axes = model.load_axes(l.system.as_deref()).map(|s| s.axes);
        let axes = axes.as_ref();
        let d = direction(dir, &rot, axes);
        let factor = l.intensity_factor_in(row(&rot, 2), axes);
        // A pressure by joint pattern: the value times the pattern's value.
        let by_pattern = l.joint_pattern.filter(|id| l.kind.takes_joint_pattern() && model.joint_patterns.contains(*id));
        match l.kind {
            AreaLoadKind::Uniform { value, .. } if by_pattern.is_none() => {
                let (area, c) = net_polygon(model, l.area, &points);
                r.force_at(c, d.map(|v| v * value * factor * area));
            }
            // Varying loads: summed over small triangles of the polygon
            // (openings are not taken out).
            _ => {
                for (p, a) in fan_samples(&points) {
                    let Some(q) = l.kind.value_at(p) else { break };
                    let q = q * by_pattern.map_or(1.0, |id| model.joint_pattern_on_area(id, l.area, p));
                    r.force_at(p, d.map(|v| v * q * factor * a));
                }
            }
        }
    }
    if pattern.self_weight != 0.0 {
        let sw = pattern.self_weight;
        for frame in model.frames.values() {
            let (Some(section), Some((pi, pj))) = (model.sections.get(frame.section), endpoints(model, frame)) else { continue };
            let Some(material) = model.materials.get(section.material) else { continue };
            // The section's modifiers times the frame's own, as the analysis takes them.
            let weight = frame.effective_modifiers(&section.modifiers).weight;
            let w = material.unit_weight * section.shape.weight_area() * weight * sw * norm(sub(pj, pi));
            let mid = [(pi[0] + pj[0]) / 2.0, (pi[1] + pj[1]) / 2.0, (pi[2] + pj[2]) / 2.0];
            r.force_at(mid, [0.0, 0.0, -w]);
        }
        for (id, area) in model.areas.iter() {
            let Some(section) = model.shell_sections.get(area.section) else { continue };
            let Some(material) = model.materials.get(section.material) else { continue };
            let Some(points) = corners(model, &area.joints) else { continue };
            let (a, c) = net_polygon(model, id, &points);
            // The area's weight modifier, as the analysis applies it to every element.
            let weight = area.modifiers.as_ref().map_or(1.0, |m| m.weight);
            r.force_at(c, [0.0, 0.0, -material.unit_weight * section.thickness * weight * a * sw]);
        }
    }
    if let Some(n) = pattern.notional {
        if let Ok(yi) = keystone_solver::gravity_joint_loads(model, n.gravity) {
            for (j, y) in yi {
                let mut f = [0.0; 3];
                f[n.direction.index()] = n.ratio * y;
                if let Some(joint) = model.joints.get(j) {
                    r.force_at(joint.position, f);
                }
            }
        }
    }
    r
}

/// What the review knows about the model's loads and layout.
pub(super) struct LoadContext {
    /// Resultant of every pattern.
    pub patterns: BTreeMap<PatternId, Resultant>,
    /// Joints used by a frame or an area.
    pub connected: HashSet<JointId>,
    /// Horizontal floor area: shells and floor load areas, per level the larger of the two.
    pub floor_area: f64,
    pub floor_levels: usize,
    /// Moments are compared about this point: the centre of the plan at the lowest joint.
    pub reference: V3,
    /// Diagonal of the model's bounding box (at least 1 m).
    pub size: f64,
    /// Lumped joint masses as modal analysis assembles them (`Err` when the
    /// model cannot be prepared for analysis).
    pub masses: Result<Vec<(JointId, [f64; 6])>, String>,
}

impl LoadContext {
    pub fn new(model: &Model) -> Self {
        let patterns = model.patterns.ids().map(|p| (p, pattern_resultant(model, p))).collect();
        let connected = connected_joints(model);
        // Floor area per level (1 cm bins): horizontal shells and load areas.
        let mut levels: BTreeMap<i64, (f64, f64)> = BTreeMap::new();
        let level = |pts: &[V3]| (pts.iter().map(|p| p[2]).sum::<f64>() / pts.len().max(1) as f64 * 100.0).round() as i64;
        for area in model.areas.values() {
            let Some(pts) = corners(model, &area.joints) else { continue };
            let (a, _) = polygon(&pts);
            let horizontal = shell_axes(&pts).is_some_and(|r| r[(2, 2)].abs() > 0.99);
            if horizontal && a > 0.0 {
                levels.entry(level(&pts)).or_default().0 += a;
            }
        }
        for la in model.load_areas.values() {
            let Some(pts) = corners(model, &la.joints).filter(|p| p.len() >= 3) else { continue };
            let flat: Vec<V3> = pts.iter().map(|p| [p[0], p[1], 0.0]).collect();
            let (a, _) = polygon(&flat);
            levels.entry(level(&pts)).or_default().1 += a;
        }
        let floor_area = levels.values().map(|(s, l)| s.max(*l)).sum();
        let (lo, hi) = joint_bounds(model);
        let reference = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, lo[2]];
        let size = norm(sub(hi, lo)).max(1.0);
        let masses = keystone_solver::joint_masses(model).map_err(|e| e.to_string());
        Self { patterns, connected, floor_area, floor_levels: levels.len(), reference, size, masses }
    }

    /// Resultant of factored patterns (a static load case).
    pub fn case(&self, loads: &[PatternFactor]) -> Resultant {
        let mut r = Resultant::default();
        for pf in loads {
            if let Some(p) = self.patterns.get(&pf.pattern) {
                r.add(p, pf.factor);
            }
        }
        r
    }

    /// Total translational mass (largest of UX, UY, UZ), kg.
    pub fn total_mass(&self) -> Option<f64> {
        let m = self.masses.as_ref().ok()?;
        let sum = |d: usize| m.iter().map(|(_, v)| v[d]).sum::<f64>();
        Some(sum(0).max(sum(1)).max(sum(2)))
    }

    /// Joint loads that have no load path: at joints that no element uses
    /// and that have no support or spring, or in directions the analysis
    /// does not include. Each (pattern, joint, reason).
    pub fn lost_joint_loads(&self, model: &Model) -> Vec<(PatternId, JointId, &'static str)> {
        lost_joint_loads(model, &self.connected)
    }
}

/// Joints used by a frame or an area.
pub(super) fn connected_joints(model: &Model) -> HashSet<JointId> {
    let mut connected = HashSet::new();
    for f in model.frames.values() {
        connected.insert(f.joint_i);
        connected.insert(f.joint_j);
    }
    for a in model.areas.values() {
        connected.extend(a.joints.iter().copied());
    }
    connected
}

/// Joint loads without a load path (see [`LoadContext::lost_joint_loads`]).
pub(super) fn lost_joint_loads(model: &Model, connected: &HashSet<JointId>) -> Vec<(PatternId, JointId, &'static str)> {
    let active = model.options.active_dofs;
    let mut out = Vec::new();
    for l in model.joint_loads.iter() {
        let Some(j) = model.joints.get(l.joint) else { continue };
        if l.values.iter().all(|&v| v == 0.0) {
            continue;
        }
        let supported = j.restraint.iter().any(|&r| r) || j.spring.iter().any(|&k| k > 0.0);
        // Loads in joint local axes or a user system act along their global components.
        let v = model.joint_load_values(l);
        if !connected.contains(&l.joint) && !supported {
            out.push((l.pattern, l.joint, "the joint is not connected to any element or support"));
        } else if (0..6).any(|d| !active[d] && v[d].abs() > if l.local || l.system.is_some() { 1e-9 * v.iter().fold(0.0f64, |m, x| m.max(x.abs())) } else { 0.0 }) {
            out.push((l.pattern, l.joint, "a component acts in a direction the analysis does not include"));
        }
    }
    out
}

pub(super) fn joint_bounds(model: &Model) -> (V3, V3) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for j in model.joints.values() {
        for k in 0..3 {
            lo[k] = lo[k].min(j.position[k]);
            hi[k] = hi[k].max(j.position[k]);
        }
    }
    if !lo[0].is_finite() {
        return ([0.0; 3], [0.0; 3]);
    }
    (lo, hi)
}

fn is_gravity_type(k: PatternType) -> bool {
    matches!(k, PatternType::Dead | PatternType::SuperDead | PatternType::Live | PatternType::RoofLive | PatternType::Snow)
}

/// Load intensity, patterns without load, loads without a path, self weight.
pub(super) fn check(model: &Model, ctx: &LoadContext, opts: &ReviewOptions, out: &mut Vec<ReviewItem>) {
    let u = &model.display_units;
    let cat = Category::Loads;
    let f = |v: f64| quantity(u, Quantity::Force, v);
    let p = |v: f64| quantity(u, Quantity::Pressure, v);

    // Intensity per floor area.
    if ctx.floor_area <= 0.0 {
        out.push(ReviewItem::new(
            cat,
            "loads.floor_area",
            Status::Note,
            "Load per floor area",
            "No floor area (no horizontal shells or floor load areas): load intensities are not compared with the plausibility ranges.",
        ));
    } else {
        out.push(
            ReviewItem::new(
                cat,
                "loads.floor_area",
                Status::Note,
                "Floor area",
                format!(
                    "{} on {} level(s), from horizontal shells and floor load areas (the larger of the two per level).",
                    quantity(u, Quantity::Area, ctx.floor_area),
                    ctx.floor_levels
                ),
            )
            .value("Floor area", ctx.floor_area, Quantity::Area),
        );
    }
    for (pid, pat) in model.patterns.iter() {
        let r = &ctx.patterns[&pid];
        let id = |s: &str| format!("loads.{s}.{}", pat.name);
        let title = format!("Pattern {} ({})", pat.name, pat.kind.label());
        if r.gross == 0.0 && r.moment == [0.0; 3] {
            if pat.kind == PatternType::Notional || pat.kind == PatternType::Temperature {
                continue;
            }
            let has_temperature = model
                .frame_loads
                .iter()
                .any(|l| l.pattern == pid && matches!(l.kind, FrameLoadKind::Temperature { .. } | FrameLoadKind::TemperatureGradient { .. } | FrameLoadKind::Strain { .. }))
                || model.area_loads.iter().any(|l| l.pattern == pid && matches!(l.kind, AreaLoadKind::Temperature { .. } | AreaLoadKind::TemperatureGradient { .. } | AreaLoadKind::Strain { .. }))
                || model.joint_displacements.iter().any(|l| l.pattern == pid);
            if !has_temperature {
                out.push(ReviewItem::new(cat, id("empty"), Status::Warn, title, "The pattern applies no load (no loads assigned and no self weight)."));
            }
            continue;
        }
        if !is_gravity_type(pat.kind) || ctx.floor_area <= 0.0 {
            continue;
        }
        let w = r.gravity();
        let q = w / ctx.floor_area;
        let mut item = ReviewItem::new(cat, id("intensity"), Status::Note, title, String::new())
            .value("Total gravity load", w, Quantity::Force)
            .value("Load per floor area", q, Quantity::Pressure);
        match opts.load_ranges.iter().find(|r| r.kind == pat.kind) {
            Some(range) => {
                let inside = q >= range.min && q <= range.max;
                item.status = if inside { Status::Pass } else { Status::Warn };
                item.message = format!(
                    "{} over {} = {}; plausibility range {}–{} {} ({}){}",
                    f(w),
                    quantity(u, Quantity::Area, ctx.floor_area),
                    p(q),
                    num(u.to_display(Quantity::Pressure, range.min)),
                    num(u.to_display(Quantity::Pressure, range.max)),
                    u.label(Quantity::Pressure),
                    "typical practice, not a code value",
                    if inside {
                        String::new()
                    } else if q < range.min {
                        ". Lower than usual: are slabs, finishes or partitions missing, or loads entered in the wrong unit?".into()
                    } else {
                        ". Higher than usual: loads counted twice (shells and floor load areas), or entered in the wrong unit?".into()
                    }
                );
            }
            None => item.message = format!("{} over {} = {} (no plausibility range for this pattern type).", f(w), quantity(u, Quantity::Area, ctx.floor_area), p(q)),
        }
        out.push(item);
    }

    // Loads without a load path.
    let lost = ctx.lost_joint_loads(model);
    if lost.is_empty() {
        out.push(ReviewItem::new(cat, "loads.path", Status::Pass, "Load paths", "Every joint load acts on a connected or supported joint in an analysed direction."));
    } else {
        let joints: BTreeSet<JointId> = lost.iter().map(|l| l.1).collect();
        let (pid, j, why) = lost[0];
        out.push(
            ReviewItem::new(
                cat,
                "loads.path",
                Status::Warn,
                "Load paths",
                format!(
                    "{} joint load(s) on {} joint(s) cannot reach a support, e.g. pattern {} at joint {}: {why}. These loads are lost in the analysis.",
                    lost.len(),
                    joints.len(),
                    model.patterns.name_of(pid),
                    model.joints.name_of(j)
                ),
            )
            .objects(joints.into_iter().take(opts.max_items).map(ObjectRef::Joint)),
        );
    }

    // Self weight.
    let dead: Vec<_> = model.patterns.values().filter(|p| p.kind == PatternType::Dead).collect();
    let sum: f64 = dead.iter().map(|p| p.self_weight).sum();
    if !dead.is_empty() && (sum - 1.0).abs() > 1e-9 {
        out.push(ReviewItem::new(
            cat,
            "loads.self_weight",
            Status::Note,
            "Self weight",
            if sum == 0.0 {
                "No dead pattern includes the self weight (multiplier 0): it must be in the loads, or it is missing.".to_string()
            } else {
                format!("The self-weight multipliers of the dead patterns add up to {} (1 counts the self weight once).", num(sum))
            },
        ));
    } else if !dead.is_empty() {
        out.push(ReviewItem::new(cat, "loads.self_weight", Status::Pass, "Self weight", "Counted once, in a dead pattern (multiplier 1)."));
    }
    for p in model.patterns.values().filter(|p| p.kind != PatternType::Dead && p.self_weight != 0.0) {
        out.push(ReviewItem::new(
            cat,
            format!("loads.self_weight.{}", p.name),
            Status::Note,
            format!("Pattern {} ({})", p.name, p.kind.label()),
            format!("Includes the self weight with multiplier {} although it is not a dead pattern.", num(p.self_weight)),
        ));
    }
}

/// Gravity load of dead and superimposed dead patterns (N).
pub(super) fn dead_weight(model: &Model, ctx: &LoadContext) -> f64 {
    model
        .patterns
        .iter()
        .filter(|(_, p)| matches!(p.kind, PatternType::Dead | PatternType::SuperDead))
        .map(|(id, _)| ctx.patterns[&id].gravity())
        .sum()
}

/// Weight of a mass (N).
pub(super) fn weight(mass: f64) -> f64 {
    mass * GRAVITY
}

/// Relative difference of `a` from `b` as a percentage text.
pub(super) fn rel_text(a: f64, b: f64) -> String {
    if b == 0.0 { "n/a".into() } else { percent((a - b) / b) }
}
