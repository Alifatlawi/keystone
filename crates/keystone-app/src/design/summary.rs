//! Summary calculation records built from the structured check results, for
//! members whose engine did not return a detailed trace. They use the same
//! trace types, so the check sheet renders both alike.

use keystone_core::Model;
use keystone_design::concrete::aci318::{ConcreteDesign, ConcreteMemberKind};
use keystone_design::concrete::en1992::Ec2Design;
use keystone_design::steel::en1993::Ec3MemberCheck;
use keystone_design::common::trace::{CheckTrace, Comparison, TraceUnit};
use keystone_design::{DesignMethod, EnvelopeSide, MemberCheck};

use TraceUnit::*;

fn side(s: EnvelopeSide) -> &'static str {
    match s {
        EnvelopeSide::Max => "max",
        EnvelopeSide::Min => "min",
    }
}

/// Required strength name for AISC LRFD / ASD.
fn available(method: DesignMethod) -> (&'static str, &'static str) {
    match method {
        DesignMethod::Lrfd => ("φ", "LRFD: available strength = φ·Rn"),
        DesignMethod::Asd => ("Ω", "ASD: available strength = Rn/Ω"),
    }
}

/// AISC 360 summary (of the `edition` the run used) at the governing point.
pub fn aisc(model: &Model, c: &MemberCheck, edition: keystone_design::CodeEdition) -> Option<CheckTrace> {
    let g = c.governing.as_ref()?;
    let cap = c.capacity.as_ref()?;
    let mut t = CheckTrace::for_edition(edition, format!(
        "{edition} {} - frame {} ({}), {}, x = {:.3} m",
        c.method.label(),
        c.frame_name,
        c.section_name,
        model.source_name(g.source),
        g.station
    ));
    let lrfd = c.method == DesignMethod::Lrfd;
    let (_, basis) = available(c.method);
    {
        let s = t.section("Required strengths at the governing station");
        s.note(format!("Combination {} ({} side), station x = {:.3} m; governing equation {}.", model.source_name(g.source), side(g.side), g.station, g.equation));
        s.note(basis.to_string());
        let f = g.forces;
        s.value("", "Required axial strength (tension +)", "Pr", "{P}", &[("P", f[0], Force)], f[0], Force);
        s.value("", "Required flexural strength, major axis", "Mr33", "|{M3}|", &[("M3", f[5], Moment)], f[5].abs(), Moment);
        s.value("", "Required flexural strength, minor axis", "Mr22", "|{M2}|", &[("M2", f[4], Moment)], f[4].abs(), Moment);
        s.value("", "Required shear strength along 2", "Vr2", "|{V2}|", &[("V2", f[1], Force)], f[1].abs(), Force);
        s.value("", "Required shear strength along 3", "Vr3", "|{V3}|", &[("V3", f[2], Force)], f[2].abs(), Force);
    }
    let factor = |s: &mut keystone_design::common::trace::TraceSection, clause: &str, title: &str, sym: &str, nominal: f64, phi: f64, omega: f64, avail: f64, unit: TraceUnit| {
        if lrfd {
            s.value(clause, title, sym, "{φ}·{Rn}", &[("φ", phi, Dimensionless), ("Rn", nominal, unit)], avail, unit);
        } else {
            s.value(clause, title, sym, "{Rn}/{Ω}", &[("Rn", nominal, unit), ("Ω", omega, Dimensionless)], avail, unit);
        }
    };
    {
        let s = t.section("Axial strength");
        if g.forces[0] < 0.0 {
            let p = &cap.compression;
            s.value("E2", "Slenderness about 3", "Lc33/r33", "{Lc33}/r33", &[("Lc33", p.lc33, Length)], p.slenderness_33, Dimensionless);
            s.value("E2", "Slenderness about 2", "Lc22/r22", "{Lc22}/r22", &[("Lc22", p.lc22, Length)], p.slenderness_22, Dimensionless);
            s.value("E3-4", "Elastic buckling stress", "Fe", "min(Fe33, Fe22, Fe,t)", &[], p.fe, Stress);
            // 360-22 calls the stress of chapter E Fn (360-16: Fcr).
            let spec = keystone_design::steel::aisc360::Spec::of(edition).unwrap_or_default();
            let fs = spec.ch_e("Fcr");
            s.value(&p.equation, &spec.ch_e("Critical stress"), &fs, &format!("{{{fs}}}"), &[(&fs, p.fcr, Stress)], p.fcr, Stress);
            s.value("E3-1", "Nominal compressive strength", "Pn", &format!("{{{fs}}}·{{Ae}}"), &[(&fs, p.fcr, Stress), ("Ae", p.ae, Area)], p.nominal, Force);
            factor(s, "E1", "Available compressive strength", "Pc", p.nominal, p.phi, p.omega, p.available, Force);
        } else {
            let p = &cap.tension;
            s.value("D2-1", "Tensile yielding", "Pn,y", "Fy·Ag", &[], p.pn_yield, Force);
            if p.pn_rupture.is_finite() {
                s.value("D2-2", "Tensile rupture", "Pn,r", "Fu·Ae", &[], p.pn_rupture, Force);
            }
            factor(s, p.equation, "Available tensile strength", "Pc", p.nominal, p.phi, p.omega, p.available, Force);
        }
    }
    for (title, fl) in [("Flexure about the major axis (3)", &cap.flexure_33), ("Flexure about the minor axis (2)", &cap.flexure_22)] {
        let s = t.section(title);
        s.value("", "Plastic moment", "Mp", "Fy·Z", &[], fl.mp, Moment);
        if let (Some(lp), Some(lr)) = (fl.lp, fl.lr) {
            s.value("F2-5", "Limiting unbraced length, yielding", "Lp", "{Lp}", &[("Lp", lp, Length)], lp, Length);
            s.value("F2-6", "Limiting unbraced length, inelastic LTB", "Lr", "{Lr}", &[("Lr", lr, Length)], lr, Length);
            s.value("F1-1", "Unbraced length and Cb", "Lb", "{Lb}", &[("Lb", fl.lb, Length)], fl.lb, Length);
            s.value("F1-1", "Lateral-torsional buckling modification factor", "Cb", "{Cb}", &[("Cb", fl.cb, Dimensionless)], fl.cb, Dimensionless);
        }
        s.value(fl.equation, "Nominal flexural strength", "Mn", "{Mn}", &[("Mn", fl.nominal, Moment)], fl.nominal, Moment);
        factor(s, "F1", "Available flexural strength", "Mc", fl.nominal, fl.phi, fl.omega, fl.available, Moment);
    }
    {
        let s = t.section("Shear");
        for (sym, v, sh) in [("Vc2", g.forces[1], &cap.shear_2), ("Vc3", g.forces[2], &cap.shear_3)] {
            s.value(sh.equation, "Nominal shear strength", "Vn", "0.6·Fy·{Aw}·{Cv}", &[("Aw", sh.area, Area), ("Cv", sh.cv, Dimensionless)], sh.nominal, Force);
            factor(s, "G1", "Available shear strength", sym, sh.nominal, sh.phi, sh.omega, sh.available, Force);
            let r = v.abs() / sh.available;
            s.check(sh.equation, "Shear ratio", &format!("Vr/{sym}"), r, Comparison::LessOrEqual, 1.0);
        }
    }
    {
        let i = &g.interaction;
        let s = t.section("Combined forces (H1.1)");
        s.value("H1", "Axial ratio", "Pr/Pc", "{Pr}/{Pc}", &[("Pr", g.forces[0].abs(), Force), ("Pc", if g.forces[0] < 0.0 { cap.compression.available } else { cap.tension.available }, Force)], i.axial, Dimensionless);
        s.value("H1", "Major-axis flexure ratio", "Mr33/Mc33", "{Mr33}/{Mc33}", &[("Mr33", g.forces[5].abs(), Moment), ("Mc33", cap.flexure_33.available, Moment)], i.flexure_33, Dimensionless);
        s.value("H1", "Minor-axis flexure ratio", "Mr22/Mc22", "{Mr22}/{Mc22}", &[("Mr22", g.forces[4].abs(), Moment), ("Mc22", cap.flexure_22.available, Moment)], i.flexure_22, Dimensionless);
        let expr = if i.equation == "H1-1a" { "{Pr/Pc} + 8/9·({M33} + {M22})" } else { "{Pr/Pc}/2 + {M33} + {M22}" };
        s.value(
            i.equation,
            "Interaction",
            "ratio",
            expr,
            &[("Pr/Pc", i.axial, Dimensionless), ("M33", i.flexure_33, Dimensionless), ("M22", i.flexure_22, Dimensionless)],
            i.ratio,
            Dimensionless,
        );
        s.check(i.equation, "Interaction ratio", "ratio", i.ratio, Comparison::LessOrEqual, 1.0);
        s.check(&g.equation, "Governing demand/capacity ratio", "D/C", c.ratio, Comparison::LessOrEqual, 1.0);
    }
    if !c.notes.is_empty() {
        let s = t.section("Notes");
        for n in &c.notes {
            s.note(n.clone());
        }
    }
    Some(t)
}

/// EN 1993-1-1 summary of the governing cross-section and member checks.
pub fn ec3(model: &Model, c: &Ec3MemberCheck) -> Option<CheckTrace> {
    let g = c.governing.as_ref()?;
    let mut t = CheckTrace::for_edition(keystone_design::steel::en1993::EDITION, format!(
        "EN 1993-1-1 - frame {} ({}), {}, x = {:.3} m",
        c.frame_name,
        c.section_name,
        model.source_name(g.source),
        g.station
    ));
    {
        let s = t.section("Governing point");
        s.note(format!("Combination {} ({} side), x = {:.3} m, {} ({}).", model.source_name(g.source), side(g.side), g.station, g.check, g.class.label()));
        let f = g.forces;
        s.value("", "Axial force (tension +)", "NEd", "{N}", &[("N", f[0], Force)], f[0], Force);
        s.value("", "Bending moment about y-y", "My,Ed", "{M3}", &[("M3", f[5], Moment)], f[5], Moment);
        s.value("", "Bending moment about z-z", "Mz,Ed", "{M2}", &[("M2", f[4], Moment)], f[4], Moment);
        s.value("", "Shear force along z", "Vz,Ed", "{V2}", &[("V2", f[1], Force)], f[1], Force);
    }
    if let Some(d) = &c.section {
        let r = &d.resistance;
        let k = &d.check;
        let s = t.section(format!("Cross-section resistance (6.2) at x = {:.3} m", d.point.station));
        s.note(format!("{} in {}.", k.class.label(), model.source_name(d.point.source)));
        s.value("6.2.3", "Tension resistance", "Nt,Rd", "min(Npl,Rd, Nu,Rd)", &[], r.nt_rd, Force);
        s.value("6.2.4", "Compression resistance", "Nc,Rd", "{A}·fy/γM0", &[("A", r.area_c, Area)], r.nc_rd, Force);
        s.value("6.2.5", "Bending resistance y-y", "Mc,y,Rd", "{Wy}·fy/γM0", &[("Wy", r.w_y, SectionModulus)], r.mc_y_rd, Moment);
        s.value("6.2.5", "Bending resistance z-z", "Mc,z,Rd", "{Wz}·fy/γM0", &[("Wz", r.w_z, SectionModulus)], r.mc_z_rd, Moment);
        s.value("6.2.6", "Plastic shear resistance z", "Vpl,z,Rd", "{Av}·(fy/√3)/γM0", &[("Av", r.av_2, Area)], r.vpl_2_rd, Force);
        s.value("6.2.9", "Reduced moment resistance y-y", "MN,y,Rd", "{MN}", &[("MN", k.mn_y_rd, Moment)], k.mn_y_rd, Moment);
        s.check("6.2.6", "Shear utilisation z", "Vz,Ed/Vpl,z,Rd", k.shear_2, Comparison::LessOrEqual, 1.0);
        s.check("6.2.4", "Axial utilisation", "NEd/NRd", k.axial, Comparison::LessOrEqual, 1.0);
        s.check(&k.clause, "Cross-section utilisation", "ratio", k.ratio, Comparison::LessOrEqual, 1.0);
    }
    if let Some(m) = &c.member {
        let b = &m.buckling;
        let l = &m.ltb;
        let s = t.section(format!("Member stability (6.3), segment {:.3} - {:.3} m", m.segment.0, m.segment.1));
        s.value("6.3.1.3", "Non-dimensional slenderness y-y", "λ̄y", "{λy}", &[("λy", b.lambda_y, Dimensionless)], b.lambda_y, Dimensionless);
        s.value("6.3.1.3", "Non-dimensional slenderness z-z", "λ̄z", "{λz}", &[("λz", b.lambda_z, Dimensionless)], b.lambda_z, Dimensionless);
        s.value("6.3.1.2", "Reduction factor", "χ", "min(χy, χz, χT)", &[], b.chi, Dimensionless);
        s.value("6.3.1.1", "Buckling resistance", "Nb,Rd", "{χ}·{A}·fy/γM1", &[("χ", b.chi, Dimensionless), ("A", b.area, Area)], b.nb_rd, Force);
        s.value("6.3.2", "Elastic critical moment", "Mcr", "{C1}·(...)", &[("C1", l.c1, Dimensionless)], l.mcr, Moment);
        s.value("6.3.2.2", "LTB slenderness", "λ̄LT", "{λLT}", &[("λLT", l.lambda_lt, Dimensionless)], l.lambda_lt, Dimensionless);
        s.value("6.3.2.1", "LTB resistance", "Mb,Rd", "{χLT}·{Wy}·fy/γM1", &[("χLT", l.chi_lt_mod, Dimensionless), ("Wy", l.w_y, SectionModulus)], l.mb_rd, Moment);
        s.check("6.3.1", "Flexural buckling", "NEd/Nb,Rd", m.ratio_buckling, Comparison::LessOrEqual, 1.0);
        s.check("6.3.2", "Lateral-torsional buckling", "My,Ed/Mb,Rd", m.ratio_ltb, Comparison::LessOrEqual, 1.0);
        if let Some(i) = &m.interaction {
            s.note(format!("Annex B interaction ({}): kyy = {:.3}, kyz = {:.3}, Cmy = {:.3}, CmLT = {:.3}.", i.table, i.kyy, i.kyz, i.cmy, i.cmlt));
        }
        s.check(&m.point.check, "Member utilisation", "ratio", m.ratio, Comparison::LessOrEqual, 1.0);
    }
    {
        let s = t.section("Result");
        s.check(&g.check, "Governing utilisation", "ratio", c.ratio, Comparison::LessOrEqual, 1.0);
        for n in &c.notes {
            s.note(n.clone());
        }
    }
    Some(t)
}

/// ACI 318-19 summary: required reinforcement of a beam or the capacity of a column.
pub fn concrete(model: &Model, d: &ConcreteDesign) -> Option<CheckTrace> {
    let g = d.governing.as_ref()?;
    let mut t = CheckTrace::for_edition(keystone_design::concrete::aci318::EDITION, format!("ACI 318-19 - frame {} ({}), {}, x = {:.3} m", d.frame_name, d.section_name, model.source_name(g.source), g.station));
    {
        let s = t.section("Governing point");
        s.note(format!("{} governs: combination {} ({} side), x = {:.3} m.", g.item, model.source_name(g.source), side(g.side), g.station));
        s.value("", "Factored axial force (compression +)", "Pu", "{Pu}", &[("Pu", g.design[0], Force)], g.design[0], Force);
        s.value("", "Factored moment about 3", "Mu3", "{Mu3}", &[("Mu3", g.design[2], Moment)], g.design[2], Moment);
        s.value("", "Factored moment about 2", "Mu2", "{Mu2}", &[("Mu2", g.design[1], Moment)], g.design[1], Moment);
        s.value("", "Factored shear along 2", "Vu2", "|{V2}|", &[("V2", g.forces[1], Force)], g.forces[1].abs(), Force);
    }
    match d.kind {
        Some(ConcreteMemberKind::Beam) => {
            let b = d.beam.as_ref()?;
            let s = t.section("Beam reinforcement (envelope over all stations)");
            s.value("", "Effective depth, bottom steel", "d", "{h} - cover", &[("h", b.depth, Length)], b.d_bottom, Length);
            s.value("", "Effective depth, top steel", "d'", "{h} - cover", &[("h", b.depth, Length)], b.d_top, Length);
            s.value("9.5, 9.6.1", "Required top steel (-M3)", "As,top", "{As}", &[("As", b.max_as_top, Area)], b.max_as_top, Area);
            s.value("9.5, 9.6.1", "Required bottom steel (+M3)", "As,bot", "{As}", &[("As", b.max_as_bottom, Area)], b.max_as_bottom, Area);
            s.value("9.6.3, 22.5", "Required shear reinforcement", "Av/s", "{Av/s}", &[("Av/s", b.max_av_s, AreaPerLength)], b.max_av_s, AreaPerLength);
            if b.torsion_required {
                s.value("22.7", "Required torsion reinforcement", "At/s", "{At/s}", &[("At/s", b.max_at_s, AreaPerLength)], b.max_at_s, AreaPerLength);
                s.value("22.7.6", "Required longitudinal torsion steel", "Al", "{Al}", &[("Al", b.max_al, Area)], b.max_al, Area);
            } else {
                s.note("Torsion below the threshold of 22.7.4.1: no torsion reinforcement required.");
            }
        }
        Some(ConcreteMemberKind::Column) => {
            let c = d.column.as_ref()?;
            let s = t.section("Column interaction (22.4)");
            s.note(format!("{:?} mode, {} bars, {}.", c.mode, c.bar_count, c.confinement.label()));
            s.value("", "Longitudinal steel", "Ast", "{n}·{Ab}", &[("n", c.bar_count as f64, Dimensionless), ("Ab", c.bar_area, Area)], c.as_total, Area);
            s.value("10.6.1", "Steel ratio", "ρg", "{Ast}/Ag", &[("Ast", c.as_total, Area)], c.rho, Dimensionless);
            s.value("22.4.2.1", "Maximum axial strength", "φPn,max", "{φPn,max}", &[("φPn,max", c.phi_pn_max, Force)], c.phi_pn_max, Force);
            s.value("6.2.5", "Largest slenderness", "k·lu/r", "{klu/r}", &[("klu/r", c.klu_r_max, Dimensionless)], c.klu_r_max, Dimensionless);
            if let Some(cap) = &c.capacity {
                s.value("22.4", "Capacity along the demand ray, axial", "φPn", "{φPn}", &[("φPn", cap.capacity[0], Force)], cap.capacity[0], Force);
                s.value("22.4", "Capacity along the demand ray, M3", "φMn3", "{φMn3}", &[("φMn3", cap.capacity[2], Moment)], cap.capacity[2], Moment);
            }
            s.check("22.4", "P-M2-M3 capacity ratio", "D/C", c.ratio, Comparison::LessOrEqual, 1.0);
        }
        None => {}
    }
    if !d.notes.is_empty() {
        let s = t.section("Notes");
        for n in &d.notes {
            s.note(n.clone());
        }
    }
    Some(t)
}

/// EN 1992-1-1 summary: required reinforcement or utilisation of a beam, the resistance of a column.
pub fn ec2(model: &Model, d: &Ec2Design) -> Option<CheckTrace> {
    let g = d.governing.as_ref()?;
    let mut t = CheckTrace::for_edition(keystone_design::concrete::en1992::EDITION, format!("EN 1992-1-1 - frame {} ({}), {}, x = {:.3} m", d.frame_name, d.section_name, model.source_name(g.source), g.station));
    {
        let s = t.section("Governing point");
        s.note(format!("{} governs: combination {} ({} side), x = {:.3} m.", g.item, model.source_name(g.source), side(g.side), g.station));
        s.value("", "Design axial force (compression +)", "NEd", "{NEd}", &[("NEd", g.design[0], Force)], g.design[0], Force);
        s.value("", "Design moment about y-y", "My,Ed", "{My,Ed}", &[("My,Ed", g.design[2], Moment)], g.design[2], Moment);
        s.value("", "Design moment about z-z", "Mz,Ed", "{Mz,Ed}", &[("Mz,Ed", g.design[1], Moment)], g.design[1], Moment);
    }
    if let Some(b) = &d.beam {
        let s = t.section("Beam reinforcement (envelope over all stations)");
        s.value("9.2.1.1", "Required top steel (−My)", "As,top", "{As}", &[("As", b.max_as_top, Area)], b.max_as_top, Area);
        s.value("9.2.1.1", "Required bottom steel (+My)", "As,bot", "{As}", &[("As", b.max_as_bottom, Area)], b.max_as_bottom, Area);
        s.value("6.2.3", "Required shear links", "Asw/s", "{Asw/s}", &[("Asw/s", b.max_asw_s, AreaPerLength)], b.max_asw_s, AreaPerLength);
        if let Some(r) = b.ratio {
            s.check("6.1, 6.2", "Utilisation of the provided bars", "ratio", r, Comparison::LessOrEqual, 1.0);
        }
    }
    if let Some(c) = &d.column {
        let s = t.section("Column resistance (6.1)");
        s.value("9.5.2", "Longitudinal steel", "As", "{n}·{Ab}", &[("n", c.bar_count as f64, Dimensionless), ("Ab", c.bar_area, Area)], c.as_total, Area);
        s.value("6.1", "Resistance in pure compression", "NRd,0", "{NRd,0}", &[("NRd,0", c.n_rd0, Force)], c.n_rd0, Force);
        s.check("6.1", "N-My-Mz utilisation", "ratio", c.ratio, Comparison::LessOrEqual, 1.0);
    }
    if !d.notes.is_empty() {
        let s = t.section("Notes");
        for n in &d.notes {
            s.note(n.clone());
        }
    }
    Some(t)
}
