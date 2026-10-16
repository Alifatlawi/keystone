//! Check sheet: Cross-section resistance: shear area, 6.2.3 to 6.2.10.

use super::*;

pub(super) fn shear_area(s: &mut Sheet, p: &PointInput) {
    let sec = p.sec;
    let a = ("A", sec.props.area, U::Area);
    let eta = ("η", p.params.shear_eta, D);
    let res = p.res;
    let c = "6.2.6(3)";
    match sec.shape {
        SteelShape::I { d, bf, tf, tw } => {
            let hw = ("hw", d - 2.0 * tf, U::Length);
            let (b, tf_, tw_) = (
                ("b", bf, U::Length),
                ("tf", tf, U::Length),
                ("tw", tw, U::Length),
            );
            s.note("Rolled I/H section with r = 0: shear area for Vz from 6.2.6(3)(a); for Vy the two flanges.");
            s.val(
                c,
                "Shear area for Vz",
                "Av,z",
                "max({A} − 2·{b}·{tf} + {tw}·{tf}, {η}·{hw}·{tw})",
                &[a, b, tf_, tw_, eta, hw],
                res.av_2,
                U::Area,
            );
            s.val(
                c,
                "Shear area for Vy",
                "Av,y",
                "{A} − {hw}·{tw}",
                &[a, hw, tw_],
                res.av_3,
                U::Area,
            );
        }
        SteelShape::Channel { d, bf, tf, tw } => {
            let hw = ("hw", d - 2.0 * tf, U::Length);
            let (b, tf_, tw_) = (
                ("b", bf, U::Length),
                ("tf", tf, U::Length),
                ("tw", tw, U::Length),
            );
            s.note("Rolled channel with r = 0: shear area for Vz from 6.2.6(3)(b); for Vy the two flanges.");
            s.val(
                c,
                "Shear area for Vz",
                "Av,z",
                "{A} − 2·{b}·{tf} + {tw}·{tf}",
                &[a, b, tf_, tw_],
                res.av_2,
                U::Area,
            );
            s.val(
                c,
                "Shear area for Vy",
                "Av,y",
                "{A} − {hw}·{tw}",
                &[a, hw, tw_],
                res.av_3,
                U::Area,
            );
        }
        SteelShape::Tube { d, b, tf, tw, .. } => {
            let (h_, b_) = (("h", d, U::Length), ("b", b, U::Length));
            if (tf - tw).abs() <= 1e-9 * tf.max(tw) {
                s.note("RHS of uniform thickness: 6.2.6(3)(f).");
                s.val(
                    c,
                    "Shear area for Vz",
                    "Av,z",
                    "{A}·{h}/({b} + {h})",
                    &[a, h_, b_],
                    res.av_2,
                    U::Area,
                );
                s.val(
                    c,
                    "Shear area for Vy",
                    "Av,y",
                    "{A}·{b}/({b} + {h})",
                    &[a, h_, b_],
                    res.av_3,
                    U::Area,
                );
            } else {
                let hw = ("hw", d - 2.0 * tf, U::Length);
                let tw_ = ("tw", tw, U::Length);
                s.note("RHS with unequal walls: the webs carry Vz, the rest of the section Vy.");
                s.val(
                    c,
                    "Shear area for Vz",
                    "Av,z",
                    "{η}·2·{hw}·{tw}",
                    &[eta, hw, tw_],
                    res.av_2,
                    U::Area,
                );
                s.val(
                    c,
                    "Shear area for Vy",
                    "Av,y",
                    "max({A} − 2·{hw}·{tw}, 0)",
                    &[a, hw, tw_],
                    res.av_3,
                    U::Area,
                );
            }
        }
        SteelShape::Pipe { .. } => {
            s.note("Circular hollow section: 6.2.6(3)(g).");
            s.val(
                c,
                "Shear area for Vz",
                "Av,z",
                "2·{A}/π",
                &[a],
                res.av_2,
                U::Area,
            );
            s.val(
                c,
                "Shear area for Vy",
                "Av,y",
                "2·{A}/π",
                &[a],
                res.av_3,
                U::Area,
            );
        }
        SteelShape::Angle { .. } | SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. } => {
            s.note("Angles and tees are not covered by the EN 1993-1-1 checks.");
        }
        SteelShape::Bar { .. } | SteelShape::Rod { .. } => {
            s.note("Solid section: the whole area is effective in shear (6.2.6(3)(i)).");
            s.val(
                c,
                "Shear area for Vz",
                "Av,z",
                "{A}",
                &[a],
                res.av_2,
                U::Area,
            );
            s.val(
                c,
                "Shear area for Vy",
                "Av,y",
                "{A}",
                &[a],
                res.av_3,
                U::Area,
            );
        }
    }
    // 6.2.6(6) scope: no shear buckling check needed.
    let webs: Vec<(&str, f64, f64)> = match sec.shape {
        SteelShape::I { d, tf, tw, .. } | SteelShape::Channel { d, tf, tw, .. } => {
            vec![("web", d - 2.0 * tf, tw)]
        }
        SteelShape::Tube { d, b, tf, tw, .. } => {
            vec![("webs", d - 2.0 * tf, tw), ("flanges", b - 2.0 * tw, tf)]
        }
        _ => Vec::new(),
    };
    if !webs.is_empty() {
        let eps = p.classification.epsilon;
        let lim = s.val(
            "6.2.6(6)",
            "Web slenderness below which shear buckling is not checked",
            "72ε/η",
            "72·{ε}/{η}",
            &[("ε", eps, D), eta],
            72.0 * eps / p.params.shear_eta,
            D,
        );
        for (name, h, t) in webs {
            let r = s.val(
                "6.2.6(6)",
                &format!("Slenderness of the {name}"),
                "hw/t",
                "{hw}/{t}",
                &[("hw", h, U::Length), ("t", t, U::Length)],
                h / t,
                D,
            );
            s.note(format!(
                "{name}: hw/t = {r:.2} ≤ {lim:.2}, so no shear buckling verification is needed."
            ));
        }
    }
}

pub(super) fn cross_section(p: &PointInput) -> TraceSection {
    let sec = p.sec;
    let pr = p.params;
    let res = p.res;
    let chk = p.check;
    let f = p.forces;
    let n_ed = -f[0];
    let (my, mz) = (f[5].abs(), f[4].abs());
    let (v2, v3) = (f[1].abs(), f[2].abs());
    let class = res.class;
    let plastic = class.is_plastic();
    let (wy_s, wz_s, a_s) = names(class);
    let a = sec.props.area;
    let fy = ("fy", sec.fy, U::Stress);
    let gm0 = ("γM0", pr.gamma_m0, D);
    let mut s = Sheet::new("Cross-section resistance (6.2)");
    s.note(format!(
        "{} cross-section: {}.",
        class.label(),
        match class {
            SectionClass::Class1 | SectionClass::Class2 => "plastic resistances (Wpl)",
            SectionClass::Class3 => "elastic resistances (Wel)",
            SectionClass::Class4 => "effective-section resistances (Aeff, Weff)",
        }
    ));
    // Axial.
    let npl = s.val(
        "6.2.3(2)",
        "Plastic resistance of the gross section (6.6)",
        "Npl,Rd",
        "{A}·{fy}/{γM0}",
        &[("A", a, U::Area), fy, gm0],
        res.npl_rd,
        U::Force,
    );
    if n_ed > 0.0 {
        let expr = format!("{{{a_s}}}·{{fy}}/{{γM0}}");
        let eq = if class == SectionClass::Class4 {
            "(6.11)"
        } else {
            "(6.10)"
        };
        s.val(
            "6.2.4(2)",
            &format!("Compression resistance {eq}"),
            "Nc,Rd",
            &expr,
            &[(a_s, res.area_c, U::Area), fy, gm0],
            res.nc_rd,
            U::Force,
        );
        s.quotient(
            "6.2.4(1)",
            "Compression ratio (6.9)",
            "NEd/Nc,Rd",
            ("NEd", n_ed, U::Force),
            ("Nc,Rd", res.nc_rd, U::Force),
            chk.axial,
        );
        s.check("6.2.4(1)", "Compression (6.9)", "NEd/Nc,Rd", chk.axial);
    } else if n_ed < 0.0 {
        if sec.fu > 0.0 {
            s.val(
                "6.2.3(2)",
                "Net area",
                "Anet",
                "{Anet/A}·{A}",
                &[("Anet/A", pr.net_area_ratio, D), ("A", a, U::Area)],
                pr.net_area_ratio * a,
                U::Area,
            );
            s.val(
                "6.2.3(2)",
                "Ultimate resistance of the net section (6.7)",
                "Nu,Rd",
                "0.9·{Anet}·{fu}/{γM2}",
                &[
                    ("Anet", pr.net_area_ratio * a, U::Area),
                    ("fu", sec.fu, U::Stress),
                    ("γM2", pr.gamma_m2, D),
                ],
                res.nu_rd,
                U::Force,
            );
            s.val(
                "6.2.3(2)",
                "Tension resistance",
                "Nt,Rd",
                "min({Npl,Rd}, {Nu,Rd})",
                &[("Npl,Rd", npl, U::Force), ("Nu,Rd", res.nu_rd, U::Force)],
                res.nt_rd,
                U::Force,
            );
        } else {
            s.note("No ultimate strength fu given: the net-section check (6.7) is skipped and Nt,Rd = Npl,Rd.");
            s.given(
                "6.2.3(2)",
                "Tension resistance",
                "Nt,Rd",
                res.nt_rd,
                U::Force,
            );
        }
        s.quotient(
            "6.2.3(1)",
            "Tension ratio (6.5)",
            "NEd/Nt,Rd",
            ("|NEd|", -n_ed, U::Force),
            ("Nt,Rd", res.nt_rd, U::Force),
            chk.axial,
        );
        s.check("6.2.3(1)", "Tension (6.5)", "NEd/Nt,Rd", chk.axial);
    } else {
        s.note("No axial force at this point.");
    }
    // Bending.
    let eqb = match class {
        SectionClass::Class1 | SectionClass::Class2 => "(6.13)",
        SectionClass::Class3 => "(6.14)",
        SectionClass::Class4 => "(6.15)",
    };
    let exy = format!("{{{wy_s}}}·{{fy}}/{{γM0}}");
    let exz = format!("{{{wz_s}}}·{{fy}}/{{γM0}}");
    s.val(
        "6.2.5(2)",
        &format!("Bending resistance y-y {eqb}"),
        "Mc,y,Rd",
        &exy,
        &[(wy_s, res.w_y, U::SectionModulus), fy, gm0],
        res.mc_y_rd,
        U::Moment,
    );
    s.val(
        "6.2.5(2)",
        &format!("Bending resistance z-z {eqb}"),
        "Mc,z,Rd",
        &exz,
        &[(wz_s, res.w_z, U::SectionModulus), fy, gm0],
        res.mc_z_rd,
        U::Moment,
    );
    // Shear.
    shear_area(&mut s, p);
    let ev = "{Av}·{fy}/(√(3)·{γM0})";
    s.val(
        "6.2.6(2)",
        "Plastic shear resistance for Vz (6.18)",
        "Vpl,z,Rd",
        ev,
        &[("Av", res.av_2, U::Area), fy, gm0],
        res.vpl_2_rd,
        U::Force,
    );
    s.val(
        "6.2.6(2)",
        "Plastic shear resistance for Vy (6.18)",
        "Vpl,y,Rd",
        ev,
        &[("Av", res.av_3, U::Area), fy, gm0],
        res.vpl_3_rd,
        U::Force,
    );
    s.quotient(
        "6.2.6(1)",
        "Shear ratio z (6.17)",
        "Vz,Ed/Vpl,z,Rd",
        ("Vz,Ed", v2, U::Force),
        ("Vpl,z,Rd", res.vpl_2_rd, U::Force),
        chk.shear_2,
    );
    s.check("6.2.6(1)", "Shear Vz (6.17)", "Vz,Ed/Vpl,z,Rd", chk.shear_2);
    s.quotient(
        "6.2.6(1)",
        "Shear ratio y (6.17)",
        "Vy,Ed/Vpl,y,Rd",
        ("Vy,Ed", v3, U::Force),
        ("Vpl,y,Rd", res.vpl_3_rd, U::Force),
        chk.shear_3,
    );
    s.check("6.2.6(1)", "Shear Vy (6.17)", "Vy,Ed/Vpl,y,Rd", chk.shear_3);

    // 6.2.8 bending and shear.
    let (wv_y, wv_z) = shear_area_moduli(sec, plastic, res.w_y, res.w_z);
    let fy_m0 = sec.fy / pr.gamma_m0;
    for (dir, axis, u, rho, w, wv, mc, mv, wname) in [
        (
            "z",
            "y",
            chk.shear_2,
            chk.rho_2,
            res.w_y,
            wv_y,
            res.mc_y_rd,
            chk.mv_y_rd,
            wy_s,
        ),
        (
            "y",
            "z",
            chk.shear_3,
            chk.rho_3,
            res.w_z,
            wv_z,
            res.mc_z_rd,
            chk.mv_z_rd,
            wz_s,
        ),
    ] {
        let mv_sym = format!("M{axis},V,Rd");
        if rho == 0.0 {
            s.note(format!(
                "V{dir},Ed = {:.3}·Vpl,{dir},Rd ≤ 0.5·Vpl,{dir},Rd: no reduction of the bending \
                 resistance about {axis}-{axis} for shear (6.2.8(2)), ρ{dir} = 0, {mv_sym} = Mc,{axis},Rd.",
                u
            ));
            s.val(
                "6.2.8(2)",
                &format!("Bending resistance {axis}-{axis} with shear"),
                &mv_sym,
                &format!("{{Mc,{axis},Rd}}"),
                &[(&format!("Mc,{axis},Rd"), mc, U::Moment)],
                mv,
                U::Moment,
            );
        } else {
            let rsym = format!("ρ{dir}");
            let ratio_sym = format!("V{dir},Ed/Vpl,{dir},Rd");
            s.note(format!("V{dir},Ed exceeds half of Vpl,{dir},Rd: the yield strength of the shear area is reduced to (1 − ρ)·fy (6.2.8(3))."));
            let rexpr = format!("min((2·{{{ratio_sym}}} − 1)², 1)");
            s.val(
                "6.2.8(3)",
                "Shear reduction factor",
                &rsym,
                &rexpr,
                &[(&ratio_sym, u, D)],
                rho,
                D,
            );
            let wvs = format!("Wv,{axis}");
            s.given(
                "6.2.8(5)",
                &format!("Part of {wname} provided by the shear area"),
                &wvs,
                wv,
                U::SectionModulus,
            );
            let mexpr = format!("({{{wname}}} − {{{rsym}}}·{{{wvs}}})·{{fy}}/{{γM0}}");
            s.val(
                "6.2.8(5)",
                &format!("Bending resistance {axis}-{axis} reduced for shear"),
                &mv_sym,
                &mexpr,
                &[
                    (wname, w, U::SectionModulus),
                    (&rsym, rho, D),
                    (&wvs, wv, U::SectionModulus),
                    fy,
                    gm0,
                ],
                mv,
                U::Moment,
            );
        }
    }

    // 6.2.9 / 6.2.10 axial ratio n.
    let area_n = if n_ed > 0.0 { res.area_c } else { a };
    let area_sym = if n_ed > 0.0 { a_s } else { "A" };
    let n_area = (area_n - chk.rho_2 * res.av_2 - chk.rho_3 * res.av_3).max(0.0);
    let n_rd_v = n_area * fy_m0;
    let n = if n_ed == 0.0 {
        0.0
    } else {
        n_ed.abs() / n_rd_v
    };
    if n_ed != 0.0 {
        if chk.rho_2 > 0.0 || chk.rho_3 > 0.0 {
            s.note("High shear: the axial resistance is taken on the area left after removing ρ·Av in each shear direction (6.2.10(3)).");
            let expr = format!("max({{{area_sym}}} − {{ρz}}·{{Av,z}} − {{ρy}}·{{Av,y}}, 0)");
            s.val(
                "6.2.10(3)",
                "Area for the axial resistance",
                "AN",
                &expr,
                &[
                    (area_sym, area_n, U::Area),
                    ("ρz", chk.rho_2, D),
                    ("Av,z", res.av_2, U::Area),
                    ("ρy", chk.rho_3, D),
                    ("Av,y", res.av_3, U::Area),
                ],
                n_area,
                U::Area,
            );
            s.val(
                "6.2.9",
                "Axial ratio",
                "n",
                "{NEd}/({AN}·{fy}/{γM0})",
                &[
                    ("NEd", n_ed.abs(), U::Force),
                    ("AN", n_area, U::Area),
                    fy,
                    gm0,
                ],
                n,
                D,
            );
        } else {
            let expr = format!("{{NEd}}/({{{area_sym}}}·{{fy}}/{{γM0}})");
            s.val(
                "6.2.9",
                "Axial ratio",
                "n",
                &expr,
                &[
                    ("NEd", n_ed.abs(), U::Force),
                    (area_sym, area_n, U::Area),
                    fy,
                    gm0,
                ],
                n,
                D,
            );
        }
    }

    // Bending (with axial force).
    let my_in = ("My,Ed", my, U::Moment);
    let mz_in = ("Mz,Ed", mz, U::Moment);
    let mvy = ("My,V,Rd", chk.mv_y_rd, U::Moment);
    let mvz = ("Mz,V,Rd", chk.mv_z_rd, U::Moment);
    let n_in = ("n", n, D);
    let lin = |s: &mut Sheet, c: &str, title: &str| {
        let mut expr = String::new();
        let mut inputs = vec![];
        if n_ed != 0.0 {
            expr.push_str("{n}");
            inputs.push(n_in);
        }
        for (m, mv) in [(my_in, mvy), (mz_in, mvz)] {
            if m.1 != 0.0 && mv.1 > 0.0 {
                if !expr.is_empty() {
                    expr.push_str(" + ");
                }
                expr.push_str(&format!("{{{}}}/{{{}}}", m.0, mv.0));
                inputs.push(m);
                inputs.push(mv);
            }
        }
        if expr.is_empty() {
            expr.push('0');
        }
        s.val(c, title, "Σ", &expr, &inputs, chk.bending, D);
    };
    let bending_clause;
    if !plastic {
        bending_clause = if class == SectionClass::Class3 {
            "6.2.9.2"
        } else {
            "6.2.9.3"
        };
        s.note(format!(
            "{}: elastic verification by summing the extreme-fibre stresses, \
             NEd/N(eff),Rd + My,Ed/M(eff),y,Rd + Mz,Ed/M(eff),z,Rd ≤ 1 (eN = 0 for the doubly \
             symmetric shapes covered).",
            class.label()
        ));
        if n_ed != 0.0 {
            s.val(
                bending_clause,
                "Moment resistance y-y left by the axial force",
                "MN,y,Rd",
                "{My,V,Rd}·max(1 − {n}, 0)",
                &[mvy, n_in],
                chk.mn_y_rd,
                U::Moment,
            );
            s.val(
                bending_clause,
                "Moment resistance z-z left by the axial force",
                "MN,z,Rd",
                "{Mz,V,Rd}·max(1 − {n}, 0)",
                &[mvz, n_in],
                chk.mn_z_rd,
                U::Moment,
            );
        }
        lin(&mut s, bending_clause, "Combined stress ratio (6.42 form)");
    } else if n >= 1.0 {
        bending_clause = "6.2.1(7)";
        s.note("NEd reaches the plastic axial resistance: the conservative linear sum of 6.2.1(7) is used.");
        lin(&mut s, bending_clause, "Linear interaction (6.2)");
    } else {
        bending_clause = "6.2.9.1";
        match sec.shape {
            SteelShape::I { d, bf, tf, tw } => {
                let hw = d - 2.0 * tf;
                let aa = s.val(
                    "6.2.9.1(5)",
                    "Web area ratio",
                    "a",
                    "min(({A} − 2·{b}·{tf})/{A}, 0.5)",
                    &[
                        ("A", a, U::Area),
                        ("b", bf, U::Length),
                        ("tf", tf, U::Length),
                    ],
                    ((a - 2.0 * bf * tf) / a).min(0.5),
                    D,
                );
                let n_abs = n_ed.abs();
                if n_ed != 0.0 {
                    let l1 = s.val(
                        "6.2.9.1(4)",
                        "Axial limit for y-y, quarter of Npl,Rd (6.33)",
                        "0.25·Npl,Rd",
                        "0.25·{Npl,Rd}",
                        &[("Npl,Rd", res.npl_rd, U::Force)],
                        0.25 * res.npl_rd,
                        U::Force,
                    );
                    let l2 = s.val(
                        "6.2.9.1(4)",
                        "Axial limit for y-y, half the web (6.34)",
                        "0.5·hw·tw·fy/γM0",
                        "0.5·{hw}·{tw}·{fy}/{γM0}",
                        &[("hw", hw, U::Length), ("tw", tw, U::Length), fy, gm0],
                        0.5 * hw * tw * fy_m0,
                        U::Force,
                    );
                    let l3 = s.val(
                        "6.2.9.1(4)",
                        "Axial limit for z-z, the web (6.35)",
                        "hw·tw·fy/γM0",
                        "{hw}·{tw}·{fy}/{γM0}",
                        &[("hw", hw, U::Length), ("tw", tw, U::Length), fy, gm0],
                        hw * tw * fy_m0,
                        U::Force,
                    );
                    if n_abs <= l1 && n_abs <= l2 {
                        s.note(format!("NEd = {} does not exceed {} or {}: no reduction of the y-y plastic moment.", kn(n_abs), kn(l1), kn(l2)));
                        s.val(
                            "6.2.9.1(4)",
                            "Reduced moment resistance y-y",
                            "MN,y,Rd",
                            "{My,V,Rd}",
                            &[mvy],
                            chk.mn_y_rd,
                            U::Moment,
                        );
                    } else {
                        s.note(format!(
                            "NEd = {} exceeds {}: the y-y plastic moment is reduced (6.36).",
                            kn(n_abs),
                            if n_abs > l1 {
                                format!("0.25·Npl,Rd = {}", kn(l1))
                            } else {
                                format!("0.5·hw·tw·fy/γM0 = {}", kn(l2))
                            }
                        ));
                        s.val(
                            "6.2.9.1(5)",
                            "Reduced moment resistance y-y (6.36)",
                            "MN,y,Rd",
                            "{My,V,Rd}·min((1 − {n})/(1 − 0.5·{a}), 1)",
                            &[mvy, n_in, ("a", aa, D)],
                            chk.mn_y_rd,
                            U::Moment,
                        );
                    }
                    if n_abs <= l3 || n <= aa {
                        s.note(format!(
                            "NEd = {} ≤ {} (or n ≤ a): no reduction of the z-z plastic moment.",
                            kn(n_abs),
                            kn(l3)
                        ));
                        s.val(
                            "6.2.9.1(4)",
                            "Reduced moment resistance z-z",
                            "MN,z,Rd",
                            "{Mz,V,Rd}",
                            &[mvz],
                            chk.mn_z_rd,
                            U::Moment,
                        );
                    } else {
                        s.val(
                            "6.2.9.1(5)",
                            "Reduced moment resistance z-z (6.38)",
                            "MN,z,Rd",
                            "{Mz,V,Rd}·(1 − (({n} − {a})/(1 − {a}))²)",
                            &[mvz, n_in, ("a", aa, D)],
                            chk.mn_z_rd,
                            U::Moment,
                        );
                    }
                } else {
                    s.note("No axial force: MN,Rd = MV,Rd about both axes.");
                    s.val(
                        "6.2.9.1(4)",
                        "Reduced moment resistance y-y",
                        "MN,y,Rd",
                        "{My,V,Rd}",
                        &[mvy],
                        chk.mn_y_rd,
                        U::Moment,
                    );
                    s.val(
                        "6.2.9.1(4)",
                        "Reduced moment resistance z-z",
                        "MN,z,Rd",
                        "{Mz,V,Rd}",
                        &[mvz],
                        chk.mn_z_rd,
                        U::Moment,
                    );
                }
                let al = s.given("6.2.9.1(6)", "Biaxial exponent α (I/H)", "α", 2.0, D);
                let be = s.val(
                    "6.2.9.1(6)",
                    "Biaxial exponent β (I/H)",
                    "β",
                    "max(5·{n}, 1)",
                    &[n_in],
                    (5.0 * n).max(1.0),
                    D,
                );
                biaxial_steps(&mut s, my_in, mz_in, chk, al, be, n, false);
            }
            SteelShape::Tube { d, b, tf, tw, .. } => {
                let aw = s.val(
                    "6.2.9.1(5)",
                    "Web area ratio",
                    "aw",
                    "min(({A} − 2·{b}·{tf})/{A}, 0.5)",
                    &[
                        ("A", a, U::Area),
                        ("b", b, U::Length),
                        ("tf", tf, U::Length),
                    ],
                    ((a - 2.0 * b * tf) / a).min(0.5),
                    D,
                );
                let af = s.val(
                    "6.2.9.1(5)",
                    "Flange area ratio",
                    "af",
                    "min(({A} − 2·{h}·{tw})/{A}, 0.5)",
                    &[
                        ("A", a, U::Area),
                        ("h", d, U::Length),
                        ("tw", tw, U::Length),
                    ],
                    ((a - 2.0 * d * tw) / a).min(0.5),
                    D,
                );
                s.val(
                    "6.2.9.1(5)",
                    "Reduced moment resistance y-y (6.39)",
                    "MN,y,Rd",
                    "{My,V,Rd}·min((1 − {n})/(1 − 0.5·{aw}), 1)",
                    &[mvy, n_in, ("aw", aw, D)],
                    chk.mn_y_rd,
                    U::Moment,
                );
                s.val(
                    "6.2.9.1(5)",
                    "Reduced moment resistance z-z (6.40)",
                    "MN,z,Rd",
                    "{Mz,V,Rd}·min((1 − {n})/(1 − 0.5·{af}), 1)",
                    &[mvz, n_in, ("af", af, D)],
                    chk.mn_z_rd,
                    U::Moment,
                );
                let den = 1.0 - 1.13 * n * n;
                let e = if den > 0.0 {
                    s.val(
                        "6.2.9.1(6)",
                        "Biaxial exponent α = β (RHS)",
                        "α",
                        "min(1.66/(1 − 1.13·{n}²), 6)",
                        &[n_in],
                        (1.66 / den).min(6.0),
                        D,
                    )
                } else {
                    s.given(
                        "6.2.9.1(6)",
                        "Biaxial exponent α = β (RHS, upper limit)",
                        "α",
                        6.0,
                        D,
                    )
                };
                biaxial_steps(&mut s, my_in, mz_in, chk, e, e, n, false);
            }
            SteelShape::Pipe { .. } => {
                s.note("Circular hollow section: MN,Rd = Mpl,Rd·(1 − n^1.7), the two moments combined as a vector.");
                s.val(
                    "6.2.9.1",
                    "Reduced moment resistance y-y",
                    "MN,y,Rd",
                    "{My,V,Rd}·(1 − {n}^1.7)",
                    &[mvy, n_in],
                    chk.mn_y_rd,
                    U::Moment,
                );
                s.val(
                    "6.2.9.1",
                    "Reduced moment resistance z-z",
                    "MN,z,Rd",
                    "{Mz,V,Rd}·(1 − {n}^1.7)",
                    &[mvz, n_in],
                    chk.mn_z_rd,
                    U::Moment,
                );
                biaxial_steps(&mut s, my_in, mz_in, chk, 2.0, 2.0, n, true);
            }
            SteelShape::Bar { .. } => {
                s.note("Solid rectangle: MN,Rd = Mpl,Rd·(1 − n²); the two moment ratios are added (conservative).");
                s.val(
                    "6.2.9.1",
                    "Reduced moment resistance y-y",
                    "MN,y,Rd",
                    "{My,V,Rd}·(1 − {n}²)",
                    &[mvy, n_in],
                    chk.mn_y_rd,
                    U::Moment,
                );
                s.val(
                    "6.2.9.1",
                    "Reduced moment resistance z-z",
                    "MN,z,Rd",
                    "{Mz,V,Rd}·(1 − {n}²)",
                    &[mvz, n_in],
                    chk.mn_z_rd,
                    U::Moment,
                );
                let uy = uratio(
                    &mut s,
                    "6.2.9.1",
                    "y",
                    my_in,
                    ("MN,y,Rd", chk.mn_y_rd, U::Moment),
                );
                let uz = uratio(
                    &mut s,
                    "6.2.9.1",
                    "z",
                    mz_in,
                    ("MN,z,Rd", chk.mn_z_rd, U::Moment),
                );
                s.val(
                    "6.2.9.1",
                    "Bending and axial force ratio",
                    "Σ",
                    "max({uy} + {uz}, {n})",
                    &[("uy", uy, D), ("uz", uz, D), n_in],
                    chk.bending,
                    D,
                );
            }
            SteelShape::Channel { .. }
            | SteelShape::Rod { .. }
            | SteelShape::Angle { .. }
            | SteelShape::Tee { .. }
            | SteelShape::DoubleAngle { .. } => {
                s.note("No reduced plastic moment formula for this shape: the conservative linear sum of 6.2.1(7) is used.");
                s.val(
                    "6.2.1(7)",
                    "Moment resistance y-y left by the axial force",
                    "MN,y,Rd",
                    "{My,V,Rd}·(1 − {n})",
                    &[mvy, n_in],
                    chk.mn_y_rd,
                    U::Moment,
                );
                s.val(
                    "6.2.1(7)",
                    "Moment resistance z-z left by the axial force",
                    "MN,z,Rd",
                    "{Mz,V,Rd}·(1 − {n})",
                    &[mvz, n_in],
                    chk.mn_z_rd,
                    U::Moment,
                );
                lin(&mut s, "6.2.1(7)", "Linear interaction");
            }
        }
    }
    s.check(
        bending_clause,
        "Bending with axial force and shear",
        "Σ",
        chk.bending,
    );
    s.val(
        "6.2",
        &format!("Cross-section utilisation (governing: {})", chk.clause),
        "u6.2",
        "max({axial}, {shear z}, {shear y}, {bending})",
        &[
            ("axial", chk.axial, D),
            ("shear z", chk.shear_2, D),
            ("shear y", chk.shear_3, D),
            ("bending", chk.bending, D),
        ],
        chk.ratio,
        D,
    );
    s.check(
        "6.2",
        &format!("Cross-section verification ({})", chk.clause),
        "u6.2",
        chk.ratio,
    );
    s.s
}

/// Ratio M/MN with the engine's convention (zero demand gives zero).
pub(super) fn uratio(s: &mut Sheet, c: &str, axis: &str, m: (&str, f64, U), mn: (&str, f64, U)) -> f64 {
    let sym = format!("u{axis}");
    let v = if m.1 == 0.0 {
        0.0
    } else if mn.1 > 0.0 {
        m.1 / mn.1
    } else {
        f64::INFINITY
    };
    if m.1 == 0.0 {
        s.given(
            c,
            &format!("Bending ratio {axis}-{axis} (no moment)"),
            &sym,
            0.0,
            D,
        );
    } else {
        s.quotient(c, &format!("Bending ratio {axis}-{axis}"), &sym, m, mn, v);
    }
    v
}

#[allow(clippy::too_many_arguments)]
pub(super) fn biaxial_steps(
    s: &mut Sheet,
    my_in: (&str, f64, U),
    mz_in: (&str, f64, U),
    chk: &SectionCheck,
    alpha: f64,
    beta: f64,
    n: f64,
    vector: bool,
) {
    let c = "6.2.9.1(6)";
    let uy = uratio(s, c, "y", my_in, ("MN,y,Rd", chk.mn_y_rd, U::Moment));
    let uz = uratio(s, c, "z", mz_in, ("MN,z,Rd", chk.mn_z_rd, U::Moment));
    let n_in = ("n", n, D);
    if vector {
        s.val(
            c,
            "Bending and axial force ratio (vector sum)",
            "Σ",
            "max(√({uy}² + {uz}²), {n})",
            &[("uy", uy, D), ("uz", uz, D), n_in],
            chk.bending,
            D,
        );
        return;
    }
    let lhs = s.val(
        c,
        "Biaxial criterion (6.41)",
        "(6.41)",
        "{uy}^{α} + {uz}^{β}",
        &[
            ("uy", uy, D),
            ("α", alpha, D),
            ("uz", uz, D),
            ("β", beta, D),
        ],
        uy.powf(alpha) + uz.powf(beta),
        D,
    );
    s.note("The ratio reported is the larger of the single-axis ratios, the left-hand side of (6.41) and n, so it reaches 1 exactly when (6.41) is violated.");
    s.val(
        c,
        "Bending and axial force ratio",
        "Σ",
        "max({uy}, {uz}, {(6.41)}, {n})",
        &[("uy", uy, D), ("uz", uz, D), ("(6.41)", lhs, D), n_in],
        chk.bending,
        D,
    );
}
