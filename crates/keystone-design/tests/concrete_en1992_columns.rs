//! EN 1992-1-1 columns: the nominal-stiffness method (5.8.7) and torsion
//! reinforcement of columns (6.3.2) against hand calculations from the code
//! expressions (no accessible published worked example of 5.8.7 was found;
//! see docs/research/verified-facts.md).
//!
//! C30/37 (fck = 30 MPa, Ecm = 33 GPa), B500, recommended NDPs (γcE = 1.2).

use keystone_design::concrete::en1992::*;

fn close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!((actual - expected).abs() <= rel * expected.abs().max(1e-12), "{what}: got {actual}, expected {expected} (rel. tol {rel})");
}

fn c30() -> (Ec2Material, Ec2Ndp) {
    let ndp = Ec2Ndp::default();
    (Ec2Material::new(30.0e6, 33.0e9, 500.0e6, 500.0e6, &ndp), ndp)
}

/// 400 × 400 column, l0 = L = 6 m, 8 Ø20 (As = 2513.3 mm²) at 60 mm from the
/// faces in a 3 × 3 layout: six bars at ±140 mm, two at 0, is² = 6·140²/8 = 14 700 mm².
fn axis() -> (Ec2AxisInput, f64) {
    let as_total = 8.0 * std::f64::consts::PI * 0.02f64.powi(2) / 4.0;
    let input = Ec2AxisInput { axis: "M3", l0: 6.0, length: 6.0, ig: 0.4f64.powi(4) / 12.0, ac: 0.16, h: 0.4, i_s: (0.0147f64).sqrt() };
    (input, as_total)
}

#[test]
fn nominal_stiffness_braced_column() {
    // NEd = 1500 kN, end moments 60 and 30 kN·m in single curvature, φef = 2.
    // λ = 6/(0.4/√12) = 51.96; n = 1.5/(0.16·20) = 0.46875; ω = 2513.3·434.78/(0.16e6·20) = 0.34149;
    // λlim = 20·(1/1.4)·√1.68298·(1.7 − 0.5)/√0.46875 = 32.48 → slender.
    // Imperfection: θi = 0.005·2/√6 = 0.0040825, ei = θi·6/2 = 12.247 mm, NEd·ei = 18.371 kN·m:
    // M02 = 78.371, M01 = 48.371, M0e = 0.6·78.371 + 0.4·48.371 = 66.371 kN·m.
    // 5.8.7.2: k1 = √(30/20) = 1.22474, k2 = 0.46875·51.96/170 = 0.14327, Kc = k1·k2/3 = 0.058490,
    // Ecd = 33/1.2 = 27.5 GPa, Ic = 2.1333e9 mm⁴, Is = 2513.3·14 700 = 3.6946e7 mm⁴,
    // EI = 0.058490·27 500·2.1333e9 + 200 000·3.6946e7 = 3.4314e12 + 7.3892e12 = 1.08206e13 N·mm²,
    // NB = π²·EI/6000² = 2966.5 kN; β = π²/8 = 1.23370 (c0 = 8, equivalent constant moment);
    // MEd = 66.371·(1 + 1.23370/(2966.5/1500 − 1)) = 66.371·2.26216 = 150.14 kN·m.
    let (m, ndp) = c30();
    let (input, as_total) = axis();
    let s = nominal_stiffness(&input, 1500.0e3, 60.0e3, 30.0e3, false, false, true, as_total, 2.0, &m, &ndp);
    assert!(s.slender);
    close(s.lambda, 51.9615, 1e-5, "λ");
    close(s.lambda_lim, 32.48, 1e-3, "λlim");
    close(s.m02, 78.371e3, 1e-4, "M02");
    close(s.m0e, 66.371e3, 1e-4, "M0e");
    let k = s.stiffness.as_ref().expect("nominal stiffness");
    close(k.k1, 1.224_745, 1e-6, "k1");
    close(k.k2, 0.143_27, 1e-4, "k2");
    close(k.kc, 0.058_490, 1e-4, "Kc");
    close(k.ecd, 27.5e9, 1e-12, "Ecd");
    close(k.is, 3.6946e-5, 1e-4, "Is");
    close(k.ei, 1.082_06e7, 1e-4, "EI");
    close(k.nb, 2966.5e3, 1e-4, "NB");
    close(k.beta, std::f64::consts::PI.powi(2) / 8.0, 1e-12, "β");
    close(s.m_ed, 150.14e3, 1e-3, "MEd");
    // The same column by nominal curvature for comparison: a different method,
    // a different moment (both are permitted, 5.8.5(1)).
    let c = nominal_curvature(&input, 1500.0e3, 60.0e3, 30.0e3, false, false, true, as_total, 2.0, &m, &ndp);
    assert!(c.stiffness.is_none() && (c.m_ed - s.m_ed).abs() > 1.0e3);
}

#[test]
fn nominal_stiffness_with_transverse_load_uses_beta_one_and_detects_instability() {
    let (m, ndp) = c30();
    let (input, as_total) = axis();
    // β = 1 (5.30): MEd = M02/(1 − NEd/NB) with M02 = 60 + 18.371 kN·m.
    let s = nominal_stiffness(&input, 1500.0e3, 60.0e3, 30.0e3, true, false, true, as_total, 2.0, &m, &ndp);
    let k = s.stiffness.as_ref().unwrap();
    assert_eq!(k.beta, 1.0);
    assert!(k.c0.is_none());
    close(s.m02, 78.371e3, 1e-5, "M02");
    close(s.m_ed, s.m02 / (1.0 - 1500.0e3 / k.nb), 1e-12, "MEd (5.30)");
    // NEd above NB: unstable.
    let u = nominal_stiffness(&input, 3500.0e3, 60.0e3, 30.0e3, false, false, true, as_total, 2.0, &m, &ndp);
    assert!(u.m_ed.is_infinite());
    // ρ below 0.002: (5.22) does not apply; nominal curvature is used.
    let low = nominal_stiffness(&input, 1500.0e3, 60.0e3, 30.0e3, false, false, true, 0.0002, 2.0, &m, &ndp);
    assert!(low.stiffness.is_none() && low.curvature > 0.0);
}

// ---- torsion of columns (6.3.2) ---------------------------------------------------------------

use keystone_core::{AnalysisOptions, FrameSection, Material, Model, PatternType, ResultSource, SectionShape, restraint};
use keystone_design::concrete::aci318::{ColumnLayout, ColumnMode, ConcreteDesignParams, ConcreteMemberType};

/// 400 × 400 cantilever column 3 m high (C30/37) under NEd = 1000 kN and a
/// torque `t` at the top.
fn torsion_column(t: f64) -> (Model, ResultSource) {
    let mut m = Model::new("Torsion column");
    m.options.active_dofs = AnalysisOptions::SPACE_FRAME;
    let mut c30 = Material::concrete("C30", 30.0e6);
    c30.e = 33.0e9;
    let conc = m.materials.insert(c30);
    let sec = m.sections.insert(FrameSection::new("C400", conc, SectionShape::Rectangle { depth: 0.4, width: 0.4 }));
    let (p, c) = m.add_pattern_with_case("DEAD", PatternType::Dead, 0.0);
    let base = m.add_joint([0.0, 0.0, 0.0]);
    let top = m.add_joint([0.0, 0.0, 3.0]);
    m.joints[base].restraint = restraint::FIXED;
    m.add_frame(base, top, sec);
    m.add_joint_load(p, top, [0.0, 0.0, -1000.0e3, 0.0, 0.0, t]);
    (m, ResultSource::Case(c))
}

fn column_params() -> ConcreteDesignParams {
    ConcreteDesignParams {
        member_type: ConcreteMemberType::Column,
        nominal_cover: None,
        cover_top: 0.06,
        cover_bottom: 0.06,
        cover_side: 0.06,
        bar_diameter: 0.020,
        fy: 500.0e6,
        fyt: 500.0e6,
        column_layout: Some(ColumnLayout::Rectangular { bars_along_3: 3, bars_along_2: 3 }),
        column_mode: ColumnMode::Check,
        ..Default::default()
    }
}

#[test]
fn column_torsion_reinforcement_and_interaction_with_the_bars() {
    // tef = max(A/u = 160 000/1600 = 100, 2·c = 120) = 120 mm (≤ 0.45·400);
    // Ak = 280² = 78 400 mm², uk = 4·280 = 1120 mm;
    // fctd = 0.7·2.8965/1.5 = 1.35170 MPa, TRd,c = 2·78 400·120·1.35170 = 25.433 kN·m < TEd = 30 kN·m.
    // With cot θ of the shear (VEd = 0):
    // Ast/s = 30e6/(2·78 400·434.783·cot θ), ΣAsl = 30e6·1120·cot θ/(2·78 400·434.783).
    let (m, src) = torsion_column(30.0e3);
    let r = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let ndp = Ec2Ndp::default();
    let d = keystone_design::concrete::en1992::design_frame(&m, frame, &r, &[src], &column_params(), &ndp);
    let col = d.column.as_ref().unwrap();
    assert!(col.torsion_required);
    let t = &col.torsion.as_ref().expect("torsion design").value;
    close(t.tef, 0.12, 1e-12, "tef");
    close(t.ak, 0.0784, 1e-12, "Ak");
    close(t.uk, 1.12, 1e-12, "uk");
    close(t.t_rd_c, 25.433e3, 1e-4, "TRd,c");
    let cot = t.cot_theta;
    assert!((1.0..=2.5).contains(&cot));
    let fyd = 500.0e6 / 1.15;
    close(t.ast_s, 30.0e3 / (2.0 * 0.0784 * fyd * cot), 1e-12, "Ast/s");
    close(t.asl, 30.0e3 * 1.12 * cot / (2.0 * 0.0784 * fyd), 1e-12, "ΣAsl");
    assert!(t.interaction < 1.0 && t.failure.is_none());
    // N–M with the bars less ΣAsl equals a column without torsion whose eight
    // bars have that smaller area.
    let reduced = (8.0 * std::f64::consts::PI * 0.0001 - t.asl) / 8.0;
    let (m0, src0) = torsion_column(0.0);
    let r0 = keystone_solver::analyze(&m0).unwrap();
    let p0 = ConcreteDesignParams { bar_diameter: (4.0 * reduced / std::f64::consts::PI).sqrt(), ..column_params() };
    let d0 = keystone_design::concrete::en1992::design_frame(&m0, frame, &r0, &[src0], &p0, &ndp);
    close(d.ratio.unwrap(), d0.ratio.unwrap(), 1e-6, "N–M ratio with the torsion share of the bars");
    assert!(d.notes.iter().any(|n| n.contains("ΣAsl")), "{:?}", d.notes);
    let tr = d.trace.as_ref().unwrap();
    assert!(format!("{tr:?}").contains("Ast/s"));
    // Below the threshold nothing is designed.
    let (m1, src1) = torsion_column(20.0e3);
    let r1 = keystone_solver::analyze(&m1).unwrap();
    let d1 = keystone_design::concrete::en1992::design_frame(&m1, frame, &r1, &[src1], &column_params(), &ndp);
    assert!(d1.column.as_ref().unwrap().torsion.is_none());
}
