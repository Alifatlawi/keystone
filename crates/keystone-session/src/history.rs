//! Undoable edits and the undo history.

use crate::{Session, next_revision};
use keystone_core::Model;

/// One state of the model in the undo history.
pub(crate) struct Snapshot {
    /// The change that led to this state.
    pub(crate) description: String,
    /// The model after the change. Arenas and load lists are persistent, so
    /// snapshots share all unchanged parts with each other and the live model.
    pub(crate) model: Model,
}

/// The undo history as a History window shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryInfo<'a> {
    /// Every reachable state, oldest first; `descriptions[0]` is the oldest
    /// state still kept (the opened or new model until the limit drops it).
    pub descriptions: Vec<&'a str>,
    /// Index of the state the model is in now.
    pub current: usize,
}

/// What an edit, undo or redo did to the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changed {
    /// The change as a status line shows it: the edit's description,
    /// "Undo: …", "Redid 3 steps", ….
    pub description: String,
    /// True when the change discarded analysis results (any change does;
    /// this says whether there were any).
    pub results_cleared: bool,
}

impl Session {
    /// Applies an undoable edit. Any edit invalidates analysis results.
    /// Returns `None` (and records nothing) when the model did not change.
    ///
    /// Snapshots are cheap: the model's arenas and load lists are persistent,
    /// so cloning shares them and an edit copies only what it touches. An edit
    /// that changes nothing adds no undo step; the comparison skips every part
    /// still shared with the snapshot, so it costs about as much as the edit.
    pub fn edit(&mut self, description: &str, f: impl FnOnce(&mut Model)) -> Option<Changed> {
        self.edit_with(description, f, false)
    }

    /// Like [`Session::edit`] for changes that leave the analysis valid: the
    /// storeys, section cuts, groups and saved selections (post-processing
    /// and organisation; the analysis does not read them). The results
    /// are kept unless something else changed too.
    pub fn edit_keeping_results(&mut self, description: &str, f: impl FnOnce(&mut Model)) -> Option<Changed> {
        self.edit_with(description, f, true)
    }

    /// Adds `f` to the last undo step (one step with the edit before it,
    /// described as `description`): for follow-ups of a command, such as the
    /// copies drawn on similar floors. Like [`Session::edit`] when there is
    /// no step to add to. Returns `None` when the model did not change.
    pub fn amend_last(&mut self, description: &str, f: impl FnOnce(&mut Model)) -> Option<Changed> {
        if self.position == 0 {
            return self.edit(description, f);
        }
        let before = self.model.clone();
        f(&mut self.model);
        if self.model == before || self.refuse_locked(before.clone()) {
            return None;
        }
        self.history.truncate(self.position + 1);
        let last = &mut self.history[self.position];
        last.description = description.to_string();
        last.model = self.model.clone();
        Some(self.after_change(description.to_string(), false))
    }

    fn edit_with(&mut self, description: &str, f: impl FnOnce(&mut Model), post_only: bool) -> Option<Changed> {
        let before = self.model.clone();
        f(&mut self.model);
        if self.model == before || self.refuse_locked(before.clone()) {
            return None;
        }
        // `before` also holds changes made outside `edit` (display units), so
        // undoing returns to exactly what was on screen.
        self.history[self.position].model = before;
        self.history.truncate(self.position + 1);
        self.history.push_back(Snapshot { description: description.to_string(), model: self.model.clone() });
        self.position += 1;
        while self.history.len() - 1 > self.history_limit.max(1) {
            self.history.pop_front();
            self.position -= 1;
        }
        let keep = post_only && analysis_unchanged(&self.history[self.position - 1].model, &self.model);
        Some(self.after_change(description.to_string(), keep))
    }

    /// Undoes the change from `before` and records why when it would move,
    /// change or delete objects of a locked group (see
    /// [`keystone_core::groups::lock`]). Returns true when it was refused.
    fn refuse_locked(&mut self, before: Model) -> bool {
        if !keystone_core::groups::any_locked(&before) {
            return false;
        }
        match keystone_core::groups::lock_violation(&before, &self.model) {
            Some(v) => {
                self.model = before;
                self.lock_refusal = Some(v);
                true
            }
            None => false,
        }
    }

    /// The last edit refused because of a locked group (cleared by reading
    /// it): front ends show its message. An edit or command refused this way
    /// returns no change (`None` / `Ok(None)`).
    pub fn take_lock_refusal(&mut self) -> Option<keystone_core::groups::LockViolation> {
        self.lock_refusal.take()
    }

    /// Bookkeeping after the model changed: dirty flag, revision, selection
    /// of objects that still exist, results discarded.
    fn after_change(&mut self, description: String, keep_results: bool) -> Changed {
        self.dirty = true;
        let before = std::mem::replace(&mut self.model_rev, next_revision());
        self.selection.prune(&self.model);
        let results_cleared = !keep_results && self.results.take().is_some();
        // Kept results that described the model before still describe it.
        if keep_results && self.results.is_some() && self.analysed_rev == Some(before) {
            self.analysed_rev = Some(self.model_rev);
        }
        Changed { description, results_cleared }
    }

    pub fn can_undo(&self) -> bool {
        self.position > 0
    }

    pub fn can_redo(&self) -> bool {
        self.position + 1 < self.history.len()
    }

    pub fn undo(&mut self) -> Option<Changed> {
        if self.can_undo() { self.jump_to(self.position - 1) } else { None }
    }

    pub fn redo(&mut self) -> Option<Changed> {
        if self.can_redo() { self.jump_to(self.position + 1) } else { None }
    }

    /// The undo history: one description per state and the current position.
    pub fn history(&self) -> HistoryInfo<'_> {
        HistoryInfo {
            descriptions: self.history.iter().map(|s| s.description.as_str()).collect(),
            current: self.position,
        }
    }

    /// Undoes or redoes as many steps as needed to reach history state `index`
    /// (an index into [`HistoryInfo::descriptions`]). Display units stay as
    /// they are, as with a single undo.
    pub fn jump_to(&mut self, index: usize) -> Option<Changed> {
        if index == self.position || index >= self.history.len() {
            return None;
        }
        let units = self.model.display_units;
        let target = self.history[index].model.clone();
        self.history[self.position].model = std::mem::replace(&mut self.model, target);
        self.model.display_units = units;
        let from = std::mem::replace(&mut self.position, index);
        let status = if index < from {
            let what = &self.history[from].description;
            match from - index {
                1 => format!("Undo: {what}"),
                n => format!("Undid {n} steps"),
            }
        } else {
            let what = &self.history[index].description;
            match index - from {
                1 => format!("Redo: {what}"),
                n => format!("Redid {n} steps"),
            }
        };
        let keep = analysis_unchanged(&self.history[from].model, &self.model);
        Some(self.after_change(status, keep))
    }
}

/// True when `a` and `b` differ at most in what the analysis does not use:
/// the storeys, the section cuts, the groups, the saved selections, the
/// project information and the report settings.
pub(crate) fn analysis_unchanged(a: &Model, b: &Model) -> bool {
    let mut a = a.clone();
    a.storeys = b.storeys.clone();
    a.section_cuts = b.section_cuts.clone();
    a.storey_stiffness = b.storey_stiffness;
    a.result_lines = b.result_lines.clone();
    a.groups = b.groups.clone();
    a.selection_rules = b.selection_rules.clone();
    a.project = b.project.clone();
    a.report = b.report.clone();
    a == *b
}
