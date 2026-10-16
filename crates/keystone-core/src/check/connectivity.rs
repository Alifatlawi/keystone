//! Connectivity: unconnected and unsupported parts.

use super::*;

pub(super) fn connectivity(model: &Model, out: &mut Vec<ModelIssue>) {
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
    // So are the joints of a joint constraint (a weld: those within its
    // tolerance), which also makes them used.
    let mut members: HashMap<ConstraintId, Vec<usize>> = HashMap::new();
    for (k, &id) in ids.iter().enumerate() {
        for &c in &model.joints[id].constraints {
            members.entry(c).or_default().push(k);
        }
    }
    for (c, ks) in &members {
        let Some(con) = model.constraints.get(*c) else { continue };
        if let ConstraintKind::Weld { tolerance, .. } = con.kind {
            for (n, &a) in ks.iter().enumerate() {
                for &b in &ks[n + 1..] {
                    if distance(model.joints[ids[a]].position, model.joints[ids[b]].position) <= tolerance {
                        union(&mut parent, a, b);
                        used[a] = true;
                        used[b] = true;
                    }
                }
            }
        } else if ks.len() >= 2 {
            for &k in ks {
                union(&mut parent, ks[0], k);
                used[k] = true;
            }
        }
    }
    let springs = model.spring_supported_joints();
    let supported = |id: JointId| model.joints[id].is_supported() || springs.contains(&id);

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
    if !model.has_supports() {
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
        e.1 |= supported(id);
    }
    let mut free: Vec<Vec<JointId>> = comps.into_values().filter(|c| !c.1).map(|c| c.0).collect();
    free.sort();
    for joints in free {
        let msg = format!("A connected part of the structure with {} joints has no support and would move as a rigid body", joints.len());
        push(out, Severity::Error, IssueKind::UnsupportedPart, msg, joints.iter().map(|&j| ObjectRef::Joint(j)).collect(), None);
    }
}
