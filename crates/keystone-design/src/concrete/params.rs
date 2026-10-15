//! Design input for reinforced-concrete frame members (ACI 318-19).

use keystone_core::FrameId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Ultimate concrete compressive strain, ACI 318-19 22.2.2.1.
pub const EPS_CU: f64 = 0.003;
/// Modulus of elasticity of nonprestressed reinforcement, ACI 318-19 20.2.2.2, Pa.
pub const ES: f64 = 200.0e9;
/// Strength reduction factor for shear and torsion, ACI 318-19 Table 21.2.1.
pub const PHI_SHEAR: f64 = 0.75;
/// Strength reduction factor for tension-controlled sections, Table 21.2.2.
pub const PHI_TENSION: f64 = 0.90;

/// How the member is designed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ConcreteMemberType {
    /// Vertical members are columns, all others beams.
    #[default]
    Auto,
    Beam,
    Column,
}

impl ConcreteMemberType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Beam => "Beam",
            Self::Column => "Column",
        }
    }
}

/// Transverse reinforcement of a column; selects the φ factors of
/// ACI 318-19 Table 21.2.2 and the axial limit of 22.4.2.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Confinement {
    #[default]
    Tied,
    Spiral,
}

impl Confinement {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tied => "Tied",
            Self::Spiral => "Spiral",
        }
    }

    /// φ for compression-controlled sections.
    pub fn phi_compression(self) -> f64 {
        match self {
            Self::Tied => 0.65,
            Self::Spiral => 0.75,
        }
    }

    /// Fraction of Po available as the maximum nominal axial strength (22.4.2.1).
    pub fn pn_max_factor(self) -> f64 {
        match self {
            Self::Tied => 0.80,
            Self::Spiral => 0.85,
        }
    }
}

/// Column reinforcement layout. Bar positions are fixed by the layout and
/// the cover; the bar size comes from the longitudinal bar diameter (check)
/// or from the required steel ratio (design).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColumnLayout {
    /// Rectangular section: number of bars along each face parallel to local 3
    /// (the two faces normal to local 2, i.e. across the width) and along each
    /// face parallel to local 2 (across the depth). Corner bars are counted on
    /// both faces, so the total is 2·n3 + 2·n2 − 4.
    Rectangular {
        bars_along_3: usize,
        bars_along_2: usize,
    },
    /// Circular section: bars equally spaced on one circle.
    Circular { bars: usize },
}

/// Column reinforcement mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ColumnMode {
    /// Find the smallest longitudinal steel ratio between 1 % and 8 % of the
    /// gross area that satisfies every combination (the layout is scaled).
    #[default]
    Design,
    /// Check the given layout with bars of the longitudinal bar diameter.
    Check,
}

/// Per-member reinforced-concrete design parameters. Lengths in m, stresses in Pa.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConcreteDesignParams {
    pub member_type: ConcreteMemberType,
    /// Distance from the top face (local +2) to the centre of the top bars.
    pub cover_top: f64,
    /// Distance from the bottom face (local −2) to the centre of the bottom bars.
    pub cover_bottom: f64,
    /// Distance from the side faces to the centre of the longitudinal bars;
    /// used on every face of a column.
    pub cover_side: f64,
    /// Longitudinal bar diameter (column check mode, torsion geometry).
    pub bar_diameter: f64,
    /// Stirrup / tie diameter (torsion geometry).
    pub stirrup_diameter: f64,
    /// Yield strength of the longitudinal reinforcement.
    pub fy: f64,
    /// Yield strength of the transverse reinforcement.
    pub fyt: f64,
    /// Lightweight-concrete modification factor λ (1.0 for normal weight).
    pub lambda: f64,
    /// Apply ACI 318-19 9.6.1.3: the beam minimum need not exceed 4/3 of
    /// the steel required by analysis.
    pub four_thirds_rule: bool,
    /// Largest total tension steel ratio As/(b·d) accepted for a beam before
    /// the section is reported as too small (a practical limit, not a code clause).
    pub beam_rho_max: f64,
    pub column_layout: Option<ColumnLayout>,
    pub column_mode: ColumnMode,
    pub confinement: Confinement,
    /// Effective length factors for buckling about local 3 and local 2.
    pub k33: f64,
    pub k22: f64,
    /// Unsupported lengths as fractions of the member length.
    pub unsupported_ratio_33: f64,
    pub unsupported_ratio_22: f64,
    /// The member belongs to a storey that is not braced against sidesway.
    pub sway: bool,
    /// Sustained-load ratio βdns for EI of non-sway columns (6.6.4.4.4).
    pub beta_dns: f64,
}

impl Default for ConcreteDesignParams {
    fn default() -> Self {
        Self {
            member_type: ConcreteMemberType::Auto,
            cover_top: 0.06,
            cover_bottom: 0.06,
            cover_side: 0.06,
            bar_diameter: 0.020,
            stirrup_diameter: 0.010,
            fy: 420.0e6,
            fyt: 420.0e6,
            lambda: 1.0,
            four_thirds_rule: true,
            beam_rho_max: 0.04,
            column_layout: None,
            column_mode: ColumnMode::Design,
            confinement: Confinement::Tied,
            k33: 1.0,
            k22: 1.0,
            unsupported_ratio_33: 1.0,
            unsupported_ratio_22: 1.0,
            sway: false,
            beta_dns: 0.6,
        }
    }
}

impl ConcreteDesignParams {
    pub fn validate(&self) -> Result<(), String> {
        let positive = |v: f64, what: &str| {
            if v > 0.0 && v.is_finite() {
                Ok(())
            } else {
                Err(format!("{what} must be positive"))
            }
        };
        positive(self.cover_top, "top cover")?;
        positive(self.cover_bottom, "bottom cover")?;
        positive(self.cover_side, "side cover")?;
        positive(self.bar_diameter, "bar diameter")?;
        positive(self.stirrup_diameter, "stirrup diameter")?;
        positive(self.fy, "fy")?;
        positive(self.fyt, "fyt")?;
        positive(self.k33, "k33")?;
        positive(self.k22, "k22")?;
        positive(self.unsupported_ratio_33, "unsupported length ratio (33)")?;
        positive(self.unsupported_ratio_22, "unsupported length ratio (22)")?;
        positive(self.beam_rho_max, "maximum beam steel ratio")?;
        if !(self.lambda > 0.0 && self.lambda <= 1.0) {
            return Err("λ must be in (0, 1]".into());
        }
        if !(self.beta_dns >= 0.0 && self.beta_dns.is_finite()) {
            return Err("βdns must be zero or positive".into());
        }
        if self.fy / ES > EPS_CU {
            // fy > 600 MPa: the pure-compression point would no longer
            // reach yield at εcu; such grades are outside 20.2.2.4 anyway.
            return Err("fy above 600 MPa is not supported".into());
        }
        match self.column_layout {
            Some(ColumnLayout::Rectangular {
                bars_along_3,
                bars_along_2,
            }) if bars_along_3 < 2 || bars_along_2 < 2 => {
                return Err("a rectangular layout needs at least 2 bars per face".into());
            }
            Some(ColumnLayout::Circular { bars }) if bars < 4 => {
                return Err("a circular layout needs at least 4 bars".into());
            }
            _ => {}
        }
        Ok(())
    }
}

/// Model-wide defaults plus per-frame overrides.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ConcreteDesignSettings {
    pub defaults: ConcreteDesignParams,
    pub overrides: BTreeMap<FrameId, ConcreteDesignParams>,
}

impl ConcreteDesignSettings {
    pub fn params_for(&self, frame: FrameId) -> &ConcreteDesignParams {
        self.overrides.get(&frame).unwrap_or(&self.defaults)
    }
}

/// Material constants used by the design equations (SI).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ConcreteMaterial {
    /// Specified compressive strength f'c, Pa.
    pub fc: f64,
    /// Concrete modulus Ec (from the model material), Pa.
    pub ec: f64,
    pub fy: f64,
    pub fyt: f64,
    pub lambda: f64,
    /// Stress-block depth factor β1.
    pub beta1: f64,
}

impl ConcreteMaterial {
    pub fn new(fc: f64, ec: f64, fy: f64, fyt: f64, lambda: f64) -> Self {
        Self {
            fc,
            ec,
            fy,
            fyt,
            lambda,
            beta1: beta1(fc),
        }
    }

    /// Yield strain of the longitudinal steel, εty = fy/Es.
    pub fn eps_ty(&self) -> f64 {
        self.fy / ES
    }

    /// √f'c in MPa, capped at 8.3 MPa for shear and torsion (22.5.3.1, 22.7.2.1).
    pub fn sqrt_fc_mpa_shear(&self) -> f64 {
        (self.fc / 1.0e6).sqrt().min(8.3)
    }

    /// Transverse yield strength limited to 420 MPa for shear and torsion (20.2.2.4).
    pub fn fyt_shear(&self) -> f64 {
        self.fyt.min(420.0e6)
    }
}

/// Stress-block depth factor β1 (ACI 318-19 22.2.2.4.3): 0.85 up to
/// 28 MPa, reduced by 0.05 per 7 MPa above that, not below 0.65.
pub fn beta1(fc: f64) -> f64 {
    let mpa = fc / 1.0e6;
    (0.85 - 0.05 * (mpa - 28.0) / 7.0).clamp(0.65, 0.85)
}

/// Strength reduction factor from the net tensile strain εt (ACI 318-19
/// Table 21.2.2): compression-controlled up to εty, tension-controlled from
/// εty + 0.003, linear in between.
pub fn phi_from_strain(eps_t: f64, eps_ty: f64, confinement: Confinement) -> f64 {
    let phi_c = confinement.phi_compression();
    if eps_t <= eps_ty {
        phi_c
    } else if eps_t >= eps_ty + 0.003 {
        PHI_TENSION
    } else {
        phi_c + (PHI_TENSION - phi_c) * (eps_t - eps_ty) / 0.003
    }
}
