//! Check sheet: Member stability under bending and axial compression (6.3.3, Annex B).

use super::*;

/// Table B.3 steps for one Cm factor; returns the value from the engine.
pub(super) fn cm_steps(
    s: &mut Sheet,
    name: &str,
    what: &str,
    diag: &MomentDiagram,
    span: (f64, f64),
    value: f64,
) {
    let c = "Annex B, Table B.3";
    let sym = format!("Cm{name}");
    let (mh, psi) = diag.end_ratio();
    s.note(format!(
        "{sym}: moment diagram {what} over {:.3} m to {:.3} m, larger end moment Mh = {}, ψ = {:.3}{}.",
        span.0,
        span.1,
        knm(mh),
        psi,
        match diag.m_s {
            None => ", linear (no transverse load)".to_string(),
            Some(ms) => format!(", transverse load with Ms = {} (uniform-load expressions used; they are never below the point-load ones)", knm(ms)),
        }
    ));
    let psym = format!("ψ{name}");
    s.given(c, &format!("End moment ratio for {sym}"), &psym, psi, D);
    let p_in = (psym.as_str(), psi, D);
    match diag.m_s {
        None => {
            let expr = format!("min(max(0.6 + 0.4·{{{psym}}}, 0.4), 1)");
            s.val(
                c,
                &format!("Equivalent moment factor {sym} (linear diagram)"),
                &sym,
                &expr,
                &[p_in],
                value,
                D,
            );
        }
        Some(ms) => {
            if mh != 0.0 && mh.abs() >= ms.abs() {
                let asym = format!("αs,{name}");
                let a_s = s.val(
                    c,
                    "Ratio Ms/Mh",
                    &asym,
                    "{Ms}/{Mh}",
                    &[("Ms", ms, U::Moment), ("Mh", mh, U::Moment)],
                    ms / mh,
                    D,
                );
                let body = if a_s >= 0.0 {
                    format!("0.2 + 0.8·{{{asym}}}")
                } else if psi >= 0.0 {
                    format!("0.1 − 0.8·{{{asym}}}")
                } else {
                    format!("0.1·(1 − {{{psym}}}) − 0.8·{{{asym}}}")
                };
                let expr = format!("min(max({body}, 0.4), 1)");
                s.val(
                    c,
                    &format!("Equivalent moment factor {sym} (|Mh| ≥ |Ms|)"),
                    &sym,
                    &expr,
                    &[(&asym, a_s, D), p_in],
                    value,
                    D,
                );
            } else {
                let asym = format!("αh,{name}");
                let a_h = if ms != 0.0 {
                    s.val(
                        c,
                        "Ratio Mh/Ms",
                        &asym,
                        "{Mh}/{Ms}",
                        &[("Mh", mh, U::Moment), ("Ms", ms, U::Moment)],
                        mh / ms,
                        D,
                    )
                } else {
                    s.given(c, "Ratio Mh/Ms", &asym, 0.0, D)
                };
                let body = if a_h >= 0.0 || psi >= 0.0 {
                    format!("0.95 + 0.05·{{{asym}}}")
                } else {
                    format!("0.95 + 0.05·{{{asym}}}·(1 + 2·{{{psym}}})")
                };
                let expr = format!("min(max({body}, 0.4), 1)");
                s.val(
                    c,
                    &format!("Equivalent moment factor {sym} (|Ms| > |Mh|)"),
                    &sym,
                    &expr,
                    &[(&asym, a_h, D), p_in],
                    value,
                    D,
                );
            }
        }
    }
}

pub(super) fn interaction(p: &PointInput) -> TraceSection {
    let sec = p.sec;
    let pr = p.params;
    let m = p.member;
    let fb = &m.buckling;
    let mut s = Sheet::new("Bending and axial compression (6.3.3, Annex B)");
    let class = m.point.class;
    let (wy_s, wz_s, _) = names(class);
    let (wy, wz) = p.member_w;
    let fy = ("fy", sec.fy, U::Stress);
    let gm1 = ("γM1", pr.gamma_m1, D);
    s.note(format!(
        "Class under the segment design actions (NEd = {}, My,Ed = {}, Mz,Ed = {}): {}.",
        kn(m.n_ed),
        knm(m.my_ed),
        knm(m.mz_ed),
        class.label()
    ));
    let my_rk = ("My,Rk", wy * sec.fy, U::Moment);
    let mz_rk = ("Mz,Rk", wz * sec.fy, U::Moment);
    if let Some(bc) = &m.interaction {
        s.note("Interaction factors by Annex B (Method 2).");
        let ny_ed = s.given("6.3.3", "Design compression", "NEd", bc.n_ed, U::Force);
        let my_ed = s.given(
            "6.3.3",
            "Design moment y-y (largest in the segment)",
            "My,Ed",
            bc.my_ed,
            U::Moment,
        );
        let mz_ed = s.given(
            "6.3.3",
            "Design moment z-z (largest in the segment)",
            "Mz,Ed",
            bc.mz_ed,
            U::Moment,
        );
        let area_sym = if (fb.area - sec.props.area).abs() > 1e-12 * sec.props.area {
            "Aeff"
        } else {
            "A"
        };
        let nrk = s.val(
            "6.3.3(4), Table 6.7",
            "Characteristic axial resistance",
            "NRk",
            &format!("{{{area_sym}}}·{{fy}}"),
            &[(area_sym, fb.area, U::Area), fy],
            bc.n_rk,
            U::Force,
        );
        s.val(
            "6.3.3(4), Table 6.7",
            "Characteristic moment resistance y-y",
            "My,Rk",
            &format!("{{{wy_s}}}·{{fy}}"),
            &[(wy_s, wy, U::SectionModulus), fy],
            bc.my_rk,
            U::Moment,
        );
        s.val(
            "6.3.3(4), Table 6.7",
            "Characteristic moment resistance z-z",
            "Mz,Rk",
            &format!("{{{wz_s}}}·{{fy}}"),
            &[(wz_s, wz, U::SectionModulus), fy],
            bc.mz_rk,
            U::Moment,
        );
        s.note("ΔMy,Ed = ΔMz,Ed = 0: the shapes covered are doubly symmetric (no shift of the effective centroid).");
        // Table choice.
        let open = matches!(sec.shape, SteelShape::I { .. } | SteelShape::Channel { .. });
        if bc.table == "B.2" {
            s.note("Open I/H or channel section free to twist and susceptible to lateral-torsional buckling: Table B.2 applies (kzy for torsional deformations, χLT in (6.61) and (6.62)).");
        } else if !open {
            s.note("Hollow or solid section, torsionally stiff: not susceptible to torsional deformations, so Table B.1 applies with χLT = 1.");
        } else {
            s.note("The section cannot deform laterally-torsionally here (restrained or bent about its weaker axis): Table B.1 applies with χLT = 1.");
        }
        if fb.chi_t.is_some_and(|ct| ct < fb.chi_z) {
            s.note("Torsional buckling governs over z-z flexural buckling, so its χ replaces χz in (6.62) (conservative).");
        }
        let chi_y = s.given(
            "6.3.1",
            "Flexural buckling reduction y-y",
            "χy",
            bc.chi_y,
            D,
        );
        let chi_z = s.given("6.3.1", "Buckling reduction for (6.62)", "χz", bc.chi_z, D);
        let chi_lt = s.given("6.3.2", "LTB reduction used in 6.3.3", "χLT", bc.chi_lt, D);
        let ly = s.given("6.3.1.2", "Slenderness y-y", "λ̄y", fb.lambda_y, D);
        let lz = s.given("6.3.1.2", "Slenderness z-z", "λ̄z", fb.lambda_z, D);
        // Cm factors.
        let length = p.length;
        let x = m.point.station;
        let span_y = span_containing(x, length, pr.unbraced_length_ratio_major * length);
        let span_z = span_containing(x, length, pr.unbraced_length_ratio_minor * length);
        let col = |k: usize| p.fr.forces.iter().map(|f| f[k]).collect::<Vec<f64>>();
        let (m2, m3) = (col(4), col(5));
        if let Some([cy, cz, clt]) = pr.cm {
            s.note("Cm factors: specified in the design parameters (an envelope design takes the largest factors of the design combinations).");
            s.given(
                "Annex B",
                "Equivalent uniform moment factor (specified)",
                "Cmy",
                cy,
                D,
            );
            s.given(
                "Annex B",
                "Equivalent uniform moment factor (specified)",
                "Cmz",
                cz,
                D,
            );
            s.given(
                "Annex B",
                "Equivalent uniform moment factor (specified)",
                "CmLT",
                clt,
                D,
            );
        } else {
            cm_steps(
                &mut s,
                "y",
                "of My (y-y buckling span)",
                &MomentDiagram::of(&p.fr.stations, &m3, span_y.0, span_y.1),
                span_y,
                bc.cmy,
            );
            cm_steps(
                &mut s,
                "z",
                "of Mz (z-z buckling span)",
                &MomentDiagram::of(&p.fr.stations, &m2, span_z.0, span_z.1),
                span_z,
                bc.cmz,
            );
            cm_steps(
                &mut s,
                "LT",
                "of My (LT restraint segment)",
                &MomentDiagram::of(&p.fr.stations, &m3, m.segment.0, m.segment.1),
                m.segment,
                bc.cmlt,
            );
        }
        let (cmy, cmz, cmlt) = (("Cmy", bc.cmy, D), ("Cmz", bc.cmz, D), ("CmLT", bc.cmlt, D));
        let n_in = ("NEd", ny_ed, U::Force);
        let ny = s.val(
            "Annex B",
            "Axial ratio for y-y buckling",
            "ny",
            "{NEd}/({χy}·{NRk}/{γM1})",
            &[n_in, ("χy", chi_y, D), ("NRk", nrk, U::Force), gm1],
            bc.n_ed / (bc.chi_y * bc.n_rk / pr.gamma_m1),
            D,
        );
        let nz = s.val(
            "Annex B",
            "Axial ratio for z-z buckling",
            "nz",
            "{NEd}/({χz}·{NRk}/{γM1})",
            &[n_in, ("χz", chi_z, D), ("NRk", nrk, U::Force), gm1],
            bc.n_ed / (bc.chi_z * bc.n_rk / pr.gamma_m1),
            D,
        );
        let (ny_in, nz_in, ly_in, lz_in) =
            (("ny", ny, D), ("nz", nz, D), ("λ̄y", ly, D), ("λ̄z", lz, D));
        let hollow = matches!(sec.shape, SteelShape::Tube { .. } | SteelShape::Pipe { .. });
        let tb1 = "Annex B, Table B.1";
        if class.is_plastic() {
            s.note("Class 1 or 2: plastic expressions of Table B.1.");
            s.val(
                tb1,
                "Interaction factor kyy",
                "kyy",
                "{Cmy}·min(1 + ({λ̄y} − 0.2)·{ny}, 1 + 0.8·{ny})",
                &[cmy, ly_in, ny_in],
                bc.kyy,
                D,
            );
            if hollow {
                s.note("Hollow section: the RHS form of kzz is used.");
                s.val(
                    tb1,
                    "Interaction factor kzz",
                    "kzz",
                    "{Cmz}·min(1 + ({λ̄z} − 0.2)·{nz}, 1 + 0.8·{nz})",
                    &[cmz, lz_in, nz_in],
                    bc.kzz,
                    D,
                );
            } else {
                s.val(
                    tb1,
                    "Interaction factor kzz",
                    "kzz",
                    "{Cmz}·min(1 + (2·{λ̄z} − 0.6)·{nz}, 1 + 1.4·{nz})",
                    &[cmz, lz_in, nz_in],
                    bc.kzz,
                    D,
                );
            }
            s.val(
                tb1,
                "Interaction factor kyz",
                "kyz",
                "0.6·{kzz}",
                &[("kzz", bc.kzz, D)],
                bc.kyz,
                D,
            );
        } else {
            s.note("Class 3 or 4: elastic expressions of Table B.1.");
            s.val(
                tb1,
                "Interaction factor kyy",
                "kyy",
                "{Cmy}·min(1 + 0.6·{λ̄y}·{ny}, 1 + 0.6·{ny})",
                &[cmy, ly_in, ny_in],
                bc.kyy,
                D,
            );
            s.val(
                tb1,
                "Interaction factor kzz",
                "kzz",
                "{Cmz}·min(1 + 0.6·{λ̄z}·{nz}, 1 + 0.6·{nz})",
                &[cmz, lz_in, nz_in],
                bc.kzz,
                D,
            );
            s.val(
                tb1,
                "Interaction factor kyz",
                "kyz",
                "{kzz}",
                &[("kzz", bc.kzz, D)],
                bc.kyz,
                D,
            );
        }
        if bc.table == "B.2" {
            let tb2 = "Annex B, Table B.2";
            let ins = [lz_in, nz_in, cmlt];
            if class.is_plastic() {
                if lz < 0.4 {
                    s.note("λ̄z < 0.4: kzy is the smaller of 0.6 + λ̄z and the general expression.");
                    s.val(
                        tb2,
                        "Interaction factor kzy",
                        "kzy",
                        "min(0.6 + {λ̄z}, 1 − 0.1·{λ̄z}·{nz}/({CmLT} − 0.25))",
                        &ins,
                        bc.kzy,
                        D,
                    );
                } else {
                    s.val(
                        tb2,
                        "Interaction factor kzy",
                        "kzy",
                        "max(1 − 0.1·{λ̄z}·{nz}/({CmLT} − 0.25), 1 − 0.1·{nz}/({CmLT} − 0.25))",
                        &ins,
                        bc.kzy,
                        D,
                    );
                }
            } else {
                s.val(
                    tb2,
                    "Interaction factor kzy",
                    "kzy",
                    "max(1 − 0.05·{λ̄z}·{nz}/({CmLT} − 0.25), 1 − 0.05·{nz}/({CmLT} − 0.25))",
                    &ins,
                    bc.kzy,
                    D,
                );
            }
        } else if class.is_plastic() {
            s.val(
                tb1,
                "Interaction factor kzy",
                "kzy",
                "0.6·{kyy}",
                &[("kyy", bc.kyy, D)],
                bc.kzy,
                D,
            );
        } else {
            s.val(
                tb1,
                "Interaction factor kzy",
                "kzy",
                "0.8·{kyy}",
                &[("kyy", bc.kyy, D)],
                bc.kzy,
                D,
            );
        }
        let common = |k1: (&'static str, f64), k2: (&'static str, f64), n: (&'static str, f64)| {
            vec![
                (n.0, n.1, D),
                (k1.0, k1.1, D),
                (k2.0, k2.1, D),
                ("My,Ed", my_ed, U::Moment),
                ("Mz,Ed", mz_ed, U::Moment),
                ("χLT", chi_lt, D),
                my_rk,
                mz_rk,
                gm1,
            ]
        };
        s.val(
            "6.3.3(4)",
            "Interaction, y-y buckling (6.61)",
            "(6.61)",
            "{ny} + {kyy}·{My,Ed}/({χLT}·{My,Rk}/{γM1}) + {kyz}·{Mz,Ed}/({Mz,Rk}/{γM1})",
            &common(("kyy", bc.kyy), ("kyz", bc.kyz), ("ny", ny)),
            bc.eq_6_61,
            D,
        );
        s.check(
            "6.3.3(4)",
            "Member interaction (6.61)",
            "(6.61)",
            bc.eq_6_61,
        );
        s.val(
            "6.3.3(4)",
            "Interaction, z-z buckling (6.62)",
            "(6.62)",
            "{nz} + {kzy}·{My,Ed}/({χLT}·{My,Rk}/{γM1}) + {kzz}·{Mz,Ed}/({Mz,Rk}/{γM1})",
            &common(("kzy", bc.kzy), ("kzz", bc.kzz), ("nz", nz)),
            bc.eq_6_62,
            D,
        );
        s.check(
            "6.3.3(4)",
            "Member interaction (6.62)",
            "(6.62)",
            bc.eq_6_62,
        );
    } else if m.mz_ed > 0.0 {
        s.note("No compression in the segment: lateral-torsional buckling about y-y is added linearly to the z-z bending ratio.");
        let mz = s.given(
            "6.3.2",
            "Largest moment z-z in the segment",
            "Mz,Ed",
            m.mz_ed,
            U::Moment,
        );
        s.val(
            "6.3.3",
            "Characteristic moment resistance z-z",
            "Mz,Rk",
            &format!("{{{wz_s}}}·{{fy}}"),
            &[(wz_s, wz, U::SectionModulus), fy],
            mz_rk.1,
            U::Moment,
        );
        s.val(
            "6.3.2",
            "Bending ratio with LTB",
            "Σ",
            "{My,Ed/Mb,Rd} + {Mz,Ed}/({Mz,Rk}/{γM1})",
            &[
                ("My,Ed/Mb,Rd", m.ratio_ltb, D),
                ("Mz,Ed", mz, U::Moment),
                mz_rk,
                gm1,
            ],
            m.ratio_bending,
            D,
        );
        s.check(
            "6.3.2",
            "Biaxial bending with LTB (linear sum)",
            "Σ",
            m.ratio_bending,
        );
    } else {
        s.note("No compression and no z-z moment in the segment: 6.3.3 is not required; the LTB verification covers the member.");
    }
    let mut inputs = vec![
        ("NEd/Nb,Rd", m.ratio_buckling, D),
        ("My,Ed/Mb,Rd", m.ratio_ltb, D),
    ];
    let mut expr = String::from("max({NEd/Nb,Rd}, {My,Ed/Mb,Rd}");
    if let Some(bc) = &m.interaction {
        inputs.extend([("(6.61)", bc.eq_6_61, D), ("(6.62)", bc.eq_6_62, D)]);
        expr.push_str(", {(6.61)}, {(6.62)}");
    } else if m.mz_ed > 0.0 {
        inputs.push(("Σ", m.ratio_bending, D));
        expr.push_str(", {Σ}");
    }
    expr.push(')');
    s.val(
        "6.3",
        &format!(
            "Member stability utilisation (governing: {})",
            m.point.check
        ),
        "u6.3",
        &expr,
        &inputs,
        m.ratio,
        D,
    );
    s.check(
        "6.3",
        &format!("Member stability verification ({})", m.point.check),
        "u6.3",
        m.ratio,
    );
    s.s
}
