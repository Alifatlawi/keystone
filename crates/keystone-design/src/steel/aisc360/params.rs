//! Design input: method, effective length factors and unbraced lengths.

use serde::{Deserialize, Serialize};

/// Strength design basis (AISC 360 B3.1 / B3.2, the same in 360-16 and 360-22).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DesignMethod {
    /// Load and resistance factor design: available strength = φ·Rn.
    #[default]
    Lrfd,
    /// Allowable strength design: available strength = Rn / Ω.
    Asd,
}

impl DesignMethod {
    pub const ALL: [DesignMethod; 2] = [Self::Lrfd, Self::Asd];

    pub fn label(self) -> &'static str {
        match self {
            Self::Lrfd => "LRFD",
            Self::Asd => "ASD",
        }
    }

    /// Available strength from a nominal strength and its resistance / safety factors.
    pub fn available(self, nominal: f64, phi: f64, omega: f64) -> f64 {
        match self {
            Self::Lrfd => phi * nominal,
            Self::Asd => nominal / omega,
        }
    }
}

/// How a single angle in axial compression is evaluated (AISC 360-16 E5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AngleCompression {
    /// E5(a): individual member or web member of a planar truss, loaded at
    /// its ends through one leg (effective slenderness E5-1 / E5-2).
    #[default]
    PlanarTruss,
    /// E5(b): web member of a box or space truss (E5-3 / E5-4).
    SpaceTruss,
    /// E3 / E4 about the principal axes with the effective lengths of the
    /// member; end eccentricities must be in the analysis moments (E5(c)).
    Principal,
}

impl AngleCompression {
    pub const ALL: [AngleCompression; 3] = [Self::PlanarTruss, Self::SpaceTruss, Self::Principal];

    pub fn label(self) -> &'static str {
        match self {
            Self::PlanarTruss => "E5(a) planar truss / single member",
            Self::SpaceTruss => "E5(b) box or space truss",
            Self::Principal => "Principal axes (E3, E4)",
        }
    }
}

/// The leg of a single angle through which it is connected (E5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AngleLeg {
    /// The leg along local axis 2 (the section's "depth" leg).
    #[default]
    Vertical,
    /// The leg along local axis 3 (the section's "width" leg).
    Horizontal,
}

impl AngleLeg {
    pub const ALL: [AngleLeg; 2] = [Self::Vertical, Self::Horizontal];

    pub fn label(self) -> &'static str {
        match self {
            Self::Vertical => "Leg along axis 2",
            Self::Horizontal => "Leg along axis 3",
        }
    }
}

/// Per-member steel design parameters.
///
/// "Major" and "minor" refer to the section's local axes: *major* is buckling
/// or bending about local axis 3 (uses I33), *minor* about local axis 2 (uses
/// I22). Unbraced lengths are fractions of the member's joint-to-joint length.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SteelDesignParams {
    pub method: DesignMethod,
    /// Effective length factor for flexural buckling about local 3.
    pub k33: f64,
    /// Effective length factor for flexural buckling about local 2.
    pub k22: f64,
    /// Effective length factor for torsional buckling (applied to the LTB unbraced length).
    pub kz: f64,
    /// Unbraced length for buckling about local 3, as a fraction of the member length.
    pub unbraced_length_ratio_major: f64,
    /// Unbraced length for buckling about local 2, as a fraction of the member length.
    pub unbraced_length_ratio_minor: f64,
    /// Distance between lateral-torsional bracing points, as a fraction of the
    /// member length. The member is split into equal segments of this length
    /// (the last one may be shorter); Cb and Lb are evaluated per segment.
    pub unbraced_length_ratio_ltb: f64,
    /// Lateral-torsional buckling modification factor; `None` computes it from
    /// the moment diagram of each segment (AISC 360-16 F1-1).
    pub cb: Option<f64>,
    /// Net area over gross area, An/Ag, for tensile rupture (D2-2). Files
    /// written before the shear lag factor existed stored Ae/Ag here, which
    /// is the same thing with U = 1.
    pub net_area_ratio: f64,
    /// Shear lag factor U of D3 (Table D3.1), Ae = U·An.
    pub shear_lag_factor: f64,
    /// Single angles in compression: E5 effective slenderness or principal axes.
    pub angle_compression: AngleCompression,
    /// Single angles: the connected leg (E5).
    pub angle_connected_leg: AngleLeg,
    /// AISC 360-22 E4(d): offset ya (m) from the shear centre, along local 2,
    /// of lateral bracing that restrains minor-axis buckling of a doubly
    /// symmetric I-member (e.g. girts on one flange: d/2). 0 = bracing at the
    /// shear centre. Not used by AISC 360-16. Not written when 0.
    #[serde(skip_serializing_if = "is_zero")]
    pub bracing_offset_minor: f64,
    /// AISC 360-22 E4(e): offset xa (m) from the shear centre, along local 3,
    /// of lateral bracing that restrains major-axis buckling. Not written when 0.
    #[serde(skip_serializing_if = "is_zero")]
    pub bracing_offset_major: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Default for SteelDesignParams {
    fn default() -> Self {
        Self {
            method: DesignMethod::Lrfd,
            k33: 1.0,
            k22: 1.0,
            kz: 1.0,
            unbraced_length_ratio_major: 1.0,
            unbraced_length_ratio_minor: 1.0,
            unbraced_length_ratio_ltb: 1.0,
            cb: None,
            net_area_ratio: 1.0,
            shear_lag_factor: 1.0,
            angle_compression: AngleCompression::PlanarTruss,
            angle_connected_leg: AngleLeg::Vertical,
            bracing_offset_minor: 0.0,
            bracing_offset_major: 0.0,
        }
    }
}

impl SteelDesignParams {
    pub fn validate(&self) -> Result<(), String> {
        let nonneg = |v: f64, what: &str| {
            if v >= 0.0 && v.is_finite() {
                Ok(())
            } else {
                Err(format!("{what} must be zero or positive"))
            }
        };
        nonneg(self.k33, "k33")?;
        nonneg(self.k22, "k22")?;
        nonneg(self.kz, "kz")?;
        nonneg(
            self.unbraced_length_ratio_major,
            "major unbraced length ratio",
        )?;
        nonneg(
            self.unbraced_length_ratio_minor,
            "minor unbraced length ratio",
        )?;
        nonneg(self.unbraced_length_ratio_ltb, "LTB unbraced length ratio")?;
        nonneg(self.bracing_offset_minor, "bracing offset ya")?;
        nonneg(self.bracing_offset_major, "bracing offset xa")?;
        if let Some(cb) = self.cb {
            if !(cb > 0.0 && cb.is_finite()) {
                return Err("Cb must be positive".into());
            }
        }
        if !(self.net_area_ratio > 0.0 && self.net_area_ratio <= 1.0) {
            return Err("net area ratio An/Ag must be in (0, 1]".into());
        }
        if !(self.shear_lag_factor > 0.0 && self.shear_lag_factor <= 1.0) {
            return Err("shear lag factor U must be in (0, 1]".into());
        }
        Ok(())
    }
}
