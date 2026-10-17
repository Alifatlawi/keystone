//! Joining collinear frames.

use super::*;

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
        // Curved frames are not joined (they are not collinear with anything).
        if fr.joint_i == fr.joint_j || fr.curve.is_some() {
            continue;
        }
        at_joint.entry(fr.joint_i).or_default().push(f);
        at_joint.entry(fr.joint_j).or_default().push(f);
    }
    // Uniform temperatures and gradients (whole-member loads) per pattern.
    let temperatures = |model: &Model, f: FrameId| -> BTreeMap<(PatternId, u8), f64> {
        let mut out: BTreeMap<(PatternId, u8), f64> = BTreeMap::new();
        for l in model.frame_loads.iter().filter(|l| l.frame == f) {
            let key = match l.kind {
                FrameLoadKind::Temperature { delta } => Some((0, delta)),
                FrameLoadKind::TemperatureGradient { direction: LoadDirection::Local3, delta } => Some((2, delta)),
                FrameLoadKind::TemperatureGradient { delta, .. } => Some((1, delta)),
                // Imposed strains and curvatures likewise; changes of length add up.
                FrameLoadKind::Strain { strain: FrameStrain::Axial, value } => Some((3, value)),
                FrameLoadKind::Strain { strain: FrameStrain::Curvature2, value } => Some((4, value)),
                FrameLoadKind::Strain { strain: FrameStrain::Curvature3, value } => Some((5, value)),
                _ => None,
            };
            if let Some((k, delta)) = key {
                *out.entry((l.pattern, k)).or_default() += delta;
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
            && fa.same_assignments(fb)
            && fa.insertion.offset_j == fb.insertion.offset_i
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
            let kind = match l.relative_kind(lengths[k]) {
                FrameLoadKind::Distributed { direction, start, end, value_start, value_end } => {
                    FrameLoadKind::Distributed { direction, start: map(k, start), end: map(k, end), value_start, value_end }
                }
                FrameLoadKind::Point { direction, at, value } => FrameLoadKind::Point { direction, at: map(k, at), value },
                FrameLoadKind::PointMoment { direction, at, value } => FrameLoadKind::PointMoment { direction, at: map(k, at), value },
                // Equal on every piece (checked above): keep the first piece's.
                FrameLoadKind::Strain { strain: FrameStrain::Elongation, value } => FrameLoadKind::Strain { strain: FrameStrain::Elongation, value },
                FrameLoadKind::Temperature { .. } | FrameLoadKind::TemperatureGradient { .. } | FrameLoadKind::Strain { .. } if k > 0 => continue,
                kind @ (FrameLoadKind::Temperature { .. } | FrameLoadKind::TemperatureGradient { .. } | FrameLoadKind::Strain { .. }) => kind,
            };
            let mut joined = crate::loads::FrameLoad { frame: head, kind, absolute: false, ..l.clone() };
            if l.absolute {
                joined.make_absolute(total);
            }
            loads.push(joined);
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
        f.releases.set_end_from(true, &last.releases);
        f.offsets.j = last.offsets.j;
        f.insertion.offset_j = last.insertion.offset_j;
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
                || jt.diaphragm.is_some()
                || !jt.constraints.is_empty();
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
pub(super) fn merge_continuous_loads(mut loads: Vec<crate::loads::FrameLoad>) -> Vec<crate::loads::FrameLoad> {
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
            for prev in out.iter_mut().filter(|p| p.pattern == l.pattern && p.generated == l.generated && p.absolute == l.absolute && p.projected == l.projected) {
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
