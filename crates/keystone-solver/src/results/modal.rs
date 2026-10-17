//! Modes and response spectrum results.

use serde::Serialize;

use super::static_result::StaticResult;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Mode {
    pub period: f64,
    pub frequency: f64,
    pub circular_frequency: f64,
    pub eigenvalue: f64,
    /// Participation factors Γ for [UX, UY, UZ, RX, RY, RZ].
    pub participation_factor: [f64; 6],
    /// Effective mass ratios for this mode.
    pub mass_ratio: [f64; 6],
    pub cumulative_ratio: [f64; 6],
    /// Mass-normalised mode shape (frame "forces" are those of the shape).
    pub shape: StaticResult,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModalResult {
    pub modes: Vec<Mode>,
    /// Total unrestrained mass/inertia per direction.
    pub total_mass: [f64; 6],
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpectrumModeRow {
    pub period: f64,
    /// Spectral acceleration applied in X, Y, Z for this mode, in g (scale included).
    pub acceleration: [f64; 3],
}

/// Peak response of a response spectrum case: `max` holds +R and `min` holds -R.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpectrumResult {
    pub max: StaticResult,
    pub min: StaticResult,
    pub modes: Vec<SpectrumModeRow>,
    /// What the case's code rules did (scaling, accidental torsion); `None`
    /// for a case without rules (then not written).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rules: Option<SpectrumRulesResult>,
}

/// Scaling and accidental torsion of one horizontal direction of a response
/// spectrum case.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpectrumDirection {
    /// 0 = X, 1 = Y.
    pub direction: usize,
    /// Base shear of the spectrum in this direction from its own excitation,
    /// before scaling: Vt (N).
    pub spectrum_base_shear: f64,
    /// Static base shear V the case is scaled to (N), with where it came
    /// from; `None` without scaling.
    pub static_base_shear: Option<f64>,
    /// Factor on forces (≥ 1) and on displacements.
    pub force_factor: f64,
    pub displacement_factor: f64,
    /// Name of the static torsion pattern whose effects were added.
    pub torsion: Option<String>,
}

/// The code rules applied to a response spectrum case.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpectrumRulesResult {
    pub directions: Vec<SpectrumDirection>,
    /// Calculation trace, one line per step, with clauses (SI units).
    pub trace: Vec<String>,
    /// Results of the static torsion pattern of each direction (+e), whose
    /// absolute effects were added (for section cuts). Not written.
    #[serde(skip)]
    pub torsion: Vec<(usize, StaticResult)>,
}

impl SpectrumRulesResult {
    pub fn direction(&self, d: usize) -> Option<&SpectrumDirection> {
        self.directions.iter().find(|x| x.direction == d)
    }
}
