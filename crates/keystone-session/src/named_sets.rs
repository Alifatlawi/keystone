//! Named property sets (Define › Named property sets…): frame and area
//! modifier sets, defined, edited, deleted and assigned to selected objects.
//! Each command is one undo step. Named frame end releases are the release
//! types of [`crate::supports`].

use crate::Session;
use crate::commands::{CommandError, CommandResult};
use keystone_core::{AreaId, AreaModifierSet, AreaModifierSetId, FrameId, FrameModifierSet, FrameModifierSetId};
use std::collections::BTreeSet;

fn refuse<T>(msg: impl Into<String>) -> Result<T, CommandError> {
    Err(CommandError(msg.into()))
}

impl Session {
    // ---- frame modifier sets ------------------------------------------------------

    /// Adds frame modifier set `s` (a unique, non-empty name; factors zero or positive).
    pub fn add_frame_modifier_set(&mut self, s: FrameModifierSet) -> CommandResult {
        if let Err(e) = s.validate() {
            return refuse(format!("Frame modifier set: {e}"));
        }
        if self.model.frame_modifier_sets.find(&s.name).is_some() {
            return refuse(format!("Frame modifier set: a set named '{}' already exists", s.name));
        }
        let name = s.name.clone();
        Ok(self.edit(&format!("Added frame modifier set {name}"), |m| {
            m.frame_modifier_sets.insert(s);
        }))
    }

    /// Replaces frame modifier set `id` by `s`; the frames that carry it follow.
    pub fn edit_frame_modifier_set(&mut self, id: FrameModifierSetId, s: FrameModifierSet) -> CommandResult {
        if !self.model.frame_modifier_sets.contains(id) {
            return refuse("Frame modifier set: it no longer exists");
        }
        if let Err(e) = s.validate() {
            return refuse(format!("Frame modifier set: {e}"));
        }
        if self.model.frame_modifier_sets.find(&s.name).is_some_and(|o| o != id) {
            return refuse(format!("Frame modifier set: a set named '{}' already exists", s.name));
        }
        if self.model.frame_modifier_sets[id] == s {
            return Ok(None);
        }
        let n = self.model.frame_modifier_set_usage().get(&id).map_or(0, Vec::len);
        let name = s.name.clone();
        Ok(self.edit(&format!("Edited frame modifier set {name} ({n} frame(s))"), |m| {
            m.update_frame_modifier_set(id, s);
        }))
    }

    /// Deletes frame modifier set `id`; its frames keep their modifiers.
    pub fn delete_frame_modifier_set(&mut self, id: FrameModifierSetId) -> CommandResult {
        let Some(s) = self.model.frame_modifier_sets.get(id) else { return refuse("Frame modifier set: it no longer exists") };
        let name = s.name.clone();
        Ok(self.edit(&format!("Deleted frame modifier set {name}"), |m| m.remove_frame_modifier_set(id)))
    }

    /// Gives `frames` the modifiers of set `id`.
    pub fn assign_frame_modifier_set(&mut self, frames: &BTreeSet<FrameId>, id: FrameModifierSetId) -> CommandResult {
        if frames.is_empty() {
            return refuse("Frame modifier set: select frames first");
        }
        let Some(s) = self.model.frame_modifier_sets.get(id) else { return refuse("Frame modifier set: it no longer exists") };
        let name = s.name.clone();
        Ok(self.edit(&format!("Assigned frame modifier set {name} to {} frame(s)", frames.len()), |m| {
            m.assign_frame_modifier_set(frames.iter().copied(), id);
        }))
    }

    // ---- area modifier sets -------------------------------------------------------

    /// Adds area modifier set `s`.
    pub fn add_area_modifier_set(&mut self, s: AreaModifierSet) -> CommandResult {
        if let Err(e) = s.validate() {
            return refuse(format!("Area modifier set: {e}"));
        }
        if self.model.area_modifier_sets.find(&s.name).is_some() {
            return refuse(format!("Area modifier set: a set named '{}' already exists", s.name));
        }
        let name = s.name.clone();
        Ok(self.edit(&format!("Added area modifier set {name}"), |m| {
            m.area_modifier_sets.insert(s);
        }))
    }

    /// Replaces area modifier set `id` by `s`; the areas that carry it follow.
    pub fn edit_area_modifier_set(&mut self, id: AreaModifierSetId, s: AreaModifierSet) -> CommandResult {
        if !self.model.area_modifier_sets.contains(id) {
            return refuse("Area modifier set: it no longer exists");
        }
        if let Err(e) = s.validate() {
            return refuse(format!("Area modifier set: {e}"));
        }
        if self.model.area_modifier_sets.find(&s.name).is_some_and(|o| o != id) {
            return refuse(format!("Area modifier set: a set named '{}' already exists", s.name));
        }
        if self.model.area_modifier_sets[id] == s {
            return Ok(None);
        }
        let n = self.model.area_modifier_set_usage().get(&id).map_or(0, Vec::len);
        let name = s.name.clone();
        Ok(self.edit(&format!("Edited area modifier set {name} ({n} area(s))"), |m| {
            m.update_area_modifier_set(id, s);
        }))
    }

    /// Deletes area modifier set `id`; its areas keep their modifiers.
    pub fn delete_area_modifier_set(&mut self, id: AreaModifierSetId) -> CommandResult {
        let Some(s) = self.model.area_modifier_sets.get(id) else { return refuse("Area modifier set: it no longer exists") };
        let name = s.name.clone();
        Ok(self.edit(&format!("Deleted area modifier set {name}"), |m| m.remove_area_modifier_set(id)))
    }

    /// Gives `areas` the modifiers of set `id`.
    pub fn assign_area_modifier_set(&mut self, areas: &BTreeSet<AreaId>, id: AreaModifierSetId) -> CommandResult {
        if areas.is_empty() {
            return refuse("Area modifier set: select areas first");
        }
        let Some(s) = self.model.area_modifier_sets.get(id) else { return refuse("Area modifier set: it no longer exists") };
        let name = s.name.clone();
        Ok(self.edit(&format!("Assigned area modifier set {name} to {} area(s)", areas.len()), |m| {
            m.assign_area_modifier_set(areas.iter().copied(), id);
        }))
    }
}
