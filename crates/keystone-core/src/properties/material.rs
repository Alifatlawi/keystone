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
    /// Specified compressive strength (concrete), Pa: the cylinder strength
    /// (ACI f'c, EN fck).
    #[serde(default)]
    pub fc: f64,
    /// The code grade this material was taken from (the material library),
    /// with the code data that go beyond the elastic constants. `None` for a
    /// user-defined material; files without it read as `None` and are
    /// written without it, so older models are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grade: Option<MaterialGrade>,
}

/// Code data of a material grade from a standard (see `keystone-library`'s
/// material library and `data/materials/`). Strengths in Pa, strains as
/// ratios. Only the values the grade's standard defines are set; the
/// properties used by the analysis (E, ν, α, weights) and the main strengths
/// (fy, fu, fc) stay on [`Material`] itself, so grade data never change an
/// analysis by themselves.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MaterialGrade {
    /// Identifier of the library entry (for example `en1992-c30-37`), used to
    /// show which values were changed from the library's; empty when the
    /// grade data were entered by the user.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub library_id: String,
    /// Standard and edition that define the grade, e.g. "EN 1992-1-1:2004".
    pub standard: String,
    /// Grade or strength class as the standard names it, e.g. "C30/37", "S355", "Grade 60".
    pub grade: String,
    /// Where in the standard the values come from (table, clause).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// Concrete: characteristic cube strength (EN fck,cube; ECP fcu), Pa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fc_cube: Option<f64>,
    /// Concrete: mean axial tensile strength fctm, Pa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fctm: Option<f64>,
    /// Concrete: ultimate compressive strain used for design (EN εcu2, ACI 0.003).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eps_cu: Option<f64>,
    /// Reinforcement: ductility class (EN 1992-1-1 Annex C: A, B, C).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ductility_class: String,
    /// Reinforcement: minimum ratio of tensile strength to yield strength k = (ft/fy)k.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub k: Option<f64>,
    /// Reinforcement: characteristic strain at maximum force εuk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eps_uk: Option<f64>,
    /// Steel: upper limit of the yield strength where the standard sets one
    /// (ASTM A992, A706), Pa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fy_max: Option<f64>,
    /// Structural steel: nominal yield and tensile strength by element
    /// thickness, thinnest range first. Empty when the grade has one value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thickness: Vec<ThicknessRange>,
    /// Where the thickness ranges come from (EN 1993-1-1 Table 3.1 or the product standard).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub thickness_source: String,
}

/// Nominal strengths of a steel grade for element thicknesses up to `t_max`
/// (and above the previous range's `t_max`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ThicknessRange {
    /// Largest nominal thickness of the range, m.
    pub t_max: f64,
    /// Yield strength, Pa.
    pub fy: f64,
    /// Tensile strength, Pa.
    pub fu: f64,
}

impl MaterialGrade {
    /// The range of `thickness` (m): the first range whose `t_max` is not
    /// below it (1 µm tolerance). `None` without ranges, or when the
    /// thickness is above the last range (outside the table).
    pub fn range_for_thickness(&self, thickness: f64) -> Option<ThicknessRange> {
        self.thickness.iter().copied().find(|r| thickness <= r.t_max + 1.0e-6)
    }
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
            grade: None,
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
            grade: None,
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
            grade: None,
        }
    }

    /// Nominal yield and tensile strength of an element of the given
    /// thickness (m), from the grade's thickness ranges; `None` without
    /// ranges or above the last one (then [`Material::fy`] and
    /// [`Material::fu`] apply, with a warning where it matters).
    pub fn strengths_for_thickness(&self, thickness: f64) -> Option<(f64, f64)> {
        let r = self.grade.as_ref()?.range_for_thickness(thickness)?;
        Some((r.fy, r.fu))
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
