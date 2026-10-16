//! Frame objects: end releases, end offsets, and section lists for design.

use crate::ids::*;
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
