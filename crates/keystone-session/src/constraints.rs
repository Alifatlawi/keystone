//! Joint constraints (Define › Joint constraints…, Assign › Joint ›
//! Constraints…), line springs (Assign › Frame › Line springs…) and area
//! springs (Assign › Area › Area springs…). Each command is one undo step.

use crate::commands::{CommandError, CommandResult};
use crate::Session;
use keystone_core::{AreaId, AreaSpring, ConstraintId, FrameId, JointConstraint, JointId, LineSpring};
use std::collections::BTreeSet;

fn refuse<T>(msg: impl Into<String>) -> Result<T, CommandError> {
    Err(CommandError(msg.into()))
}

/// How [`Session::assign_joint_constraint`] changes the joints' membership.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstraintAssign {
    /// The joints join the constraint (keeping their others).
    Add,
    /// The joints leave the constraint.
    Remove,
    /// The joints leave every constraint and join this one.
    Replace,
}

impl Session {
    /// Replaces the joint constraint definitions by `draft` (existing ones
    /// keep their id; a removed one releases its joints). Names must be
    /// unique and non-empty and each kind valid.
    pub fn set_joint_constraints(&mut self, draft: &[(Option<ConstraintId>, JointConstraint)]) -> CommandResult {
        let mut names = BTreeSet::new();
        for (_, c) in draft {
            let name = c.name.trim();
            if name.is_empty() {
                return refuse("Joint constraints: every constraint needs a name");
            }
            if !names.insert(name.to_string()) {
                return refuse(format!("Joint constraints: the name {name} is used twice"));
            }
            if let Some(p) = c.kind.problem() {
                return refuse(format!("Joint constraint {name}: {p}"));
            }
        }
        let unchanged = draft.len() == self.model.constraints.len()
            && draft.iter().all(|(id, c)| id.is_some_and(|id| self.model.constraints.get(id) == Some(c)));
        if unchanged {
            return Ok(None);
        }
        let draft = draft.to_vec();
        Ok(self.edit("Edited joint constraints", |m| {
            let keep: Vec<ConstraintId> = draft.iter().filter_map(|(id, _)| *id).collect();
            let removed: Vec<ConstraintId> = m.constraints.ids().filter(|id| !keep.contains(id)).collect();
            for id in removed {
                m.delete_constraint(id);
            }
            for (id, mut c) in draft {
                c.name = c.name.trim().to_string();
                match id {
                    Some(id) if m.constraints.contains(id) => m.constraints[id] = c,
                    _ => {
                        m.constraints.insert(c);
                    }
                }
            }
        }))
    }

    /// Adds `joints` to constraint `id`, removes them from it, or makes it
    /// their only constraint.
    pub fn assign_joint_constraint(&mut self, joints: &BTreeSet<JointId>, id: ConstraintId, how: ConstraintAssign) -> CommandResult {
        if joints.is_empty() {
            return refuse("Joint constraints: select joints first");
        }
        let Some(c) = self.model.constraints.get(id) else {
            return refuse("Joint constraints: the constraint no longer exists");
        };
        let name = c.name.clone();
        let changes = joints.iter().any(|j| {
            let list = &self.model.joints[*j].constraints;
            match how {
                ConstraintAssign::Add => !list.contains(&id),
                ConstraintAssign::Remove => list.contains(&id),
                ConstraintAssign::Replace => list.as_slice() != [id],
            }
        });
        if !changes {
            return Ok(None);
        }
        let what = match how {
            ConstraintAssign::Add | ConstraintAssign::Replace => format!("Assigned {} joint(s) to constraint {name}", joints.len()),
            ConstraintAssign::Remove => format!("Removed {} joint(s) from constraint {name}", joints.len()),
        };
        Ok(self.edit(&what, |m| {
            for j in joints {
                let list = &mut m.joints[*j].constraints;
                match how {
                    ConstraintAssign::Add => {
                        if !list.contains(&id) {
                            list.push(id);
                        }
                    }
                    ConstraintAssign::Remove => list.retain(|&c| c != id),
                    ConstraintAssign::Replace => *list = vec![id],
                }
            }
        }))
    }

    /// Removes `joints` from every joint constraint.
    pub fn clear_joint_constraints(&mut self, joints: &BTreeSet<JointId>) -> CommandResult {
        if joints.is_empty() {
            return refuse("Joint constraints: select joints first");
        }
        if joints.iter().all(|j| self.model.joints[*j].constraints.is_empty()) {
            return Ok(None);
        }
        Ok(self.edit(&format!("Removed {} joint(s) from their constraints", joints.len()), |m| {
            for j in joints {
                m.joints[*j].constraints.clear();
            }
        }))
    }

    /// Gives `frames` a line spring (elastic foundation), or removes it (`None`
    /// or all stiffness zero).
    pub fn assign_line_springs(&mut self, frames: &BTreeSet<FrameId>, spring: Option<LineSpring>) -> CommandResult {
        if frames.is_empty() {
            return refuse("Line springs: select frames first");
        }
        if let Some(p) = spring.as_ref().and_then(LineSpring::problem) {
            return refuse(format!("Line springs: {p}"));
        }
        let spring = spring.filter(|s| !s.is_zero());
        if frames.iter().all(|f| self.model.frames[*f].line_spring == spring) {
            return Ok(None);
        }
        let what = if spring.is_some() { "Assigned line springs to" } else { "Removed line springs from" };
        Ok(self.edit(&format!("{what} {} frame(s)", frames.len()), |m| {
            for f in frames {
                m.frames[*f].line_spring = spring;
            }
        }))
    }

    /// Gives `areas` an area spring (elastic foundation), or removes it.
    pub fn assign_area_springs(&mut self, areas: &BTreeSet<AreaId>, spring: Option<AreaSpring>) -> CommandResult {
        if areas.is_empty() {
            return refuse("Area springs: select areas first");
        }
        if let Some(p) = spring.as_ref().and_then(AreaSpring::problem) {
            return refuse(format!("Area springs: {p}"));
        }
        let spring = spring.filter(|s| !s.is_zero());
        if areas.iter().all(|a| self.model.areas[*a].springs == spring) {
            return Ok(None);
        }
        let what = if spring.is_some() { "Assigned area springs to" } else { "Removed area springs from" };
        Ok(self.edit(&format!("{what} {} area(s)", areas.len()), |m| {
            for a in areas {
                m.areas[*a].springs = spring;
            }
        }))
    }
}
