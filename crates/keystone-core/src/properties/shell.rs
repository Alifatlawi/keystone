//! Shell sections (shells, membranes, plates).

use crate::ids::{MaterialId, Named};
use crate::properties::material::Material;
use crate::properties::ribbed::RibbedSlab;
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
    /// Ribbed, waffle or hollow-block slab: the rib geometry under a topping
    /// of `thickness` (orthotropic stiffness and the true self-weight; see
    /// [`crate::properties::ribbed`]). `None` (a solid section) is not
    /// written to files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ribs: Option<RibbedSlab>,
}

fn one() -> f64 {
    1.0
}

/// Stiffness, mass and weight modifiers of one area (SAP2000's area
/// stiffness modifiers): membrane f11, f22, f12, bending m11, m22, m12,
/// transverse shear v13, v23, mass and weight. They multiply the shell
/// section's own membrane and bending modifiers. A constitutive term that
/// couples components i and j is scaled by √(mᵢ·mⱼ), so a factor on f11 alone
/// scales the f11 stiffness and keeps the matrix symmetric and (for positive
/// factors) positive definite.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShellModifiers {
    pub f11: f64,
    pub f22: f64,
    pub f12: f64,
    pub m11: f64,
    pub m22: f64,
    pub m12: f64,
    pub v13: f64,
    pub v23: f64,
    pub mass: f64,
    pub weight: f64,
}

impl Default for ShellModifiers {
    fn default() -> Self {
        Self::ONE
    }
}

impl ShellModifiers {
    pub const ONE: Self =
        Self { f11: 1.0, f22: 1.0, f12: 1.0, m11: 1.0, m22: 1.0, m12: 1.0, v13: 1.0, v23: 1.0, mass: 1.0, weight: 1.0 };
    pub const LABELS: [&'static str; 10] = ["f11", "f22", "f12", "m11", "m22", "m12", "v13", "v23", "Mass", "Weight"];

    pub fn to_array(&self) -> [f64; 10] {
        [self.f11, self.f22, self.f12, self.m11, self.m22, self.m12, self.v13, self.v23, self.mass, self.weight]
    }

    pub fn from_array(v: [f64; 10]) -> Self {
        Self { f11: v[0], f22: v[1], f12: v[2], m11: v[3], m22: v[4], m12: v[5], v13: v[6], v23: v[7], mass: v[8], weight: v[9] }
    }

    pub fn is_one(&self) -> bool {
        *self == Self::ONE
    }

    /// Every factor finite and not negative.
    pub fn validate(&self) -> Result<(), String> {
        for (v, l) in self.to_array().iter().zip(Self::LABELS) {
            if !(v.is_finite() && *v >= 0.0) {
                return Err(format!("modifier {l} must be zero or positive"));
            }
        }
        Ok(())
    }
}

impl Named for ShellSection {
    fn name(&self) -> &str {
        &self.name
    }
}

impl ShellSection {
    pub fn new(name: impl Into<String>, material: MaterialId, kind: ShellKind, thickness: f64) -> Self {
        Self { name: name.into(), material, kind, thickness, membrane_modifier: 1.0, bending_modifier: 1.0, ribs: None }
    }

    /// A ribbed, waffle or hollow-block section: topping `topping` on `ribs`.
    pub fn ribbed(name: impl Into<String>, material: MaterialId, kind: ShellKind, topping: f64, ribs: RibbedSlab) -> Self {
        Self { ribs: Some(ribs), ..Self::new(name, material, kind, topping) }
    }

    /// Self-weight per unit area (N/m²): unit weight × thickness, or for a
    /// ribbed section the concrete of topping and ribs plus any blocks.
    pub fn weight_per_area(&self, material: &Material) -> f64 {
        match &self.ribs {
            Some(r) => r.weight_per_area(self.thickness, material.unit_weight),
            None => material.unit_weight * self.thickness,
        }
    }

    /// Mass per unit area (kg/m²), as [`Self::weight_per_area`].
    pub fn mass_per_area(&self, material: &Material) -> f64 {
        match &self.ribs {
            Some(r) => r.mass_per_area(self.thickness, material.unit_mass),
            None => material.unit_mass * self.thickness,
        }
    }

    /// Overall depth: the thickness, or topping plus ribs.
    pub fn depth(&self) -> f64 {
        self.ribs.as_ref().map_or(self.thickness, |r| r.depth(self.thickness))
    }

    /// A short name of the section's type for tables and the properties panel.
    pub fn type_label(&self) -> &'static str {
        self.ribs.as_ref().map_or("Solid", |r| r.kind.short())
    }
}
