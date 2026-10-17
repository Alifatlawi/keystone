//! Groups: named sets of objects (joints, frames, areas, floor load areas,
//! member sets and openings) with a colour, saved with the model.
//!
//! A group only lists objects; it changes nothing in the analysis. Later
//! features take their objects from groups: section cuts, report chapters,
//! design groups. They read a group through [`Model::group_objects`] (the
//! listed objects that still exist) or [`Model::group_frames`] (its frames,
//! with the frames of its member sets).
//!
//! The model keeps groups consistent with its objects: deleting an object
//! removes it from every group, merging joints keeps the surviving joint in
//! the groups of the merged ones, and splitting a frame or dividing an area
//! puts the new pieces in the groups of the original.

use crate::ids::*;
use crate::model::Model;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One object of the model that a group can hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectRef {
    Joint(JointId),
    Frame(FrameId),
    Area(AreaId),
    LoadArea(LoadAreaId),
    MemberSet(MemberSetId),
    /// An opening (a hole in the areas it overlaps).
    Opening(OpeningId),
}

/// A set of model objects by kind. Serialised with the empty kinds left out.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ObjectSet {
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub joints: BTreeSet<JointId>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub frames: BTreeSet<FrameId>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub areas: BTreeSet<AreaId>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub load_areas: BTreeSet<LoadAreaId>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub member_sets: BTreeSet<MemberSetId>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub openings: BTreeSet<OpeningId>,
}

impl ObjectSet {
    pub fn is_empty(&self) -> bool {
        self.joints.is_empty()
            && self.frames.is_empty()
            && self.areas.is_empty()
            && self.load_areas.is_empty()
            && self.member_sets.is_empty()
            && self.openings.is_empty()
    }

    /// Number of objects of every kind together.
    pub fn len(&self) -> usize {
        self.joints.len() + self.frames.len() + self.areas.len() + self.load_areas.len() + self.member_sets.len() + self.openings.len()
    }

    pub fn contains(&self, o: ObjectRef) -> bool {
        match o {
            ObjectRef::Joint(id) => self.joints.contains(&id),
            ObjectRef::Frame(id) => self.frames.contains(&id),
            ObjectRef::Area(id) => self.areas.contains(&id),
            ObjectRef::LoadArea(id) => self.load_areas.contains(&id),
            ObjectRef::MemberSet(id) => self.member_sets.contains(&id),
            ObjectRef::Opening(id) => self.openings.contains(&id),
        }
    }

    /// Adds `o`; false when it was there already.
    pub fn insert(&mut self, o: ObjectRef) -> bool {
        match o {
            ObjectRef::Joint(id) => self.joints.insert(id),
            ObjectRef::Frame(id) => self.frames.insert(id),
            ObjectRef::Area(id) => self.areas.insert(id),
            ObjectRef::LoadArea(id) => self.load_areas.insert(id),
            ObjectRef::MemberSet(id) => self.member_sets.insert(id),
            ObjectRef::Opening(id) => self.openings.insert(id),
        }
    }

    /// Removes `o`; false when it was not there.
    pub fn remove(&mut self, o: ObjectRef) -> bool {
        match o {
            ObjectRef::Joint(id) => self.joints.remove(&id),
            ObjectRef::Frame(id) => self.frames.remove(&id),
            ObjectRef::Area(id) => self.areas.remove(&id),
            ObjectRef::LoadArea(id) => self.load_areas.remove(&id),
            ObjectRef::MemberSet(id) => self.member_sets.remove(&id),
            ObjectRef::Opening(id) => self.openings.remove(&id),
        }
    }

    /// Every object, kind by kind.
    pub fn iter(&self) -> impl Iterator<Item = ObjectRef> + '_ {
        self.joints
            .iter()
            .map(|&j| ObjectRef::Joint(j))
            .chain(self.frames.iter().map(|&f| ObjectRef::Frame(f)))
            .chain(self.areas.iter().map(|&a| ObjectRef::Area(a)))
            .chain(self.load_areas.iter().map(|&a| ObjectRef::LoadArea(a)))
            .chain(self.member_sets.iter().map(|&s| ObjectRef::MemberSet(s)))
            .chain(self.openings.iter().map(|&o| ObjectRef::Opening(o)))
    }

    /// Adds every object of `other`.
    pub fn extend(&mut self, other: &ObjectSet) {
        self.joints.extend(other.joints.iter().copied());
        self.frames.extend(other.frames.iter().copied());
        self.areas.extend(other.areas.iter().copied());
        self.load_areas.extend(other.load_areas.iter().copied());
        self.member_sets.extend(other.member_sets.iter().copied());
        self.openings.extend(other.openings.iter().copied());
    }

    /// Removes every object of `other`.
    pub fn subtract(&mut self, other: &ObjectSet) {
        self.joints.retain(|x| !other.joints.contains(x));
        self.frames.retain(|x| !other.frames.contains(x));
        self.areas.retain(|x| !other.areas.contains(x));
        self.load_areas.retain(|x| !other.load_areas.contains(x));
        self.member_sets.retain(|x| !other.member_sets.contains(x));
        self.openings.retain(|x| !other.openings.contains(x));
    }

    /// Keeps only the objects that are also in `other`.
    pub fn intersect(&mut self, other: &ObjectSet) {
        self.joints.retain(|x| other.joints.contains(x));
        self.frames.retain(|x| other.frames.contains(x));
        self.areas.retain(|x| other.areas.contains(x));
        self.load_areas.retain(|x| other.load_areas.contains(x));
        self.member_sets.retain(|x| other.member_sets.contains(x));
        self.openings.retain(|x| other.openings.contains(x));
    }

    /// True when every object exists in `model`.
    pub fn all_exist(&self, model: &Model) -> bool {
        self.joints.iter().all(|&j| model.joints.contains(j))
            && self.frames.iter().all(|&f| model.frames.contains(f))
            && self.areas.iter().all(|&a| model.areas.contains(a))
            && self.load_areas.iter().all(|&a| model.load_areas.contains(a))
            && self.member_sets.iter().all(|&s| model.member_sets.contains(s))
            && self.openings.iter().all(|&o| model.openings.contains(o))
    }

    /// Drops objects that no longer exist in `model`.
    pub fn retain_existing(&mut self, model: &Model) {
        self.joints.retain(|&j| model.joints.contains(j));
        self.frames.retain(|&f| model.frames.contains(f));
        self.areas.retain(|&a| model.areas.contains(a));
        self.load_areas.retain(|&a| model.load_areas.contains(a));
        self.member_sets.retain(|&s| model.member_sets.contains(s));
        self.openings.retain(|&o| model.openings.contains(o));
    }

    /// The frames of the set and of its member sets.
    pub fn frames_with_sets(&self, model: &Model) -> BTreeSet<FrameId> {
        let mut out: BTreeSet<FrameId> = self.frames.iter().copied().filter(|&f| model.frames.contains(f)).collect();
        for s in self.member_sets.iter().filter_map(|&s| model.member_sets.get(s)) {
            out.extend(s.frames.iter().copied().filter(|&f| model.frames.contains(f)));
        }
        out
    }

    /// The joints of the set and those its frames, areas, load areas,
    /// member sets and openings connect.
    pub fn all_joints(&self, model: &Model) -> BTreeSet<JointId> {
        let mut out: BTreeSet<JointId> = self.joints.iter().copied().filter(|&j| model.joints.contains(j)).collect();
        for f in self.frames_with_sets(model) {
            let fr = &model.frames[f];
            out.extend([fr.joint_i, fr.joint_j]);
        }
        for a in self.areas.iter().filter_map(|&a| model.areas.get(a)) {
            out.extend(a.joints.iter().copied());
        }
        for a in self.load_areas.iter().filter_map(|&a| model.load_areas.get(a)) {
            out.extend(a.joints.iter().copied());
        }
        for o in self.openings.iter().filter_map(|&o| model.openings.get(o)) {
            out.extend(o.joints.iter().copied());
        }
        out
    }

    /// Counts as "3 joints, 12 frames", or "nothing".
    pub fn summary(&self) -> String {
        let parts: Vec<String> = [
            (self.joints.len(), "joint"),
            (self.frames.len(), "frame"),
            (self.areas.len(), "area"),
            (self.load_areas.len(), "floor load area"),
            (self.member_sets.len(), "member set"),
            (self.openings.len(), "opening"),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, noun)| if n == 1 { format!("1 {noun}") } else { format!("{n} {noun}s") })
        .collect();
        if parts.is_empty() { "nothing".into() } else { parts.join(", ") }
    }
}

/// A named group of objects with a display colour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub name: String,
    /// sRGB colour used to show the group (navigator, lists).
    pub color: [u8; 3],
    /// Locked against edits (RFEM's locked layer): commands that would move,
    /// change or delete its objects are refused (see [`super::lock`]). Not
    /// written to files while unlocked.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    #[serde(flatten)]
    pub objects: ObjectSet,
}

impl Named for Group {
    fn name(&self) -> &str {
        &self.name
    }
}

impl Group {
    pub fn new(name: impl Into<String>, color: [u8; 3]) -> Self {
        Self { name: name.into(), color, locked: false, objects: ObjectSet::default() }
    }
}

/// Colours given to new groups in turn.
pub const GROUP_COLORS: [[u8; 3]; 10] = [
    [230, 159, 0],
    [86, 180, 233],
    [0, 158, 115],
    [240, 228, 66],
    [0, 114, 178],
    [213, 94, 0],
    [204, 121, 167],
    [148, 103, 189],
    [140, 86, 75],
    [127, 127, 127],
];

impl Model {
    /// Colour for the next new group: the first of [`GROUP_COLORS`] no group
    /// uses, else the next in turn.
    pub fn next_group_color(&self) -> [u8; 3] {
        let used: BTreeSet<[u8; 3]> = self.groups.values().map(|g| g.color).collect();
        GROUP_COLORS.iter().copied().find(|c| !used.contains(c)).unwrap_or(GROUP_COLORS[self.groups.len() % GROUP_COLORS.len()])
    }

    /// Adds a group of the existing objects of `objects` (the name is taken
    /// as given; callers make it unique with `groups.unique_name`).
    pub fn add_group(&mut self, name: &str, objects: &ObjectSet) -> GroupId {
        let mut g = Group::new(name, self.next_group_color());
        g.objects = objects.clone();
        g.objects.retain_existing(self);
        self.groups.insert(g)
    }

    /// The objects of group `id` that exist (empty for a missing group).
    pub fn group_objects(&self, id: GroupId) -> ObjectSet {
        let mut out = self.groups.get(id).map(|g| g.objects.clone()).unwrap_or_default();
        out.retain_existing(self);
        out
    }

    /// The frames of group `id`, with the frames of its member sets: the
    /// members a section cut, report or design group of the group takes.
    pub fn group_frames(&self, id: GroupId) -> BTreeSet<FrameId> {
        self.groups.get(id).map(|g| g.objects.frames_with_sets(self)).unwrap_or_default()
    }

    /// The groups that hold `o`.
    pub fn groups_of(&self, o: ObjectRef) -> Vec<GroupId> {
        self.groups.iter().filter(|(_, g)| g.objects.contains(o)).map(|(id, _)| id).collect()
    }

    /// Adds the existing objects of `objects` to group `id`; returns how many were new.
    pub fn add_to_group(&mut self, id: GroupId, objects: &ObjectSet) -> usize {
        let mut add = objects.clone();
        add.retain_existing(self);
        let Some(g) = self.groups.get(id) else { return 0 };
        let new: Vec<ObjectRef> = add.iter().filter(|&o| !g.objects.contains(o)).collect();
        if !new.is_empty() {
            let g = &mut self.groups[id];
            for &o in &new {
                g.objects.insert(o);
            }
        }
        new.len()
    }

    /// Removes the objects of `objects` from group `id`; returns how many were in it.
    pub fn remove_from_group(&mut self, id: GroupId, objects: &ObjectSet) -> usize {
        let Some(g) = self.groups.get(id) else { return 0 };
        let gone: Vec<ObjectRef> = objects.iter().filter(|&o| g.objects.contains(o)).collect();
        if !gone.is_empty() {
            let g = &mut self.groups[id];
            for &o in &gone {
                g.objects.remove(o);
            }
        }
        gone.len()
    }

    /// Drops deleted objects from every group. Only groups that change are
    /// touched, so undo snapshots keep sharing the others.
    pub(crate) fn prune_groups(&mut self) {
        if self.groups.is_empty() {
            return;
        }
        let stale: Vec<GroupId> = self.groups.iter().filter(|(_, g)| !g.objects.all_exist(self)).map(|(id, _)| id).collect();
        for id in stale {
            let mut objects = std::mem::take(&mut self.groups[id].objects);
            objects.retain_existing(self);
            self.groups[id].objects = objects;
        }
    }

    /// After merging joints: each removed joint's groups get the joint it was
    /// merged into.
    pub(crate) fn groups_after_merge(&mut self, remap: &BTreeMap<JointId, JointId>) {
        let touched: Vec<GroupId> =
            self.groups.iter().filter(|(_, g)| g.objects.joints.iter().any(|j| remap.contains_key(j))).map(|(id, _)| id).collect();
        for id in touched {
            let joints = &mut self.groups[id].objects.joints;
            let merged: BTreeSet<JointId> = joints.iter().map(|j| remap.get(j).copied().unwrap_or(*j)).collect();
            *joints = merged;
        }
    }

    /// After a frame was split: the new piece `second` joins the groups of `first`.
    pub(crate) fn groups_after_split(&mut self, first: FrameId, second: FrameId) {
        for id in self.groups_of(ObjectRef::Frame(first)) {
            self.groups[id].objects.frames.insert(second);
        }
    }

    /// Before member set `id` is removed: the groups that hold it get its
    /// frames instead, so they keep the same members.
    pub(crate) fn groups_dissolve_set(&mut self, id: MemberSetId) {
        let Some(set) = self.member_sets.get(id) else { return };
        let frames: Vec<FrameId> = set.frames.iter().copied().filter(|&f| self.frames.contains(f)).collect();
        for g in self.groups_of(ObjectRef::MemberSet(id)) {
            let objects = &mut self.groups[g].objects;
            objects.member_sets.remove(&id);
            objects.frames.extend(frames.iter().copied());
        }
    }

    /// After an area was replaced by pieces: they join the groups the original was in.
    pub(crate) fn groups_add_areas(&mut self, groups: &[GroupId], areas: &[AreaId]) {
        for &id in groups {
            if let Some(g) = self.groups.get_mut(id) {
                g.objects.areas.extend(areas.iter().copied());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates;

    fn set_of_frames(frames: impl IntoIterator<Item = FrameId>) -> ObjectSet {
        ObjectSet { frames: frames.into_iter().collect(), ..Default::default() }
    }

    #[test]
    fn add_remove_and_query() {
        let mut m = templates::portal_frame_2d(2, 6.0, 2, 3.5);
        let frames: Vec<FrameId> = m.frames.ids().collect();
        let g = m.add_group("COLS", &set_of_frames(frames[..3].iter().copied()));
        assert_eq!(m.groups[g].color, GROUP_COLORS[0]);
        assert_eq!(m.next_group_color(), GROUP_COLORS[1]);
        assert_eq!(m.group_objects(g).frames.len(), 3);
        assert_eq!(m.add_to_group(g, &set_of_frames(frames[2..5].iter().copied())), 2);
        assert_eq!(m.remove_from_group(g, &set_of_frames([frames[0], frames[9]])), 1);
        assert_eq!(m.group_frames(g), frames[1..5].iter().copied().collect());
        assert_eq!(m.groups_of(ObjectRef::Frame(frames[1])), vec![g]);
        assert!(m.groups_of(ObjectRef::Frame(frames[0])).is_empty());
        // Missing objects are not added.
        assert_eq!(m.add_to_group(g, &set_of_frames([FrameId(9999)])), 0);
    }

    #[test]
    fn deleting_objects_removes_them_from_groups() {
        let mut m = templates::portal_frame_2d(2, 6.0, 2, 3.5);
        let frames: Vec<FrameId> = m.frames.ids().collect();
        let joints: Vec<JointId> = m.joints.ids().collect();
        let mut objects = set_of_frames(frames.iter().copied());
        objects.joints = joints.iter().copied().collect();
        let g = m.add_group("ALL", &objects);
        let other = m.add_group("NONE", &ObjectSet::default());
        m.delete_frames(&BTreeSet::from([frames[0]]));
        assert!(!m.groups[g].objects.frames.contains(&frames[0]));
        assert_eq!(m.groups[g].objects.frames.len(), frames.len() - 1);
        // Deleting a joint takes its frames out of the group too.
        let j = joints[joints.len() - 1];
        m.delete_joints(&BTreeSet::from([j]));
        assert!(m.groups[g].objects.all_exist(&m));
        assert!(!m.groups[g].objects.joints.contains(&j));
        assert!(m.groups[other].objects.is_empty());
    }

    #[test]
    fn split_frames_and_merged_joints_keep_membership() {
        let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.0);
        let beam = m.frames.ids().find(|&f| {
            let (a, b) = m.frame_endpoints(f);
            a[2] > 1.0 && b[2] > 1.0
        });
        let beam = beam.unwrap();
        let g = m.add_group("BEAM", &set_of_frames([beam]));
        let pieces = crate::edit::divide_frame(&mut m, beam, 3);
        assert_eq!(pieces.len(), 3);
        assert_eq!(m.groups[g].objects.frames, pieces.iter().copied().collect());
        // A duplicate joint merged away is replaced by the one it merged into.
        let p = m.joints[m.joints.first_id().unwrap()].position;
        let keep = m.joints.first_id().unwrap();
        let dup = m.joints.insert(crate::Joint::new("D", p));
        let h = m.add_group("J", &ObjectSet { joints: BTreeSet::from([dup]), ..Default::default() });
        crate::edit::merge_joints(&mut m, 1e-6);
        assert_eq!(m.groups[h].objects.joints, BTreeSet::from([keep]));
    }

    #[test]
    fn group_frames_include_member_sets() {
        let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.0);
        let frames: Vec<FrameId> = m.frames.ids().collect();
        let set = m.member_sets.insert(crate::MemberSet { name: "MS1".into(), frames: vec![frames[0], frames[1]] });
        let g = m.add_group("G", &ObjectSet { member_sets: BTreeSet::from([set]), frames: BTreeSet::from([frames[2]]), ..Default::default() });
        assert_eq!(m.group_frames(g), frames[..3].iter().copied().collect());
        assert_eq!(m.group_objects(g).summary(), "1 frame, 1 member set");
        m.delete_member_set(set);
        assert!(m.groups[g].objects.member_sets.is_empty());
        assert_eq!(m.group_frames(g), frames[..3].iter().copied().collect(), "the set's frames stay in the group");
    }
}
