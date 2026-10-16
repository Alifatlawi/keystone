//! Frame objects: end releases, end offsets, and section lists for design.

use super::axes::{AxesReference, InsertionPoint};
use crate::ids::*;
use crate::properties::PropertyModifiers;
use serde::{Deserialize, Serialize};

/// End releases in local member axes: [P, V2, V3, T, M2, M3] at each end.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Releases {
    pub i: [bool; 6],
    pub j: [bool; 6],
}

impl Releases {
    pub const NONE: Self = Self { i: [false; 6], j: [false; 6] };
    /// Moment releases about both bending axes at both ends (a pin-ended member).
    pub const PINNED: Self = Self {
        i: [false, false, false, false, true, true],
        j: [false, false, false, false, true, true],
    };

    pub fn any(&self) -> bool {
        self.i.iter().chain(self.j.iter()).any(|&r| r)
    }
}

/// Rigid end zones measured along the member from each joint.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EndOffsets {
    pub i: f64,
    pub j: f64,
    /// Fraction (0..=1) of each offset that is treated as rigid.
    pub rigid_factor: f64,
}

impl Default for EndOffsets {
    fn default() -> Self {
        Self { i: 0.0, j: 0.0, rigid_factor: 1.0 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub name: String,
    pub joint_i: JointId,
    pub joint_j: JointId,
    pub section: SectionId,
    /// Rotation of local axes 2 and 3 about local 1, degrees.
    #[serde(default)]
    pub angle: f64,
    #[serde(default)]
    pub releases: Releases,
    #[serde(default)]
    pub offsets: EndOffsets,
    /// Auto-select section list: design optimisation picks this frame's
    /// section from the list (the current section stays the analysis section).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_select: Option<SectionListId>,
    /// Cardinal point and joint offsets (default: centroid on the joint line;
    /// not written to files while default).
    #[serde(default, skip_serializing_if = "InsertionPoint::is_default")]
    pub insertion: InsertionPoint,
    /// Property modifiers assigned to this frame, multiplied with the
    /// section's modifiers (see [`Frame::effective_modifiers`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifiers: Option<PropertyModifiers>,
    /// Advanced local axes: the 1-2 or 1-3 plane through a reference vector
    /// or point; `angle` is then an additional rotation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axes_reference: Option<AxesReference>,
    /// Elastic foundation along the frame (stiffness per unit length). Not
    /// written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_spring: Option<super::constraints::LineSpring>,
}

impl Frame {
    /// A frame with default releases, offsets, insertion and axes.
    pub fn new(name: impl Into<String>, joint_i: JointId, joint_j: JointId, section: SectionId) -> Self {
        Self {
            name: name.into(),
            joint_i,
            joint_j,
            section,
            angle: 0.0,
            releases: Releases::NONE,
            offsets: EndOffsets::default(),
            auto_select: None,
            insertion: InsertionPoint::default(),
            modifiers: None,
            axes_reference: None,
            line_spring: None,
        }
    }

    /// The section's modifiers times this frame's assigned modifiers.
    pub fn effective_modifiers(&self, section: &PropertyModifiers) -> PropertyModifiers {
        match &self.modifiers {
            Some(m) => section.times(m),
            None => *section,
        }
    }

    /// Rotation about local 1 (degrees) for a member from `pi` to `pj`: the
    /// angle, plus the advanced reference's angle when there is one.
    pub fn local_angle(&self, pi: [f64; 3], pj: [f64; 3]) -> f64 {
        super::axes::effective_angle(pi, pj, self.angle, self.axes_reference.as_ref())
    }

    /// The properties that change the member's behaviour other than its
    /// section and end conditions are the same (for joining and member sets).
    pub fn same_assignments(&self, other: &Frame) -> bool {
        self.modifiers == other.modifiers
            && self.line_spring == other.line_spring
            && self.axes_reference == other.axes_reference
            && self.insertion.cardinal == other.insertion.cardinal
            && self.insertion.local == other.insertion.local
            && self.insertion.transform_stiffness == other.insertion.transform_stiffness
    }
}

impl Named for Frame {
    fn name(&self) -> &str {
        &self.name
    }
}

/// A named list of frame sections that design optimisation chooses from
/// (an "auto-select list"). Order is the user's; optimisation sorts by weight.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SectionList {
    pub name: String,
    pub sections: Vec<SectionId>,
}

impl Named for SectionList {
    fn name(&self) -> &str {
        &self.name
    }
}
