//! Area objects (shells, membranes, plates), their sections and loads, and rigid diaphragms.

use crate::ids::{AreaId, JointId, MaterialId, Named, PatternId, ShellSectionId};
use crate::loads::LoadDirection;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShellKind {
    /// Membrane and plate bending.
    Shell,
    /// In-plane (membrane) behaviour only, e.g. a wall in a plane model.
    Membrane,
    /// Out-of-plane (plate bending) behaviour only, e.g. a slab without in-plane stiffness.
    Plate,
}

impl ShellKind {
    pub const ALL: [ShellKind; 3] = [Self::Shell, Self::Membrane, Self::Plate];

    pub fn label(self) -> &'static str {
        match self {
            Self::Shell => "Shell",
            Self::Membrane => "Membrane",
            Self::Plate => "Plate",
        }
    }

    pub fn membrane(self) -> bool {
        matches!(self, Self::Shell | Self::Membrane)
    }

    pub fn plate(self) -> bool {
        matches!(self, Self::Shell | Self::Plate)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShellSection {
    pub name: String,
    pub material: MaterialId,
    pub kind: ShellKind,
    pub thickness: f64,
    /// Stiffness multipliers for membrane and bending behaviour (cracking, etc.).
    #[serde(default = "one")]
    pub membrane_modifier: f64,
    #[serde(default = "one")]
    pub bending_modifier: f64,
}

fn one() -> f64 {
    1.0
}

impl Named for ShellSection {
    fn name(&self) -> &str {
        &self.name
    }
}

impl ShellSection {
    pub fn new(name: impl Into<String>, material: MaterialId, kind: ShellKind, thickness: f64) -> Self {
        Self { name: name.into(), material, kind, thickness, membrane_modifier: 1.0, bending_modifier: 1.0 }
    }
}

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

/// A rigid in-plane (XY) diaphragm. Joints opt in through `Joint::diaphragm`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Diaphragm {
    pub name: String,
}

impl Named for Diaphragm {
    fn name(&self) -> &str {
        &self.name
    }
}
