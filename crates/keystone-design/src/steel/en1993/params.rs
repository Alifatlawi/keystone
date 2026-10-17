//! EN 1993-1-1 design input: partial factors and other Nationally Determined
//! Parameters (NDPs), buckling lengths and section-process data.
//!
//! Every NDP is an explicit field whose default is the value recommended in
//! the Eurocode NOTEs; a National Annex may set different values.

use keystone_core::FrameId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Lateral-torsional buckling method for rolled I/H sections (EN 1993-1-1 6.3.2).
/// The choice is left to the National Annex; sections that the rolled-section
/// method does not cover (hollow, channel and solid sections) always use the
/// general case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LtbMethod {
    /// General case, 6.3.2.2 (buckling curves of Table 6.4). Applies to every
    /// section; LTB is ignored for λ̄LT ≤ λ̄LT,0 (6.3.2.2(4)).
    #[default]
    General,
    /// Rolled sections or equivalent welded sections, 6.3.2.3 (Table 6.5 curves,
    /// plateau λLT,0 and factor β, with the moment-distribution modification f).
    RolledSections,
}

impl LtbMethod {
    pub fn label(self) -> &'static str {
        match self {
            Self::General => "6.3.2.2 general case",
            Self::RolledSections => "6.3.2.3 rolled sections",
        }
    }
}

/// Manufacturing process of hollow sections, which selects the flexural
/// buckling curve (Table 6.2: hot-finished → a, or a0 for S460; cold-formed → c).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HollowSectionProcess {
    HotFinished,
    /// Default because it is the conservative choice when the process is unknown.
    #[default]
    ColdFormed,
}

/// Per-member EN 1993-1-1 design parameters.
///
/// Axis naming follows Eurocode 3: y-y is the major axis (Keystone local 3,
/// moment M3, I33) and z-z the minor axis (local 2, M2, I22). Unbraced lengths
/// are fractions of the member's joint-to-joint length, as for the AISC checks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ec3Params {
    /// NDP γM0, resistance of cross-sections (6.1(1)); recommended 1.00.
    pub gamma_m0: f64,
    /// NDP γM1, resistance of members to instability (6.1(1)); recommended 1.00.
    pub gamma_m1: f64,
    /// NDP γM2, resistance of cross-sections in tension to fracture (6.1(1)); recommended 1.25.
    pub gamma_m2: f64,
    /// NDP: which lateral-torsional buckling method to use (6.3.2.2 or 6.3.2.3).
    pub ltb_method: LtbMethod,
    /// NDP λLT,0 of 6.3.2.3; recommended (maximum) 0.4. Also used as the
    /// 6.3.2.2(4) limit below which lateral-torsional buckling is ignored in
    /// the general case.
    pub lambda_lt_0: f64,
    /// NDP β for 6.3.2.3; recommended (minimum) 0.75.
    pub beta_lt: f64,
    /// NDP: apply the moment-distribution modification f of 6.3.2.3(2) (recommended form).
    pub ltb_f_modification: bool,
    /// Shear-area factor η (EN 1993-1-5 5.1(2), an NDP there with 1.2 recommended up to
    /// S460). EN 1993-1-1 6.2.6(3) permits η = 1.0 conservatively, which is the default.
    pub shear_eta: f64,
    /// Hollow-section manufacturing process (flexural buckling curve selection).
    pub hollow_process: HollowSectionProcess,
    /// Buckling length factor for flexural buckling about y-y (local 3).
    pub k33: f64,
    /// Buckling length factor for flexural buckling about z-z (local 2).
    pub k22: f64,
    /// Buckling length factor applied to the lateral-torsional bracing length for
    /// LTB (Mcr) and for torsional / torsional-flexural buckling (Ncr,T).
    pub kz: f64,
    /// Unbraced length for y-y buckling, as a fraction of the member length.
    pub unbraced_length_ratio_major: f64,
    /// Unbraced length for z-z buckling, as a fraction of the member length.
    pub unbraced_length_ratio_minor: f64,
    /// Distance between lateral-torsional restraints, as a fraction of the
    /// member length. The member is split into equal segments of this length
    /// (the last one may be shorter); C1, kc and CmLT are evaluated per segment.
    /// Zero means continuously restrained (no LTB, Table B.1 interaction).
    pub unbraced_length_ratio_ltb: f64,
    /// Equivalent uniform moment factor C1 for Mcr; `None` derives it from the
    /// moment diagram of each segment.
    pub c1: Option<f64>,
    /// Equivalent uniform moment factors [Cmy, Cmz, CmLT] of Table B.3 for
    /// the interaction (6.61), (6.62); `None` derives them from the moment
    /// diagrams. Envelope designs set them to the largest factors of the
    /// combinations (see `common::envelope`). Not written when `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cm: Option<[f64; 3]>,
    /// Net over gross area, Anet/A, for the ultimate resistance of the net section (6.2.3).
    /// For angles connected through one leg it should include the reduction of
    /// EN 1993-1-8 3.10.3 (6.2.3(5)).
    pub net_area_ratio: f64,
    /// Single angles: web member of a truss connected by two or more bolts or
    /// welded, checked in compression with the effective slenderness of Annex
    /// BB.1.2 (eccentricities neglected). Off: principal axes with the analysis
    /// moments. Not written while off.
    #[serde(skip_serializing_if = "is_false")]
    pub angle_web_member: bool,
    /// Double angles: centre-to-centre spacing of the interconnections (m),
    /// checked against 15·imin of 6.4.4; 0 = not given (the double angle is
    /// taken as one integral member). Not written while 0.
    #[serde(skip_serializing_if = "is_zero")]
    pub connector_spacing: f64,
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Default for Ec3Params {
    fn default() -> Self {
        Self {
            gamma_m0: 1.00,
            gamma_m1: 1.00,
            gamma_m2: 1.25,
            ltb_method: LtbMethod::General,
            lambda_lt_0: 0.4,
            beta_lt: 0.75,
            ltb_f_modification: true,
            shear_eta: 1.0,
            hollow_process: HollowSectionProcess::ColdFormed,
            k33: 1.0,
            k22: 1.0,
            kz: 1.0,
            unbraced_length_ratio_major: 1.0,
            unbraced_length_ratio_minor: 1.0,
            unbraced_length_ratio_ltb: 1.0,
            c1: None,
            cm: None,
            net_area_ratio: 1.0,
            angle_web_member: false,
            connector_spacing: 0.0,
        }
    }
}

impl Ec3Params {
    pub fn validate(&self) -> Result<(), String> {
        let positive = |v: f64, what: &str| {
            if v > 0.0 && v.is_finite() {
                Ok(())
            } else {
                Err(format!("{what} must be positive"))
            }
        };
        let nonneg = |v: f64, what: &str| {
            if v >= 0.0 && v.is_finite() {
                Ok(())
            } else {
                Err(format!("{what} must be zero or positive"))
            }
        };
        positive(self.gamma_m0, "γM0")?;
        positive(self.gamma_m1, "γM1")?;
        positive(self.gamma_m2, "γM2")?;
        nonneg(self.lambda_lt_0, "λLT,0")?;
        positive(self.beta_lt, "β")?;
        if !(self.beta_lt <= 1.0) {
            return Err("β must not exceed 1.0".into());
        }
        positive(self.shear_eta, "η")?;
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
        if let Some(c1) = self.c1 {
            positive(c1, "C1")?;
        }
        if let Some(cm) = self.cm {
            for c in cm {
                positive(c, "Cm")?;
            }
        }
        if !(self.net_area_ratio > 0.0 && self.net_area_ratio <= 1.0) {
            return Err("net area ratio Anet/A must be in (0, 1]".into());
        }
        nonneg(self.connector_spacing, "connector spacing")?;
        Ok(())
    }
}

/// The nationally determined parameters among [`Ec3Params`]: the part of the
/// parameters an NDP set (`data/codes/en1993-1-1/<edition>/<annex>.toml`)
/// provides. Defaults are the recommended values, as in [`Ec3Params`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ec3Ndp {
    pub gamma_m0: f64,
    pub gamma_m1: f64,
    pub gamma_m2: f64,
    pub ltb_method: LtbMethod,
    pub lambda_lt_0: f64,
    pub beta_lt: f64,
    pub ltb_f_modification: bool,
}

impl Default for Ec3Ndp {
    fn default() -> Self {
        Self::of(&Ec3Params::default())
    }
}

impl Ec3Ndp {
    /// The NDPs of a parameter set.
    pub fn of(p: &Ec3Params) -> Self {
        Self {
            gamma_m0: p.gamma_m0,
            gamma_m1: p.gamma_m1,
            gamma_m2: p.gamma_m2,
            ltb_method: p.ltb_method,
            lambda_lt_0: p.lambda_lt_0,
            beta_lt: p.beta_lt,
            ltb_f_modification: p.ltb_f_modification,
        }
    }

    /// Writes the NDPs into a parameter set (member data is kept).
    pub fn apply_to(&self, p: &mut Ec3Params) {
        p.gamma_m0 = self.gamma_m0;
        p.gamma_m1 = self.gamma_m1;
        p.gamma_m2 = self.gamma_m2;
        p.ltb_method = self.ltb_method;
        p.lambda_lt_0 = self.lambda_lt_0;
        p.beta_lt = self.beta_lt;
        p.ltb_f_modification = self.ltb_f_modification;
    }
}

/// Model-wide EN 1993-1-1 defaults plus per-frame overrides.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ec3DesignSettings {
    pub defaults: Ec3Params,
    pub overrides: BTreeMap<FrameId, Ec3Params>,
}

impl Ec3DesignSettings {
    pub fn params_for(&self, frame: FrameId) -> &Ec3Params {
        self.overrides.get(&frame).unwrap_or(&self.defaults)
    }
}
