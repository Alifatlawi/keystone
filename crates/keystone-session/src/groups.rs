//! Groups and rule-based selections in the session.
//!
//! Group and saved-rule edits are model changes: each is one undoable step
//! (create, rename, recolour, delete, add or remove objects) that keeps the
//! analysis results, which do not depend on groups. Selecting by a
//! group or a rule only changes the selection, which is not an undo step
//! (as with every other selection change).
//!
//! Rules are evaluated live against the current model; the design conditions
//! use the valid design runs ([`Session::rule_context_design`]).

use crate::commands::{CommandError, CommandResult};
use crate::{Selection, Session};
use keystone_core::groups::{DesignInfo, DesignStatus, Group, ObjectSet, RuleContext, SelectionRule};
use keystone_core::{FrameId, GroupId, Named, SelectionRuleId};
use keystone_design::CheckStatus;
use std::collections::BTreeMap;

/// How a set of objects changes the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectMode {
    /// The objects become the selection.
    #[default]
    Replace,
    /// The objects are added to the selection.
    Add,
    /// The objects are removed from the selection (deselect).
    Remove,
}

impl Selection {
    /// The selection as an object set (no member sets).
    pub fn objects(&self) -> ObjectSet {
        ObjectSet {
            joints: self.joints.clone(),
            frames: self.frames.clone(),
            areas: self.areas.clone(),
            load_areas: self.load_areas.clone(),
            member_sets: Default::default(),
            openings: self.openings.clone(),
        }
    }
}

fn check_name<I: keystone_core::EntityId, T: Named>(arena: &keystone_core::Arena<I, T>, name: &str, own: Option<I>, what: &str) -> Result<String, CommandError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(CommandError(format!("{what} needs a name")));
    }
    if arena.find(name).is_some_and(|other| Some(other) != own) {
        return Err(CommandError(format!("A {} named {name} exists already", what.to_lowercase())));
    }
    Ok(name.to_string())
}

impl Session {
    // ---- evaluating ------------------------------------------------------------------

    /// Design results per frame from the valid design runs (steel first), or
    /// `None` without any.
    pub fn rule_context_design(&self) -> Option<BTreeMap<FrameId, DesignInfo>> {
        let mut out = BTreeMap::new();
        let mut any = false;
        for run in self.valid_runs() {
            any = true;
            for r in &run.rows {
                let status = match r.status {
                    CheckStatus::Pass => DesignStatus::Passed,
                    CheckStatus::Overstressed => DesignStatus::Overstressed,
                    CheckStatus::NotSupported(_) | CheckStatus::NoResults => DesignStatus::NotChecked,
                };
                out.entry(r.frame).or_insert(DesignInfo { status, ratio: r.color_ratio });
            }
        }
        any.then_some(out)
    }

    /// The objects that meet `rule` now (design conditions use the valid design runs).
    pub fn evaluate_rule(&self, rule: &SelectionRule) -> ObjectSet {
        let design = self.rule_context_design();
        rule.evaluate(&self.model, &RuleContext { design: design.as_ref() })
    }

    /// The objects of saved rule `id` now (empty for a missing rule).
    pub fn saved_selection_objects(&self, id: SelectionRuleId) -> ObjectSet {
        self.model.selection_rules.get(id).map(|r| self.evaluate_rule(r)).unwrap_or_default()
    }

    // ---- selecting (not undoable) ------------------------------------------------------

    /// Changes the selection by `objects` (member sets stand for their
    /// frames). Returns the number of objects selected afterwards.
    pub fn select_objects(&mut self, objects: &ObjectSet, mode: SelectMode) -> usize {
        let mut set = objects.clone();
        set.frames = objects.frames_with_sets(&self.model);
        set.member_sets.clear();
        set.retain_existing(&self.model);
        let mut now = match mode {
            SelectMode::Replace => ObjectSet::default(),
            _ => self.selection.objects(),
        };
        match mode {
            SelectMode::Replace | SelectMode::Add => now.extend(&set),
            SelectMode::Remove => now.subtract(&set),
        }
        self.selection.joints = now.joints;
        self.selection.frames = now.frames;
        self.selection.areas = now.areas;
        self.selection.load_areas = now.load_areas;
        self.selection.openings = now.openings;
        self.selection_len()
    }

    /// Number of selected objects.
    pub fn selection_len(&self) -> usize {
        let s = &self.selection;
        s.joints.len() + s.frames.len() + s.areas.len() + s.load_areas.len() + s.openings.len()
    }

    /// Selects the objects of group `id` (see [`Session::select_objects`]).
    pub fn select_group(&mut self, id: GroupId, mode: SelectMode) -> usize {
        let objects = self.model.group_objects(id);
        self.select_objects(&objects, mode)
    }

    /// Selects the objects that meet `rule`.
    pub fn select_by_rule(&mut self, rule: &SelectionRule, mode: SelectMode) -> usize {
        let objects = self.evaluate_rule(rule);
        self.select_objects(&objects, mode)
    }

    // ---- groups (undoable) ---------------------------------------------------------------

    /// First unused group name "G1", "G2", ….
    pub fn next_group_name(&self) -> String {
        (1..).map(|n| format!("G{n}")).find(|c| self.model.groups.find(c).is_none()).unwrap()
    }

    /// Creates group `name` of `objects` (the existing ones).
    pub fn create_group(&mut self, name: &str, objects: &ObjectSet) -> CommandResult {
        let name = check_name(&self.model.groups, name, None, "Group")?;
        let n = objects.len();
        Ok(self.edit_keeping_results(&format!("Created group {name} ({n} object(s))"), |m| {
            m.add_group(&name, objects);
        }))
    }

    /// Renames group `id`.
    pub fn rename_group(&mut self, id: GroupId, name: &str) -> CommandResult {
        let old = self.model.groups.get(id).ok_or_else(|| CommandError("The group no longer exists".into()))?.name.clone();
        let name = check_name(&self.model.groups, name, Some(id), "Group")?;
        Ok(self.edit_keeping_results(&format!("Renamed group {old} to {name}"), |m| m.groups[id].name = name.clone()))
    }

    /// Gives group `id` the colour `color`.
    pub fn set_group_color(&mut self, id: GroupId, color: [u8; 3]) -> CommandResult {
        let g = self.model.groups.get(id).ok_or_else(|| CommandError("The group no longer exists".into()))?;
        let name = g.name.clone();
        Ok(self.edit_keeping_results(&format!("Changed the colour of group {name}"), |m| m.groups[id].color = color))
    }

    /// Deletes groups (their objects stay).
    pub fn delete_groups(&mut self, ids: &[GroupId]) -> CommandResult {
        let names: Vec<String> = ids.iter().filter_map(|&id| self.model.groups.get(id)).map(|g| g.name.clone()).collect();
        if names.is_empty() {
            return Ok(None);
        }
        Ok(self.edit_keeping_results(&format!("Deleted group(s) {}", names.join(", ")), |m| {
            for &id in ids {
                m.groups.remove(id);
            }
        }))
    }

    /// Adds `objects` to group `id`.
    pub fn add_to_group(&mut self, id: GroupId, objects: &ObjectSet) -> CommandResult {
        let name = self.model.groups.get(id).ok_or_else(|| CommandError("The group no longer exists".into()))?.name.clone();
        let n = self.model.clone().add_to_group(id, objects);
        if n == 0 {
            return Err(CommandError(format!("Nothing to add: the objects are in group {name} already")));
        }
        Ok(self.edit_keeping_results(&format!("Added {n} object(s) to group {name}"), |m| {
            m.add_to_group(id, objects);
        }))
    }

    /// Removes `objects` from group `id`.
    pub fn remove_from_group(&mut self, id: GroupId, objects: &ObjectSet) -> CommandResult {
        let name = self.model.groups.get(id).ok_or_else(|| CommandError("The group no longer exists".into()))?.name.clone();
        let n = self.model.clone().remove_from_group(id, objects);
        if n == 0 {
            return Err(CommandError(format!("None of the objects is in group {name}")));
        }
        Ok(self.edit_keeping_results(&format!("Removed {n} object(s) from group {name}"), |m| {
            m.remove_from_group(id, objects);
        }))
    }

    /// Adds the selection to group `id`.
    pub fn add_selection_to_group(&mut self, id: GroupId) -> CommandResult {
        let objects = self.selection.objects();
        self.add_to_group(id, &objects)
    }

    /// Removes the selection from group `id`.
    pub fn remove_selection_from_group(&mut self, id: GroupId) -> CommandResult {
        let objects = self.selection.objects();
        self.remove_from_group(id, &objects)
    }

    /// Locks or unlocks group `id`: while locked, edits that would move,
    /// change or delete its objects are refused (see
    /// [`keystone_core::groups::lock`]).
    pub fn set_group_locked(&mut self, id: GroupId, locked: bool) -> CommandResult {
        let g = self.model.groups.get(id).ok_or_else(|| CommandError("The group no longer exists".into()))?;
        let name = g.name.clone();
        let what = if locked { "Locked" } else { "Unlocked" };
        Ok(self.edit_keeping_results(&format!("{what} group {name}"), |m| m.groups[id].locked = locked))
    }

    /// Makes `id` the current group, which new drawn objects join (`None`:
    /// none). Not an undo step.
    pub fn set_current_group(&mut self, id: Option<GroupId>) -> Result<(), CommandError> {
        if let Some(id) = id {
            if !self.model.groups.contains(id) {
                return Err(CommandError("The group no longer exists".into()));
            }
        }
        self.current_group = id;
        Ok(())
    }

    /// The current group, if it still exists (see [`Session::set_current_group`]).
    pub fn current_group(&self) -> Option<GroupId> {
        self.current_group.filter(|&g| self.model.groups.contains(g))
    }

    /// Adds the joints, frames, areas and floor load areas created since
    /// `mark` to the current group, in the undo step that created them.
    /// `None` without a current group or new objects.
    pub fn join_current_group(&mut self, mark: &crate::ObjectMark) -> Option<crate::Changed> {
        let id = self.current_group()?;
        let objects = self.objects_created_since(mark);
        if objects.is_empty() {
            return None;
        }
        let info = self.history();
        let name = self.model.groups[id].name.clone();
        let description = match info.descriptions.get(info.current) {
            Some(d) => format!("{d} (to group {name})"),
            None => format!("Added to group {name}"),
        };
        self.amend_last(&description, |m| {
            m.add_to_group(id, &objects);
        })
    }

    /// A copy of group `id`, if it exists.
    pub fn group(&self, id: GroupId) -> Option<&Group> {
        self.model.groups.get(id)
    }

    // ---- saved rule-based selections (undoable) --------------------------------------------

    /// Saves `rule` under its name: a new saved selection, or (with `id`) a
    /// replacement of an existing one.
    pub fn save_selection_rule(&mut self, id: Option<SelectionRuleId>, rule: &SelectionRule) -> CommandResult {
        if let Some(id) = id {
            if !self.model.selection_rules.contains(id) {
                return Err(CommandError("The saved selection no longer exists".into()));
            }
        }
        let name = check_name(&self.model.selection_rules, &rule.name, id, "Saved selection")?;
        let mut rule = rule.clone();
        rule.name = name.clone();
        let description = if id.is_some() { format!("Changed saved selection {name}") } else { format!("Saved selection {name}") };
        Ok(self.edit_keeping_results(&description, |m| match id {
            Some(id) => m.selection_rules[id] = rule,
            None => {
                m.selection_rules.insert(rule);
            }
        }))
    }

    /// Deletes saved selections.
    pub fn delete_selection_rules(&mut self, ids: &[SelectionRuleId]) -> CommandResult {
        let names: Vec<String> = ids.iter().filter_map(|&id| self.model.selection_rules.get(id)).map(|r| r.name.clone()).collect();
        if names.is_empty() {
            return Ok(None);
        }
        Ok(self.edit_keeping_results(&format!("Deleted saved selection(s) {}", names.join(", ")), |m| {
            for &id in ids {
                m.selection_rules.remove(id);
            }
        }))
    }

    /// First unused saved selection name "S1", "S2", ….
    pub fn next_selection_rule_name(&self) -> String {
        (1..).map(|n| format!("S{n}")).find(|c| self.model.selection_rules.find(c).is_none()).unwrap()
    }
}
