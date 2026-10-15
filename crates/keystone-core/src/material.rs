use crate::ids::Named;
use serde::{Deserialize, Serialize};

/// Standard gravity, m/s².
pub const GRAVITY: f64 = 9.806_65;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaterialKind {
    Steel,
    Concrete,
    Aluminum,
    Rebar,
    Other,
}

impl MaterialKind {
    pub const ALL: [MaterialKind; 5] =
        [Self::Steel, Self::Concrete, Self::Aluminum, Self::Rebar, Self::Other];

    pub fn label(self) -> &'static str {
        match self {
            Self::Steel => "Steel",
            Self::Concrete => "Concrete",
            Self::Aluminum => "Aluminum",
            Self::Rebar => "Rebar",
            Self::Other => "Other",
        }
    }
}

/// Isotropic linear-elastic material. All values in SI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub name: String,
    pub kind: MaterialKind,
    /// Modulus of elasticity, Pa.
    pub e: f64,
    /// Poisson's ratio.
    pub nu: f64,
    /// Coefficient of thermal expansion, 1/°C.
    pub alpha: f64,
    /// Weight per unit volume, N/m³ (used for self-weight loads).
    pub unit_weight: f64,
    /// Mass per unit volume, kg/m³ (used for dynamic analysis).
    pub unit_mass: f64,
    /// Yield stress (steel), Pa. Zero when not applicable.
    #[serde(default)]
    pub fy: f64,
    /// Ultimate tensile stress (steel), Pa.
    #[serde(default)]
    pub fu: f64,
    /// Specified compressive strength (concrete), Pa.
    #[serde(default)]
    pub fc: f64,
}

impl Named for Material {
    fn name(&self) -> &str {
        &self.name
    }
}

impl Material {
    pub fn shear_modulus(&self) -> f64 {
        self.e / (2.0 * (1.0 + self.nu))
    }

    /// Structural steel with typical elastic constants.
    pub fn steel(name: impl Into<String>, fy: f64, fu: f64) -> Self {
        let unit_mass = 7_850.0;
        Self {
            name: name.into(),
            kind: MaterialKind::Steel,
            e: 200.0e9,
            nu: 0.3,
            alpha: 1.17e-5,
            unit_weight: unit_mass * GRAVITY,
            unit_mass,
            fy,
            fu,
            fc: 0.0,
        }
    }

    /// Normal-weight concrete; E from the common 4700·√f'c (MPa) relation.
    pub fn concrete(name: impl Into<String>, fc: f64) -> Self {
        let unit_mass = 2_400.0;
        let e = 4_700.0 * (fc / 1.0e6).sqrt() * 1.0e6;
        Self {
            name: name.into(),
            kind: MaterialKind::Concrete,
            e,
            nu: 0.2,
            alpha: 1.0e-5,
            unit_weight: unit_mass * GRAVITY,
            unit_mass,
            fy: 0.0,
            fu: 0.0,
            fc,
        }
    }

    pub fn aluminum(name: impl Into<String>) -> Self {
        let unit_mass = 2_700.0;
        Self {
            name: name.into(),
            kind: MaterialKind::Aluminum,
            e: 69.0e9,
            nu: 0.33,
            alpha: 2.36e-5,
            unit_weight: unit_mass * GRAVITY,
            unit_mass,
            fy: 240.0e6,
            fu: 260.0e6,
            fc: 0.0,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if !(self.e > 0.0) {
            return Err(format!("material '{}': modulus of elasticity must be positive", self.name));
        }
        if !(self.nu > -1.0 && self.nu < 0.5) {
            return Err(format!("material '{}': Poisson's ratio must be in (-1, 0.5)", self.name));
        }
        if self.unit_weight < 0.0 || self.unit_mass < 0.0 {
            return Err(format!("material '{}': weight and mass must not be negative", self.name));
        }
        Ok(())
    }
}
