//! Member deflection relative to the chord.

use crate::common::status::{CheckStatus, EnvelopeSide};
use crate::common::trace::{CheckTrace, Comparison, TraceUnit};
use keystone_core::{FrameId, JointId, Model, ResultSource};
use keystone_solver::elements::frame::local_axes;
use keystone_solver::AnalysisResults;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

use super::result_sides;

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
    let Some(rot) = local_axes(pi, pj, frame.local_angle(pi, pj)) else {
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
