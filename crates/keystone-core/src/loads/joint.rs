//! Joint loads and imposed joint displacements.

use crate::ids::{JointId, PatternId};
use serde::{Deserialize, Serialize};

/// Forces and moments on a joint, in global axes: [Fx, Fy, Fz, Mx, My, Mz].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointLoad {
    pub pattern: PatternId,
    pub joint: JointId,
    pub values: [f64; 6],
}

/// Imposed displacement of a restrained joint (support settlement), global axes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointDisplacement {
    pub pattern: PatternId,
    pub joint: JointId,
    pub values: [f64; 6],
}
