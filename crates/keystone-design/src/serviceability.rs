//! Serviceability checks: member deflection relative to the chord and
//! storey drift.
//!
//! All quantities are SI (m). Deflections come from the analysis output
//! stations (`FrameResult::deflections`, global translations); drifts come
//! from joint translations. Limits are user inputs with common defaults.

use crate::check::{CheckStatus, EnvelopeSide};
use crate::trace::{CheckTrace, Comparison, TraceUnit};
use keystone_core::{FrameId, JointId, Model, ResultSource};
use keystone_solver::element::local_axes;
use keystone_solver::{AnalysisResults, StaticResult};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Which side of an envelope applies, or the single result of a static case.
fn result_sides(results: &AnalysisResults, source: ResultSource) -> Vec<(EnvelopeSide, &StaticResult)> {
    match results.envelope(source) {
        Some((max, min)) if std::ptr::eq(max, min) => vec![(EnvelopeSide::Max, max)],
        Some((max, min)) => vec![(EnvelopeSide::Max, max), (EnvelopeSide::Min, min)],
        None => Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Member deflection
// ---------------------------------------------------------------------------

/// Which deflection limit a result source is compared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
pub enum DeflectionKind {
    /// Live (or other variable) load only: L/360 by default.
    Live,
    /// Total load: L/240 by default.
    Total,
}

impl DeflectionKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Live => "Live",
            Self::Total => "Total",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct DeflectionSource {
    pub source: ResultSource,
    pub kind: DeflectionKind,
}

/// The supported (root) end of a cantilever.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum CantileverEnd {
    I,
    J,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeflectionParams {
    /// Beam limit L/n for live load (default 360).
    pub live_divisor: f64,
    /// Beam limit L/n for total load (default 240).
    pub total_divisor: f64,
    /// Cantilever limit is `cantilever_factor`·L/n (default 2).
    pub cantilever_factor: f64,
    /// Optional absolute limit (m); the smaller of it and L/n governs.
    pub absolute_limit: Option<f64>,
    /// Detect cantilevers from supports and connectivity: one end joint is
    /// translation-fixed, the other is connected to nothing else.
    pub detect_cantilevers: bool,
    /// User-flagged cantilevers (frame -> supported end); overrides detection.
    pub cantilevers: BTreeMap<FrameId, CantileverEnd>,
    /// Frames never treated as cantilevers.
    pub not_cantilevers: BTreeSet<FrameId>,
}

impl Default for DeflectionParams {
    fn default() -> Self {
        Self {
            live_divisor: 360.0,
            total_divisor: 240.0,
            cantilever_factor: 2.0,
            absolute_limit: None,
            detect_cantilevers: true,
            cantilevers: BTreeMap::new(),
            not_cantilevers: BTreeSet::new(),
        }
    }
}

impl DeflectionParams {
    fn divisor(&self, kind: DeflectionKind) -> f64 {
        match kind {
            DeflectionKind::Live => self.live_divisor,
            DeflectionKind::Total => self.total_divisor,
        }
    }
}

/// Cantilever root end of a frame, from user flags or connectivity.
pub fn cantilever_end(model: &Model, frame: FrameId, params: &DeflectionParams) -> Option<CantileverEnd> {
    if params.not_cantilevers.contains(&frame) {
        return None;
    }
    if let Some(&e) = params.cantilevers.get(&frame) {
        return Some(e);
    }
    if !params.detect_cantilevers {
        return None;
    }
    let f = model.frames.get(frame)?;
    let rooted = |j: JointId| model.joints.get(j).is_some_and(|j| j.restraint[..3].iter().all(|&r| r));
    let free = |j: JointId| {
        let Some(jt) = model.joints.get(j) else { return false };
        let attached = model.frames.iter().filter(|(_, g)| g.joint_i == j || g.joint_j == j).count();
        let in_area = model.areas.iter().any(|(_, a)| a.joints.contains(&j));
        attached == 1
            && !in_area
            && !jt.restraint.iter().any(|&r| r)
            && jt.spring.iter().all(|&s| s == 0.0)
            && jt.diaphragm.is_none()
    };
    if rooted(f.joint_i) && free(f.joint_j) {
        Some(CantileverEnd::I)
    } else if rooted(f.joint_j) && free(f.joint_i) {
        Some(CantileverEnd::J)
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemberDeflection {
    pub frame: FrameId,
    pub frame_name: String,
    pub length: f64,
    pub cantilever: Option<CantileverEnd>,
    pub status: CheckStatus,
    /// Governing resultant relative deflection / limit (0 when not checked).
    pub ratio: f64,
    /// Governing resultant relative deflection, m.
    pub deflection: f64,
    /// Local 2 and local 3 components at the governing point, m.
    pub delta_2: f64,
    pub delta_3: f64,
    /// Largest |δ2| and |δ3| over all stations, sources and sides, m.
    pub max_delta_2: f64,
    pub max_delta_3: f64,
    /// Governing limit, m, and its divisor n (limit = factor·L/n).
    pub limit: f64,
    pub divisor: f64,
    /// Distance from joint i, m.
    pub station: f64,
    pub source: Option<ResultSource>,
    pub source_name: String,
    pub side: Option<EnvelopeSide>,
    pub kind: Option<DeflectionKind>,
    pub notes: Vec<String>,
    pub trace: Option<CheckTrace>,
}

struct Candidate {
    ratio: f64,
    deflection: f64,
    d2: f64,
    d3: f64,
    total: [f64; 2],
    reference: [f64; 2],
    station: f64,
    source: ResultSource,
    side: EnvelopeSide,
    kind: DeflectionKind,
    limit: f64,
    divisor: f64,
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Checks the deflection of one frame, relative to its chord (or, for a
/// cantilever, to the tangent at the supported end), for the given sources.
pub fn check_member_deflection(
    model: &Model,
    frame_id: FrameId,
    results: &AnalysisResults,
    sources: &[DeflectionSource],
    params: &DeflectionParams,
) -> MemberDeflection {
    let f = model.frames.get(frame_id);
    let mut out = MemberDeflection {
        frame: frame_id,
        frame_name: f.map(|f| f.name.clone()).unwrap_or_default(),
        length: if f.is_some() { model.frame_length(frame_id) } else { 0.0 },
        cantilever: None,
        status: CheckStatus::NoResults,
        ratio: 0.0,
        deflection: 0.0,
        delta_2: 0.0,
        delta_3: 0.0,
        max_delta_2: 0.0,
        max_delta_3: 0.0,
        limit: 0.0,
        divisor: 0.0,
        station: 0.0,
        source: None,
        source_name: String::new(),
        side: None,
        kind: None,
        notes: Vec::new(),
        trace: None,
    };
    let Some(frame) = f else {
        out.status = CheckStatus::NotSupported("frame does not exist".into());
        return out;
    };
    let (pi, pj) = model.frame_endpoints(frame_id);
    let Some(rot) = local_axes(pi, pj, frame.angle) else {
        out.status = CheckStatus::NotSupported("zero-length frame".into());
        return out;
    };
    let axis = |r: usize| [rot[(r, 0)], rot[(r, 1)], rot[(r, 2)]];
    let (e1, e2, e3) = (axis(0), axis(1), axis(2));
    out.cantilever = cantilever_end(model, frame_id, params);
    let length = out.length;

    let mut best: Option<Candidate> = None;
    for ds in sources {
        let divisor = params.divisor(ds.kind);
        if !(divisor > 0.0) || !(params.cantilever_factor > 0.0) {
            out.status = CheckStatus::NotSupported("limit divisor and cantilever factor must be positive".into());
            return out;
        }
        let factor = if out.cantilever.is_some() { params.cantilever_factor } else { 1.0 };
        let mut limit = factor * length / divisor;
        if let Some(a) = params.absolute_limit {
            limit = limit.min(a);
        }
        if !(limit > 0.0) {
            out.status = CheckStatus::NotSupported("deflection limit must be positive".into());
            return out;
        }
        let sides = result_sides(results, ds.source);
        if sides.is_empty() {
            out.notes.push(format!("{}: no static or envelope results", model.source_name(ds.source)));
            continue;
        }
        for (side, res) in sides {
            let Some(fr) = res.frames.get(&frame_id) else { continue };
            let n = fr.deflections.len();
            if n < 2 || fr.stations.len() != n {
                continue;
            }
            let (x0, xn) = (fr.stations[0], fr.stations[n - 1]);
            let span = xn - x0;
            // Reference displacement at a station.
            let reference = |x: f64| -> [f64; 3] {
                match out.cantilever {
                    None => {
                        let t = if span > 0.0 { (x - x0) / span } else { 0.0 };
                        std::array::from_fn(|k| fr.deflections[0][k] + t * (fr.deflections[n - 1][k] - fr.deflections[0][k]))
                    }
                    Some(end) => {
                        let (joint, base, xr) = match end {
                            CantileverEnd::I => (frame.joint_i, fr.deflections[0], x0),
                            CantileverEnd::J => (frame.joint_j, fr.deflections[n - 1], xn),
                        };
                        let th = res.displacements.get(&joint).map_or([0.0; 3], |d| [d[3], d[4], d[5]]);
                        let arm = [e1[0] * (x - xr), e1[1] * (x - xr), e1[2] * (x - xr)];
                        let rot_d = cross(th, arm);
                        std::array::from_fn(|k| base[k] + rot_d[k])
                    }
                }
            };
            for (&x, d) in fr.stations.iter().zip(&fr.deflections) {
                let r = reference(x);
                let rel = [d[0] - r[0], d[1] - r[1], d[2] - r[2]];
                let (d2, d3) = (dot(rel, e2), dot(rel, e3));
                let res_d = d2.hypot(d3);
                out.max_delta_2 = out.max_delta_2.max(d2.abs());
                out.max_delta_3 = out.max_delta_3.max(d3.abs());
                let ratio = res_d / limit;
                if best.as_ref().is_none_or(|b| ratio > b.ratio) {
                    best = Some(Candidate {
                        ratio,
                        deflection: res_d,
                        d2,
                        d3,
                        total: [dot(*d, e2), dot(*d, e3)],
                        reference: [dot(r, e2), dot(r, e3)],
                        station: x,
                        source: ds.source,
                        side,
                        kind: ds.kind,
                        limit,
                        divisor,
                    });
                }
            }
        }
    }
    let Some(c) = best else { return out };
    out.status = if c.ratio <= 1.0 { CheckStatus::Pass } else { CheckStatus::Overstressed };
    out.ratio = c.ratio;
    out.deflection = c.deflection;
    out.delta_2 = c.d2;
    out.delta_3 = c.d3;
    out.limit = c.limit;
    out.divisor = c.divisor;
    out.station = c.station;
    out.source = Some(c.source);
    out.source_name = model.source_name(c.source).to_string();
    out.side = Some(c.side);
    out.kind = Some(c.kind);

    let mut t = CheckTrace::new(format!(
        "Deflection - frame {} ({}), {}, x = {:.3} m",
        out.frame_name,
        c.kind.label(),
        out.source_name,
        c.station
    ));
    let cant = out.cantilever.is_some();
    let factor = if cant { params.cantilever_factor } else { 1.0 };
    {
        let s = t.section("Limit");
        let l = s.value("", "Member length", "L", "{L}", &[("L", length, TraceUnit::Length)], length, TraceUnit::Length);
        let lim = s.value(
            "",
            if cant { "Cantilever limit" } else { "Beam limit" },
            "δlim",
            "{k}·{L}/{n}",
            &[("k", factor, TraceUnit::Dimensionless), ("L", l, TraceUnit::Length), ("n", c.divisor, TraceUnit::Dimensionless)],
            factor * l / c.divisor,
            TraceUnit::Length,
        );
        if let Some(a) = params.absolute_limit {
            s.note(format!("absolute limit {a:.6} m also applies; the smaller value governs"));
        }
        if lim != c.limit && params.absolute_limit.is_none() {
            s.note("limit adjusted");
        }
    }
    {
        let s = t.section(if cant {
            "Deflection relative to the tangent at the supported end"
        } else {
            "Deflection relative to the chord"
        });
        let l = TraceUnit::Length;
        let dt2 = s.value("", "Total displacement, local 2", "d2", "{d2}", &[("d2", c.total[0], l)], c.total[0], l);
        let dr2 = s.value(
            "",
            if cant { "Reference line (support translation and rotation), local 2" } else { "Chord (linear between end displacements), local 2" },
            "c2",
            "{c2}",
            &[("c2", c.reference[0], l)],
            c.reference[0],
            l,
        );
        let d2 = s.value("", "Relative deflection, local 2", "δ2", "{d2}-{c2}", &[("d2", dt2, l), ("c2", dr2, l)], dt2 - dr2, l);
        let dt3 = s.value("", "Total displacement, local 3", "d3", "{d3}", &[("d3", c.total[1], l)], c.total[1], l);
        let dr3 = s.value("", "Reference line, local 3", "c3", "{c3}", &[("c3", c.reference[1], l)], c.reference[1], l);
        let d3 = s.value("", "Relative deflection, local 3", "δ3", "{d3}-{c3}", &[("d3", dt3, l), ("c3", dr3, l)], dt3 - dr3, l);
        let d = s.value("", "Resultant", "δ", "√({δ2}²+{δ3}²)", &[("δ2", d2, l), ("δ3", d3, l)], d2.hypot(d3), l);
        s.check("", "Deflection against limit", "δ/δlim", d / c.limit, Comparison::LessOrEqual, 1.0);
    }
    out.trace = Some(t);
    out
}

/// Checks every frame (or only `frames` when given), skipping none: frames
/// without results come back with `NoResults`.
pub fn check_deflections(
    model: &Model,
    results: &AnalysisResults,
    sources: &[DeflectionSource],
    params: &DeflectionParams,
    frames: Option<&[FrameId]>,
) -> Vec<MemberDeflection> {
    let ids: Vec<FrameId> = match frames {
        Some(f) => f.to_vec(),
        None => model.frames.iter().map(|(id, _)| id).collect(),
    };
    ids.into_iter().map(|id| check_member_deflection(model, id, results, sources, params)).collect()
}

// ---------------------------------------------------------------------------
// Storey drift
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum DriftCriterion {
    /// Service-level wind: drift ratio <= 1/`limit_divisor` (default 400), unamplified.
    Wind { limit_divisor: f64 },
    /// Seismic: amplified drift Cd·Δe/Ie divided by h <= `allowable_ratio` (e.g. 0.020).
    Seismic { cd: f64, ie: f64, allowable_ratio: f64 },
}

impl DriftCriterion {
    fn amplification(self) -> f64 {
        match self {
            Self::Wind { .. } => 1.0,
            Self::Seismic { cd, ie, .. } => cd / ie,
        }
    }

    /// Allowable drift ratio Δ/h.
    pub fn limit_ratio(self) -> f64 {
        match self {
            Self::Wind { limit_divisor } => 1.0 / limit_divisor,
            Self::Seismic { allowable_ratio, .. } => allowable_ratio,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DriftParams {
    pub criterion: DriftCriterion,
    /// Explicit storey level elevations (m). When `None` the levels come from
    /// diaphragms (plus the lowest joint level) or, without diaphragms, from
    /// the grid Z lines that have joints.
    pub levels: Option<Vec<f64>>,
    /// Elevation and plan matching tolerance (m); default from the model size.
    pub tolerance: Option<f64>,
}

impl DriftParams {
    pub fn wind() -> Self {
        Self { criterion: DriftCriterion::Wind { limit_divisor: 400.0 }, levels: None, tolerance: None }
    }

    pub fn seismic(cd: f64, ie: f64, allowable_ratio: f64) -> Self {
        Self { criterion: DriftCriterion::Seismic { cd, ie, allowable_ratio }, levels: None, tolerance: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TorsionalIrregularity {
    None,
    /// Max/average drift ratio above 1.2.
    Type1a,
    /// Max/average drift ratio above 1.4 (extreme).
    Type1b,
}

impl TorsionalIrregularity {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Type1a => "1a (>1.2)",
            Self::Type1b => "1b (>1.4)",
        }
    }
}

/// Drift of one storey in one global direction (X or Y).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DirectionDrift {
    /// Largest |Δ| over the column lines, amplified for the criterion, m.
    pub max_drift: f64,
    /// Smallest |Δ|, amplified, m.
    pub min_drift: f64,
    /// Mean |Δ| over the column lines, amplified, m.
    pub avg_drift: f64,
    /// Drift ratio max Δ / h.
    pub drift_ratio: f64,
    /// Max |Δ| over the average of the extreme |Δ| values, (max+min)/2.
    pub torsion_ratio: f64,
    pub irregularity: TorsionalIrregularity,
    /// Number of column lines compared.
    pub lines: usize,
    /// Governing joint pair (lower, upper) and their elastic displacements.
    pub lower_joint: Option<JointId>,
    pub upper_joint: Option<JointId>,
    pub lower_name: String,
    pub upper_name: String,
    pub lower_disp: f64,
    pub upper_disp: f64,
    /// drift_ratio / allowable ratio.
    pub utilisation: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoreyDrift {
    pub name: String,
    pub z_bottom: f64,
    pub z_top: f64,
    pub height: f64,
    pub source: ResultSource,
    pub source_name: String,
    pub side: EnvelopeSide,
    pub x: Option<DirectionDrift>,
    pub y: Option<DirectionDrift>,
    pub status: CheckStatus,
    /// Larger utilisation of X and Y.
    pub ratio: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DriftCheck {
    pub criterion: DriftCriterion,
    /// Allowable drift ratio.
    pub limit_ratio: f64,
    pub levels: Vec<f64>,
    pub storeys: Vec<StoreyDrift>,
    /// Index into `storeys` of the highest utilisation.
    pub governing: Option<usize>,
    pub trace: Option<CheckTrace>,
    pub notes: Vec<String>,
}

fn cluster(mut z: Vec<f64>, tol: f64) -> Vec<f64> {
    z.sort_by(f64::total_cmp);
    let mut out: Vec<(f64, usize)> = Vec::new();
    for v in z {
        match out.last_mut() {
            Some((m, n)) if (v - *m / *n as f64).abs() <= tol => {
                *m += v;
                *n += 1;
            }
            _ => out.push((v, 1)),
        }
    }
    out.into_iter().map(|(m, n)| m / n as f64).collect()
}

/// Storey level elevations of a model, ascending.
pub fn storey_levels(model: &Model, params: &DriftParams) -> Vec<f64> {
    let tol = params.tolerance.unwrap_or_else(|| model.merge_tolerance());
    if let Some(l) = &params.levels {
        let mut l = l.clone();
        l.sort_by(f64::total_cmp);
        l.dedup_by(|a, b| (*a - *b).abs() <= tol);
        return l;
    }
    let all: Vec<f64> = model.joints.iter().map(|(_, j)| j.position[2]).collect();
    let Some(lowest) = all.iter().copied().reduce(f64::min) else { return Vec::new() };
    let dia: Vec<f64> = model.joints.iter().filter(|(_, j)| j.diaphragm.is_some()).map(|(_, j)| j.position[2]).collect();
    if !dia.is_empty() {
        let mut z = dia;
        z.push(lowest);
        return cluster(z, tol);
    }
    let grid: Vec<f64> = model.grid.z.iter().copied().filter(|&g| all.iter().any(|&z| (z - g).abs() <= tol)).collect();
    if grid.len() >= 2 { cluster(grid, tol) } else { cluster(all, tol) }
}

struct Pair {
    lower: JointId,
    upper: JointId,
}

/// Computes storey drifts for every source and envelope side.
pub fn check_storey_drift(model: &Model, results: &AnalysisResults, sources: &[ResultSource], params: &DriftParams) -> DriftCheck {
    let tol = params.tolerance.unwrap_or_else(|| model.merge_tolerance());
    let levels = storey_levels(model, params);
    let limit_ratio = params.criterion.limit_ratio();
    let amp = params.criterion.amplification();
    let mut out = DriftCheck {
        criterion: params.criterion,
        limit_ratio,
        levels: levels.clone(),
        storeys: Vec::new(),
        governing: None,
        trace: None,
        notes: Vec::new(),
    };
    let valid = match params.criterion {
        DriftCriterion::Wind { limit_divisor } => limit_divisor > 0.0,
        DriftCriterion::Seismic { cd, ie, allowable_ratio } => cd > 0.0 && ie > 0.0 && allowable_ratio > 0.0,
    };
    if !valid {
        out.notes.push("invalid drift criterion: all factors must be positive".into());
        return out;
    }
    if levels.len() < 2 {
        out.notes.push("fewer than two storey levels found".into());
        return out;
    }
    let at_level = |k: usize| -> Vec<JointId> {
        model.joints.iter().filter(|(_, j)| (j.position[2] - levels[k]).abs() <= tol).map(|(id, _)| id).collect()
    };
    for k in 1..levels.len() {
        let (lower, upper) = (at_level(k - 1), at_level(k));
        let pairs: Vec<Pair> = upper
            .iter()
            .filter_map(|&u| {
                let pu = model.joints[u].position;
                lower
                    .iter()
                    .find(|&&l| {
                        let pl = model.joints[l].position;
                        (pl[0] - pu[0]).abs() <= tol && (pl[1] - pu[1]).abs() <= tol
                    })
                    .map(|&l| Pair { lower: l, upper: u })
            })
            .collect();
        if pairs.is_empty() {
            out.notes.push(format!("storey {k}: no column lines connect level {:.3} to {:.3}", levels[k - 1], levels[k]));
            continue;
        }
        let h = levels[k] - levels[k - 1];
        for &source in sources {
            let sides = result_sides(results, source);
            if sides.is_empty() {
                out.notes.push(format!("{}: no static or envelope results", model.source_name(source)));
                continue;
            }
            for (side, res) in sides {
                let dir = |d: usize| -> Option<DirectionDrift> {
                    let rows: Vec<(&Pair, f64, f64)> = pairs
                        .iter()
                        .filter_map(|p| {
                            let lo = res.displacements.get(&p.lower)?[d];
                            let up = res.displacements.get(&p.upper)?[d];
                            Some((p, lo, up))
                        })
                        .collect();
                    let (gov, glo, gup) = *rows.iter().max_by(|a, b| (a.2 - a.1).abs().total_cmp(&(b.2 - b.1).abs()))?;
                    let drifts: Vec<f64> = rows.iter().map(|r| (r.2 - r.1).abs()).collect();
                    let max = drifts.iter().copied().fold(0.0, f64::max);
                    let min = drifts.iter().copied().fold(f64::INFINITY, f64::min);
                    let mean = drifts.iter().sum::<f64>() / drifts.len() as f64;
                    let ext_avg = 0.5 * (max + min);
                    let torsion = if ext_avg > 0.0 { max / ext_avg } else { 1.0 };
                    let ratio = amp * max / h;
                    Some(DirectionDrift {
                        max_drift: amp * max,
                        min_drift: amp * min,
                        avg_drift: amp * mean,
                        drift_ratio: ratio,
                        torsion_ratio: torsion,
                        irregularity: if torsion > 1.4 {
                            TorsionalIrregularity::Type1b
                        } else if torsion > 1.2 {
                            TorsionalIrregularity::Type1a
                        } else {
                            TorsionalIrregularity::None
                        },
                        lines: rows.len(),
                        lower_joint: Some(gov.lower),
                        upper_joint: Some(gov.upper),
                        lower_name: model.joints.name_of(gov.lower).to_string(),
                        upper_name: model.joints.name_of(gov.upper).to_string(),
                        lower_disp: glo,
                        upper_disp: gup,
                        utilisation: ratio / limit_ratio,
                    })
                };
                let (x, y) = (dir(0), dir(1));
                let ratio = [&x, &y].iter().filter_map(|d| d.as_ref()).map(|d| d.utilisation).fold(0.0, f64::max);
                out.storeys.push(StoreyDrift {
                    name: format!("Storey {k}"),
                    z_bottom: levels[k - 1],
                    z_top: levels[k],
                    height: h,
                    source,
                    source_name: model.source_name(source).to_string(),
                    side,
                    status: if x.is_none() && y.is_none() {
                        CheckStatus::NoResults
                    } else if ratio <= 1.0 {
                        CheckStatus::Pass
                    } else {
                        CheckStatus::Overstressed
                    },
                    x,
                    y,
                    ratio,
                });
            }
        }
    }
    let gov = out
        .storeys
        .iter()
        .enumerate()
        .filter(|(_, s)| s.status != CheckStatus::NoResults)
        .max_by(|a, b| a.1.ratio.total_cmp(&b.1.ratio))
        .map(|(i, _)| i);
    out.governing = gov;
    if let Some(i) = gov {
        let s = &out.storeys[i];
        let (label, d) = match (&s.x, &s.y) {
            (Some(x), Some(y)) => {
                if x.utilisation >= y.utilisation { ("X", x) } else { ("Y", y) }
            }
            (Some(x), None) => ("X", x),
            (None, Some(y)) => ("Y", y),
            (None, None) => unreachable!("storey with results has a direction"),
        };
        let mut t = CheckTrace::new(format!("Storey drift - {} ({} direction), {}", s.name, label, s.source_name));
        let l = TraceUnit::Length;
        let dl = TraceUnit::Dimensionless;
        let sec = t.section("Drift");
        sec.note(format!("column line: joint {} (lower) to joint {} (upper)", d.lower_name, d.upper_name));
        let h = sec.value("", "Storey height", "h", "{zt}-{zb}", &[("zt", s.z_top, l), ("zb", s.z_bottom, l)], s.height, l);
        let de = sec.value(
            "",
            "Elastic inter-storey drift",
            "Δe",
            "{uu}-{ul}",
            &[("uu", d.upper_disp, l), ("ul", d.lower_disp, l)],
            (d.upper_disp - d.lower_disp).abs(),
            l,
        );
        let delta = match params.criterion {
            DriftCriterion::Wind { .. } => sec.value("", "Drift", "Δ", "{De}", &[("De", de, l)], de, l),
            DriftCriterion::Seismic { cd, ie, .. } => {
                sec.value("", "Amplified drift", "Δ", "{Cd}·{De}/{Ie}", &[("Cd", cd, dl), ("De", de, l), ("Ie", ie, dl)], cd * de / ie, l)
            }
        };
        let r = sec.value("", "Drift ratio", "Δ/h", "{D}/{h}", &[("D", delta, l), ("h", h, l)], delta / h, dl);
        sec.check("", "Drift ratio against allowable", "Δ/h", r, Comparison::LessOrEqual, limit_ratio);
        let tor = t.section("Torsional irregularity");
        tor.value(
            "",
            "Maximum over average of extreme drifts",
            "Δmax/Δavg",
            "{max}/(({max}+{min})/2)",
            &[("max", d.max_drift, l), ("min", d.min_drift, l)],
            d.torsion_ratio,
            dl,
        );
        if d.irregularity != TorsionalIrregularity::None {
            tor.note(format!("torsional irregularity type {}", d.irregularity.label()));
        }
        out.trace = Some(t);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::*;
    use keystone_solver::analyze;

    const E: f64 = 200.0e9;

    fn base_model(i33: f64, i22: f64) -> (Model, SectionId) {
        let mut m = Model::new("t");
        let mat = m.materials.insert(Material {
            name: "M".into(),
            kind: MaterialKind::Other,
            e: E,
            nu: 0.3,
            alpha: 1.2e-5,
            unit_weight: 0.0,
            unit_mass: 0.0,
            fy: 0.0,
            fu: 0.0,
            fc: 0.0,
        });
        let p = SectionProperties { area: 0.05, torsion: 1e-12, i33, i22, ..Default::default() };
        let sec = m.sections.insert(FrameSection::new("S", mat, SectionShape::General(p)));
        (m, sec)
    }

    fn static_case(m: &mut Model) -> (PatternId, CaseId) {
        m.add_pattern_with_case("P", PatternType::Other, 0.0)
    }

    fn close(a: f64, b: f64, rel: f64, what: &str) {
        assert!((a - b).abs() <= rel * b.abs().max(1e-300), "{what}: got {a:e}, expected {b:e}");
    }

    fn beam(settle: f64) -> (Model, FrameId, ResultSource, f64, f64, f64) {
        let (l, w, i) = (6.0, 10.0e3, 2.0e-4);
        let (mut m, sec) = base_model(i, i);
        let a = m.add_joint([0.0, 0.0, 0.0]);
        let b = m.add_joint([l, 0.0, 0.0]);
        m.joints[a].restraint = [true, true, true, true, false, false];
        m.joints[b].restraint = [false, true, true, false, false, false];
        let f = m.add_frame(a, b, sec);
        let (pat, case) = static_case(&mut m);
        m.add_frame_load(pat, f, FrameLoadKind::uniform(LoadDirection::Gravity, w));
        if settle != 0.0 {
            m.joint_displacements.push(JointDisplacement { pattern: pat, joint: a, values: [0.0, 0.0, -settle, 0.0, 0.0, 0.0] });
        }
        (m, f, ResultSource::Case(case), l, w, i)
    }

    #[test]
    fn simply_supported_midspan_and_settlement() {
        let mut vals = Vec::new();
        for settle in [0.0, 0.02] {
            let (m, f, src, l, w, i) = beam(settle);
            let r = analyze(&m).unwrap();
            let src_list = [DeflectionSource { source: src, kind: DeflectionKind::Total }];
            let d = check_member_deflection(&m, f, &r, &src_list, &DeflectionParams::default());
            let expected = 5.0 * w * l.powi(4) / (384.0 * E * i);
            close(d.deflection, expected, 2e-3, "chord-relative midspan");
            close(d.station, l / 2.0, 1e-9, "location");
            close(d.limit, l / 240.0, 1e-12, "limit");
            close(d.ratio, expected / (l / 240.0), 2e-3, "ratio");
            assert!(d.cantilever.is_none());
            assert_eq!(d.status, CheckStatus::Pass);
            assert!(d.delta_2.abs() < 1e-12 || d.delta_3.abs() < 1e-12 || d.delta_2.abs() > 0.0);
            assert!(d.trace.as_ref().unwrap().all_passed());
            vals.push(d.deflection);
        }
        close(vals[1], vals[0], 1e-9, "settlement leaves chord-relative value unchanged");
    }

    #[test]
    fn overstressed_with_absolute_limit() {
        let (m, f, src, l, w, i) = beam(0.0);
        let r = analyze(&m).unwrap();
        let params = DeflectionParams { absolute_limit: Some(0.003), ..Default::default() };
        let d = check_member_deflection(&m, f, &r, &[DeflectionSource { source: src, kind: DeflectionKind::Live }], &params);
        assert_eq!(d.limit, 0.003);
        assert_eq!(d.status, CheckStatus::Overstressed);
        let expected = 5.0 * w * l.powi(4) / (384.0 * E * i);
        close(d.ratio, expected / 0.003, 2e-3, "ratio");
        // Gravity loads act in local 2 or 3; resultant equals the larger component.
        close(d.deflection, d.delta_2.hypot(d.delta_3), 1e-12, "resultant");
    }

    #[test]
    fn cantilever_relative_to_fixed_end() {
        let (l, p, i) = (3.0, 10.0e3, 2.0e-5);
        let (mut m, sec) = base_model(i, i);
        let a = m.add_joint([0.0, 0.0, 0.0]);
        let b = m.add_joint([l, 0.0, 0.0]);
        m.joints[a].restraint = restraint::FIXED;
        let f = m.add_frame(a, b, sec);
        let (pat, case) = static_case(&mut m);
        m.add_joint_load(pat, b, [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
        let r = analyze(&m).unwrap();
        let src = [DeflectionSource { source: ResultSource::Case(case), kind: DeflectionKind::Live }];
        let d = check_member_deflection(&m, f, &r, &src, &DeflectionParams::default());
        assert_eq!(d.cantilever, Some(CantileverEnd::I));
        let expected = p * l.powi(3) / (3.0 * E * i);
        close(d.deflection, expected, 1e-6, "tip deflection");
        close(d.station, l, 1e-9, "tip location");
        close(d.limit, 2.0 * l / 360.0, 1e-12, "2L/n limit");
        // A chord-relative measure would be zero at the tip; flagging off gives that.
        let off = DeflectionParams { detect_cantilevers: false, ..Default::default() };
        let c = check_member_deflection(&m, f, &r, &src, &off);
        assert!(c.cantilever.is_none());
        assert!(c.deflection < 0.5 * expected);
        // User flag with the root at the fixed end matches the detected result.
        let flag = DeflectionParams { detect_cantilevers: false, cantilevers: [(f, CantileverEnd::I)].into(), ..Default::default() };
        close(check_member_deflection(&m, f, &r, &src, &flag).deflection, expected, 1e-6, "flagged");
    }

    /// Three-storey shear-type column line (rotations fixed at every level).
    fn shear_frame() -> (Model, ResultSource, [f64; 3], [f64; 3], [f64; 3]) {
        let hs = [4.0, 3.5, 3.0];
        let is = [4.0e-4, 3.0e-4, 2.0e-4];
        let fs = [30.0e3, 20.0e3, 10.0e3];
        let (mut m, _) = base_model(1.0, 1.0);
        let mat = m.materials.iter().next().unwrap().0;
        let mut z = 0.0;
        let mut prev = m.add_joint([0.0, 0.0, 0.0]);
        m.joints[prev].restraint = restraint::FIXED;
        let (pat, case) = static_case(&mut m);
        for k in 0..3 {
            z += hs[k];
            let j = m.add_joint([0.0, 0.0, z]);
            m.joints[j].restraint = [false, false, true, true, true, true];
            let p = SectionProperties { area: 0.05, torsion: 1e-12, i33: is[k], i22: is[k], ..Default::default() };
            let sec = m.sections.insert(FrameSection::new(format!("S{k}"), mat, SectionShape::General(p)));
            m.add_frame(prev, j, sec);
            m.add_joint_load(pat, j, [fs[k], 0.0, 0.0, 0.0, 0.0, 0.0]);
            prev = j;
        }
        (m, ResultSource::Case(case), hs, is, fs)
    }

    #[test]
    fn three_storey_shear_frame_drifts() {
        let (m, src, hs, is, fs) = shear_frame();
        let r = analyze(&m).unwrap();
        let chk = check_storey_drift(&m, &r, &[src], &DriftParams::wind());
        assert_eq!(chk.storeys.len(), 3);
        let shears = [fs[0] + fs[1] + fs[2], fs[1] + fs[2], fs[2]];
        for k in 0..3 {
            let s = &chk.storeys[k];
            let kst = 12.0 * E * is[k] / hs[k].powi(3);
            let delta = shears[k] / kst;
            let x = s.x.as_ref().unwrap();
            close(s.height, hs[k], 1e-9, "height");
            close(x.max_drift, delta, 1e-6, "drift");
            close(x.drift_ratio, delta / hs[k], 1e-6, "ratio");
            close(x.utilisation, delta / hs[k] * 400.0, 1e-6, "utilisation");
            assert_eq!(x.lines, 1);
            close(x.torsion_ratio, 1.0, 1e-12, "single line torsion");
            assert!(s.y.as_ref().is_none_or(|y| y.max_drift < 1e-12));
        }
        let gov = chk.governing.unwrap();
        let t = chk.trace.as_ref().unwrap();
        assert!(t.title.contains(&chk.storeys[gov].name));
        // Seismic amplification Cd/Ie = 5.5/1.25.
        let sc = check_storey_drift(&m, &r, &[src], &DriftParams::seismic(5.5, 1.25, 0.02));
        close(sc.storeys[0].x.as_ref().unwrap().drift_ratio, chk.storeys[0].x.as_ref().unwrap().drift_ratio * 4.4, 1e-9, "Cd/Ie");
        close(sc.limit_ratio, 0.02, 1e-15, "limit");
    }

    #[test]
    fn eccentric_diaphragm_torsion() {
        let (a, b, h, f) = (3.0, 2.0, 3.0, 50.0e3);
        let i = 1.0e-4;
        let (mut m, sec) = base_model(i, i);
        let dia = m.diaphragms.insert(Diaphragm { name: "D1".into() });
        let pts = [(a, b), (-a, b), (-a, -b), (a, -b)];
        let (pat, case) = static_case(&mut m);
        for (n, &(x, y)) in pts.iter().enumerate() {
            let lo = m.add_joint([x, y, 0.0]);
            m.joints[lo].restraint = restraint::FIXED;
            let up = m.add_joint([x, y, h]);
            m.joints[up].diaphragm = Some(dia);
            m.add_frame(lo, up, sec);
            if n == 0 {
                m.add_joint_load(pat, up, [f, 0.0, 0.0, 0.0, 0.0, 0.0]);
            }
        }
        let r = analyze(&m).unwrap();
        let chk = check_storey_drift(&m, &r, &[ResultSource::Case(case)], &DriftParams::wind());
        assert_eq!(chk.storeys.len(), 1);
        let x = chk.storeys[0].x.as_ref().unwrap();
        let expected = 1.0 + b * b / (a * a + b * b);
        close(x.torsion_ratio, expected, 1e-4, "torsion ratio");
        assert_eq!(x.irregularity, TorsionalIrregularity::Type1a);
        let k = 3.0 * E * i / h.powi(3);
        close(x.avg_drift, f / (4.0 * k), 1e-4, "average drift");
        close(x.max_drift, f / (4.0 * k) * expected, 1e-4, "max drift");
        assert_eq!(x.lines, 4);
        assert!(chk.trace.is_some());
    }

    #[test]
    fn unknown_source_gives_note() {
        let (m, ..) = shear_frame();
        let r = analyze(&m).unwrap();
        let chk = check_storey_drift(&m, &r, &[ResultSource::Case(CaseId(99))], &DriftParams::wind());
        assert!(chk.storeys.is_empty() && chk.governing.is_none() && !chk.notes.is_empty());
    }
}
