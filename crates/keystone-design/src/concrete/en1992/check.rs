//! EN 1992-1-1 frame design driver: every output station of every
//! requested result source (both envelope sides); required reinforcement or
//! utilisation of beams, capacity ratio of columns.

use super::beam::{
    CompressionFlange, Ec2FlexureCheck, Ec2FlexureDesign, Ec2ShearCheck, Ec2ShearDesign, Ec2TorsionDesign,
    check_flexure_flanged_traced, check_flexure_traced, check_shear_traced, design_flexure_bt_traced,
    design_flexure_tee_traced, design_shear, design_shear_traced, design_torsion, design_torsion_traced,
    tension_zone_width, thin_wall, torsion_cot_theta,
};
use super::column::{Ec2AxisInput, Ec2Slenderness, second_order_traced};
use super::params::{Ec2Material, Ec2Ndp};
use super::trace::{beam_trace, column_trace};
use crate::common::dispatch::Traces;
use crate::common::status::{CheckStatus, EnvelopeSide};
use crate::concrete::aci318::check::{
    BeamGeometry, ColumnSetup, ConcreteGoverning, ConcreteMemberKind, Governed, ITEM_FLEX_NEG, ITEM_FLEX_POS,
    ITEM_SHEAR, beam_geometry_in, column_setup, frame_material, gather, governing_ratio, keep_larger, rec, resolve_kind,
};
use crate::concrete::diagram::{ColumnInteraction, DemandPoint};
use crate::concrete::section::{CapacityRatio, ColumnSection, ColumnShape, SectionLaw};
use crate::concrete::aci318::params::{
    BeamMode, ColumnLayout, ColumnMode, ConcreteDesignParams, ConcreteDesignSettings, ConcreteMaterial,
};
use crate::common::trace::{CheckTrace, Comparison, TraceUnit as U};
use keystone_core::{FrameId, Model, ResultSource, SectionShape};
use keystone_solver::{AnalysisResults, FrameResult};
use serde::Serialize;
use std::f64::consts::PI;

/// Beam requirements and checks at one station (envelope over all sources).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ec2BeamStation {
    pub station: f64,
    /// Longitudinal steel at the top and bottom faces, m²; links Asw/s, m²/m.
    pub as_top: f64,
    pub as_bottom: f64,
    pub asw_s: f64,
    pub positive: Option<Governed<Ec2FlexureDesign>>,
    pub negative: Option<Governed<Ec2FlexureDesign>>,
    pub shear: Option<Governed<Ec2ShearDesign>>,
    pub torsion: Option<Governed<Ec2TorsionDesign>>,
    /// Check mode: largest utilisation at the station.
    pub ratio: f64,
    pub flexure_check: Option<Governed<Ec2FlexureCheck>>,
    pub shear_check: Option<Governed<Ec2ShearCheck>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ec2BeamDesign {
    /// Width of a rectangular beam; the web width bw of a T- or L-beam.
    pub width: f64,
    pub depth: f64,
    /// T- and L-beams: flange thickness hf, m (beff depends on l0 per station, 5.3.2.1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flange_thickness: Option<f64>,
    pub d_bottom: f64,
    pub d_top: f64,
    pub mode: BeamMode,
    /// Check mode: provided top and bottom steel (m²) and links Asw/s (m²/m).
    pub provided: Option<[f64; 3]>,
    /// Check mode: largest utilisation.
    pub ratio: Option<f64>,
    /// As,max of 9.2.1.1(3), m².
    pub as_max: f64,
    pub stations: Vec<Ec2BeamStation>,
    pub max_as_top: f64,
    pub max_as_bottom: f64,
    pub max_asw_s: f64,
    pub torsion_required: bool,
    pub max_ast_s: f64,
    pub max_asl: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ec2ColumnDesign {
    pub shape: ColumnShape,
    pub layout: ColumnLayout,
    pub mode: ColumnMode,
    pub bar_count: usize,
    pub bar_area: f64,
    pub as_total: f64,
    pub rho: f64,
    /// Governing N–M2–M3 utilisation (radial method).
    pub ratio: f64,
    pub capacity: Option<CapacityRatio>,
    /// Design resistances in pure compression and pure tension (positive), N.
    pub n_rd0: f64,
    pub n_rdt: f64,
    /// 9.5.2 limits, m².
    pub as_min: f64,
    pub as_max: f64,
    /// Slenderness about local 3 and local 2 at the governing demand.
    pub slenderness: Vec<Ec2Slenderness>,
    pub lambda_max: f64,
    pub shear_2: Option<Governed<Ec2ShearDesign>>,
    pub shear_3: Option<Governed<Ec2ShearDesign>>,
    pub torsion_required: bool,
    /// Torsion reinforcement where 6.31 is exceeded (6.3.2): the design with
    /// the largest longitudinal torsion steel.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub torsion: Option<Governed<Ec2TorsionDesign>>,
    /// Section and design actions for the interaction diagram (not serialised).
    #[serde(skip)]
    pub interaction: Option<ColumnInteraction>,
}

/// EN 1992-1-1 design of one frame.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ec2Design {
    pub frame: FrameId,
    pub frame_name: String,
    pub section_name: String,
    pub length: f64,
    pub kind: Option<ConcreteMemberKind>,
    pub status: CheckStatus,
    /// Column utilisation, or the beam utilisation in beam check mode.
    pub ratio: Option<f64>,
    pub governing: Option<ConcreteGoverning>,
    pub material: Option<Ec2Material>,
    pub beam: Option<Ec2BeamDesign>,
    pub column: Option<Ec2ColumnDesign>,
    pub notes: Vec<String>,
    /// Calculation trace of the governing point (see [`super::trace_frame_at`]).
    pub trace: Option<CheckTrace>,
}

impl Ec2Design {
    fn empty(model: &Model, frame: FrameId) -> Self {
        let f = model.frames.get(frame);
        Self {
            frame,
            frame_name: f.map(|f| f.name.clone()).unwrap_or_default(),
            section_name: f.and_then(|f| model.sections.get(f.section)).map(|s| s.name.clone()).unwrap_or_default(),
            length: if f.is_some() { model.frame_length(frame) } else { 0.0 },
            kind: None,
            status: CheckStatus::NoResults,
            ratio: None,
            governing: None,
            material: None,
            beam: None,
            column: None,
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

/// Section shape and EN 1992-1-1 material of a concrete frame.
pub(crate) fn ec2_material(
    model: &Model,
    frame: FrameId,
    params: &ConcreteDesignParams,
    ndp: &Ec2Ndp,
) -> Result<(SectionShape, Ec2Material), String> {
    ndp.validate().map_err(|e| format!("invalid EN 1992-1-1 parameters: {e}"))?;
    let (shape, aci) = frame_material(model, frame, params)?;
    if aci.fc > 90.0e6 + 1.0 {
        return Err(format!("fck = {:.0} MPa is above C90/105, outside EN 1992-1-1 (3.1.2(2))", aci.fc / 1e6));
    }
    Ok((shape, Ec2Material::new(aci.fc, aci.ec, params.fy, params.fyt, ndp)))
}

/// Designs one concrete frame to EN 1992-1-1 for the given result sources.
pub fn design_frame(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &ConcreteDesignParams,
    ndp: &Ec2Ndp,
) -> Ec2Design {
    design_frame_with(model, frame, results, combos, params, ndp, Traces::Keep)
}

/// [`design_frame`], building the calculation record of the governing point or not.
pub(crate) fn design_frame_with(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &ConcreteDesignParams,
    ndp: &Ec2Ndp,
    traces: Traces,
) -> Ec2Design {
    let mut out = Ec2Design::empty(model, frame);
    out.notes.extend(params.input_notes(model));
    // Axis distances from the nominal cover, fy from the rebar grades.
    let params = &params.resolved(model);
    let (shape, mat) = match ec2_material(model, frame, params, ndp) {
        Ok(v) => v,
        Err(e) => return out.unsupported(e),
    };
    out.material = Some(mat);
    let kind = resolve_kind(model, frame, params.member_type);
    out.kind = Some(kind);
    if mat.fck_mpa() < 12.0 {
        out.notes.push("fck below 12 MPa (C12/15), the lowest class of Table 3.1".into());
    }
    match kind {
        ConcreteMemberKind::Beam => design_beam(model, out, &shape, results, combos, params, &mat, ndp, traces),
        ConcreteMemberKind::Column => design_column(model, out, &shape, results, combos, params, &mat, ndp, traces),
    }
}

/// Designs every frame whose section material is concrete, in parallel; the
/// results are in frame order.
pub fn design_model(
    model: &Model,
    results: &AnalysisResults,
    combos: &[ResultSource],
    settings: &ConcreteDesignSettings,
) -> Vec<Ec2Design> {
    design_model_with(model, results, combos, settings, Traces::Keep)
}

/// [`design_model`], building the calculation records or not.
pub(crate) fn design_model_with(
    model: &Model,
    results: &AnalysisResults,
    combos: &[ResultSource],
    settings: &ConcreteDesignSettings,
    traces: Traces,
) -> Vec<Ec2Design> {
    let frames = crate::common::member_sets::concrete_frames(model);
    crate::common::member_sets::design_concrete_frames_ec2(model, &frames, results, combos, settings, traces)
}

// ---- beams ---------------------------------------------------------------------------------

/// EN 1992-1-1 effective flange width of a T- or L-beam at station `i` of
/// the result `fr` (5.3.2.1), for the sign of the moment there: l0 is the
/// distance between the points of zero moment of that region of the moment
/// diagram (5.3.2.1(2)). A sagging region reaching an end of the member with
/// a moment there is measured within the member (shorter l0, smaller beff:
/// on the safe side for the compression flange); for a hogging region that
/// does so the upper bound beff,i = bi is used (the larger tension zone gives
/// the larger As,min). `None` without a flange or without moment.
pub(crate) fn ec2_flange_at(geo: &BeamGeometry, fr: &FrameResult, i: usize, tr: &mut crate::concrete::aci318::trace::Rec) -> Option<f64> {
    let fl = geo.flange.as_ref()?;
    let m: Vec<f64> = fr.forces.iter().map(|f| f[5]).collect();
    let mi = *m.get(i)?;
    if mi == 0.0 {
        return None;
    }
    if let crate::concrete::flange::FlangeSource::Given(_) = fl.source {
        return Some(fl.ec2_width_traced(geo.b, None, tr));
    }
    let (len, closed) = crate::concrete::flange::zero_moment_length(&fr.stations, &m, i);
    let l0 = if mi > 0.0 {
        if !closed {
            tr.note(|| "the sagging region reaches an end of the member with a moment there: l0 is measured within the member (shorter l0, on the safe side)".into());
        }
        Some(tr.given(ec2!("5.3.2.1(2)"), "Distance between points of zero moment (sagging region)", "l0", len, U::Length))
    } else if closed {
        Some(tr.given(ec2!("5.3.2.1(2)"), "Distance between points of zero moment (hogging region)", "l0", len, U::Length))
    } else {
        tr.note(|| {
            "the hogging region reaches an end of the member with a moment there, so its zero points are not known: \
             the upper bound beff,i = bi is used (the wider tension zone gives the larger As,min); design the beam as a \
             member set to measure l0 over the supports"
                .into()
        });
        None
    };
    Some(fl.ec2_width_traced(geo.b, l0, tr))
}

/// Designs and checks of one beam station for one force vector.
pub(super) struct Ec2BeamSample {
    pub positive: Option<Ec2FlexureDesign>,
    pub negative: Option<Ec2FlexureDesign>,
    pub shear: Ec2ShearDesign,
    pub torsion: Ec2TorsionDesign,
    pub flexure_check: Option<Ec2FlexureCheck>,
    pub shear_check: Option<Ec2ShearCheck>,
    pub ratio: f64,
    pub item: &'static str,
}

/// Bending, shear and torsion of the forces `f` = [P, V2, V3, T, M2, M3] at
/// one station, recording the steps when `trace` is given.
#[allow(clippy::too_many_arguments)]
pub(super) fn beam_sample(
    geo: &BeamGeometry,
    be: Option<f64>,
    params: &ConcreteDesignParams,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    f: &[f64; 6],
    mut trace: Option<&mut CheckTrace>,
) -> Ec2BeamSample {
    let (p, v2, t, m3) = (f[0], f[1], f[3], f[5]);
    let n_ed = -p;
    // T- and L-beams: flange at the top face, in compression for +M3; with
    // the flange in tension bt is the mean width of the tension zone.
    let flange = match (be, &geo.flange) {
        (Some(be), Some(fl)) if m3 > 0.0 && be > geo.b => Some(CompressionFlange { width: be, thickness: fl.thickness }),
        _ => None,
    };
    let bt = match (be, &geo.flange) {
        (Some(be), Some(fl)) if m3 < 0.0 => tension_zone_width(geo.b, geo.h, be.max(geo.b), fl.thickness),
        _ => geo.b,
    };
    let flexure = |d: f64, d_prime: f64, tr: &mut crate::concrete::aci318::trace::Rec| {
        tr.given(ec2!("9.2.1"), "Depth of the tension steel", "d", d, U::Length);
        tr.given(ec2!("9.2.1"), "Depth of the compression-face steel", "d'", d_prime, U::Length);
        if let Some(fl) = flange {
            tr.given(ec2!("5.3.2.1"), "Effective flange width (flange in compression)", "beff", fl.width, U::Length);
            tr.given(ec2!("5.3.2.1"), "Flange thickness", "hf", fl.thickness, U::Length);
        } else if geo.flange.is_some() && m3 < 0.0 {
            tr.note(|| "flange in tension: the compression zone is the web (bw)".into());
            if let (Some(be), Some(fl)) = (be, &geo.flange) {
                tr.value(
                    ec2!("9.2.1.1(1)"),
                    "Mean width of the tension zone (gross T above its centroid)",
                    "bt",
                    "A(above centroid)/y with {beff}, {hf}, {bw}, {h}",
                    &[("beff", be, U::Length), ("hf", fl.thickness, U::Length), ("bw", geo.b, U::Length), ("h", geo.h, U::Length)],
                    bt,
                    U::Length,
                );
                tr.note(|| "the tension steel may be spread over the effective width beff (9.2.1.2(2))".into());
            }
        }
        tr.value(ec2!("6.1"), "Design moment", "MEd", "|{M3}|", &[("M3", m3, U::Moment)], m3.abs(), U::Moment);
        match flange {
            Some(fl) => design_flexure_tee_traced(geo.b, fl, geo.h, d, d_prime, m3, mat, ndp, tr),
            None => design_flexure_bt_traced(geo.b, bt, geo.h, d, d_prime, m3, mat, ndp, tr),
        }
    };
    let (mut positive, mut negative) = (None, None);
    if m3 > 0.0 {
        let mut tr = rec(&mut trace, "Bending, +M3 (bottom steel in tension)");
        positive = Some(flexure(geo.d_bottom, params.cover_top, &mut tr));
    } else if m3 < 0.0 {
        let mut tr = rec(&mut trace, "Bending, −M3 (top steel in tension)");
        negative = Some(flexure(geo.d_top, params.cover_bottom, &mut tr));
    } else {
        rec(&mut trace, "Bending").note(|| "M3 = 0: no bending demand at this point".into());
    }
    let check = params.beam_mode == BeamMode::Check;
    let bars = &params.beam_bars;
    // Tension steel for ρl (6.2.2(1)): provided bars in check mode, the required steel otherwise.
    let asl = if check {
        if m3 >= 0.0 { bars.as_bottom() } else { bars.as_top() }
    } else {
        positive.as_ref().or(negative.as_ref()).map_or(0.0, |d| d.as_required)
    };
    let d_v = geo.d_bottom.min(geo.d_top);
    let edge = params.cover_side;
    // Strut inclination limited by the torsion interaction (6.3.2(2), (4)).
    let cap = {
        let s0 = design_shear(v2, n_ed, geo.ag, geo.b, d_v, asl, true, None, mat, ndp);
        let t0 = design_torsion(t, geo.b, geo.h, edge, &s0, mat, ndp);
        if t0.required {
            let (tef, ak, _) = thin_wall(geo.b, geo.h, edge);
            let a_t = 2.0 * mat.nu(ndp) * s0.alpha_cw * mat.fcd * ak * tef;
            let a_v = s0.alpha_cw * s0.bw * s0.z * s0.nu1 * mat.fcd;
            let c = torsion_cot_theta(t, v2, a_t, a_v, s0.cot_theta, ndp);
            (c < s0.cot_theta - 1e-12).then_some(c)
        } else {
            None
        }
    };
    let shear = {
        let mut tr = rec(&mut trace, "Shear V2");
        tr.given(ec2!("6.2.1(8)"), "Web width", "bw", geo.b, U::Length);
        tr.value(
            ec2!("6.2.2(1)"),
            "Effective depth for shear (smaller of the two)",
            "d",
            "min({d,bot}, {d,top})",
            &[("d,bot", geo.d_bottom, U::Length), ("d,top", geo.d_top, U::Length)],
            d_v,
            U::Length,
        );
        tr.value(ec2!("6.2"), "Design shear force", "VEd", "|{V2}|", &[("V2", v2, U::Force)], v2.abs(), U::Force);
        design_shear_traced(v2, n_ed, geo.ag, geo.b, d_v, asl, true, cap, mat, ndp, &mut tr)
    };
    let torsion = {
        let mut tr = rec(&mut trace, "Torsion");
        design_torsion_traced(t, geo.b, geo.h, edge, &shear, mat, ndp, &mut tr)
    };
    let (mut flexure_check, mut shear_check, mut ratio, mut item) = (None, None, 0.0, ITEM_FLEX_POS);
    if check {
        let (top, bottom) = (bars.as_top(), bars.as_bottom());
        if m3 != 0.0 {
            let (heading, d, as_t, d_prime, as_c) = if m3 > 0.0 {
                ("Bending resistance, +M3 (provided bars)", geo.d_bottom, bottom, params.cover_top, top)
            } else {
                ("Bending resistance, −M3 (provided bars)", geo.d_top, top, params.cover_bottom, bottom)
            };
            let mut tr = rec(&mut trace, heading);
            tr.given(ec2!("9.2.1"), "Depth of the tension steel", "d", d, U::Length);
            tr.given(ec2!("9.2.1"), "Depth of the compression-face steel", "d'", d_prime, U::Length);
            flexure_check = Some(if geo.flange.is_some() {
                if let Some(fl) = flange {
                    tr.given(ec2!("5.3.2.1"), "Effective flange width (flange in compression)", "beff", fl.width, U::Length);
                    tr.given(ec2!("5.3.2.1"), "Flange thickness", "hf", fl.thickness, U::Length);
                } else {
                    tr.note(|| "flange in tension: the compression zone is the web (bw)".into());
                }
                check_flexure_flanged_traced(geo.b, flange, bt, geo.h, d, as_t, d_prime, as_c, m3, mat, ndp, &mut tr)
            } else {
                check_flexure_traced(geo.b, geo.h, d, as_t, d_prime, as_c, m3, mat, ndp, &mut tr)
            });
        }
        let mut tr = rec(&mut trace, "Shear resistance (provided links)");
        let ds = params.stirrup_diameter;
        let sc = check_shear_traced(&shear, Some(&torsion), bars.av_s(ds), bars.one_leg_s(ds), bars.stirrup_legs, mat, ndp, &mut tr);
        (ratio, item) = governing_ratio(m3, flexure_check.as_ref().map(|c| c.ratio), Some(sc.ratio), sc.torsion_ratio);
        shear_check = Some(sc);
    }
    Ec2BeamSample { positive, negative, shear, torsion, flexure_check, shear_check, ratio, item }
}

#[allow(clippy::too_many_arguments)]
fn design_beam(
    model: &Model,
    mut out: Ec2Design,
    shape: &SectionShape,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &ConcreteDesignParams,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    traces: Traces,
) -> Ec2Design {
    let geo = match beam_geometry_in(model, out.frame, shape, params) {
        Ok(g) => g,
        Err(e) => return out.unsupported(e),
    };
    if let Some(fl) = &geo.flange {
        out.notes.push(format!(
            "{}; hf = {:.0} mm; beff from 5.3.2.1 with l0 between the points of zero moment of each region; shear and torsion use the web",
            fl.describe(),
            fl.thickness * 1e3
        ));
        out.notes.extend(fl.notes.iter().cloned());
    }
    let sides = gather(model, out.frame, results, combos, &mut out.notes);
    if sides.is_empty() {
        out.status = CheckStatus::NoResults;
        return out;
    }
    let check = params.beam_mode == BeamMode::Check;
    let n_st = sides.iter().map(|s| s.2.stations.len()).min().unwrap_or(0);
    let stations_x = &sides[0].2.stations;
    let mut stations = Vec::with_capacity(n_st);
    let mut failure: Option<(String, ConcreteGoverning)> = None;
    let mut check_best: Option<(f64, ConcreteGoverning)> = None;
    let (mut max_m2, mut max_m3, mut max_v3, mut max_p) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for i in 0..n_st {
        let x = stations_x[i];
        let mut st = Ec2BeamStation {
            station: x,
            as_top: 0.0,
            as_bottom: 0.0,
            asw_s: 0.0,
            positive: None,
            negative: None,
            shear: None,
            torsion: None,
            ratio: 0.0,
            flexure_check: None,
            shear_check: None,
        };
        for &(source, side, fr) in &sides {
            let f = fr.forces[i];
            let (p, m3) = (f[0], f[5]);
            max_m2 = max_m2.max(f[4].abs());
            max_v3 = max_v3.max(f[2].abs());
            max_m3 = max_m3.max(m3.abs());
            max_p = max_p.max(p.abs());
            let n_ed = -p;
            let governing = |item: &str| ConcreteGoverning { source, side, station: x, item: item.to_string(), forces: f, design: [n_ed, 0.0, m3] };
            let mut fail = |msg: &Option<String>, item: &str| {
                if let (Some(m), None) = (msg, &failure) {
                    failure = Some((m.clone(), governing(item)));
                }
            };
            let be = ec2_flange_at(&geo, fr, i, &mut crate::concrete::aci318::trace::Rec::off());
            let s = beam_sample(&geo, be, params, mat, ndp, &f, None);
            if check {
                if check_best.as_ref().is_none_or(|b| s.ratio > b.0) {
                    check_best = Some((s.ratio, governing(s.item)));
                }
                st.ratio = st.ratio.max(s.ratio);
                if let Some(c) = s.flexure_check {
                    keep_larger(&mut st.flexure_check, Governed { source, side, value: c }, |c| c.ratio);
                }
                if let Some(c) = s.shear_check {
                    keep_larger(&mut st.shear_check, Governed { source, side, value: c }, |c| c.ratio.max(c.torsion_ratio.unwrap_or(0.0)));
                }
            }
            if let Some(fd) = s.positive {
                if !check {
                    fail(&fd.failure, ITEM_FLEX_POS);
                }
                keep_larger(&mut st.positive, Governed { source, side, value: fd }, |d| d.as_required + d.as_compression);
            } else if let Some(fd) = s.negative {
                if !check {
                    fail(&fd.failure, ITEM_FLEX_NEG);
                }
                keep_larger(&mut st.negative, Governed { source, side, value: fd }, |d| d.as_required + d.as_compression);
            }
            fail(&s.shear.failure, ITEM_SHEAR);
            fail(&s.torsion.failure, "shear + torsion");
            keep_larger(&mut st.shear, Governed { source, side, value: s.shear }, |d| d.asw_s_required + 1e-12 * d.v_ed);
            keep_larger(&mut st.torsion, Governed { source, side, value: s.torsion }, |d| d.t_ed);
        }
        let pos = st.positive.as_ref().map(|g| &g.value);
        let neg = st.negative.as_ref().map(|g| &g.value);
        st.as_bottom = pos.map_or(0.0, |d| d.as_required).max(neg.map_or(0.0, |d| d.as_compression));
        st.as_top = neg.map_or(0.0, |d| d.as_required).max(pos.map_or(0.0, |d| d.as_compression));
        st.asw_s = st.shear.as_ref().map_or(0.0, |g| g.value.asw_s_required);
        stations.push(st);
    }
    let fold = |f: &dyn Fn(&Ec2BeamStation) -> f64| stations.iter().map(f).fold(0.0, f64::max);
    let tors = |st: &Ec2BeamStation| st.torsion.as_ref().map(|g| g.value.clone());
    let torsion_required = stations.iter().any(|s| tors(s).is_some_and(|t| t.required));
    let bars = &params.beam_bars;
    let mut beam = Ec2BeamDesign {
        width: geo.b,
        depth: geo.h,
        flange_thickness: geo.flange.as_ref().map(|fl| fl.thickness),
        d_bottom: geo.d_bottom,
        d_top: geo.d_top,
        mode: params.beam_mode,
        provided: check.then(|| [bars.as_top(), bars.as_bottom(), bars.av_s(params.stirrup_diameter)]),
        ratio: None,
        as_max: ndp.as_max * geo.ag,
        max_as_top: fold(&|s| s.as_top),
        max_as_bottom: fold(&|s| s.as_bottom),
        max_asw_s: fold(&|s| s.asw_s),
        torsion_required,
        max_ast_s: fold(&|s| tors(s).map_or(0.0, |t| t.ast_s)),
        max_asl: fold(&|s| tors(s).map_or(0.0, |t| t.asl)),
        stations,
    };
    if torsion_required {
        out.notes.push(
            "torsion reinforcement required (6.31 exceeded): closed links Ast/s and longitudinal ΣAsl are \
             reported in addition to Asw/s and the bending steel"
                .into(),
        );
    }
    if max_m2 > 1e-3 * max_m3.max(1.0) || max_v3 > 0.0 {
        out.notes.push(format!(
            "minor-axis actions are not designed for beams (max |M2| = {:.1} kN·m, max |V3| = {:.1} kN)",
            max_m2 / 1e3,
            max_v3 / 1e3
        ));
    }
    if max_p > 0.08 * mat.fck * geo.ag {
        out.notes.push(format!(
            "axial force up to {:.0} kN exceeds 0.08·fck·Ac = {:.0} kN; bending is designed ignoring it \
             (5.3.1(7)) — consider designing the member as a column",
            max_p / 1e3,
            0.08 * mat.fck * geo.ag / 1e3
        ));
    }
    if check {
        let below = beam.stations.iter().any(|s| {
            s.flexure_check.as_ref().is_some_and(|c| c.value.below_min) || s.shear_check.as_ref().is_some_and(|c| c.value.below_min)
        });
        if below {
            out.notes.push("provided bars or links are below the minimum somewhere (9.2.1.1, 9.2.2(5)); see the check sheet".into());
        }
        let (ratio, g) = match check_best {
            Some((r, g)) => (r, Some(g)),
            None => (0.0, None),
        };
        beam.ratio = Some(ratio);
        out.ratio = Some(ratio);
        out.governing = g;
        out.status = if ratio > 1.0 { CheckStatus::Overstressed } else { CheckStatus::Pass };
        if let Some((msg, g)) = failure {
            out.notes.push(msg);
            if ratio <= 1.0 {
                out.governing = Some(g);
            }
            out.status = CheckStatus::Overstressed;
        }
    } else if let Some((msg, g)) = failure {
        out.notes.push(msg);
        out.governing = Some(g);
        out.status = CheckStatus::Overstressed;
    } else {
        out.status = CheckStatus::Pass;
        let best = beam
            .stations
            .iter()
            .flat_map(|s| [(s.as_bottom, s.positive.as_ref(), ITEM_FLEX_POS, s.station), (s.as_top, s.negative.as_ref(), ITEM_FLEX_NEG, s.station)])
            .filter(|(_, g, _, _)| g.is_some())
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, Some(g), item, x)) = best {
            let forces = sides
                .iter()
                .find(|s| s.0 == g.source && s.1 == g.side)
                .and_then(|s| s.2.stations.iter().position(|&sx| sx == x).map(|k| s.2.forces[k]))
                .unwrap_or([0.0; 6]);
            out.governing = Some(ConcreteGoverning { source: g.source, side: g.side, station: x, item: item.to_string(), forces, design: [-forces[0], 0.0, forces[5]] });
        }
    }
    if let Some(g) = out.governing.as_ref().filter(|_| traces.keep()) {
        out.trace = sides.iter().find(|s| s.0 == g.source && s.1 == g.side).and_then(|s| {
            let k = s.2.stations.iter().position(|&sx| sx == g.station)?;
            Some(beam_trace(model, results, out.frame, &geo, params, mat, ndp, (g.source, g.side, g.station), s.2, k, Some(&g.item)))
        });
    }
    out.beam = Some(beam);
    out
}

// ---- columns -------------------------------------------------------------------------------

/// Column geometry with the EN 1992-1-1 section and axis data.
#[derive(Debug, Clone)]
pub(crate) struct Ec2ColumnSetup {
    pub base: ColumnSetup,
    /// Section with bars of the longitudinal bar diameter and the EC2 law.
    pub section: ColumnSection,
    pub axis3: Ec2AxisInput,
    pub axis2: Ec2AxisInput,
    /// (bw, d) for V2 and for V3.
    pub shear_geometry: [(f64, f64); 2],
}

/// Radius of gyration of the bars about the centroid along coordinate `k` (0: y, 1: z).
fn bar_gyration(section: &ColumnSection, k: usize) -> f64 {
    let n = section.bars.len().max(1) as f64;
    (section.bars.iter().map(|b| b[k] * b[k]).sum::<f64>() / n).sqrt()
}

/// Area of the bars of the tension layer for shear along coordinate `k`:
/// the extreme layer of a rectangle, the bars of the tension half of a circle.
pub(crate) fn tension_layer_area(section: &ColumnSection, k: usize) -> f64 {
    let lowest = section.bars.iter().map(|b| b[k]).fold(f64::INFINITY, f64::min);
    let count = match section.shape {
        ColumnShape::Rectangle { .. } => section.bars.iter().filter(|b| (b[k] - lowest).abs() < 1e-9).count(),
        ColumnShape::Circle { .. } => section.bars.iter().filter(|b| b[k] < -1e-9).count(),
    };
    count as f64 * section.bar_area
}

pub(crate) fn ec2_column_setup(shape: &SectionShape, params: &ConcreteDesignParams, mat: &Ec2Material, length: f64) -> Result<Ec2ColumnSetup, String> {
    let aci = ConcreteMaterial::new(mat.fck, mat.ecm, params.fy, params.fyt, 1.0);
    let base = column_setup(shape, params, &aci, length)?;
    let section = base.section.clone().with_law(SectionLaw::Ec2(*mat));
    let axis = |a: &crate::concrete::aci318::AxisInput, k: usize| Ec2AxisInput {
        axis: a.axis,
        l0: a.klu,
        length,
        ig: a.ig,
        ac: base.ag,
        h: a.h,
        i_s: bar_gyration(&section, k),
    };
    let axis3 = axis(&base.axis3, 0);
    let axis2 = axis(&base.axis2, 1);
    let shear_geometry = match base.shape {
        ColumnShape::Rectangle { .. } => base.shear_geometry,
        // Not given by EN 1992-1-1: the width of the square of equal area,
        // √π/2·D, and d = 0.8·D (an assumption).
        ColumnShape::Circle { d } => [(0.5 * PI.sqrt() * d, 0.8 * d); 2],
    };
    Ok(Ec2ColumnSetup { base, section, axis3, axis2, shear_geometry })
}

pub(crate) struct Ec2ColumnDemand {
    pub source: ResultSource,
    pub side: EnvelopeSide,
    pub station: f64,
    pub forces: [f64; 6],
    /// NEd (compression +), MEd2, MEd3 with imperfection, minimum and second-order moments.
    pub design: [f64; 3],
    /// 0: imperfection about local 3; 1: about local 2 (5.8.9(2)).
    pub case: usize,
    /// About local 3 and local 2.
    pub slenderness: [Ec2Slenderness; 2],
    /// Largest compression of the result, N, and the end moments (M3 i, j), (M2 i, j).
    pub n_member: f64,
    pub ends: [[f64; 2]; 2],
    pub transverse: [bool; 2],
}

/// Design actions of every station of one result for the steel area `as_total`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_demands(
    setup: &Ec2ColumnSetup,
    params: &ConcreteDesignParams,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    as_total: f64,
    source: ResultSource,
    side: EnvelopeSide,
    fr: &FrameResult,
) -> Vec<Ec2ColumnDemand> {
    let n = fr.forces.len();
    if n == 0 {
        return Vec::new();
    }
    let n_member = fr.forces.iter().map(|f| -f[0]).fold(f64::NEG_INFINITY, f64::max);
    let transverse = |k: usize| {
        let vmax = fr.forces.iter().map(|f| f[k].abs()).fold(0.0, f64::max);
        vmax > 0.0 && (fr.forces[0][k] - fr.forces[n - 1][k]).abs() > 1e-3 * vmax
    };
    let (first, last) = (fr.forces[0], fr.forces[n - 1]);
    let flags = [transverse(1), transverse(2)];
    let ends = [[first[5], last[5]], [first[4], last[4]]];
    let mut out = Vec::with_capacity(2 * n);
    for case in 0..2 {
        let mag = |input: &Ec2AxisInput, k: usize| {
            second_order_traced(input, n_member, ends[k][0], ends[k][1], flags[k], params.sway, case == k, as_total, params.creep_ratio, mat, ndp, params.second_order, &mut crate::concrete::aci318::trace::Rec::off())
        };
        let mags = [mag(&setup.axis3, 0), mag(&setup.axis2, 1)];
        for (&x, f) in fr.stations.iter().zip(&fr.forces) {
            let mut design = [-f[0], f[4], f[5]];
            for (k, slot) in [(0usize, 2usize), (1, 1)] {
                let m = &mags[k];
                let station_m = design[slot];
                let dm = if m.imperfection { n_member.max(0.0) * m.e_i } else { 0.0 };
                let target = (station_m.abs() + dm).max(m.m_ed);
                let reference = if station_m != 0.0 {
                    station_m
                } else if ends[k][0].abs() >= ends[k][1].abs() {
                    ends[k][0]
                } else {
                    ends[k][1]
                };
                design[slot] = if reference < 0.0 { -target } else { target };
            }
            out.push(Ec2ColumnDemand {
                source,
                side,
                station: x,
                forces: *f,
                design,
                case,
                slenderness: mags.clone(),
                n_member,
                ends,
                transverse: flags,
            });
        }
    }
    out
}

/// Torsion of a column (6.3.2): the threshold 6.31 with the larger of the
/// two shear terms and, when it is exceeded, the torsion reinforcement of
/// the equivalent thin-walled section: the strut-crushing interaction
/// TEd/TRd,max + VEd/VRd,max <= 1 (6.29, 6.30) with the strut angle of that
/// shear (6.3.2(2)), closed links Ast/s = TEd/(2 Ak fywd cot θ) per leg and
/// the longitudinal steel ΣAsl = TEd uk cot θ/(2 Ak fyd) (6.28).
pub(crate) fn column_torsion(
    setup: &Ec2ColumnSetup,
    params: &ConcreteDesignParams,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    t_ed: f64,
    shear: &[Ec2ShearDesign; 2],
    tr: &mut crate::concrete::aci318::trace::Rec,
) -> (bool, Option<Ec2TorsionDesign>) {
    let edge = params.cover_side;
    let (tef, ak, uk) = match setup.base.shape {
        ColumnShape::Rectangle { h, b } => {
            let (tef, ak, _) = thin_wall(b, h, edge);
            let tef = tr.value(
                ec2!("6.3.2(1)"),
                "Effective wall thickness",
                "tef",
                "max({b}·{h}/(2·({b} + {h})), 2·{c})",
                &[("b", b, U::Length), ("h", h, U::Length), ("c", edge, U::Length)],
                tef,
                U::Length,
            );
            let ak = tr.value(ec2!("6.3.2(1)"), "Area enclosed by the wall centre line", "Ak", "({b} − {tef})·({h} − {tef})", &[("b", b, U::Length), ("h", h, U::Length), ("tef", tef, U::Length)], ak, U::Area);
            (tef, ak, 2.0 * (b + h - 2.0 * tef))
        }
        ColumnShape::Circle { d } => {
            let t = (d / 4.0).max(2.0 * edge).min(0.45 * d);
            let tef = tr.value(ec2!("6.3.2(1)"), "Effective wall thickness", "tef", "max({D}/4, 2·{c})", &[("D", d, U::Length), ("c", edge, U::Length)], t, U::Length);
            let ak = tr.value(ec2!("6.3.2(1)"), "Area enclosed by the wall centre line", "Ak", "π·({D} − {tef})²/4", &[("D", d, U::Length), ("tef", tef, U::Length)], PI * (d - tef).powi(2) / 4.0, U::Area);
            (tef, ak, PI * (d - tef))
        }
    };
    let t_rd_c = tr.value(ec2!("6.3.2(5)"), "Torsional cracking moment (τt = fctd)", "TRd,c", "2·{Ak}·{tef}·{fctd}", &[("Ak", ak, U::Area), ("tef", tef, U::Length), ("fctd", mat.fctd, U::Stress)], 2.0 * ak * tef * mat.fctd, U::Moment);
    if t_ed == 0.0 {
        tr.note(|| "no torsion at this point".into());
        return (false, None);
    }
    let v = |s: &Ec2ShearDesign| if s.v_rd_c > 0.0 { s.v_ed / s.v_rd_c } else { f64::INFINITY };
    let vr = if v(&shear[0]) >= v(&shear[1]) { &shear[0] } else { &shear[1] };
    let crack = tr.value(
        ec2!("6.3.2(5) (6.31)"),
        "Cracking interaction (larger shear term)",
        "TEd/TRd,c + VEd/VRd,c",
        "{TEd}/{TRd,c} + {VEd}/{VRd,c}",
        &[("TEd", t_ed.abs(), U::Moment), ("TRd,c", t_rd_c, U::Moment), ("VEd", vr.v_ed, U::Force), ("VRd,c", vr.v_rd_c, U::Force)],
        t_ed.abs() / t_rd_c + v(vr),
        U::Dimensionless,
    );
    if !(crack > 1.0) {
        tr.check(ec2!("6.3.2(5)"), "Only minimum reinforcement is required", "TEd/TRd,c + VEd/VRd,c", crack, Comparison::LessOrEqual, 1.0);
        return (false, None);
    }
    tr.note(|| "6.31 is exceeded: torsion reinforcement is designed (6.3.2)".into());
    let t_ed = t_ed.abs();
    let uk = tr.given(ec2!("6.3.2(3)"), "Perimeter of the area Ak", "uk", uk, U::Length);
    let cot = tr.given(ec2!("6.3.2(2)"), "Strut inclination (as for the governing shear)", "cot θ", vr.cot_theta, U::Dimensionless);
    let nu = mat.nu(ndp);
    let t_rd_max = tr.value(
        ec2!("6.3.2(4) (6.30)"),
        "Largest torsion limited by strut crushing",
        "TRd,max",
        "2·{ν}·{αcw}·{fcd}·{Ak}·{tef}·{cot θ}/(1 + {cot θ}²)",
        &[("ν", nu, U::Dimensionless), ("αcw", vr.alpha_cw, U::Dimensionless), ("fcd", mat.fcd, U::Stress), ("Ak", ak, U::Area), ("tef", tef, U::Length), ("cot θ", cot, U::Dimensionless)],
        2.0 * nu * vr.alpha_cw * mat.fcd * ak * tef * cot / (1.0 + cot * cot),
        U::Moment,
    );
    let interaction = tr.value(
        ec2!("6.3.2(4) (6.29)"),
        "Torsion and shear crushing interaction",
        "TEd/TRd,max + VEd/VRd,max",
        "{TEd}/{TRd,max} + {VEd}/{VRd,max}",
        &[("TEd", t_ed, U::Moment), ("TRd,max", t_rd_max, U::Moment), ("VEd", vr.v_ed, U::Force), ("VRd,max", vr.v_rd_max, U::Force)],
        t_ed / t_rd_max + vr.v_ed / vr.v_rd_max,
        U::Dimensionless,
    );
    tr.check(ec2!("6.3.2(4)"), "Strut crushing under torsion and shear", "TEd/TRd,max + VEd/VRd,max", interaction, Comparison::LessOrEqual, 1.0);
    let ast_s = tr.value(
        ec2!("6.3.2(3) (6.28)"),
        "Closed links per leg for torsion (added to the shear links)",
        "Ast/s",
        "{TEd}/(2·{Ak}·{fywd}·{cot θ})",
        &[("TEd", t_ed, U::Moment), ("Ak", ak, U::Area), ("fywd", mat.fywd, U::Stress), ("cot θ", cot, U::Dimensionless)],
        t_ed / (2.0 * ak * mat.fywd * cot),
        U::AreaPerLength,
    );
    let asl = tr.value(
        ec2!("6.3.2(3) (6.28)"),
        "Longitudinal torsion steel, distributed round uk",
        "ΣAsl",
        "{TEd}·{uk}·{cot θ}/(2·{Ak}·{fyd})",
        &[("TEd", t_ed, U::Moment), ("uk", uk, U::Length), ("cot θ", cot, U::Dimensionless), ("Ak", ak, U::Area), ("fyd", mat.fyd, U::Stress)],
        t_ed * uk * cot / (2.0 * ak * mat.fyd),
        U::Area,
    );
    tr.note(|| {
        "interaction with the longitudinal steel (6.3.2(3)): ΣAsl is taken from the column bars, which carry N–M with \
         the rest (As − ΣAsl, in equal parts per bar); the reduction allowed in compressive chords is not used"
            .into()
    });
    let failure = (interaction > 1.0 + 1e-9).then(|| format!("torsion and shear crushing interaction {interaction:.2} > 1.0 (6.29); section too small"));
    let design = Ec2TorsionDesign { t_ed, tef, ak, uk, t_rd_c, required: true, cot_theta: cot, t_rd_max, interaction, ast_s, asl, failure };
    (true, Some(design))
}


/// Shear about both axes and the torsion threshold for the forces `f`.
pub(crate) fn column_shear(
    setup: &Ec2ColumnSetup,
    params: &ConcreteDesignParams,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    section: &ColumnSection,
    f: &[f64; 6],
    mut trace: Option<&mut CheckTrace>,
) -> ([Ec2ShearDesign; 2], bool, Option<Ec2TorsionDesign>) {
    let n_ed = -f[0];
    let ac = setup.base.ag;
    let mut shear = |v: f64, (bw, d): (f64, f64), k: usize, heading: &str, note: &str| {
        let mut tr = rec(&mut trace, heading);
        tr.note(|| note.to_string());
        tr.given(ec2!("6.2.1(8)"), "Web width", "bw", bw, U::Length);
        tr.given(ec2!("6.2.2(1)"), "Effective depth", "d", d, U::Length);
        let asl = tr.given(ec2!("6.2.2(1)"), "Tension reinforcement for ρl", "Asl", tension_layer_area(section, k), U::Area);
        tr.value(ec2!("6.2"), "Design shear force", "VEd", "|{V}|", &[("V", v, U::Force)], v.abs(), U::Force);
        design_shear_traced(v, n_ed, ac, bw, d, asl, false, None, mat, ndp, &mut tr)
    };
    let (note2, note3) = match setup.base.shape {
        ColumnShape::Rectangle { .. } => ("bw = b, d = h − cover; Asl: bars of the extreme layer", "bw = h, d = b − cover; Asl: bars of the extreme layer"),
        ColumnShape::Circle { .. } => (
            "circular section (not covered by EN 1992-1-1): bw = √π/2·D (square of equal area), d = 0.8·D; Asl: bars of the tension half",
            "circular section (not covered by EN 1992-1-1): bw = √π/2·D (square of equal area), d = 0.8·D; Asl: bars of the tension half",
        ),
    };
    let s2 = shear(f[1], setup.shear_geometry[0], 0, "Shear V2 (with axial force)", note2);
    let s3 = shear(f[2], setup.shear_geometry[1], 1, "Shear V3 (with axial force)", note3);
    let shears = [s2, s3];
    let (required, torsion) = {
        let mut tr = rec(&mut trace, "Torsion");
        column_torsion(setup, params, mat, ndp, f[3], &shears, &mut tr)
    };
    (shears, required, torsion)
}

#[allow(clippy::too_many_arguments)]
fn design_column(
    model: &Model,
    mut out: Ec2Design,
    shape: &SectionShape,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &ConcreteDesignParams,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    traces: Traces,
) -> Ec2Design {
    let setup = match ec2_column_setup(shape, params, mat, out.length) {
        Ok(s) => s,
        Err(e) => return out.unsupported(e),
    };
    let sides = gather(model, out.frame, results, combos, &mut out.notes);
    if sides.is_empty() {
        out.status = CheckStatus::NoResults;
        return out;
    }
    let section = &setup.section;
    let ac = setup.base.ag;
    let n_bars = section.bars.len();
    let n_max = sides.iter().flat_map(|s| s.2.forces.iter().map(|f| -f[0])).fold(0.0, f64::max);
    let as_min = (ndp.col_as_min_axial * n_max / mat.fyd).max(ndp.col_as_min_floor * ac);
    let as_max = ndp.col_as_max * ac;
    let demands_for = |as_total: f64| {
        sides
            .iter()
            .flat_map(|&(source, side, fr)| source_demands(&setup, params, mat, ndp, as_total, source, side, fr))
            .collect::<Vec<_>>()
    };
    // The bars that carry N–M: all of them less the longitudinal torsion
    // steel ΣAsl (6.3.2(3)), in equal parts per bar.
    let effective = |sec: &ColumnSection, asl_t: f64| {
        if asl_t > 0.0 {
            sec.with_bar_area(((sec.steel_area() - asl_t) / n_bars as f64).max(0.0))
        } else {
            sec.clone()
        }
    };
    // Governing ratio (and demands) for a section.
    let evaluate = |sec: &ColumnSection, asl_t: f64| {
        let eff = effective(sec, asl_t);
        let demands = demands_for(eff.steel_area());
        let surface = eff.surface();
        let mut best: Option<(f64, usize, CapacityRatio)> = None;
        let mut ratios = Vec::with_capacity(demands.len());
        for (k, d) in demands.iter().enumerate() {
            let r = surface.ratio(d.design[0], d.design[1], d.design[2]);
            ratios.push(r.ratio);
            if best.as_ref().is_none_or(|b| r.ratio > b.0) {
                best = Some((r.ratio, k, r));
            }
        }
        (best, demands, ratios)
    };
    // The steel of the design or check, with notes.
    let select = |asl_t: f64| {
        let mut notes = Vec::new();
        let picked = match params.column_mode {
            ColumnMode::Check => {
                let ast = section.steel_area();
                if ast < as_min - 1e-12 {
                    notes.push(format!("As = {:.0} mm² is below As,min = {:.0} mm² (9.5.2(2))", ast * 1e6, as_min * 1e6));
                }
                if ast > as_max + 1e-12 {
                    notes.push(format!("As = {:.0} mm² exceeds As,max = {:.0} mm² (9.5.2(3))", ast * 1e6, as_max * 1e6));
                }
                (section.clone(), evaluate(section, asl_t))
            }
            ColumnMode::Design => {
                let with_area = |a: f64| section.with_bar_area(a / n_bars as f64);
                let lo_sec = with_area(as_min.min(as_max));
                let lo = evaluate(&lo_sec, asl_t);
                if lo.0.as_ref().is_none_or(|b| b.0 <= 1.0) {
                    (lo_sec, lo)
                } else {
                    let hi_sec = with_area(as_max);
                    let hi = evaluate(&hi_sec, asl_t);
                    if hi.0.as_ref().is_some_and(|b| b.0 > 1.0) {
                        notes.push(format!("As,max = {:.1} %·Ac (9.5.2(3)) is not sufficient", 100.0 * ndp.col_as_max));
                        (hi_sec, hi)
                    } else {
                        let (mut a, mut b) = (as_min.min(as_max), as_max);
                        let mut best = (hi_sec, hi);
                        while b - a > 1.0e-5 * ac {
                            let mid = 0.5 * (a + b);
                            let sec = with_area(mid);
                            let r = evaluate(&sec, asl_t);
                            if r.0.as_ref().is_none_or(|x| x.0 <= 1.0) {
                                b = mid;
                                best = (sec, r);
                            } else {
                                a = mid;
                            }
                        }
                        best
                    }
                }
            }
        };
        (picked, notes)
    };
    let ((mut final_section, (mut best, mut demands, mut ratios)), mut select_notes) = select(0.0);

    // Shear (6.2) with the axial force and the torsion threshold.
    let mut shear_2: Option<Governed<Ec2ShearDesign>> = None;
    let mut shear_3: Option<Governed<Ec2ShearDesign>> = None;
    let mut shear_failure: Option<(String, ConcreteGoverning)> = None;
    let mut torsion_required = false;
    let mut torsion: Option<Governed<Ec2TorsionDesign>> = None;
    for &(source, side, fr) in &sides {
        for (&x, f) in fr.stations.iter().zip(&fr.forces) {
            let ([s2, s3], tors, td) = column_shear(&setup, params, mat, ndp, &final_section, f, None);
            if let Some(td) = td {
                if let (Some(m), None) = (&td.failure, &shear_failure) {
                    shear_failure = Some((m.clone(), ConcreteGoverning { source, side, station: x, item: "torsion + shear".into(), forces: *f, design: [-f[0], f[4], f[5]] }));
                }
                keep_larger(&mut torsion, Governed { source, side, value: td }, |t| t.asl);
            }
            for (sd, slot, item) in [(s2, &mut shear_2, "shear V2"), (s3, &mut shear_3, "shear V3")] {
                if let (Some(m), None) = (&sd.failure, &shear_failure) {
                    shear_failure = Some((m.clone(), ConcreteGoverning { source, side, station: x, item: item.into(), forces: *f, design: [-f[0], f[4], f[5]] }));
                }
                keep_larger(slot, Governed { source, side, value: sd }, |d| d.asw_s_required + 1e-12 * d.v_ed);
            }
            torsion_required |= tors;
        }
    }
    // Longitudinal torsion steel taken from the bars: N–M again with the rest.
    let asl_t = torsion.as_ref().map_or(0.0, |t| t.value.asl);
    if asl_t > 0.0 {
        ((final_section, (best, demands, ratios)), select_notes) = select(asl_t);
        let t = &torsion.as_ref().expect("torsion").value;
        out.notes.push(format!(
            "torsion reinforcement (6.3.2): closed links Ast/s = {:.0} mm²/m per leg in addition to the shear links, \
             ΣAsl = {:.0} mm² taken from the column bars, which carry N–M with the rest (6.3.2(3))",
            t.ast_s * 1e6,
            t.asl * 1e6
        ));
    }
    out.notes.extend(select_notes);
    let lambda_max = setup.axis3.l0 / (setup.axis3.ig / ac).sqrt();
    let lambda_max = lambda_max.max(setup.axis2.l0 / (setup.axis2.ig / ac).sqrt());
    if demands.iter().any(|d| d.slenderness.iter().any(|m| m.slender)) {
        if params.second_order == super::params::SecondOrderMethod::NominalStiffness {
            out.notes.push(
                "slender column (λ > λlim, 5.8.3.1): second-order moments by the nominal-stiffness method (5.8.7); both \
                 axes are checked together on the N–M2–M3 surface"
                    .into(),
            );
            if demands.iter().any(|d| d.slenderness.iter().any(|m| m.slender && m.stiffness.is_none())) {
                out.notes.push("ρ < 0.002 for some steel areas: nominal curvature (5.8.8) was used there (5.8.7.2(2))".into());
            }
            if demands.iter().any(|d| d.slenderness.iter().any(|m| !m.m_ed.is_finite())) {
                out.notes.push("NEd ≥ NB (5.8.7.3): the column is unstable with the nominal stiffness of the bars checked".into());
            }
        } else {
            out.notes.push(
                "slender column (λ > λlim, 5.8.3.1): second-order moments by nominal curvature (5.8.8); both axes are \
                 checked together on the N–M2–M3 surface"
                    .into(),
            );
        }
    }
    if params.sway {
        out.notes.push("unbraced (sway) column: rm = 1 and no equivalent moment; l0 must be the sway effective length (5.8.3.2(3))".into());
    }

    let mut col = Ec2ColumnDesign {
        shape: setup.base.shape,
        layout: setup.base.layout,
        mode: params.column_mode,
        bar_count: n_bars,
        bar_area: final_section.bar_area,
        as_total: final_section.steel_area(),
        rho: final_section.steel_ratio(),
        ratio: 0.0,
        capacity: None,
        n_rd0: final_section.po(),
        n_rdt: final_section.phi_pnt(),
        as_min,
        as_max,
        slenderness: Vec::new(),
        lambda_max,
        shear_2,
        shear_3,
        torsion_required,
        torsion: torsion.clone(),
        interaction: Some(ColumnInteraction {
            section: effective(&final_section, asl_t),
            demands: demands
                .iter()
                .zip(&ratios)
                .map(|(d, &ratio)| DemandPoint { source: d.source, side: d.side, station: d.station, design: d.design, ratio })
                .collect(),
            governing: best.as_ref().map(|b| b.1),
        }),
    };
    let mut overstressed = false;
    let mut traced: Option<(usize, Option<CapacityRatio>)> = None;
    let index_of = |g: &ConcreteGoverning| demands.iter().position(|d| d.source == g.source && d.side == g.side && d.station == g.station);
    if let Some((ratio, k, cap)) = best {
        let d = &demands[k];
        col.ratio = ratio;
        col.capacity = Some(cap);
        col.slenderness = d.slenderness.to_vec();
        out.ratio = Some(ratio);
        overstressed |= ratio > 1.0;
        out.governing = Some(ConcreteGoverning {
            source: d.source,
            side: d.side,
            station: d.station,
            item: if cap.axial_limit { "axial resistance NRd,0".into() } else { "N-M2-M3 interaction".into() },
            forces: d.forces,
            design: d.design,
        });
        traced = Some((k, Some(cap)));
    }
    if let Some((msg, g)) = shear_failure {
        out.notes.push(msg);
        if !overstressed {
            traced = index_of(&g).map(|k| (k, None));
            out.governing = Some(g);
        }
        overstressed = true;
    }
    out.status = if overstressed { CheckStatus::Overstressed } else { CheckStatus::Pass };
    if let (Some((k, cap)), Some(g), true) = (traced, &out.governing, traces.keep()) {
        let note = (params.column_mode == ColumnMode::Design).then(|| {
            "bar area from the design: the smallest steel area between As,min and As,max (9.5.2) that satisfies every \
             demand of the designed result sources"
                .to_string()
        });
        let note = match (note, asl_t > 0.0) {
            (n, false) => n,
            (n, true) => Some(format!(
                "{}the bars carry N–M less the longitudinal torsion steel ΣAsl = {:.0} mm² (6.3.2(3)): {} bars of {:.0} mm² each",
                n.map_or(String::new(), |n| format!("{n}; ")),
                asl_t * 1e6,
                n_bars,
                effective(&final_section, asl_t).bar_area * 1e6
            )),
        };
        out.trace = Some(column_trace(model, results, out.frame, &setup, params, mat, ndp, &effective(&final_section, asl_t), &demands[k], cap, Some(&g.item), note));
    }
    out.column = Some(col);
    out
}
