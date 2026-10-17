//! Named property sets: named frame and area modifier sets.
//!
//! SAP2000's Define › Named Property Sets holds frame modifiers, cable
//! modifiers, area modifiers and frame end releases, each a named set of
//! the same values as the corresponding Assign form (CSI help, "Named
//! Property Sets"); there they are applied only by the "change modifiers"
//! and "change releases" operations of staged construction. Keystone has
//! no staged construction yet (Phase 10), so a set is assigned to selected
//! objects like a support or release type: the objects take its values and
//! remember the set, editing the set updates them, deleting it keeps their
//! values. Named frame end releases are Keystone's release types
//! ([`super::hinges`]); Keystone has no cable objects.
//!
//! A frame or area belongs to its set only while its modifiers still equal
//! the set's (a later direct assignment of other values ends that, as for
//! release types).

use crate::ids::*;
use crate::model::Model;
use crate::properties::{PropertyModifiers, ShellModifiers};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A named set of frame property modifiers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameModifierSet {
    pub name: String,
    pub modifiers: PropertyModifiers,
}

/// A named set of area stiffness, mass and weight modifiers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AreaModifierSet {
    pub name: String,
    pub modifiers: ShellModifiers,
}

impl Named for FrameModifierSet {
    fn name(&self) -> &str {
        &self.name
    }
}

impl Named for AreaModifierSet {
    fn name(&self) -> &str {
        &self.name
    }
}

fn check_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() { Err("the name must not be empty".into()) } else { Ok(()) }
}

impl FrameModifierSet {
    /// A name and modifiers that are zero or positive.
    pub fn validate(&self) -> Result<(), String> {
        check_name(&self.name)?;
        self.modifiers.validate()
    }
}

impl AreaModifierSet {
    /// A name and modifiers that are zero or positive.
    pub fn validate(&self) -> Result<(), String> {
        check_name(&self.name)?;
        self.modifiers.validate()
    }
}

/// The modifiers an object stores for `m`: `None` for all ones (as the
/// Assign › Property modifiers command does).
fn stored<T: PartialEq>(m: T, one: T) -> Option<T> {
    (m != one).then_some(m)
}

impl Model {
    /// The frame modifier set of frame `f`, while its modifiers equal the set's.
    pub fn frame_modifier_set_of(&self, f: FrameId) -> Option<FrameModifierSetId> {
        let frame = self.frames.get(f)?;
        let id = frame.modifier_set?;
        let set = self.frame_modifier_sets.get(id)?;
        (frame.modifiers.unwrap_or(PropertyModifiers::ONE) == set.modifiers).then_some(id)
    }

    /// The area modifier set of area `a`, while its modifiers equal the set's.
    pub fn area_modifier_set_of(&self, a: AreaId) -> Option<AreaModifierSetId> {
        let area = self.areas.get(a)?;
        let id = area.modifier_set?;
        let set = self.area_modifier_sets.get(id)?;
        (area.modifiers.unwrap_or(ShellModifiers::ONE) == set.modifiers).then_some(id)
    }

    /// Gives `frames` the modifiers of set `id` (values and tag).
    pub fn assign_frame_modifier_set(&mut self, frames: impl IntoIterator<Item = FrameId>, id: FrameModifierSetId) {
        let Some(m) = self.frame_modifier_sets.get(id).map(|s| s.modifiers) else { return };
        for f in frames {
            if let Some(frame) = self.frames.get_mut(f) {
                frame.modifiers = stored(m, PropertyModifiers::ONE);
                frame.modifier_set = Some(id);
            }
        }
    }

    /// Gives `areas` the modifiers of set `id` (values and tag).
    pub fn assign_area_modifier_set(&mut self, areas: impl IntoIterator<Item = AreaId>, id: AreaModifierSetId) {
        let Some(m) = self.area_modifier_sets.get(id).map(|s| s.modifiers) else { return };
        for a in areas {
            if let Some(area) = self.areas.get_mut(a) {
                area.modifiers = stored(m, ShellModifiers::ONE);
                area.modifier_set = Some(id);
            }
        }
    }

    /// Replaces set `id` by `new`; the frames that carry it follow. Returns
    /// how many frames changed.
    pub fn update_frame_modifier_set(&mut self, id: FrameModifierSetId, new: FrameModifierSet) -> usize {
        let frames = self.frame_modifier_set_usage().remove(&id).unwrap_or_default();
        if !self.frame_modifier_sets.contains(id) {
            return 0;
        }
        let m = new.modifiers;
        self.frame_modifier_sets[id] = new;
        for &f in &frames {
            self.frames[f].modifiers = stored(m, PropertyModifiers::ONE);
        }
        frames.len()
    }

    /// Replaces set `id` by `new`; the areas that carry it follow.
    pub fn update_area_modifier_set(&mut self, id: AreaModifierSetId, new: AreaModifierSet) -> usize {
        let areas = self.area_modifier_set_usage().remove(&id).unwrap_or_default();
        if !self.area_modifier_sets.contains(id) {
            return 0;
        }
        let m = new.modifiers;
        self.area_modifier_sets[id] = new;
        for &a in &areas {
            self.areas[a].modifiers = stored(m, ShellModifiers::ONE);
        }
        areas.len()
    }

    /// Deletes set `id`; its frames keep their modifiers (untagged).
    pub fn remove_frame_modifier_set(&mut self, id: FrameModifierSetId) {
        let tagged: Vec<FrameId> = self.frames.iter().filter(|(_, f)| f.modifier_set == Some(id)).map(|(k, _)| k).collect();
        for f in tagged {
            self.frames[f].modifier_set = None;
        }
        self.frame_modifier_sets.remove(id);
    }

    /// Deletes set `id`; its areas keep their modifiers (untagged).
    pub fn remove_area_modifier_set(&mut self, id: AreaModifierSetId) {
        let tagged: Vec<AreaId> = self.areas.iter().filter(|(_, a)| a.modifier_set == Some(id)).map(|(k, _)| k).collect();
        for a in tagged {
            self.areas[a].modifier_set = None;
        }
        self.area_modifier_sets.remove(id);
    }

    /// Frames per frame modifier set (only those whose modifiers match).
    pub fn frame_modifier_set_usage(&self) -> BTreeMap<FrameModifierSetId, Vec<FrameId>> {
        let mut out: BTreeMap<FrameModifierSetId, Vec<FrameId>> = self.frame_modifier_sets.ids().map(|id| (id, Vec::new())).collect();
        for f in self.frames.ids() {
            if let Some(s) = self.frame_modifier_set_of(f) {
                out.entry(s).or_default().push(f);
            }
        }
        out
    }

    /// Areas per area modifier set (only those whose modifiers match).
    pub fn area_modifier_set_usage(&self) -> BTreeMap<AreaModifierSetId, Vec<AreaId>> {
        let mut out: BTreeMap<AreaModifierSetId, Vec<AreaId>> = self.area_modifier_sets.ids().map(|id| (id, Vec::new())).collect();
        for a in self.areas.ids() {
            if let Some(s) = self.area_modifier_set_of(a) {
                out.entry(s).or_default().push(a);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates;

    #[test]
    fn frames_take_follow_and_keep_a_frame_modifier_set() {
        let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.0);
        let frames: Vec<FrameId> = m.frames.ids().collect();
        let cracked = PropertyModifiers { i33: 0.35, i22: 0.35, ..PropertyModifiers::ONE };
        let id = m.frame_modifier_sets.insert(FrameModifierSet { name: "Cracked beams".into(), modifiers: cracked });
        m.assign_frame_modifier_set(frames[..2].iter().copied(), id);
        assert_eq!(m.frames[frames[0]].modifiers, Some(cracked));
        assert_eq!(m.frame_modifier_set_of(frames[0]), Some(id));
        assert_eq!(m.frame_modifier_set_usage()[&id], frames[..2].to_vec());
        // A direct assignment of other values ends the membership.
        m.frames[frames[1]].modifiers = Some(PropertyModifiers { i33: 0.7, ..PropertyModifiers::ONE });
        assert_eq!(m.frame_modifier_set_of(frames[1]), None);
        // Editing the set updates its frames only.
        let n = m.update_frame_modifier_set(id, FrameModifierSet { name: "Cracked".into(), modifiers: PropertyModifiers { i33: 0.5, ..PropertyModifiers::ONE } });
        assert_eq!(n, 1);
        assert_eq!(m.frames[frames[0]].modifiers.unwrap().i33, 0.5);
        assert_eq!(m.frames[frames[1]].modifiers.unwrap().i33, 0.7);
        // A set of all ones stores no modifiers on its frames.
        m.update_frame_modifier_set(id, FrameModifierSet { name: "One".into(), modifiers: PropertyModifiers::ONE });
        assert_eq!(m.frames[frames[0]].modifiers, None);
        assert_eq!(m.frame_modifier_set_of(frames[0]), Some(id));
        // Deleting keeps the values and drops the tag.
        m.update_frame_modifier_set(id, FrameModifierSet { name: "C".into(), modifiers: cracked });
        m.remove_frame_modifier_set(id);
        assert_eq!(m.frames[frames[0]].modifiers, Some(cracked));
        assert_eq!(m.frames[frames[0]].modifier_set, None);
    }

    #[test]
    fn areas_take_an_area_modifier_set_and_files_leave_it_out_while_unused() {
        let mut m = templates::slab_building(1, 6.0, 1, 5.0, 1, 3.0, 1);
        let a = m.areas.first_id().unwrap();
        let text = serde_json::to_string(&m.areas[a]).unwrap();
        assert!(!text.contains("modifier_set"), "{text}");
        let slab = ShellModifiers { m11: 0.25, m22: 0.25, m12: 0.25, ..ShellModifiers::ONE };
        let id = m.area_modifier_sets.insert(AreaModifierSet { name: "Slab cracked".into(), modifiers: slab });
        m.assign_area_modifier_set([a], id);
        assert_eq!(m.areas[a].modifiers, Some(slab));
        assert_eq!(m.area_modifier_set_of(a), Some(id));
        m.update_area_modifier_set(id, AreaModifierSet { name: "S".into(), modifiers: ShellModifiers { m11: 0.5, ..slab } });
        assert_eq!(m.areas[a].modifiers.unwrap().m11, 0.5);
        m.remove_area_modifier_set(id);
        assert_eq!(m.area_modifier_set_of(a), None);
        assert!(FrameModifierSet { name: "x".into(), modifiers: PropertyModifiers { area: -1.0, ..PropertyModifiers::ONE } }.validate().is_err());
        assert!(AreaModifierSet { name: " ".into(), modifiers: ShellModifiers::ONE }.validate().is_err());
    }
}
