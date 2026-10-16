//! Check sheet: Lateral-torsional buckling (6.3.2).

use super::*;

pub(super) fn ltb_curve_reason(sec: &SteelSection, method: LtbMethod, curve: BucklingCurve) -> String {
    let table = match method {
        LtbMethod::General => "Table 6.4",
        LtbMethod::RolledSections => "Table 6.5",
    };
    match sec.shape {
        SteelShape::I { d, bf, .. } => format!(
            "{table}: rolled I/H section with h/b = {:.2} ({} 2): curve {}.",
            d / bf,
            if d / bf <= 2.0 { "≤" } else { ">" },
            curve.label()
        ),
        _ => format!("{table}: other cross-sections: curve {}.", curve.label()),
    }
}

pub(super) fn lateral_torsional(p: &PointInput) -> TraceSection {
    let sec = p.sec;
    let pr = p.params;
    let pp = &sec.props;
    let m = p.member;
    let lt = &m.ltb;
    let (a, b) = m.segment;
    let mut s = Sheet::new("Lateral-torsional buckling (6.3.2)");
    let my_ed = s.given(
        "6.3.2.1",
        "Largest moment about y-y in the segment",
        "My,Ed",
        m.my_ed,
        U::Moment,
    );
    s.val(
        "6.3.2.2",
        "Segment length between restraints",
        "L_LT",
        "{xb} − {xa}",
        &[("xb", b, U::Length), ("xa", a, U::Length)],
        lt.length,
        U::Length,
    );
    s.val(
        "6.3.2.2",
        "Effective length for LTB",
        "Lcr,LT",
        "{kLT}·{L_LT}",
        &[("kLT", pr.kz, D), ("L_LT", lt.length, U::Length)],
        lt.lcr,
        U::Length,
    );
    let m3: Vec<f64> = p.fr.forces.iter().map(|f| f[5]).collect();
    let diag = MomentDiagram::of(&p.fr.stations, &m3, a, b);
    s.given(
        "6.3.2.2",
        "Moment at the segment start",
        "M,a",
        diag.m_a,
        U::Moment,
    );
    s.given(
        "6.3.2.2",
        "Moment at the segment end",
        "M,b",
        diag.m_b,
        U::Moment,
    );
    let [q1, q2, q3] = diag.quarter;
    s.given("6.3.2.2", "|M| at the quarter point", "M¼", q1, U::Moment);
    s.given("6.3.2.2", "|M| at mid-segment", "M½", q2, U::Moment);
    s.given(
        "6.3.2.2",
        "|M| at the three-quarter point",
        "M¾",
        q3,
        U::Moment,
    );
    s.given(
        "6.3.2.2",
        "Largest |M| in the segment",
        "Mmax",
        diag.m_max,
        U::Moment,
    );
    match pr.c1 {
        Some(c1) => {
            s.note("C1 method: specified in the design parameters; kc = 1/√C1.");
            s.given(
                "6.3.2.2",
                "Equivalent uniform moment factor (specified)",
                "C1",
                c1,
                D,
            );
        }
        None => {
            let f = diag.c1_factor();
            let qp_expr = "1/√(({Mmax}² + 5·{M¼}² + 10·{M½}² + 5·{M¾}²)/(21·{Mmax}²))";
            let qp_inputs = [
                ("Mmax", diag.m_max, U::Moment),
                ("M¼", q1, U::Moment),
                ("M½", q2, U::Moment),
                ("M¾", q3, U::Moment),
            ];
            match f.method {
                C1Method::NoMoment | C1Method::Specified => {
                    s.note("C1 method: no moment in the segment, C1 = 1.");
                    s.given(
                        "6.3.2.2",
                        "Equivalent uniform moment factor (no moment)",
                        "C1",
                        lt.c1,
                        D,
                    );
                }
                C1Method::PublishedLinear => {
                    s.note(
                        "C1 method: published values for a linear moment diagram (ends free to \
                         warp and rotate laterally, k = 1), NCCI SN003b-EN-EU Table 3.1, \
                         interpolated linearly in ψ.",
                    );
                    s.given("6.3.2.2", "End moment ratio", "ψ", f.psi, D);
                    s.given(
                        "NCCI SN003b Table 3.1",
                        "Equivalent uniform moment factor (linear diagram)",
                        "C1",
                        lt.c1,
                        D,
                    );
                }
                C1Method::QuarterPoint | C1Method::QuarterPointCapped => {
                    s.note(
                        "C1 method: quarter-point expression for ends free to warp and rotate \
                         laterally (after López, Yong and Serna, 2006), limited so that it does \
                         not exceed the published linear value for the same end moments \
                         (NCCI SN003b-EN-EU Table 3.1).",
                    );
                    let qp = s.val(
                        "6.3.2.2",
                        "Quarter-point factor",
                        "C1,qp",
                        qp_expr,
                        &qp_inputs,
                        f.quarter_point,
                        D,
                    );
                    s.given("6.3.2.2", "End moment ratio", "ψ", f.psi, D);
                    let lin = s.given(
                        "NCCI SN003b Table 3.1",
                        "Published C1 of the linear diagram between the end moments",
                        "C1,lin",
                        f.published,
                        D,
                    );
                    let chord = s.given(
                        "6.3.2.2",
                        "Quarter-point factor of that linear diagram",
                        "C1,qp,lin",
                        f.chord_quarter_point,
                        D,
                    );
                    s.val(
                        "6.3.2.2",
                        "Equivalent uniform moment factor",
                        "C1",
                        "{C1,qp}·min(1, {C1,lin}/{C1,qp,lin})",
                        &[("C1,qp", qp, D), ("C1,lin", lin, D), ("C1,qp,lin", chord, D)],
                        lt.c1,
                        D,
                    );
                }
            }
        }
    }
    let (wy_s, _, _) = names(p.classes.bending_y.class);
    s.note(format!(
        "Wy follows the class in pure bending about y-y ({}).",
        p.classes.bending_y.class.label()
    ));
    let wy = s.given(
        "6.3.2.2(1)",
        "Section modulus for LTB",
        wy_s,
        lt.w_y,
        U::SectionModulus,
    );
    let fy = ("fy", sec.fy, U::Stress);
    if lt.susceptible {
        s.note(
            "Mcr for a doubly symmetric section loaded through its shear centre, with free \
             warping and lateral rotation at the restraints.",
        );
        let mcr = s.val(
            "6.3.2.2(2)",
            "Elastic critical moment",
            "Mcr",
            "{C1}·π²·{E}·{Iz}/{Lcr,LT}²·√({Iw}/{Iz} + {Lcr,LT}²·{G}·{It}/(π²·{E}·{Iz}))",
            &[
                ("C1", lt.c1, D),
                ("E", sec.e, U::Stress),
                ("Iz", pp.i22, U::Inertia),
                ("Lcr,LT", lt.lcr, U::Length),
                ("Iw", sec.cw, U::Warping),
                ("G", sec.g, U::Stress),
                ("It", pp.torsion, U::Inertia),
            ],
            lt.mcr,
            U::Moment,
        );
        let expr = format!("√({{{wy_s}}}·{{fy}}/{{Mcr}})");
        s.val(
            "6.3.2.2(1)",
            "Non-dimensional slenderness for LTB (6.56)",
            "λ̄LT",
            &expr,
            &[(wy_s, wy, U::SectionModulus), fy, ("Mcr", mcr, U::Moment)],
            lt.lambda_lt,
            D,
        );
    } else {
        let why = if !matches!(
            sec.shape,
            SteelShape::I { .. }
                | SteelShape::Channel { .. }
                | SteelShape::Tube { .. }
                | SteelShape::Bar { .. }
        ) {
            "circular sections do not buckle laterally"
        } else if pp.i33 <= pp.i22 {
            "Iy ≤ Iz: bending about the weaker (or an equal) axis does not cause LTB"
        } else {
            "the segment is continuously restrained (Lcr,LT = 0)"
        };
        s.note(format!("Not susceptible to lateral-torsional buckling: {why}; Mcr is unbounded, λ̄LT = 0, χLT = 1."));
        s.given(
            "6.3.2.2(1)",
            "Non-dimensional slenderness for LTB",
            "λ̄LT",
            lt.lambda_lt,
            D,
        );
    }
    let (curve, method) = ltb_curve(sec, pr.ltb_method);
    debug_assert_eq!((curve, method), (lt.curve, lt.method));
    s.note(ltb_curve_reason(sec, lt.method, lt.curve));
    let alpha = s.given(
        "6.3.2.2(2), Table 6.3",
        &format!("Imperfection factor, curve {}", lt.curve.label()),
        "αLT",
        lt.curve.alpha(),
        D,
    );
    let l = lt.lambda_lt;
    let l_in = ("λ̄LT", l, D);
    let l0 = pr.lambda_lt_0;
    match lt.method {
        LtbMethod::General => {
            s.note("General case 6.3.2.2 (buckling curves of Table 6.4); f = 1 and χLT,mod = χLT.");
            if l <= l0 {
                s.note(format!("λ̄LT = {l:.3} ≤ λ̄LT,0 = {l0:.3}: lateral-torsional buckling may be ignored (6.3.2.2(4)), χLT = 1."));
                s.given("6.3.2.2(4)", "LTB reduction factor", "χLT", lt.chi_lt, D);
            } else {
                let phi = 0.5 * (1.0 + alpha * (l - 0.2) + l * l);
                s.val(
                    "6.3.2.2(1)",
                    "LTB curve parameter",
                    "ΦLT",
                    "0.5·[1 + {αLT}·({λ̄LT} − 0.2) + {λ̄LT}²]",
                    &[("αLT", alpha, D), l_in],
                    phi,
                    D,
                );
                s.val(
                    "6.3.2.2(1)",
                    "LTB reduction factor (6.56)",
                    "χLT",
                    "min(1/({ΦLT} + √({ΦLT}² − {λ̄LT}²)), 1)",
                    &[("ΦLT", phi, D), l_in],
                    lt.chi_lt,
                    D,
                );
            }
            s.val(
                "6.3.2.2",
                "Reduction factor used",
                "χLT,mod",
                "{χLT}",
                &[("χLT", lt.chi_lt, D)],
                lt.chi_lt_mod,
                D,
            );
        }
        LtbMethod::RolledSections => {
            s.note("Rolled-section method 6.3.2.3 (Table 6.5 curves, plateau λ̄LT,0 and factor β).");
            let beta = ("β", pr.beta_lt, D);
            let l0_in = ("λ̄LT,0", l0, D);
            if l <= l0 {
                s.note(format!(
                    "λ̄LT = {l:.3} ≤ λ̄LT,0 = {l0:.3}: χLT = 1 (6.3.2.3(1))."
                ));
                s.given("6.3.2.3(1)", "LTB reduction factor", "χLT", lt.chi_lt, D);
            } else {
                let phi = 0.5 * (1.0 + alpha * (l - l0) + pr.beta_lt * l * l);
                s.val(
                    "6.3.2.3(1)",
                    "LTB curve parameter",
                    "ΦLT",
                    "0.5·[1 + {αLT}·({λ̄LT} − {λ̄LT,0}) + {β}·{λ̄LT}²]",
                    &[("αLT", alpha, D), l_in, l0_in, beta],
                    phi,
                    D,
                );
                s.val(
                    "6.3.2.3(1)",
                    "LTB reduction factor (6.57)",
                    "χLT",
                    "min(1/({ΦLT} + √({ΦLT}² − {β}·{λ̄LT}²)), 1, 1/{λ̄LT}²)",
                    &[("ΦLT", phi, D), beta, l_in],
                    lt.chi_lt,
                    D,
                );
            }
            // kc
            if pr.c1.is_some() || diag.m_s.is_some() {
                if pr.c1.is_none() {
                    s.note("The moment diagram is not linear: kc = 1/√C1.");
                }
                s.val(
                    "6.3.2.3(2)",
                    "Correction factor",
                    "kc",
                    "1/√({C1})",
                    &[("C1", lt.c1, D)],
                    lt.kc,
                    D,
                );
            } else {
                let (_, psi) = diag.end_ratio();
                s.note("Linear moment diagram: kc from Table 6.6.");
                s.given("Table 6.6", "End moment ratio", "ψ", psi, D);
                s.val(
                    "6.3.2.3(2), Table 6.6",
                    "Correction factor",
                    "kc",
                    "1/(1.33 − 0.33·{ψ})",
                    &[("ψ", psi, D)],
                    lt.kc,
                    D,
                );
            }
            if pr.ltb_f_modification {
                s.val(
                    "6.3.2.3(2)",
                    "Modification factor (6.58)",
                    "f",
                    "min(1 − 0.5·(1 − {kc})·[1 − 2·({λ̄LT} − 0.8)²], 1)",
                    &[("kc", lt.kc, D), l_in],
                    lt.f,
                    D,
                );
            } else {
                s.given(
                    "6.3.2.3(2)",
                    "Modification factor (not applied)",
                    "f",
                    lt.f,
                    D,
                );
            }
            if l > 0.0 {
                s.val(
                    "6.3.2.3(2)",
                    "Modified reduction factor",
                    "χLT,mod",
                    "min({χLT}/{f}, 1, 1/{λ̄LT}²)",
                    &[("χLT", lt.chi_lt, D), ("f", lt.f, D), l_in],
                    lt.chi_lt_mod,
                    D,
                );
            } else {
                s.val(
                    "6.3.2.3(2)",
                    "Modified reduction factor",
                    "χLT,mod",
                    "min({χLT}/{f}, 1)",
                    &[("χLT", lt.chi_lt, D), ("f", lt.f, D)],
                    lt.chi_lt_mod,
                    D,
                );
            }
        }
    }
    let expr = format!("{{χLT,mod}}·{{{wy_s}}}·{{fy}}/{{γM1}}");
    let mb = s.val(
        "6.3.2.1(3)",
        "Buckling resistance moment (6.55)",
        "Mb,Rd",
        &expr,
        &[
            ("χLT,mod", lt.chi_lt_mod, D),
            (wy_s, wy, U::SectionModulus),
            fy,
            ("γM1", pr.gamma_m1, D),
        ],
        lt.mb_rd,
        U::Moment,
    );
    if m.my_ed > 0.0 {
        s.quotient(
            "6.3.2.1(1)",
            "LTB ratio (6.54)",
            "My,Ed/Mb,Rd",
            ("My,Ed", my_ed, U::Moment),
            ("Mb,Rd", mb, U::Moment),
            m.ratio_ltb,
        );
        s.check(
            "6.3.2.1(1)",
            "Lateral-torsional buckling (6.54)",
            "My,Ed/Mb,Rd",
            m.ratio_ltb,
        );
    } else {
        s.note("No moment about y-y in the segment: the LTB verification (6.54) is not required.");
    }
    s.s
}
