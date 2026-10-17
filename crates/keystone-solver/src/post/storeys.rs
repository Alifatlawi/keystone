//! Storey results: per storey of [`Model::storeys`] and per load case or
//! combination,
//! * storey shear [Vx, Vy], axial force and overturning moments [Mx, My] and
//!   torsion Mz: a horizontal section cut at the storey's bottom summing the
//!   part above (moments about the centroid of the cut points);
//! * storey mass and centre of mass: the mass source's joint masses
//!   ([`crate::joint_masses`]) lumped to the nearest storey level above the
//!   base, as the seismic generator lumps them;
//! * centre of rigidity of the storey's rigid diaphragm, or with its floor
//!   made rigid for the calculation when it has none
//!   ([`crate::storey_centres_of_rigidity`], unit-load method);
//! * displacement of the storey's centre of mass and the drift there
//!   ([`FloorPoint`]): with a rigid diaphragm the floor's rigid-body motion at
//!   the centre of mass (exact: a least-squares rigid fit of its joints'
//!   translations, so restrained rotations do not matter); without one the
//!   mean of the X (Y) displacements of the joints at its level weighted by
//!   their X (Y) mass (equal weights without mass). The drift at the centre
//!   of mass is the top value minus the floor below read at the vertical
//!   projection of the upper centre of mass (ASCE 7 12.8.6's permitted
//!   projection). Response spectrum cases are evaluated mode by mode and
//!   combined by the case's rules, combinations by theirs (drifts are not
//!   differences of envelopes); time history cases have none;
//! * storey drift: on every column line (a joint at the storey's floor above
//!   a joint at its bottom, same plan position) the difference of the
//!   horizontal displacements; maximum, minimum and mean over the lines,
//!   max/h and the torsion ratio max / ((max + min)/2), exactly as the
//!   storey drift check computes them (unamplified);
//! * storey stiffness |V| / mean drift per direction, or |V| / drift at the
//!   centre of mass ([`Model::storey_stiffness`]).

use super::section_cuts::{self, CutForces, CutGeometry};
use crate::analysis::{RigidityBasis, StoreyRigidity};
use std::collections::BTreeMap;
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
    /// Centre of rigidity [x, y] of the storey (m).
    pub centre_of_rigidity: Option<[f64; 2]>,
    /// How the centre of rigidity was found (its diaphragm, or the floor
    /// made rigid for the calculation).
    pub rigidity_basis: Option<RigidityBasis>,
    /// Point whose displacement and drift are reported as the centre of
    /// mass [x, y] (the centre of mass; without mass the centroid of the
    /// floor's joints), and how the floor's displacement there is found.
    pub drift_point: Option<([f64; 2], FloorKind)>,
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
    /// Displacement of the centre of mass [ux, uy] (m).
    pub cm_displacement: Option<[f64; 2]>,
    /// Rotation of the floor about Z (rad; rigid diaphragms only).
    pub cm_rotation: Option<f64>,
    /// Drift at the centre of mass [X, Y] (m): top minus the floor below at
    /// the same plan point.
    pub cm_drift: Option<[f64; 2]>,
    /// |V| / drift in X and Y (N/m): the mean drift of the column lines or
    /// the drift at the centre of mass ([`Model::storey_stiffness`]).
    pub stiffness: [Option<f64>; 2],
}

impl StoreyRow {
    /// Drift ratio at the centre of mass (drift / storey height).
    pub fn cm_drift_ratio(&self, height: f64) -> Option<[f64; 2]> {
        let d = self.cm_drift?;
        (height > 0.0).then(|| [d[0] / height, d[1] / height])
    }
}

/// How a floor's displacement at a point is found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum FloorKind {
    /// Rigid-body motion of the floor's rigid diaphragm.
    RigidDiaphragm,
    /// Mass-weighted mean of the joints at the level (no diaphragm).
    MassWeightedMean,
}

/// A floor level as read for centre-of-mass displacements.
#[derive(Debug, Clone, PartialEq)]
pub enum FloorPoint {
    /// Joints of a rigid diaphragm with their plan positions: the rigid
    /// motion that fits their translations, at any point.
    Rigid(Vec<(JointId, [f64; 2])>),
    /// Joints with their weights for X and Y (each sums to 1).
    Mean(Vec<(JointId, [f64; 2])>),
}

impl FloorPoint {
    /// The floor at elevation `z`: its rigid diaphragm `diaphragm` (or the
    /// only one of the joints there), else the joints there weighted by their
    /// X and Y masses (`None` without joints).
    pub fn at(model: &Model, z: f64, tol: f64, diaphragm: Option<DiaphragmId>, masses: &BTreeMap<JointId, [f64; 6]>) -> Option<Self> {
        let joints: Vec<JointId> = model.joints.iter().filter(|(_, j)| (j.position[2] - z).abs() <= tol).map(|(id, _)| id).collect();
        let diaphragm = diaphragm.or_else(|| keystone_core::model::storeys::diaphragm_at(model, z, tol));
        if let Some(d) = diaphragm {
            let on: Vec<(JointId, [f64; 2])> =
                model.joints.iter().filter(|(_, j)| j.diaphragm == Some(d)).map(|(id, j)| (id, [j.position[0], j.position[1]])).collect();
            if on.len() >= 2 {
                return Some(Self::Rigid(on));
            }
        }
        if joints.is_empty() {
            return None;
        }
        let active = model.options.active_dofs;
        let w = |j: JointId, d: usize| -> f64 {
            let joint = &model.joints[j];
            if !active[d] || joint.restraint[d] { 0.0 } else { masses.get(&j).map_or(0.0, |m| m[d]) }
        };
        let total: [f64; 2] = std::array::from_fn(|d| joints.iter().map(|&j| w(j, d)).sum());
        let n = joints.len() as f64;
        Some(Self::Mean(joints.iter().map(|&j| (j, std::array::from_fn(|d| if total[d] > 0.0 { w(j, d) / total[d] } else { 1.0 / n }))).collect()))
    }

    pub fn kind(&self) -> FloorKind {
        match self {
            Self::Rigid(_) => FloorKind::RigidDiaphragm,
            Self::Mean(_) => FloorKind::MassWeightedMean,
        }
    }

    /// Plan centroid of the floor's joints (unweighted).
    fn centroid(&self, model: &Model) -> [f64; 2] {
        let ids: Vec<JointId> = match self {
            Self::Rigid(v) | Self::Mean(v) => v.iter().map(|x| x.0).collect(),
        };
        let n = ids.len().max(1) as f64;
        std::array::from_fn(|d| ids.iter().map(|&j| model.joints[j].position[d]).sum::<f64>() / n)
    }

    /// Displacement [ux, uy] of the floor at plan point `p` and its rotation
    /// about Z (rigid floors only). Linear in the displacements.
    pub fn displacement(&self, r: &StaticResult, p: [f64; 2]) -> Option<([f64; 2], Option<f64>)> {
        match self {
            Self::Mean(joints) => {
                let mut u = [0.0; 2];
                for (j, w) in joints {
                    let d = r.displacements.get(j)?;
                    u[0] += w[0] * d[0];
                    u[1] += w[1] * d[1];
                }
                Some((u, None))
            }
            Self::Rigid(joints) => {
                // u(x) = ū − θ (y − ȳ), v(x) = v̄ + θ (x − x̄), θ by least squares.
                let pts: Vec<([f64; 2], [f64; 2])> =
                    joints.iter().filter_map(|(j, xy)| r.displacements.get(j).map(|d| (*xy, [d[0], d[1]]))).collect();
                if pts.len() < 2 {
                    return None;
                }
                let n = pts.len() as f64;
                let c: [f64; 2] = std::array::from_fn(|d| pts.iter().map(|q| q.0[d]).sum::<f64>() / n);
                let m: [f64; 2] = std::array::from_fn(|d| pts.iter().map(|q| q.1[d]).sum::<f64>() / n);
                let (mut num, mut den) = (0.0, 0.0);
                for (xy, uv) in &pts {
                    let (dx, dy) = (xy[0] - c[0], xy[1] - c[1]);
                    num += dx * (uv[1] - m[1]) - dy * (uv[0] - m[0]);
                    den += dx * dx + dy * dy;
                }
                let theta = if den > 0.0 { num / den } else { 0.0 };
                Some(([m[0] - theta * (p[1] - c[1]), m[1] + theta * (p[0] - c[0])], Some(theta)))
            }
        }
    }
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
pub(crate) fn sides(results: &AnalysisResults, src: ResultSource) -> Vec<(&'static str, &StaticResult)> {
    match results.envelope(src) {
        Some((max, min)) if results.is_envelope(src) => vec![("Max", max), ("Min", min)],
        Some((r, _)) => vec![("", r)],
        None => Vec::new(),
    }
}

/// Storey results of every storey of the model for every static case and
/// combination. `rigidity` are the storeys' centres of rigidity (from
/// [`crate::storey_centres_of_rigidity`] on the analysed model), when computed.
pub fn storey_results(model: &Model, results: &AnalysisResults, rigidity: Option<&[StoreyRigidity]>) -> StoreyResults {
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
    let mass_of: BTreeMap<JointId, [f64; 6]> = masses.iter().copied().collect();
    let sources = section_cuts::result_sources(model, results);
    let mesh = crate::analysis_mesh(model).unwrap_or_default();
    let mut infos = Vec::new();
    let mut rows = Vec::new();
    for (k, (id, s)) in storeys.iter().enumerate() {
        let diaphragm = crate::analysis::storey_floor_diaphragm(model, *id, tol);
        let cr = rigidity.and_then(|r| r.iter().find(|r| r.storey == *id));
        let lines = column_lines(model, s.bottom(), s.elevation, drift_tol);
        let cut = SectionCut::horizontal(s.name.clone(), s.bottom());
        let geometry: Result<CutGeometry, String> = section_cuts::prepare(model, &mesh, &cut);
        let (mass, moment) = lumped[k];
        let centre_of_mass = (mass[0] > 0.0).then(|| [moment[0] / mass[0], moment[1] / mass[0]]);
        // Centre-of-mass displacement and drift: the floor at the top and the floor below.
        let top = FloorPoint::at(model, s.elevation, tol, diaphragm, &mass_of);
        let below_diaphragm = if k > 0 && (storeys[k - 1].1.elevation - s.bottom()).abs() <= tol {
            crate::analysis::storey_floor_diaphragm(model, storeys[k - 1].0, tol)
        } else {
            None
        };
        let bottom = FloorPoint::at(model, s.bottom(), tol, below_diaphragm, &mass_of);
        let point = top.as_ref().map(|t| centre_of_mass.unwrap_or_else(|| t.centroid(model)));
        let cm_eval = |r: &StaticResult| -> Option<[f64; 6]> {
            let (t, p) = (top.as_ref()?, point?);
            let (u, rz) = t.displacement(r, p)?;
            let (ub, _) = bottom.as_ref()?.displacement(r, p)?;
            Some([u[0], u[1], rz.unwrap_or(0.0), u[0] - ub[0], u[1] - ub[1], 0.0])
        };
        let has_cm = top.is_some() && bottom.is_some();
        infos.push(StoreyInfo {
            storey: *id,
            name: s.name.clone(),
            elevation: s.elevation,
            height: s.height,
            bottom: s.bottom(),
            mass,
            centre_of_mass,
            diaphragm,
            centre_of_rigidity: cr.and_then(|r| r.rigidity.centre),
            rigidity_basis: cr.filter(|r| r.rigidity.centre.is_some()).map(|r| r.basis),
            drift_point: point.zip(top.as_ref().map(FloorPoint::kind)),
            lines: lines.len(),
            cut_error: geometry.as_ref().err().cloned(),
        });
        if !(s.height > 0.0) {
            notes.push(format!("{}: the height is not positive; no drift.", s.name));
        }
        let rigid_top = top.as_ref().is_some_and(|t| t.kind() == FloorKind::RigidDiaphragm);
        for &src in &sources {
            let forces: Option<CutForces> = geometry.as_ref().ok().and_then(|g| section_cuts::cut_forces(model, results, g, src));
            let cm: Option<CutForces> = if has_cm {
                section_cuts::linear_response(model, results, &|r: &StaticResult| cm_eval(r).unwrap_or([f64::NAN; 6]), src)
                    .filter(|c| c.max.iter().chain(&c.min).all(|v| v.is_finite()))
            } else {
                None
            };
            for (step, r) in sides(results, src) {
                let f = forces.map(|f| if step == "Min" { f.min } else { f.max });
                let c = cm.map(|c| if step == "Min" { c.min } else { c.max });
                let drift: [Option<DriftStats>; 2] =
                    std::array::from_fn(|d| if s.height > 0.0 { drift_stats(r, &lines, d, s.height) } else { None });
                let cm_drift = c.map(|c| [c[3], c[4]]);
                let stiffness: [Option<f64>; 2] = std::array::from_fn(|d| {
                    let f = f?;
                    let dr = match model.storey_stiffness {
                        StoreyStiffnessBasis::MeanDrift => drift[d]?.mean,
                        StoreyStiffnessBasis::CentreOfMassDrift => cm_drift?[d].abs(),
                    };
                    (dr > 0.0).then(|| f[d].abs() / dr)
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
                    cm_displacement: c.map(|c| [c[0], c[1]]),
                    cm_rotation: c.filter(|_| rigid_top).map(|c| c[2]),
                    cm_drift,
                    stiffness,
                });
            }
        }
    }
    StoreyResults { storeys: infos, rows, notes }
}
