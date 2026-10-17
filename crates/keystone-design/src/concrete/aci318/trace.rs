//! Calculation traces (detailed check sheets) of the ACI 318-19 concrete
//! design.
//!
//! The design functions take a [`Rec`] and record each step while they
//! compute it: the recorded value *is* the value the design goes on to use,
//! so the sheet cannot drift from the numbers in [`ConcreteDesign`]. Without
//! a trace section the recorder only passes the values through.
//!
//! Expressions follow the SI form of ACI 318-19: wherever an expression has
//! a numeric constant such as 0.17·√f'c, stresses are in MPa and √f'c is in
//! MPa (a note at the top of each sheet says so).
//!
//! [`ConcreteDesign`]: super::ConcreteDesign

use super::check::{
    BeamGeometry, ColumnDemand, ColumnSetup, beam_geometry_in, beam_sample, column_setup,
    column_shear, frame_material, resolve_kind, source_demands,
};
use crate::concrete::section::{CapacityRatio, ColumnSection, ColumnShape};
use super::params::{
    ColumnLayout, ColumnMode, ConcreteDesignParams, ConcreteMaterial, Confinement, EPS_CU, ES,
    PHI_TENSION,
};
use super::{ConcreteMemberKind, Magnification};
use crate::common::status::EnvelopeSide;
use crate::common::trace::{CheckTrace, Comparison, TraceSection, TraceUnit as U};
use keystone_core::{FrameId, Model, ResultSource};
use keystone_solver::AnalysisResults;

/// Optional trace recorder used by the design functions.
pub(crate) struct Rec<'a> {
    sec: Option<&'a mut TraceSection>,
}

impl<'a> Rec<'a> {
    pub(crate) fn new(sec: Option<&'a mut TraceSection>) -> Self {
        Self { sec }
    }

    /// A recorder that records nothing.
    pub(crate) fn off() -> Self {
        Self { sec: None }
    }

    /// Records a computed value (if tracing) and returns it unchanged.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn value(
        &mut self,
        clause: &str,
        title: &str,
        symbol: &str,
        expression: &str,
        inputs: &[(&str, f64, U)],
        value: f64,
        unit: U,
    ) -> f64 {
        if let Some(s) = self.sec.as_deref_mut() {
            s.value(clause, title, symbol, expression, inputs, value, unit);
        }
        value
    }

    /// Records an input quantity (`symbol = value`).
    pub(crate) fn given(
        &mut self,
        clause: &str,
        title: &str,
        symbol: &str,
        value: f64,
        unit: U,
    ) -> f64 {
        if let Some(s) = self.sec.as_deref_mut() {
            let expression = format!("{{{symbol}}}");
            s.value(
                clause,
                title,
                symbol,
                &expression,
                &[(symbol, value, unit)],
                value,
                unit,
            );
        }
        value
    }

    /// Records the axis distance `value` of one face: an input for settings
    /// without nominal cover (`cnom` is `None`), otherwise derived as
    /// cnom + Øw + Ø/2 from the nominal cover, the link and the bar diameter.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn axis(&mut self, clause: &str, title: &str, symbol: &str, cnom: Option<f64>, link: f64, bar: f64, value: f64) -> f64 {
        match cnom {
            None => self.given(clause, title, symbol, value, U::Length),
            Some(c) => self.value(
                clause,
                title,
                symbol,
                "{cnom} + {Øw} + {Ø}/2",
                &[("cnom", c, U::Length), ("Øw", link, U::Length), ("Ø", bar, U::Length)],
                value,
                U::Length,
            ),
        }
    }

    /// Records a comparison (if tracing) and returns whether it holds.
    pub(crate) fn check(
        &mut self,
        clause: &str,
        title: &str,
        symbol: &str,
        value: f64,
        comparison: Comparison,
        limit: f64,
    ) -> bool {
        match self.sec.as_deref_mut() {
            Some(s) => s.check(clause, title, symbol, value, comparison, limit),
            None => comparison.holds(value, limit),
        }
    }

    /// Records a note; the text is only built when tracing.
    pub(crate) fn note(&mut self, text: impl FnOnce() -> String) {
        if let Some(s) = self.sec.as_deref_mut() {
            s.note(text());
        }
    }
}

fn sheet<'a>(trace: &'a mut CheckTrace, heading: &str) -> Rec<'a> {
    Rec::new(Some(trace.section(heading)))
}

fn title(
    model: &Model,
    results: &AnalysisResults,
    frame: FrameId,
    (source, side, x): (ResultSource, EnvelopeSide, f64),
    item: Option<&str>,
) -> String {
    let f = model.frames.get(frame);
    let name = f.map_or("?", |f| f.name.as_str());
    let section = f
        .and_then(|f| model.sections.get(f.section))
        .map_or("?", |s| s.name.as_str());
    let envelope = results
        .envelope(source)
        .is_some_and(|(max, min)| !std::ptr::eq(max, min));
    let side = match (envelope, side) {
        (false, _) => "",
        (true, EnvelopeSide::Max) => " (max)",
        (true, EnvelopeSide::Min) => " (min)",
    };
    let mut t = format!(
        "ACI 318-19 — frame {name} ({section}), {}{side}, x = {x:.3} m",
        model.source_name(source)
    );
    if let Some(item) = item {
        t.push_str(&format!(" — governing: {item}"));
    }
    t
}

fn materials(trace: &mut CheckTrace, mat: &ConcreteMaterial) {
    let mut r = sheet(trace, "Materials");
    r.note(|| {
        "SI form of ACI 318-19: in expressions with numeric constants (for example \
         0.17·√f'c), stresses are in MPa and √f'c is in MPa"
            .into()
    });
    r.given(
        aci!("19.2.1.1"),
        "Specified compressive strength of concrete",
        "f'c",
        mat.fc,
        U::Stress,
    );
    r.given(
        aci!("19.2.2.1"),
        "Modulus of elasticity of concrete (material definition)",
        "Ec",
        mat.ec,
        U::Stress,
    );
    r.given(
        aci!("20.2.2.4"),
        "Yield strength of the longitudinal steel",
        "fy",
        mat.fy,
        U::Stress,
    );
    r.given(
        aci!("20.2.2.4"),
        "Yield strength of the transverse steel",
        "fyt",
        mat.fyt,
        U::Stress,
    );
    r.given(
        aci!("19.2.4"),
        "Lightweight-concrete modification factor",
        "λ",
        mat.lambda,
        U::Dimensionless,
    );
    r.value(
        aci!("Table 22.2.2.4.3"),
        "Stress-block depth factor, between 0.65 and 0.85",
        "β1",
        "0.85 − 0.05·({f'c} − 28 MPa)/(7 MPa)",
        &[("f'c", mat.fc, U::Stress)],
        mat.beta1,
        U::Dimensionless,
    );
    r.given(
        aci!("20.2.2.2"),
        "Modulus of elasticity of the reinforcement",
        "Es",
        ES,
        U::Stress,
    );
    r.given(
        aci!("22.2.2.1"),
        "Ultimate concrete compressive strain",
        "εcu",
        EPS_CU,
        U::Dimensionless,
    );
    r.value(
        aci!("21.2.2.1"),
        "Yield strain of the longitudinal steel",
        "εty",
        "{fy}/{Es}",
        &[("fy", mat.fy, U::Stress), ("Es", ES, U::Stress)],
        mat.eps_ty(),
        U::Dimensionless,
    );
}

/// Records the stirrup-centreline offset from a face (`e`).
fn inset(
    r: &mut Rec,
    symbol: &str,
    cover_symbol: &str,
    cover: f64,
    params: &ConcreteDesignParams,
    value: f64,
) {
    if cover - 0.5 * (params.bar_diameter + params.stirrup_diameter) > 0.0 {
        let expression = format!("{{{cover_symbol}}} − ({{db}} + {{ds}})/2");
        r.value(
            aci!("22.7.6.1"),
            "Face to the closed-stirrup centreline",
            symbol,
            &expression,
            &[
                (cover_symbol, cover, U::Length),
                ("db", params.bar_diameter, U::Length),
                ("ds", params.stirrup_diameter, U::Length),
            ],
            value,
            U::Length,
        );
    } else {
        r.note(|| format!("{symbol}: the cover is smaller than half a bar plus half a stirrup; the cover is used"));
        r.given(
            aci!("22.7.6.1"),
            "Face to the closed-stirrup centreline",
            symbol,
            value,
            U::Length,
        );
    }
}

/// Trace of a rectangular beam at one station for the forces `f`.
#[allow(clippy::too_many_arguments)]
pub(super) fn beam_trace(
    model: &Model,
    results: &AnalysisResults,
    frame: FrameId,
    geo: &BeamGeometry,
    params: &ConcreteDesignParams,
    mat: &ConcreteMaterial,
    at: (ResultSource, EnvelopeSide, f64),
    f: &[f64; 6],
    item: Option<&str>,
) -> CheckTrace {
    let mut t = CheckTrace::for_edition(super::EDITION, title(model, results, frame, at, item));
    materials(&mut t, mat);
    {
        let mut r = sheet(&mut t, "Section and effective depths");
        if geo.flange.is_some() {
            r.note(|| "T- or L-beam: depth h along local 2, web width b along local 3, flange at the top (+2) face".into());
        } else {
            r.note(|| "rectangular beam: depth h along local 2, width b along local 3".into());
        }
        let b = r.given(aci!("9.2"), "Width", "b", geo.b, U::Length);
        let h = r.given(aci!("9.2"), "Depth", "h", geo.h, U::Length);
        r.value(
            aci!("22.5.5.1"),
            "Gross area",
            "Ag",
            "{b}·{h}",
            &[("b", b, U::Length), ("h", h, U::Length)],
            geo.ag,
            U::Area,
        );
        let nominal = params.nominal_cover;
        let link = params.stirrup_diameter;
        let ct = r.axis(
            aci!("20.5.1"),
            "Top face to the centre of the top bars",
            "c,top",
            nominal.map(|c| c.top),
            link,
            params.top_bar_diameter(),
            params.cover_top,
        );
        let cb = r.axis(
            aci!("20.5.1"),
            "Bottom face to the centre of the bottom bars",
            "c,bot",
            nominal.map(|c| c.bottom),
            link,
            params.bottom_bar_diameter(),
            params.cover_bottom,
        );
        let cs = r.axis(
            aci!("20.5.1"),
            "Side face to the centre of the bars",
            "c,side",
            nominal.map(|c| c.side),
            link,
            params.bar_diameter,
            params.cover_side,
        );
        r.value(
            aci!("9.7.1"),
            "Effective depth of the bottom steel (+M3)",
            "d,bot",
            "{h} − {c,bot}",
            &[("h", h, U::Length), ("c,bot", cb, U::Length)],
            geo.d_bottom,
            U::Length,
        );
        r.value(
            aci!("9.7.1"),
            "Effective depth of the top steel (−M3)",
            "d,top",
            "{h} − {c,top}",
            &[("h", h, U::Length), ("c,top", ct, U::Length)],
            geo.d_top,
            U::Length,
        );
        r.given(
            "",
            "Longitudinal bar diameter",
            "db",
            params.bar_diameter,
            U::Length,
        );
        r.given(
            "",
            "Stirrup diameter",
            "ds",
            params.stirrup_diameter,
            U::Length,
        );
        inset(&mut r, "e,side", "c,side", cs, params, geo.inset_side);
        inset(&mut r, "e,top", "c,top", ct, params, geo.inset_top);
        inset(&mut r, "e,bot", "c,bot", cb, params, geo.inset_bottom);
        r.value(
            aci!("22.7.6.1"),
            "Closed-stirrup centreline width",
            "x1",
            "{b} − 2·{e,side}",
            &[("b", b, U::Length), ("e,side", geo.inset_side, U::Length)],
            geo.x1,
            U::Length,
        );
        r.value(
            aci!("22.7.6.1"),
            "Closed-stirrup centreline height",
            "y1",
            "{h} − {e,top} − {e,bot}",
            &[
                ("h", h, U::Length),
                ("e,top", geo.inset_top, U::Length),
                ("e,bot", geo.inset_bottom, U::Length),
            ],
            geo.y1,
            U::Length,
        );
    }
    let be = match &geo.flange {
        Some(fl) => {
            let mut r = sheet(&mut t, "Flange (T- or L-beam)");
            r.note(|| format!("{}; the flange is at the top face (+2): in compression for +M3, in tension for −M3", fl.describe()));
            r.note(|| "b above is the web width bw; shear and torsion use the web only (flanges neglected, 9.2.4.4 / 22.7)".into());
            for n in &fl.notes {
                r.note(|| n.clone());
            }
            r.given(aci!("6.3.2.1"), "Flange (slab) thickness", "hf", fl.thickness, U::Length);
            r.given(aci!("6.3.2.1"), "Member length", "L", geo.span, U::Length);
            r.note(|| "clear span ℓn = L less the end offsets (supports modelled by end offsets)".into());
            r.given(aci!("6.3.2.1"), "Clear span", "ℓn", geo.clear_span, U::Length);
            super::check::aci_flange_width(geo, &mut r)
        }
        None => None,
    };
    {
        let mut r = sheet(&mut t, "Demands");
        r.note(|| format!("analysis forces at x = {:.3} m from joint i", at.2));
        let p = r.given(
            aci!("5.3"),
            "Axial force (tension positive)",
            "P",
            f[0],
            U::Force,
        );
        r.given(aci!("5.3"), "Shear along local 2", "V2", f[1], U::Force);
        r.given(aci!("5.3"), "Torsion", "T", f[3], U::Moment);
        r.given(aci!("5.3"), "Moment about local 3", "M3", f[5], U::Moment);
        r.value(
            aci!("5.3"),
            "Axial force, compression positive",
            "Nu",
            "−{P}",
            &[("P", p, U::Force)],
            -p,
            U::Force,
        );
        r.value(
            aci!("9.4.1"),
            "Sagging moment (bottom in tension)",
            "Mu+",
            "max({M3}, 0)",
            &[("M3", f[5], U::Moment)],
            f[5].max(0.0),
            U::Moment,
        );
        r.value(
            aci!("9.4.1"),
            "Hogging moment (top in tension)",
            "Mu−",
            "max(−{M3}, 0)",
            &[("M3", f[5], U::Moment)],
            (-f[5]).max(0.0),
            U::Moment,
        );
        r.value(
            aci!("9.4.3"),
            "Factored shear",
            "Vu",
            "|{V2}|",
            &[("V2", f[1], U::Force)],
            f[1].abs(),
            U::Force,
        );
        r.value(
            aci!("9.4.4"),
            "Factored torsion",
            "Tu",
            "|{T}|",
            &[("T", f[3], U::Moment)],
            f[3].abs(),
            U::Moment,
        );
        if f[4] != 0.0 || f[2] != 0.0 {
            r.note(|| {
                format!(
                    "minor-axis actions are not designed for beams (M2 = {:.2} kN·m, V3 = {:.2} kN)",
                    f[4] / 1e3,
                    f[2] / 1e3
                )
            });
        }
        if f[0].abs() > 0.10 * mat.fc * geo.ag {
            r.note(|| {
                "the axial force exceeds 0.10·f'c·Ag: flexure is designed ignoring it; \
                 consider designing the member as a column"
                    .into()
            });
        }
    }
    beam_sample(geo, be, params, mat, f, Some(&mut t));
    t
}

/// Records the sway magnification of one axis (6.6.4.6).
fn sway_sheet(trace: &mut CheckTrace, mag: &Magnification, input: &super::AxisInput, k: f64, mat: &ConcreteMaterial, transverse: bool) {
    let Some(t) = &mag.sway else { return };
    let st = &t.stability;
    let heading = if mag.axis == "M3" {
        "Sway magnification, bending about local 3 (M3)"
    } else {
        "Sway magnification, bending about local 2 (M2)"
    };
    let mut r = sheet(trace, heading);
    r.note(|| {
        format!(
            "storey from {:.3} m to {:.3} m with {} columns; sway in global {} ({})",
            st.levels[0], st.levels[1], st.columns, st.direction,
            if mag.axis == "M3" { "the direction of local 2" } else { "the direction of local 3" }
        )
    });
    let k_s = r.value(aci!("6.6.4.4.3"), "Effective length factor of a sway member, at least 1.0", "k", "max({k}, 1.0)", &[("k", k, U::Dimensionless)], k.max(1.0), U::Dimensionless);
    let lu = r.given(aci!("6.2.5.1"), "Unsupported length", "ℓu", t.lu, U::Length);
    let klu = r.value(aci!("6.2.5.1"), "Effective length (sway)", "kℓu", "{k}·{ℓu}", &[("k", k_s, U::Dimensionless), ("ℓu", lu, U::Length)], mag.klu, U::Length);
    let rg = r.value(aci!("6.2.5.2"), "Radius of gyration", "r", "√({Ig}/{Ag})", &[("Ig", input.ig, U::Inertia), ("Ag", input.ag, U::Area)], mag.r, U::Length);
    let klu_r = r.value(aci!("6.2.5.1 (a)"), "Slenderness ratio", "kℓu/r", "{kℓu}/{r}", &[("kℓu", klu, U::Length), ("r", rg, U::Length)], mag.klu_r, U::Dimensionless);
    if !mag.slender {
        r.check(aci!("6.2.5.1 (a)"), "Slenderness of a sway column may be neglected", "kℓu/r", klu_r, Comparison::LessOrEqual, 22.0);
        return;
    }
    r.note(|| format!("kℓu/r = {klu_r:.1} > 22: slenderness effects are considered (6.2.5.1 (a), 6.6.4.6)"));
    let pu = r.given(aci!("6.6.4.4.1"), "Total factored vertical load of the storey (all columns)", "ΣPu", st.sum_pu, U::Force);
    r.given(aci!("6.6.4.6.2"), "Critical loads of the storey's concrete columns (k ≥ 1, EI = 0.4·Ec·Ig/(1 + βds))", "ΣPc", st.sum_pc, U::Force);
    if let Some(q) = st.q {
        let vus = r.given(aci!("6.6.4.4.1"), "Storey shear under the sway cases", "Vus", st.vus, U::Force);
        let d0 = r.given(aci!("6.6.4.4.1"), "First-order storey drift under the sway cases (mean of the columns)", "Δo", st.delta_o, U::Length);
        let lc = r.given(aci!("6.6.4.4.1"), "Column length, centre to centre of the joints (mean)", "lc", st.lc, U::Length);
        r.value(aci!("6.6.4.4.1"), "Stability index", "Q", "{ΣPu}·{Δo}/({Vus}·{lc})", &[("ΣPu", pu, U::Force), ("Δo", d0, U::Length), ("Vus", vus, U::Force), ("lc", lc, U::Length)], q, U::Dimensionless);
    }
    r.note(|| st.method.to_string());
    let Some(ds) = st.delta_s else {
        r.note(|| "ΣPu ≥ 0.75·ΣPc: the storey is unstable (6.6.4.6.2 (b))".into());
        return;
    };
    let ds = r.given(aci!("6.6.4.6.2"), "Sway moment magnifier", "δs", ds, U::Dimensionless);
    for (end, sym) in [(0usize, "i"), (1, "j")] {
        let m = r.given(aci!("6.6.4.6.1"), &format!("First-order end moment at {sym}"), &format!("M{sym}"), t.m_ends[end], U::Moment);
        let ms = r.given(aci!("6.6.4.6.1"), &format!("Its sway part (sway cases) at {sym}"), &format!("Ms,{sym}"), t.ms_ends[end], U::Moment);
        r.value(
            aci!("6.6.4.6.1"),
            &format!("End moment with sway magnification at {sym}"),
            &format!("M{sym},2"),
            &format!("({{M{sym}}} − {{Ms,{sym}}}) + {{δs}}·{{Ms,{sym}}}"),
            &[(format!("M{sym}").as_str(), m, U::Moment), (format!("Ms,{sym}").as_str(), ms, U::Moment), ("δs", ds, U::Dimensionless)],
            t.magnified_ends[end],
            U::Moment,
        );
    }
    r.note(|| "second-order effects along the length (6.6.4.6.4): the non-sway procedure of 6.6.4.5 with M1, M2 from the magnified end moments and k = 1.0 (6.6.4.4.3)".into());
    let pu_c = r.given(aci!("6.6.4.5"), "Factored axial compression of the column", "Pu", mag.pu, U::Force);
    let pc = r.value(
        aci!("6.6.4.4.2"),
        "Critical buckling load (k = 1.0, EI = 0.4·Ec·Ig/(1 + βdns))",
        "Pc",
        "π²·0.4·{Ec}·{Ig}/(1 + {βdns})/{ℓu}²",
        &[("Ec", mat.ec, U::Stress), ("Ig", input.ig, U::Inertia), ("βdns", input.beta_dns, U::Dimensionless), ("ℓu", lu, U::Length)],
        mag.pc,
        U::Force,
    );
    r.given(aci!("6.6.4.6.4"), "Smaller magnified end moment", "M1", mag.m1, U::Moment);
    r.given(aci!("6.6.4.6.4"), "Larger magnified end moment", "M2", mag.m2, U::Moment);
    let cm = if transverse {
        r.given(aci!("6.6.4.5.3 (b)"), "Equivalent uniform moment factor (transverse load)", "Cm", mag.cm, U::Dimensionless)
    } else {
        r.value(aci!("6.6.4.5.3 (a)"), "Equivalent uniform moment factor", "Cm", "0.6 − 0.4·{M1/M2}", &[("M1/M2", mag.m1_m2, U::Dimensionless)], mag.cm, U::Dimensionless)
    };
    match mag.delta {
        Some(d) => {
            let d = r.value(aci!("6.6.4.5.2"), "Magnifier along the length, at least 1.0", "δ", "max({Cm}/(1 − {Pu}/(0.75·{Pc})), 1)", &[("Cm", cm, U::Dimensionless), ("Pu", pu_c, U::Force), ("Pc", pc, U::Force)], d, U::Dimensionless);
            let m2min = r.given(aci!("6.6.4.5.4"), "Minimum moment", "M2,min", mag.m2_min, U::Moment);
            let mc = r.value(aci!("6.6.4.5.1"), "Design moment of the column", "Mc", "{δ}·max({M2}, {M2,min})", &[("δ", d, U::Dimensionless), ("M2", mag.m2, U::Moment), ("M2,min", m2min, U::Moment)], mag.mc, U::Moment);
            let first = r.given(aci!("6.2.5.3"), "Largest first-order end moment", "M,1st", t.m_first, U::Moment);
            let ratio = r.value(aci!("6.2.5.3"), "Second-order moment over the first-order moment", "Mc/M,1st", "{Mc}/{M,1st}", &[("Mc", mc, U::Moment), ("M,1st", first, U::Moment)], t.second_to_first, U::Dimensionless);
            r.check(aci!("6.2.5.3"), "Second-order moment at most 1.4 times the first-order moment", "Mc/M,1st", ratio, Comparison::LessOrEqual, 1.4);
        }
        None => r.note(|| "Pu ≥ 0.75·Pc: the column is unstable (6.6.4.5.2)".into()),
    }
}

/// Records one axis of the slenderness evaluation.
fn slenderness(
    trace: &mut CheckTrace,
    mag: &Magnification,
    setup: &ColumnSetup,
    params: &ConcreteDesignParams,
    mat: &ConcreteMaterial,
    length: f64,
    transverse: bool,
) {
    let (input, k, ratio) = if mag.axis == "M3" {
        (&setup.axis3, params.k33, params.unsupported_ratio_33)
    } else {
        (&setup.axis2, params.k22, params.unsupported_ratio_22)
    };
    let heading = if mag.axis == "M3" {
        "Slenderness, bending about local 3 (M3)"
    } else {
        "Slenderness, bending about local 2 (M2)"
    };
    let mut r = sheet(trace, heading);
    let lu_l = r.given(
        aci!("6.2.5.1"),
        "Unsupported length as a fraction of the member length",
        "ℓu/L",
        ratio,
        U::Dimensionless,
    );
    let k = r.given(
        aci!("6.2.5.1"),
        "Effective length factor",
        "k",
        k,
        U::Dimensionless,
    );
    let klu = r.value(
        aci!("6.2.5.1"),
        "Effective length",
        "kℓu",
        "{k}·{ℓu/L}·{L}",
        &[
            ("k", k, U::Dimensionless),
            ("ℓu/L", lu_l, U::Dimensionless),
            ("L", length, U::Length),
        ],
        mag.klu,
        U::Length,
    );
    let ig = r.given(
        aci!("6.6.3.1.1"),
        "Gross moment of inertia",
        "Ig",
        input.ig,
        U::Inertia,
    );
    let r_g = r.value(
        aci!("6.2.5.2"),
        "Radius of gyration",
        "r",
        "√({Ig}/{Ag})",
        &[("Ig", ig, U::Inertia), ("Ag", input.ag, U::Area)],
        mag.r,
        U::Length,
    );
    r.value(
        aci!("6.2.5.1"),
        "Slenderness ratio",
        "kℓu/r",
        "{kℓu}/{r}",
        &[("kℓu", klu, U::Length), ("r", r_g, U::Length)],
        mag.klu_r,
        U::Dimensionless,
    );
    r.given(
        aci!("6.6.4.5.3"),
        "Smaller end moment (absolute)",
        "M1",
        mag.m1,
        U::Moment,
    );
    r.given(
        aci!("6.6.4.5.3"),
        "Larger end moment (absolute)",
        "M2",
        mag.m2,
        U::Moment,
    );
    if mag.m2 <= 0.0 {
        r.note(|| "no end moments: single curvature is assumed (M1/M2 = −1)".into());
        r.given(
            aci!("6.2.5.1"),
            "End-moment ratio (negative in single curvature)",
            "M1/M2",
            mag.m1_m2,
            U::Dimensionless,
        );
    } else if mag.m1_m2 <= 0.0 {
        r.value(
            aci!("6.2.5.1"),
            "End-moment ratio, single curvature (negative)",
            "M1/M2",
            "−{M1}/{M2}",
            &[("M1", mag.m1, U::Moment), ("M2", mag.m2, U::Moment)],
            mag.m1_m2,
            U::Dimensionless,
        );
    } else {
        r.value(
            aci!("6.2.5.1"),
            "End-moment ratio, double curvature (positive)",
            "M1/M2",
            "{M1}/{M2}",
            &[("M1", mag.m1, U::Moment), ("M2", mag.m2, U::Moment)],
            mag.m1_m2,
            U::Dimensionless,
        );
    }
    r.value(
        aci!("6.2.5.1 (b)"),
        "Slenderness limit of a non-sway column",
        "λlim",
        "min(34 + 12·{M1/M2}, 40)",
        &[("M1/M2", mag.m1_m2, U::Dimensionless)],
        mag.limit,
        U::Dimensionless,
    );
    if !mag.slender {
        r.note(|| {
            if mag.pu > 0.0 {
                format!(
                    "kℓu/r = {:.1} ≤ {:.1}: slenderness effects may be neglected (6.2.5.1)",
                    mag.klu_r, mag.limit
                )
            } else {
                "no axial compression: slenderness effects do not apply".into()
            }
        });
        return;
    }
    r.note(|| {
        format!(
            "kℓu/r = {:.1} > {:.1}: slenderness effects are considered by non-sway moment \
             magnification (6.6.4.5)",
            mag.klu_r, mag.limit
        )
    });
    let pu = r.given(
        aci!("6.6.4.5.2"),
        "Factored axial compression of the result",
        "Pu",
        mag.pu,
        U::Force,
    );
    let bdns = r.given(
        aci!("6.6.4.4.4"),
        "Sustained-load ratio",
        "βdns",
        input.beta_dns,
        U::Dimensionless,
    );
    let ieff = r.value(
        aci!("6.6.4.4.4 (a)"),
        "Effective inertia, EI = 0.4·Ec·Ig/(1 + βdns) = Ec·Ieff",
        "Ieff",
        "0.4·{Ig}/(1 + {βdns})",
        &[("Ig", ig, U::Inertia), ("βdns", bdns, U::Dimensionless)],
        mag.ei / mat.ec,
        U::Inertia,
    );
    let pc = r.value(
        aci!("6.6.4.4.2"),
        "Critical buckling load",
        "Pc",
        "π²·{Ec}·{Ieff}/{kℓu}²",
        &[
            ("Ec", mat.ec, U::Stress),
            ("Ieff", ieff, U::Inertia),
            ("kℓu", klu, U::Length),
        ],
        mag.pc,
        U::Force,
    );
    let m2_min = r.value(
        aci!("6.6.4.5.4"),
        "Minimum moment",
        "M2,min",
        "{Pu}·(15 mm + 0.03·{h})",
        &[("Pu", pu, U::Force), ("h", input.h, U::Length)],
        mag.m2_min,
        U::Moment,
    );
    let cm = if transverse {
        r.note(|| "transverse load between the supports: Cm = 1.0 (6.6.4.5.3 (b))".into());
        r.given(
            aci!("6.6.4.5.3 (b)"),
            "Equivalent uniform moment factor",
            "Cm",
            mag.cm,
            U::Dimensionless,
        )
    } else if mag.m2 < m2_min {
        r.note(|| {
            "M2 < M2,min: the column is designed for M2,min with Cm = 1.0 (6.6.4.5.4)".into()
        });
        r.given(
            aci!("6.6.4.5.4"),
            "Equivalent uniform moment factor",
            "Cm",
            mag.cm,
            U::Dimensionless,
        )
    } else {
        r.value(
            aci!("6.6.4.5.3 (a)"),
            "Equivalent uniform moment factor",
            "Cm",
            "0.6 − 0.4·{M1/M2}",
            &[("M1/M2", mag.m1_m2, U::Dimensionless)],
            mag.cm,
            U::Dimensionless,
        )
    };
    let pc75 = r.value(
        aci!("6.6.4.5.2"),
        "Stability limit",
        "0.75·Pc",
        "0.75·{Pc}",
        &[("Pc", pc, U::Force)],
        0.75 * pc,
        U::Force,
    );
    r.check(
        aci!("6.6.4.5.2"),
        "Column stable under the factored load",
        "Pu",
        pu,
        Comparison::Less,
        pc75,
    );
    let Some(delta) = mag.delta else {
        r.note(|| {
            "Pu ≥ 0.75·Pc: the moment magnifier is not defined; the column is unstable".into()
        });
        return;
    };
    let delta = r.value(
        aci!("6.6.4.5.2"),
        "Moment magnifier, at least 1.0",
        "δ",
        "max({Cm}/(1 − {Pu}/(0.75·{Pc})), 1.0)",
        &[
            ("Cm", cm, U::Dimensionless),
            ("Pu", pu, U::Force),
            ("Pc", pc, U::Force),
        ],
        delta,
        U::Dimensionless,
    );
    r.value(
        aci!("6.6.4.5.1"),
        "Magnified moment",
        "Mc",
        "{δ}·max({M2}, {M2,min})",
        &[
            ("δ", delta, U::Dimensionless),
            ("M2", mag.m2, U::Moment),
            ("M2,min", m2_min, U::Moment),
        ],
        mag.mc,
        U::Moment,
    );
}

/// Trace of a column demand on `section` (the bars actually designed or
/// checked). `cap` is the ratio already evaluated for this demand, if any.
#[allow(clippy::too_many_arguments)]
pub(super) fn column_trace(
    model: &Model,
    results: &AnalysisResults,
    frame: FrameId,
    setup: &ColumnSetup,
    params: &ConcreteDesignParams,
    mat: &ConcreteMaterial,
    section: &ColumnSection,
    demand: &ColumnDemand,
    cap: Option<CapacityRatio>,
    item: Option<&str>,
    bar_note: Option<String>,
) -> CheckTrace {
    let at = (demand.source, demand.side, demand.station);
    let mut t = CheckTrace::for_edition(super::EDITION, title(model, results, frame, at, item));
    materials(&mut t, mat);
    let phi_c = params.confinement.phi_compression();
    Rec::new(t.sections.last_mut()).given(
        aci!("Table 21.2.2"),
        match params.confinement {
            Confinement::Tied => "Strength reduction factor, compression-controlled (tied)",
            Confinement::Spiral => "Strength reduction factor, compression-controlled (spiral)",
        },
        "φc",
        phi_c,
        U::Dimensionless,
    );
    let ag = setup.ag;
    let (ast, rho) =
        {
            let mut r = sheet(&mut t, "Section and reinforcement");
            match setup.shape {
                ColumnShape::Rectangle { h, b } => {
                    r.note(|| {
                        "rectangular column: depth h along local 2, width b along local 3".into()
                    });
                    r.given(aci!("10.2"), "Depth", "h", h, U::Length);
                    r.given(aci!("10.2"), "Width", "b", b, U::Length);
                    r.value(
                        aci!("22.4.2.2"),
                        "Gross area",
                        "Ag",
                        "{h}·{b}",
                        &[("h", h, U::Length), ("b", b, U::Length)],
                        ag,
                        U::Area,
                    );
                }
                ColumnShape::Circle { d } => {
                    r.note(|| "circular column".into());
                    r.given(aci!("10.2"), "Diameter", "D", d, U::Length);
                    r.value(
                        aci!("22.4.2.2"),
                        "Gross area",
                        "Ag",
                        "π·{D}²/4",
                        &[("D", d, U::Length)],
                        ag,
                        U::Area,
                    );
                }
            }
            r.axis(
                aci!("20.5.1"),
                "Face to the centre of the bars",
                "c",
                params.nominal_cover.map(|c| c.side),
                params.stirrup_diameter,
                params.bar_diameter,
                params.cover_side,
            );
            let n = section.bars.len();
            r.note(|| match setup.layout {
            ColumnLayout::Rectangular { bars_along_3, bars_along_2 } => format!(
                "{n} bars: {bars_along_3} on each face across the width, {bars_along_2} on each \
                 face across the depth (corner bars shared)"
            ),
            ColumnLayout::Circular { bars } => format!("{bars} bars equally spaced on a circle"),
        });
            let nb = r.given(
                aci!("10.7.3.1"),
                "Number of longitudinal bars",
                "n",
                n as f64,
                U::Dimensionless,
            );
            let ab = match (params.column_mode, &bar_note) {
                (ColumnMode::Check, _) => r.value(
                    aci!("10.6.1.1"),
                    "Area of one bar",
                    "Ab",
                    "π·{db}²/4",
                    &[("db", params.bar_diameter, U::Length)],
                    section.bar_area,
                    U::Area,
                ),
                (ColumnMode::Design, note) => {
                    if let Some(note) = note {
                        r.note(|| note.clone());
                    }
                    r.given(
                        aci!("10.6.1.1"),
                        "Area of one bar (required)",
                        "Ab",
                        section.bar_area,
                        U::Area,
                    )
                }
            };
            let ast = r.value(
                aci!("10.6.1.1"),
                "Total longitudinal steel",
                "Ast",
                "{n}·{Ab}",
                &[("n", nb, U::Dimensionless), ("Ab", ab, U::Area)],
                section.steel_area(),
                U::Area,
            );
            let rho = r.value(
                aci!("10.6.1.1"),
                "Longitudinal steel ratio",
                "ρ",
                "{Ast}/{Ag}",
                &[("Ast", ast, U::Area), ("Ag", ag, U::Area)],
                section.steel_ratio(),
                U::Dimensionless,
            );
            if !(0.01 - 1e-12..=0.08 + 1e-12).contains(&rho) {
                r.note(|| {
                    format!(
                        "ρ = {:.2} % is outside the 1 %–8 % range of 10.6.1.1",
                        100.0 * rho
                    )
                });
            }
            (ast, rho)
        };
    let _ = rho;
    let phi_pn_max = {
        let mut r = sheet(&mut t, "Axial strength");
        let po = r.value(
            aci!("22.4.2.2"),
            "Nominal axial strength at zero eccentricity",
            "Po",
            "0.85·{f'c}·({Ag} − {Ast}) + {fy}·{Ast}",
            &[
                ("f'c", mat.fc, U::Stress),
                ("Ag", ag, U::Area),
                ("Ast", ast, U::Area),
                ("fy", mat.fy, U::Stress),
            ],
            section.po(),
            U::Force,
        );
        let factor = params.confinement.pn_max_factor();
        let pmax = r.value(
            aci!("22.4.2.1"),
            "Maximum design axial strength",
            "φPn,max",
            "{φc}·{α}·{Po}",
            &[
                ("φc", phi_c, U::Dimensionless),
                ("α", factor, U::Dimensionless),
                ("Po", po, U::Force),
            ],
            section.phi_pn_max(),
            U::Force,
        );
        r.value(
            aci!("22.4.3"),
            "Design axial tensile strength",
            "φPnt",
            "{φ}·{fy}·{Ast}",
            &[
                ("φ", PHI_TENSION, U::Dimensionless),
                ("fy", mat.fy, U::Stress),
                ("Ast", ast, U::Area),
            ],
            section.phi_pnt(),
            U::Force,
        );
        pmax
    };
    let f = demand.forces;
    {
        let mut r = sheet(&mut t, "Demands");
        r.note(|| {
            format!(
                "analysis forces at x = {:.3} m from joint i",
                demand.station
            )
        });
        let p = r.given(
            aci!("5.3"),
            "Axial force (tension positive)",
            "P",
            f[0],
            U::Force,
        );
        r.given(aci!("5.3"), "Shear along local 2", "V2", f[1], U::Force);
        r.given(aci!("5.3"), "Shear along local 3", "V3", f[2], U::Force);
        r.given(aci!("5.3"), "Torsion", "T", f[3], U::Moment);
        r.given(aci!("5.3"), "Moment about local 2", "M2", f[4], U::Moment);
        r.given(aci!("5.3"), "Moment about local 3", "M3", f[5], U::Moment);
        r.value(
            aci!("5.3"),
            "Factored axial force, compression positive",
            "Pu",
            "−{P}",
            &[("P", p, U::Force)],
            -p,
            U::Force,
        );
    }
    if params.sway && demand.slenderness.iter().any(|m| m.sway.is_some()) {
        for (k, mag) in demand.slenderness.iter().enumerate() {
            sway_sheet(&mut t, mag, if k == 0 { &setup.axis3 } else { &setup.axis2 }, if k == 0 { params.k33 } else { params.k22 }, mat, demand.transverse[k]);
        }
    } else if params.sway {
        let mut r = sheet(&mut t, "Slenderness (sway storey)");
        r.note(|| {
            "sway column: moments are taken from the analysis; slenderness effects must come \
             from a second-order (P-Delta) analysis — sway magnification (6.6.4.6) is not \
             implemented"
                .into()
        });
        for (axis, input) in [("M3", &setup.axis3), ("M2", &setup.axis2)] {
            let klu_r = input.klu / (input.ig / ag).sqrt();
            let sym = format!("kℓu/r ({axis})");
            r.value(
                aci!("6.2.5.1 (a)"),
                "Slenderness ratio",
                &sym,
                "{kℓu}/√({Ig}/{Ag})",
                &[
                    ("kℓu", input.klu, U::Length),
                    ("Ig", input.ig, U::Inertia),
                    ("Ag", ag, U::Area),
                ],
                klu_r,
                U::Dimensionless,
            );
            if klu_r > 22.0 {
                r.note(|| format!("{sym} = {klu_r:.1} exceeds 22 (6.2.5.1 (a)): second-order analysis required"));
            }
        }
    } else {
        for (k, mag) in demand.slenderness.iter().enumerate() {
            slenderness(
                &mut t,
                mag,
                setup,
                params,
                mat,
                model.frame_length(frame),
                demand.transverse[k],
            );
        }
    }
    let [pu, mu2, mu3] = demand.design;
    {
        let mut r = sheet(&mut t, "Design actions");
        r.given(
            aci!("10.4.1"),
            "Factored axial compression",
            "Pu",
            pu,
            U::Force,
        );
        // (slenderness index, design slot, force index, symbols)
        for (k, slot, end, sym, analysis) in [
            (0usize, 2usize, 5usize, "Mu3", "M3"),
            (1, 1, 4, "Mu2", "M2"),
        ] {
            let mag = demand.slenderness.get(k);
            let m = f[end];
            match mag {
                Some(mag) if mag.slender && mag.delta.is_some() => {
                    let expression = format!("±max(|{{{analysis}}}|, {{Mc}})");
                    r.value(
                        aci!("6.6.4.5.1"),
                        "Design moment, magnified (sign of the station moment)",
                        sym,
                        &expression,
                        &[(analysis, m, U::Moment), ("Mc", mag.mc, U::Moment)],
                        demand.design[slot],
                        U::Moment,
                    );
                }
                Some(mag) if mag.slender => {
                    r.note(|| {
                        format!(
                            "{analysis} is not magnified: the column is unstable about this axis"
                        )
                    });
                    r.given(
                        aci!("10.4.1"),
                        "Design moment",
                        sym,
                        demand.design[slot],
                        U::Moment,
                    );
                }
                _ => {
                    let expression = format!("{{{analysis}}}");
                    r.value(
                        aci!("10.4.1"),
                        "Design moment (not magnified)",
                        sym,
                        &expression,
                        &[(analysis, m, U::Moment)],
                        demand.design[slot],
                        U::Moment,
                    );
                }
            }
        }
    }
    {
        let cap = cap.unwrap_or_else(|| section.surface().ratio(pu, mu2, mu3));
        let mut r = sheet(&mut t, "Axial force and biaxial bending (radial method)");
        r.note(|| {
            "the factored surface φ·(Pn, Mn2, Mn3) is computed by strain compatibility \
             (22.2; εcu = 0.003, stress block 0.85·f'c over β1·c) with φ from the net tensile \
             strain (Table 21.2.2) and the cut-off φPn,max (22.4.2.1); the demand ray from \
             the origin through D = (Pu, Mu2, Mu3) leaves the surface at C, and the ratio is \
             |D|/|C|, equal for every component"
                .into()
        });
        r.given(aci!("22.4"), "Demand, axial", "Pu", pu, U::Force);
        r.given(
            aci!("22.4"),
            "Demand, moment about local 2",
            "Mu2",
            mu2,
            U::Moment,
        );
        r.given(
            aci!("22.4"),
            "Demand, moment about local 3",
            "Mu3",
            mu3,
            U::Moment,
        );
        let ratio = if let Some(p) = cap.point {
            r.note(|| {
                format!(
                    "capacity point: neutral axis with its compression side at θ = {:.2}° from \
                     local 2 towards local 3",
                    p.theta.to_degrees()
                )
            });
            r.given(
                aci!("22.2.1"),
                "Neutral-axis depth at the capacity point",
                "c",
                p.c,
                U::Length,
            );
            let pn = r.given(
                aci!("22.4"),
                "Nominal axial strength at the capacity point",
                "Pn",
                p.pn,
                U::Force,
            );
            let mn2 = r.given(
                aci!("22.4"),
                "Nominal moment about local 2 at the capacity point",
                "Mn2",
                p.mn2,
                U::Moment,
            );
            let mn3 = r.given(
                aci!("22.4"),
                "Nominal moment about local 3 at the capacity point",
                "Mn3",
                p.mn3,
                U::Moment,
            );
            let eps_t = r.given(
                aci!("21.2.2.1"),
                "Net tensile strain in the extreme tension bar",
                "εt",
                p.eps_t,
                U::Dimensionless,
            );
            let eps_ty = mat.eps_ty();
            let phi = if p.eps_t <= eps_ty {
                r.note(|| "εt ≤ εty: compression-controlled".into());
                r.given(
                    aci!("Table 21.2.2"),
                    "Strength reduction factor (compression-controlled)",
                    "φ",
                    p.phi,
                    U::Dimensionless,
                )
            } else if p.eps_t >= eps_ty + 0.003 {
                r.note(|| "εt ≥ εty + 0.003: tension-controlled".into());
                r.given(
                    aci!("Table 21.2.2"),
                    "Strength reduction factor (tension-controlled)",
                    "φ",
                    p.phi,
                    U::Dimensionless,
                )
            } else {
                r.note(|| "εty < εt < εty + 0.003: transition".into());
                r.value(
                    aci!("Table 21.2.2"),
                    "Strength reduction factor (transition)",
                    "φ",
                    "{φc} + (0.90 − {φc})·({εt} − {εty})/0.003",
                    &[
                        ("φc", phi_c, U::Dimensionless),
                        ("εt", eps_t, U::Dimensionless),
                        ("εty", eps_ty, U::Dimensionless),
                    ],
                    p.phi,
                    U::Dimensionless,
                )
            };
            let fac = p.factored();
            r.value(
                aci!("22.4"),
                "Factored axial strength at the capacity point",
                "φPn",
                "{φ}·{Pn}",
                &[("φ", phi, U::Dimensionless), ("Pn", pn, U::Force)],
                fac[0],
                U::Force,
            );
            r.value(
                aci!("22.4"),
                "Factored moment about local 2",
                "φMn2",
                "{φ}·{Mn2}",
                &[("φ", phi, U::Dimensionless), ("Mn2", mn2, U::Moment)],
                fac[1],
                U::Moment,
            );
            r.value(
                aci!("22.4"),
                "Factored moment about local 3",
                "φMn3",
                "{φ}·{Mn3}",
                &[("φ", phi, U::Dimensionless), ("Mn3", mn3, U::Moment)],
                fac[2],
                U::Moment,
            );
            let c = cap.capacity;
            r.given(
                aci!("22.4"),
                "Capacity on the demand ray, axial",
                "C,P",
                c[0],
                U::Force,
            );
            r.given(
                aci!("22.4"),
                "Capacity on the demand ray, about local 2",
                "C,M2",
                c[1],
                U::Moment,
            );
            r.given(
                aci!("22.4"),
                "Capacity on the demand ray, about local 3",
                "C,M3",
                c[2],
                U::Moment,
            );
            // Express the ratio with the component that dominates the ray.
            let scale_p = mat.fc * ag;
            let scale_m = scale_p * section.size();
            let comps = [
                (
                    pu.abs() / scale_p,
                    "{Pu}/{C,P}",
                    ("Pu", pu, U::Force),
                    ("C,P", c[0], U::Force),
                ),
                (
                    mu2.abs() / scale_m,
                    "{Mu2}/{C,M2}",
                    ("Mu2", mu2, U::Moment),
                    ("C,M2", c[1], U::Moment),
                ),
                (
                    mu3.abs() / scale_m,
                    "{Mu3}/{C,M3}",
                    ("Mu3", mu3, U::Moment),
                    ("C,M3", c[2], U::Moment),
                ),
            ];
            let (_, expr, a, b) = comps
                .into_iter()
                .fold(comps[0], |best, x| if x.0 > best.0 { x } else { best });
            r.value(
                aci!("22.4"),
                "Demand/capacity ratio along the ray",
                "ratio",
                expr,
                &[a, b],
                cap.ratio,
                U::Dimensionless,
            )
        } else if cap.axial_limit {
            r.note(|| "the cut-off φPn,max governs (22.4.2.1)".into());
            r.value(
                aci!("22.4.2.1"),
                "Demand/capacity ratio at the axial cut-off",
                "ratio",
                "{Pu}/{φPn,max}",
                &[("Pu", pu, U::Force), ("φPn,max", phi_pn_max, U::Force)],
                cap.ratio,
                U::Dimensionless,
            )
        } else if pu < 0.0 && cap.ratio.is_finite() && cap.capacity[0] < 0.0 {
            r.note(|| "pure axial tension".into());
            r.value(
                aci!("22.4.3"),
                "Demand/capacity ratio in axial tension",
                "ratio",
                "−{Pu}/{φPnt}",
                &[("Pu", pu, U::Force), ("φPnt", -cap.capacity[0], U::Force)],
                cap.ratio,
                U::Dimensionless,
            )
        } else {
            r.note(|| {
                if cap.ratio == 0.0 {
                    "no demand at this point".into()
                } else {
                    "the demand ray did not meet the surface".into()
                }
            });
            r.given(
                aci!("22.4"),
                "Demand/capacity ratio",
                "ratio",
                cap.ratio,
                U::Dimensionless,
            )
        };
        r.check(
            aci!("10.5.1.1"),
            "Strength: demand within the design strength",
            "ratio",
            ratio,
            Comparison::LessOrEqual,
            1.0,
        );
    }
    column_shear(setup, mat, &f, Some(&mut t));
    t
}

/// Calculation trace of one concrete frame at output station
/// `station_index` of `source` (envelope side `side`; either side for a
/// non-envelope source), with the same steps and numbers as the design.
///
/// Beams are traced at the station as designed. Columns are traced with the
/// moments magnified for this result source; in check mode the given bars
/// are used, in design mode the bars required for this result source alone
/// (the full design over several sources may need more steel — its
/// governing trace is [`ConcreteDesign::trace`](super::ConcreteDesign::trace)).
///
/// `None` when the frame cannot be designed (see the design's status) or
/// has no results at that station.
pub fn trace_frame_at(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
    station_index: usize,
    params: &ConcreteDesignParams,
) -> Option<CheckTrace> {
    trace_frame_at_with(model, frame, results, source, side, station_index, params, None)
}

/// [`trace_frame_at`] with the design settings of every frame (for the storey
/// sums of sway magnification; `None` uses `params` for all columns).
#[allow(clippy::too_many_arguments)]
pub(crate) fn trace_frame_at_with(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
    station_index: usize,
    params: &ConcreteDesignParams,
    settings: Option<&super::params::ConcreteDesignSettings>,
) -> Option<CheckTrace> {
    let params = &params.resolved(model);
    let (shape, mat) = frame_material(model, frame, params).ok()?;
    let (max, min) = results.envelope(source)?;
    let (side, r) = if std::ptr::eq(max, min) {
        (EnvelopeSide::Max, max)
    } else if side == EnvelopeSide::Min {
        (side, min)
    } else {
        (side, max)
    };
    let fr = r.frames.get(&frame)?;
    let f = *fr.forces.get(station_index)?;
    let x = *fr.stations.get(station_index)?;
    match resolve_kind(model, frame, params.member_type) {
        ConcreteMemberKind::Beam => {
            let geo = beam_geometry_in(model, frame, &shape, params).ok()?;
            Some(beam_trace(
                model,
                results,
                frame,
                &geo,
                params,
                &mat,
                (source, side, x),
                &f,
                None,
            ))
        }
        ConcreteMemberKind::Column => {
            let setup = column_setup(&shape, params, &mat, model.frame_length(frame)).ok()?;
            let (section, note) = match params.column_mode {
                ColumnMode::Check => (setup.section.clone(), None),
                ColumnMode::Design => {
                    let design = super::check::design_frame_with(model, frame, results, &[source], params, crate::common::dispatch::Traces::Skip, settings);
                    let col = design.column?;
                    (
                        setup.section.with_bar_area(col.bar_area),
                        Some(format!(
                            "bar area from the design for {} alone: the smallest steel ratio \
                             between 1 % and 8 % that satisfies all its stations",
                            model.source_name(source)
                        )),
                    )
                }
            };
            let sway = super::check::sway_of(model, results, frame, source, side, params, settings, &mut Vec::new());
            let (demands, _) = source_demands(&setup, params, source, side, fr, sway.as_ref())?;
            let demand = demands.get(station_index)?;
            Some(column_trace(
                model, results, frame, &setup, params, &mat, &section, demand, None, None, note,
            ))
        }
    }
}

#[cfg(test)]
mod tests;
