//! Member check driver: evaluates every output station of every requested
//! result source and reports the governing demand/capacity ratio. The
//! driver is shared by AISC 360-16 and AISC 360-22 ([`Spec`]); the public
//! functions without an edition argument check to AISC 360-16.

use crate::steel::aisc360::angles::{AngleMember, angle_axes, h2_interaction, h2_interaction_with};
use crate::steel::aisc360::compression::{BracingOffset, cross_section_strength};
use crate::steel::aisc360::edition::Spec;
use crate::steel::aisc360::interaction::{
    Interaction, cb_for_segment, cb_for_segment_with, h1_interaction, h1_interaction_with,
};
use crate::common::settings::SteelDesignSettings;
use crate::steel::aisc360::params::{DesignMethod, InteractionMethod, SteelDesignParams};
use crate::steel::aisc360::torsion::{
    OpenSection, TorsionAtPoint, TorsionalStrength, TwistAt, h3_interaction_with, hss_torsional_strength_with, is_hss,
    open_section, open_torsion_check_with, twist_derivatives,
};
use crate::steel::aisc360::h2::h2_general_with;
use crate::steel::aisc360::classify::Classification;
use crate::steel::section::{SteelSection, SteelShape};
use crate::steel::segments_at;
use crate::common::status::{CheckStatus, EnvelopeSide};
use crate::steel::aisc360::{
    BendingAxis, CompressionStrength, FlexureStrength, MomentSense, ShearStrength,
    TensionStrength, Tr, compression_with, flexure_with, shear_with,
    tension_with,
};
use crate::common::dispatch::Traces;
use crate::common::trace::{CheckTrace, TraceUnit};
use rayon::prelude::*;
use keystone_core::{FrameId, MaterialKind, Model, ResultSource};
use keystone_solver::{AnalysisResults, FrameResult};
use serde::Serialize;
use std::collections::BTreeMap;

use TraceUnit as U;

/// Location and demand at which the governing ratio occurred.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GoverningPoint {
    pub source: ResultSource,
    pub side: EnvelopeSide,
    /// Distance from joint i, m.
    pub station: f64,
    /// Index of the station in the frame's output stations (for [`trace_frame_at`]).
    pub station_index: usize,
    /// Equation of the governing ratio ("H1-1a", "H1-1b", or a shear equation).
    pub equation: String,
    /// Demands [P, V2, V3, T, M2, M3] at the station.
    pub forces: [f64; 6],
    pub interaction: Interaction,
    /// Vr2 / Vc2 and Vr3 / Vc3.
    pub shear_2: f64,
    pub shear_3: f64,
    /// Torsion at the point (only when the torsion check is on, H3).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub torsion: Option<TorsionAtPoint>,
}

/// Strengths at the governing point.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemberCapacity {
    pub tension: TensionStrength,
    pub compression: CompressionStrength,
    pub flexure_33: FlexureStrength,
    pub flexure_22: FlexureStrength,
    pub shear_2: ShearStrength,
    pub shear_3: ShearStrength,
    /// HSS torsional strength (H3.1), when torsion is checked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub torsion: Option<TorsionalStrength>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemberCheck {
    pub frame: FrameId,
    pub frame_name: String,
    pub section_name: String,
    pub length: f64,
    pub method: DesignMethod,
    pub status: CheckStatus,
    /// Governing demand/capacity ratio over all stations and sources (0 when not checked).
    pub ratio: f64,
    /// Largest H1 interaction value and largest shear ratios over all stations.
    pub max_interaction: f64,
    pub max_shear_2: f64,
    pub max_shear_3: f64,
    /// Largest torsion ratio over all stations (H3; 0 when torsion is not checked).
    #[serde(skip_serializing_if = "is_zero")]
    pub max_torsion: f64,
    pub governing: Option<GoverningPoint>,
    pub classification: Option<Classification>,
    pub capacity: Option<MemberCapacity>,
    pub notes: Vec<String>,
    /// Step-by-step calculation at the governing station and result source
    /// (None when the member was not checked).
    pub trace: Option<CheckTrace>,
}

impl MemberCheck {
    fn empty(model: &Model, frame: FrameId, method: DesignMethod) -> Self {
        let f = model.frames.get(frame);
        Self {
            frame,
            frame_name: f.map(|f| f.name.clone()).unwrap_or_default(),
            section_name: f
                .and_then(|f| model.sections.get(f.section))
                .map(|s| s.name.clone())
                .unwrap_or_default(),
            length: if f.is_some() {
                model.frame_length(frame)
            } else {
                0.0
            },
            method,
            status: CheckStatus::NoResults,
            ratio: 0.0,
            max_interaction: 0.0,
            max_shear_2: 0.0,
            max_shear_3: 0.0,
            max_torsion: 0.0,
            governing: None,
            classification: None,
            capacity: None,
            notes: Vec::new(),
            trace: None,
        }
    }

    fn unsupported(mut self, reason: impl Into<String>) -> Self {
        self.status = CheckStatus::NotSupported(reason.into());
        self
    }

    pub fn passes(&self) -> bool {
        self.status == CheckStatus::Pass
    }
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// Stations of `fr` that lie at a point load or point moment of the frame,
/// where the torque diagram may jump (the analysis reports the value just
/// past the load there).
fn point_load_stations(model: &Model, frame: FrameId, stations: &[f64], length: f64) -> Vec<bool> {
    use keystone_core::FrameLoadKind;
    let pos: Vec<f64> = model
        .frame_loads
        .iter()
        .filter(|l| l.frame == frame)
        .filter_map(|l| {
            let kind = if l.absolute { l.relative_kind(length) } else { l.kind.clone() };
            match kind {
                FrameLoadKind::Point { at, .. } | FrameLoadKind::PointMoment { at, .. } => Some(at.clamp(0.0, 1.0) * length),
                _ => None,
            }
        })
        .collect();
    let tol = 1e-9 * length.max(1.0);
    stations.iter().map(|&x| x > tol && pos.iter().any(|&p| (p - x).abs() <= tol)).collect()
}

/// Twist derivatives along `fr` for the open-section torsion check.
fn twist_along(model: &Model, frame: FrameId, sec: &SteelSection, os: &OpenSection, params: &SteelDesignParams, fr: &FrameResult, length: f64) -> Vec<TwistAt> {
    let torques: Vec<f64> = fr.forces.iter().map(|f| f[3]).collect();
    let jumps = point_load_stations(model, frame, &fr.stations, length);
    let ecw = if os.warping { sec.e * sec.cw } else { 0.0 };
    twist_derivatives(&fr.stations, &torques, &jumps, length, sec.g * sec.props.torsion, ecw, params.warping)
}

/// Whether the member carries torsion in `fr` (the open-section H3.3
/// stresses are checked only then).
fn has_torque(sec: &SteelSection, fr: &FrameResult) -> bool {
    let scale = sec.fy * sec.props.s33.max(sec.props.s22);
    fr.forces.iter().any(|f| f[3].abs() > 1e-9 * scale)
}

/// Smallest flexural strength about `axis` over the bracing segments
/// containing `x`, with the index of the segment that gives it (the first one
/// on a tie). `m_point` is the moment at the point; with the moment diagram it
/// gives the sense of bending for shapes whose strength depends on it.
#[allow(clippy::too_many_arguments)]
fn flexure_at(
    sec: &SteelSection,
    class: &Classification,
    axis: BendingAxis,
    params: &SteelDesignParams,
    segments: &[(f64, f64)],
    stations: &[f64],
    moments: &[f64],
    m_point: f64,
    spec: Spec,
) -> (FlexureStrength, usize) {
    segments
        .iter()
        .map(|&(a, b)| {
            let cb = params
                .cb
                .unwrap_or_else(|| cb_for_segment(stations, moments, a, b));
            let sense = MomentSense::of_segment(stations, moments, a, b, m_point);
            flexure_with(sec, class, axis, b - a, cb, params.method, sense, &mut Tr::off_in(spec))
                .expect("flexure scope verified up front")
        })
        .enumerate()
        .min_by(|p, q| p.1.available.total_cmp(&q.1.available))
        .map(|(k, f)| (f, k))
        .expect("at least one segment")
}

/// Static result of `frame_id` for one side of a result source. A source
/// without an envelope (a static case) has the same result on both sides.
fn frame_result(
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
    frame_id: FrameId,
) -> Option<(&FrameResult, bool)> {
    let (max, min) = results.envelope(source)?;
    let enveloped = !std::ptr::eq(max, min);
    let r = match side {
        EnvelopeSide::Max => max,
        EnvelopeSide::Min => min,
    };
    r.frames.get(&frame_id).map(|fr| (fr, enveloped))
}

/// Moment diagrams used for flexure: (M3, M2) for most shapes, the principal
/// moments (Mw, Mz) for single angles.
fn design_moments(sec: &SteelSection, fr: &FrameResult) -> (Vec<f64>, Vec<f64>) {
    let m3: Vec<f64> = fr.forces.iter().map(|f| f[5]).collect();
    let m2: Vec<f64> = fr.forces.iter().map(|f| f[4]).collect();
    match angle_axes(sec) {
        Some(ax) => fr.forces.iter().map(|f| ax.principal_moments(f[4], f[5])).unzip(),
        None => (m3, m2),
    }
}

/// Effective lengths (Lc33, Lc22, Lb, Lcz) of a member of `length`. With the
/// direct analysis method K = 1 for flexural buckling (AISC 360-16 C3).
fn effective_lengths(model: &Model, params: &SteelDesignParams, length: f64) -> (f64, f64, f64, f64) {
    let dam = model.options.direct_analysis().is_some();
    let (k33, k22) = if dam { (1.0, 1.0) } else { (params.k33, params.k22) };
    let lb = params.unbraced_length_ratio_ltb * length;
    (
        k33 * params.unbraced_length_ratio_major * length,
        k22 * params.unbraced_length_ratio_minor * length,
        lb,
        params.kz * lb,
    )
}

/// The E5 description of a single angle member.
fn angle_member(params: &SteelDesignParams, length: f64) -> AngleMember {
    AngleMember { length, mode: params.angle_compression, leg: params.angle_connected_leg, connectors: params.connectors }
}

/// The lateral bracing offset of E4(d)/(e) (AISC 360-22).
fn bracing_offset(params: &SteelDesignParams) -> BracingOffset {
    BracingOffset { ya: params.bracing_offset_minor, xa: params.bracing_offset_major }
}

/// The steel section of a frame, or why the frame cannot be checked.
fn steel_section(
    model: &Model,
    frame_id: FrameId,
    params: &SteelDesignParams,
) -> Result<SteelSection, String> {
    let frame = model.frames.get(frame_id).ok_or("frame does not exist")?;
    params
        .validate()
        .map_err(|e| format!("invalid design parameters: {e}"))?;
    let section = model
        .sections
        .get(frame.section)
        .ok_or("frame section is missing")?;
    let material = model
        .materials
        .get(section.material)
        .ok_or("section material is missing")?;
    if material.kind != MaterialKind::Steel {
        return Err(format!("material '{}' is not steel", material.name));
    }
    if section.is_tapered() {
        return Err(crate::common::tapered_refusal(section, "steel code check"));
    }
    if model.frame_is_curved(frame_id) {
        return Err(crate::common::curved_refusal(frame, "steel code check"));
    }
    SteelSection::new(&section.shape, material)
}

/// Checks one frame for the given result sources to AISC 360-16. Both
/// sides of each envelope are evaluated at every output station.
pub fn check_frame(
    model: &Model,
    frame_id: FrameId,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &SteelDesignParams,
) -> MemberCheck {
    check_frame_with(model, frame_id, results, combos, params, Traces::Keep, Spec::V16)
}

/// C2.3 Pns of one steel section for τb of the direct analysis method:
/// `Some(Fy·Ae)` for a slender-element section whose Ae is below Ag, `None`
/// where Pns = Fy·Ag (what the analysis takes by itself) or the section is
/// not one the AISC 360 checks support. Both editions define
/// Pns = Fy·Ag for nonslender-element and Fy·Ae for slender-element
/// sections with Ae of Section E7 (360-16 C2.3(b)); 360-22 states that Ae is
/// evaluated at Fn = Fy, which is taken for 360-16 too (the cross-section
/// strength, independent of member buckling).
fn slender_pns(sec: &SteelSection, class: &Classification) -> Option<f64> {
    if !class.has_slender_compression_element() {
        return None;
    }
    let pns = cross_section_strength(sec, class).ok()?;
    (pns < sec.fy * sec.area() * (1.0 - 1e-6)).then_some(pns)
}

/// The axial yield strengths Pns the analysis takes for τb (AISC 360 C2.3,
/// see [`slender_pns`]) for the steel frames with slender-element sections,
/// to pass as `keystone_solver::AnalysisInputs::pns`. Empty unless the model
/// uses the direct analysis method with an iterated τb.
pub fn direct_analysis_pns(model: &Model) -> BTreeMap<FrameId, f64> {
    let mut out = BTreeMap::new();
    let Some(dam) = model.options.direct_analysis() else { return out };
    if dam.tau_b != keystone_core::TauB::Iterate {
        return out;
    }
    let mut by_section: BTreeMap<keystone_core::SectionId, Option<f64>> = BTreeMap::new();
    for (id, frame) in model.frames.iter() {
        let pns = *by_section.entry(frame.section).or_insert_with(|| {
            let section = model.sections.get(frame.section).filter(|s| !s.is_tapered())?;
            let material = model.materials.get(section.material).filter(|m| m.kind == MaterialKind::Steel)?;
            let sec = SteelSection::new(&section.shape, material).ok()?;
            slender_pns(&sec, &sec.classify())
        });
        if let Some(pns) = pns {
            out.insert(id, pns);
        }
    }
    out
}

/// The C2.3 note for a slender-element section designed with the direct
/// analysis method and an iterated τb: Pns = Fy·Ae (E7 at Fn = Fy).
fn pns_note(model: &Model, sec: &SteelSection, class: &Classification) -> Option<String> {
    let dam = model.options.direct_analysis()?;
    if dam.tau_b != keystone_core::TauB::Iterate {
        return None;
    }
    let pns = slender_pns(sec, class)?;
    Some(format!(
        "C2.3: Pns = Fy·Ae = {:.1} kN for this slender-element section (Ae of E7 at Fn = Fy; Fy·Ag = {:.1} kN), \
         the value the analysis takes for τb",
        pns / 1e3,
        sec.fy * sec.area() / 1e3
    ))
}

/// [`check_frame`] to the edition `spec`, building the calculation record of
/// the governing point or not.
pub(crate) fn check_frame_with(
    model: &Model,
    frame_id: FrameId,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &SteelDesignParams,
    traces: Traces,
    spec: Spec,
) -> MemberCheck {
    let mut out = MemberCheck::empty(model, frame_id, params.method);
    let sec = match steel_section(model, frame_id, params) {
        Ok(s) => s,
        Err(e) => return out.unsupported(e),
    };
    let class = sec.classify();
    out.classification = Some(class.clone());

    let length = out.length;
    let (lc33, lc22, lb, lcz) = effective_lengths(model, params, length);
    let method = params.method;
    if model.options.direct_analysis().is_some() {
        out.notes.push("direct analysis method: K = 1 for flexural buckling (C3)".into());
    }
    out.notes.extend(pns_note(model, &sec, &class));

    // Member-level strengths that do not depend on the station.
    let member = angle_member(params, length);
    let off = || Tr::off_in(spec);
    let comp = match compression_with(&sec, &class, lc33, lc22, lcz, method, Some(member), bracing_offset(params), &mut off()) {
        Ok(c) => c,
        Err(e) => return out.unsupported(e),
    };
    for axis in [BendingAxis::Axis33, BendingAxis::Axis22] {
        if let Err(e) = flexure_with(&sec, &class, axis, lb.min(length), 1.0, method, MomentSense::UNKNOWN, &mut off()) {
            return out.unsupported(e);
        }
    }
    let tens = tension_with(&sec, params.net_area_ratio, params.shear_lag_factor, method, &mut off());
    let single_angle = matches!(sec.shape, SteelShape::Angle { .. });
    let shear_2 = shear_with(&sec, BendingAxis::Axis33, length, method, &mut off());
    let shear_3 = shear_with(&sec, BendingAxis::Axis22, length, method, &mut off());
    if let Some(b) = comp.built_up.filter(|b| !b.spacing_ok()) {
        out.notes.push(format!(
            "E6.2(a): a/ri = {:.1} of each angle between connectors exceeds 3/4 of the governing slenderness ({:.1})",
            b.a_ri, b.a_ri_limit
        ));
    }
    // Torsion (H3): the HSS strength of H3.1, or the open-section data of H3.3.
    let torsion_hss = if params.torsion && is_hss(&sec) {
        match hss_torsional_strength_with(&sec, length, method, &mut off()) {
            Ok(t) => Some(t),
            Err(e) => return out.unsupported(e),
        }
    } else {
        None
    };
    let open = (params.torsion && !is_hss(&sec)).then(|| open_section(&sec));
    let use_h2 = !single_angle && params.interaction == InteractionMethod::H2;

    let mut any_compression = false;
    let mut best: Option<(f64, GoverningPoint, FlexureStrength, FlexureStrength)> = None;
    for &source in combos {
        let Some((max, min)) = results.envelope(source) else {
            out.notes.push(format!(
                "{}: no static or envelope results",
                model.source_name(source)
            ));
            continue;
        };
        let sides: Vec<(EnvelopeSide, &FrameResult)> = if std::ptr::eq(max, min) {
            max.frames
                .get(&frame_id)
                .map(|r| vec![(EnvelopeSide::Max, r)])
                .unwrap_or_default()
        } else {
            [(EnvelopeSide::Max, max), (EnvelopeSide::Min, min)]
                .into_iter()
                .filter_map(|(s, r)| r.frames.get(&frame_id).map(|fr| (s, fr)))
                .collect()
        };
        for (side, fr) in sides {
            let (m3, m2) = design_moments(&sec, fr);
            let twist = open.as_ref().filter(|_| has_torque(&sec, fr)).map(|os| twist_along(model, frame_id, &sec, os, params, fr, length));
            for (index, (&x, forces)) in fr.stations.iter().zip(&fr.forces).enumerate() {
                let segs = segments_at(x, length, lb);
                let (f33, _) = flexure_at(
                    &sec,
                    &class,
                    BendingAxis::Axis33,
                    params,
                    &segs,
                    &fr.stations,
                    &m3,
                    m3[index],
                    spec,
                );
                let (f22, _) = flexure_at(
                    &sec,
                    &class,
                    BendingAxis::Axis22,
                    params,
                    &segs,
                    &fr.stations,
                    &m2,
                    m2[index],
                    spec,
                );
                let p = forces[0];
                let pc = if p < 0.0 {
                    any_compression = true;
                    comp.available
                } else {
                    tens.available
                };
                let mut inter = if single_angle {
                    h2_interaction(&sec, p, pc, m3[index], f33.available, m2[index], f22.available)
                } else if use_h2 {
                    h2_general_with(&sec, p, pc, forces[5], f33.available, forces[4], f22.available, &mut off())
                } else {
                    h1_interaction(p, pc, forces[5], f33.available, forces[4], f22.available)
                };
                let v2 = forces[1].abs() / shear_2.available;
                let v3 = forces[2].abs() / shear_3.available;
                let mut torsion = None;
                let mut open_ratio = None;
                if let Some(ts) = &torsion_hss {
                    let t_abs = forces[3].abs();
                    let h3 = h3_interaction_with(inter.axial, inter.flexure_33, inter.flexure_22, v2, v3, t_abs, ts.available, &mut off());
                    let t_ratio = t_abs / ts.available;
                    out.max_torsion = out.max_torsion.max(t_ratio);
                    torsion = Some(TorsionAtPoint {
                        tr: t_abs,
                        normal: t_ratio,
                        shear: 0.0,
                        ratio: h3.map_or(0.0, |h| h.ratio),
                        equation: if h3.is_some() { "H3-6" } else { "H3.2" },
                    });
                    if let Some(h3) = h3 {
                        inter = h3;
                    }
                }
                if let (Some(os), Some(tw)) = (&open, &twist) {
                    let oc = open_torsion_check_with(&sec, os, *forces, tw[index], f33.nominal, method, &mut off());
                    out.max_torsion = out.max_torsion.max(oc.ratio);
                    torsion = Some(TorsionAtPoint { tr: forces[3].abs(), normal: oc.normal_ratio, shear: oc.shear_ratio, ratio: oc.ratio, equation: oc.equation });
                    open_ratio = Some((oc.ratio, oc.equation));
                }
                out.max_interaction = out.max_interaction.max(inter.ratio);
                out.max_shear_2 = out.max_shear_2.max(v2);
                out.max_shear_3 = out.max_shear_3.max(v3);
                let (mut ratio, mut equation) = if inter.ratio >= v2 && inter.ratio >= v3 {
                    (inter.ratio, inter.equation.to_string())
                } else if v2 >= v3 {
                    (v2, shear_2.equation.to_string())
                } else {
                    (v3, shear_3.equation.to_string())
                };
                if let Some((r, eq)) = open_ratio.filter(|o| o.0 > ratio) {
                    ratio = r;
                    equation = format!("{eq} torsion (H3.3)");
                }
                if best.as_ref().is_none_or(|b| ratio > b.0) {
                    let point = GoverningPoint {
                        source,
                        side,
                        station: x,
                        station_index: index,
                        equation,
                        forces: *forces,
                        interaction: inter,
                        shear_2: v2,
                        shear_3: v3,
                        torsion,
                    };
                    best = Some((ratio, point, f33, f22));
                }
            }
        }
    }
    let Some((ratio, point, f33, f22)) = best else {
        out.status = CheckStatus::NoResults;
        return out;
    };
    out.ratio = ratio;
    out.status = if out.ratio <= 1.0 {
        CheckStatus::Pass
    } else {
        CheckStatus::Overstressed
    };
    if any_compression {
        let kl_r = comp.slenderness_33.max(comp.slenderness_22);
        if kl_r > 200.0 {
            out.notes.push(format!(
                "compression slenderness Lc/r = {kl_r:.0} exceeds the recommended 200 (E2)"
            ));
        }
    }
    out.trace = frame_result(results, point.source, point.side, frame_id).filter(|_| traces.keep()).and_then(|(fr, env)| {
        trace_point(
            model,
            frame_id,
            &sec,
            params,
            fr,
            env,
            point.source,
            point.side,
            point.station_index,
            spec,
        )
    });
    out.governing = Some(point);
    out.capacity = Some(MemberCapacity {
        tension: tens,
        compression: comp,
        flexure_33: f33,
        flexure_22: f22,
        shear_2,
        shear_3,
        torsion: torsion_hss,
    });
    out
}

/// Calculation trace of one frame at one output station of one result
/// source and envelope side, e.g. for showing the check sheet of a station
/// other than the governing one. Returns `None` when the frame cannot be
/// checked (see [`check_frame`]) or has no result at that station. The trace
/// of the governing point equals [`MemberCheck::trace`]. AISC 360-16.
pub fn trace_frame_at(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
    station_index: usize,
    params: &SteelDesignParams,
) -> Option<CheckTrace> {
    trace_frame_at_in(model, frame, results, source, side, station_index, params, Spec::V16)
}

/// [`trace_frame_at`] to the edition `spec`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn trace_frame_at_in(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
    station_index: usize,
    params: &SteelDesignParams,
    spec: Spec,
) -> Option<CheckTrace> {
    let sec = steel_section(model, frame, params).ok()?;
    let (fr, enveloped) = frame_result(results, source, side, frame)?;
    trace_point(
        model,
        frame,
        &sec,
        params,
        fr,
        enveloped,
        source,
        side,
        station_index,
        spec,
    )
}

/// Builds the calculation trace at station `index` of `fr`. Runs the same
/// strength functions as [`check_frame`] with tracing switched on, so every
/// traced value equals the corresponding [`MemberCheck`] number.
#[allow(clippy::too_many_arguments)]
fn trace_point(
    model: &Model,
    frame_id: FrameId,
    sec: &SteelSection,
    params: &SteelDesignParams,
    fr: &FrameResult,
    enveloped: bool,
    source: ResultSource,
    side: EnvelopeSide,
    index: usize,
    spec: Spec,
) -> Option<CheckTrace> {
    let x = *fr.stations.get(index)?;
    let forces = *fr.forces.get(index)?;
    let frame = model.frames.get(frame_id)?;
    let section_name = model
        .sections
        .get(frame.section)
        .map_or("", |s| s.name.as_str());
    let length = model.frame_length(frame_id);
    let method = params.method;
    let side_label = match (enveloped, side) {
        (false, _) => "",
        (true, EnvelopeSide::Max) => " (max)",
        (true, EnvelopeSide::Min) => " (min)",
    };
    let mut t = CheckTrace::for_edition(spec.edition(), format!(
        "{} {} — frame {} ({}), {}{}, x = {:.3} m",
        spec.label(),
        method.label(),
        frame.name,
        section_name,
        model.source_name(source),
        side_label,
        x
    ));

    // Material and section.
    let s = t.section("Material and section properties");
    let mut tr = Tr::on_in(s, spec);
    if spec.is_22() {
        let material = model.sections.get(frame.section).and_then(|s| model.materials.get(s.material));
        if let Some(m) = material {
            tr.note(|| crate::steel::aisc360_22::materials::table_a3_1_note(&m.name));
        }
    }
    sec.trace_properties_with(&mut tr);
    tr.given("Member length, joint to joint", "L", length, U::Length);
    let class = sec.classify_with(&mut Tr::on_in(t.section("Local buckling classification (B4.1)"), spec));

    // Demands.
    let mut tr = Tr::on_in(t.section("Required strengths at the point"), spec);
    tr.note(|| {
        format!(
            "Forces at x = {x:.3} m from joint i of the result '{}{side_label}', taken directly \
             from the analysis (second-order effects must be included there). Signs follow \
             the analysis; the checks use magnitudes, with negative axial force meaning \
             compression.",
            model.source_name(source)
        )
    });
    let p = tr.given("Axial force", "Pr", forces[0], U::Force);
    tr.given("Moment about axis 3", "Mr33", forces[5], U::Moment);
    tr.given("Moment about axis 2", "Mr22", forces[4], U::Moment);
    let (m_a, m_b) = design_moments(sec, fr);
    let principal = angle_axes(sec);
    if let Some(ax) = principal {
        tr.note(|| {
            "Single angle: the moments are resolved onto the principal axes, Mw = M2·w2 + \
             M3·w3 and Mz = M2·z2 + M3·z3 (w, z unit vectors of the principal axes)."
                .into()
        });
        let inputs = [("Mr22", forces[4], U::Moment), ("Mr33", forces[5], U::Moment)];
        tr.value(
            "F10",
            "Moment about the major principal axis",
            "Mrw",
            &format!("{{Mr22}}·{:.4} + {{Mr33}}·{:.4}", ax.w[0], ax.w[1]),
            &inputs,
            m_a[index],
            U::Moment,
        );
        tr.value(
            "F10",
            "Moment about the minor principal axis",
            "Mrz",
            &format!("{{Mr22}}·{:.4} + {{Mr33}}·{:.4}", ax.z[0], ax.z[1]),
            &inputs,
            m_b[index],
            U::Moment,
        );
    }
    tr.given("Shear along axis 2", "Vr2", forces[1], U::Force);
    tr.given("Shear along axis 3", "Vr3", forces[2], U::Force);
    tr.given("Torsional moment", "Tr", forces[3], U::Moment);
    if params.torsion {
        tr.note(|| "Torsion is checked to Section H3 (see the torsion section below).".into());
    } else {
        tr.note(|| format!("Torsion is not part of the {} member check in Keystone (switch the torsion check on in the design parameters).", spec.label()));
    }

    // Lengths, as in check_frame.
    let (lc33, lc22, lb, lcz) = effective_lengths(model, params, length);
    let dam = model.options.direct_analysis().is_some();
    let (k33, k22) = if dam { (1.0, 1.0) } else { (params.k33, params.k22) };
    let len_in = ("L", length, U::Length);

    // Axial strength.
    let pc = if p < 0.0 {
        let mut tr = Tr::on_in(
            t.section(if principal.is_some() {
                "Axial compression strength (E3, E4, E5, E7)"
            } else {
                "Axial compression strength (E3, E4, E7)"
            }),
            spec,
        );
        if dam {
            tr.note(|| {
                "Direct analysis method (Chapter C): second-order effects and member \
                 imperfections are in the analysis, so K = 1 for flexural buckling (C3)."
                    .into()
            });
            if let Some(n) = pns_note(model, sec, &class) {
                tr.note(|| format!("{n}."));
            }
        }
        tr.value(
            "E2",
            "Effective length for buckling about axis 3",
            "Lc33",
            "{K33}·{L33/L}·{L}",
            &[
                ("K33", k33, U::Dimensionless),
                (
                    "L33/L",
                    params.unbraced_length_ratio_major,
                    U::Dimensionless,
                ),
                len_in,
            ],
            lc33,
            U::Length,
        );
        tr.value(
            "E2",
            "Effective length for buckling about axis 2",
            "Lc22",
            "{K22}·{L22/L}·{L}",
            &[
                ("K22", k22, U::Dimensionless),
                (
                    "L22/L",
                    params.unbraced_length_ratio_minor,
                    U::Dimensionless,
                ),
                len_in,
            ],
            lc22,
            U::Length,
        );
        let lb_t = tr.value(
            "E4",
            "Distance between torsional bracing points",
            "Lb",
            "{Lb/L}·{L}",
            &[
                ("Lb/L", params.unbraced_length_ratio_ltb, U::Dimensionless),
                len_in,
            ],
            lb,
            U::Length,
        );
        tr.value(
            "E4",
            "Effective length for torsional buckling",
            "Lcz",
            "{Kz}·{Lb}",
            &[("Kz", params.kz, U::Dimensionless), ("Lb", lb_t, U::Length)],
            lcz,
            U::Length,
        );
        let member = angle_member(params, length);
        let comp = compression_with(sec, &class, lc33, lc22, lcz, method, Some(member), bracing_offset(params), &mut tr).ok()?;
        let kl_r = comp.slenderness_33.max(comp.slenderness_22);
        if kl_r > 200.0 {
            tr.note(|| format!("Lc/r = {kl_r:.0} is above the recommended maximum of 200 (E2)."));
        }
        comp.available
    } else {
        let mut tr = Tr::on_in(t.section("Axial tension strength (D2)"), spec);
        if p == 0.0 {
            tr.note(|| {
                "No axial force at this point: the axial term of the interaction is zero; the \
                 tensile strength is shown for completeness."
                    .into()
            });
        }
        tension_with(sec, params.net_area_ratio, params.shear_lag_factor, method, &mut tr).available
    };

    // Flexure about both axes, for the bracing segment that governs at x.
    let mut mc = [0.0; 2];
    let mut mn = [0.0; 2];
    let headings = if principal.is_some() {
        ["Flexure about the major principal axis w (F10)", "Flexure about the minor principal axis z (F10)"]
    } else {
        ["Flexure about axis 3 (F)", "Flexure about axis 2 (F)"]
    };
    for (k, (axis, heading, moments)) in [
        (BendingAxis::Axis33, headings[0], &m_a),
        (BendingAxis::Axis22, headings[1], &m_b),
    ]
    .into_iter()
    .enumerate()
    {
        let mut tr = Tr::on_in(t.section(heading), spec);
        let segs = segments_at(x, length, lb);
        let (_, governing) = flexure_at(sec, &class, axis, params, &segs, &fr.stations, moments, moments[index], spec);
        let (a, b) = segs[governing];
        if segs.len() > 1 {
            tr.note(|| {
                "The point lies on a lateral brace; the weaker of the two adjacent segments \
                 governs."
                    .into()
            });
        }
        if !(lb > 0.0) || lb >= length * (1.0 - 1e-9) {
            tr.note(|| "No intermediate lateral bracing: one segment spans the member.".into());
        } else {
            tr.note(|| {
                format!(
                    "Lateral bracing every {:.3} of the member length; the segment containing \
                     the point is used.",
                    params.unbraced_length_ratio_ltb
                )
            });
        }
        let xa = tr.given("Start of the unbraced segment", "xa", a, U::Length);
        let xb = tr.given("End of the unbraced segment", "xb", b, U::Length);
        tr.value(
            "F1",
            "Unbraced length of the segment",
            "Lb",
            "{xb} − {xa}",
            &[("xb", xb, U::Length), ("xa", xa, U::Length)],
            b - a,
            U::Length,
        );
        let cb = match params.cb {
            Some(cb) => tr.given(
                "Lateral-torsional buckling modification factor (specified)",
                "Cb",
                cb,
                U::Dimensionless,
            ),
            None => cb_for_segment_with(&fr.stations, moments, a, b, &mut tr),
        };
        let sense = MomentSense::of_segment(&fr.stations, moments, a, b, moments[index]);
        let f = flexure_with(sec, &class, axis, b - a, cb, method, sense, &mut tr).ok()?;
        mc[k] = f.available;
        mn[k] = f.nominal;
    }

    // Shear.
    let mut shear_ratio = [0.0; 2];
    for (k, (axis, heading, column, demand, capacity)) in [
        (
            BendingAxis::Axis33,
            "Shear along axis 2 (G)",
            1,
            "Vr2",
            "Vc2",
        ),
        (
            BendingAxis::Axis22,
            "Shear along axis 3 (G)",
            2,
            "Vr3",
            "Vc3",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let mut tr = Tr::on_in(t.section(heading), spec);
        let sh = shear_with(sec, axis, length, method, &mut tr);
        let symbol = format!("{demand}/{capacity}");
        let v = tr.value(
            "G1",
            "Shear demand ratio",
            &symbol,
            &format!("|{{{demand}}}|/{{{capacity}}}"),
            &[
                (demand, forces[column], U::Force),
                (capacity, sh.available, U::Force),
            ],
            forces[column].abs() / sh.available,
            U::Dimensionless,
        );
        tr.check(
            "G1",
            "Required shear strength within the available strength",
            &symbol,
            v,
            1.0,
        );
        shear_ratio[k] = v;
    }

    // Torsion (H3), when checked.
    let (v2, v3) = (shear_ratio[0], shear_ratio[1]);
    let mut torsion_hss = None;
    let mut open_ratio: Option<(f64, &'static str)> = None;
    if params.torsion {
        if is_hss(sec) {
            let mut tr = Tr::on_in(t.section("Torsional strength of the HSS (H3.1)"), spec);
            torsion_hss = Some(hss_torsional_strength_with(sec, length, method, &mut tr).ok()?);
        } else {
            let mut tr = Tr::on_in(t.section("Torsion and combined stress (H3.3)"), spec);
            let os = open_section(sec);
            if has_torque(sec, fr) {
                if os.warping {
                    tr.note(|| {
                        format!(
                            "Warping torsion (AISC Design Guide 9): {}. The analysis carries St Venant \
                             torsion only, so its torque diagram is taken as the total torque T(x) and \
                             GJ·φ' − ECw·φ''' = T(x) is solved along the member (twist restrained at both \
                             ends; exact for statically determinate torsion). At point loads the torque \
                             jumps; elsewhere it varies linearly between output stations.",
                            params.warping.label()
                        )
                    });
                    tr.value(
                        "DG9 3.6",
                        "Torsional property of the section",
                        "a",
                        "√({E}·{Cw}/({G}·{J}))",
                        &[("E", sec.e, U::Stress), ("Cw", sec.cw, U::Warping), ("G", sec.g, U::Stress), ("J", sec.props.torsion, U::Inertia)],
                        os.a,
                        U::Length,
                    );
                    tr.given("Normalised warping function at the flange tip", "Wno", os.wno, U::Area);
                    tr.given("Warping statical moment in the flange", "Sw,f", os.sw_flange, U::Inertia);
                    if os.sw_web > 0.0 {
                        tr.given("Warping statical moment at mid-web", "Sw,w", os.sw_web, U::Inertia);
                    }
                }
                let twist = twist_along(model, frame_id, sec, &os, params, fr, length);
                let oc = open_torsion_check_with(sec, &os, forces, twist[index], mn[0], method, &mut tr);
                open_ratio = Some((oc.ratio, oc.equation));
            } else {
                tr.note(|| "The member carries no torque in this result: the stresses of H3.3 do not arise.".into());
            }
        }
    }

    // Combined forces.
    let mut inter = if principal.is_some() {
        let mut tr = Tr::on_in(t.section("Combined axial force and flexure (H2)"), spec);
        h2_interaction_with(sec, p, pc, m_a[index], mc[0], m_b[index], mc[1], &mut tr)
    } else if params.interaction == InteractionMethod::H2 {
        let mut tr = Tr::on_in(t.section("Combined axial force and flexure (H2)"), spec);
        h2_general_with(sec, p, pc, forces[5], mc[0], forces[4], mc[1], &mut tr)
    } else {
        let mut tr = Tr::on_in(t.section("Combined axial force and flexure (H1.1)"), spec);
        h1_interaction_with(p, pc, forces[5], mc[0], forces[4], mc[1], &mut tr)
    };
    if let Some(ts) = &torsion_hss {
        let mut tr = Tr::on(t.sections.last_mut().expect("interaction section"));
        if let Some(h3) = h3_interaction_with(inter.axial, inter.flexure_33, inter.flexure_22, v2, v3, forces[3].abs(), ts.available, &mut tr) {
            inter = h3;
        }
    }
    let inter_symbol = match inter.equation {
        "H2-1" => "ratio(H2)",
        "H3-6" => "ratio(H3)",
        _ => "ratio(H1)",
    };
    let mut tr = Tr::on(t.sections.last_mut().expect("interaction section"));
    tr.check(
        inter.equation,
        if inter.equation == "H3-6" { "Interaction of axial force, flexure, shear and torsion within 1.0" } else { "Interaction of axial force and flexure within 1.0" },
        inter_symbol,
        inter.ratio,
        1.0,
    );

    // Governing ratio, chosen as in check_frame.
    let (mut ratio, mut equation) = if inter.ratio >= v2 && inter.ratio >= v3 {
        (inter.ratio, inter.equation.to_string())
    } else if v2 >= v3 {
        (v2, "shear along axis 2".to_string())
    } else {
        (v3, "shear along axis 3".to_string())
    };
    if let Some((r, eq)) = open_ratio.filter(|o| o.0 > ratio) {
        ratio = r;
        equation = format!("{eq} torsion (H3.3)");
    }
    let mut tr = Tr::on(t.section("Governing ratio"));
    let mut inputs = vec![(inter_symbol, inter.ratio, U::Dimensionless), ("Vr2/Vc2", v2, U::Dimensionless), ("Vr3/Vc3", v3, U::Dimensionless)];
    if let Some((r, _)) = open_ratio {
        inputs.push(("ratio(H3.3)", r, U::Dimensionless));
    }
    let expression = format!("max({})", inputs.iter().map(|i| format!("{{{}}}", i.0)).collect::<Vec<_>>().join(", "));
    tr.value(
        "",
        "Largest demand-to-capacity ratio at the point",
        "ratio",
        &expression,
        &inputs,
        ratio,
        U::Dimensionless,
    );
    tr.note(|| {
        format!(
            "Governed by {equation}: {}.",
            if ratio <= 1.0 {
                "the member is adequate"
            } else {
                "the member is overstressed"
            }
        )
    });
    Some(t)
}

/// Checks every frame whose section material is steel. Shapes outside the
/// implemented scope (general sections) are returned with a `NotSupported`
/// status rather than skipped silently. Frames are checked in parallel; the
/// results are in frame order. The AISC 360 edition is that of `settings`
/// (AISC 360-16 unless AISC 360-22 is selected); member sets are not
/// combined here (see [`crate::common::member_sets::check_model_aisc`]).
pub fn check_model(
    model: &Model,
    results: &AnalysisResults,
    combos: &[ResultSource],
    settings: &SteelDesignSettings,
) -> Vec<MemberCheck> {
    let spec = Spec::of(settings.edition()).unwrap_or_default();
    let frames: Vec<FrameId> = model
        .frames
        .iter()
        .filter(|(_, f)| {
            model
                .sections
                .get(f.section)
                .and_then(|s| model.materials.get(s.material))
                .is_some_and(|m| m.kind == MaterialKind::Steel)
        })
        .map(|(id, _)| id)
        .collect();
    frames
        .par_iter()
        .map(|&id| check_frame_with(model, id, results, combos, settings.params_for(id), Traces::Keep, spec))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bracing_segments() {
        assert_eq!(segments_at(3.0, 8.0, 8.0), vec![(0.0, 8.0)]);
        assert_eq!(segments_at(1.0, 8.0, 4.0), vec![(0.0, 4.0)]);
        assert_eq!(segments_at(4.0, 8.0, 4.0), vec![(0.0, 4.0), (4.0, 8.0)]);
        // 0.4 of 10 m: segments [0,4], [4,8], [8,10].
        assert_eq!(segments_at(9.0, 10.0, 4.0), vec![(8.0, 10.0)]);
        assert_eq!(segments_at(10.0, 10.0, 4.0), vec![(8.0, 10.0)]);
    }
}
