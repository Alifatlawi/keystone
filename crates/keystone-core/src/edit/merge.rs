//! Merging coincident joints.

use super::*;

/// Merges joints closer than `tolerance`. The lowest id survives; restraints are
/// OR-ed, springs and masses summed, the first diaphragm kept. Frames, areas, joint
/// loads and displacements are re-pointed. Frames that collapse to zero length are
/// deleted; quads that collapse to triangles become 3-joint areas and areas that
/// become degenerate are deleted. Duplicate frames between the same joints are
/// left alone. Returns the number of joints removed.
pub fn merge_joints(model: &mut Model, tolerance: f64) -> usize {
    merge_joints_in(model, tolerance, None)
}

/// [`merge_joints`] restricted to the joints of `only` (all joints when `None`).
pub fn merge_joints_in(model: &mut Model, tolerance: f64, only: Option<&BTreeSet<JointId>>) -> usize {
    let list: Vec<(JointId, V3)> =
        model.joints.iter().filter(|(id, _)| only.is_none_or(|s| s.contains(id))).map(|(id, j)| (id, j.position)).collect();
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
        for c in d.constraints {
            if !k.constraints.contains(&c) {
                k.constraints.push(c);
            }
        }
        k.local_axes = k.local_axes.or(d.local_axes);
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
    model.joint_patterns_after_merge(&remap);
    model.groups_after_merge(&remap);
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
            // Curved edges stay with their corners unless corners merged away.
            if joints.len() != model.areas[id].joints.len() && model.areas[id].is_curved() {
                model.areas[id].curves.clear();
            }
            model.areas[id].joints = joints;
            model.areas[id].remap_edge_joints(&remap);
        }
    }
    model.delete_areas(&dead_areas);
    let mut dead_load_areas = BTreeSet::new();
    let ids: Vec<LoadAreaId> = model.load_areas.ids().collect();
    for id in ids {
        let mut joints: Vec<JointId> = model.load_areas[id].joints.iter().map(|&j| re(j)).collect();
        joints.dedup();
        while joints.len() > 1 && joints.first() == joints.last() {
            joints.pop();
        }
        let distinct: BTreeSet<JointId> = joints.iter().copied().collect();
        if joints.len() < 3 || distinct.len() != joints.len() {
            dead_load_areas.insert(id);
        } else if model.load_areas[id].joints != joints {
            model.load_areas[id].joints = joints;
        }
    }
    model.delete_load_areas(&dead_load_areas);
    let mut dead_openings = BTreeSet::new();
    let ids: Vec<OpeningId> = model.openings.ids().collect();
    for id in ids {
        let mut joints: Vec<JointId> = model.openings[id].joints.iter().map(|&j| re(j)).collect();
        joints.dedup();
        while joints.len() > 1 && joints.first() == joints.last() {
            joints.pop();
        }
        let distinct: BTreeSet<JointId> = joints.iter().copied().collect();
        if joints.len() < 3 || distinct.len() != joints.len() {
            dead_openings.insert(id);
        } else if model.openings[id].joints != joints {
            model.openings[id].joints = joints;
        }
    }
    model.delete_openings(&dead_openings);
    remap.len()
}
