//! Shell sections (shells, membranes, plates).

use crate::ids::{MaterialId, Named};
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
