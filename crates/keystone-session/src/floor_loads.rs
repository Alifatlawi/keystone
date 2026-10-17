//! Floor load area commands: add, change and delete load areas and update
//! the frame loads generated from them ([`keystone_loads::area_to_frame`]).
//! Each command is one undoable step that also regenerates the loads, so a
//! load area and its loads never disagree after a command.
//!
//! Before an analysis ([`Session::analyze`], [`Session::start_analysis`])
//! the session checks whether the generated loads are stale (a corner joint
//! moved, a frame was split or deleted, a pattern removed, …) and, if so,
//! regenerates them as their own undo step, "Updated floor loads before
//! analysis".

use crate::{Changed, CommandError, Session};
use keystone_core::{Disconnected, Distribution, JointId, LoadArea, LoadAreaId, LoadAreaLoad, LoadOwner};
use keystone_loads::area_to_frame::{self, Applied, Generation, layout::Layout};
use std::collections::{BTreeSet, HashSet};

/// What a floor load command did.
#[derive(Debug, Clone)]
pub struct FloorLoadsUpdated {
    /// The undo step (None when the model did not change).
    pub changed: Option<Changed>,
    pub generation: Generation,
    pub applied: Applied,
}

impl Session {
    /// The distribution of every load area of the current model (no change).
    pub fn preview_floor_loads(&self) -> Generation {
        area_to_frame::compute(&self.model)
    }

    /// True when the generated floor loads differ from what the load areas give now.
    pub fn floor_loads_stale(&self) -> bool {
        area_to_frame::is_stale(&self.model)
    }

    /// Adds one load area per corner list (each checked first: planar,
    /// simple, not already a load area) with the given distribution and
    /// loads, and generates their loads: one undo step.
    pub fn add_load_areas(
        &mut self,
        corners: &[Vec<JointId>],
        distribution: Distribution,
        loads: &[LoadAreaLoad],
    ) -> Result<(Vec<LoadAreaId>, FloorLoadsUpdated), CommandError> {
        let mut existing: HashSet<Vec<JointId>> = self
            .model
            .load_areas
            .values()
            .map(|a| {
                let mut k = a.joints.clone();
                k.sort();
                k
            })
            .collect();
        let mut accepted = Vec::new();
        let mut refused = Vec::new();
        for c in corners {
            let mut key = c.clone();
            key.sort();
            if !existing.insert(key) {
                refused.push("a load area with these corners exists already".to_string());
                continue;
            }
            match Layout::new(&self.model, &LoadArea::new("", c.clone(), distribution, Vec::new())) {
                Ok(_) => accepted.push(c.clone()),
                Err(e) => refused.push(e),
            }
        }
        if accepted.is_empty() {
            let why = refused.first().cloned().unwrap_or_else(|| "no corners given".into());
            return Err(CommandError(format!("Floor load area: {why}")));
        }
        let mut ids = Vec::new();
        let mut out = (Generation::default(), Applied::default());
        let n = accepted.len();
        let changed = self.edit(&format!("Added {n} floor load area(s)"), |m| {
            for c in accepted {
                ids.push(m.add_load_area(c, distribution, loads.to_vec()));
            }
            out = area_to_frame::update(m);
        });
        Ok((ids, FloorLoadsUpdated { changed, generation: out.0, applied: out.1 }))
    }

    /// Changes load areas with `f` (distribution, loads, name, …) and
    /// regenerates the loads: one undo step.
    pub fn change_load_areas(&mut self, ids: &BTreeSet<LoadAreaId>, description: &str, f: impl Fn(&mut LoadArea)) -> FloorLoadsUpdated {
        let mut out = (Generation::default(), Applied::default());
        let changed = self.edit(description, |m| {
            for &id in ids {
                if let Some(a) = m.load_areas.get(id) {
                    let mut a = a.clone();
                    f(&mut a);
                    if m.load_areas[id] != a {
                        m.load_areas[id] = a;
                    }
                }
            }
            out = area_to_frame::update(m);
        });
        FloorLoadsUpdated { changed, generation: out.0, applied: out.1 }
    }

    /// Deletes load areas and their generated loads: one undo step.
    pub fn delete_load_areas(&mut self, ids: &BTreeSet<LoadAreaId>) -> Option<Changed> {
        let changed = self.edit(&format!("Deleted {} floor load area(s)", ids.len()), |m| m.delete_load_areas(ids));
        self.selection.load_areas.retain(|a| !ids.contains(a));
        changed
    }

    /// Regenerates the loads of every load area (the dialog's Update): one
    /// undo step, none when they are up to date.
    pub fn update_floor_loads(&mut self, description: &str) -> FloorLoadsUpdated {
        let mut out = (Generation::default(), Applied::default());
        let changed = self.edit(description, |m| out = area_to_frame::update(m));
        FloorLoadsUpdated { changed, generation: out.0, applied: out.1 }
    }

    /// Turns the generated loads of `owners` (floor load areas, the snow,
    /// wind or seismic generator) into ordinary loads: one undo step
    /// (see [`keystone_core::disconnect`]). Disconnected load areas are
    /// deleted, their loads stay.
    pub fn disconnect_generated(&mut self, owners: &[LoadOwner]) -> Result<(Option<Changed>, Disconnected), CommandError> {
        let owners: Vec<LoadOwner> = owners.iter().copied().filter(|o| self.model.load_owners().contains(o)).collect();
        if owners.is_empty() {
            return Err(CommandError("Nothing to disconnect: choose a generator or floor load area that has generated loads".into()));
        }
        let names: Vec<String> = owners.iter().map(|o| o.label(&self.model)).collect();
        let what = if names.len() > 3 { format!("{} generators and load areas", names.len()) } else { names.join(", ") };
        let mut done = Disconnected::default();
        let changed = self.edit(&format!("Disconnected the loads of {what}"), |m| done = keystone_core::disconnect(m, &owners));
        self.selection.prune(&self.model);
        Ok((changed, done))
    }

    /// Regenerates the floor loads if they are stale (before an analysis).
    pub fn update_floor_loads_if_stale(&mut self) -> Option<FloorLoadsUpdated> {
        if !self.floor_loads_stale() {
            return None;
        }
        Some(self.update_floor_loads("Updated floor loads before analysis"))
    }
}
