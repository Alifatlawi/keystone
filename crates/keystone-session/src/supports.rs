//! Named support types and release (member hinge) types: defining them and
//! assigning them to joints and frames (Assign › Supports…, Assign ›
//! Releases…). Each command is one undo step.
//!
//! Release commands also return warnings for unstable release patterns
//! (torsion released at both ends, …) as [`Message`]s with the cause and
//! the fix; the assignment is still made, as in RFEM (a release pattern can
//! be intended while the model is being built), and the analysis reports a
//! real mechanism later.

use crate::commands::{CommandError, CommandResult};
use crate::Session;
use keystone_core::properties::release_messages;
use keystone_core::{
    FrameId, JointId, Message, ReleasePreset, ReleaseType, ReleaseTypeId, SupportPreset, SupportType, SupportTypeId,
};
use std::collections::BTreeSet;

/// The outcome of a release command: the change (if any) and warnings for
/// unstable release patterns.
pub type ReleaseCommand = Result<(Option<crate::Changed>, Vec<Message>), CommandError>;

fn refuse<T>(msg: impl Into<String>) -> Result<T, CommandError> {
    Err(CommandError(msg.into()))
}

impl Session {
    // ---- support types ------------------------------------------------------------

    /// Adds support type `t` (a unique, non-empty name; valid springs).
    pub fn add_support_type(&mut self, t: SupportType) -> CommandResult {
        if let Err(e) = t.validate() {
            return refuse(format!("Support type: {e}"));
        }
        if self.model.support_types.find(&t.name).is_some() {
            return refuse(format!("Support type: a type named '{}' already exists", t.name));
        }
        let name = t.name.clone();
        Ok(self.edit(&format!("Added support type {name}"), |m| {
            m.support_types.insert(t);
        }))
    }

    /// Replaces support type `id` by `t`; the joints that carry it (with its
    /// values unchanged) follow.
    pub fn edit_support_type(&mut self, id: SupportTypeId, t: SupportType) -> CommandResult {
        if !self.model.support_types.contains(id) {
            return refuse("Support type: it no longer exists");
        }
        if let Err(e) = t.validate() {
            return refuse(format!("Support type: {e}"));
        }
        if self.model.support_types.find(&t.name).is_some_and(|o| o != id) {
            return refuse(format!("Support type: a type named '{}' already exists", t.name));
        }
        if self.model.support_types[id] == t {
            return Ok(None);
        }
        let n = self.model.support_type_usage().get(&id).map_or(0, Vec::len);
        let name = t.name.clone();
        Ok(self.edit(&format!("Edited support type {name} ({n} joint(s))"), |m| {
            m.update_support_type(id, t);
        }))
    }

    /// Deletes support type `id`; its joints keep their supports as their own values.
    pub fn delete_support_type(&mut self, id: SupportTypeId) -> CommandResult {
        let Some(t) = self.model.support_types.get(id) else { return refuse("Support type: it no longer exists") };
        let name = t.name.clone();
        Ok(self.edit(&format!("Deleted support type {name}"), |m| {
            m.remove_support_type(id);
        }))
    }

    /// Gives `joints` support type `id`.
    pub fn assign_support_type(&mut self, joints: &BTreeSet<JointId>, id: SupportTypeId) -> CommandResult {
        if joints.is_empty() {
            return refuse("Supports: select joints first");
        }
        let Some(t) = self.model.support_types.get(id) else { return refuse("Supports: the support type no longer exists") };
        let name = t.name.clone();
        Ok(self.edit(&format!("Assigned support {name} to {} joint(s)", joints.len()), |m| {
            m.assign_support_type(joints.iter().copied(), id);
        }))
    }

    /// Gives `joints` the type of `preset` (created in the model the first
    /// time it is used), as one undo step.
    pub fn assign_support_preset(&mut self, joints: &BTreeSet<JointId>, preset: SupportPreset) -> CommandResult {
        if joints.is_empty() {
            return refuse("Supports: select joints first");
        }
        Ok(self.edit(&format!("Assigned support {} to {} joint(s)", preset.name(), joints.len()), |m| {
            let id = m.preset_support_type(preset);
            m.assign_support_type(joints.iter().copied(), id);
        }))
    }

    /// Removes the supports (restraints and springs) of `joints`.
    pub fn remove_supports(&mut self, joints: &BTreeSet<JointId>) -> CommandResult {
        if joints.is_empty() {
            return refuse("Supports: select joints first");
        }
        Ok(self.edit(&format!("Removed the supports of {} joint(s)", joints.len()), |m| {
            m.clear_supports(joints.iter().copied());
        }))
    }

    /// Gives every supported joint without a type one (see
    /// [`keystone_core::Model::types_from_existing_supports`]); values stay.
    pub fn support_types_from_joints(&mut self) -> CommandResult {
        let n = self.model.untyped_supported_joints().len();
        if n == 0 {
            return refuse("Supports: every supported joint already has a support type");
        }
        Ok(self.edit(&format!("Support types from the supports of {n} joint(s)"), |m| {
            m.types_from_existing_supports();
        }))
    }

    // ---- release types ------------------------------------------------------------

    /// Adds release type `t`. Returns its id and the warnings for an
    /// unstable pattern.
    pub fn add_release_type(&mut self, t: ReleaseType) -> ReleaseCommand {
        if let Err(e) = t.validate() {
            return refuse(format!("Release type: {e}"));
        }
        if self.model.release_types.find(&t.name).is_some() {
            return refuse(format!("Release type: a type named '{}' already exists", t.name));
        }
        let warnings = release_messages(&t.releases, &format!("Release type '{}'", t.name), &[]);
        let name = t.name.clone();
        let t = ReleaseType { releases: t.releases.normalised(), ..t };
        let changed = self.edit(&format!("Added release type {name}"), |m| {
            m.release_types.insert(t);
        });
        Ok((changed, warnings))
    }

    /// Replaces release type `id` by `t`; the frames that carry it follow.
    /// Returns the change and the warnings for an unstable pattern.
    pub fn edit_release_type(&mut self, id: ReleaseTypeId, t: ReleaseType) -> ReleaseCommand {
        if !self.model.release_types.contains(id) {
            return refuse("Release type: it no longer exists");
        }
        if let Err(e) = t.validate() {
            return refuse(format!("Release type: {e}"));
        }
        if self.model.release_types.find(&t.name).is_some_and(|o| o != id) {
            return refuse(format!("Release type: a type named '{}' already exists", t.name));
        }
        let frames = self.model.release_type_usage().remove(&id).unwrap_or_default();
        let warnings = release_messages(&t.releases, &format!("Release type '{}'", t.name), &frames);
        if self.model.release_types[id] == t {
            return Ok((None, warnings));
        }
        let name = t.name.clone();
        let changed = self.edit(&format!("Edited release type {name} ({} frame(s))", frames.len()), |m| {
            m.update_release_type(id, t);
        });
        Ok((changed, warnings))
    }

    /// Deletes release type `id`; its frames keep their releases.
    pub fn delete_release_type(&mut self, id: ReleaseTypeId) -> CommandResult {
        let Some(t) = self.model.release_types.get(id) else { return refuse("Release type: it no longer exists") };
        let name = t.name.clone();
        Ok(self.edit(&format!("Deleted release type {name}"), |m| {
            m.remove_release_type(id);
        }))
    }

    /// Gives `frames` release type `id`. Returns the change and the warnings
    /// for an unstable pattern (naming the frames).
    pub fn assign_release_type(&mut self, frames: &BTreeSet<FrameId>, id: ReleaseTypeId) -> ReleaseCommand {
        if frames.is_empty() {
            return refuse("Releases: select frames first");
        }
        let Some(t) = self.model.release_types.get(id) else { return refuse("Releases: the release type no longer exists") };
        let list: Vec<FrameId> = frames.iter().copied().collect();
        let warnings = release_messages(&t.releases, &format!("Release type '{}'", t.name), &list);
        let name = t.name.clone();
        let changed = self.edit(&format!("Assigned releases {name} to {} frame(s)", frames.len()), |m| {
            m.assign_release_type(frames.iter().copied(), id);
        });
        Ok((changed, warnings))
    }

    /// Gives `frames` the type of `preset` (created the first time it is used).
    pub fn assign_release_preset(&mut self, frames: &BTreeSet<FrameId>, preset: ReleasePreset) -> CommandResult {
        if frames.is_empty() {
            return refuse("Releases: select frames first");
        }
        Ok(self.edit(&format!("Assigned releases {} to {} frame(s)", preset.name(), frames.len()), |m| {
            let id = m.preset_release_type(preset);
            m.assign_release_type(frames.iter().copied(), id);
        }))
    }

    /// Removes every release of `frames` (continuous ends).
    pub fn remove_releases(&mut self, frames: &BTreeSet<FrameId>) -> CommandResult {
        if frames.is_empty() {
            return refuse("Releases: select frames first");
        }
        Ok(self.edit(&format!("Removed the releases of {} frame(s)", frames.len()), |m| {
            m.clear_releases(frames.iter().copied());
        }))
    }

    /// Gives every released frame without a type one; releases stay.
    pub fn release_types_from_frames(&mut self) -> CommandResult {
        let n = self.model.untyped_released_frames().len();
        if n == 0 {
            return refuse("Releases: every released frame already has a release type");
        }
        Ok(self.edit(&format!("Release types from the releases of {n} frame(s)"), |m| {
            m.types_from_existing_releases();
        }))
    }
}
