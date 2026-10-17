//! EN 1993-1-1 member check driver.
//!
//! For every requested result source (both sides of an envelope) the driver
//!
//! * verifies the cross-section at each output station (6.2), classifying it
//!   for the actions at that station, and
//! * verifies member stability for each lateral-torsional restraint segment
//!   (6.3): flexural / torsional buckling (6.3.1) with the largest compression
//!   in the segment, lateral-torsional buckling (6.3.2) with the largest My in
//!   the segment, and the Annex B interaction (6.3.3) with the largest NEd,
//!   My,Ed and Mz,Ed in the segment together with Cm factors from the moment
//!   diagrams over the y-y span, z-z span and LT segment that contain the
//!   point of maximum moment.
//!
//! Member moments are taken from the analysis as given (6.3 assumes
//! first-order moments with buckling lengths of the member; sway effects, if
//! any, must be in the analysis or in the buckling lengths).

use crate::common::status::{CheckStatus, EnvelopeSide};
use crate::steel::segments_at;
use crate::steel::en1993::buckling::{
    AnnexBInput, BeamColumnInteraction, FlexuralBuckling, LateralTorsional, MomentDiagram, annex_b,
    flexural_buckling, lateral_torsional,
};
use crate::steel::en1993::classify::{
    Ec3Classification, SectionClass, classify, classify_bending_y, classify_bending_z,
    classify_compression,
};
use crate::steel::en1993::effective::{EffectiveProperties, effective_properties};
use crate::steel::en1993::params::{Ec3DesignSettings, Ec3Params, LtbMethod};
use crate::steel::en1993::resistance::{
    SectionCheck, SectionResistance, section_check, section_resistance, shear_buckling_scope,
};
use crate::steel::en1993::sheet::{self, PointInput};
use crate::steel::aisc360::interaction::interpolate;
use crate::steel::section::{SteelSection, SteelShape};
use crate::common::dispatch::Traces;
use crate::common::trace::CheckTrace;
use keystone_core::{FrameId, MaterialKind, Model, ResultSource};
use rayon::prelude::*;
use keystone_solver::{AnalysisResults, FrameResult};
use serde::Serialize;

/// Where a ratio occurred.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ec3GoverningPoint {
    pub source: ResultSource,
    pub side: EnvelopeSide,
    /// Distance from joint i, m.
    pub station: f64,
    /// Clause of the governing check, e.g. "6.2.9.1 bending and axial force"
    /// or "6.3.3 (6.62)".
    pub check: String,
    /// Demands [P, V2, V3, T, M2, M3] at the station.
    pub forces: [f64; 6],
    /// Class used by the check.
    pub class: SectionClass,
    pub ratio: f64,
}

/// Classification in the three pure load cases.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ec3Classes {
    pub compression: Ec3Classification,
    pub bending_y: Ec3Classification,
    pub bending_z: Ec3Classification,
}

/// Cross-section verification at the governing station.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SectionDetail {
    pub point: Ec3GoverningPoint,
    pub resistance: SectionResistance,
    pub check: SectionCheck,
}

/// Member stability verification of the governing segment.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemberDetail {
    pub point: Ec3GoverningPoint,
    /// Segment [start, end] along the member.
    pub segment: (f64, f64),
    /// Design values in the segment: largest compression (positive), |My|, |Mz|.
    pub n_ed: f64,
    pub my_ed: f64,
    pub mz_ed: f64,
    pub buckling: FlexuralBuckling,
    pub ltb: LateralTorsional,
    /// NEd/Nb,Rd (6.46), My,Ed/Mb,Rd (6.54).
    pub ratio_buckling: f64,
    pub ratio_ltb: f64,
    /// Annex B interaction (present when the segment carries compression).
    pub interaction: Option<BeamColumnInteraction>,
    /// Without compression: My,Ed/Mb,Rd + Mz,Ed/(Mz,Rk/γM1).
    pub ratio_bending: f64,
    pub ratio: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ec3MemberCheck {
    pub frame: FrameId,
    pub frame_name: String,
    pub section_name: String,
    pub length: f64,
    pub status: CheckStatus,
    /// Governing ratio over all stations, segments and sources (0 when not checked).
    pub ratio: f64,
    /// Largest cross-section (6.2) and member (6.3) ratios.
    pub max_section_ratio: f64,
    pub max_member_ratio: f64,
    /// Largest V2/Vpl,Rd and V3/Vpl,Rd.
    pub max_shear_2: f64,
    pub max_shear_3: f64,
    pub governing: Option<Ec3GoverningPoint>,
    pub classes: Option<Ec3Classes>,
    /// Effective properties, when the section is class 4 in a pure load case.
    pub effective: Option<EffectiveProperties>,
    pub section: Option<SectionDetail>,
    pub member: Option<MemberDetail>,
    /// Calculation trace (check sheet) of the governing point: the
    /// cross-section verification at the governing station and the member
    /// stability verification of the restraint segment containing it, for
    /// the governing result source. `None` when the member was not checked.
    pub trace: Option<CheckTrace>,
    pub notes: Vec<String>,
}

impl Ec3MemberCheck {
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
            status: CheckStatus::NoResults,
            ratio: 0.0,
            max_section_ratio: 0.0,
            max_member_ratio: 0.0,
            max_shear_2: 0.0,
            max_shear_3: 0.0,
            governing: None,
            classes: None,
            effective: None,
            section: None,
            member: None,
            trace: None,
            notes: Vec::new(),
        }
    }

    pub(crate) fn empty_for(model: &Model, frame: FrameId) -> Self {
        Self::empty(model, frame)
    }

    pub(crate) fn unsupported_with(self, reason: impl Into<String>) -> Self {
        self.unsupported(reason)
    }

    fn unsupported(mut self, reason: impl Into<String>) -> Self {
        self.status = CheckStatus::NotSupported(reason.into());
        self.ratio = 0.0;
        self.governing = None;
        self.section = None;
        self.member = None;
        self.trace = None;
        self
    }

    pub fn passes(&self) -> bool {
        self.status == CheckStatus::Pass
    }
}

/// Section data shared by all stations of one member.
struct Prepared<'a> {
    sec: SteelSection,
    params: &'a Ec3Params,
    classes: Ec3Classes,
    /// Resistances for classes 1 to 4 (class 4 fails without effective properties).
    res: [Result<SectionResistance, String>; 4],
    buckling: FlexuralBuckling,
    /// Reason the compression resistance cannot be evaluated (class 4 without support).
    compression_unsupported: Option<String>,
    /// Class 4 effective properties, when the shape supports them.
    eff: Option<EffectiveProperties>,
    length: f64,
    /// Distance between lateral-torsional restraints.
    lb: f64,
    frame_name: String,
    section_name: String,
}

impl Prepared<'_> {
    fn resistance(&self, class: SectionClass) -> Result<&SectionResistance, String> {
        self.res[class.number() as usize - 1]
            .as_ref()
            .map_err(|e| format!("{} section: {e}", class.label()))
    }

    /// Characteristic section modulus for bending about y-y / z-z by class.
    fn w(&self, class: SectionClass) -> Result<(f64, f64), String> {
        self.resistance(class).map(|r| (r.w_y, r.w_z))
    }
}

/// Values of one diagram at the points of [a, b]: interpolated ends plus
/// the stations strictly inside.
fn segment_points(stations: &[f64], a: f64, b: f64) -> Vec<f64> {
    let mut xs = vec![a];
    xs.extend(stations.iter().copied().filter(|&x| x > a && x < b));
    xs.push(b);
    xs
}

fn forces_at(fr: &FrameResult, x: f64) -> [f64; 6] {
    let mut out = [0.0; 6];
    for (k, o) in out.iter_mut().enumerate() {
        let col: Vec<f64> = fr.forces.iter().map(|f| f[k]).collect();
        *o = interpolate(&fr.stations, &col, x);
    }
    out
}

/// LT segments [a, b] covering the member.
fn segments(length: f64, lb: f64) -> Vec<(f64, f64)> {
    if !(lb > 0.0) || lb >= length * (1.0 - 1e-9) {
        return vec![(0.0, length)];
    }
    let n = ((length / lb) - 1e-9).ceil().max(1.0) as usize;
    (0..n)
        .map(|k| (k as f64 * lb, ((k + 1) as f64 * lb).min(length)))
        .collect()
}

/// The span of length `span` (a fraction of the member) containing `x`.
pub(crate) fn span_containing(x: f64, length: f64, span: f64) -> (f64, f64) {
    segments_at(x, length, span)
        .first()
        .copied()
        .unwrap_or((0.0, length))
}

struct SegmentOutcome {
    detail: MemberDetail,
    unsupported: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn check_segment(
    prep: &Prepared,
    fr: &FrameResult,
    source: ResultSource,
    side: EnvelopeSide,
    (a, b): (f64, f64),
    length: f64,
) -> SegmentOutcome {
    let params = prep.params;
    let sec = &prep.sec;
    let col = |k: usize| fr.forces.iter().map(|f| f[k]).collect::<Vec<f64>>();
    let (p, m2, m3) = (col(0), col(4), col(5));
    let pts = segment_points(&fr.stations, a, b);
    let at = |v: &[f64], x: f64| interpolate(&fr.stations, v, x);
    let argmax = |f: &dyn Fn(f64) -> f64| {
        pts.iter()
            .map(|&x| (x, f(x)))
            .fold(
                (a, f64::NEG_INFINITY),
                |acc, c| if c.1 > acc.1 { c } else { acc },
            )
    };
    let (x_n, n_ed) = argmax(&|x| -at(&p, x));
    let n_ed = n_ed.max(0.0);
    let (x_my, my_ed) = argmax(&|x| at(&m3, x).abs());
    let (x_mz, mz_ed) = argmax(&|x| at(&m2, x).abs());
    let x_rep = if my_ed > 0.0 {
        x_my
    } else if mz_ed > 0.0 {
        x_mz
    } else {
        x_n
    };
    let mut unsupported = None;

    // 6.3.2: LT segment diagram, C1 and kc, Wy by the class in pure y bending.
    let lt_diag = MomentDiagram::of(&fr.stations, &m3, a, b);
    let (c1, kc) = match params.c1 {
        Some(c1) => (c1, 1.0 / c1.sqrt()),
        None => (lt_diag.c1(), lt_diag.kc()),
    };
    let class_by = prep.classes.bending_y.class;
    let w_y = match prep.w(class_by) {
        Ok((w, _)) => w,
        Err(e) => {
            unsupported = Some(e);
            sec.props.s33
        }
    };
    let ltb = lateral_torsional(sec, params, w_y, b - a, c1, kc);
    let ratio_ltb = if my_ed > 0.0 { my_ed / ltb.mb_rd } else { 0.0 };

    // 6.3.1
    let ratio_buckling = if n_ed > 0.0 {
        if let Some(e) = &prep.compression_unsupported {
            unsupported = Some(e.clone());
        }
        n_ed / prep.buckling.nb_rd
    } else {
        0.0
    };

    // 6.3.3 with the class under the segment's design actions.
    let class = classify(sec, n_ed, my_ed, mz_ed).class;
    let (my_rk, mz_rk) = match prep.w(class) {
        Ok((wy, wz)) => (wy * sec.fy, wz * sec.fy),
        Err(e) => {
            unsupported = Some(e);
            (sec.props.s33 * sec.fy, sec.props.s22 * sec.fy)
        }
    };
    let fb = &prep.buckling;
    let mut interaction = None;
    let mut ratio_bending = 0.0;
    let mut clause = "6.3.2 lateral-torsional buckling".to_string();
    let mut ratio = ratio_ltb;
    if ratio_buckling > ratio {
        ratio = ratio_buckling;
        clause = fb.mode.to_string();
    }
    if n_ed > 0.0 {
        let ly = params.unbraced_length_ratio_major * length;
        let lz = params.unbraced_length_ratio_minor * length;
        let span_y = span_containing(x_rep, length, ly);
        let span_z = span_containing(x_rep, length, lz);
        let [cmy, cmz, cmlt] = params.cm.unwrap_or_else(|| {
            [
                MomentDiagram::of(&fr.stations, &m3, span_y.0, span_y.1).cm(),
                MomentDiagram::of(&fr.stations, &m2, span_z.0, span_z.1).cm(),
                lt_diag.cm(),
            ]
        });
        let open = matches!(sec.shape, SteelShape::I { .. } | SteelShape::Channel { .. });
        let input = AnnexBInput {
            plastic: class.is_plastic(),
            susceptible: open && ltb.susceptible,
            hollow: matches!(sec.shape, SteelShape::Tube { .. } | SteelShape::Pipe { .. }),
            lambda_y: fb.lambda_y,
            lambda_z: fb.lambda_z,
            chi_y: fb.chi_y,
            // Torsional buckling, where it governs over z-z flexural buckling,
            // is carried into (6.62) (conservative).
            chi_z: fb.chi_z.min(fb.chi_t.unwrap_or(1.0)),
            chi_lt: ltb.chi_lt_mod,
            n_ed,
            my_ed,
            mz_ed,
            n_rk: fb.area * sec.fy,
            my_rk,
            mz_rk,
            gamma_m1: params.gamma_m1,
            cmy,
            cmz,
            cmlt,
        };
        let bc = annex_b(&input);
        if bc.eq_6_61 > ratio {
            ratio = bc.eq_6_61;
            clause = format!("6.3.3 (6.61), Table {}", bc.table);
        }
        if bc.eq_6_62 > ratio {
            ratio = bc.eq_6_62;
            clause = format!("6.3.3 (6.62), Table {}", bc.table);
        }
        interaction = Some(bc);
    } else if mz_ed > 0.0 {
        // No compression: lateral-torsional buckling about y-y combined
        // linearly with z-z bending.
        ratio_bending = ratio_ltb + mz_ed / (mz_rk / params.gamma_m1);
        if ratio_bending > ratio {
            ratio = ratio_bending;
            clause = "6.3.2 with z-z bending (linear sum)".into();
        }
    }
    let point = Ec3GoverningPoint {
        source,
        side,
        station: x_rep,
        check: clause,
        forces: forces_at(fr, x_rep),
        class,
        ratio,
    };
    SegmentOutcome {
        detail: MemberDetail {
            point,
            segment: (a, b),
            n_ed,
            my_ed,
            mz_ed,
            buckling: prep.buckling.clone(),
            ltb,
            ratio_buckling,
            ratio_ltb,
            interaction,
            ratio_bending,
            ratio,
        },
        unsupported,
    }
}

/// Section data, classes, resistances and flexural buckling of one frame,
/// shared by every station and result source. Notes for the member go to
/// `out`; `Err` gives the reason the member is not supported.
/// fy and fu by element thickness (EN 1993-1-1 3.2.1, Table 3.1 or the
/// product standard) when the material is a library grade with thickness
/// ranges: the range of the thickest element applies to the whole section.
/// A material whose fy or fu was changed from the grade's thinnest range
/// keeps the user's values; a thickness above the ranges keeps the
/// material's values with a note. Materials without grade data are not
/// affected.
pub(crate) fn thickness_strengths(sec: &mut SteelSection, material: &keystone_core::Material, out: &mut Ec3MemberCheck) {
    let Some(g) = material.grade.as_ref() else { return };
    let Some(first) = g.thickness.first() else { return };
    let same = |a: f64, b: f64| (a - b).abs() <= 1.0e-6 * a.abs().max(1.0);
    let t = sec.shape.max_thickness();
    let mpa = |v: f64| v / 1.0e6;
    if !same(first.fy, material.fy) || !same(first.fu, material.fu) {
        out.notes.push(format!(
            "fy and fu of '{}' differ from {} {}; the material's values are used for every thickness",
            material.name, g.grade, g.thickness_source
        ));
        return;
    }
    match g.range_for_thickness(t) {
        Some(r) => {
            if !same(r.fy, sec.fy) || !same(r.fu, sec.fu) {
                out.notes.push(format!(
                    "fy = {:.0} MPa, fu = {:.0} MPa for the thickest element t = {:.1} mm ({}, {})",
                    mpa(r.fy),
                    mpa(r.fu),
                    t * 1.0e3,
                    g.grade,
                    g.thickness_source
                ));
            }
            sec.fy = r.fy;
            sec.fu = r.fu;
        }
        None => out.notes.push(format!(
            "element thickness t = {:.1} mm is above the ranges of {} ({}); fy = {:.0} MPa of the material is used: check it",
            t * 1.0e3,
            g.grade,
            g.thickness_source,
            mpa(material.fy)
        )),
    }
}

fn prepare<'a>(
    model: &Model,
    frame_id: FrameId,
    params: &'a Ec3Params,
    out: &mut Ec3MemberCheck,
) -> Result<Prepared<'a>, String> {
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
    if material.kind != MaterialKind::Steel {
        return Err(format!("material '{}' is not steel", material.name));
    }
    if section.is_tapered() {
        return Err(crate::common::tapered_refusal(section, "EN 1993-1-1 check"));
    }
    if model.frame_is_curved(frame_id) {
        return Err(crate::common::curved_refusal(frame, "EN 1993-1-1 check"));
    }
    if !SteelShape::from_shape(&section.shape).is_ok_and(|s| !s.is_angle_or_tee()) {
        return Err(format!(
            "{} sections are not supported by the EN 1993-1-1 checks",
            section.shape.kind_label()
        ));
    }
    let mut sec = SteelSection::new(&section.shape, material)?;
    thickness_strengths(&mut sec, material, out);
    let classes = Ec3Classes {
        compression: classify_compression(&sec),
        bending_y: classify_bending_y(&sec),
        bending_z: classify_bending_z(&sec),
    };
    out.classes = Some(classes.clone());
    shear_buckling_scope(&sec, params.shear_eta)?;
    let eff = effective_properties(&sec);
    let any_class4 = [&classes.compression, &classes.bending_y, &classes.bending_z]
        .iter()
        .any(|c| c.class == SectionClass::Class4);
    if any_class4 {
        if let Ok(e) = &eff {
            out.effective = Some(e.clone());
        }
    }
    let res = [
        SectionClass::Class1,
        SectionClass::Class2,
        SectionClass::Class3,
        SectionClass::Class4,
    ]
    .map(|c| {
        section_resistance(&sec, params, c, eff.as_ref().ok()).map_err(|_| match &eff {
            Err(e) => e.clone(),
            Ok(_) => "effective properties unavailable".to_string(),
        })
    });

    let length = out.length;
    let lcr_y = params.k33 * params.unbraced_length_ratio_major * length;
    let lcr_z = params.k22 * params.unbraced_length_ratio_minor * length;
    let lb = params.unbraced_length_ratio_ltb * length;
    let lcr_t = params.kz * lb;
    let (area_c, compression_unsupported) = if classes.compression.class == SectionClass::Class4 {
        match &eff {
            Ok(e) => (e.aeff, None),
            Err(e) => (sec.area(), Some(format!("Class 4 in compression: {e}"))),
        }
    } else {
        (sec.area(), None)
    };
    let buckling = flexural_buckling(&sec, params, lcr_y, lcr_z, lcr_t, area_c);
    if params.ltb_method == LtbMethod::RolledSections && !matches!(sec.shape, SteelShape::I { .. })
    {
        out.notes.push(
            "6.3.2.3 covers rolled I/H sections only; the general case 6.3.2.2 is used".into(),
        );
    }
    if matches!(sec.shape, SteelShape::Channel { .. }) {
        out.notes.push(
            "channel: Mcr assumes loading through the shear centre, and 6.3.3 (stated for \
             doubly symmetric members) is applied as an approximation"
                .into(),
        );
    }
    Ok(Prepared {
        sec,
        params,
        classes,
        res,
        buckling,
        compression_unsupported,
        eff: eff.ok(),
        length,
        lb,
        frame_name: out.frame_name.clone(),
        section_name: out.section_name.clone(),
    })
}

/// Checks one frame to EN 1993-1-1 for the given result sources.
pub fn check_frame(
    model: &Model,
    frame_id: FrameId,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &Ec3Params,
) -> Ec3MemberCheck {
    check_frame_with(model, frame_id, results, combos, params, Traces::Keep)
}

/// [`check_frame`], building the calculation record of the governing point or not.
pub(crate) fn check_frame_with(
    model: &Model,
    frame_id: FrameId,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &Ec3Params,
    traces: Traces,
) -> Ec3MemberCheck {
    if crate::steel::en1993::angles::is_open_shape(model, frame_id) {
        return crate::steel::en1993::angles::check_frame_with(model, frame_id, results, combos, params, traces);
    }
    let mut out = Ec3MemberCheck::empty(model, frame_id);
    let prep = match prepare(model, frame_id, params, &mut out) {
        Ok(p) => p,
        Err(e) => return out.unsupported(e),
    };
    let length = prep.length;
    let lb = prep.lb;
    let lt_segments = segments(length, lb);
    let mut unsupported: Option<String> = None;
    let mut best_section: Option<SectionDetail> = None;
    let mut best_member: Option<MemberDetail> = None;
    let mut torsion = false;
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
            // 6.2 at every station.
            for (&x, f) in fr.stations.iter().zip(&fr.forces) {
                let n_ed = -f[0];
                torsion |= f[3] != 0.0;
                let class = classify(&prep.sec, n_ed, f[5], f[4]).class;
                let res = match prep.resistance(class) {
                    Ok(r) => r,
                    Err(e) => {
                        unsupported.get_or_insert(e);
                        continue;
                    }
                };
                let chk = section_check(&prep.sec, params, res, n_ed, f[1], f[2], f[5], f[4]);
                out.max_section_ratio = out.max_section_ratio.max(chk.ratio);
                out.max_shear_2 = out.max_shear_2.max(chk.shear_2);
                out.max_shear_3 = out.max_shear_3.max(chk.shear_3);
                if best_section
                    .as_ref()
                    .is_none_or(|b| chk.ratio > b.check.ratio)
                {
                    best_section = Some(SectionDetail {
                        point: Ec3GoverningPoint {
                            source,
                            side,
                            station: x,
                            check: chk.clause.clone(),
                            forces: *f,
                            class,
                            ratio: chk.ratio,
                        },
                        resistance: res.clone(),
                        check: chk,
                    });
                }
            }
            // 6.3 per restraint segment.
            for &seg in &lt_segments {
                let o = check_segment(&prep, fr, source, side, seg, length);
                if let Some(e) = o.unsupported {
                    unsupported.get_or_insert(e);
                }
                out.max_member_ratio = out.max_member_ratio.max(o.detail.ratio);
                if best_member
                    .as_ref()
                    .is_none_or(|b| o.detail.ratio > b.ratio)
                {
                    best_member = Some(o.detail);
                }
            }
        }
    }
    if let Some(reason) = unsupported {
        return out.unsupported(reason);
    }
    if best_section.is_none() && best_member.is_none() {
        out.status = CheckStatus::NoResults;
        return out;
    }
    let sec_ratio = best_section.as_ref().map_or(0.0, |s| s.check.ratio);
    let mem_ratio = best_member.as_ref().map_or(0.0, |m| m.ratio);
    out.governing = if mem_ratio > sec_ratio {
        best_member.as_ref().map(|m| m.point.clone())
    } else {
        best_section.as_ref().map(|s| s.point.clone())
    };
    out.ratio = sec_ratio.max(mem_ratio);
    out.status = if out.ratio <= 1.0 {
        CheckStatus::Pass
    } else {
        CheckStatus::Overstressed
    };
    if torsion {
        out.notes
            .push("torsional moments T are not checked (6.2.7 not implemented)".into());
    }
    let member_point = if mem_ratio > sec_ratio {
        best_member.as_ref().map(|m| (m.segment, m.point.station))
    } else {
        None
    };
    if traces.keep() {
        out.trace = governing_trace(model, frame_id, results, &prep, &out, member_point);
    }
    out.section = best_section;
    out.member = best_member;
    out
}

/// The frame result of one side of a result source, and whether the source
/// is an envelope (distinct max and min sides).
fn frame_result(
    results: &AnalysisResults,
    frame_id: FrameId,
    source: ResultSource,
    side: EnvelopeSide,
) -> Option<(&FrameResult, bool)> {
    let (max, min) = results.envelope(source)?;
    let envelope = !std::ptr::eq(max, min);
    let set = match side {
        EnvelopeSide::Max => max,
        EnvelopeSide::Min => min,
    };
    set.frames.get(&frame_id).map(|fr| (fr, envelope))
}

/// Trace of the governing point. `member_point` is the governing restraint
/// segment and its representative location when member stability governs;
/// otherwise the governing cross-section station is used.
fn governing_trace(
    model: &Model,
    frame_id: FrameId,
    results: &AnalysisResults,
    prep: &Prepared,
    out: &Ec3MemberCheck,
    member_point: Option<((f64, f64), f64)>,
) -> Option<CheckTrace> {
    let g = out.governing.as_ref()?;
    let (fr, envelope) = frame_result(results, frame_id, g.source, g.side)?;
    let nearest = |x: f64, within: Option<(f64, f64)>| {
        let tol = 1e-9 * prep.length.max(1.0);
        fr.stations
            .iter()
            .enumerate()
            .filter(|&(_, &s)| within.is_none_or(|(a, b)| s >= a - tol && s <= b + tol))
            .min_by(|p, q| (p.1 - x).abs().total_cmp(&(q.1 - x).abs()))
            .map(|(i, _)| i)
    };
    let (idx, segment) = match member_point {
        Some((seg, x)) => (
            nearest(x, Some(seg)).or_else(|| nearest(x, None))?,
            Some(seg),
        ),
        None => (nearest(g.station, None)?, None),
    };
    let mut trace = point_trace(model, prep, fr, envelope, g.source, g.side, idx, segment)?;
    let summary = trace.section("Member summary (all stations and result sources)");
    summary.note(format!(
        "Governing check of the member: {} with ratio {:.4} at x = {:.3} m ({}{}).",
        g.check,
        g.ratio,
        g.station,
        model.source_name(g.source),
        side_label(g.side, envelope),
    ));
    summary.note(format!(
        "Largest ratios over the member: cross-section (6.2) {:.4}, member stability (6.3) \
         {:.4}, shear Vz,Ed/Vpl,z,Rd {:.4}, shear Vy,Ed/Vpl,y,Rd {:.4}. Use the on-demand \
         trace for any other station or result source.",
        out.max_section_ratio, out.max_member_ratio, out.max_shear_2, out.max_shear_3
    ));
    Some(trace)
}

fn side_label(side: EnvelopeSide, envelope: bool) -> &'static str {
    match (envelope, side) {
        (false, _) => "",
        (true, EnvelopeSide::Max) => ", envelope maximum",
        (true, EnvelopeSide::Min) => ", envelope minimum",
    }
}

/// Trace at station `idx` of `fr`: the cross-section verification there and
/// the member verification of `segment`, or of the restraint segment
/// containing the station (the one with the larger ratio at a boundary).
#[allow(clippy::too_many_arguments)]
fn point_trace(
    model: &Model,
    prep: &Prepared,
    fr: &FrameResult,
    envelope: bool,
    source: ResultSource,
    side: EnvelopeSide,
    idx: usize,
    segment: Option<(f64, f64)>,
) -> Option<CheckTrace> {
    let x = *fr.stations.get(idx)?;
    let f = *fr.forces.get(idx)?;
    let n_ed = -f[0];
    let classification = classify(&prep.sec, n_ed, f[5], f[4]);
    let res = prep.resistance(classification.class).ok()?;
    let chk = section_check(&prep.sec, prep.params, res, n_ed, f[1], f[2], f[5], f[4]);
    let candidates = match segment {
        Some(s) => vec![s],
        None => segments_at(x, prep.length, prep.lb),
    };
    let mut member: Option<MemberDetail> = None;
    for seg in candidates {
        let o = check_segment(prep, fr, source, side, seg, prep.length);
        if o.unsupported.is_some() {
            return None;
        }
        if member.as_ref().is_none_or(|m| o.detail.ratio > m.ratio) {
            member = Some(o.detail);
        }
    }
    let member = member?;
    let member_w = prep.w(member.point.class).ok()?;
    let source_name = model.source_name(source);
    let input = PointInput {
        title: format!(
            "EN 1993-1-1 — frame {} ({}), {}{}, x = {:.3} m",
            prep.frame_name,
            prep.section_name,
            source_name,
            side_label(side, envelope),
            x
        ),
        location: format!(
            "{}{}, x = {:.3} m from joint i of a {:.3} m member",
            source_name,
            side_label(side, envelope),
            x,
            prep.length
        ),
        sec: &prep.sec,
        params: prep.params,
        classes: &prep.classes,
        eff: prep.eff.as_ref(),
        length: prep.length,
        fr,
        station: x,
        forces: f,
        classification: &classification,
        res,
        check: &chk,
        member: &member,
        member_w,
    };
    Some(sheet::build(&input))
}

/// Calculation trace of the EN 1993-1-1 checks at station `station_index` of
/// `frame` for one side of a result source (any station or combination, on
/// demand). It contains the cross-section verification at the station and the
/// member stability verification of the lateral-torsional restraint segment
/// containing it. `None` when the frame cannot be checked (not supported,
/// invalid parameters) or there are no results at that station.
pub fn trace_frame_at(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
    station_index: usize,
    params: &Ec3Params,
) -> Option<CheckTrace> {
    if crate::steel::en1993::angles::is_open_shape(model, frame) {
        return crate::steel::en1993::angles::trace_frame_at(model, frame, results, source, side, station_index, params);
    }
    let mut scratch = Ec3MemberCheck::empty(model, frame);
    let prep = prepare(model, frame, params, &mut scratch).ok()?;
    let (fr, envelope) = frame_result(results, frame, source, side)?;
    point_trace(
        model,
        &prep,
        fr,
        envelope,
        source,
        side,
        station_index,
        None,
    )
}

/// Checks every frame whose section material is steel to EN 1993-1-1. Shapes
/// outside the implemented scope are returned with a `NotSupported` status.
/// Frames are checked in parallel; the results are in frame order.
pub fn check_model(
    model: &Model,
    results: &AnalysisResults,
    combos: &[ResultSource],
    settings: &Ec3DesignSettings,
) -> Vec<Ec3MemberCheck> {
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
    frames.par_iter().map(|&id| check_frame(model, id, results, combos, settings.params_for(id))).collect()
}

/// The smallest C1 and the largest Cmy, Cmz and CmLT that any side of
/// `sources` gives a frame (its whole member set when it is in one), over
/// every lateral-torsional segment and every buckling span the check can
/// use. An envelope design ([`crate::common::envelope`]) specifies these
/// (`Ec3Params::c1`, `Ec3Params::cm`): with them and moments that bound every
/// combination's, its ratios are never below those of checking the
/// combinations one by one (C1, Cmy·CmLT and the kzy terms are not monotone
/// in the moments). A C1 given in `params` is kept. `None` without results.
pub fn moment_factor_bounds(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    sources: &[ResultSource],
    params: &Ec3Params,
) -> Option<(f64, [f64; 3])> {
    let mut c1_min = f64::INFINITY;
    let mut cm = [0.0f64; 3];
    let mut any = false;
    for &source in sources {
        for side in [EnvelopeSide::Max, EnvelopeSide::Min] {
            let Some((fr, envelope)) = crate::common::member_sets::steel_frame_result(model, frame, results, source, side) else {
                continue;
            };
            if side == EnvelopeSide::Min && !envelope {
                continue;
            }
            let Some(&length) = fr.stations.last() else { continue };
            any = true;
            let col = |k: usize| fr.forces.iter().map(|f| f[k]).collect::<Vec<f64>>();
            // Single angles are designed about their principal axes u-u and v-v.
            let (m2, m3) = match crate::steel::en1993::angles::principal_diagrams(model, frame, &fr) {
                Some((mu, mv)) => (mv, mu),
                None => (col(4), col(5)),
            };
            // The y-y and z-z spans around every point a segment check can take
            // as its representative point (each span once).
            let mut spans: [std::collections::BTreeSet<(u64, u64)>; 2] = Default::default();
            for (a, b) in segments(length, params.unbraced_length_ratio_ltb * length) {
                let d = MomentDiagram::of(&fr.stations, &m3, a, b);
                // kc = 1/√C1 for a specified C1: also bound kc of linear diagrams
                // (Table 6.6) from above.
                c1_min = c1_min.min(params.c1.unwrap_or_else(|| d.c1().min(1.0 / (d.kc() * d.kc()))));
                cm[2] = cm[2].max(d.cm());
                for x in segment_points(&fr.stations, a, b) {
                    for (k, ratio) in [params.unbraced_length_ratio_major, params.unbraced_length_ratio_minor].into_iter().enumerate() {
                        let s = span_containing(x, length, ratio * length);
                        spans[k].insert((s.0.to_bits(), s.1.to_bits()));
                    }
                }
            }
            for (k, m) in [&m3, &m2].into_iter().enumerate() {
                for &(a, b) in &spans[k] {
                    cm[k] = cm[k].max(MomentDiagram::of(&fr.stations, m, f64::from_bits(a), f64::from_bits(b)).cm());
                }
            }
        }
    }
    any.then_some((c1_min, cm))
}
