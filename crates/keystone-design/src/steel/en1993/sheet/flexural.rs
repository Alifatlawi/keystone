//! Check sheet: Flexural buckling (6.3.1).

use super::*;

pub(super) fn flexural_curve_reason(sec: &SteelSection, process: HollowSectionProcess) -> String {
    let (cy, cz) = flexural_curves(sec, process);
    let s460 = sec.fy >= 460.0e6;
    let grade = if s460 {
        "fy ≥ 460 MPa (S460 column)"
    } else {
        "fy < 460 MPa"
    };
    let what = match sec.shape {
        SteelShape::I { d, bf, tf, .. } => format!(
            "rolled I/H section with h/b = {:.2} ({} 1.2) and tf = {:.1} mm, {grade}",
            d / bf,
            if d / bf > 1.2 { ">" } else { "≤" },
            tf * 1e3
        ),
        SteelShape::Tube { .. } | SteelShape::Pipe { .. } => match process {
            HollowSectionProcess::HotFinished => format!("hot-finished hollow section, {grade}"),
            HollowSectionProcess::ColdFormed => "cold-formed hollow section".into(),
        },
        SteelShape::Channel { .. } => "channel (U) section".into(),
        SteelShape::Bar { .. } | SteelShape::Rod { .. } => "solid section".into(),
        SteelShape::Angle { .. } | SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. } => {
            "angle or tee (not covered)".into()
        }
    };
    format!(
        "Table 6.2: {what}: curve {} about y-y and {} about z-z.",
        cy.label(),
        cz.label()
    )
}

/// Steps of the reduction factor (6.49) on one curve; returns χ.
#[allow(clippy::too_many_arguments)]
pub(super) fn chi_steps(
    s: &mut Sheet,
    c: &str,
    axis: &str,
    area_sym: &str,
    area: f64,
    fy: f64,
    ncr: f64,
    curve: BucklingCurve,
    lambda: f64,
    chi: f64,
) {
    let ncr_sym = format!("Ncr,{axis}");
    let lsym = format!("λ̄{axis}");
    if ncr.is_finite() {
        let expr = format!("√({{{area_sym}}}·{{fy}}/{{{ncr_sym}}})");
        s.val(
            "6.3.1.2(1)",
            &format!("Non-dimensional slenderness {axis} (6.50)"),
            &lsym,
            &expr,
            &[
                (area_sym, area, U::Area),
                ("fy", fy, U::Stress),
                (&ncr_sym, ncr, U::Force),
            ],
            lambda,
            D,
        );
    } else {
        s.note(format!(
            "Buckling length zero for {axis}: Ncr unbounded, λ̄{axis} = 0, χ{axis} = 1."
        ));
        s.given(
            "6.3.1.2(1)",
            &format!("Non-dimensional slenderness {axis}"),
            &lsym,
            lambda,
            D,
        );
    }
    let asym = format!("α{axis}");
    s.given(
        "6.3.1.2(2), Table 6.1",
        &format!("Imperfection factor, curve {}", curve.label()),
        &asym,
        curve.alpha(),
        D,
    );
    let chi_sym = format!("χ{axis}");
    if lambda > 0.0 {
        let phi = 0.5 * (1.0 + curve.alpha() * (lambda - 0.2) + lambda * lambda);
        let psym = format!("Φ{axis}");
        let pexpr = format!("0.5·[1 + {{{asym}}}·({{{lsym}}} − 0.2) + {{{lsym}}}²]");
        s.val(
            "6.3.1.2(1)",
            &format!("Buckling curve parameter {axis}"),
            &psym,
            &pexpr,
            &[(&asym, curve.alpha(), D), (&lsym, lambda, D)],
            phi,
            D,
        );
        let cexpr = format!("min(1/({{{psym}}} + √({{{psym}}}² − {{{lsym}}}²)), 1)");
        s.val(
            c,
            &format!("Reduction factor {axis} (6.49)"),
            &chi_sym,
            &cexpr,
            &[(&psym, phi, D), (&lsym, lambda, D)],
            chi,
            D,
        );
        if lambda <= 0.2 {
            s.note(format!(
                "λ̄{axis} ≤ 0.2: on the plateau of the curve, χ{axis} = 1."
            ));
        }
    } else {
        s.given(c, &format!("Reduction factor {axis}"), &chi_sym, chi, D);
    }
}

pub(super) fn flexural(p: &PointInput) -> TraceSection {
    let sec = p.sec;
    let pr = p.params;
    let m = p.member;
    let fb = &m.buckling;
    let pp = &sec.props;
    let e = ("E", sec.e, U::Stress);
    let mut s = Sheet::new("Flexural and torsional buckling (6.3.1)");
    s.note(format!(
        "Member stability is verified for the lateral-torsional restraint segment {:.3} m to {:.3} m, \
         with the largest compression and moments in the segment.",
        m.segment.0, m.segment.1
    ));
    let n_ed = s.given(
        "6.3.1.1",
        "Largest compression in the segment",
        "NEd",
        m.n_ed,
        U::Force,
    );
    let l = ("L", p.length, U::Length);
    s.val(
        "6.3.1.3",
        "Buckling length y-y",
        "Lcr,y",
        "{ky}·{Ly/L}·{L}",
        &[
            ("ky", pr.k33, D),
            ("Ly/L", pr.unbraced_length_ratio_major, D),
            l,
        ],
        fb.lcr_y,
        U::Length,
    );
    s.val(
        "6.3.1.3",
        "Buckling length z-z",
        "Lcr,z",
        "{kz}·{Lz/L}·{L}",
        &[
            ("kz", pr.k22, D),
            ("Lz/L", pr.unbraced_length_ratio_minor, D),
            l,
        ],
        fb.lcr_z,
        U::Length,
    );
    s.note(flexural_curve_reason(sec, pr.hollow_process));
    let area_sym = if (fb.area - pp.area).abs() > 1e-12 * pp.area {
        "Aeff"
    } else {
        "A"
    };
    if area_sym == "Aeff" {
        s.note("Class 4 in compression: the slendernesses use Aeff (6.51).");
    }
    for (axis, lcr, i_sym, i, ncr, curve, lambda, chi) in [
        (
            "y",
            fb.lcr_y,
            "Iy",
            pp.i33,
            fb.ncr_y,
            fb.curve_y,
            fb.lambda_y,
            fb.chi_y,
        ),
        (
            "z",
            fb.lcr_z,
            "Iz",
            pp.i22,
            fb.ncr_z,
            fb.curve_z,
            fb.lambda_z,
            fb.chi_z,
        ),
    ] {
        let lsym = format!("Lcr,{axis}");
        let expr = format!("π²·{{E}}·{{{i_sym}}}/{{{lsym}}}²");
        if lcr > 0.0 {
            s.val(
                "6.3.1.2",
                &format!("Elastic critical force {axis}-{axis}"),
                &format!("Ncr,{axis}"),
                &expr,
                &[e, (i_sym, i, U::Inertia), (&lsym, lcr, U::Length)],
                ncr,
                U::Force,
            );
        }
        chi_steps(
            &mut s,
            "6.3.1.2(1)",
            axis,
            area_sym,
            fb.area,
            sec.fy,
            ncr,
            curve,
            lambda,
            chi,
        );
    }
    if let (Some(ncr_t), Some(lambda_t), Some(chi_t)) = (fb.ncr_t, fb.lambda_t, fb.chi_t) {
        let lt = ("Lcr,T", fb.lcr_t, U::Length);
        s.val(
            "6.3.1.4",
            "Buckling length for torsion",
            "Lcr,T",
            "{kLT}·{L_LT}",
            &[
                ("kLT", pr.kz, D),
                (
                    "L_LT",
                    p.params.unbraced_length_ratio_ltb * p.length,
                    U::Length,
                ),
            ],
            fb.lcr_t,
            U::Length,
        );
        let base = [
            ("G", sec.g, U::Stress),
            ("It", pp.torsion, U::Inertia),
            e,
            ("Iw", sec.cw, U::Warping),
            lt,
        ];
        let (sym, title) = match sec.shape {
            SteelShape::Channel { .. } => {
                s.note("Channel: singly symmetric, so torsional and y-y flexural buckling interact (torsional-flexural buckling, 6.3.1.4).");
                let i0 = sec.xo * sec.xo + (pp.i33 + pp.i22) / pp.area;
                let i0 = s.val(
                    "6.3.1.4",
                    "Polar radius of gyration about the shear centre, squared",
                    "i0²",
                    "{y0}² + ({Iy} + {Iz})/{A}",
                    &[
                        ("y0", sec.xo, U::Length),
                        ("Iy", pp.i33, U::Inertia),
                        ("Iz", pp.i22, U::Inertia),
                        ("A", pp.area, U::Area),
                    ],
                    i0,
                    U::Area,
                );
                let nt = (sec.g * pp.torsion
                    + std::f64::consts::PI.powi(2) * sec.e * sec.cw / (fb.lcr_t * fb.lcr_t))
                    / i0;
                let mut inputs = base.to_vec();
                inputs.push(("i0²", i0, U::Area));
                let nt = if fb.lcr_t > 0.0 {
                    s.val(
                        "6.3.1.4",
                        "Elastic critical force, torsional",
                        "Ncr,T",
                        "({G}·{It} + π²·{E}·{Iw}/{Lcr,T}²)/{i0²}",
                        &inputs,
                        nt,
                        U::Force,
                    )
                } else {
                    f64::INFINITY
                };
                let beta = s.val(
                    "6.3.1.4",
                    "Shear-centre factor",
                    "βTF",
                    "1 − {y0}²/{i0²}",
                    &[("y0", sec.xo, U::Length), ("i0²", i0, U::Area)],
                    1.0 - sec.xo * sec.xo / i0,
                    D,
                );
                if nt.is_finite() && fb.ncr_y.is_finite() {
                    s.val("6.3.1.4", "Elastic critical force, torsional-flexural", "Ncr,TF", "({Ncr,y} + {Ncr,T})/(2·{βTF})·(1 − √(1 − 4·{βTF}·{Ncr,y}·{Ncr,T}/({Ncr,y} + {Ncr,T})²))", &[("Ncr,y", fb.ncr_y, U::Force), ("Ncr,T", nt, U::Force), ("βTF", beta, D)], ncr_t, U::Force);
                } else {
                    s.val(
                        "6.3.1.4",
                        "Elastic critical force, torsional-flexural",
                        "Ncr,TF",
                        "min({Ncr,y}, {Ncr,T})",
                        &[("Ncr,y", fb.ncr_y, U::Force), ("Ncr,T", nt, U::Force)],
                        ncr_t,
                        U::Force,
                    );
                }
                ("TF", "torsional-flexural")
            }
            _ => {
                s.note("Doubly symmetric I/H section: pure torsional buckling about the shear centre (6.3.1.4).");
                let mut inputs = base.to_vec();
                inputs.extend([
                    ("A", pp.area, U::Area),
                    ("Iy", pp.i33, U::Inertia),
                    ("Iz", pp.i22, U::Inertia),
                ]);
                if fb.lcr_t > 0.0 {
                    s.val(
                        "6.3.1.4",
                        "Elastic critical force, torsional",
                        "Ncr,T",
                        "({G}·{It} + π²·{E}·{Iw}/{Lcr,T}²)·{A}/({Iy} + {Iz})",
                        &inputs,
                        ncr_t,
                        U::Force,
                    );
                }
                ("T", "torsional")
            }
        };
        s.note(format!(
            "The {title} slenderness uses the z-z buckling curve (6.3.1.4(2))."
        ));
        let ncr_sym = format!("Ncr,{sym}");
        let lsym = format!("λ̄{sym}");
        if ncr_t.is_finite() {
            let expr = format!("√({{{area_sym}}}·{{fy}}/{{{ncr_sym}}})");
            s.val(
                "6.3.1.4(2)",
                &format!("Non-dimensional slenderness, {title} (6.52)"),
                &lsym,
                &expr,
                &[
                    (area_sym, fb.area, U::Area),
                    ("fy", sec.fy, U::Stress),
                    (&ncr_sym, ncr_t, U::Force),
                ],
                lambda_t,
                D,
            );
        } else {
            s.given(
                "6.3.1.4(2)",
                &format!("Non-dimensional slenderness, {title}"),
                &lsym,
                lambda_t,
                D,
            );
        }
        let curve = fb.curve_z;
        let asym = format!("α{sym}");
        s.given(
            "Table 6.1",
            &format!("Imperfection factor, curve {}", curve.label()),
            &asym,
            curve.alpha(),
            D,
        );
        if lambda_t > 0.0 {
            let phi = 0.5 * (1.0 + curve.alpha() * (lambda_t - 0.2) + lambda_t * lambda_t);
            let psym = format!("Φ{sym}");
            s.val(
                "6.3.1.2(1)",
                &format!("Buckling curve parameter, {title}"),
                &psym,
                &format!("0.5·[1 + {{{asym}}}·({{{lsym}}} − 0.2) + {{{lsym}}}²]"),
                &[(&asym, curve.alpha(), D), (&lsym, lambda_t, D)],
                phi,
                D,
            );
            s.val(
                "6.3.1.2(1)",
                &format!("Reduction factor, {title}"),
                &format!("χ{sym}"),
                &format!("min(1/({{{psym}}} + √({{{psym}}}² − {{{lsym}}}²)), 1)"),
                &[(&psym, phi, D), (&lsym, lambda_t, D)],
                chi_t,
                D,
            );
        } else {
            s.given(
                "6.3.1.2(1)",
                &format!("Reduction factor, {title}"),
                &format!("χ{sym}"),
                chi_t,
                D,
            );
        }
        let tsym = format!("χ{sym}");
        s.val(
            "6.3.1.1",
            "Governing reduction factor",
            "χ",
            &format!("min({{χy}}, {{χz}}, {{{tsym}}})"),
            &[("χy", fb.chi_y, D), ("χz", fb.chi_z, D), (&tsym, chi_t, D)],
            fb.chi,
            D,
        );
    } else {
        s.note("Closed or solid section: torsional buckling does not govern and is not checked (6.3.1.4(1)).");
        s.val(
            "6.3.1.1",
            "Governing reduction factor",
            "χ",
            "min({χy}, {χz})",
            &[("χy", fb.chi_y, D), ("χz", fb.chi_z, D)],
            fb.chi,
            D,
        );
    }
    s.note(format!("Governing mode: {}.", fb.mode));
    let expr = format!("{{χ}}·{{{area_sym}}}·{{fy}}/{{γM1}}");
    let nb = s.val(
        "6.3.1.1(3)",
        "Buckling resistance (6.47)",
        "Nb,Rd",
        &expr,
        &[
            ("χ", fb.chi, D),
            (area_sym, fb.area, U::Area),
            ("fy", sec.fy, U::Stress),
            ("γM1", pr.gamma_m1, D),
        ],
        fb.nb_rd,
        U::Force,
    );
    if m.n_ed > 0.0 {
        s.quotient(
            "6.3.1.1(1)",
            "Buckling ratio (6.46)",
            "NEd/Nb,Rd",
            ("NEd", n_ed, U::Force),
            ("Nb,Rd", nb, U::Force),
            m.ratio_buckling,
        );
        s.check(
            "6.3.1.1(1)",
            &format!("Compression buckling (6.46), {}", fb.mode),
            "NEd/Nb,Rd",
            m.ratio_buckling,
        );
    } else {
        s.note("No compression in the segment: the buckling verification (6.46) is not required.");
    }
    s.s
}
