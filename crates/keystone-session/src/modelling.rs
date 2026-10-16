//! Modelling commands: frame insertion points, property modifiers and local
//! axes, joint local axes, the edit tools (disconnect, connect, add point to
//! area edge, align, trim/extend, change labels) and quick draw on the grid.
//! Each is one undoable step (see [`Session::edit`]).

use crate::commands::{CommandError, CommandResult};
use crate::Session;
use keystone_core::edit::{self, AlignTarget, LabelPattern, quick_draw};
use keystone_core::{
    AreaId, AxesReference, FrameId, InsertionPoint, JointId, PropertyModifiers, Releases, SectionId, ShellModifiers,
    ShellSectionId,
};
use std::collections::BTreeSet;

/// Which objects a change of labels renames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabelTargets {
    Joints(BTreeSet<JointId>),
    Frames(BTreeSet<FrameId>),
    Areas(BTreeSet<AreaId>),
}

fn refuse<T>(msg: impl Into<String>) -> Result<T, CommandError> {
    Err(CommandError(msg.into()))
}

impl Session {
    // ---- assignments ---------------------------------------------------------------

    /// Gives `frames` the insertion point `ins` (cardinal point, joint offsets).
    pub fn assign_insertion_point(&mut self, frames: &BTreeSet<FrameId>, ins: InsertionPoint) -> CommandResult {
        if frames.is_empty() {
            return refuse("Insertion point: select frames first");
        }
        if ins.offset_i.iter().chain(&ins.offset_j).any(|v| !v.is_finite()) {
            return refuse("Insertion point: the joint offsets must be numbers");
        }
        let mut probe = self.model.clone();
        for f in frames {
            probe.frames[*f].insertion = ins;
        }
        if let Some(i) = probe
            .validate()
            .into_iter()
            .find(|i| i.severity == keystone_core::Severity::Error && i.message.contains("joint offsets"))
        {
            return refuse(format!("Insertion point: {}", i.message));
        }
        let what = if ins.is_default() { "centroid".to_string() } else { format!("cardinal point {}", ins.cardinal.number()) };
        Ok(self.edit(&format!("Assigned insertion point ({what}) to {} frame(s)", frames.len()), |m| {
            for f in frames {
                m.frames[*f].insertion = ins;
            }
        }))
    }

    /// Gives `frames` property modifiers (multiplied with their sections'), or
    /// removes them (`None`).
    pub fn assign_frame_modifiers(&mut self, frames: &BTreeSet<FrameId>, modifiers: Option<PropertyModifiers>) -> CommandResult {
        if frames.is_empty() {
            return refuse("Property modifiers: select frames first");
        }
        if let Some(Err(e)) = modifiers.as_ref().map(PropertyModifiers::validate) {
            return refuse(format!("Property modifiers: {e}"));
        }
        let modifiers = modifiers.filter(|m| !m.is_one());
        let what = if modifiers.is_some() { "Assigned property modifiers to" } else { "Removed property modifiers from" };
        Ok(self.edit(&format!("{what} {} frame(s)", frames.len()), |m| {
            for f in frames {
                m.frames[*f].modifiers = modifiers;
            }
        }))
    }

    /// Gives `areas` stiffness, mass and weight modifiers, or removes them.
    pub fn assign_area_modifiers(&mut self, areas: &BTreeSet<AreaId>, modifiers: Option<ShellModifiers>) -> CommandResult {
        if areas.is_empty() {
            return refuse("Area modifiers: select areas first");
        }
        if let Some(Err(e)) = modifiers.as_ref().map(ShellModifiers::validate) {
            return refuse(format!("Area modifiers: {e}"));
        }
        let modifiers = modifiers.filter(|m| !m.is_one());
        let what = if modifiers.is_some() { "Assigned stiffness modifiers to" } else { "Removed stiffness modifiers from" };
        Ok(self.edit(&format!("{what} {} area(s)", areas.len()), |m| {
            for a in areas {
                m.areas[*a].modifiers = modifiers;
            }
        }))
    }

    /// Sets the local axes of `frames`: the rotation `angle` (degrees) and an
    /// optional advanced reference (then `angle` is an additional rotation).
    pub fn assign_frame_axes(&mut self, frames: &BTreeSet<FrameId>, angle: f64, reference: Option<AxesReference>) -> CommandResult {
        if frames.is_empty() {
            return refuse("Local axes: select frames first");
        }
        if !angle.is_finite() {
            return refuse("Local axes: the angle must be a number");
        }
        Ok(self.edit(&format!("Assigned local axes to {} frame(s)", frames.len()), |m| {
            for f in frames {
                m.frames[*f].angle = angle;
                m.frames[*f].axes_reference = reference;
            }
        }))
    }

    /// Gives `joints` local axes (angles A, B, C in degrees; see
    /// `keystone_core::model::axes`), or global axes (`None`). Restraints and
    /// springs of those joints then act along the local axes.
    pub fn assign_joint_axes(&mut self, joints: &BTreeSet<JointId>, angles: Option<[f64; 3]>) -> CommandResult {
        if joints.is_empty() {
            return refuse("Joint local axes: select joints first");
        }
        if angles.is_some_and(|a| a.iter().any(|v| !v.is_finite())) {
            return refuse("Joint local axes: the angles must be numbers");
        }
        let angles = angles.filter(|a| a.iter().any(|&v| v != 0.0));
        let what = if angles.is_some() { "Assigned local axes to" } else { "Reset to global axes:" };
        Ok(self.edit(&format!("{what} {} joint(s)", joints.len()), |m| {
            for j in joints {
                m.joints[*j].local_axes = angles;
            }
        }))
    }

    // ---- edit tools --------------------------------------------------------------------

    /// Edit › Disconnect: every object at one of `joints` gets its own joint.
    pub fn disconnect_joints(&mut self, joints: &BTreeSet<JointId>) -> CommandResult {
        let n = edit::disconnect_joints(&mut self.model.clone(), joints).len();
        if n == 0 {
            return refuse("Disconnect: none of the selected joints connects two or more objects");
        }
        Ok(self.edit(&format!("Disconnected joints ({n} joint(s) added)"), |m| {
            edit::disconnect_joints(m, joints);
        }))
    }

    /// Edit › Connect: merges the given joints that share a position.
    pub fn connect_joints(&mut self, joints: &BTreeSet<JointId>) -> CommandResult {
        let tol = self.model.merge_tolerance();
        let n = edit::connect_joints(&mut self.model.clone(), joints, tol);
        if n == 0 {
            return refuse("Connect: no two of the selected joints are at the same place");
        }
        Ok(self.edit(&format!("Connected joints ({n} merged)"), |m| {
            edit::connect_joints(m, joints, tol);
        }))
    }

    /// Edit › Add point to area edge: the `joints` lying on edges of `areas`
    /// become corners of those areas (quadrilaterals are split in two).
    pub fn add_points_to_area_edges(&mut self, areas: &BTreeSet<AreaId>, joints: &BTreeSet<JointId>) -> CommandResult {
        if areas.is_empty() || joints.is_empty() {
            return refuse("Add point to area edge: select the areas and the joints on their edges");
        }
        let n = edit::add_points_to_area_edges(&mut self.model.clone(), areas, joints);
        if n == 0 {
            return refuse("Add point to area edge: none of the selected joints lies on an edge of a selected area");
        }
        Ok(self.edit(&format!("Added {n} point(s) to area edges"), |m| {
            edit::add_points_to_area_edges(m, areas, joints);
        }))
    }

    /// Edit › Align joints: moves `joints` onto a coordinate, line or plane.
    pub fn align_joints(&mut self, joints: &BTreeSet<JointId>, target: AlignTarget) -> CommandResult {
        let n = edit::align_joints(&mut self.model.clone(), joints, target).map_err(|e| CommandError(format!("Align joints: {e}")))?;
        if n == 0 {
            return Ok(None);
        }
        Ok(self.edit(&format!("Aligned {n} joint(s)"), |m| {
            let _ = edit::align_joints(m, joints, target);
        }))
    }

    /// Edit › Trim/extend frames: the end of each of `frames` nearer to the
    /// `target` frame moves to where it meets the target. Frames that cannot
    /// meet it are listed in the error when none can.
    pub fn trim_extend_frames(&mut self, frames: &BTreeSet<FrameId>, target: FrameId) -> CommandResult {
        if !self.model.frames.contains(target) {
            return refuse("Trim/extend: pick the target frame");
        }
        let report = edit::trim_extend_frames(&mut self.model.clone(), frames, target);
        if report.changed.is_empty() {
            let why = report.skipped.first().map_or("nothing to trim or extend".to_string(), |(f, r)| {
                format!("frame {} cannot reach it: {r}", self.model.frames.name_of(*f))
            });
            return refuse(format!("Trim/extend: {why}"));
        }
        let skipped = report.skipped.len();
        let mut description = format!("Trimmed/extended {} frame(s) to frame {}", report.changed.len(), self.model.frames.name_of(target));
        if skipped > 0 {
            description.push_str(&format!(" ({skipped} could not reach it)"));
        }
        Ok(self.edit(&description, |m| {
            edit::trim_extend_frames(m, frames, target);
        }))
    }

    /// Edit › Change labels: renames the objects by `pattern`.
    pub fn change_labels(&mut self, targets: &LabelTargets, pattern: &LabelPattern) -> CommandResult {
        let run = |m: &mut keystone_core::Model| match targets {
            LabelTargets::Joints(s) => edit::relabel_joints(m, s, pattern),
            LabelTargets::Frames(s) => edit::relabel_frames(m, s, pattern),
            LabelTargets::Areas(s) => edit::relabel_areas(m, s, pattern),
        };
        let n = run(&mut self.model.clone()).map_err(|e| CommandError(format!("Change labels: {e}")))?;
        if n == 0 {
            return Ok(None);
        }
        Ok(self.edit(&format!("Changed {n} label(s)"), |m| {
            let _ = run(m);
        }))
    }

    // ---- quick draw ----------------------------------------------------------------------

    /// Draw › Quick draw frames: a frame on a grid line segment.
    pub fn quick_draw_frame(&mut self, a: [f64; 3], b: [f64; 3], section: SectionId) -> CommandResult {
        if quick_draw::quick_frame(&mut self.model.clone(), a, b, section, Releases::NONE).is_none() {
            return Ok(None);
        }
        Ok(self.edit("Quick draw: frame", |m| {
            quick_draw::quick_frame(m, a, b, section, Releases::NONE);
        }))
    }

    /// Draw › Quick draw braces in a grid cell.
    pub fn quick_draw_braces(
        &mut self,
        cell: &[[f64; 3]; 4],
        kind: quick_draw::BraceKind,
        section: SectionId,
        releases: Releases,
    ) -> CommandResult {
        let n = quick_draw::quick_braces(&mut self.model.clone(), cell, kind, section, releases).len();
        if n == 0 {
            return Ok(None);
        }
        Ok(self.edit(&format!("Quick draw: {n} brace(s), {}", kind.label()), |m| {
            quick_draw::quick_braces(m, cell, kind, section, releases);
        }))
    }

    /// Draw › Quick draw secondary beams: `count` beams in a grid cell,
    /// parallel to its u edges (`along_u`) or its v edges.
    pub fn quick_draw_secondary_beams(
        &mut self,
        cell: &[[f64; 3]; 4],
        count: usize,
        along_u: bool,
        section: SectionId,
        releases: Releases,
    ) -> CommandResult {
        if count == 0 {
            return refuse("Secondary beams: the number of beams must be at least 1");
        }
        let n = quick_draw::quick_secondary_beams(&mut self.model.clone(), cell, count, along_u, section, releases).len();
        if n == 0 {
            return Ok(None);
        }
        Ok(self.edit(&format!("Quick draw: {n} secondary beam(s)"), |m| {
            quick_draw::quick_secondary_beams(m, cell, count, along_u, section, releases);
        }))
    }

    /// Draw › Quick draw areas: an area in a grid cell.
    pub fn quick_draw_area(&mut self, cell: &[[f64; 3]; 4], section: ShellSectionId) -> CommandResult {
        if quick_draw::quick_area(&mut self.model.clone(), cell, section).is_none() {
            return Ok(None);
        }
        Ok(self.edit("Quick draw: area", |m| {
            quick_draw::quick_area(m, cell, section);
        }))
    }
}
