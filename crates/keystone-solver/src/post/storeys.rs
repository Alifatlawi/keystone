//! Storey results: per storey of [`Model::storeys`] and per load case or
//! combination,
//! * storey shear [Vx, Vy], axial force and overturning moments [Mx, My] and
//!   torsion Mz: a horizontal section cut at the storey's bottom summing the
//!   part above (moments about the centroid of the cut points);
//! * storey mass and centre of mass: the mass source's joint masses
//!   ([`crate::joint_masses`]) lumped to the nearest storey level above the
//!   base, as the seismic generator lumps them;
//! * centre of rigidity of the storey's rigid diaphragm
//!   ([`crate::centres_of_rigidity`], unit-load method);
//! * storey drift: on every column line (a joint at the storey's floor above
//!   a joint at its bottom, same plan position) the difference of the
//!   horizontal displacements; maximum, minimum and mean over the lines,
//!   max/h and the torsion ratio max / ((max + min)/2), exactly as the
//!   storey drift check computes them (unamplified);
//! * storey stiffness |V| / mean drift per direction.

use super::section_cuts::{self, CutForces, CutGeometry};
use crate::analysis::DiaphragmRigidity;
use crate::results::{AnalysisResults, StaticResult};
use keystone_core::model::storeys::levels::level_tolerance;
use keystone_core::*;
use serde::Serialize;

/// Column lines of a storey: (lower, upper) joints at the same plan position,
/// the upper at `z_top`, the lower at `z_bottom` (within `tol`), in the
/// model's joint order.
pub fn column_lines(model: &Model, z_bottom: f64, z_top: f64, tol: f64) -> Vec<(JointId, JointId)> {
    let at = |z: f64| -> Vec<JointId> { model.joints.iter().filter(|(_, j)| (j.position[2] - z).abs() <= tol).map(|(id, _)| id).collect() };
    let (lower, upper) = (at(z_bottom), at(z_top));
    upper
        .iter()
        .filter_map(|&u| {
            let pu = model.joints[u].position;
            lower
                .iter()
                .find(|&&l| {
                    let pl = model.joints[l].position;
                    (pl[0] - pu[0]).abs() <= tol && (pl[1] - pu[1]).abs() <= tol
                })
                .map(|&l| (l, u))
        })
        .collect()
}

/// Drift of a storey in one direction over its column lines (unamplified).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct DriftStats {
    /// Largest |Δ| over the column lines, m.
    pub max: f64,
    pub min: f64,
    /// Mean |Δ|, m.
    pub mean: f64,
    /// max / h.
    pub ratio: f64,
    /// max / ((max + min)/2): the torsional irregularity ratio.
    pub max_over_avg: f64,
    /// Column lines compared.
    pub lines: usize,
    /// The line with the largest drift (lower, upper joint).
    pub governing: (JointId, JointId),
}

/// Drift statistics of direction `d` (0 = X, 1 = Y) on `lines`.
pub fn drift_stats(r: &StaticResult, lines: &[(JointId, JointId)], d: usize, height: f64) -> Option<DriftStats> {
    let rows: Vec<((JointId, JointId), f64)> =
        lines.iter().filter_map(|&(l, u)| Some(((l, u), r.displacements.get(&u)?[d] - r.displacements.get(&l)?[d]))).collect();
    let (gov, _) = *rows.iter().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;
    let drifts: Vec<f64> = rows.iter().map(|r| r.1.abs()).collect();
    let max = drifts.iter().copied().fold(0.0, f64::max);
    let min = drifts.iter().copied().fold(f64::INFINITY, f64::min);
    let mean = drifts.iter().sum::<f64>() / drifts.len() as f64;
    let ext = 0.5 * (max + min);
    Some(DriftStats { max, min, mean, ratio: max / height, max_over_avg: if ext > 0.0 { max / ext } else { 1.0 }, lines: rows.len(), governing: gov })
}

/// What a storey is, independent of the load case.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoreyInfo {
    pub storey: StoreyId,
    pub name: String,
    pub elevation: f64,
    pub height: f64,
    pub bottom: f64,
    /// Mass lumped to the storey in X and Y (kg).
    pub mass: [f64; 2],
    /// Centre of mass [x, y] of the X mass (m).
    pub centre_of_mass: Option<[f64; 2]>,
    pub diaphragm: Option<DiaphragmId>,
    /// Centre of rigidity [x, y] of the storey's diaphragm (m).
    pub centre_of_rigidity: Option<[f64; 2]>,
    /// Column lines used for the drift.
    pub lines: usize,
    /// Why the storey cut could not be made.
    pub cut_error: Option<String>,
}

/// One storey for one source and step ("" for a static case, "Max" or "Min").
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoreyRow {
    /// Index into [`StoreyResults::storeys`].
    pub storey: usize,
    pub source: ResultSource,
    pub step: &'static str,
    /// Storey shear [Vx, Vy] (N): the force the part above exerts below.
    pub shear: Option<[f64; 2]>,
    /// Vertical force of the part above, Fz (N).
    pub axial: Option<f64>,
    /// Overturning moments [Mx, My] about the cut centroid (N·m).
    pub overturning: Option<[f64; 2]>,
    /// Storey torsion Mz about the cut centroid (N·m).
    pub torsion: Option<f64>,
    /// Drift in X and Y.
    pub drift: [Option<DriftStats>; 2],
    /// |V| / mean drift in X and Y (N/m).
    pub stiffness: [Option<f64>; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoreyResults {
    /// Storeys from the bottom up.
    pub storeys: Vec<StoreyInfo>,
    pub rows: Vec<StoreyRow>,
    pub notes: Vec<String>,
}

impl StoreyResults {
    /// Rows of one source (and step), bottom up.
    pub fn rows_of(&self, source: ResultSource, step: &str) -> Vec<&StoreyRow> {
        self.rows.iter().filter(|r| r.source == source && r.step == step).collect()
    }
}

/// (step, result) pairs of a source: one for a static case, Max and Min for envelopes.
fn sides(results: &AnalysisResults, src: ResultSource) -> Vec<(&'static str, &StaticResult)> {
    match results.envelope(src) {
        Some((max, min)) if results.is_envelope(src) => vec![("Max", max), ("Min", min)],
        Some((r, _)) => vec![("", r)],
        None => Vec::new(),
    }
}

/// Storey results of every storey of the model for every static case and
/// combination. `rigidity` are the diaphragms' centres of rigidity (from
/// [`crate::centres_of_rigidity`] on the analysed model), when computed.
pub fn storey_results(model: &Model, results: &AnalysisResults, rigidity: Option<&[DiaphragmRigidity]>) -> StoreyResults {
    let mut notes = Vec::new();
    let storeys = model.storeys_bottom_up();
    let tol = level_tolerance(model);
    let drift_tol = model.merge_tolerance();
    let base = model.storey_base().unwrap_or(0.0);
    // Masses lumped to the nearest storey level above the base.
    let masses = crate::joint_masses(model).unwrap_or_else(|e| {
        notes.push(format!("Storey masses: {e}"));
        Vec::new()
    });
    let mut lumped = vec![([0.0f64; 2], [0.0f64; 2]); storeys.len()]; // (mass, Σ m·[x, y] of the X mass)
    let active = model.options.active_dofs;
    for (j, m) in &masses {
        let Some(joint) = model.joints.get(*j) else { continue };
        let z = joint.position[2];
        if z <= base + tol || storeys.is_empty() {
            continue;
        }
        let k = storeys
            .iter()
            .enumerate()
            .map(|(k, (_, s))| (k, (s.elevation - z).abs()))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|x| x.0)
            .unwrap_or(0);
        let mass: [f64; 2] = std::array::from_fn(|d| if active[d] && !joint.restraint[d] { m[d] } else { 0.0 });
        for d in 0..2 {
            lumped[k].0[d] += mass[d];
            lumped[k].1[d] += mass[0] * joint.position[d];
        }
    }
    let sources = section_cuts::result_sources(model, results);
    let mesh = crate::analysis_mesh(model).unwrap_or_default();
    let mut infos = Vec::new();
    let mut rows = Vec::new();
    for (k, (id, s)) in storeys.iter().enumerate() {
        let diaphragm = model.storey_diaphragm(*id).or_else(|| keystone_core::model::storeys::diaphragm_at(model, s.elevation, tol));
        let cr = diaphragm.and_then(|d| rigidity?.iter().find(|r| r.diaphragm == d)?.centre);
        let lines = column_lines(model, s.bottom(), s.elevation, drift_tol);
        let cut = SectionCut::horizontal(s.name.clone(), s.bottom());
        let geometry: Result<CutGeometry, String> = section_cuts::prepare(model, &mesh, &cut);
        let (mass, moment) = lumped[k];
        infos.push(StoreyInfo {
            storey: *id,
            name: s.name.clone(),
            elevation: s.elevation,
            height: s.height,
            bottom: s.bottom(),
            mass,
            centre_of_mass: (mass[0] > 0.0).then(|| [moment[0] / mass[0], moment[1] / mass[0]]),
            diaphragm,
            centre_of_rigidity: cr,
            lines: lines.len(),
            cut_error: geometry.as_ref().err().cloned(),
        });
        if !(s.height > 0.0) {
            notes.push(format!("{}: the height is not positive; no drift.", s.name));
        }
        for &src in &sources {
            let forces: Option<CutForces> = geometry.as_ref().ok().and_then(|g| section_cuts::cut_forces(model, results, g, src));
            for (step, r) in sides(results, src) {
                let f = forces.map(|f| if step == "Min" { f.min } else { f.max });
                let drift: [Option<DriftStats>; 2] =
                    std::array::from_fn(|d| if s.height > 0.0 { drift_stats(r, &lines, d, s.height) } else { None });
                let stiffness: [Option<f64>; 2] = std::array::from_fn(|d| {
                    let (f, dr) = (f?, drift[d]?);
                    (dr.mean > 0.0).then(|| f[d].abs() / dr.mean)
                });
                rows.push(StoreyRow {
                    storey: k,
                    source: src,
                    step,
                    shear: f.map(|f| [f[0], f[1]]),
                    axial: f.map(|f| f[2]),
                    overturning: f.map(|f| [f[3], f[4]]),
                    torsion: f.map(|f| f[5]),
                    drift,
                    stiffness,
                });
            }
        }
    }
    StoreyResults { storeys: infos, rows, notes }
}
