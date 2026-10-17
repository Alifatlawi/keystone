//! Locked groups: objects protected against edits.
//!
//! RFEM 6 locks layers "to prevent objects from being accidentally moved or
//! deleted"; SAP2000 locks only the whole model (Options › Lock Model:
//! Edit, Draw, Define and Assign commands that change objects are refused,
//! while groups, views and display stay free). Keystone locks per group:
//! an edit is refused when it would change or delete an object of a locked
//! group. What counts is the object itself (its geometry, connectivity and
//! the properties and assignments stored on it: section, releases,
//! supports, modifiers, axes, insertion point, mesh, springs, a floor load
//! area's own loads). The joints that a locked frame, area or floor load
//! area connects keep their position and cannot be deleted (moving them
//! would move the locked object), but they can get supports or loads
//! unless they are in a locked group themselves.
//!
//! Loads assigned by pattern (joint, frame and area loads) are separate
//! objects (as in RFEM) and stay editable: generated loads (floor, wind,
//! seismic, snow) must follow the model. Group membership stays editable
//! too (as SAP2000 leaves group commands free when the model is locked).
//!
//! The check compares the model before and after an edit
//! ([`lock_violation`]); the session undoes a refused edit and reports
//! the message.

use super::group::ObjectRef;
use crate::ids::*;
use crate::model::Model;

/// An edit that would change objects of a locked group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockViolation {
    pub group: GroupId,
    /// The group's name.
    pub group_name: String,
    /// The objects the edit would change or delete (labels in the message).
    pub objects: Vec<ObjectRef>,
    /// The message for the user, naming the group and the objects.
    pub message: String,
}

/// The label of `o` in `m` ("joint 12", "frame B3"), or its kind when it does not exist there.
pub fn object_label(m: &Model, o: ObjectRef) -> String {
    let name = match o {
        ObjectRef::Joint(id) => m.joints.get(id).map(|x| x.name.clone()),
        ObjectRef::Frame(id) => m.frames.get(id).map(|x| x.name.clone()),
        ObjectRef::Area(id) => m.areas.get(id).map(|x| x.name.clone()),
        ObjectRef::LoadArea(id) => m.load_areas.get(id).map(|x| x.name.clone()),
        ObjectRef::MemberSet(id) => m.member_sets.get(id).map(|x| x.name.clone()),
        ObjectRef::Opening(id) => m.openings.get(id).map(|x| x.name.clone()),
    };
    let kind = match o {
        ObjectRef::Joint(_) => "joint",
        ObjectRef::Frame(_) => "frame",
        ObjectRef::Area(_) => "area",
        ObjectRef::LoadArea(_) => "floor load area",
        ObjectRef::MemberSet(_) => "member set",
        ObjectRef::Opening(_) => "opening",
    };
    match name {
        Some(n) => format!("{kind} {n}"),
        None => kind.to_string(),
    }
}

/// The objects of `group` (locked in `before`) that differ in `after`.
fn changed_objects(before: &Model, after: &Model, group: GroupId) -> Vec<ObjectRef> {
    let objects = before.group_objects(group);
    let mut out = Vec::new();
    for &j in &objects.joints {
        if after.joints.get(j) != before.joints.get(j) {
            out.push(ObjectRef::Joint(j));
        }
    }
    for &f in &objects.frames {
        if after.frames.get(f) != before.frames.get(f) {
            out.push(ObjectRef::Frame(f));
        }
    }
    for &a in &objects.areas {
        if after.areas.get(a) != before.areas.get(a) {
            out.push(ObjectRef::Area(a));
        }
    }
    for &a in &objects.load_areas {
        if after.load_areas.get(a) != before.load_areas.get(a) {
            out.push(ObjectRef::LoadArea(a));
        }
    }
    for &s in &objects.member_sets {
        if after.member_sets.get(s) != before.member_sets.get(s) {
            out.push(ObjectRef::MemberSet(s));
        }
    }
    for &o in &objects.openings {
        if after.openings.get(o) != before.openings.get(o) {
            out.push(ObjectRef::Opening(o));
        }
    }
    // Joints that the group's frames, areas, load areas and openings connect: they
    // may not move or disappear (the locked object would move with them).
    for j in objects.all_joints(before) {
        if objects.joints.contains(&j) {
            continue;
        }
        let moved = match (before.joints.get(j), after.joints.get(j)) {
            (Some(b), Some(a)) => a.position != b.position,
            _ => true,
        };
        if moved {
            out.push(ObjectRef::Joint(j));
        }
    }
    out
}

/// The first locked group (of `before`) whose objects the change from
/// `before` to `after` would move, change or delete, with a message naming
/// the group and the objects. `None` when no group is locked or the locked
/// objects are untouched.
pub fn lock_violation(before: &Model, after: &Model) -> Option<LockViolation> {
    for (id, g) in before.groups.iter().filter(|(_, g)| g.locked) {
        let objects = changed_objects(before, after, id);
        if objects.is_empty() {
            continue;
        }
        const SHOWN: usize = 3;
        let mut names: Vec<String> = objects.iter().take(SHOWN).map(|&o| object_label(before, o)).collect();
        if objects.len() > SHOWN {
            names.push(format!("{} more", objects.len() - SHOWN));
        }
        let message = format!(
            "Refused: group {} is locked and the edit would change {}. Unlock the group (Define › Groups… or the navigator) to edit its objects.",
            g.name,
            names.join(", ")
        );
        return Some(LockViolation { group: id, group_name: g.name.clone(), objects, message });
    }
    None
}

/// True when some group is locked.
pub fn any_locked(m: &Model) -> bool {
    m.groups.values().any(|g| g.locked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::groups::ObjectSet;
    use crate::templates;
    use std::collections::BTreeSet;

    fn locked_model() -> (Model, GroupId, FrameId) {
        let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.0);
        let beam = m.frames.ids().find(|&f| {
            let (a, b) = m.frame_endpoints(f);
            a[2] > 1.0 && b[2] > 1.0
        });
        let beam = beam.unwrap();
        let g = m.add_group("BEAM", &ObjectSet { frames: BTreeSet::from([beam]), ..Default::default() });
        m.groups[g].locked = true;
        (m, g, beam)
    }

    #[test]
    fn changing_or_deleting_a_locked_object_is_a_violation() {
        let (m, g, beam) = locked_model();
        let mut after = m.clone();
        after.frames[beam].angle = 90.0;
        let v = lock_violation(&m, &after).expect("a locked frame changed");
        assert_eq!(v.group, g);
        assert_eq!(v.objects, vec![ObjectRef::Frame(beam)]);
        assert!(v.message.contains("group BEAM is locked"), "{}", v.message);
        assert!(v.message.contains(&format!("frame {}", m.frames[beam].name)), "{}", v.message);

        let mut after = m.clone();
        after.delete_frames(&BTreeSet::from([beam]));
        assert!(lock_violation(&m, &after).is_some(), "deleted");
    }

    #[test]
    fn the_joints_of_a_locked_frame_keep_their_place_but_take_supports() {
        let (m, _, beam) = locked_model();
        let ji = m.frames[beam].joint_i;
        let mut after = m.clone();
        after.joints[ji].position[0] += 0.5;
        let v = lock_violation(&m, &after).expect("moving an end joint moves the frame");
        assert_eq!(v.objects, vec![ObjectRef::Joint(ji)]);
        let mut after = m.clone();
        after.joints[ji].restraint = [true; 6];
        assert_eq!(lock_violation(&m, &after), None, "a support on the joint leaves the frame unchanged");
    }

    #[test]
    fn unlocked_groups_other_objects_and_membership_are_free() {
        let (mut m, g, beam) = locked_model();
        let other = m.frames.ids().find(|&f| f != beam).unwrap();
        let mut after = m.clone();
        after.frames[other].angle = 45.0;
        after.groups[g].objects.frames.insert(other);
        assert_eq!(lock_violation(&m, &after), None);
        m.groups[g].locked = false;
        let mut after = m.clone();
        after.frames[beam].angle = 90.0;
        assert_eq!(lock_violation(&m, &after), None);
        assert!(!any_locked(&m));
    }

    #[test]
    fn a_locked_opening_cannot_change_move_or_go() {
        let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.0);
        let js = [[1.0, 0.0, 1.0], [2.0, 0.0, 1.0], [2.0, 0.0, 2.0]].iter().map(|&p| m.add_joint(p)).collect::<Vec<_>>();
        let o = m.add_opening(js.clone());
        let g = m.add_group("HOLE", &ObjectSet { openings: BTreeSet::from([o]), ..Default::default() });
        assert_eq!(m.group_objects(g).summary(), "1 opening");
        m.groups[g].locked = true;
        let mut after = m.clone();
        after.delete_openings(&BTreeSet::from([o]));
        let v = lock_violation(&m, &after).expect("deleting a locked opening");
        assert_eq!(v.objects, vec![ObjectRef::Opening(o)]);
        assert!(v.message.contains(&format!("opening {}", m.openings[o].name)), "{}", v.message);
        let mut after = m.clone();
        after.joints[js[0]].position[0] = 1.5;
        assert_eq!(lock_violation(&m, &after).unwrap().objects, vec![ObjectRef::Joint(js[0])], "its corners keep their place");
        // Deleting an unlocked opening takes it out of its groups.
        m.groups[g].locked = false;
        m.delete_openings(&BTreeSet::from([o]));
        assert!(m.groups[g].objects.is_empty());
    }

    #[test]
    fn locked_flag_is_left_out_of_files_while_unlocked() {
        let (mut m, g, _) = locked_model();
        let text = serde_json::to_string(&m.groups[g]).unwrap();
        assert!(text.contains("\"locked\":true"), "{text}");
        m.groups[g].locked = false;
        let text = serde_json::to_string(&m.groups[g]).unwrap();
        assert!(!text.contains("locked"), "{text}");
        let back: crate::groups::Group = serde_json::from_str(&text).unwrap();
        assert!(!back.locked);
    }
}
