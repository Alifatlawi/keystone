//! Model check: finds problems in a [`Model`] before analysis and describes each
//! one with the objects involved and, where it is safe, a one-click fix.
//!
//! Everything [`Model::validate`] reports is included. On top of that the check
//! looks at geometry (coincident joints, duplicate and overlapping members,
//! members crossing without a shared joint), connectivity (loose joints,
//! missing or unreachable supports), mesh quality of areas and the load
//! definitions. All spatial searches use hashing, so the cost grows roughly
//! linearly with the model size.

use crate::edit_ops;
use crate::ids::*;
use crate::loads::{LoadCaseKind, TimeHistorySource};
use crate::model::{Model, distance};
use crate::shell::Area;
use std::collections::{BTreeSet, HashMap, HashSet};

type V3 = [f64; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    pub const ALL: [Severity; 3] = [Self::Error, Self::Warning, Self::Info];

    pub fn label(self) -> &'static str {
        match self {
            Self::Error => "Error",
            Self::Warning => "Warning",
            Self::Info => "Info",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IssueKind {
    /// Reported by [`Model::validate`] (missing references, bad parameters, ...).
    Definition,
    CoincidentJoints,
    DuplicateFrames,
    DuplicateAreas,
    OverlappingFrames,
    CrossingFrames,
    UnconnectedJoints,
    NoSupports,
    UnsupportedPart,
    WarpedArea,
    ShortFrame,
    PoorAspectRatio,
    DistortedArea,
    UnusedPattern,
    EmptyCase,
    /// A member set whose frames do not form one continuous member.
    MemberSet,
}

impl IssueKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Definition => "Definition",
            Self::CoincidentJoints => "Coincident joints",
            Self::DuplicateFrames => "Duplicate frames",
            Self::DuplicateAreas => "Duplicate areas",
            Self::OverlappingFrames => "Overlapping frames",
            Self::CrossingFrames => "Crossing frames",
            Self::UnconnectedJoints => "Unconnected joints",
            Self::NoSupports => "No supports",
            Self::UnsupportedPart => "Unsupported part",
            Self::WarpedArea => "Warped area",
            Self::ShortFrame => "Short frame",
            Self::PoorAspectRatio => "Aspect ratio",
            Self::DistortedArea => "Distorted area",
            Self::UnusedPattern => "Unused load pattern",
            Self::EmptyCase => "Empty load case",
            Self::MemberSet => "Member set",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectRef {
    Joint(JointId),
    Frame(FrameId),
    Area(AreaId),
}

/// A suggested repair that [`QuickFix::apply`] performs on the model.
#[derive(Debug, Clone, PartialEq)]
pub enum QuickFix {
    /// Merge joints closer than `tolerance` (see [`edit_ops::merge_joints`]).
    MergeJoints { tolerance: f64 },
    DeleteJoints(Vec<JointId>),
    DeleteFrames(Vec<FrameId>),
    DeleteAreas(Vec<AreaId>),
    /// Split the frames where they cross each other or pass through joints.
    DivideFrames(Vec<FrameId>),
    /// Remove a member set (its frames are then designed one by one).
    DissolveMemberSet(MemberSetId),
}

impl QuickFix {
    pub fn label(&self) -> &'static str {
        match self {
            Self::MergeJoints { .. } => "Merge joints",
            Self::DeleteJoints(_) => "Delete joints",
            Self::DeleteFrames(_) => "Delete duplicates",
            Self::DeleteAreas(_) => "Delete duplicates",
            Self::DivideFrames(_) => "Divide at crossings",
            Self::DissolveMemberSet(_) => "Dissolve set",
        }
    }

    pub fn apply(&self, model: &mut Model) {
        match self {
            Self::MergeJoints { tolerance } => {
                edit_ops::merge_joints(model, *tolerance);
            }
            Self::DeleteJoints(v) => model.delete_joints(&v.iter().copied().collect()),
            Self::DeleteFrames(v) => model.delete_frames(&v.iter().copied().collect()),
            Self::DeleteAreas(v) => model.delete_areas(&v.iter().copied().collect()),
            Self::DivideFrames(v) => {
                edit_ops::divide_frames_at_intersections(model, &v.iter().copied().collect());
            }
            Self::DissolveMemberSet(id) => model.delete_member_set(*id),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelIssue {
    pub severity: Severity,
    pub kind: IssueKind,
    pub message: String,
    pub objects: Vec<ObjectRef>,
    pub fix: Option<QuickFix>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CheckOptions {
    /// Distance below which joints coincide; `None` uses [`Model::merge_tolerance`].
    pub tolerance: Option<f64>,
    /// Look for frames that cross or overlap without sharing a joint.
    pub crossings: bool,
    /// The crossing search is skipped for models with more frames than this.
    pub max_crossing_frames: usize,
    /// Frames shorter than this fraction of the model size are reported.
    pub short_frame_ratio: f64,
    /// Out-of-plane offset of a quad's corners relative to its diagonal.
    pub warp_ratio: f64,
    /// Longest over shortest side (quads) or the equilateral-normalised ratio (triangles).
    pub max_aspect: f64,
    /// Interior angle limits of quads in degrees.
    pub min_quad_angle: f64,
    pub max_quad_angle: f64,
    /// Smallest interior angle of a triangle in degrees.
    pub min_tri_angle: f64,
    /// At most this many issues of one kind are listed individually.
    pub max_per_kind: usize,
}

impl Default for CheckOptions {
    fn default() -> Self {
        Self {
            tolerance: None,
            crossings: true,
            max_crossing_frames: 200_000,
            short_frame_ratio: 1e-3,
            warp_ratio: 0.02,
            max_aspect: 10.0,
            min_quad_angle: 20.0,
            max_quad_angle: 160.0,
            min_tri_angle: 15.0,
            max_per_kind: 200,
        }
    }
}

/// Counts of (errors, warnings, infos), for status messages.
pub fn summary(issues: &[ModelIssue]) -> (usize, usize, usize) {
    let n = |s| issues.iter().filter(|i| i.severity == s).count();
    (n(Severity::Error), n(Severity::Warning), n(Severity::Info))
}

/// Runs every check. Errors come first, then warnings, then information.
pub fn check(model: &Model, opts: &CheckOptions) -> Vec<ModelIssue> {
    let tol = opts.tolerance.unwrap_or_else(|| model.merge_tolerance());
    let mut out = Vec::new();
    wrap_validate(model, &mut out);
    coincident_joints(model, tol, &mut out);
    duplicate_frames(model, &mut out);
    duplicate_areas(model, &mut out);
    if opts.crossings && model.frames.len() <= opts.max_crossing_frames {
        frame_pairs(model, tol, &mut out);
    }
    connectivity(model, &mut out);
    short_frames(model, tol, opts, &mut out);
    area_quality(model, tol, opts, &mut out);
    load_definitions(model, &mut out);
    member_sets(model, &mut out);
    let mut out = cap_per_kind(out, opts.max_per_kind);
    out.sort_by_key(|i| i.severity);
    out
}

fn push(out: &mut Vec<ModelIssue>, severity: Severity, kind: IssueKind, message: String, objects: Vec<ObjectRef>, fix: Option<QuickFix>) {
    out.push(ModelIssue { severity, kind, message, objects, fix });
}

fn jname(m: &Model, id: JointId) -> &str {
    m.joints.name_of(id)
}

fn fname(m: &Model, id: FrameId) -> &str {
    m.frames.name_of(id)
}

fn aname(m: &Model, id: AreaId) -> &str {
    m.areas.name_of(id)
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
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

/// Keeps `cap` issues of each kind and folds the rest into one summary issue.
fn cap_per_kind(issues: Vec<ModelIssue>, cap: usize) -> Vec<ModelIssue> {
    let mut count: HashMap<IssueKind, usize> = HashMap::new();
    let mut rest: HashMap<IssueKind, ModelIssue> = HashMap::new();
    let mut out = Vec::with_capacity(issues.len());
    for i in issues {
        let n = count.entry(i.kind).or_insert(0);
        *n += 1;
        if *n <= cap {
            out.push(i);
        } else {
            let r = rest.entry(i.kind).or_insert_with(|| ModelIssue {
                severity: i.severity,
                kind: i.kind,
                message: String::new(),
                objects: Vec::new(),
                fix: None,
            });
            r.objects.extend(i.objects);
            r.severity = r.severity.min(i.severity);
        }
    }
    for (kind, mut r) in rest {
        let more = count[&kind] - cap;
        r.message = format!("{more} more issues of type '{}' not listed individually", kind.label());
        out.push(r);
    }
    out
}

// ---- definitions -------------------------------------------------------------------------

fn wrap_validate(model: &Model, out: &mut Vec<ModelIssue>) {
    for i in model.validate() {
        // Reported with more detail below.
        if i.message == "no joint is restrained or supported by a spring" {
            continue;
        }
        let severity = match i.severity {
            crate::model::Severity::Error => Severity::Error,
            crate::model::Severity::Warning => Severity::Warning,
        };
        push(out, severity, IssueKind::Definition, i.message, Vec::new(), None);
    }
}

// ---- joints ----------------------------------------------------------------------------

fn cell_of(p: V3, h: f64) -> (i64, i64, i64) {
    ((p[0] / h).floor() as i64, (p[1] / h).floor() as i64, (p[2] / h).floor() as i64)
}

fn find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

fn union(parent: &mut [usize], a: usize, b: usize) {
    let (x, y) = (find(parent, a), find(parent, b));
    parent[x.max(y)] = x.min(y);
}

fn coincident_joints(model: &Model, tol: f64, out: &mut Vec<ModelIssue>) {
    let list: Vec<(JointId, V3)> = model.joints.iter().map(|(id, j)| (id, j.position)).collect();
    if list.len() < 2 {
        return;
    }
    let h = tol.max(1e-12);
    let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::with_capacity(list.len());
    for (k, (_, p)) in list.iter().enumerate() {
        grid.entry(cell_of(*p, h)).or_default().push(k);
    }
    let mut parent: Vec<usize> = (0..list.len()).collect();
    for (k, (_, p)) in list.iter().enumerate() {
        let (cx, cy, cz) = cell_of(*p, h);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(cell) = grid.get(&(cx + dx, cy + dy, cz + dz)) else { continue };
                    for &o in cell {
                        if o > k && distance(*p, list[o].1) <= tol {
                            union(&mut parent, k, o);
                        }
                    }
                }
            }
        }
    }
    let mut groups: HashMap<usize, Vec<JointId>> = HashMap::new();
    for (k, (id, _)) in list.iter().enumerate() {
        let r = find(&mut parent, k);
        groups.entry(r).or_default().push(*id);
    }
    let mut groups: Vec<Vec<JointId>> = groups.into_values().filter(|g| g.len() > 1).collect();
    groups.sort();
    for g in groups {
        let names: Vec<&str> = g.iter().take(4).map(|&j| jname(model, j)).collect();
        let more = if g.len() > 4 { ", …" } else { "" };
        let msg = format!("Joints {}{more} are at the same location ({} joints)", names.join(", "), g.len());
        push(
            out,
            Severity::Warning,
            IssueKind::CoincidentJoints,
            msg,
            g.iter().map(|&j| ObjectRef::Joint(j)).collect(),
            Some(QuickFix::MergeJoints { tolerance: tol }),
        );
    }
}

// ---- duplicates ------------------------------------------------------------------------

fn duplicate_frames(model: &Model, out: &mut Vec<ModelIssue>) {
    let mut seen: HashMap<(JointId, JointId), Vec<FrameId>> = HashMap::new();
    for (id, f) in model.frames.iter() {
        seen.entry((f.joint_i.min(f.joint_j), f.joint_i.max(f.joint_j))).or_default().push(id);
    }
    let mut dups: Vec<Vec<FrameId>> = seen.into_values().filter(|v| v.len() > 1).collect();
    dups.sort();
    for v in dups {
        let names: Vec<&str> = v.iter().map(|&f| fname(model, f)).collect();
        let msg = format!("Frames {} connect the same two joints", names.join(", "));
        push(
            out,
            Severity::Error,
            IssueKind::DuplicateFrames,
            msg,
            v.iter().map(|&f| ObjectRef::Frame(f)).collect(),
            Some(QuickFix::DeleteFrames(v[1..].to_vec())),
        );
    }
}

fn duplicate_areas(model: &Model, out: &mut Vec<ModelIssue>) {
    let mut seen: HashMap<Vec<JointId>, Vec<AreaId>> = HashMap::new();
    for (id, a) in model.areas.iter() {
        let mut key = a.joints.clone();
        key.sort();
        seen.entry(key).or_default().push(id);
    }
    let mut dups: Vec<Vec<AreaId>> = seen.into_values().filter(|v| v.len() > 1).collect();
    dups.sort();
    for v in dups {
        let names: Vec<&str> = v.iter().map(|&a| aname(model, a)).collect();
        let msg = format!("Areas {} use the same joints", names.join(", "));
        push(
            out,
            Severity::Error,
            IssueKind::DuplicateAreas,
            msg,
            v.iter().map(|&a| ObjectRef::Area(a)).collect(),
            Some(QuickFix::DeleteAreas(v[1..].to_vec())),
        );
    }
}

// ---- overlapping and crossing frames ------------------------------------------------------

struct Seg {
    id: FrameId,
    ji: JointId,
    jj: JointId,
    a: V3,
    b: V3,
    lo: V3,
    hi: V3,
}

enum Hit {
    Overlap(f64),
    Crossing,
}

/// Closest parameters (s on p0-p1, t on q0-q1, both clamped to 0..=1).
fn closest_params(p0: V3, p1: V3, q0: V3, q1: V3) -> (f64, f64) {
    let (d1, d2, r) = (sub(p1, p0), sub(q1, q0), sub(p0, q0));
    let (a, e, f) = (dot(d1, d1), dot(d2, d2), dot(d2, r));
    let c = dot(d1, r);
    let b = dot(d1, d2);
    let den = a * e - b * b;
    let mut s = if den > 1e-14 * a * e { ((b * f - c * e) / den).clamp(0.0, 1.0) } else { 0.0 };
    let mut t = (b * s + f) / e;
    if t < 0.0 {
        t = 0.0;
        s = (-c / a).clamp(0.0, 1.0);
    } else if t > 1.0 {
        t = 1.0;
        s = ((b - c) / a).clamp(0.0, 1.0);
    }
    (s, t)
}

fn test_pair(p: &Seg, q: &Seg, tol: f64) -> Option<Hit> {
    let same_pair = (p.ji == q.ji && p.jj == q.jj) || (p.ji == q.jj && p.jj == q.ji);
    if same_pair {
        return None; // duplicates are reported separately
    }
    let (d1, d2) = (sub(p.b, p.a), sub(q.b, q.a));
    let (l1, l2) = (norm(d1), norm(d2));
    let shared = p.ji == q.ji || p.ji == q.jj || p.jj == q.ji || p.jj == q.jj;
    let cr = cross(d1, d2);
    if dot(cr, cr) <= 1e-12 * l1 * l1 * l2 * l2 {
        // Parallel: overlapping only when also on the same line.
        let off = |x: V3| norm(cross(sub(x, p.a), d1)) / l1;
        if off(q.a) > tol || off(q.b) > tol {
            return None;
        }
        let u = [d1[0] / l1, d1[1] / l1, d1[2] / l1];
        let (s0, s1) = (dot(sub(q.a, p.a), u), dot(sub(q.b, p.a), u));
        let overlap = l1.min(s0.max(s1)) - 0.0f64.max(s0.min(s1));
        return (overlap > tol).then_some(Hit::Overlap(overlap));
    }
    if shared {
        return None;
    }
    let (s, t) = closest_params(p.a, p.b, q.a, q.b);
    let cp = [p.a[0] + s * d1[0], p.a[1] + s * d1[1], p.a[2] + s * d1[2]];
    let cq = [q.a[0] + t * d2[0], q.a[1] + t * d2[1], q.a[2] + t * d2[2]];
    if distance(cp, cq) > tol {
        return None;
    }
    let at_end = |x: f64, len: f64| x * len <= tol || (1.0 - x) * len <= tol;
    if at_end(s, l1) && at_end(t, l2) {
        return None; // touching at both ends: coincident joints, reported elsewhere
    }
    Some(Hit::Crossing)
}

fn frame_pairs(model: &Model, tol: f64, out: &mut Vec<ModelIssue>) {
    let mut segs: Vec<Seg> = Vec::with_capacity(model.frames.len());
    for (id, f) in model.frames.iter() {
        let (Some(a), Some(b)) = (model.joints.get(f.joint_i), model.joints.get(f.joint_j)) else { continue };
        let (a, b) = (a.position, b.position);
        let len = distance(a, b);
        if f.joint_i == f.joint_j || len <= tol || !len.is_finite() {
            continue;
        }
        let lo = [a[0].min(b[0]) - tol, a[1].min(b[1]) - tol, a[2].min(b[2]) - tol];
        let hi = [a[0].max(b[0]) + tol, a[1].max(b[1]) + tol, a[2].max(b[2]) + tol];
        segs.push(Seg { id, ji: f.joint_i, jj: f.joint_j, a, b, lo, hi });
    }
    if segs.len() < 2 {
        return;
    }
    let (mlo, mhi) = model.bounds();
    let mean = segs.iter().map(|s| distance(s.a, s.b)).sum::<f64>() / segs.len() as f64;
    let h = mean.max(distance(mlo, mhi) / 512.0).max(tol * 10.0);

    let mut grid: HashMap<(i64, i64, i64), Vec<u32>> = HashMap::new();
    let mut long: Vec<u32> = Vec::new();
    for (k, s) in segs.iter().enumerate() {
        let (c0, c1) = (cell_of(s.lo, h), cell_of(s.hi, h));
        let n = (c1.0 - c0.0 + 1) * (c1.1 - c0.1 + 1) * (c1.2 - c0.2 + 1);
        if n > 64 {
            long.push(k as u32);
            continue;
        }
        for x in c0.0..=c1.0 {
            for y in c0.1..=c1.1 {
                for z in c0.2..=c1.2 {
                    grid.entry((x, y, z)).or_default().push(k as u32);
                }
            }
        }
    }
    let mut overlaps: Vec<(usize, usize, f64)> = Vec::new();
    let mut crossings: Vec<(usize, usize)> = Vec::new();
    let mut visit = |i: usize, j: usize| {
        let (p, q) = (&segs[i], &segs[j]);
        if (0..3).any(|k| p.lo[k] > q.hi[k] || q.lo[k] > p.hi[k]) {
            return;
        }
        match test_pair(p, q, tol) {
            Some(Hit::Overlap(l)) => overlaps.push((i.min(j), i.max(j), l)),
            Some(Hit::Crossing) => crossings.push((i.min(j), i.max(j))),
            None => {}
        }
    };
    for (cell, members) in &grid {
        for (n, &i) in members.iter().enumerate() {
            for &j in &members[n + 1..] {
                // Test the pair only in the cell holding the corner of their common box.
                let corner = [0, 1, 2].map(|k| segs[i as usize].lo[k].max(segs[j as usize].lo[k]));
                if cell_of(corner, h) == *cell {
                    visit(i as usize, j as usize);
                }
            }
        }
    }
    let long_set: HashSet<u32> = long.iter().copied().collect();
    for (n, &i) in long.iter().enumerate() {
        for &j in &long[n + 1..] {
            visit(i as usize, j as usize);
        }
        for j in 0..segs.len() as u32 {
            if !long_set.contains(&j) {
                visit(i as usize, j as usize);
            }
        }
    }
    overlaps.sort_by_key(|o| (o.0, o.1));
    overlaps.dedup_by_key(|o| (o.0, o.1));
    crossings.sort();
    crossings.dedup();
    for (i, j, len) in overlaps {
        let (f, g) = (segs[i].id, segs[j].id);
        let msg = format!("Frames {} and {} lie on the same line and overlap along {:.3} m", fname(model, f), fname(model, g), len);
        push(out, Severity::Error, IssueKind::OverlappingFrames, msg, vec![ObjectRef::Frame(f), ObjectRef::Frame(g)], None);
    }
    for (i, j) in crossings {
        let (f, g) = (segs[i].id, segs[j].id);
        let msg = format!("Frames {} and {} cross or touch without sharing a joint", fname(model, f), fname(model, g));
        push(
            out,
            Severity::Warning,
            IssueKind::CrossingFrames,
            msg,
            vec![ObjectRef::Frame(f), ObjectRef::Frame(g)],
            Some(QuickFix::DivideFrames(vec![f, g])),
        );
    }
}

// ---- connectivity ------------------------------------------------------------------------

fn connectivity(model: &Model, out: &mut Vec<ModelIssue>) {
    let ids: Vec<JointId> = model.joints.ids().collect();
    let index: HashMap<JointId, usize> = ids.iter().enumerate().map(|(k, &j)| (j, k)).collect();
    let mut parent: Vec<usize> = (0..ids.len()).collect();
    let mut used = vec![false; ids.len()];
    for f in model.frames.values() {
        if let (Some(&x), Some(&y)) = (index.get(&f.joint_i), index.get(&f.joint_j)) {
            union(&mut parent, x, y);
            used[x] = true;
            used[y] = true;
        }
    }
    for a in model.areas.values() {
        let ks: Vec<usize> = a.joints.iter().filter_map(|j| index.get(j).copied()).collect();
        for &k in &ks {
            used[k] = true;
            union(&mut parent, ks[0], k);
        }
    }
    // Joints of one rigid diaphragm are tied together.
    let mut first: HashMap<DiaphragmId, usize> = HashMap::new();
    for (k, &id) in ids.iter().enumerate() {
        if let Some(d) = model.joints[id].diaphragm {
            let f = *first.entry(d).or_insert(k);
            union(&mut parent, f, k);
        }
    }

    let loaded: HashSet<JointId> =
        model.joint_loads.iter().map(|l| l.joint).chain(model.joint_displacements.iter().map(|l| l.joint)).collect();
    let loose: Vec<JointId> = ids
        .iter()
        .enumerate()
        .filter(|&(k, id)| {
            let j = &model.joints[*id];
            !used[k] && !loaded.contains(id) && !j.is_supported() && j.mass.iter().all(|&m| m == 0.0)
        })
        .map(|(_, &id)| id)
        .collect();
    if !loose.is_empty() {
        let msg = if loose.len() == 1 {
            format!("Joint {} is not connected to any element and carries no support or load", jname(model, loose[0]))
        } else {
            format!("{} joints are not connected to any element and carry no support or load", loose.len())
        };
        push(
            out,
            Severity::Warning,
            IssueKind::UnconnectedJoints,
            msg,
            loose.iter().map(|&j| ObjectRef::Joint(j)).collect(),
            Some(QuickFix::DeleteJoints(loose)),
        );
    }

    if model.frames.is_empty() && model.areas.is_empty() {
        return;
    }
    if !model.joints.values().any(|j| j.is_supported()) {
        push(out, Severity::Error, IssueKind::NoSupports, "The structure has no supports: no joint is restrained or has a spring".into(), Vec::new(), None);
        return;
    }
    // Connected parts without any support.
    let mut comps: HashMap<usize, (Vec<JointId>, bool)> = HashMap::new();
    for (k, &id) in ids.iter().enumerate() {
        if !used[k] {
            continue;
        }
        let r = find(&mut parent, k);
        let e = comps.entry(r).or_default();
        e.0.push(id);
        e.1 |= model.joints[id].is_supported();
    }
    let mut free: Vec<Vec<JointId>> = comps.into_values().filter(|c| !c.1).map(|c| c.0).collect();
    free.sort();
    for joints in free {
        let msg = format!("A connected part of the structure with {} joints has no support and would move as a rigid body", joints.len());
        push(out, Severity::Error, IssueKind::UnsupportedPart, msg, joints.iter().map(|&j| ObjectRef::Joint(j)).collect(), None);
    }
}

// ---- member and mesh quality ----------------------------------------------------------------

fn short_frames(model: &Model, tol: f64, opts: &CheckOptions, out: &mut Vec<ModelIssue>) {
    let (lo, hi) = model.bounds();
    let limit = distance(lo, hi) * opts.short_frame_ratio;
    for (id, f) in model.frames.iter() {
        let (Some(a), Some(b)) = (model.joints.get(f.joint_i), model.joints.get(f.joint_j)) else { continue };
        let len = distance(a.position, b.position);
        if len > tol && len < limit {
            let msg = format!(
                "Frame {} is very short ({:.4} m, less than {} of the model size)",
                fname(model, id),
                len,
                opts.short_frame_ratio
            );
            push(out, Severity::Warning, IssueKind::ShortFrame, msg, vec![ObjectRef::Frame(id)], None);
        }
    }
}

fn area_points(model: &Model, a: &Area) -> Option<Vec<V3>> {
    a.joints.iter().map(|&j| model.joints.get(j).map(|j| j.position)).collect()
}

fn area_quality(model: &Model, tol: f64, opts: &CheckOptions, out: &mut Vec<ModelIssue>) {
    for (id, a) in model.areas.iter() {
        let Some(p) = area_points(model, a) else { continue };
        let n = p.len();
        if !(3..=4).contains(&n) {
            continue;
        }
        let edges: Vec<f64> = (0..n).map(|k| distance(p[k], p[(k + 1) % n])).collect();
        if edges.iter().any(|&e| e <= tol) {
            continue; // degenerate; reported by the definition check
        }
        let obj = vec![ObjectRef::Area(id)];
        let name = aname(model, id);
        let mut nrm = [0.0; 3];
        for k in 0..n {
            let c = cross(p[k], p[(k + 1) % n]);
            nrm = [nrm[0] + c[0], nrm[1] + c[1], nrm[2] + c[2]];
        }
        let area2 = norm(nrm);
        if area2 <= tol * tol {
            continue;
        }
        let nrm = [nrm[0] / area2, nrm[1] / area2, nrm[2] / area2];
        let aspect;
        if n == 4 {
            let (x, y) = ((edges[0] + edges[2]) / 2.0, (edges[1] + edges[3]) / 2.0);
            aspect = x.max(y) / x.min(y);
            // Warping: distance between the two diagonals relative to their length.
            let (d1, d2) = (sub(p[2], p[0]), sub(p[3], p[1]));
            let nd = cross(d1, d2);
            if norm(nd) > 0.0 {
                let off = dot(sub(p[1], p[0]), nd).abs() / norm(nd);
                let ratio = off / ((norm(d1) + norm(d2)) / 2.0);
                if ratio > opts.warp_ratio {
                    let msg = format!("Area {name} is warped: its corners are {:.1}% of the diagonal out of plane", ratio * 100.0);
                    push(out, Severity::Warning, IssueKind::WarpedArea, msg, obj.clone(), None);
                }
            }
            let mut min_a = f64::INFINITY;
            let mut max_a = 0.0f64;
            for k in 0..4 {
                let v = sub(p[(k + 1) % 4], p[k]);
                let u = sub(p[(k + 3) % 4], p[k]);
                let mut ang = dot(nrm, cross(v, u)).atan2(dot(v, u)).to_degrees();
                if ang < 0.0 {
                    ang += 360.0;
                }
                min_a = min_a.min(ang);
                max_a = max_a.max(ang);
            }
            if max_a >= 180.0 - 1e-6 {
                let msg = format!("Area {name} is not convex (an interior angle is {max_a:.0} degrees)");
                push(out, Severity::Error, IssueKind::DistortedArea, msg, obj.clone(), None);
            } else if min_a < opts.min_quad_angle || max_a > opts.max_quad_angle {
                let msg = format!("Area {name} is highly distorted (interior angles from {min_a:.0} to {max_a:.0} degrees)");
                push(out, Severity::Warning, IssueKind::DistortedArea, msg, obj.clone(), None);
            }
        } else {
            let perimeter: f64 = edges.iter().sum();
            let longest = edges.iter().cloned().fold(0.0, f64::max);
            aspect = longest * perimeter / (2.0 * 3f64.sqrt() * area2);
            let min_a = (0..3)
                .map(|k| {
                    let v = sub(p[(k + 1) % 3], p[k]);
                    let u = sub(p[(k + 2) % 3], p[k]);
                    norm(cross(v, u)).atan2(dot(v, u)).to_degrees()
                })
                .fold(f64::INFINITY, f64::min);
            if min_a < opts.min_tri_angle {
                let msg = format!("Triangular area {name} is a sliver (smallest angle {min_a:.0} degrees)");
                push(out, Severity::Warning, IssueKind::DistortedArea, msg, obj.clone(), None);
            }
        }
        if aspect > opts.max_aspect {
            let msg = format!("Area {name} has a poor aspect ratio of {aspect:.1} (limit {})", opts.max_aspect);
            push(out, Severity::Warning, IssueKind::PoorAspectRatio, msg, obj, None);
        }
    }
}

// ---- loads -------------------------------------------------------------------------------

// ---- member sets ---------------------------------------------------------------------

/// Member sets whose frames are not one continuous, straight member, sets
/// with frames of different sections (designed frame by frame) and frames
/// listed in more than one set.
fn member_sets(model: &Model, out: &mut Vec<ModelIssue>) {
    let mut owner: HashMap<FrameId, MemberSetId> = HashMap::new();
    for (id, set) in model.member_sets.iter() {
        let objects: Vec<ObjectRef> = set.frames.iter().copied().filter(|&f| model.frames.contains(f)).map(ObjectRef::Frame).collect();
        let fix = Some(QuickFix::DissolveMemberSet(id));
        if let Err(e) = crate::member_set::layout(model, &set.frames) {
            let msg = format!("Member set {} is not one continuous member: {e}; its frames are designed one by one", set.name);
            push(out, Severity::Warning, IssueKind::MemberSet, msg, objects, fix);
            continue;
        }
        let sections: BTreeSet<SectionId> = set.frames.iter().map(|&f| model.frames[f].section).collect();
        if sections.len() > 1 {
            let msg = format!("The frames of member set {} have different sections; they are designed one by one", set.name);
            push(out, Severity::Warning, IssueKind::MemberSet, msg, objects.clone(), fix.clone());
        }
        for &f in &set.frames {
            if let Some(first) = owner.insert(f, id).filter(|&o| o != id) {
                let msg = format!(
                    "Frame {} is in member sets {} and {}; only {} is used",
                    fname(model, f),
                    model.member_sets.name_of(first),
                    set.name,
                    model.member_sets.name_of(first)
                );
                push(out, Severity::Warning, IssueKind::MemberSet, msg, vec![ObjectRef::Frame(f)], fix.clone());
                owner.insert(f, first);
            }
        }
    }
}

fn load_definitions(model: &Model, out: &mut Vec<ModelIssue>) {
    // Patterns that carry any load, with the loaded objects.
    let mut loaded: HashMap<PatternId, Vec<ObjectRef>> = HashMap::new();
    for l in &model.joint_loads {
        loaded.entry(l.pattern).or_default().push(ObjectRef::Joint(l.joint));
    }
    for l in &model.joint_displacements {
        loaded.entry(l.pattern).or_default().push(ObjectRef::Joint(l.joint));
    }
    for l in &model.frame_loads {
        loaded.entry(l.pattern).or_default().push(ObjectRef::Frame(l.frame));
    }
    for l in &model.area_loads {
        loaded.entry(l.pattern).or_default().push(ObjectRef::Area(l.area));
    }
    for (id, p) in model.patterns.iter() {
        if p.self_weight != 0.0 {
            loaded.entry(id).or_default();
        }
    }
    let mut used: BTreeSet<PatternId> = BTreeSet::new();
    for c in model.cases.values() {
        match &c.kind {
            LoadCaseKind::LinearStatic { loads, .. } => used.extend(loads.iter().filter(|pf| pf.factor != 0.0).map(|pf| pf.pattern)),
            LoadCaseKind::LinearTimeHistory { loads, .. } => {
                used.extend(loads.iter().filter_map(|l| if let TimeHistorySource::Pattern(p) = l.source { Some(p) } else { None }));
            }
            _ => {}
        }
    }
    let mut unused: Vec<PatternId> = loaded.keys().copied().filter(|p| !used.contains(p) && model.patterns.contains(*p)).collect();
    unused.sort();
    for p in unused {
        let mut seen = HashSet::new();
        let objs: Vec<ObjectRef> = loaded[&p].iter().copied().filter(|o| seen.insert(*o)).collect();
        let msg = format!("Load pattern {} has loads but no load case uses it, so they are ignored", model.patterns.name_of(p));
        push(out, Severity::Info, IssueKind::UnusedPattern, msg, objs, None);
    }
    for (_, c) in model.cases.iter() {
        if let LoadCaseKind::LinearStatic { loads, .. } = &c.kind {
            let any = loads.iter().any(|pf| pf.factor != 0.0 && loaded.contains_key(&pf.pattern));
            if !any {
                push(out, Severity::Info, IssueKind::EmptyCase, format!("Load case {} contains no loads", c.name), Vec::new(), None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loads::{FrameLoadKind, LoadDirection, PatternType};
    use crate::material::Material;
    use crate::section::{FrameSection, SectionShape};
    use crate::shell::{ShellKind, ShellSection};
    use crate::templates;

    struct Fx {
        m: Model,
        sec: SectionId,
        shell: ShellSectionId,
    }

    fn fx() -> Fx {
        let mut m = Model::new("t");
        let mat = m.materials.insert(Material::steel("S", 345e6, 450e6));
        let sec = m.sections.insert(FrameSection::new("B", mat, SectionShape::Rectangle { depth: 0.5, width: 0.3 }));
        let shell = m.shell_sections.insert(ShellSection::new("SL", mat, ShellKind::Shell, 0.2));
        Fx { m, sec, shell }
    }

    fn count(issues: &[ModelIssue], kind: IssueKind) -> usize {
        issues.iter().filter(|i| i.kind == kind).count()
    }

    fn run(m: &Model) -> Vec<ModelIssue> {
        check(m, &CheckOptions::default())
    }

    /// A supported 4 m beam from (0,0,0) to (4,0,0): a clean base model.
    fn beam(f: &mut Fx) -> (JointId, JointId, FrameId) {
        let fr = f.m.add_frame_between([0.0; 3], [4.0, 0.0, 0.0], f.sec);
        let (a, b) = f.m.frame_endpoints(fr);
        let (ja, jb) = (f.m.joint_at(a, 1e-9).unwrap(), f.m.joint_at(b, 1e-9).unwrap());
        f.m.joints[ja].restraint = [true; 6];
        (ja, jb, fr)
    }

    fn quad(f: &mut Fx, p: [[f64; 3]; 4]) -> AreaId {
        let j: Vec<JointId> = p.iter().map(|&q| f.m.add_joint(q)).collect();
        f.m.add_area(j, f.shell)
    }

    fn supported_quad(f: &mut Fx, p: [[f64; 3]; 4]) -> AreaId {
        let a = quad(f, p);
        let j = f.m.areas[a].joints[0];
        f.m.joints[j].restraint = [true; 6];
        a
    }

    #[test]
    fn clean_model_has_no_issues() {
        let mut f = fx();
        beam(&mut f);
        let issues = run(&f.m);
        assert!(issues.iter().all(|i| i.severity == Severity::Info), "{issues:?}");
    }

    #[test]
    fn wraps_validate() {
        let mut f = fx();
        let (_, _, fr) = beam(&mut f);
        f.m.frames[fr].section = SectionId(99);
        let issues = run(&f.m);
        assert_eq!(count(&issues, IssueKind::Definition), 1);
        assert_eq!(issues[0].severity, Severity::Error);
    }

    #[test]
    fn coincident_joints_are_grouped_and_mergeable() {
        let mut f = fx();
        beam(&mut f);
        let extra = f.m.add_joint([4.0, 0.0, 1e-9]);
        let third = f.m.add_joint([4.0, 1e-9, 0.0]);
        let far = f.m.add_joint([9.0, 0.0, 0.0]);
        f.m.add_frame(extra, far, f.sec);
        f.m.add_frame(third, far, f.sec);
        let issues = run(&f.m);
        assert_eq!(count(&issues, IssueKind::CoincidentJoints), 1);
        let issue = issues.iter().find(|i| i.kind == IssueKind::CoincidentJoints).unwrap();
        assert_eq!(issue.objects.len(), 3);
        issue.fix.as_ref().unwrap().apply(&mut f.m);
        assert_eq!(count(&run(&f.m), IssueKind::CoincidentJoints), 0);
        assert_eq!(f.m.joints.len(), 3);
    }

    #[test]
    fn duplicate_frames_and_areas() {
        let mut f = fx();
        let (a, b, fr) = beam(&mut f);
        f.m.add_frame(b, a, f.sec);
        let ar = supported_quad(&mut f, [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]]);
        let joints = f.m.areas[ar].joints.clone();
        f.m.add_area(joints.iter().rev().copied().collect(), f.shell);
        let issues = run(&f.m);
        assert_eq!(count(&issues, IssueKind::DuplicateFrames), 1);
        assert_eq!(count(&issues, IssueKind::DuplicateAreas), 1);
        // Duplicates do not also count as overlaps.
        assert_eq!(count(&issues, IssueKind::OverlappingFrames), 0);
        for i in &issues {
            if let Some(fix) = &i.fix {
                fix.apply(&mut f.m);
            }
        }
        assert_eq!(f.m.frames.len(), 1);
        assert!(f.m.frames.contains(fr));
        assert_eq!(f.m.areas.len(), 1);
        let issues = run(&f.m);
        assert_eq!(count(&issues, IssueKind::DuplicateFrames) + count(&issues, IssueKind::DuplicateAreas), 0);
    }

    #[test]
    fn overlapping_collinear_frames() {
        let mut f = fx();
        beam(&mut f);
        f.m.add_frame_between([2.0, 0.0, 0.0], [6.0, 0.0, 0.0], f.sec);
        // Touching end to end is fine.
        f.m.add_frame_between([6.0, 0.0, 0.0], [8.0, 0.0, 0.0], f.sec);
        // Same line but separate.
        f.m.add_frame_between([10.0, 0.0, 0.0], [12.0, 0.0, 0.0], f.sec);
        let issues = run(&f.m);
        assert_eq!(count(&issues, IssueKind::OverlappingFrames), 1, "{issues:?}");
        assert_eq!(count(&issues, IssueKind::CrossingFrames), 0);
    }

    #[test]
    fn crossing_without_shared_joint() {
        let mut f = fx();
        beam(&mut f);
        f.m.add_frame_between([2.0, -1.0, 0.0], [2.0, 1.0, 0.0], f.sec); // X crossing
        f.m.add_frame_between([1.0, 0.0, 1.0], [1.0, 0.0, 3.0], f.sec); // does not touch
        let issues = run(&f.m);
        assert_eq!(count(&issues, IssueKind::CrossingFrames), 1);
        let fix = issues.iter().find(|i| i.kind == IssueKind::CrossingFrames).unwrap().fix.clone().unwrap();
        fix.apply(&mut f.m);
        assert_eq!(count(&run(&f.m), IssueKind::CrossingFrames), 0);
        assert_eq!(f.m.frames.len(), 5);
    }

    #[test]
    fn t_junction_without_joint_is_reported_but_shared_joint_is_not() {
        let mut f = fx();
        beam(&mut f);
        f.m.add_frame_between([2.0, 0.0, 0.0], [2.0, 0.0, 3.0], f.sec); // ends on the beam's span
        assert_eq!(count(&run(&f.m), IssueKind::CrossingFrames), 1);
        let mut g = fx();
        beam(&mut g);
        g.m.add_frame_between([4.0, 0.0, 0.0], [4.0, 0.0, 3.0], g.sec); // shares the end joint
        assert_eq!(count(&run(&g.m), IssueKind::CrossingFrames), 0);
    }

    #[test]
    fn crossing_check_can_be_disabled() {
        let mut f = fx();
        beam(&mut f);
        f.m.add_frame_between([2.0, -1.0, 0.0], [2.0, 1.0, 0.0], f.sec);
        let opts = CheckOptions { crossings: false, ..Default::default() };
        assert_eq!(count(&check(&f.m, &opts), IssueKind::CrossingFrames), 0);
    }

    #[test]
    fn unconnected_joints() {
        let mut f = fx();
        beam(&mut f);
        let lone = f.m.add_joint([0.0, 5.0, 0.0]);
        let loaded = f.m.add_joint([0.0, 6.0, 0.0]);
        let supported = f.m.add_joint([0.0, 7.0, 0.0]);
        f.m.joints[supported].restraint = [true; 6];
        let p = f.m.add_pattern("D", PatternType::Dead, 0.0);
        f.m.add_joint_load(p, loaded, [0.0, 0.0, -1.0, 0.0, 0.0, 0.0]);
        let issues = run(&f.m);
        assert_eq!(count(&issues, IssueKind::UnconnectedJoints), 1);
        let i = issues.iter().find(|i| i.kind == IssueKind::UnconnectedJoints).unwrap();
        assert_eq!(i.objects, vec![ObjectRef::Joint(lone)]);
        i.fix.as_ref().unwrap().apply(&mut f.m);
        assert!(!f.m.joints.contains(lone) && f.m.joints.contains(loaded) && f.m.joints.contains(supported));
    }

    #[test]
    fn missing_supports_and_unsupported_parts() {
        let mut f = fx();
        f.m.add_frame_between([0.0; 3], [4.0, 0.0, 0.0], f.sec);
        let issues = run(&f.m);
        assert_eq!(count(&issues, IssueKind::NoSupports), 1);
        assert_eq!(count(&issues, IssueKind::UnsupportedPart), 0);
        // Add a supported part; the first one is now floating.
        let fr = f.m.add_frame_between([0.0, 10.0, 0.0], [4.0, 10.0, 0.0], f.sec);
        let (p, _) = f.m.frame_endpoints(fr);
        let a = f.m.joint_at(p, 1e-9).unwrap();
        f.m.joints[a].restraint = [true; 6];
        let issues = run(&f.m);
        assert_eq!(count(&issues, IssueKind::NoSupports), 0);
        assert_eq!(count(&issues, IssueKind::UnsupportedPart), 1);
        let part = issues.iter().find(|i| i.kind == IssueKind::UnsupportedPart).unwrap();
        assert_eq!(part.objects.len(), 2);
        assert_eq!(part.severity, Severity::Error);
    }

    #[test]
    fn warped_area() {
        let mut f = fx();
        supported_quad(&mut f, [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.5], [0.0, 2.0, 0.0]]);
        supported_quad(&mut f, [[5.0, 0.0, 0.0], [7.0, 0.0, 0.0], [7.0, 2.0, 0.0], [5.0, 2.0, 0.0]]);
        let issues = run(&f.m);
        assert_eq!(count(&issues, IssueKind::WarpedArea), 1, "{issues:?}");
    }

    #[test]
    fn short_frames_relative_to_model_size() {
        let mut f = fx();
        beam(&mut f);
        f.m.add_frame_between([0.0, 0.0, 0.0], [0.0, 0.0, 0.0005], f.sec);
        f.m.add_frame_between([4.0, 0.0, 0.0], [4.0, 0.0, 0.5], f.sec);
        let issues = run(&f.m);
        assert_eq!(count(&issues, IssueKind::ShortFrame), 1);
    }

    #[test]
    fn mesh_quality() {
        let mut f = fx();
        // Good square, then a 25:1 strip, a rhombus with a 10 degree corner, a concave quad and a sliver triangle.
        supported_quad(&mut f, [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]]);
        quad(&mut f, [[10.0, 0.0, 0.0], [35.0, 0.0, 0.0], [35.0, 1.0, 0.0], [10.0, 1.0, 0.0]]);
        let s = 10f64.to_radians();
        quad(&mut f, [[0.0, 10.0, 0.0], [2.0, 10.0, 0.0], [2.0 + 2.0 * s.cos(), 10.0 + 2.0 * s.sin(), 0.0], [2.0 * s.cos(), 10.0 + 2.0 * s.sin(), 0.0]]);
        quad(&mut f, [[0.0, 20.0, 0.0], [2.0, 20.0, 0.0], [0.5, 20.5, 0.0], [0.0, 22.0, 0.0]]);
        let j: Vec<JointId> = [[20.0, 20.0, 0.0], [24.0, 20.0, 0.0], [12.0, 20.4, 0.0]].iter().map(|&p| f.m.add_joint(p)).collect();
        f.m.add_area(j, f.shell);
        let issues = run(&f.m);
        assert_eq!(count(&issues, IssueKind::WarpedArea), 0);
        let distorted: Vec<_> = issues.iter().filter(|i| i.kind == IssueKind::DistortedArea).collect();
        assert_eq!(distorted.len(), 3, "{issues:?}");
        assert_eq!(distorted.iter().filter(|i| i.severity == Severity::Error).count(), 1);
        assert_eq!(count(&issues, IssueKind::PoorAspectRatio), 2, "{issues:?}");
    }

    #[test]
    fn unused_patterns_and_empty_cases() {
        let mut f = fx();
        let (_, _, fr) = beam(&mut f);
        f.m.add_pattern_with_case("D", PatternType::Dead, 1.0);
        let live = f.m.add_pattern("L", PatternType::Live, 0.0); // loaded, no case
        f.m.add_frame_load(live, fr, FrameLoadKind::uniform(LoadDirection::Gravity, 1e3));
        f.m.add_pattern_with_case("W", PatternType::Wind, 0.0); // case without loads
        let issues = run(&f.m);
        assert_eq!(count(&issues, IssueKind::UnusedPattern), 1);
        assert_eq!(count(&issues, IssueKind::EmptyCase), 1);
        assert!(issues.iter().all(|i| i.severity == Severity::Info), "{issues:?}");
        let up = issues.iter().find(|i| i.kind == IssueKind::UnusedPattern).unwrap();
        assert_eq!(up.objects, vec![ObjectRef::Frame(fr)]);
    }

    #[test]
    fn templates_have_no_errors_or_warnings() {
        let models = [
            ("continuous_beam", templates::continuous_beam(&[5.0, 6.0, 5.0])),
            ("portal", templates::portal_frame_2d(3, 6.0, 4, 3.5)),
            ("truss", templates::pratt_truss_2d(8, 3.0, 3.0)),
            ("space_frame", templates::space_frame(3, 6.0, 2, 5.0, 3, 3.5)),
            ("slab_building", templates::slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2)),
            ("slab_building_unmeshed", templates::slab_building(3, 6.0, 3, 6.0, 2, 3.5, 1)),
        ];
        for (name, m) in models {
            let bad: Vec<_> = run(&m).into_iter().filter(|i| i.severity != Severity::Info).collect();
            assert!(bad.is_empty(), "{name}: {bad:?}");
        }
        // A blank grid has no elements: only that remark is expected.
        let blank = run(&templates::blank(3, 6.0, 3, 6.0, 2, 3.0));
        assert!(blank.iter().all(|i| i.kind == IssueKind::Definition || i.severity == Severity::Info), "{blank:?}");
    }

    /// `Model::add_frame` numbers frames by scanning all names, which is quadratic.
    fn fast_frame(m: &mut Model, i: JointId, j: JointId, section: SectionId) {
        m.frames.insert(crate::model::Frame {
            name: "f".into(),
            joint_i: i,
            joint_j: j,
            section,
            angle: 0.0,
            releases: Default::default(),
            offsets: Default::default(),
            auto_select: None,
        });
    }

    #[test]
    fn grid_check_of_50k_frames_is_fast() {
        let mut f = fx();
        let n = 26usize;
        let mut ids = vec![JointId(0); n * n * n];
        for x in 0..n {
            for y in 0..n {
                for z in 0..n {
                    ids[(x * n + y) * n + z] = f.m.joints.insert(crate::model::Joint::new("j", [x as f64 * 3.0, y as f64 * 3.0, z as f64 * 3.5]));
                }
            }
        }
        for x in 0..n {
            for y in 0..n {
                for z in 0..n {
                    let a = ids[(x * n + y) * n + z];
                    if z == 0 {
                        f.m.joints[a].restraint = [true; 6];
                    }
                    if x + 1 < n {
                        fast_frame(&mut f.m, a, ids[((x + 1) * n + y) * n + z], f.sec);
                    }
                    if y + 1 < n {
                        fast_frame(&mut f.m, a, ids[(x * n + y + 1) * n + z], f.sec);
                    }
                    if z + 1 < n {
                        fast_frame(&mut f.m, a, ids[(x * n + y) * n + z + 1], f.sec);
                    }
                }
            }
        }
        assert!(f.m.frames.len() >= 50_000, "{}", f.m.frames.len());
        let t = std::time::Instant::now();
        let issues = run(&f.m);
        let secs = t.elapsed().as_secs_f64();
        println!("model check of {} frames, {} joints: {secs:.3} s", f.m.frames.len(), f.m.joints.len());
        assert!(issues.iter().all(|i| i.severity == Severity::Info), "{:?}", &issues[..issues.len().min(3)]);
        assert!(secs < 3.0, "took {secs} s");
    }
}
