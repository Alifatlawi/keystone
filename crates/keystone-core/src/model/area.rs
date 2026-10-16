//! Area objects (3- or 4-joint shells, membranes and plates).

use crate::ids::*;
use serde::{Deserialize, Serialize};

/// A 3- or 4-joint area element. Joints are listed around the perimeter; the
/// local 3 axis follows the right-hand rule (counter-clockwise seen from +3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub name: String,
    pub joints: Vec<JointId>,
    pub section: ShellSectionId,
}

impl Named for Area {
    fn name(&self) -> &str {
        &self.name
    }
}
