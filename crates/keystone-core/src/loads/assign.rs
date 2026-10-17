//! Assigning joint, frame and area loads to a selection (Assign › Joint /
//! Frame / Area loads… and the inspector): add to the loads already there,
//! replace those of the same type in the pattern, or delete them. Loads
//! written by generators (floor load areas) are never replaced or deleted
//! here; they are regenerated.

use super::*;
use crate::ids::{AreaId, FrameId, JointId, PatternId};
use crate::model::Model;
use std::collections::BTreeSet;
use std::mem::discriminant;

/// How new loads combine with the loads already on the objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignMode {
    /// Keep the existing loads and add the new ones.
    Add,
    /// Remove the existing loads of the same type in the pattern first.
    Replace,
    /// Only remove the existing loads of the same type in the pattern.
    Delete,
}

impl Model {
    /// Joint loads (`values`, global or joint-local) on `joints`. Replace and
    /// Delete act on the user's joint loads of the pattern.
    pub fn assign_joint_loads(&mut self, joints: &BTreeSet<JointId>, pattern: PatternId, values: [f64; 6], local: bool, mode: AssignMode) {
        self.assign_joint_loads_in(joints, pattern, values, local, None, mode);
    }

    /// [`Model::assign_joint_loads`] with the values along the axes of user
    /// coordinate system `system` (by name; ignored for local loads).
    pub fn assign_joint_loads_in(&mut self, joints: &BTreeSet<JointId>, pattern: PatternId, values: [f64; 6], local: bool, system: Option<String>, mode: AssignMode) {
        if mode != AssignMode::Add {
            self.joint_loads.retain(|l| !(l.pattern == pattern && joints.contains(&l.joint) && l.generated.is_none()));
        }
        if mode != AssignMode::Delete {
            let system = system.filter(|s| !local && s != crate::model::GLOBAL_GRID);
            for &j in joints {
                self.joint_loads.push(JointLoad { local, system: system.clone(), ..JointLoad::new(pattern, j, values) });
            }
        }
    }

    /// Imposed displacements on `joints` (the joint's restraint axes).
    /// Replace and Delete act on the displacements of the pattern.
    pub fn assign_joint_displacements(&mut self, joints: &BTreeSet<JointId>, pattern: PatternId, values: [f64; 6], mode: AssignMode) {
        if mode != AssignMode::Add {
            self.joint_displacements.retain(|l| !(l.pattern == pattern && joints.contains(&l.joint)));
        }
        if mode != AssignMode::Delete {
            for &joint in joints {
                self.joint_displacements.push(JointDisplacement { pattern, joint, values });
            }
        }
    }

    /// Frame loads on `frames`: each of `loads` (their `frame` is ignored)
    /// goes on every frame. Replace and Delete remove the user's loads of the
    /// pattern with the same type as any of `loads` first.
    pub fn assign_frame_loads(&mut self, frames: &BTreeSet<FrameId>, pattern: PatternId, loads: &[FrameLoad], mode: AssignMode) {
        if mode != AssignMode::Add {
            let kinds: Vec<_> = loads.iter().map(|l| discriminant(&l.kind)).collect();
            self.frame_loads.retain(|l| {
                !(l.pattern == pattern && frames.contains(&l.frame) && l.generated.is_none() && kinds.contains(&discriminant(&l.kind)))
            });
        }
        if mode != AssignMode::Delete {
            for &frame in frames {
                for l in loads {
                    self.frame_loads.push(FrameLoad { pattern, frame, generated: None, ..l.clone() });
                }
            }
        }
    }

    /// An opening load like `load` on each of `openings`. Replace and Delete
    /// remove the opening loads of the pattern on those openings first.
    pub fn assign_opening_loads(&mut self, openings: &BTreeSet<crate::ids::OpeningId>, load: &super::OpeningLoad, mode: AssignMode) {
        if mode != AssignMode::Add {
            self.opening_loads.retain(|l| !(l.pattern == load.pattern && openings.contains(&l.opening)));
        }
        if mode != AssignMode::Delete {
            for &opening in openings.iter().filter(|&&o| self.openings.contains(o)) {
                self.opening_loads.push(super::OpeningLoad { opening, ..load.clone() });
            }
        }
    }

    /// Area loads on `areas`, like [`Model::assign_frame_loads`].
    pub fn assign_area_loads(&mut self, areas: &BTreeSet<AreaId>, pattern: PatternId, loads: &[AreaLoad], mode: AssignMode) {
        if mode != AssignMode::Add {
            let kinds: Vec<_> = loads.iter().map(|l| discriminant(&l.kind)).collect();
            self.area_loads.retain(|l| !(l.pattern == pattern && areas.contains(&l.area) && kinds.contains(&discriminant(&l.kind))));
        }
        if mode != AssignMode::Delete {
            for &area in areas {
                for l in loads {
                    self.area_loads.push(AreaLoad { pattern, area, ..l.clone() });
                }
            }
        }
    }
}
