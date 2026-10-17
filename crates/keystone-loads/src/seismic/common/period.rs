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

/// The lateral elastic displacement of the top storey in each direction of
/// `directions` (m) under the storey weights applied horizontally (EN
/// 1998-1 4.3.3.2.2(5), d of T1 = 2·√d): a linear static analysis of a
/// copy of the model with one case per direction whose joint loads are
/// mass × g of every storey joint, in that direction; d is the
/// mass-weighted mean displacement of the top storey's joints. The model's
/// own cases and combinations are left out of that analysis. Directions not
/// asked for give 0.
pub fn gravity_as_lateral(model: &keystone_core::Model, storeys: &Storeys, directions: &[Direction]) -> Result<[f64; 2], String> {
    use keystone_core::{JointLoad, LoadCase, LoadCaseKind, LoadPattern, PatternFactor, PatternType};
    let top = storeys.storeys.last().ok_or("No storey above the base.")?;
    let mut m = model.clone();
    m.combos.retain(|_, _| false);
    for (_, c) in m.cases.iter_mut() {
        c.solve = false;
    }
    let mut cases = Vec::new();
    for &d in directions {
        let i = d.index();
        let pattern = m.patterns.insert(LoadPattern { name: m.patterns.unique_name(&format!("__d{}", d.label())), kind: PatternType::Quake, self_weight: 0.0, notional: None, action: None });
        for st in &storeys.storeys {
            for j in &st.joints {
                if j.mass[i] > 0.0 {
                    let mut v = [0.0; 6];
                    v[i] = j.mass[i] * keystone_core::GRAVITY;
                    m.joint_loads.push(JointLoad::new(pattern, j.joint, v));
                }
            }
        }
        let case = m.cases.insert(LoadCase::new(m.cases.unique_name(&format!("__d{}", d.label())), LoadCaseKind::LinearStatic { loads: vec![PatternFactor { pattern, factor: 1.0 }], use_pdelta: false }));
        cases.push((d, case));
    }
    let results = keystone_solver::analyze(&m).map_err(|e| format!("The static analysis for d (T1 = 2·√d) failed: {e}"))?;
    let mut out = [0.0; 2];
    for (d, case) in cases {
        let i = d.index();
        let Some(keystone_solver::CaseResult::Static(s)) = results.cases.get(&case) else {
            return Err("The static analysis for d (T1 = 2·√d) gave no results.".into());
        };
        let (num, den) = top.joints.iter().fold((0.0, 0.0), |(n, w), j| (n + j.mass[i] * s.displacements.get(&j.joint).map_or(0.0, |u| u[i]), w + j.mass[i]));
        if !(den > 0.0) {
            return Err("The top storey carries no mass in the direction considered.".into());
        }
        out[i] = (num / den).abs();
    }
    Ok(out)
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
