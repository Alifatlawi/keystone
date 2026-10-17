//! Calculation traces (check sheets) of the EN 1992-1-1 concrete design.
//!
//! As for ACI 318-19, the design functions record their steps while
//! computing, so the sheet shows exactly the numbers the design used.

use super::check::{
    Ec2ColumnDemand, Ec2ColumnSetup, beam_sample, column_shear, ec2_column_setup, ec2_material, source_demands,
};
use super::column::second_order_traced;
use super::params::{ES, Ec2Material, Ec2Ndp};
use crate::common::status::EnvelopeSide;
use crate::concrete::aci318::check::{BeamGeometry, ConcreteMemberKind, beam_geometry_in, resolve_kind};
use crate::concrete::section::{CapacityRatio, ColumnSection, ColumnShape};
use crate::concrete::aci318::params::{ColumnLayout, ColumnMode, ConcreteDesignParams};
use crate::concrete::aci318::trace::Rec;
use crate::common::trace::{CheckTrace, Comparison, TraceUnit as U};
use keystone_core::{FrameId, Model, ResultSource};
use keystone_solver::{AnalysisResults, FrameResult};

fn sheet<'a>(trace: &'a mut CheckTrace, heading: &str) -> Rec<'a> {
    Rec::new(Some(trace.section(heading)))
}

fn title(model: &Model, results: &AnalysisResults, frame: FrameId, (source, side, x): (ResultSource, EnvelopeSide, f64), item: Option<&str>) -> String {
    let f = model.frames.get(frame);
    let name = f.map_or("?", |f| f.name.as_str());
    let section = f.and_then(|f| model.sections.get(f.section)).map_or("?", |s| s.name.as_str());
    let envelope = results.envelope(source).is_some_and(|(max, min)| !std::ptr::eq(max, min));
    let side = match (envelope, side) {
        (false, _) => "",
        (true, EnvelopeSide::Max) => " (max)",
        (true, EnvelopeSide::Min) => " (min)",
    };
    let mut t = format!("EN 1992-1-1 — frame {name} ({section}), {}{side}, x = {x:.3} m", model.source_name(source));
    if let Some(item) = item {
        t.push_str(&format!(" — governing: {item}"));
    }
    t
}

fn materials(trace: &mut CheckTrace, mat: &Ec2Material) {
    let mut r = sheet(trace, "Materials");
    r.note(|| {
        "EN 1992-1-1 with the nationally determined parameters of the design settings (recommended values unless \
         changed); expressions with numeric constants are in MPa and mm"
            .into()
    });
    let fck = r.given(ec2!("3.1.2"), "Characteristic cylinder strength", "fck", mat.fck, U::Stress);
    let gc = r.given(ec2!("2.4.2.4"), "Partial factor for concrete", "γc", mat.gamma_c, U::Dimensionless);
    let acc = r.given(ec2!("3.1.6(1)"), "Long-term coefficient on the compressive strength", "αcc", mat.alpha_cc, U::Dimensionless);
    r.value(ec2!("3.1.6(1)"), "Design compressive strength", "fcd", "{αcc}·{fck}/{γc}", &[("αcc", acc, U::Dimensionless), ("fck", fck, U::Stress), ("γc", gc, U::Dimensionless)], mat.fcd, U::Stress);
    let fctm = if mat.fck_mpa() <= 50.0 {
        r.value(ec2!("Table 3.1"), "Mean tensile strength (fck in MPa)", "fctm", "0.30·{fck}^(2/3)", &[("fck", fck, U::Stress)], mat.fctm, U::Stress)
    } else {
        r.value(ec2!("Table 3.1"), "Mean tensile strength (fcm = fck + 8 MPa)", "fctm", "2.12·ln(1 + {fcm}/10)", &[("fcm", mat.fcm, U::Stress)], mat.fctm, U::Stress)
    };
    r.value(ec2!("Table 3.1"), "5 % fractile tensile strength", "fctk,0.05", "0.7·{fctm}", &[("fctm", fctm, U::Stress)], mat.fctk005, U::Stress);
    r.given(ec2!("3.1.3"), "Modulus of elasticity of concrete (material definition)", "Ecm", mat.ecm, U::Stress);
    r.given(ec2!("Table 3.1"), "Strain at the peak of the parabola", "εc2", mat.eps_c2, U::Dimensionless);
    r.given(ec2!("Table 3.1"), "Ultimate compressive strain", "εcu2 = εcu3", mat.eps_cu2, U::Dimensionless);
    r.given(ec2!("Table 3.1"), "Exponent of the parabola", "n", mat.n, U::Dimensionless);
    if mat.fck_mpa() <= 50.0 {
        r.given(ec2!("3.1.7(3)"), "Depth factor of the rectangular block", "λ", mat.lambda, U::Dimensionless);
        r.given(ec2!("3.1.7(3)"), "Strength factor of the rectangular block", "η", mat.eta, U::Dimensionless);
    } else {
        r.value(ec2!("3.1.7(3)"), "Depth factor of the rectangular block", "λ", "0.8 − ({fck} − 50)/400", &[("fck", fck, U::Stress)], mat.lambda, U::Dimensionless);
        r.value(ec2!("3.1.7(3)"), "Strength factor of the rectangular block", "η", "1.0 − ({fck} − 50)/200", &[("fck", fck, U::Stress)], mat.eta, U::Dimensionless);
    }
    let fyk = r.given(ec2!("3.2.2"), "Characteristic yield strength of the bars", "fyk", mat.fyk, U::Stress);
    let gs = r.given(ec2!("2.4.2.4"), "Partial factor for reinforcement", "γs", mat.gamma_s, U::Dimensionless);
    let fyd = r.value(ec2!("3.2.7"), "Design yield strength", "fyd", "{fyk}/{γs}", &[("fyk", fyk, U::Stress), ("γs", gs, U::Dimensionless)], mat.fyd, U::Stress);
    r.given(ec2!("3.2.2"), "Characteristic yield strength of the links", "fywk", mat.fywk, U::Stress);
    r.given(ec2!("3.2.7(4)"), "Modulus of elasticity of the reinforcement", "Es", ES, U::Stress);
    r.value(ec2!("3.2.7"), "Design yield strain", "εyd", "{fyd}/{Es}", &[("fyd", fyd, U::Stress), ("Es", ES, U::Stress)], mat.eps_yd(), U::Dimensionless);
}

/// Trace of a rectangular beam at one station for the forces `f`.
#[allow(clippy::too_many_arguments)]
pub(super) fn beam_trace(
    model: &Model,
    results: &AnalysisResults,
    frame: FrameId,
    geo: &BeamGeometry,
    params: &ConcreteDesignParams,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    at: (ResultSource, EnvelopeSide, f64),
    fr: &FrameResult,
    k: usize,
    item: Option<&str>,
) -> CheckTrace {
    let f = &fr.forces[k];
    let mut t = CheckTrace::for_edition(super::EDITION, title(model, results, frame, at, item));
    materials(&mut t, mat);
    {
        let mut r = sheet(&mut t, "Section and effective depths");
        if geo.flange.is_some() {
            r.note(|| "T- or L-beam: depth h along local 2, web width b along local 3, flange at the top (+2) face".into());
        } else {
            r.note(|| "rectangular beam: depth h along local 2, width b along local 3".into());
        }
        let b = r.given(ec2!("5.3.2"), "Width", "b", geo.b, U::Length);
        let h = r.given(ec2!("5.3.2"), "Depth", "h", geo.h, U::Length);
        r.value(ec2!("6.2.2(1)"), "Gross area", "Ac", "{b}·{h}", &[("b", b, U::Length), ("h", h, U::Length)], geo.ag, U::Area);
        let (nominal, link) = (params.nominal_cover, params.stirrup_diameter);
        let ct = r.axis(ec2!("4.4.1"), "Top face to the centre of the top bars", "c,top", nominal.map(|c| c.top), link, params.top_bar_diameter(), params.cover_top);
        let cb = r.axis(
            ec2!("4.4.1"),
            "Bottom face to the centre of the bottom bars",
            "c,bot",
            nominal.map(|c| c.bottom),
            link,
            params.bottom_bar_diameter(),
            params.cover_bottom,
        );
        r.axis(ec2!("4.4.1"), "Side face to the centre of the bars", "c,side", nominal.map(|c| c.side), link, params.bar_diameter, params.cover_side);
        r.value(ec2!("6.1"), "Effective depth of the bottom steel (+M3)", "d,bot", "{h} − {c,bot}", &[("h", h, U::Length), ("c,bot", cb, U::Length)], geo.d_bottom, U::Length);
        r.value(ec2!("6.1"), "Effective depth of the top steel (−M3)", "d,top", "{h} − {c,top}", &[("h", h, U::Length), ("c,top", ct, U::Length)], geo.d_top, U::Length);
        if params.beam_mode == crate::concrete::aci318::BeamMode::Check {
            let bars = &params.beam_bars;
            r.note(|| {
                format!(
                    "provided bars: top {} Ø{:.0}, bottom {} Ø{:.0}, links {} legs Ø{:.0} at {:.0} mm",
                    bars.top_count,
                    bars.top_diameter * 1e3,
                    bars.bottom_count,
                    bars.bottom_diameter * 1e3,
                    bars.stirrup_legs,
                    params.stirrup_diameter * 1e3,
                    bars.stirrup_spacing * 1e3
                )
            });
        }
    }
    {
        let mut r = sheet(&mut t, "Design actions");
        r.note(|| format!("analysis forces at x = {:.3} m from joint i", at.2));
        let p = r.given(ec2!("5.1"), "Axial force (tension positive)", "P", f[0], U::Force);
        r.given(ec2!("5.1"), "Shear along local 2", "V2", f[1], U::Force);
        r.given(ec2!("5.1"), "Torsion", "T", f[3], U::Moment);
        r.given(ec2!("5.1"), "Moment about local 3", "M3", f[5], U::Moment);
        r.value(ec2!("6.2.2(1)"), "Axial force, compression positive", "NEd", "−{P}", &[("P", p, U::Force)], -p, U::Force);
        if f[4] != 0.0 || f[2] != 0.0 {
            r.note(|| format!("minor-axis actions are not designed for beams (M2 = {:.2} kN·m, V3 = {:.2} kN)", f[4] / 1e3, f[2] / 1e3));
        }
        if f[0].abs() > 0.08 * mat.fck * geo.ag {
            r.note(|| "the axial force exceeds 0.08·fck·Ac: bending is designed ignoring it; consider designing the member as a column".into());
        }
    }
    let be = match &geo.flange {
        Some(fl) => {
            let mut r = sheet(&mut t, "Flange (T- or L-beam)");
            r.note(|| format!("{}; the flange is at the top face (+2): in compression for +M3, in tension for −M3", fl.describe()));
            r.note(|| "b above is the web width bw; shear and torsion use the web only (flanges neglected)".into());
            for n in &fl.notes {
                r.note(|| n.clone());
            }
            r.given(ec2!("5.3.2.1"), "Flange (slab) thickness", "hf", fl.thickness, U::Length);
            super::check::ec2_flange_at(geo, fr, k, &mut r)
        }
        None => None,
    };
    beam_sample(geo, be, params, mat, ndp, f, Some(&mut t));
    t
}

/// Trace of a column demand on `section` (the bars designed or checked).
#[allow(clippy::too_many_arguments)]
pub(super) fn column_trace(
    model: &Model,
    results: &AnalysisResults,
    frame: FrameId,
    setup: &Ec2ColumnSetup,
    params: &ConcreteDesignParams,
    mat: &Ec2Material,
    ndp: &Ec2Ndp,
    section: &ColumnSection,
    demand: &Ec2ColumnDemand,
    cap: Option<CapacityRatio>,
    item: Option<&str>,
    bar_note: Option<String>,
) -> CheckTrace {
    let at = (demand.source, demand.side, demand.station);
    let mut t = CheckTrace::for_edition(super::EDITION, title(model, results, frame, at, item));
    materials(&mut t, mat);
    let ac = setup.base.ag;
    let ast = {
        let mut r = sheet(&mut t, "Section and reinforcement");
        match setup.base.shape {
            ColumnShape::Rectangle { h, b } => {
                r.note(|| "rectangular column: depth h along local 2, width b along local 3".into());
                r.given(ec2!("5.3.1"), "Depth", "h", h, U::Length);
                r.given(ec2!("5.3.1"), "Width", "b", b, U::Length);
                r.value(ec2!("6.1"), "Gross area", "Ac", "{h}·{b}", &[("h", h, U::Length), ("b", b, U::Length)], ac, U::Area);
            }
            ColumnShape::Circle { d } => {
                r.note(|| "circular column".into());
                r.given(ec2!("5.3.1"), "Diameter", "D", d, U::Length);
                r.value(ec2!("6.1"), "Gross area", "Ac", "π·{D}²/4", &[("D", d, U::Length)], ac, U::Area);
            }
        }
        r.axis(ec2!("4.4.1"), "Face to the centre of the bars", "c", params.nominal_cover.map(|c| c.side), params.stirrup_diameter, params.bar_diameter, params.cover_side);
        let n = section.bars.len();
        r.note(|| match setup.base.layout {
            ColumnLayout::Rectangular { bars_along_3, bars_along_2 } => {
                format!("{n} bars: {bars_along_3} on each face across the width, {bars_along_2} on each face across the depth (corner bars shared)")
            }
            ColumnLayout::Circular { bars } => format!("{bars} bars equally spaced on a circle"),
        });
        let nb = r.given(ec2!("9.5.2"), "Number of longitudinal bars", "nbars", n as f64, U::Dimensionless);
        let ab = match (params.column_mode, &bar_note) {
            (ColumnMode::Check, _) => r.value(ec2!("9.5.2"), "Area of one bar", "Ab", "π·{Ø}²/4", &[("Ø", params.bar_diameter, U::Length)], section.bar_area, U::Area),
            (ColumnMode::Design, note) => {
                if let Some(note) = note {
                    r.note(|| note.clone());
                }
                r.given(ec2!("9.5.2"), "Area of one bar (required)", "Ab", section.bar_area, U::Area)
            }
        };
        let ast = r.value(ec2!("9.5.2"), "Total longitudinal steel", "As", "{nbars}·{Ab}", &[("nbars", nb, U::Dimensionless), ("Ab", ab, U::Area)], section.steel_area(), U::Area);
        let n_ed = demand.n_member.max(0.0);
        let as_min = r.value(
            ec2!("9.5.2(2)"),
            "Minimum longitudinal steel (NEd of this result)",
            "As,min",
            "max({k1}·{NEd}/{fyd}, {k2}·{Ac})",
            &[("k1", ndp.col_as_min_axial, U::Dimensionless), ("NEd", n_ed, U::Force), ("fyd", mat.fyd, U::Stress), ("k2", ndp.col_as_min_floor, U::Dimensionless), ("Ac", ac, U::Area)],
            (ndp.col_as_min_axial * n_ed / mat.fyd).max(ndp.col_as_min_floor * ac),
            U::Area,
        );
        let as_max = r.value(ec2!("9.5.2(3)"), "Maximum longitudinal steel outside laps", "As,max", "{k}·{Ac}", &[("k", ndp.col_as_max, U::Dimensionless), ("Ac", ac, U::Area)], ndp.col_as_max * ac, U::Area);
        if ast < as_min - 1e-12 {
            r.note(|| "As is below As,min (9.5.2(2))".into());
        }
        if ast > as_max + 1e-12 {
            r.note(|| "As exceeds As,max (9.5.2(3))".into());
        }
        ast
    };
    let n_rd0 = {
        let mut r = sheet(&mut t, "Axial resistance");
        r.note(|| "pure compression: uniform strain εc2 (6.1(5)), concrete at fcd and bars at Es·εc2 ≤ fyd".into());
        let n0 = r.value(
            ec2!("6.1(5)"),
            "Design resistance in pure compression",
            "NRd,0",
            "{fcd}·({Ac} − {As}) + min({Es}·{εc2}, {fyd})·{As}",
            &[("fcd", mat.fcd, U::Stress), ("Ac", ac, U::Area), ("As", ast, U::Area), ("Es", ES, U::Stress), ("εc2", mat.eps_c2, U::Dimensionless), ("fyd", mat.fyd, U::Stress)],
            section.po(),
            U::Force,
        );
        r.value(ec2!("6.1"), "Design resistance in pure tension", "NRd,t", "{fyd}·{As}", &[("fyd", mat.fyd, U::Stress), ("As", ast, U::Area)], section.phi_pnt(), U::Force);
        n0
    };
    let f = demand.forces;
    {
        let mut r = sheet(&mut t, "Analysis forces");
        r.note(|| format!("analysis forces at x = {:.3} m from joint i", demand.station));
        let p = r.given(ec2!("5.1"), "Axial force (tension positive)", "P", f[0], U::Force);
        r.given(ec2!("5.1"), "Shear along local 2", "V2", f[1], U::Force);
        r.given(ec2!("5.1"), "Shear along local 3", "V3", f[2], U::Force);
        r.given(ec2!("5.1"), "Torsion", "T", f[3], U::Moment);
        r.given(ec2!("5.1"), "Moment about local 2", "M2", f[4], U::Moment);
        r.given(ec2!("5.1"), "Moment about local 3", "M3", f[5], U::Moment);
        r.value(ec2!("5.1"), "Axial force, compression positive", "NEd", "−{P}", &[("P", p, U::Force)], -p, U::Force);
        r.note(|| {
            format!(
                "imperfection case: the geometric imperfection acts about local {} (5.8.9(2): in one direction at a time; \
                 both cases are checked and the worse governs)",
                if demand.case == 0 { 3 } else { 2 }
            )
        });
    }
    for (k, input, heading) in [(0usize, &setup.axis3, "Slenderness and second order, bending about local 3 (M3)"), (1, &setup.axis2, "Slenderness and second order, bending about local 2 (M2)")] {
        let mut r = sheet(&mut t, heading);
        let length = r.given("", "Member length", "L", input.length, U::Length);
        let (kf, ratio) = if k == 0 { (params.k33, params.unsupported_ratio_33) } else { (params.k22, params.unsupported_ratio_22) };
        r.value(
            ec2!("5.8.3.2"),
            "Effective length",
            "l0",
            "{k}·{lu/L}·{L}",
            &[("k", kf, U::Dimensionless), ("lu/L", ratio, U::Dimensionless), ("L", length, U::Length)],
            input.l0,
            U::Length,
        );
        r.given(ec2!("5.8.8.3(2)"), "Radius of gyration of the reinforcement", "is", input.i_s, U::Length);
        second_order_traced(
            input,
            demand.n_member,
            demand.ends[k][0],
            demand.ends[k][1],
            demand.transverse[k],
            params.sway,
            demand.case == k,
            ast,
            params.creep_ratio,
            mat,
            ndp,
            params.second_order,
            &mut r,
        );
    }
    let [n_ed, m2_ed, m3_ed] = demand.design;
    {
        let mut r = sheet(&mut t, "Design actions");
        r.given(ec2!("6.1"), "Design axial compression", "NEd", n_ed, U::Force);
        for (k, slot, end, sym, analysis) in [(0usize, 2usize, 5usize, "MEd3", "M3"), (1, 1, 4, "MEd2", "M2")] {
            let mag = &demand.slenderness[k];
            let dm = if mag.imperfection { demand.n_member.max(0.0) * mag.e_i } else { 0.0 };
            let expression = format!("±max(|{{{analysis}}}| + {{ΔMi}}, {{MEd,min}})");
            let title = match (mag.slender, mag.imperfection) {
                (true, true) => "Design moment: station moment plus the imperfection, at least the member moment MEd with second order",
                (true, false) => "Design moment: station moment, at least the member moment MEd with second order",
                (false, true) => "Design moment: station moment plus the imperfection, at least NEd·e0",
                (false, false) => "Design moment: first-order station moment",
            };
            r.value(
                ec2!("5.8.8.2, 6.1(4)"),
                title,
                sym,
                &expression,
                &[(analysis, f[end], U::Moment), ("ΔMi", dm, U::Moment), ("MEd,min", mag.m_ed, U::Moment)],
                demand.design[slot],
                U::Moment,
            );
        }
    }
    {
        let cap = cap.unwrap_or_else(|| section.surface().ratio(n_ed, m2_ed, m3_ed));
        let mut r = sheet(&mut t, "Axial force and biaxial bending (radial method)");
        r.note(|| {
            "the resistance surface (NRd, MRd2, MRd3) is computed by strain compatibility (6.1: parabola-rectangle \
             diagram, strain limits of Figure 6.1, bars at ±fyd); the demand ray from the origin through \
             D = (NEd, MEd2, MEd3) leaves the surface at C and the utilisation is |D|/|C|. Both axes are checked \
             together (more onerous than the separate checks of 5.8.9(3))"
                .into()
        });
        r.given(ec2!("6.1"), "Demand, axial", "NEd", n_ed, U::Force);
        r.given(ec2!("6.1"), "Demand, moment about local 2", "MEd2", m2_ed, U::Moment);
        r.given(ec2!("6.1"), "Demand, moment about local 3", "MEd3", m3_ed, U::Moment);
        let ratio = if let Some(p) = cap.point {
            r.note(|| format!("resistance point: neutral axis with its compression side at θ = {:.2}° from local 2 towards local 3", p.theta.to_degrees()));
            r.given(ec2!("6.1"), "Neutral-axis depth at the resistance point", "x", p.c, U::Length);
            r.given(ec2!("6.1"), "Strain of the extreme tension bar (tension +)", "εs", p.eps_t, U::Dimensionless);
            let c = cap.capacity;
            r.given(ec2!("6.1"), "Resistance on the demand ray, axial", "NRd", c[0], U::Force);
            r.given(ec2!("6.1"), "Resistance on the demand ray, about local 2", "MRd2", c[1], U::Moment);
            r.given(ec2!("6.1"), "Resistance on the demand ray, about local 3", "MRd3", c[2], U::Moment);
            let scale_p = mat.fck * ac;
            let scale_m = scale_p * section.size();
            let comps = [
                (n_ed.abs() / scale_p, "{NEd}/{NRd}", ("NEd", n_ed, U::Force), ("NRd", c[0], U::Force)),
                (m2_ed.abs() / scale_m, "{MEd2}/{MRd2}", ("MEd2", m2_ed, U::Moment), ("MRd2", c[1], U::Moment)),
                (m3_ed.abs() / scale_m, "{MEd3}/{MRd3}", ("MEd3", m3_ed, U::Moment), ("MRd3", c[2], U::Moment)),
            ];
            let (_, expr, a, b) = comps.into_iter().fold(comps[0], |best, x| if x.0 > best.0 { x } else { best });
            r.value(ec2!("6.1"), "Utilisation along the ray", "ratio", expr, &[a, b], cap.ratio, U::Dimensionless)
        } else if cap.axial_limit {
            r.note(|| "pure compression governs".into());
            r.value(ec2!("6.1(5)"), "Utilisation in pure compression", "ratio", "{NEd}/{NRd,0}", &[("NEd", n_ed, U::Force), ("NRd,0", n_rd0, U::Force)], cap.ratio, U::Dimensionless)
        } else if n_ed < 0.0 && cap.ratio.is_finite() && cap.capacity[0] < 0.0 {
            r.note(|| "pure axial tension".into());
            r.value(ec2!("6.1"), "Utilisation in axial tension", "ratio", "−{NEd}/{NRd,t}", &[("NEd", n_ed, U::Force), ("NRd,t", -cap.capacity[0], U::Force)], cap.ratio, U::Dimensionless)
        } else {
            r.note(|| if cap.ratio == 0.0 { "no demand at this point".into() } else { "the demand ray did not meet the surface".into() });
            r.given(ec2!("6.1"), "Utilisation", "ratio", cap.ratio, U::Dimensionless)
        };
        r.check(ec2!("6.1"), "Resistance to axial force and bending", "ratio", ratio, Comparison::LessOrEqual, 1.0);
    }
    column_shear(setup, params, mat, ndp, section, &f, Some(&mut t));
    t
}

/// Calculation trace of one concrete frame to EN 1992-1-1 at output station
/// `station_index` of `source` (envelope side `side`).
///
/// Columns are traced for the worse of the two imperfection cases; in check
/// mode with the given bars, in design mode with the bars required for this
/// result source alone. `None` when the frame cannot be designed or has no
/// results at that station.
#[allow(clippy::too_many_arguments)]
pub fn trace_frame_at(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
    station_index: usize,
    params: &ConcreteDesignParams,
    ndp: &Ec2Ndp,
) -> Option<CheckTrace> {
    let params = &params.resolved(model);
    let (shape, mat) = ec2_material(model, frame, params, ndp).ok()?;
    let (max, min) = results.envelope(source)?;
    let (side, r) = if std::ptr::eq(max, min) {
        (EnvelopeSide::Max, max)
    } else if side == EnvelopeSide::Min {
        (side, min)
    } else {
        (side, max)
    };
    let fr = r.frames.get(&frame)?;
    fr.forces.get(station_index)?;
    let x = *fr.stations.get(station_index)?;
    match resolve_kind(model, frame, params.member_type) {
        ConcreteMemberKind::Beam => {
            let geo = beam_geometry_in(model, frame, &shape, params).ok()?;
            Some(beam_trace(model, results, frame, &geo, params, &mat, ndp, (source, side, x), fr, station_index, None))
        }
        ConcreteMemberKind::Column => {
            let setup = ec2_column_setup(&shape, params, &mat, model.frame_length(frame)).ok()?;
            let (section, note) = match params.column_mode {
                ColumnMode::Check => (setup.section.clone(), None),
                ColumnMode::Design => {
                    let design = super::check::design_frame(model, frame, results, &[source], params, ndp);
                    let col = design.column?;
                    (
                        setup.section.with_bar_area(col.bar_area),
                        Some(format!(
                            "bar area from the design for {} alone: the smallest steel area between As,min and As,max \
                             that satisfies all its stations",
                            model.source_name(source)
                        )),
                    )
                }
            };
            // Longitudinal torsion steel of this result taken from the bars (6.3.2(3)).
            let asl_t = fr
                .forces
                .iter()
                .filter_map(|f| column_shear(&setup, params, &mat, ndp, &section, f, None).2)
                .map(|t| t.asl)
                .fold(0.0, f64::max);
            let (section, note) = if asl_t > 0.0 {
                let n_bars = section.bars.len() as f64;
                let eff = section.with_bar_area(((section.steel_area() - asl_t) / n_bars).max(0.0));
                let text = format!(
                    "the bars carry N–M less the longitudinal torsion steel ΣAsl = {:.0} mm² of this result (6.3.2(3)): {:.0} mm² per bar",
                    asl_t * 1e6,
                    eff.bar_area * 1e6
                );
                (eff, Some(note.map_or(text.clone(), |n| format!("{n}; {text}"))))
            } else {
                (section, note)
            };
            let demands = source_demands(&setup, params, &mat, ndp, section.steel_area(), source, side, fr);
            let n = fr.forces.len();
            let surface = section.surface();
            let pick = [station_index, n + station_index]
                .into_iter()
                .filter_map(|k| demands.get(k))
                .map(|d| (surface.ratio(d.design[0], d.design[1], d.design[2]), d))
                .max_by(|a, b| a.0.ratio.total_cmp(&b.0.ratio))?;
            Some(column_trace(model, results, frame, &setup, params, &mat, ndp, &section, pick.1, Some(pick.0), None, note))
        }
    }
}
