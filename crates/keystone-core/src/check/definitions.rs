//! Definitions: model validation, member sets and load definitions.

use super::*;

pub(super) fn wrap_validate(model: &Model, out: &mut Vec<ModelIssue>) {
    for i in model.validate() {
        // Reported with more detail below.
        if i.message == "no joint is restrained or supported by a spring" {
            continue;
        }
        let severity = match i.severity {
            crate::model::Severity::Error => Severity::Error,
            crate::model::Severity::Warning => Severity::Warning,
        };
        // Joints, frames and areas the message names become its objects.
        let objects = crate::message::named_objects(model, &i.message);
        push(out, severity, IssueKind::Definition, i.message, objects, None);
    }
}

/// Member sets whose frames are not one continuous, straight member, sets
/// with frames of different sections (designed frame by frame) and frames
/// listed in more than one set.
pub(super) fn member_sets(model: &Model, out: &mut Vec<ModelIssue>) {
    let mut owner: HashMap<FrameId, MemberSetId> = HashMap::new();
    for (id, set) in model.member_sets.iter() {
        let objects: Vec<ObjectRef> = set.frames.iter().copied().filter(|&f| model.frames.contains(f)).map(ObjectRef::Frame).collect();
        let fix = Some(QuickFix::DissolveMemberSet(id));
        if let Err(e) = crate::groups::member_set::layout(model, &set.frames) {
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

pub(super) fn load_definitions(model: &Model, out: &mut Vec<ModelIssue>) {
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

/// Joint constraints that tie nothing (fewer than two joints, a weld with no
/// joints within its tolerance) and joints the analysis leaves out of them
/// (joints with local axes in constraints other than Local, restrained
/// constrained DOFs).
pub(super) fn joint_constraints(model: &Model, out: &mut Vec<ModelIssue>) {
    for (id, c) in model.constraints.iter() {
        let joints = model.constraint_joints(id);
        let objects: Vec<ObjectRef> = joints.iter().map(|&j| ObjectRef::Joint(j)).collect();
        if joints.len() < 2 {
            let msg = format!("Joint constraint {} has {} joint(s) and ties nothing", c.name, joints.len());
            push(out, Severity::Warning, IssueKind::JointConstraint, msg, objects, None);
            continue;
        }
        if let ConstraintKind::Weld { tolerance, .. } = c.kind {
            let close = joints.iter().enumerate().any(|(n, &a)| {
                joints[n + 1..].iter().any(|&b| distance(model.joints[a].position, model.joints[b].position) <= tolerance)
            });
            if !close {
                let msg = format!("Weld {}: no two of its joints lie within {} m of each other; nothing is welded", c.name, tolerance);
                push(out, Severity::Warning, IssueKind::JointConstraint, msg, objects, None);
                continue;
            }
        }
        if !matches!(c.kind, ConstraintKind::Local { .. }) {
            let rotated: Vec<ObjectRef> = joints.iter().filter(|&&j| model.joints[j].rotation().is_some()).map(|&j| ObjectRef::Joint(j)).collect();
            if !rotated.is_empty() {
                let msg = format!(
                    "{} joint(s) of constraint {} have local axes and are left out of it (only Local constraints follow joint local axes)",
                    rotated.len(),
                    c.name
                );
                push(out, Severity::Warning, IssueKind::JointConstraint, msg, rotated, None);
            }
        }
        let (kind, note) = model.resolved_constraint_kind(id);
        if let Some(note) = note {
            push(out, Severity::Info, IssueKind::JointConstraint, format!("Joint constraint {} (axis Auto): {note}", c.name), objects.clone(), None);
        }
        let dofs = kind.constrained();
        let restrained: Vec<ObjectRef> = joints
            .iter()
            .filter(|&&j| (0..6).any(|d| dofs[d] && model.joints[j].restraint[d]))
            .map(|&j| ObjectRef::Joint(j))
            .collect();
        if !restrained.is_empty() {
            let msg = format!(
                "{} joint(s) of constraint {} are restrained in a constrained DOF; the restraint governs and that DOF leaves the constraint",
                restrained.len(),
                c.name
            );
            push(out, Severity::Info, IssueKind::JointConstraint, msg, restrained, None);
        }
    }
}
