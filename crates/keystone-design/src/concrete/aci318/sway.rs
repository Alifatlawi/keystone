//! Moment magnification of columns in sway storeys (ACI 318-19 6.6.4.6).
//!
//! For a column of a storey marked as sway ([`ConcreteDesignParams::sway`])
//! with [`SwayMagnification`] other than `Off`:
//!
//! * **Storey.** The column must lie within one storey (the levels of
//!   [`storey_levels`]: the model's storeys, else diaphragm or grid levels).
//!   Its columns are the vertical frames of that storey.
//! * **Sway and non-sway moments (6.6.4.6.1).** The design combination is
//!   split into its load cases (linear-add combinations of static cases,
//!   nested); cases whose patterns are wind, seismic or notional loads cause
//!   sway (Ms), the others do not (Mns). A case that mixes both is counted as
//!   sway (all of it is magnified, on the safe side). A combination that
//!   cannot be split (envelopes, response spectrum or time-history cases) is
//!   magnified as a whole, with a note.
//! * **δs (6.6.4.6.2).** (a) δs = 1/(1 − Q) with the stability index
//!   Q = ΣPu·Δo/(Vus·lc) (6.6.4.4.1) of the storey in the direction of the
//!   sway: ΣPu the compression of all its columns, Vus the shear of its
//!   columns under the sway cases, Δo their mean drift under those cases and
//!   lc the mean column length; when δs from Q exceeds 1.5, or Q is not
//!   available, (b) is used. (b) δs = 1/(1 − ΣPu/(0.75·ΣPc)) ≥ 1 with
//!   Pc = π²·EI/(k·ℓu)² of every concrete column of the storey,
//!   EI = 0.4·Ec·Ig/(1 + βds) (6.6.4.4.4 (a)), k ≥ 1 for sway (6.6.4.4.3);
//!   steel columns are not counted as sway-resisting. (c) When every case
//!   of the combination ran with P-Delta, the analysis is second order:
//!   δs = 1 and the analysis moments are M1, M2.
//! * The direction: bending about local 3 sways along local 2 and the other
//!   way round; a column whose axes are not along global X or Y takes the
//!   larger δs and, for ΣPc, the smaller Pc of its two axes.
//! * **Along the length (6.6.4.6.4)** the non-sway procedure of 6.6.4.5 with
//!   Cm from the magnified end moments, βdns of the parameters and k = 1.0
//!   (permitted for non-sway members, 6.6.4.4.3); the total moment with
//!   second-order effects must not exceed 1.4 times the first-order moment
//!   (6.2.5.3).

use super::params::{ConcreteDesignParams, ConcreteDesignSettings, SwayMagnification};
use crate::common::serviceability::drift::{DriftParams, storey_levels};
use crate::common::status::EnvelopeSide;
use crate::concrete::flange::frame_axes;
use keystone_core::{CaseId, ComboType, FrameId, LoadCaseKind, MaterialKind, Model, PatternType, ResultSource, SectionShape};
use keystone_solver::{AnalysisResults, CaseResult};
use serde::Serialize;
use std::f64::consts::PI;

/// The storey quantities of 6.6.4.6.2 in one direction for one result.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoreyStability {
    /// "X" or "Y".
    pub direction: &'static str,
    /// Storey levels (bottom, top), m.
    pub levels: [f64; 2],
    /// Number of columns in the storey.
    pub columns: usize,
    /// ΣPu, ΣPc, N.
    pub sum_pu: f64,
    pub sum_pc: f64,
    /// Storey shear and drift under the sway cases (Q method), N and m; mean column length lc, m.
    pub vus: f64,
    pub delta_o: f64,
    pub lc: f64,
    /// Stability index Q (6.6.4.4.1), when available.
    pub q: Option<f64>,
    /// The magnifier and which form gave it; `None` when ΣPu ≥ 0.75·ΣPc.
    pub delta_s: Option<f64>,
    pub method: &'static str,
}

/// The sway magnification of one column for one result.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ColumnSway {
    /// About local 3 (sway along local 2) and about local 2.
    pub axes: [StoreyStability; 2],
    /// Sway parts [M3s, M2s] of the moments at every station.
    pub ms: Vec<[f64; 2]>,
    /// The combination was split into sway and non-sway cases.
    pub separable: bool,
    /// Every case ran with P-Delta: δs = 1 (6.6.4.6.2 (c)).
    pub second_order: bool,
    pub notes: Vec<String>,
}

/// δs = 1/(1 − Q) ≥ 1 (6.6.4.6.2 (a)); `None` for Q ≥ 1.
pub fn delta_s_q(q: f64) -> Option<f64> {
    (q < 1.0).then(|| (1.0 / (1.0 - q)).max(1.0))
}

/// δs = 1/(1 − ΣPu/(0.75·ΣPc)) ≥ 1 (6.6.4.6.2 (b)); `None` when ΣPu ≥ 0.75·ΣPc.
pub fn delta_s_sum_pc(sum_pu: f64, sum_pc: f64) -> Option<f64> {
    let x = if sum_pc > 0.0 { sum_pu / (0.75 * sum_pc) } else { f64::INFINITY };
    (x < 1.0).then(|| (1.0 / (1.0 - x)).max(1.0))
}

/// Load cases and factors of a result source (linear-add combinations of
/// static cases, nested), or why it cannot be split.
fn decompose(model: &Model, source: ResultSource, factor: f64, out: &mut Vec<(CaseId, f64)>, depth: usize) -> Result<(), String> {
    if depth > 16 {
        return Err("combinations nested too deeply".into());
    }
    match source {
        ResultSource::Case(id) => {
            let c = model.cases.get(id).ok_or("a load case is missing")?;
            match c.kind {
                LoadCaseKind::LinearStatic { .. } => {
                    out.push((id, factor));
                    Ok(())
                }
                _ => Err(format!("case '{}' is not a static case", c.name)),
            }
        }
        ResultSource::Combo(id) => {
            let c = model.combos.get(id).ok_or("a combination is missing")?;
            if c.kind != ComboType::LinearAdd {
                return Err(format!("combination '{}' is not a linear addition", c.name));
            }
            for item in &c.items {
                decompose(model, item.source, factor * item.factor, out, depth + 1)?;
            }
            Ok(())
        }
    }
}

/// Whether a static case causes sway (wind, seismic or notional patterns)
/// and whether it also holds gravity patterns.
fn sway_case(model: &Model, case: CaseId) -> (bool, bool) {
    let Some(c) = model.cases.get(case) else { return (false, false) };
    let LoadCaseKind::LinearStatic { loads, .. } = &c.kind else { return (true, false) };
    let lateral = |p: PatternType| matches!(p, PatternType::Wind | PatternType::Quake | PatternType::Notional);
    let kinds: Vec<PatternType> = loads.iter().filter_map(|pf| model.patterns.get(pf.pattern)).map(|p| p.kind).collect();
    let any = kinds.iter().any(|&k| lateral(k));
    (any, any && kinds.iter().any(|&k| !lateral(k)))
}

fn is_vertical(model: &Model, frame: FrameId) -> bool {
    let (a, b) = model.frame_endpoints(frame);
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    len > 0.0 && (d[0] * d[0] + d[1] * d[1]).sqrt() < 1.0e-3 * len
}

/// Pc of a concrete column about local 3 and local 2 for sway (6.6.4.4.2,
/// 6.6.4.4.4 (a) with βds, k ≥ 1).
fn sway_pc(model: &Model, frame: FrameId, p: &ConcreteDesignParams) -> Option<[f64; 2]> {
    let f = model.frames.get(frame)?;
    let s = model.sections.get(f.section)?;
    let m = model.materials.get(s.material)?;
    if m.kind != MaterialKind::Concrete || matches!(*s.shape.design_shape(), SectionShape::Designed(_)) {
        return None;
    }
    let props = s.shape.properties();
    let len = model.frame_length(frame);
    let pc = |i: f64, k: f64, ratio: f64| {
        let klu = k.max(1.0) * ratio * len;
        PI * PI * 0.4 * m.e * i / (1.0 + p.beta_ds) / (klu * klu)
    };
    Some([pc(props.i33, p.k33, p.unsupported_ratio_33), pc(props.i22, p.k22, p.unsupported_ratio_22)])
}

/// The sway magnification of column `frame` for one side of `source`, or
/// why it cannot be computed. `params_of` gives the design parameters of
/// every frame (the column's own for all, when no settings are given).
#[allow(clippy::too_many_arguments)]
pub(crate) fn column_sway(
    model: &Model,
    results: &AnalysisResults,
    frame: FrameId,
    source: ResultSource,
    side: EnvelopeSide,
    params: &ConcreteDesignParams,
    settings: Option<&ConcreteDesignSettings>,
) -> Result<ColumnSway, String> {
    let params_of = |f: FrameId| settings.map_or(params, |s| s.params_for(f));
    let tol = model.merge_tolerance().max(1e-6);
    let levels = storey_levels(model, &DriftParams::wind());
    let zr = |f: FrameId| {
        let (a, b) = model.frame_endpoints(f);
        (a[2].min(b[2]), a[2].max(b[2]))
    };
    let (z0, z1) = zr(frame);
    let k = levels
        .windows(2)
        .position(|w| z0 >= w[0] - tol && z1 <= w[1] + tol)
        .ok_or("the column does not lie within one storey (storey levels from the model's storeys, diaphragms or grid)")?;
    let (bottom, top) = (levels[k], levels[k + 1]);
    let (max, min) = results.envelope(source).ok_or("no results for the combination")?;
    let r = if side == EnvelopeSide::Min { min } else { max };
    let columns: Vec<FrameId> = model
        .frames
        .iter()
        .map(|(id, _)| id)
        .filter(|&id| is_vertical(model, id) && r.frames.contains_key(&id))
        .filter(|&id| {
            let (a, b) = zr(id);
            a >= bottom - tol && b <= top + tol
        })
        .collect();
    let mut notes = Vec::new();
    let mut parts = Vec::new();
    let separable = match decompose(model, source, 1.0, &mut parts, 0) {
        Ok(()) => true,
        Err(why) => {
            notes.push(format!("{why}: the moments cannot be split into sway and non-sway parts, so the whole moment is magnified by δs (on the safe side)"));
            false
        }
    };
    let second_order = separable && !parts.is_empty() && parts.iter().all(|(c, _)| model.cases.get(*c).is_some_and(|c| c.uses_pdelta()));
    let mut lateral: Vec<(CaseId, f64)> = Vec::new();
    for &(c, f) in &parts {
        let (sway, mixed) = sway_case(model, c);
        if sway {
            if mixed {
                notes.push(format!("case '{}' holds sway and gravity patterns: all of it is treated as sway", model.cases[c].name));
            }
            lateral.push((c, f));
        }
    }
    let case_static = |c: CaseId| match results.cases.get(&c) {
        Some(CaseResult::Static(s)) => Some(s),
        _ => None,
    };
    // Storey sums per direction X (0) and Y (1).
    let sum_pu: f64 = columns
        .iter()
        .filter_map(|c| r.frames.get(c))
        .map(|fr| fr.forces.iter().map(|f| -f[0]).fold(0.0, f64::max))
        .sum();
    let mut sum_pc = [0.0f64; 2];
    let mut steel = false;
    let (mut shear, mut drift, mut length) = ([0.0f64; 2], [0.0f64; 2], 0.0f64);
    for &c in &columns {
        length += model.frame_length(c);
        let Some([_, e2, e3]) = frame_axes(model, c) else { continue };
        match sway_pc(model, c, params_of(c)) {
            Some([p33, p22]) => {
                for (d, slot) in sum_pc.iter_mut().enumerate() {
                    *slot += if e2[d].abs() >= 0.999 {
                        p33
                    } else if e3[d].abs() >= 0.999 {
                        p22
                    } else {
                        p33.min(p22)
                    };
                }
            }
            None => steel = true,
        }
        if separable && !lateral.is_empty() {
            let (a, b) = model.frame_endpoints(c);
            let f = &model.frames[c];
            let (jb, jt) = if a[2] <= b[2] { (f.joint_i, f.joint_j) } else { (f.joint_j, f.joint_i) };
            for &(case, factor) in &lateral {
                let Some(s) = case_static(case) else { continue };
                if let Some(fr) = s.frames.get(&c) {
                    let mid = fr.forces.len() / 2;
                    if let Some(fv) = fr.forces.get(mid) {
                        for d in 0..2 {
                            shear[d] += factor * (fv[1] * e2[d] + fv[2] * e3[d]);
                        }
                    }
                }
                if let (Some(ub), Some(ut)) = (s.displacements.get(&jb), s.displacements.get(&jt)) {
                    for d in 0..2 {
                        drift[d] += factor * (ut[d] - ub[d]);
                    }
                }
            }
        }
    }
    if steel {
        notes.push("columns of the storey that are not concrete count in ΣPu but not in ΣPc".into());
    }
    let n = columns.len().max(1) as f64;
    let lc = length / n;
    let method = params.sway_magnification;
    let stability = |d: usize| {
        let dir = if d == 0 { "X" } else { "Y" };
        let vus = shear[d].abs();
        let delta_o = (drift[d] / n).abs();
        let q = (separable && !lateral.is_empty() && vus > 0.0 && lc > 0.0).then(|| sum_pu * delta_o / (vus * lc));
        let by_pc = || (delta_s_sum_pc(sum_pu, sum_pc[d]), "6.6.4.6.2 (b): δs = 1/(1 − ΣPu/(0.75·ΣPc))");
        let (delta_s, how) = if second_order {
            (Some(1.0), "6.6.4.6.2 (c): second-order (P-Delta) analysis, δs = 1")
        } else if method == SwayMagnification::StabilityIndex {
            match q.and_then(delta_s_q) {
                Some(ds) if ds <= 1.5 => (Some(ds), "6.6.4.6.2 (a): δs = 1/(1 − Q)"),
                Some(_) => {
                    let (d, _) = by_pc();
                    (d, "6.6.4.6.2 (b): δs from Q exceeds 1.5, so δs = 1/(1 − ΣPu/(0.75·ΣPc))")
                }
                None => {
                    let (d, _) = by_pc();
                    (d, "6.6.4.6.2 (b): Q is not available for this combination (no sway cases, or Q ≥ 1), so δs = 1/(1 − ΣPu/(0.75·ΣPc))")
                }
            }
        } else {
            by_pc()
        };
        StoreyStability { direction: dir, levels: [bottom, top], columns: columns.len(), sum_pu, sum_pc: sum_pc[d], vus, delta_o, lc, q, delta_s, method: how }
    };
    let both = [stability(0), stability(1)];
    let Some([_, e2, e3]) = frame_axes(model, frame) else { return Err("the column has zero length".into()) };
    // Bending about local 3 sways along local 2, about local 2 along local 3.
    let pick = |e: [f64; 3]| {
        if e[0].abs() >= 0.999 {
            both[0].clone()
        } else if e[1].abs() >= 0.999 {
            both[1].clone()
        } else {
            let worse = |a: &StoreyStability, b: &StoreyStability| match (a.delta_s, b.delta_s) {
                (None, _) => a.clone(),
                (_, None) => b.clone(),
                (Some(x), Some(y)) => if x >= y { a.clone() } else { b.clone() },
            };
            worse(&both[0], &both[1])
        }
    };
    let axes = [pick(e2), pick(e3)];
    // Sway parts of the moments of this column.
    let own = r.frames.get(&frame).ok_or("no results for the column")?;
    let ms: Vec<[f64; 2]> = if separable {
        let mut ms = vec![[0.0; 2]; own.forces.len()];
        for &(case, factor) in &lateral {
            if let Some(fr) = case_static(case).and_then(|s| s.frames.get(&frame)) {
                for (slot, f) in ms.iter_mut().zip(&fr.forces) {
                    slot[0] += factor * f[5];
                    slot[1] += factor * f[4];
                }
            }
        }
        ms
    } else {
        own.forces.iter().map(|f| [f[5], f[4]]).collect()
    };
    Ok(ColumnSway { axes, ms, separable, second_order, notes })
}
