//! Design input: method, effective length factors and unbraced lengths.

use keystone_core::FrameId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Strength design basis (AISC 360-16 B3.1 / B3.2).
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
    /// Effective net area over gross area, Ae/Ag, for tensile rupture (D2-2).
    pub net_area_ratio: f64,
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
        if let Some(cb) = self.cb {
            if !(cb > 0.0 && cb.is_finite()) {
                return Err("Cb must be positive".into());
            }
        }
        if !(self.net_area_ratio > 0.0 && self.net_area_ratio <= 1.0) {
            return Err("net area ratio Ae/Ag must be in (0, 1]".into());
        }
        Ok(())
    }
}

/// Steel design code used by [`crate::check_steel_model`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DesignCode {
    /// ANSI/AISC 360-16 (the original and default code).
    #[default]
    Aisc360_16,
    /// EN 1993-1-1 (Eurocode 3) with the NDPs of [`crate::ec3::Ec3Params`].
    En1993_1_1,
}

impl DesignCode {
    pub const ALL: [DesignCode; 2] = [Self::Aisc360_16, Self::En1993_1_1];

    pub fn label(self) -> &'static str {
        match self {
            Self::Aisc360_16 => "AISC 360-16",
            Self::En1993_1_1 => "EN 1993-1-1",
        }
    }
}

/// Model-wide defaults plus per-frame overrides. `defaults` / `overrides` are
/// the AISC 360-16 parameters; `code` selects the design code and `ec3` holds
/// the EN 1993-1-1 parameters. The later fields default when absent, so
/// settings saved before they existed still load (as AISC 360-16).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SteelDesignSettings {
    pub defaults: SteelDesignParams,
    pub overrides: BTreeMap<FrameId, SteelDesignParams>,
    pub code: DesignCode,
    pub ec3: crate::ec3::Ec3DesignSettings,
}

impl SteelDesignSettings {
    pub fn params_for(&self, frame: FrameId) -> &SteelDesignParams {
        self.overrides.get(&frame).unwrap_or(&self.defaults)
    }
}
