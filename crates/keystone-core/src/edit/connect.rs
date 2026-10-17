//! Disconnecting and connecting joints (SAP2000's Edit Points › Disconnect
//! and Connect).

use super::*;
use crate::groups::group::ObjectRef;
use crate::model::Joint;

/// Gives every object connected to one of `joints` its own joint: the first
/// object (frames first, then areas, then floor load areas, in id order)
/// keeps the joint, each other one gets a new joint at the same place.
/// New joints copy the restraint, local axes and diaphragm (so a support stays
/// a support) and join the joint's groups; springs, masses and loads stay on
/// the original joint. Member sets that lose their continuity are dissolved.
/// Returns the new joints.
pub fn disconnect_joints(model: &mut Model, joints: &BTreeSet<JointId>) -> Vec<JointId> {
    let mut created = Vec::new();
    for &j in joints {
        let Some(original) = model.joints.get(j).cloned() else { continue };
        let mut users: Vec<ObjectRef> = Vec::new();
        users.extend(model.frames.iter().filter(|(_, f)| f.joint_i == j || f.joint_j == j).map(|(id, _)| ObjectRef::Frame(id)));
        users.extend(model.areas.iter().filter(|(_, a)| a.joints.contains(&j)).map(|(id, _)| ObjectRef::Area(id)));
        users.extend(model.load_areas.iter().filter(|(_, a)| a.joints.contains(&j)).map(|(id, _)| ObjectRef::LoadArea(id)));
        if users.len() < 2 {
            continue;
        }
        let groups = model.groups_of(ObjectRef::Joint(j));
        for user in users.into_iter().skip(1) {
            let name = model.joints.next_numeric_name();
            let mut copy = Joint::new(name, original.position);
            copy.restraint = original.restraint;
            copy.local_axes = original.local_axes;
            copy.diaphragm = original.diaphragm;
            copy.constraints = original.constraints.clone();
            let nj = model.joints.insert(copy);
            for &g in &groups {
                model.groups[g].objects.joints.insert(nj);
            }
            match user {
                ObjectRef::Frame(f) => {
                    let fr = &mut model.frames[f];
                    // A frame that starts and ends at `j` has zero length; it is
                    // left alone.
                    if fr.joint_i == j && fr.joint_j != j {
                        fr.joint_i = nj;
                    } else if fr.joint_j == j && fr.joint_i != j {
                        fr.joint_j = nj;
                    }
                }
                ObjectRef::Area(a) => {
                    for x in model.areas[a].joints.iter_mut().filter(|x| **x == j) {
                        *x = nj;
                    }
                    model.areas[a].remap_edge_joints(&BTreeMap::from([(j, nj)]));
                }
                ObjectRef::LoadArea(a) => {
                    let joints: Vec<JointId> = model.load_areas[a].joints.iter().map(|&x| if x == j { nj } else { x }).collect();
                    model.load_areas[a].joints = joints;
                }
                ObjectRef::Joint(_) | ObjectRef::MemberSet(_) | ObjectRef::Opening(_) => {}
            }
            created.push(nj);
        }
    }
    dissolve_broken_member_sets(model);
    created
}

/// Merges those of `joints` that share a position (within `tolerance`), as
/// [`merge_joints`] does for the whole model: the lowest id survives,
/// restraints are combined and objects re-pointed. Returns the number of
/// joints removed.
pub fn connect_joints(model: &mut Model, joints: &BTreeSet<JointId>, tolerance: f64) -> usize {
    let removed = merge_joints_in(model, tolerance, Some(joints));
    dissolve_broken_member_sets(model);
    removed
}

/// Removes member sets whose frames no longer form one continuous member.
pub(crate) fn dissolve_broken_member_sets(model: &mut Model) {
    let broken: Vec<MemberSetId> = model.member_sets.ids().filter(|&id| model.member_set_layout(id).is_err()).collect();
    for id in broken {
        model.delete_member_set(id);
    }
}
