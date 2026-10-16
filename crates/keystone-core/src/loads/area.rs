//! Area loads.

use crate::ids::{PatternId, AreaId};
use serde::{Deserialize, Serialize};
use super::frame::LoadDirection;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AreaLoadKind {
    /// Uniform load per unit area. `Local3` acts normal to the area.
    Uniform { direction: LoadDirection, value: f64 },
    /// Uniform temperature change (membrane expansion).
    Temperature { delta: f64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AreaLoad {
    pub pattern: PatternId,
    pub area: AreaId,
    pub kind: AreaLoadKind,
}
