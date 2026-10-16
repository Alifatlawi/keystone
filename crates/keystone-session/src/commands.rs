//! Named model-changing commands. Each is one undoable step recorded with a
//! description, built on [`Session::edit`], so every front end (desktop menu,
//! iPad button, command line, Python) changes the model the same way.
//!
//! A command returns `Ok(Some(change))` when it changed the model,
//! `Ok(None)` when there was nothing to change, and `Err` with a message for
//! the user when it was refused.

use crate::{Changed, Session};
use keystone_core::groups::member_set;
use keystone_core::{AreaId, AreaMesh, FrameId, JointId, SectionId, ShellSectionId, polygon_area};
use std::collections::BTreeSet;

/// A command that was refused, with the reason as the user should read it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct CommandError(pub String);

pub type CommandResult = Result<Option<Changed>, CommandError>;

impl Session {
    /// The selected frames, or every frame when none is selected.
    pub fn selected_frames_or_all(&self) -> BTreeSet<FrameId> {
        if self.selection.frames.is_empty() { self.model.frames.ids().collect() } else { self.selection.frames.clone() }
    }

    /// Deletes the selected joints, frames, areas and load areas and clears
    /// the selection.
    pub fn delete_selection(&mut self) -> Option<Changed> {
        if self.selection.is_empty() {
            return None;
        }
        let sel = self.selection.clone();
        let n = sel.joints.len() + sel.frames.len() + sel.areas.len() + sel.load_areas.len();
        let changed = self.edit(&format!("Deleted {n} object(s)"), |m| {
            m.delete_load_areas(&sel.load_areas);
            m.delete_areas(&sel.areas);
            m.delete_frames(&sel.frames);
            m.delete_joints(&sel.joints);
        });
        self.selection.clear();
        changed
    }

    /// Gives `joints` the restraint `r`; `what` names it in the description
    /// ("fixed supports").
    pub fn assign_restraint(&mut self, joints: &BTreeSet<JointId>, r: [bool; 6], what: &str) -> Option<Changed> {
        self.edit(&format!("Assigned {what} to {} joint(s)", joints.len()), |m| {
            for j in joints {
                m.joints[*j].restraint = r;
            }
        })
    }

    /// Gives `frames` the frame section `section`.
    pub fn assign_frame_section(&mut self, frames: &BTreeSet<FrameId>, section: SectionId) -> Option<Changed> {
        self.edit("Assigned section", |m| frames.iter().for_each(|f| m.frames[*f].section = section))
    }

    /// Gives `areas` the shell section `section`.
    pub fn assign_shell_section(&mut self, areas: &BTreeSet<AreaId>, section: ShellSectionId) -> Option<Changed> {
        self.edit("Assigned shell section", |m| areas.iter().for_each(|x| m.areas[*x].section = section))
    }

    /// Deletes joints that no frame or area uses and that carry nothing.
    pub fn remove_unused_joints(&mut self) -> Option<Changed> {
        self.edit("Removed unused joints", |m| m.delete_orphan_joints())
    }

    /// Adds an area through `points` (joints are reused or created) with the
    /// shell section `section`.
    pub fn add_area(&mut self, points: &[[f64; 3]], section: ShellSectionId) -> CommandResult {
        let tol = self.model.merge_tolerance();
        if polygon_area(points) <= tol * tol {
            return Err(CommandError("The picked points do not enclose an area".into()));
        }
        Ok(self.edit("Drew area", |m| {
            let joints = points.iter().map(|&p| m.joint_at_or_add(p, tol)).collect();
            m.add_area(joints, section);
        }))
    }

    /// Joins chains of collinear `frames` back into single members.
    pub fn join_frames(&mut self, frames: &BTreeSet<FrameId>) -> CommandResult {
        let removed = keystone_core::edit::join_collinear_frames(&mut self.model.clone(), frames);
        if removed == 0 {
            return Err(CommandError("Join frames: no consecutive collinear frames to join".into()));
        }
        Ok(self.edit(&format!("Joined frames ({removed} frame(s) merged into their neighbours)"), |m| {
            keystone_core::edit::join_collinear_frames(m, frames);
        }))
    }

    /// Makes `frames` one member set (designed as one continuous member).
    pub fn create_member_set(&mut self, frames: &BTreeSet<FrameId>) -> CommandResult {
        let mut probe = self.model.clone();
        match member_set::create_member_set(&mut probe, frames, None) {
            Err(e) => Err(CommandError(format!("Member set: {e}"))),
            Ok(id) => {
                let name = probe.member_sets[id].name.clone();
                Ok(self.edit(&format!("Created member set {name} from {} frame(s)", frames.len()), |m| {
                    let _ = member_set::create_member_set(m, frames, Some(&name));
                }))
            }
        }
    }

    /// Removes the member sets that `frames` belong to.
    pub fn dissolve_member_sets(&mut self, frames: &BTreeSet<FrameId>) -> CommandResult {
        let n = member_set::dissolve_member_sets(&mut self.model.clone(), frames);
        if n == 0 {
            return Err(CommandError("None of the selected frames is in a member set".into()));
        }
        Ok(self.edit(&format!("Dissolved {n} member set(s)"), |m| {
            member_set::dissolve_member_sets(m, frames);
        }))
    }

    /// A member set for every chain of collinear `frames` not in a set yet.
    pub fn generate_member_sets(&mut self, frames: &BTreeSet<FrameId>) -> CommandResult {
        let n = member_set::generate_member_sets(&mut self.model.clone(), frames).len();
        if n == 0 {
            return Err(CommandError("Generate member sets: no chains of collinear frames outside existing sets".into()));
        }
        Ok(self.edit(&format!("Generated {n} member set(s) from collinear frames"), |m| {
            member_set::generate_member_sets(m, frames);
        }))
    }

    /// Sets the analysis-time meshing of `areas`; `None` makes them use the
    /// model default ([`Self::set_default_area_mesh`]).
    pub fn assign_area_mesh(&mut self, areas: &BTreeSet<AreaId>, mesh: Option<AreaMesh>) -> CommandResult {
        if let Some(p) = mesh.and_then(|m| m.method.problem()) {
            return Err(CommandError(format!("Area mesh: {p}")));
        }
        if areas.is_empty() {
            return Err(CommandError("Area mesh: select the areas first".into()));
        }
        let unmeshed_polygon = areas.iter().find(|&&a| {
            self.model.areas.get(a).is_some_and(|x| x.joints.len() > 4)
                && mesh.unwrap_or(self.model.options.area_mesh).method.is_none()
        });
        if let Some(&a) = unmeshed_polygon {
            return Err(CommandError(format!(
                "Area mesh: area '{}' has more than 4 joints and must be meshed",
                self.model.areas[a].name
            )));
        }
        let what = match mesh {
            Some(m) => format!("Assigned area mesh ({})", m.describe()),
            None => "Area mesh set to the model default".to_string(),
        };
        Ok(self.edit(&what, |m| {
            for &a in areas {
                if let Some(area) = m.areas.get_mut(a) {
                    area.mesh = mesh;
                }
            }
        }))
    }

    /// Sets the default meshing of areas without a setting of their own
    /// (`AnalysisOptions::area_mesh`).
    pub fn set_default_area_mesh(&mut self, mesh: AreaMesh) -> CommandResult {
        if let Some(p) = mesh.method.problem() {
            return Err(CommandError(format!("Default area mesh: {p}")));
        }
        if mesh.method.is_none() {
            if let Some((_, a)) = self.model.areas.iter().find(|(_, a)| a.joints.len() > 4 && a.mesh.is_none()) {
                return Err(CommandError(format!(
                    "Default area mesh: area '{}' has more than 4 joints and needs meshing",
                    a.name
                )));
            }
        }
        Ok(self.edit(&format!("Default area mesh: {}", mesh.describe()), |m| m.options.area_mesh = mesh))
    }
}
