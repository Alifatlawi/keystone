//! Irregularity indicators from the analysis of the generated cases (the
//! starter of the code-trigger flags, roadmap W5).
//!
//! These are indicators, not code checks: they read the displacements of the
//! generated lateral cases and report
//! * the torsional ratio δmax/δavg of the storey drifts at the two ends of
//!   each floor (perpendicular to the forces), the torsional irregularity
//!   ratio TIR of ASCE 7-22 12.3.2.1.1 (Eq. 12.3-2) behind the Type 1
//!   horizontal irregularity of Table 12.3-1 (the amplification Ax of
//!   12.8.4.3 uses displacements instead, see [`amplification`]);
//! * the storey stiffness Vx/Δx and its ratio to the storey above and to the
//!   mean of the three storeys above, the quantity behind the soft-storey
//!   types 1a/1b of Table 12.3-2 (EN 1998-1 4.2.3.3 asks in words for
//!   stiffness without abrupt changes).
//!
//! Each floor's displacements are fitted by a plane u = a + b·x + c·y (exact
//! for a rigid diaphragm), and drifts are differences of the fitted planes of
//! consecutive storeys (the base does not move). The torsion thresholds
//! quoted are those of ASCE 7-22 (read from the standard on ASCE Amplify):
//! 7-22 replaced types 1a/1b by one Type 1 (TIR > 1.2, or more than 75 % of
//! a storey's lateral strength on one side of the centre of mass) with
//! requirements graded at TIR > 1.2, 1.4 and 1.6 (Table 12.3-1a). The
//! soft-storey limits are those of Table 12.3-2 (70 %/80 %, extreme 60 %/70 %).

use super::storeys::{Direction, Storey};
use crate::seismic::SeismicOutcome;
use crate::seismic::generate::case_slots;
use keystone_core::seismic::{SeismicCode, SeismicLoads};
use keystone_core::{CaseId, JointId, Model};
use keystone_solver::{AnalysisResults, CaseResult};
use serde::Serialize;
use std::collections::BTreeMap;

/// One storey and direction.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoreyIndicator {
    pub storey: String,
    pub direction: Direction,
    /// Storey drift at the centre of mass without torsion, Δ (m, elastic).
    pub drift: f64,
    /// Δ / storey height.
    pub drift_ratio: f64,
    /// Largest δmax/δavg of the end drifts over the generated cases.
    pub torsion_ratio: Option<f64>,
    /// Vx / Δ (N/m).
    pub stiffness: Option<f64>,
    /// Stiffness over that of the storey above.
    pub stiffness_to_above: Option<f64>,
    /// Stiffness over the mean of the three storeys above.
    pub stiffness_to_three_above: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Indicators {
    pub rows: Vec<StoreyIndicator>,
    /// Flags and remarks, each labelled as an indicator.
    pub notes: Vec<String>,
}

/// Least-squares plane u = a + b·x + c·y through (x, y, u); a constant when
/// the points are (nearly) on a line.
fn fit_plane(points: &[(f64, f64, f64)]) -> (f64, f64, f64, bool) {
    let n = points.len() as f64;
    if points.is_empty() {
        return (0.0, 0.0, 0.0, false);
    }
    let mx = points.iter().map(|p| p.0).sum::<f64>() / n;
    let my = points.iter().map(|p| p.1).sum::<f64>() / n;
    let mu = points.iter().map(|p| p.2).sum::<f64>() / n;
    let (mut sxx, mut syy, mut sxy, mut sxu, mut syu) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for &(x, y, u) in points {
        let (dx, dy, du) = (x - mx, y - my, u - mu);
        sxx += dx * dx;
        syy += dy * dy;
        sxy += dx * dy;
        sxu += dx * du;
        syu += dy * du;
    }
    let det = sxx * syy - sxy * sxy;
    let scale = (sxx + syy).max(1e-30);
    if det <= 1e-9 * scale * scale {
        return (mu, 0.0, 0.0, false);
    }
    let b = (sxu * syy - syu * sxy) / det;
    let c = (syu * sxx - sxu * sxy) / det;
    (mu - b * mx - c * my, b, c, true)
}

fn plane_of(st: &Storey, disp: &BTreeMap<JointId, [f64; 6]>, i: usize) -> (f64, f64, f64, bool) {
    let pts: Vec<(f64, f64, f64)> =
        st.joints.iter().filter_map(|j| disp.get(&j.joint).map(|u| (j.position[0], j.position[1], u[i]))).collect();
    fit_plane(&pts)
}

fn eval(p: (f64, f64, f64, bool), x: f64, y: f64) -> f64 {
    p.0 + p.1 * x + p.2 * y
}

/// The generated cases of a direction (by name), with their eccentricity sign.
fn cases_of(model: &Model, def: &SeismicLoads, d: Direction) -> Vec<(CaseId, i8)> {
    case_slots(def, &[d])
        .into_iter()
        .filter_map(|slot| def.cases.iter().copied().find(|&c| model.cases.get(c).is_some_and(|x| x.name == slot.name)).map(|c| (c, slot.sign)))
        .collect()
}

/// The amplification of accidental torsion of ASCE 7-22 12.8.4.3,
/// Ax = (δmax/(1.2·δavg))² within 1…3 (12.8-15), per storey (bottom-up)
/// and direction [X, Y], from the displacements of the generated cases of
/// `def` (which must have been generated with Ax = 1): at each level the
/// displacements of the plane fitted to the floor are taken at the two ends
/// of the floor perpendicular to the forces, through the centre of mass,
/// and the larger ratio of the ±e cases governs. Directions without cases
/// get 1. `Err` explains what is missing.
pub fn amplification(model: &Model, def: &SeismicLoads, storeys: &[Storey], results: &AnalysisResults) -> Result<Vec<[f64; 2]>, String> {
    let mut out = vec![[1.0, 1.0]; storeys.len()];
    let mut any = false;
    for d in Direction::ALL {
        let i = d.index();
        let cases: Vec<(CaseId, i8)> = cases_of(model, def, d).into_iter().filter(|c| c.1 != 0).collect();
        if cases.is_empty() {
            continue;
        }
        let mut disps = Vec::new();
        for &(c, _) in &cases {
            match results.cases.get(&c) {
                Some(CaseResult::Static(s)) => disps.push(&s.displacements),
                _ => return Err("Run the analysis of the generated cases (with Ax = 1) to find Ax.".into()),
            }
        }
        any = true;
        for (k, st) in storeys.iter().enumerate() {
            let cm = st.centre_of_mass[i];
            let pc = d.perpendicular();
            let lo = st.joints.iter().map(|j| j.position[pc]).fold(f64::INFINITY, f64::min);
            let hi = st.joints.iter().map(|j| j.position[pc]).fold(f64::NEG_INFINITY, f64::max);
            if hi - lo <= 1e-9 {
                continue;
            }
            let at = |c: f64| if pc == 1 { (cm[0], c) } else { (c, cm[1]) };
            let mut worst: f64 = 0.0;
            for u in &disps {
                let p = plane_of(st, u, i);
                if !p.3 {
                    continue;
                }
                let (x1, y1) = at(lo);
                let (x2, y2) = at(hi);
                let (d1, d2) = (eval(p, x1, y1).abs(), eval(p, x2, y2).abs());
                let avg = 0.5 * (d1 + d2);
                if avg > 0.0 {
                    worst = worst.max(d1.max(d2) / avg);
                }
            }
            out[k][i] = ax_of_ratio(worst);
        }
    }
    if !any {
        return Err("Generate the seismic loads with accidental torsion and load cases, then run the analysis, to find Ax.".into());
    }
    Ok(out)
}

/// Ax = (ratio/1.2)² bounded to 1…3 (12.8-15), ratio = δmax/δavg.
pub fn ax_of_ratio(ratio: f64) -> f64 {
    (ratio / 1.2).powi(2).clamp(1.0, 3.0)
}

/// Indicators of the generated cases. `Err` explains what is missing
/// (generated cases, analysis results).
pub fn indicators(model: &Model, outcome: &SeismicOutcome, results: &AnalysisResults) -> Result<Indicators, String> {
    let def = model.seismic.as_ref().ok_or("No seismic loads are generated.")?;
    let asce = matches!(def.code, SeismicCode::Asce7_22(_));
    let mut out = Indicators::default();
    for r in &outcome.directions {
        let d = r.direction;
        let i = d.index();
        let cases = cases_of(model, def, d);
        if cases.is_empty() {
            return Err("Generate the seismic loads with load cases and run the analysis to see the indicators.".into());
        }
        let mut disps = Vec::new();
        for &(c, sign) in &cases {
            match results.cases.get(&c) {
                Some(CaseResult::Static(s)) => disps.push((&s.displacements, sign)),
                _ => return Err("Run the analysis to see the irregularity indicators of the generated cases.".into()),
            }
        }
        let storeys = &outcome.storeys.storeys;
        let mut previous: Vec<Option<(f64, f64, f64, bool)>> = vec![None; disps.len()];
        let mut stiffness: Vec<Option<f64>> = Vec::new();
        for (k, st) in storeys.iter().enumerate() {
            let planes: Vec<(f64, f64, f64, bool)> = disps.iter().map(|(u, _)| plane_of(st, u, i)).collect();
            let cm = st.centre_of_mass[i];
            // Drift at the centre of mass: the mean over the cases (±e cancels torsion).
            let drift = planes
                .iter()
                .zip(&previous)
                .map(|(p, q)| eval(*p, cm[0], cm[1]) - q.map_or(0.0, |q| eval(q, cm[0], cm[1])))
                .sum::<f64>()
                / planes.len() as f64;
            let below = if k == 0 { 0.0 } else { storeys[k - 1].height };
            let h = st.height - below;
            // Ends of the floor perpendicular to the forces, through the centre of mass.
            let pc = d.perpendicular();
            let lo = st.joints.iter().map(|j| j.position[pc]).fold(f64::INFINITY, f64::min);
            let hi = st.joints.iter().map(|j| j.position[pc]).fold(f64::NEG_INFINITY, f64::max);
            let at = |c: f64| if pc == 1 { (cm[0], c) } else { (c, cm[1]) };
            let torsion_ratio = if planes.iter().all(|p| p.3) && hi - lo > 1e-9 {
                let mut worst: Option<f64> = None;
                for (p, q) in planes.iter().zip(&previous) {
                    let end = |c: f64| {
                        let (x, y) = at(c);
                        (eval(*p, x, y) - q.map_or(0.0, |q| eval(q, x, y))).abs()
                    };
                    let (d1, d2) = (end(lo), end(hi));
                    let avg = 0.5 * (d1 + d2);
                    if avg > 0.0 {
                        let ratio = d1.max(d2) / avg;
                        worst = Some(worst.map_or(ratio, |w: f64| w.max(ratio)));
                    }
                }
                worst
            } else {
                None
            };
            let shear = r.forces.get(k).map_or(0.0, |f| f.shear);
            let kx = if drift.abs() > 0.0 { Some(shear / drift.abs()) } else { None };
            stiffness.push(kx);
            out.rows.push(StoreyIndicator {
                storey: st.name.clone(),
                direction: d,
                drift: drift.abs(),
                drift_ratio: if h > 0.0 { drift.abs() / h } else { 0.0 },
                torsion_ratio,
                stiffness: kx,
                stiffness_to_above: None,
                stiffness_to_three_above: None,
            });
            for (q, p) in previous.iter_mut().zip(planes) {
                *q = Some(p);
            }
        }
        // Stiffness ratios to the storeys above.
        let first = out.rows.len() - storeys.len();
        for k in 0..storeys.len() {
            let Some(kx) = stiffness[k] else { continue };
            let row = &mut out.rows[first + k];
            if let Some(Some(above)) = stiffness.get(k + 1) {
                row.stiffness_to_above = Some(kx / above);
            }
            if k + 3 < storeys.len() {
                let three: Vec<f64> = stiffness[k + 1..=k + 3].iter().flatten().copied().collect();
                if three.len() == 3 {
                    row.stiffness_to_three_above = Some(kx / (three.iter().sum::<f64>() / 3.0));
                }
            }
        }
        // Notes.
        for row in &out.rows[first..] {
            let dl = d.label();
            if let Some(t) = row.torsion_ratio {
                if asce && t > 1.2 {
                    let graded = if t > 1.6 {
                        "; TIR > 1.6 also restricts accidental torsion by mass offset in modal analysis (12.9.1.5)"
                    } else if t > 1.4 {
                        "; TIR > 1.4 also brings accidental torsion into design in SDC B (12.8.4.2.1) and the redundancy and height-limit rules of SDC D–F (12.3.4.2, 12.2.5.4)"
                    } else {
                        ""
                    };
                    out.notes.push(format!(
                        "Indicator: storey {} in {dl}: TIR = Δmax/Δavg = {t:.2} > 1.2 suggests a Type 1 torsional irregularity (ASCE 7-22 Table 12.3-1, Eq. 12.3-2): in SDC C–F accidental torsion is included in design and amplified by Ax (12.8.4.2.1, 12.8.4.3), and in SDC D–F 100 % + 30 % is required (12.5.4){graded}.",
                        row.storey
                    ));
                }
            }
            let soft = |r: Option<f64>, lim: f64| r.is_some_and(|r| r < lim);
            if soft(row.stiffness_to_above, 0.6) || soft(row.stiffness_to_three_above, 0.7) {
                out.notes.push(format!("Indicator: storey {} in {dl}: stiffness below 60 % of the storey above or 70 % of the three above suggests an extreme soft storey (ASCE 7-22 Table 12.3-2, type 1b).", row.storey));
            } else if soft(row.stiffness_to_above, 0.7) || soft(row.stiffness_to_three_above, 0.8) {
                out.notes.push(format!("Indicator: storey {} in {dl}: stiffness below 70 % of the storey above or 80 % of the three above suggests a soft storey (ASCE 7-22 Table 12.3-2, type 1a; EN 1998-1 4.2.3.3 regularity in elevation).", row.storey));
            }
        }
    }
    if out.notes.is_empty() {
        out.notes.push("No torsional or soft-storey indicator was raised.".into());
    }
    out.notes.push(
        "These are indicators from the generated lateral cases, not code checks: confirm irregularities, redundancy and the applicable procedure by the code's own rules.".into(),
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plane_fit_recovers_rigid_motion() {
        let pts: Vec<(f64, f64, f64)> =
            [(0.0, 0.0), (6.0, 0.0), (0.0, 5.0), (6.0, 5.0), (3.0, 2.5)].iter().map(|&(x, y)| (x, y, 0.01 - 0.002 * y + 0.001 * x)).collect();
        let p = fit_plane(&pts);
        assert!(p.3);
        assert!((p.0 - 0.01).abs() < 1e-12 && (p.1 - 0.001).abs() < 1e-12 && (p.2 + 0.002).abs() < 1e-12);
        // Collinear points: a constant.
        let line = [(0.0, 0.0, 1.0), (1.0, 0.0, 3.0)];
        let p = fit_plane(&line);
        assert!(!p.3 && (p.0 - 2.0).abs() < 1e-12);
    }
}
