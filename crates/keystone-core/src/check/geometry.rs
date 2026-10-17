//! Geometry: coincident joints, duplicate objects, overlapping and crossing frames.

use super::*;

pub(super) fn cell_of(p: V3, h: f64) -> (i64, i64, i64) {
    ((p[0] / h).floor() as i64, (p[1] / h).floor() as i64, (p[2] / h).floor() as i64)
}

pub(super) fn find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

pub(super) fn union(parent: &mut [usize], a: usize, b: usize) {
    let (x, y) = (find(parent, a), find(parent, b));
    parent[x.max(y)] = x.min(y);
}

pub(super) fn coincident_joints(model: &Model, tol: f64, out: &mut Vec<ModelIssue>) {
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
                        let share = || {
                            let (a, b) = (&model.joints[list[k].0].constraints, &model.joints[list[o].0].constraints);
                            a.iter().any(|c| b.contains(c))
                        };
                        if o > k && distance(*p, list[o].1) <= tol && !share() {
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

pub(super) fn duplicate_frames(model: &Model, out: &mut Vec<ModelIssue>) {
    // Frames on the same joints are duplicates when they take the same path:
    // both straight, or curved through the same middle point (two halves of
    // a ring share their joints and are not duplicates).
    let tol = model.merge_tolerance().max(1e-12);
    type PathKey = (JointId, JointId, Option<[i64; 3]>);
    let mut seen: HashMap<PathKey, Vec<FrameId>> = HashMap::new();
    for (id, f) in model.frames.iter() {
        let path = model.frame_arc(id).map(|arc| arc.point(0.5 * arc.angle).map(|v| (v / tol).round() as i64));
        seen.entry((f.joint_i.min(f.joint_j), f.joint_i.max(f.joint_j), path)).or_default().push(id);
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

pub(super) fn duplicate_areas(model: &Model, out: &mut Vec<ModelIssue>) {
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

pub(super) struct Seg {
    id: FrameId,
    ji: JointId,
    jj: JointId,
    a: V3,
    b: V3,
    lo: V3,
    hi: V3,
}

pub(super) enum Hit {
    Overlap(f64),
    Crossing,
}

/// Closest parameters (s on p0-p1, t on q0-q1, both clamped to 0..=1).
pub(super) fn closest_params(p0: V3, p1: V3, q0: V3, q1: V3) -> (f64, f64) {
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

pub(super) fn test_pair(p: &Seg, q: &Seg, tol: f64) -> Option<Hit> {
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

pub(super) fn frame_pairs(model: &Model, tol: f64, out: &mut Vec<ModelIssue>) {
    let mut segs: Vec<Seg> = Vec::with_capacity(model.frames.len());
    for (id, f) in model.frames.iter() {
        let (Some(a), Some(b)) = (model.joints.get(f.joint_i), model.joints.get(f.joint_j)) else { continue };
        let (a, b) = (a.position, b.position);
        let len = distance(a, b);
        // Curved frames are left out of the straight-line overlap and crossing tests.
        if f.joint_i == f.joint_j || len <= tol || !len.is_finite() || f.curve.is_some() {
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
