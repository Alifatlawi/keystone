//! Load cases: linear static, modal, response spectrum and time history.

use crate::ids::{CaseId, Named, PatternId, SpectrumId, TimeFunctionId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PatternFactor {
    pub pattern: PatternId,
    pub factor: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LoadCaseKind {
    LinearStatic {
        loads: Vec<PatternFactor>,
        /// Use the stiffness from the P-Delta analysis instead of the unstressed stiffness.
        #[serde(default)]
        use_pdelta: bool,
    },
    /// Eigenmodes. Without a `target` exactly `modes` modes are found; with
    /// one, modes are found until the cumulative effective modal mass reaches
    /// the target, `modes` being the maximum.
    Modal {
        modes: usize,
        #[serde(default)]
        use_pdelta: bool,
        /// Number of modes from a mass participation target (left out of the
        /// file when unset, so earlier files and results are unchanged).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<MassTarget>,
    },
    /// Response spectrum analysis using the modes of `modal_case`.
    ResponseSpectrum {
        modal_case: CaseId,
        loads: Vec<SpectrumLoad>,
        modal_combination: ModalCombination,
        directional_combination: DirectionalCombination,
        /// Modal damping ratio used by CQC (0.05 = 5%).
        damping: f64,
        /// Code rules applied to the results: scaling to the static base
        /// shear and accidental torsion (left out of the file when off, so
        /// earlier files and their results are unchanged).
        #[serde(default, skip_serializing_if = "SpectrumRules::is_off")]
        rules: SpectrumRules,
    },
    /// Linear time history analysis. The structure starts at rest; the
    /// response is computed at `steps` equal steps of `dt` after t = 0.
    LinearTimeHistory {
        method: TimeHistoryMethod,
        loads: Vec<TimeHistoryLoad>,
        steps: usize,
        dt: f64,
    },
}

/// Stop criterion of a modal case: find modes until the sum of the effective
/// modal masses reaches `ratio` of the total (unrestrained) mass in every
/// checked direction: EN 1998-1 4.3.3.3.1(3) asks for 90 % in each relevant
/// direction, ASCE 7-22 12.9.1.1 for 100 % (with a residual mode) or, as the
/// alternative, 90 % in each orthogonal horizontal direction.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MassTarget {
    /// Required cumulative mass ratio (0.9 = 90 %).
    pub ratio: f64,
    /// Directions checked: X, Y, Z (Z is usually off: many local vertical
    /// modes hold little mass each).
    pub directions: [bool; 3],
}

impl Default for MassTarget {
    fn default() -> Self {
        Self { ratio: 0.9, directions: [true, true, false] }
    }
}

impl MassTarget {
    /// Number of the leading modes needed to reach the target, from the
    /// cumulative ratios [UX, UY, UZ, …] of each mode; `None` when the modes
    /// given do not reach it in every checked direction.
    pub fn modes_needed(&self, cumulative: &[[f64; 6]]) -> Option<usize> {
        let mut needed = 0;
        for d in (0..3).filter(|&d| self.directions[d]) {
            let k = cumulative.iter().position(|c| c[d] >= self.ratio - 1e-9)?;
            needed = needed.max(k + 1);
        }
        Some(needed.max(1).min(cumulative.len()))
    }
}

/// Solution method of a linear time history case.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum TimeHistoryMethod {
    /// Superposition of the modes of `modal_case`, each integrated exactly for
    /// loads that vary linearly within a step, with the same damping ratio in
    /// every mode.
    ModalSuperposition { modal_case: CaseId, damping: f64 },
    /// Step-by-step integration of the full system (Newmark γ, β with the
    /// Hilber-Hughes-Taylor α; α = 0 is plain Newmark).
    DirectIntegration { damping: RayleighDamping, gamma: f64, beta: f64, alpha: f64 },
}

impl TimeHistoryMethod {
    /// Constant average acceleration (trapezoidal rule): unconditionally stable,
    /// no numerical damping.
    pub fn average_acceleration(damping: RayleighDamping) -> Self {
        Self::DirectIntegration { damping, gamma: 0.5, beta: 0.25, alpha: 0.0 }
    }

    /// HHT-α with the usual γ = (1 - 2α)/2 and β = (1 - α)²/4, for -1/3 ≤ α ≤ 0.
    pub fn hht(damping: RayleighDamping, alpha: f64) -> Self {
        Self::DirectIntegration { damping, gamma: 0.5 - alpha, beta: 0.25 * (1.0 - alpha).powi(2), alpha }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::ModalSuperposition { .. } => "Modal superposition",
            Self::DirectIntegration { .. } => "Direct integration",
        }
    }
}

/// Rayleigh damping C = a0·M + a1·K.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct RayleighDamping {
    pub mass_coeff: f64,
    pub stiffness_coeff: f64,
}

impl RayleighDamping {
    /// Coefficients giving the damping ratio `zeta` at the two periods (seconds).
    pub fn from_periods(t1: f64, t2: f64, zeta: f64) -> Self {
        let w1 = 2.0 * std::f64::consts::PI / t1;
        let w2 = 2.0 * std::f64::consts::PI / t2;
        Self { mass_coeff: 2.0 * zeta * w1 * w2 / (w1 + w2), stiffness_coeff: 2.0 * zeta / (w1 + w2) }
    }

    /// Damping ratio at circular frequency `omega`.
    pub fn ratio_at(&self, omega: f64) -> f64 {
        if omega > 0.0 { self.mass_coeff / (2.0 * omega) + self.stiffness_coeff * omega / 2.0 } else { 0.0 }
    }
}

/// What a time history load applies.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum TimeHistorySource {
    /// Ground acceleration in a global direction (0 = X, 1 = Y, 2 = Z) equal to
    /// f(t) · scale · g. Results are relative to the ground.
    GroundAcceleration { direction: usize },
    /// The loads of a pattern multiplied by f(t) · scale.
    Pattern(PatternId),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TimeHistoryLoad {
    pub source: TimeHistorySource,
    pub function: TimeFunctionId,
    pub scale: f64,
}

/// Ground acceleration in a global direction (0 = X, 1 = Y, 2 = Z):
/// a(T) = Sa(T) · g · scale.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpectrumLoad {
    pub direction: usize,
    pub function: SpectrumId,
    pub scale: f64,
}

/// Code rules on the results of a response spectrum case.
///
/// * Scaling (ASCE 7-22 12.9.1.4): where the spectrum base shear Vt of a
///   horizontal direction is less than the static (equivalent lateral force)
///   base shear V, the forces of that direction are multiplied by V/Vt; the
///   displacements follow [`DisplacementScaling`]. EN 1998-1 has no such rule.
/// * Accidental torsion (ASCE 7-22 12.9.1.5 with 12.8.4.2, EN 1998-1
///   4.3.3.3.3): the effects of the static storey moments Mt = e·Fi of the
///   seismic load definition (its torsion patterns, Fi of the static
///   distribution) are added with either sign to each direction's results.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SpectrumRules {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scaling: Option<BaseShearScaling>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub torsion: bool,
}

impl SpectrumRules {
    pub fn is_off(&self) -> bool {
        self.scaling.is_none() && !self.torsion
    }

    /// What the codes of a project require: ASCE 7-22 scales to 100 % of V
    /// and adds accidental torsion; EN 1998-1 asks for accidental torsion
    /// only (no scaling rule in 4.3.3.3).
    pub fn for_code(us: bool) -> Self {
        Self { scaling: us.then(BaseShearScaling::default), torsion: true }
    }
}

/// Scaling of a response spectrum case to the static base shear, per
/// horizontal direction (only ever up: a factor below 1 is not applied).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BaseShearScaling {
    /// Static base shear V of X and Y (N); `None` takes V of the seismic
    /// load definition of the model (as last generated).
    #[serde(skip_serializing_if = "is_none_pair")]
    pub base_shear: [Option<f64>; 2],
    /// Fraction of V the spectrum base shear must reach: 1.0 (100 %) in
    /// ASCE 7-22 12.9.1.4.1; other codes ask for other values.
    pub ratio: f64,
    pub displacements: DisplacementScaling,
}

fn is_none_pair(v: &[Option<f64>; 2]) -> bool {
    v.iter().all(Option::is_none)
}

impl Default for BaseShearScaling {
    fn default() -> Self {
        Self { base_shear: [None, None], ratio: 1.0, displacements: DisplacementScaling::CodeMinimum }
    }
}

/// How the displacements of a scaled response spectrum case are scaled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DisplacementScaling {
    /// ASCE 7-22 12.9.1.4.2: only where Cs of the static base shear is set by
    /// the minimum of Eq. 12.8-7 and Vt < Cs·W, by Cs·W/Vt; otherwise the
    /// displacements are not scaled.
    #[default]
    CodeMinimum,
    /// Not scaled.
    Unscaled,
    /// By the same factor as the forces.
    AsForces,
}

impl DisplacementScaling {
    pub const ALL: [DisplacementScaling; 3] = [Self::CodeMinimum, Self::Unscaled, Self::AsForces];

    pub fn label(self) -> &'static str {
        match self {
            Self::CodeMinimum => "Only where the minimum Cs governs (12.9.1.4.2)",
            Self::Unscaled => "Not scaled",
            Self::AsForces => "As the forces",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModalCombination {
    Cqc,
    Srss,
    Abs,
}

impl ModalCombination {
    pub const ALL: [ModalCombination; 3] = [Self::Cqc, Self::Srss, Self::Abs];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cqc => "CQC",
            Self::Srss => "SRSS",
            Self::Abs => "Absolute sum",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DirectionalCombination {
    Srss,
    Abs,
    /// 100% of one direction plus 30% of the others, worst case.
    Percent30,
}

impl DirectionalCombination {
    pub const ALL: [DirectionalCombination; 3] = [Self::Srss, Self::Abs, Self::Percent30];

    pub fn label(self) -> &'static str {
        match self {
            Self::Srss => "SRSS",
            Self::Abs => "Absolute sum",
            Self::Percent30 => "100% + 30%",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadCase {
    pub name: String,
    pub kind: LoadCaseKind,
    /// Free text shown in the case list and the report.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Analyse this case (RFEM "To solve"). A case that is off is still
    /// analysed when a combination or an analysed case needs its results
    /// ([`crate::Model::cases_to_analyse`]). On by default and left out of
    /// the file while on.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub solve: bool,
}

fn default_true() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

impl Named for LoadCase {
    fn name(&self) -> &str {
        &self.name
    }
}

impl LoadCase {
    /// A case with no description that is analysed.
    pub fn new(name: impl Into<String>, kind: LoadCaseKind) -> Self {
        Self { name: name.into(), kind, description: String::new(), solve: true }
    }

    /// A modal case with a fixed number of modes.
    pub fn modal(name: impl Into<String>, modes: usize) -> Self {
        Self::new(name, LoadCaseKind::Modal { modes, use_pdelta: false, target: None })
    }

    pub fn is_static(&self) -> bool {
        matches!(self.kind, LoadCaseKind::LinearStatic { .. })
    }

    /// Cases whose results can enter load combinations (static, response
    /// spectrum and time history envelopes).
    pub fn is_combinable(&self) -> bool {
        match self.kind {
            LoadCaseKind::Modal { .. } => false,
            LoadCaseKind::LinearStatic { .. } | LoadCaseKind::ResponseSpectrum { .. } | LoadCaseKind::LinearTimeHistory { .. } => true,
        }
    }

    pub fn uses_pdelta(&self) -> bool {
        match self.kind {
            LoadCaseKind::LinearStatic { use_pdelta, .. } | LoadCaseKind::Modal { use_pdelta, .. } => use_pdelta,
            LoadCaseKind::ResponseSpectrum { .. } | LoadCaseKind::LinearTimeHistory { .. } => false,
        }
    }

    pub fn type_label(&self) -> &'static str {
        match self.kind {
            LoadCaseKind::LinearStatic { .. } => "Linear static",
            LoadCaseKind::Modal { .. } => "Modal",
            LoadCaseKind::ResponseSpectrum { .. } => "Response spectrum",
            LoadCaseKind::LinearTimeHistory { .. } => "Linear time history",
        }
    }

    /// The modal case whose modes this case uses, if any.
    pub fn modal_dependency(&self) -> Option<CaseId> {
        match self.kind {
            LoadCaseKind::ResponseSpectrum { modal_case, .. } => Some(modal_case),
            LoadCaseKind::LinearTimeHistory { method: TimeHistoryMethod::ModalSuperposition { modal_case, .. }, .. } => {
                Some(modal_case)
            }
            _ => None,
        }
    }
}
