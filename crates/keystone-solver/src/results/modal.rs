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
}
