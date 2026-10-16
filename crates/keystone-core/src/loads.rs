//! Load patterns, applied loads, load cases and combinations.

use crate::ids::{CaseId, ComboId, FrameId, JointId, Named, PatternId, SpectrumId, TimeFunctionId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatternType {
    Dead,
    SuperDead,
    Live,
    RoofLive,
    Snow,
    Wind,
    Quake,
    Temperature,
    Other,
    /// Notional lateral load derived from a gravity pattern (AISC 360-16 C2.2b).
    Notional,
}

impl PatternType {
    pub const ALL: [PatternType; 10] = [
        Self::Dead,
        Self::SuperDead,
        Self::Live,
        Self::RoofLive,
        Self::Snow,
        Self::Wind,
        Self::Quake,
        Self::Temperature,
        Self::Other,
        Self::Notional,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dead => "Dead",
            Self::SuperDead => "Superimposed dead",
            Self::Live => "Live",
            Self::RoofLive => "Roof live",
            Self::Snow => "Snow",
            Self::Wind => "Wind",
            Self::Quake => "Seismic",
            Self::Temperature => "Temperature",
            Self::Other => "Other",
            Self::Notional => "Notional",
        }
    }
}

/// Horizontal global direction of a notional load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum NotionalDirection {
    X,
    Y,
}

impl NotionalDirection {
    pub const ALL: [NotionalDirection; 2] = [Self::X, Self::Y];

    pub fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
        }
    }

    /// Index of the global force component (0 = X, 1 = Y).
    pub fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
        }
    }
}

/// Definition of a notional load pattern (AISC 360-16 C2.2b): at analysis
/// time every joint receives a horizontal force `ratio · Yi` in `direction`,
/// where `Yi` is the gravity load the `gravity` pattern puts on that joint
/// (its joint loads plus the equivalent joint loads of its member and area
/// loads and self weight, acting in −Z). The pattern's own loads, if any, are
/// applied as well.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NotionalLoad {
    pub gravity: PatternId,
    pub direction: NotionalDirection,
    /// Ni / Yi, 0.002 by C2.2b (0.003 when the 0.001·Yi of C2.3(c) is added).
    pub ratio: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadPattern {
    pub name: String,
    pub kind: PatternType,
    /// Multiplier on member self-weight (acting in -Z). Usually 1 for the dead pattern.
    #[serde(default)]
    pub self_weight: f64,
    /// Notional loads generated at analysis time from a gravity pattern.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notional: Option<NotionalLoad>,
}

impl Named for LoadPattern {
    fn name(&self) -> &str {
        &self.name
    }
}

/// Forces and moments on a joint, in global axes: [Fx, Fy, Fz, Mx, My, Mz].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointLoad {
    pub pattern: PatternId,
    pub joint: JointId,
    pub values: [f64; 6],
}

/// Imposed displacement of a restrained joint (support settlement), global axes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointDisplacement {
    pub pattern: PatternId,
    pub joint: JointId,
    pub values: [f64; 6],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoadDirection {
    Local1,
    Local2,
    Local3,
    GlobalX,
    GlobalY,
    GlobalZ,
    /// Global -Z; a positive value acts downward.
    Gravity,
}

impl LoadDirection {
    pub const ALL: [LoadDirection; 7] = [
        Self::Gravity,
        Self::GlobalX,
        Self::GlobalY,
        Self::GlobalZ,
        Self::Local1,
        Self::Local2,
        Self::Local3,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Local1 => "Local 1",
            Self::Local2 => "Local 2",
            Self::Local3 => "Local 3",
            Self::GlobalX => "Global X",
            Self::GlobalY => "Global Y",
            Self::GlobalZ => "Global Z",
            Self::Gravity => "Gravity",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FrameLoadKind {
    /// Linearly varying load per unit length between relative distances
    /// `start` and `end` (0 = joint i, 1 = joint j).
    Distributed { direction: LoadDirection, start: f64, end: f64, value_start: f64, value_end: f64 },
    /// Concentrated force at relative distance `at`.
    Point { direction: LoadDirection, at: f64, value: f64 },
    /// Uniform temperature change along the member.
    Temperature { delta: f64 },
}

impl FrameLoadKind {
    pub fn uniform(direction: LoadDirection, value: f64) -> Self {
        Self::Distributed { direction, start: 0.0, end: 1.0, value_start: value, value_end: value }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameLoad {
    pub pattern: PatternId,
    pub frame: FrameId,
    pub kind: FrameLoadKind,
}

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
    Modal {
        modes: usize,
        #[serde(default)]
        use_pdelta: bool,
    },
    /// Response spectrum analysis using the modes of `modal_case`.
    ResponseSpectrum {
        modal_case: CaseId,
        loads: Vec<SpectrumLoad>,
        modal_combination: ModalCombination,
        directional_combination: DirectionalCombination,
        /// Modal damping ratio used by CQC (0.05 = 5%).
        damping: f64,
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
}

impl Named for LoadCase {
    fn name(&self) -> &str {
        &self.name
    }
}

impl LoadCase {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComboType {
    LinearAdd,
    Envelope,
    AbsAdd,
    Srss,
}

impl ComboType {
    pub const ALL: [ComboType; 4] = [Self::LinearAdd, Self::Envelope, Self::AbsAdd, Self::Srss];

    pub fn label(self) -> &'static str {
        match self {
            Self::LinearAdd => "Linear add",
            Self::Envelope => "Envelope",
            Self::AbsAdd => "Absolute add",
            Self::Srss => "SRSS",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ResultSource {
    Case(CaseId),
    Combo(ComboId),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ComboItem {
    pub source: ResultSource,
    pub factor: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Combination {
    pub name: String,
    pub kind: ComboType,
    pub items: Vec<ComboItem>,
}

impl Named for Combination {
    fn name(&self) -> &str {
        &self.name
    }
}
