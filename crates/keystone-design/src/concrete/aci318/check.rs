//! Reinforced-concrete design driver: evaluates every output station of
//! every requested result source (both envelope sides) and reports required
//! reinforcement (beams) or the governing capacity ratio (columns).

use super::beam::{
    CompressionFlange, FlexureCheck, FlexureDesign, ShearCheck, ShearDesign, TorsionDesign,
    check_flexure_flanged_traced, check_flexure_traced, check_shear_traced, design_flexure_min_traced,
    design_flexure_tee_traced, design_flexure_traced, design_shear_traced, design_torsion_rect_traced,
    torsion_threshold_traced,
};
use crate::concrete::flange::SlabFlange;
use super::column::{AxisInput, Magnification, magnify_nonsway, magnify_sway};
use crate::concrete::diagram::{ColumnInteraction, DemandPoint};
use crate::concrete::section::{CapacityRatio, ColumnSection, ColumnShape};
use super::params::{
    BeamMode, ColumnLayout, ColumnMode, ConcreteDesignParams, ConcreteDesignSettings,
    ConcreteMaterial, ConcreteMemberType, Confinement, PHI_SHEAR,
};
use super::trace::{Rec, beam_trace, column_trace};
use crate::common::dispatch::Traces;
use crate::common::status::{CheckStatus, EnvelopeSide};
use crate::common::trace::{CheckTrace, Comparison, TraceUnit as U};
use keystone_core::{FrameId, MaterialKind, Model, ResultSource, SectionShape};
use keystone_solver::{AnalysisResults, FrameResult};
use serde::Serialize;
use std::f64::consts::PI;

/// Resolved member type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ConcreteMemberKind {
    Beam,
    Column,
}

/// A value together with the result source and envelope side it came from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Governed<T> {
    pub source: ResultSource,
    pub side: EnvelopeSide,
    pub value: T,
}

/// Where the governing requirement occurred.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConcreteGoverning {
    pub source: ResultSource,
    pub side: EnvelopeSide,
    /// Distance from joint i, m.
    pub station: f64,
    /// What governs ("P-M2-M3", "bottom flexure (+M3)", "shear V2", ...).
    pub item: String,
    /// Analysis forces [P, V2, V3, T, M2, M3] at the station.
    pub forces: [f64; 6],
    /// Design actions (Pu compression positive, Mu2, Mu3) after moment
    /// magnification (columns) or (Pu, 0, Mu3) for beams.
    pub design: [f64; 3],
}

/// Beam requirements at one station (envelope over all sources).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BeamStation {
    pub station: f64,
    /// Longitudinal steel at the top and bottom faces, m² (tension steel of
    /// one moment sign and compression steel of the other).
    pub as_top: f64,
    pub as_bottom: f64,
    /// Shear reinforcement Av/s (all legs), m²/m.
    pub av_s: f64,
    /// Design for +M3 (bottom in tension) with the largest required steel.
    pub positive: Option<Governed<FlexureDesign>>,
    /// Design for −M3 (top in tension) with the largest required steel.
    pub negative: Option<Governed<FlexureDesign>>,
    pub shear: Option<Governed<ShearDesign>>,
    pub torsion: Option<Governed<TorsionDesign>>,
    /// Check mode: largest demand/capacity ratio at the station (0 in design mode).
    pub ratio: f64,
    /// Check mode: the flexural and shear checks with the largest ratio.
    pub flexure_check: Option<Governed<FlexureCheck>>,
    pub shear_check: Option<Governed<ShearCheck>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BeamDesign {
    /// Width of a rectangular beam; the web width bw of a T- or L-beam.
    pub width: f64,
    pub depth: f64,
    /// T- and L-beams: effective flange width be (6.3.2.1) and flange thickness hf, m.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flange: Option<[f64; 2]>,
    /// Effective depths for +M3 (bottom steel) and −M3 (top steel), m.
    pub d_bottom: f64,
    pub d_top: f64,
    pub mode: BeamMode,
    /// Check mode: provided top and bottom steel (m²) and stirrups Av/s (m²/m).
    pub provided: Option<[f64; 3]>,
    /// Check mode: largest demand/capacity ratio over all stations.
    pub ratio: Option<f64>,
    pub stations: Vec<BeamStation>,
    pub max_as_top: f64,
    pub max_as_bottom: f64,
    pub max_av_s: f64,
    /// Torsion exceeded the threshold somewhere (At/s, Al reported per station).
    pub torsion_required: bool,
    pub max_at_s: f64,
    pub max_al: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ColumnDesign {
    pub shape: ColumnShape,
    pub layout: ColumnLayout,
    pub mode: ColumnMode,
    pub confinement: Confinement,
    pub bar_count: usize,
    /// Area of one bar and of all bars (required in design mode), m².
    pub bar_area: f64,
    pub as_total: f64,
    pub rho: f64,
    /// Governing capacity ratio (radial method, magnified moments).
    pub ratio: f64,
    /// Strength reduction factor at the governing capacity point (the
    /// compression-controlled value where the φPn,max cut-off governs).
    pub phi: f64,
    /// Ratio evaluation at the governing demand.
    pub capacity: Option<CapacityRatio>,
    pub po: f64,
    pub phi_pn_max: f64,
    pub phi_pnt: f64,
    /// Slenderness about local 3 and local 2 for the governing demand's source.
    pub slenderness: Vec<Magnification>,
    /// Largest k·ℓu/r over both axes.
    pub klu_r_max: f64,
    pub shear_2: Option<Governed<ShearDesign>>,
    pub shear_3: Option<Governed<ShearDesign>>,
    pub torsion_required: bool,
    /// Section and design actions for the interaction diagram (not serialised).
    #[serde(skip)]
    pub interaction: Option<ColumnInteraction>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConcreteDesign {
    pub frame: FrameId,
    pub frame_name: String,
    pub section_name: String,
    pub length: f64,
    pub kind: Option<ConcreteMemberKind>,
    pub status: CheckStatus,
    /// Column capacity ratio, or the beam ratio in beam check mode; `None`
    /// for beams in design mode (see the required areas).
    pub ratio: Option<f64>,
    pub governing: Option<ConcreteGoverning>,
    pub material: Option<ConcreteMaterial>,
    pub beam: Option<BeamDesign>,
    pub column: Option<ColumnDesign>,
    pub notes: Vec<String>,
    /// Calculation trace of the governing point (see [`trace_frame_at`]
    /// for any other point).
    ///
    /// [`trace_frame_at`]: super::trace_frame_at
    pub trace: Option<CheckTrace>,
}

impl ConcreteDesign {
    fn empty(model: &Model, frame: FrameId) -> Self {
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

pub(crate) type SideResult<'a> = (ResultSource, EnvelopeSide, &'a FrameResult);

/// Both envelope sides of every source that has results for the frame.
pub(crate) fn gather<'a>(
    model: &Model,
    frame: FrameId,
    results: &'a AnalysisResults,
    combos: &[ResultSource],
    notes: &mut Vec<String>,
) -> Vec<SideResult<'a>> {
    let mut out = Vec::new();
    for &source in combos {
        let Some((max, min)) = results.envelope(source) else {
            notes.push(format!(
                "{}: no static or envelope results",
                model.source_name(source)
            ));
            continue;
        };
        if std::ptr::eq(max, min) {
            if let Some(r) = max.frames.get(&frame) {
                out.push((source, EnvelopeSide::Max, r));
            }
        } else {
            for (side, r) in [(EnvelopeSide::Max, max), (EnvelopeSide::Min, min)] {
                if let Some(fr) = r.frames.get(&frame) {
                    out.push((source, side, fr));
                }
            }
        }
    }
    out
}

/// Member type of a frame: `Auto` makes vertical members (horizontal
/// projection below 0.1 % of the length, as for the local axes) columns.
pub fn resolve_kind(model: &Model, frame: FrameId, kind: ConcreteMemberType) -> ConcreteMemberKind {
    match kind {
        ConcreteMemberType::Beam => ConcreteMemberKind::Beam,
        ConcreteMemberType::Column => ConcreteMemberKind::Column,
        ConcreteMemberType::Auto => {
            let (a, b) = model.frame_endpoints(frame);
            let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            let horizontal = (d[0] * d[0] + d[1] * d[1]).sqrt();
            if len > 0.0 && horizontal < 1.0e-3 * len {
                ConcreteMemberKind::Column
            } else {
                ConcreteMemberKind::Beam
            }
        }
    }
}

/// Section shape and design material of a concrete frame, or why it
/// cannot be designed.
pub(crate) fn frame_material(
    model: &Model,
    frame_id: FrameId,
    params: &ConcreteDesignParams,
) -> Result<(SectionShape, ConcreteMaterial), String> {
    let Some(frame) = model.frames.get(frame_id) else {
        return Err("frame does not exist".into());
    };
    if let Err(e) = params.validate() {
        return Err(format!("invalid design parameters: {e}"));
    }
    let Some(section) = model.sections.get(frame.section) else {
        return Err("frame section is missing".into());
    };
    let Some(material) = model.materials.get(section.material) else {
        return Err("section material is missing".into());
    };
    if section.is_tapered() {
        return Err(crate::common::tapered_refusal(section, "concrete design"));
    }
    if model.frame_is_curved(frame_id) {
        return Err(crate::common::curved_refusal(frame, "concrete design"));
    }
    if material.kind != MaterialKind::Concrete {
        return Err(format!("material '{}' is not concrete", material.name));
    }
    if !(material.fc > 0.0) {
        return Err(format!(
            "material '{}' has no specified compressive strength f'c",
            material.name
        ));
    }
    let mat = ConcreteMaterial::new(
        material.fc,
        material.e,
        params.fy,
        params.fyt,
        params.lambda,
    );
    Ok((section.shape.clone(), mat))
}

/// Designs one concrete frame for the given result sources.
pub fn design_frame(
    model: &Model,
    frame_id: FrameId,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &ConcreteDesignParams,
) -> ConcreteDesign {
    design_frame_with(model, frame_id, results, combos, params, Traces::Keep, None)
}

/// [`design_frame`], building the calculation record of the governing point or not.
pub(crate) fn design_frame_with(
    model: &Model,
    frame_id: FrameId,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &ConcreteDesignParams,
    traces: Traces,
    settings: Option<&ConcreteDesignSettings>,
) -> ConcreteDesign {
    let mut out = ConcreteDesign::empty(model, frame_id);
    out.notes.extend(params.input_notes(model));
    // Axis distances from the nominal cover, fy from the rebar grades.
    let params = &params.resolved(model);
    let (shape, mat) = match frame_material(model, frame_id, params) {
        Ok(v) => v,
        Err(e) => return out.unsupported(e),
    };
    out.material = Some(mat);
    let kind = resolve_kind(model, frame_id, params.member_type);
    out.kind = Some(kind);
    if mat.fc > 0.0 && mat.fc / 1.0e6 < 17.0 {
        out.notes
            .push("f'c below 17 MPa, the minimum of 19.2.1.1".into());
    }
    match kind {
        ConcreteMemberKind::Beam => design_beam(model, out, &shape, results, combos, params, &mat, traces),
        ConcreteMemberKind::Column => {
            design_column(model, out, &shape, results, combos, params, &mat, traces, settings)
        }
    }
}

/// Designs every frame whose section material is concrete. Shapes outside
/// the implemented scope are returned with a `NotSupported` status. Frames
/// are designed in parallel; the results are in frame order.
pub fn design_model(
    model: &Model,
    results: &AnalysisResults,
    combos: &[ResultSource],
    settings: &ConcreteDesignSettings,
) -> Vec<ConcreteDesign> {
    design_model_with(model, results, combos, settings, Traces::Keep)
}

/// [`design_model`], building the calculation records or not.
pub(crate) fn design_model_with(
    model: &Model,
    results: &AnalysisResults,
    combos: &[ResultSource],
    settings: &ConcreteDesignSettings,
    traces: Traces,
) -> Vec<ConcreteDesign> {
    let frames = crate::common::member_sets::concrete_frames(model);
    crate::common::member_sets::design_concrete_frames_aci(model, &frames, results, combos, settings, traces)
}

pub(crate) fn keep_larger<T>(slot: &mut Option<Governed<T>>, new: Governed<T>, key: impl Fn(&T) -> f64) {
    if slot
        .as_ref()
        .is_none_or(|g| key(&new.value) > key(&g.value))
    {
        *slot = Some(new);
    }
}

/// Beam geometry derived from the section and the covers: the web (the
/// whole rectangle of a rectangular beam) and, for T- and L-beams, the flange
/// at the top (+2) face.
#[derive(Debug, Clone)]
pub(crate) struct BeamGeometry {
    /// Web width bw (the width of a rectangular beam) and overall depth.
    pub b: f64,
    pub h: f64,
    /// Area of the web, bw·h (shear and torsion use the web only).
    pub ag: f64,
    /// Flange of a T- or L-beam (top face).
    pub flange: Option<SlabFlange>,
    /// Member length and the clear span ℓn (length less the end offsets).
    pub span: f64,
    pub clear_span: f64,
    pub d_bottom: f64,
    pub d_top: f64,
    /// Face to closed-stirrup centreline at the sides, top and bottom.
    pub inset_side: f64,
    pub inset_top: f64,
    pub inset_bottom: f64,
    /// Closed-stirrup centreline dimensions.
    pub x1: f64,
    pub y1: f64,
}

pub(crate) fn beam_geometry(
    shape: &SectionShape,
    params: &ConcreteDesignParams,
) -> Result<BeamGeometry, String> {
    let standard = shape.design_shape();
    if matches!(*standard, SectionShape::Designed(_)) {
        return Err(crate::common::designed_refusal("concrete beam design"));
    }
    let (h, b, section_flange) = match *standard {
        SectionShape::Rectangle { depth, width } => (depth, width, None),
        SectionShape::Tee { depth, flange_width, flange_thickness, web_thickness, .. } => {
            if !(flange_thickness < depth) {
                return Err("the flange of the Tee section is not thinner than its depth".into());
            }
            (depth, web_thickness, Some(crate::concrete::flange::section_flange(flange_width, flange_thickness, web_thickness)))
        }
        _ => {
            return Err(format!(
                "beam design supports rectangular and Tee sections only (section is {})",
                shape.kind_label()
            ));
        }
    };
    let d_bottom = h - params.cover_bottom;
    let d_top = h - params.cover_top;
    if params.cover_top + params.cover_bottom >= h || 2.0 * params.cover_side >= b {
        return Err("covers leave no room for the reinforcement".into());
    }
    // Closed-stirrup centreline: bar centre minus half a bar and half a stirrup.
    let inset = |cover: f64| {
        let v = cover - 0.5 * (params.bar_diameter + params.stirrup_diameter);
        if v > 0.0 { v } else { cover }
    };
    let (inset_side, inset_top, inset_bottom) = (
        inset(params.cover_side),
        inset(params.cover_top),
        inset(params.cover_bottom),
    );
    Ok(BeamGeometry {
        b,
        h,
        ag: b * h,
        flange: section_flange,
        span: 0.0,
        clear_span: 0.0,
        d_bottom,
        d_top,
        inset_side,
        inset_top,
        inset_bottom,
        x1: b - 2.0 * inset_side,
        y1: h - inset_top - inset_bottom,
    })
}

/// [`beam_geometry`] of frame `frame` of `model`: the spans, and the flange
/// of a T- or L-beam from the design parameters (slab areas or a given
/// width) when the section is rectangular.
pub(crate) fn beam_geometry_in(
    model: &Model,
    frame: FrameId,
    shape: &SectionShape,
    params: &ConcreteDesignParams,
) -> Result<BeamGeometry, String> {
    use crate::concrete::flange::{FlangeInput, given_flange, slab_flange};
    let mut geo = beam_geometry(shape, params)?;
    let f = model.frames.get(frame).ok_or("frame does not exist")?;
    geo.span = model.frame_length(frame);
    geo.clear_span = (geo.span - f.offsets.i - f.offsets.j).max(0.0);
    if geo.flange.is_none() {
        geo.flange = match params.flange {
            FlangeInput::None => None,
            FlangeInput::Given { width, thickness } => {
                if !(thickness < geo.h) {
                    return Err("the given flange is not thinner than the beam".into());
                }
                Some(given_flange(width.max(geo.b), thickness, geo.b))
            }
            FlangeInput::FromSlab => slab_flange(model, frame, geo.b, geo.h)?,
        };
    }
    Ok(geo)
}

/// The ACI 318-19 effective flange width of a T- or L-beam (6.3.2.1), with
/// its derivation in `tr`.
pub(crate) fn aci_flange_width(geo: &BeamGeometry, tr: &mut Rec) -> Option<f64> {
    let fl = geo.flange.as_ref()?;
    Some(fl.aci_width_traced(geo.b, geo.clear_span, tr))
}

/// Designs of one beam station for one force vector.
pub(super) struct BeamSample {
    pub positive: Option<FlexureDesign>,
    pub negative: Option<FlexureDesign>,
    pub shear: ShearDesign,
    pub torsion: TorsionDesign,
    /// Check mode: checks of the provided bars, the largest ratio and what it is.
    pub flexure_check: Option<FlexureCheck>,
    pub shear_check: Option<ShearCheck>,
    pub ratio: f64,
    pub item: &'static str,
}

/// Item names of the beam checks.
pub(crate) const ITEM_FLEX_POS: &str = "bottom flexure (+M3)";
pub(crate) const ITEM_FLEX_NEG: &str = "top flexure (−M3)";
pub(crate) const ITEM_SHEAR: &str = "shear V2";
pub(crate) const ITEM_TORSION: &str = "shear + torsion stirrups";

/// Largest of the check ratios and its item.
pub(crate) fn governing_ratio(m3: f64, flexure: Option<f64>, shear: Option<f64>, torsion: Option<f64>) -> (f64, &'static str) {
    let flex_item = if m3 >= 0.0 { ITEM_FLEX_POS } else { ITEM_FLEX_NEG };
    [(flexure, flex_item), (shear, ITEM_SHEAR), (torsion, ITEM_TORSION)]
        .into_iter()
        .filter_map(|(r, item)| Some((r?, item)))
        .fold((0.0, flex_item), |best, x| if x.0 > best.0 { x } else { best })
}

/// Recorder writing to a new section of `trace` (or nowhere).
pub(crate) fn rec<'a>(trace: &'a mut Option<&mut CheckTrace>, heading: &str) -> Rec<'a> {
    Rec::new(trace.as_deref_mut().map(|t| t.section(heading)))
}

/// Flexure, shear and torsion design for the forces `f` = [P, V2, V3, T,
/// M2, M3] at one station, recording the steps when `trace` is given.
pub(super) fn beam_sample(
    geo: &BeamGeometry,
    be: Option<f64>,
    params: &ConcreteDesignParams,
    mat: &ConcreteMaterial,
    f: &[f64; 6],
    mut trace: Option<&mut CheckTrace>,
) -> BeamSample {
    let (p, v2, t, m3) = (f[0], f[1], f[3], f[5]);
    let nu = -p;
    // T- and L-beams: the flange is at the top face, in compression for +M3.
    let flange = match (be, &geo.flange) {
        (Some(be), Some(fl)) if be > geo.b => Some(CompressionFlange { width: be, thickness: fl.thickness }),
        _ => None,
    };
    // 9.6.1.2: with the flange in tension, a statically determinate beam
    // takes bw = min(bf, 2·bw) for As,min.
    let b_min_tension_flange = match be {
        Some(be) if params.statically_determinate => be.min(2.0 * geo.b).max(geo.b),
        _ => geo.b,
    };
    let flexure_tee = |d: f64, d_prime: f64, fl: CompressionFlange, tr: &mut Rec| {
        tr.given(aci!("9.7.1"), "Depth of the tension steel", "d", d, U::Length);
        tr.given(aci!("9.7.1"), "Depth of the compression-face steel", "d'", d_prime, U::Length);
        tr.given(aci!("6.3.2.1"), "Effective flange width (flange in compression)", "be", fl.width, U::Length);
        tr.given(aci!("6.3.2.1"), "Flange thickness", "hf", fl.thickness, U::Length);
        tr.value(aci!("9.4.1"), "Factored moment", "Mu", "|{M3}|", &[("M3", m3, U::Moment)], m3.abs(), U::Moment);
        design_flexure_tee_traced(geo.b, fl, d, d_prime, m3, mat, params.four_thirds_rule, params.beam_rho_max, tr)
    };
    let flexure_web = |d: f64, d_prime: f64, tr: &mut Rec| {
        tr.note(|| "flange in tension: the compression zone is the web (bw)".into());
        if let Some(be) = be {
            let ln = geo.clear_span;
            tr.value(
                aci!("24.3.4"),
                "Width over which part of the tension steel is distributed (flange in tension)",
                "b,dist",
                "min({be}, {ℓn}/10)",
                &[("be", be, U::Length), ("ℓn", ln, U::Length)],
                be.min(ln / 10.0),
                U::Length,
            );
            if be > ln / 10.0 {
                tr.note(|| "be > ℓn/10: additional bonded longitudinal reinforcement is required in the outer portions of the flange (24.3.4)".into());
            }
            if params.statically_determinate {
                tr.note(|| "statically determinate beam with the flange in tension: As,min uses min(bf, 2·bw) (9.6.1.2)".into());
            } else {
                tr.note(|| "statically indeterminate beam: As,min uses bw (9.6.1.2); set the beam as statically determinate for a cantilever".into());
            }
        }
        tr.given(aci!("9.7.1"), "Depth of the tension steel", "d", d, U::Length);
        tr.given(aci!("9.7.1"), "Depth of the compression-face steel", "d'", d_prime, U::Length);
        tr.value(aci!("9.4.1"), "Factored moment", "Mu", "|{M3}|", &[("M3", m3, U::Moment)], m3.abs(), U::Moment);
        design_flexure_min_traced(geo.b, b_min_tension_flange, d, d_prime, m3, mat, params.four_thirds_rule, params.beam_rho_max, tr)
    };
    let flexure = |d: f64, d_prime: f64, tr: &mut Rec| {
        tr.given(
            aci!("9.7.1"),
            "Depth of the tension steel",
            "d",
            d,
            U::Length,
        );
        tr.given(
            aci!("9.7.1"),
            "Depth of the compression-face steel",
            "d'",
            d_prime,
            U::Length,
        );
        tr.value(
            aci!("9.4.1"),
            "Factored moment",
            "Mu",
            "|{M3}|",
            &[("M3", m3, U::Moment)],
            m3.abs(),
            U::Moment,
        );
        design_flexure_traced(
            geo.b,
            d,
            d_prime,
            m3,
            mat,
            params.four_thirds_rule,
            params.beam_rho_max,
            tr,
        )
    };
    let (mut positive, mut negative) = (None, None);
    if m3 > 0.0 {
        let mut tr = rec(&mut trace, "Flexure, +M3 (bottom steel in tension)");
        positive = Some(match flange {
            Some(fl) => flexure_tee(geo.d_bottom, params.cover_top, fl, &mut tr),
            None => flexure(geo.d_bottom, params.cover_top, &mut tr),
        });
    } else if m3 < 0.0 {
        let mut tr = rec(&mut trace, "Flexure, −M3 (top steel in tension)");
        negative = Some(if geo.flange.is_some() {
            flexure_web(geo.d_top, params.cover_bottom, &mut tr)
        } else {
            flexure(geo.d_top, params.cover_bottom, &mut tr)
        });
    } else {
        rec(&mut trace, "Flexure").note(|| "M3 = 0: no flexural demand at this point".into());
    }
    let shear = {
        let mut tr = rec(&mut trace, "Shear V2");
        let d = geo.d_bottom.min(geo.d_top);
        tr.given(aci!("22.5.2.1"), "Web width", "bw", geo.b, U::Length);
        tr.value(
            aci!("22.5.2.1"),
            "Effective depth for shear (smaller of the two)",
            "d",
            "min({d,bot}, {d,top})",
            &[
                ("d,bot", geo.d_bottom, U::Length),
                ("d,top", geo.d_top, U::Length),
            ],
            d,
            U::Length,
        );
        design_shear_traced(v2, nu, geo.ag, geo.b, d, mat, &mut tr)
    };
    let torsion = {
        let mut tr = rec(&mut trace, "Torsion");
        design_torsion_rect_traced(t, geo.b, geo.h, geo.x1, geo.y1, nu, &shear, mat, &mut tr)
    };
    let (mut flexure_check, mut shear_check, mut ratio, mut item) = (None, None, 0.0, ITEM_FLEX_POS);
    if params.beam_mode == BeamMode::Check {
        let bars = &params.beam_bars;
        let (top, bottom) = (bars.as_top(), bars.as_bottom());
        if m3 != 0.0 {
            let (heading, d, as_t, d_prime, as_c) = if m3 > 0.0 {
                ("Flexural strength, +M3 (provided bars)", geo.d_bottom, bottom, params.cover_top, top)
            } else {
                ("Flexural strength, −M3 (provided bars)", geo.d_top, top, params.cover_bottom, bottom)
            };
            let mut tr = rec(&mut trace, heading);
            tr.given(aci!("9.7.1"), "Depth of the tension steel", "d", d, U::Length);
            tr.given(aci!("9.7.1"), "Depth of the compression-face steel", "d'", d_prime, U::Length);
            flexure_check = Some(if geo.flange.is_some() {
                let (fl, b_min) = if m3 > 0.0 { (flange, geo.b) } else { (None, b_min_tension_flange) };
                if let Some(fl) = fl {
                    tr.given(aci!("6.3.2.1"), "Effective flange width (flange in compression)", "be", fl.width, U::Length);
                    tr.given(aci!("6.3.2.1"), "Flange thickness", "hf", fl.thickness, U::Length);
                } else {
                    tr.note(|| "flange in tension: the compression zone is the web (bw)".into());
                }
                check_flexure_flanged_traced(geo.b, fl, b_min, geo.h, d, as_t, d_prime, as_c, m3, mat, &mut tr)
            } else {
                check_flexure_traced(geo.b, geo.h, d, as_t, d_prime, as_c, m3, mat, &mut tr)
            });
        }
        let mut tr = rec(&mut trace, "Shear strength (provided stirrups)");
        let av_s = bars.av_s(params.stirrup_diameter);
        let sc = check_shear_traced(&shear, Some(&torsion), av_s, mat, &mut tr);
        (ratio, item) = governing_ratio(m3, flexure_check.as_ref().map(|c| c.ratio), Some(sc.ratio), sc.torsion_ratio);
        shear_check = Some(sc);
    }
    BeamSample {
        positive,
        negative,
        shear,
        torsion,
        flexure_check,
        shear_check,
        ratio,
        item,
    }
}

#[allow(clippy::too_many_arguments)]
fn design_beam(
    model: &Model,
    mut out: ConcreteDesign,
    shape: &SectionShape,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &ConcreteDesignParams,
    mat: &ConcreteMaterial,
    traces: Traces,
) -> ConcreteDesign {
    let geo = match beam_geometry_in(model, out.frame, shape, params) {
        Ok(g) => g,
        Err(e) => return out.unsupported(e),
    };
    let (b, h, d_bottom, d_top, ag) = (geo.b, geo.h, geo.d_bottom, geo.d_top, geo.ag);
    let be = aci_flange_width(&geo, &mut Rec::off());
    if let Some(fl) = &geo.flange {
        out.notes.push(format!(
            "{}; effective width be = {:.0} mm, hf = {:.0} mm (6.3.2.1); shear and torsion use the web",
            fl.describe(),
            be.unwrap_or(b) * 1e3,
            fl.thickness * 1e3
        ));
        out.notes.extend(fl.notes.iter().cloned());
    }
    let sides = gather(model, out.frame, results, combos, &mut out.notes);
    if sides.is_empty() {
        out.status = CheckStatus::NoResults;
        return out;
    }
    let n_st = sides.iter().map(|s| s.2.stations.len()).min().unwrap_or(0);
    let stations_x = &sides[0].2.stations;
    let mut stations = Vec::with_capacity(n_st);
    let mut failure: Option<(String, ConcreteGoverning)> = None;
    let check = params.beam_mode == BeamMode::Check;
    // Check mode: the largest ratio and where it occurs.
    let mut check_best: Option<(f64, ConcreteGoverning)> = None;
    let (mut max_m2, mut max_m3, mut max_v3, mut max_p) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for i in 0..n_st {
        let x = stations_x[i];
        let mut st = BeamStation {
            station: x,
            as_top: 0.0,
            as_bottom: 0.0,
            av_s: 0.0,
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
            let nu = -p;
            let mut fail = |msg: &Option<String>, item: &str, design: [f64; 3]| {
                if let (Some(m), None) = (msg, &failure) {
                    failure = Some((
                        m.clone(),
                        ConcreteGoverning {
                            source,
                            side,
                            station: x,
                            item: item.to_string(),
                            forces: f,
                            design,
                        },
                    ));
                }
            };
            let sample = beam_sample(&geo, be, params, mat, &f, None);
            if check {
                if check_best.as_ref().is_none_or(|b| sample.ratio > b.0) {
                    check_best = Some((
                        sample.ratio,
                        ConcreteGoverning {
                            source,
                            side,
                            station: x,
                            item: sample.item.to_string(),
                            forces: f,
                            design: [nu, 0.0, m3],
                        },
                    ));
                }
                st.ratio = st.ratio.max(sample.ratio);
                if let Some(c) = sample.flexure_check {
                    keep_larger(&mut st.flexure_check, Governed { source, side, value: c }, |c| c.ratio);
                }
                if let Some(c) = sample.shear_check {
                    keep_larger(&mut st.shear_check, Governed { source, side, value: c }, |c| {
                        c.ratio.max(c.torsion_ratio.unwrap_or(0.0))
                    });
                }
            }
            if let Some(fd) = sample.positive {
                if !check {
                    fail(&fd.failure, ITEM_FLEX_POS, [nu, 0.0, m3]);
                }
                keep_larger(
                    &mut st.positive,
                    Governed {
                        source,
                        side,
                        value: fd,
                    },
                    |d| d.as_required,
                );
            } else if let Some(fd) = sample.negative {
                if !check {
                    fail(&fd.failure, ITEM_FLEX_NEG, [nu, 0.0, m3]);
                }
                keep_larger(
                    &mut st.negative,
                    Governed {
                        source,
                        side,
                        value: fd,
                    },
                    |d| d.as_required,
                );
            }
            let (sd, td) = (sample.shear, sample.torsion);
            fail(&sd.failure, ITEM_SHEAR, [nu, 0.0, m3]);
            fail(&td.failure, "shear + torsion", [nu, 0.0, m3]);
            keep_larger(
                &mut st.shear,
                Governed {
                    source,
                    side,
                    value: sd,
                },
                |d| d.av_s_required + 1e-12 * d.vu,
            );
            keep_larger(
                &mut st.torsion,
                Governed {
                    source,
                    side,
                    value: td,
                },
                |d| d.tu,
            );
        }
        let pos = st.positive.as_ref().map(|g| &g.value);
        let neg = st.negative.as_ref().map(|g| &g.value);
        st.as_bottom = pos
            .map_or(0.0, |d| d.as_required)
            .max(neg.map_or(0.0, |d| d.as_compression));
        st.as_top = neg
            .map_or(0.0, |d| d.as_required)
            .max(pos.map_or(0.0, |d| d.as_compression));
        st.av_s = st.shear.as_ref().map_or(0.0, |g| g.value.av_s_required);
        stations.push(st);
    }
    let fold = |f: &dyn Fn(&BeamStation) -> f64| stations.iter().map(f).fold(0.0, f64::max);
    let tors = |st: &BeamStation| st.torsion.as_ref().map(|g| g.value.clone());
    let torsion_required = stations.iter().any(|s| tors(s).is_some_and(|t| t.required));
    let bars = &params.beam_bars;
    let mut beam = BeamDesign {
        width: b,
        depth: h,
        flange: geo.flange.as_ref().map(|fl| [be.unwrap_or(b), fl.thickness]),
        d_bottom,
        d_top,
        mode: params.beam_mode,
        provided: check.then(|| [bars.as_top(), bars.as_bottom(), bars.av_s(params.stirrup_diameter)]),
        ratio: None,
        max_as_top: fold(&|s| s.as_top),
        max_as_bottom: fold(&|s| s.as_bottom),
        max_av_s: fold(&|s| s.av_s),
        torsion_required,
        max_at_s: fold(&|s| tors(s).map_or(0.0, |t| t.at_s)),
        max_al: fold(&|s| tors(s).map_or(0.0, |t| t.al)),
        stations,
    };
    if torsion_required {
        out.notes.push(
            "torsion design required (Tu ≥ φTth, 22.7.4.1): closed stirrups At/s and \
             longitudinal Al are reported in addition to Av/s and the flexural steel"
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
    if max_p > 0.10 * mat.fc * ag {
        out.notes.push(format!(
            "axial force up to {:.0} kN exceeds 0.10·f'c·Ag = {:.0} kN; flexure is designed \
             ignoring axial force — consider designing the member as a column",
            max_p / 1e3,
            0.10 * mat.fc * ag / 1e3
        ));
    }
    if check {
        let below_min = beam.stations.iter().any(|s| {
            s.flexure_check.as_ref().is_some_and(|c| c.value.below_min) || s.shear_check.as_ref().is_some_and(|c| c.value.below_min)
        });
        if below_min {
            out.notes.push("provided bars or stirrups are below the code minimum somewhere (9.6.1.2, 9.6.3.4); see the check sheet".into());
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
        // Governing: the station needing the most longitudinal steel.
        let best = beam
            .stations
            .iter()
            .flat_map(|s| {
                [
                    (
                        s.as_bottom,
                        s.positive.as_ref(),
                        "bottom flexure (+M3)",
                        s.station,
                    ),
                    (
                        s.as_top,
                        s.negative.as_ref(),
                        "top flexure (−M3)",
                        s.station,
                    ),
                ]
            })
            .filter(|(_, g, _, _)| g.is_some())
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, Some(g), item, x)) = best {
            let forces = sides
                .iter()
                .find(|s| s.0 == g.source && s.1 == g.side)
                .and_then(|s| {
                    s.2.stations
                        .iter()
                        .position(|&sx| sx == x)
                        .map(|k| s.2.forces[k])
                })
                .unwrap_or([0.0; 6]);
            out.governing = Some(ConcreteGoverning {
                source: g.source,
                side: g.side,
                station: x,
                item: item.to_string(),
                forces,
                design: [-forces[0], 0.0, forces[5]],
            });
        }
    }
    if let Some(g) = out.governing.as_ref().filter(|_| traces.keep()) {
        let trace = sides
            .iter()
            .find(|s| s.0 == g.source && s.1 == g.side)
            .and_then(|s| {
                let k = s.2.stations.iter().position(|&sx| sx == g.station)?;
                Some(beam_trace(
                    model,
                    results,
                    out.frame,
                    &geo,
                    params,
                    mat,
                    (g.source, g.side, g.station),
                    &s.2.forces[k],
                    Some(&g.item),
                ))
            });
        out.trace = trace;
    }
    out.beam = Some(beam);
    out
}

/// Default bar layout: bars at no more than ~150 mm centres.
pub(crate) fn default_layout(shape: &ColumnShape, cover: f64) -> ColumnLayout {
    let spacing = 0.15;
    match *shape {
        ColumnShape::Rectangle { h, b } => {
            let count = |dim: f64| (((dim - 2.0 * cover) / spacing).ceil() as usize + 1).max(2);
            ColumnLayout::Rectangular {
                bars_along_3: count(b),
                bars_along_2: count(h),
            }
        }
        ColumnShape::Circle { d } => ColumnLayout::Circular {
            bars: ((PI * (d - 2.0 * cover) / spacing).ceil() as usize).max(6),
        },
    }
}

pub(super) struct ColumnDemand {
    pub source: ResultSource,
    pub side: EnvelopeSide,
    pub station: f64,
    pub forces: [f64; 6],
    /// Pu (compression +), Mu2, Mu3 after magnification.
    pub design: [f64; 3],
    pub slenderness: Vec<Magnification>,
    /// Transverse load between the supports about local 3 and local 2 (Cm = 1).
    pub transverse: [bool; 2],
}

/// Column geometry, reinforcement layout and per-axis slenderness input.
#[derive(Debug, Clone)]
pub(crate) struct ColumnSetup {
    pub shape: ColumnShape,
    pub layout: ColumnLayout,
    /// Section with bars of the longitudinal bar diameter.
    pub section: ColumnSection,
    pub ag: f64,
    pub axis3: AxisInput,
    pub axis2: AxisInput,
    /// (bw, d) for V2 and for V3.
    pub shear_geometry: [(f64, f64); 2],
    pub acp: f64,
    pub pcp: f64,
}

pub(crate) fn column_setup(
    shape: &SectionShape,
    params: &ConcreteDesignParams,
    mat: &ConcreteMaterial,
    length: f64,
) -> Result<ColumnSetup, String> {
    let cover = params.cover_side;
    let standard = shape.design_shape();
    if matches!(*standard, SectionShape::Designed(_)) {
        return Err(crate::common::designed_refusal("concrete column design"));
    }
    let col_shape = match *standard {
        SectionShape::Rectangle { depth, width } => ColumnShape::Rectangle { h: depth, b: width },
        SectionShape::Circle { diameter } => ColumnShape::Circle { d: diameter },
        _ => {
            return Err(format!(
                "column design supports rectangular and circular sections only (section is {})",
                shape.kind_label()
            ));
        }
    };
    let min_dim = match col_shape {
        ColumnShape::Rectangle { h, b } => h.min(b),
        ColumnShape::Circle { d } => d,
    };
    if 2.0 * cover >= min_dim {
        return Err("cover leaves no room for the reinforcement".into());
    }
    let layout = params
        .column_layout
        .unwrap_or_else(|| default_layout(&col_shape, cover));
    let one_bar = PI * params.bar_diameter.powi(2) / 4.0;
    let section = match (col_shape, layout) {
        (
            ColumnShape::Rectangle { h, b },
            ColumnLayout::Rectangular {
                bars_along_3,
                bars_along_2,
            },
        ) => ColumnSection::rectangular(
            h,
            b,
            cover,
            bars_along_3,
            bars_along_2,
            one_bar,
            *mat,
            params.confinement,
        ),
        (ColumnShape::Circle { d }, ColumnLayout::Circular { bars }) => {
            ColumnSection::circular(d, cover, bars, one_bar, *mat, params.confinement)
        }
        _ => return Err("the column bar layout does not match the section shape".into()),
    };
    let ag = section.gross_area();
    let props = shape.properties();
    let (dim2, dim3) = match col_shape {
        ColumnShape::Rectangle { h, b } => (h, b),
        ColumnShape::Circle { d } => (d, d),
    };
    let axis3 = AxisInput {
        axis: "M3",
        klu: params.k33 * params.unsupported_ratio_33 * length,
        ig: props.i33,
        ag,
        h: dim2,
        ec: mat.ec,
        beta_dns: params.beta_dns,
    };
    let axis2 = AxisInput {
        axis: "M2",
        klu: params.k22 * params.unsupported_ratio_22 * length,
        ig: props.i22,
        ag,
        h: dim3,
        ec: mat.ec,
        beta_dns: params.beta_dns,
    };
    let (bw2, d2, bw3, d3) = match col_shape {
        ColumnShape::Rectangle { h, b } => (b, h - cover, h, b - cover),
        // 22.5.2.2: circular sections use bw = D and d = 0.8·D.
        ColumnShape::Circle { d } => (d, 0.8 * d, d, 0.8 * d),
    };
    let (acp, pcp) = match col_shape {
        ColumnShape::Rectangle { h, b } => (h * b, 2.0 * (h + b)),
        ColumnShape::Circle { d } => (PI * d * d / 4.0, PI * d),
    };
    Ok(ColumnSetup {
        shape: col_shape,
        layout,
        section,
        ag,
        axis3,
        axis2,
        shear_geometry: [(bw2, d2), (bw3, d3)],
        acp,
        pcp,
    })
}

/// Design actions of every station of one result (both axes magnified for
/// slender columns: non-sway, or sway with the storey's δs in `sway`) and the
/// first station where the column is unstable. `None` when the result has
/// no stations.
pub(super) fn source_demands(
    setup: &ColumnSetup,
    params: &ConcreteDesignParams,
    source: ResultSource,
    side: EnvelopeSide,
    fr: &FrameResult,
    sway: Option<&super::sway::ColumnSway>,
) -> Option<(Vec<ColumnDemand>, Option<ConcreteGoverning>)> {
    let n = fr.forces.len();
    if n == 0 {
        return None;
    }
    let pu = fr
        .forces
        .iter()
        .map(|f| -f[0])
        .fold(f64::NEG_INFINITY, f64::max);
    let transverse = |k: usize| {
        let vmax = fr.forces.iter().map(|f| f[k].abs()).fold(0.0, f64::max);
        vmax > 0.0 && (fr.forces[0][k] - fr.forces[n - 1][k]).abs() > 1e-3 * vmax
    };
    let (first, last) = (fr.forces[0], fr.forces[n - 1]);
    let flags = [transverse(1), transverse(2)];
    let mags = if let (true, Some(sw)) = (params.sway, sway) {
        // 6.6.4.6: about local 3 (sway along local 2) and about local 2.
        let (ms_first, ms_last) = (sw.ms.first().copied().unwrap_or([0.0; 2]), sw.ms.get(n - 1).copied().unwrap_or([0.0; 2]));
        let sway_axis = |input: &AxisInput, k: f64, slot: usize, end: usize| {
            // ℓu from k·ℓu; k of a sway member at least 1.0 (6.6.4.4.3).
            let lu = input.klu / k;
            let sway_input = AxisInput { klu: k.max(1.0) * lu, ..*input };
            magnify_sway(&sway_input, lu, pu, [first[end], last[end]], [ms_first[slot], ms_last[slot]], flags[slot], &sw.axes[slot])
        };
        vec![sway_axis(&setup.axis3, params.k33, 0, 5), sway_axis(&setup.axis2, params.k22, 1, 4)]
    } else if params.sway {
        Vec::new()
    } else {
        vec![
            magnify_nonsway(&setup.axis3, pu, first[5], last[5], flags[0]),
            magnify_nonsway(&setup.axis2, pu, first[4], last[4], flags[1]),
        ]
    };
    let mut unstable: Option<ConcreteGoverning> = None;
    let mut demands = Vec::with_capacity(n);
    for (i, (&x, f)) in fr.stations.iter().zip(&fr.forces).enumerate() {
        let mut design = [-f[0], f[4], f[5]];
        for (k, (mag, (slot, end))) in mags.iter().zip([(2usize, 5usize), (1, 4)]).enumerate() {
            if !mag.slender {
                continue;
            }
            let Some(_) = mag.delta else {
                if unstable.is_none() {
                    let item = match &mag.sway {
                        Some(t) if t.stability.delta_s.is_none() => format!("sway magnification ({}): ΣPu ≥ 0.75·ΣPc of the storey", mag.axis),
                        _ => format!("moment magnification ({}): Pu ≥ 0.75·Pc", mag.axis),
                    };
                    unstable = Some(ConcreteGoverning { source, side, station: x, item, forces: *f, design });
                }
                continue;
            };
            if let Some(t) = &mag.sway {
                if t.second_to_first > 1.4 && unstable.is_none() {
                    unstable = Some(ConcreteGoverning {
                        source,
                        side,
                        station: x,
                        item: format!("6.2.5.3 ({}): second-order moment {:.2} × the first-order moment, above 1.4", mag.axis, t.second_to_first),
                        forces: *f,
                        design,
                    });
                }
                // Mns + δs·Ms at the station (6.6.4.6.1).
                if let (Some(ds), Some(ms)) = (t.stability.delta_s, sway.and_then(|s| s.ms.get(i))) {
                    design[slot] += (ds - 1.0) * ms[k];
                }
            }
            // Sign of the station moment, else of the larger end moment.
            let m = design[slot];
            let reference = if m != 0.0 {
                m
            } else if first[end].abs() >= last[end].abs() {
                first[end]
            } else {
                last[end]
            };
            let sign = if reference < 0.0 { -1.0 } else { 1.0 };
            design[slot] = sign * m.abs().max(mag.mc);
        }
        demands.push(ColumnDemand {
            source,
            side,
            station: x,
            forces: *f,
            design,
            slenderness: mags.clone(),
            transverse: flags,
        });
    }
    Some((demands, unstable))
}

/// The sway magnification of a column for one result when it is asked for
/// (a sway column with a method other than `Off`); why not, in `notes`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sway_of(
    model: &Model,
    results: &AnalysisResults,
    frame: FrameId,
    source: ResultSource,
    side: EnvelopeSide,
    params: &ConcreteDesignParams,
    settings: Option<&ConcreteDesignSettings>,
    notes: &mut Vec<String>,
) -> Option<super::sway::ColumnSway> {
    if !params.sway || params.sway_magnification.is_off() {
        return None;
    }
    let mut add = |n: String| {
        if !notes.contains(&n) {
            notes.push(n);
        }
    };
    match super::sway::column_sway(model, results, frame, source, side, params, settings) {
        Ok(s) => {
            for n in &s.notes {
                add(format!("{}: {n}", model.source_name(source)));
            }
            Some(s)
        }
        Err(why) => {
            add(format!("sway magnification (6.6.4.6) is not applied: {why}"));
            None
        }
    }
}

/// Shear about both axes (with the axial force) and whether torsion
/// exceeds the threshold, for the forces `f` at one station.
pub(super) fn column_shear(
    setup: &ColumnSetup,
    mat: &ConcreteMaterial,
    f: &[f64; 6],
    mut trace: Option<&mut CheckTrace>,
) -> ([ShearDesign; 2], bool) {
    let nu = -f[0];
    let mut shear = |v: f64, (bw, d): (f64, f64), heading: &str, note: &str| {
        let mut tr = rec(&mut trace, heading);
        tr.note(|| note.to_string());
        tr.given(aci!("22.5.2.1"), "Web width", "bw", bw, U::Length);
        tr.given(aci!("22.5.2.1"), "Effective depth", "d", d, U::Length);
        design_shear_traced(v, nu, setup.ag, bw, d, mat, &mut tr)
    };
    let (note2, note3) = match setup.shape {
        ColumnShape::Rectangle { .. } => (
            "bw = b, d = h − cover (shear along local 2)",
            "bw = h, d = b − cover (shear along local 3)",
        ),
        ColumnShape::Circle { .. } => (
            "circular section: bw = D, d = 0.8·D (22.5.2.2)",
            "circular section: bw = D, d = 0.8·D (22.5.2.2)",
        ),
    };
    let s2 = shear(
        f[1],
        setup.shear_geometry[0],
        "Shear V2 (with axial force)",
        note2,
    );
    let s3 = shear(
        f[2],
        setup.shear_geometry[1],
        "Shear V3 (with axial force)",
        note3,
    );
    let mut tr = rec(&mut trace, "Torsion threshold");
    tr.given(
        aci!("22.7.4.1"),
        "Area enclosed by the outside perimeter",
        "Acp",
        setup.acp,
        U::Area,
    );
    tr.given(
        aci!("22.7.4.1"),
        "Outside perimeter",
        "pcp",
        setup.pcp,
        U::Length,
    );
    let tth = torsion_threshold_traced(setup.acp, setup.pcp, nu, setup.ag, mat, &mut tr);
    let phi_tth = tr.value(
        aci!("21.2.1"),
        "Design threshold torsion",
        "φTth",
        "{φ}·{Tth}",
        &[("φ", PHI_SHEAR, U::Dimensionless), ("Tth", tth, U::Moment)],
        PHI_SHEAR * tth,
        U::Moment,
    );
    let required = f[3].abs() >= PHI_SHEAR * tth && f[3] != 0.0;
    if required {
        tr.note(|| {
            format!(
                "Tu = {:.2} kN·m ≥ φTth: torsion must be considered (22.7.4.1); torsion \
                 reinforcement is not designed for columns",
                f[3].abs() / 1e3
            )
        });
    } else if f[3] != 0.0 {
        tr.check(
            aci!("22.7.4.1"),
            "Torsion below the threshold: it may be neglected",
            "Tu",
            f[3].abs(),
            Comparison::Less,
            phi_tth,
        );
    } else {
        tr.note(|| "no torsion at this point".into());
    }
    ([s2, s3], required)
}

#[allow(clippy::too_many_arguments)]
fn design_column(
    model: &Model,
    mut out: ConcreteDesign,
    shape: &SectionShape,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &ConcreteDesignParams,
    mat: &ConcreteMaterial,
    traces: Traces,
    settings: Option<&ConcreteDesignSettings>,
) -> ConcreteDesign {
    let setup = match column_setup(shape, params, mat, out.length) {
        Ok(s) => s,
        Err(e) => return out.unsupported(e),
    };
    let (col_shape, layout, section, ag) = (setup.shape, setup.layout, &setup.section, setup.ag);
    let (axis3, axis2) = (setup.axis3, setup.axis2);
    let sides = gather(model, out.frame, results, combos, &mut out.notes);
    if sides.is_empty() {
        out.status = CheckStatus::NoResults;
        return out;
    }

    // Slenderness and design actions.
    let mut demands = Vec::new();
    let mut unstable: Option<ConcreteGoverning> = None;
    let mut klu_r_max = 0.0f64;
    for &(source, side, fr) in &sides {
        let sway = sway_of(model, results, out.frame, source, side, params, settings, &mut out.notes);
        let Some((d, u)) = source_demands(&setup, params, source, side, fr, sway.as_ref()) else {
            continue;
        };
        klu_r_max = klu_r_max
            .max(axis3.klu / (axis3.ig / ag).sqrt())
            .max(axis2.klu / (axis2.ig / ag).sqrt());
        if unstable.is_none() {
            unstable = u;
        }
        demands.extend(d);
    }

    // Capacity ratio for a given bar area.
    // (governing ratio, demand index, evaluation) and the ratio of every demand.
    let evaluate = |sec: &ColumnSection| {
        let surface = sec.surface();
        let mut best: Option<(f64, usize, CapacityRatio)> = None;
        let mut ratios = Vec::with_capacity(demands.len());
        for (k, d) in demands.iter().enumerate() {
            let r = surface.ratio(d.design[0], d.design[1], d.design[2]);
            ratios.push(r.ratio);
            if best.as_ref().is_none_or(|b| r.ratio > b.0) {
                best = Some((r.ratio, k, r));
            }
        }
        (best, ratios)
    };
    let n_bars = section.bars.len();
    let (final_section, (best, ratios)) = match params.column_mode {
        ColumnMode::Check => {
            let rho = section.steel_ratio();
            if !(0.01 - 1e-12..=0.08 + 1e-12).contains(&rho) {
                out.notes.push(format!(
                    "steel ratio {:.2} % is outside the 1 %–8 % range of 10.6.1.1",
                    100.0 * rho
                ));
            }
            let best = evaluate(section);
            (section.clone(), best)
        }
        ColumnMode::Design => {
            let with_rho = |rho: f64| section.with_bar_area(rho * ag / n_bars as f64);
            let lo_sec = with_rho(0.01);
            let lo = evaluate(&lo_sec);
            if lo.0.as_ref().is_none_or(|b| b.0 <= 1.0) {
                (lo_sec, lo)
            } else {
                let hi_sec = with_rho(0.08);
                let hi = evaluate(&hi_sec);
                if hi.0.as_ref().is_some_and(|b| b.0 > 1.0) {
                    out.notes
                        .push("8 % longitudinal steel (10.6.1.1 maximum) is not sufficient".into());
                    (hi_sec, hi)
                } else {
                    let (mut a, mut b) = (0.01, 0.08);
                    let mut best = (hi_sec, hi);
                    while b - a > 1.0e-5 {
                        let mid = 0.5 * (a + b);
                        let sec = with_rho(mid);
                        let r = evaluate(&sec);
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

    // Shear (22.5) with the axial force, about both axes.
    let mut shear_2: Option<Governed<ShearDesign>> = None;
    let mut shear_3: Option<Governed<ShearDesign>> = None;
    let mut shear_failure: Option<(String, ConcreteGoverning)> = None;
    let mut torsion_required = false;
    for &(source, side, fr) in &sides {
        for (&x, f) in fr.stations.iter().zip(&fr.forces) {
            let nu = -f[0];
            let ([sd2, sd3], tors) = column_shear(&setup, mat, f, None);
            for (sd, slot, item) in [
                (sd2, &mut shear_2, "shear V2"),
                (sd3, &mut shear_3, "shear V3"),
            ] {
                if let (Some(m), None) = (&sd.failure, &shear_failure) {
                    shear_failure = Some((
                        m.clone(),
                        ConcreteGoverning {
                            source,
                            side,
                            station: x,
                            item: item.into(),
                            forces: *f,
                            design: [nu, f[4], f[5]],
                        },
                    ));
                }
                keep_larger(
                    slot,
                    Governed {
                        source,
                        side,
                        value: sd,
                    },
                    |d| d.av_s_required + 1e-12 * d.vu,
                );
            }
            torsion_required |= tors;
        }
    }
    if torsion_required {
        out.notes.push(
            "torsion design required (Tu ≥ φTth, 22.7.4.1); torsion reinforcement is not \
             designed for columns"
                .into(),
        );
    }
    if params.sway && !params.sway_magnification.is_off() {
        if demands.iter().any(|d| d.slenderness.iter().any(|m| m.slender)) {
            out.notes.push(
                "slender sway column (k·ℓu/r > 22, 6.2.5.1 (a)): end moments Mns + δs·Ms (6.6.4.6.1) and \
                 the non-sway check along the length (6.6.4.6.4); see the check sheet for δs"
                    .into(),
            );
        }
    } else if params.sway {
        let limit = 22.0;
        if klu_r_max > limit {
            out.notes.push(format!(
                "sway column: k·ℓu/r = {klu_r_max:.1} exceeds 22 (6.2.5.1 (a)); slenderness \
                 effects must come from a second-order (P-Delta) analysis — sway moment \
                 magnification (6.6.4.6) is not implemented"
            ));
        }
    } else if demands
        .iter()
        .any(|d| d.slenderness.iter().any(|m| m.slender))
    {
        out.notes.push(
            "slender column (k·ℓu/r above 34 + 12·M1/M2 ≤ 40): non-sway moments magnified \
             per 6.6.4.5"
                .into(),
        );
    }
    if klu_r_max > 100.0 {
        out.notes.push(format!(
            "k·ℓu/r = {klu_r_max:.1} exceeds 100: an elastic second-order analysis is required (6.2.6)"
        ));
    }

    let mut col = ColumnDesign {
        shape: col_shape,
        layout,
        mode: params.column_mode,
        confinement: params.confinement,
        bar_count: n_bars,
        bar_area: final_section.bar_area,
        as_total: final_section.steel_area(),
        rho: final_section.steel_ratio(),
        ratio: 0.0,
        phi: params.confinement.phi_compression(),
        capacity: None,
        po: final_section.po(),
        phi_pn_max: final_section.phi_pn_max(),
        phi_pnt: final_section.phi_pnt(),
        slenderness: Vec::new(),
        klu_r_max,
        shear_2,
        shear_3,
        torsion_required,
        interaction: Some(ColumnInteraction {
            section: final_section.clone(),
            demands: demands
                .iter()
                .zip(&ratios)
                .map(|(d, &ratio)| DemandPoint { source: d.source, side: d.side, station: d.station, design: d.design, ratio })
                .collect(),
            governing: best.as_ref().map(|b| b.1),
        }),
    };
    let mut overstressed = false;
    // Demand index (and its evaluated ratio) traced for the governing item.
    let mut traced: Option<(usize, Option<CapacityRatio>)> = None;
    let index_of = |g: &ConcreteGoverning| {
        demands
            .iter()
            .position(|d| d.source == g.source && d.side == g.side && d.station == g.station)
    };
    if let Some((ratio, k, cap)) = best {
        let d = &demands[k];
        col.ratio = ratio;
        col.capacity = Some(cap);
        if let Some(p) = cap.point {
            col.phi = p.phi;
        }
        col.slenderness = d.slenderness.clone();
        out.ratio = Some(ratio);
        overstressed |= ratio > 1.0;
        out.governing = Some(ConcreteGoverning {
            source: d.source,
            side: d.side,
            station: d.station,
            item: if cap.axial_limit {
                "axial limit φPn,max (22.4.2.1)".into()
            } else {
                "P-M2-M3 interaction".into()
            },
            forces: d.forces,
            design: d.design,
        });
        traced = Some((k, Some(cap)));
    }
    if let Some(g) = unstable {
        out.notes.push(format!(
            "{}: the column is unstable under the factored load (6.6.4.5.2)",
            g.item
        ));
        traced = index_of(&g).map(|k| (k, None));
        out.governing = Some(g);
        out.ratio = Some(f64::INFINITY);
        col.ratio = f64::INFINITY;
        overstressed = true;
    } else if let Some((msg, g)) = shear_failure {
        out.notes.push(msg);
        if !overstressed {
            traced = index_of(&g).map(|k| (k, None));
            out.governing = Some(g);
        }
        overstressed = true;
    }
    out.status = if overstressed {
        CheckStatus::Overstressed
    } else {
        CheckStatus::Pass
    };
    if let (Some((k, cap)), Some(g), true) = (traced, &out.governing, traces.keep()) {
        let note = (params.column_mode == ColumnMode::Design).then(|| {
            "bar area from the design: the smallest steel ratio between 1 % and 8 % that \
             satisfies every demand of the designed result sources"
                .to_string()
        });
        out.trace = Some(column_trace(
            model,
            results,
            out.frame,
            &setup,
            params,
            mat,
            &final_section,
            &demands[k],
            cap,
            Some(&g.item),
            note,
        ));
    }
    out.column = Some(col);
    out
}
