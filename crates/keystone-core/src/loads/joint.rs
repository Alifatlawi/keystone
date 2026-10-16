//! Joint loads and imposed joint displacements.

use crate::ids::{JointId, PatternId};
use super::load_area::GeneratedBy;
use serde::{Deserialize, Serialize};

/// Forces and moments on a joint, in global axes: [Fx, Fy, Fz, Mx, My, Mz].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointLoad {
    pub pattern: PatternId,
    pub joint: JointId,
    pub values: [f64; 6],
    /// Set on loads a generator wrote (floor load areas: the load of an
    /// edge without a frame); regenerating replaces them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated: Option<GeneratedBy>,
}

impl JointLoad {
    pub fn new(pattern: PatternId, joint: JointId, values: [f64; 6]) -> Self {
        Self { pattern, joint, values, generated: None }
    }
}

/// Imposed displacement of a restrained joint (support settlement), global axes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointDisplacement {
    pub pattern: PatternId,
    pub joint: JointId,
    pub values: [f64; 6],
}
