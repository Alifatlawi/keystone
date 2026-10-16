//! Fundamental periods and mode shapes from a modal case's results.

use super::storeys::{Direction, Storeys};
use keystone_core::CaseId;
use keystone_solver::AnalysisResults;
use serde::Serialize;

/// The mode of a modal case that governs a direction.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ModalPeriod {
    /// Mode number (1-based).
    pub mode: usize,
    pub period: f64,
    /// Effective mass ratio of the mode in the direction.
    pub mass_ratio: f64,
}

/// The mode with the largest effective mass in `d` (the fundamental mode of
/// that direction), or `None` when the case has no modal results.
pub fn governing_mode(results: &AnalysisResults, case: CaseId, d: Direction) -> Option<ModalPeriod> {
    let modal = results.modal(case)?;
    modal
        .modes
        .iter()
        .enumerate()
        .filter(|(_, m)| m.period.is_finite())
        .max_by(|a, b| a.1.mass_ratio[d.index()].total_cmp(&b.1.mass_ratio[d.index()]))
        .filter(|(_, m)| m.mass_ratio[d.index()] > 0.0)
        .map(|(i, m)| ModalPeriod { mode: i + 1, period: m.period, mass_ratio: m.mass_ratio[d.index()] })
}

/// Displacement of each storey in `d` in mode `mode` (1-based): the
/// mass-weighted mean of its joints, scaled so the largest magnitude is 1
/// and the top storey moves in the positive direction.
pub fn mode_shape(results: &AnalysisResults, case: CaseId, mode: usize, d: Direction, storeys: &Storeys) -> Option<Vec<f64>> {
    let m = results.modal(case)?.modes.get(mode.checked_sub(1)?)?;
    let disp = &m.shape.displacements;
    let i = d.index();
    let mut s: Vec<f64> = storeys
        .storeys
        .iter()
        .map(|st| {
            let (num, den) = st.joints.iter().fold((0.0, 0.0), |(n, w), j| {
                let u = disp.get(&j.joint).map_or(0.0, |v| v[i]);
                (n + j.mass[i] * u, w + j.mass[i])
            });
            if den > 0.0 { num / den } else { 0.0 }
        })
        .collect();
    let peak = s.iter().fold(0.0f64, |a, v| a.max(v.abs()));
    if !(peak > 0.0) {
        return None;
    }
    let sign = if s.last().copied().unwrap_or(0.0) < 0.0 { -1.0 } else { 1.0 };
    for v in &mut s {
        *v *= sign / peak;
    }
    Some(s)
}
