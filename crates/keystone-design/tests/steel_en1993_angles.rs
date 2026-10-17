//! EN 1993-1-1 checks of single angles, tees and double angles against
//! published values: the SCI P363 "Blue Book" compression tables for equal
//! angles (UK NA, γM1 = 1.0, two or more bolts in line: Annex BB.1.2) and the
//! double-angle truss diagonal of Steel Buildings in Europe, Single-storey
//! buildings Part 5 "Detailed design of trusses" (SBE SS5, 4.1). Hand values
//! are labelled as such.
//!
//! Keystone's section properties come from the leg plates and the root fillet
//! (toe radii are not modelled), so they differ slightly from the tabulated
//! ones; the published comparisons allow for that.

use keystone_core::{FrameSection, Material, Model, PatternType, ResultSource, SectionShape};
use keystone_design::steel::en1993::{self, Ec3MemberCheck, Ec3Params, SectionClass};
use keystone_design::*;

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!((actual - expected).abs() <= rel * expected.abs(), "{what}: got {actual}, expected {expected} (rel. tol {rel})");
}

fn steel(fy_mpa: f64, fu_mpa: f64) -> Material {
    let mut m = Material::steel("S", fy_mpa * 1e6, fu_mpa * 1e6);
    m.e = 210.0e9;
    m
}

/// A pinned strut of `length` along global X carrying `p` (N, compression
/// positive) at its far end; torsion restrained at the near end.
fn strut(shape: SectionShape, mat: Material, length: f64, p: f64) -> (Model, keystone_core::FrameId, ResultSource) {
    let mut m = Model::new("strut");
    let st = m.materials.insert(mat);
    let sec = m.sections.insert(FrameSection::new("S", st, shape));
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([length, 0.0, 0.0]);
    m.joints[a].restraint = [true, true, true, true, false, false];
    m.joints[b].restraint = [false, true, true, false, false, false];
    let f = m.add_frame(a, b, sec);
    let (pattern, case) = m.add_pattern_with_case("AXIAL", PatternType::Dead, 0.0);
    m.add_joint_load(pattern, b, [-p, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.options.output_stations = 9;
    (m, f, ResultSource::Case(case))
}

fn check(m: &Model, f: keystone_core::FrameId, s: ResultSource, p: &Ec3Params) -> Ec3MemberCheck {
    let results = keystone_solver::analyze(m).unwrap();
    en1993::check_frame(m, f, &results, &[s], p)
}

fn equal_angle(h_mm: f64, t_mm: f64, r_mm: f64) -> SectionShape {
    SectionShape::Angle { depth: h_mm / 1e3, width: h_mm / 1e3, flange_thickness: t_mm / 1e3, web_thickness: t_mm / 1e3, root_radius: r_mm / 1e3 }
}

/// SCI P363 Blue Book, equal leg angles, axial compression, two or more bolts
/// in line at each end (EN 1993-1-1 BB.1.2), system length L:
/// F = min over y-y, z-z, v-v of the flexural resistance with λ̄eff, T = the
/// torsional buckling resistance. Rows (UK NA, γM1 = 1.0):
/// * L100×100×10 S275 (class 3): F = 259 kN at 2.0 m, 110 kN at 4.0 m; T = 461 kN;
/// * L150×150×10 S355 (class 4, Aeff/A = 0.814): F = 556 kN at 2.0 m, 301 kN at 4.0 m; T = 608 kN;
/// * L150×150×15 S355 (class 4, Aeff = A): F = 935 kN at 2.0 m; T = 1280 kN.
#[test]
fn blue_book_equal_angle_compression_resistances() {
    let bb = Ec3Params { angle_web_member: true, ..Default::default() };
    for (h, t, r, fy, l, f_pub, t_pub, class) in [
        (100.0, 10.0, 12.0, 275.0, 2.0, 259.0, 461.0, SectionClass::Class3),
        (100.0, 10.0, 12.0, 275.0, 4.0, 110.0, 461.0, SectionClass::Class3),
        (150.0, 10.0, 16.0, 355.0, 2.0, 556.0, 608.0, SectionClass::Class4),
        (150.0, 10.0, 16.0, 355.0, 4.0, 301.0, 608.0, SectionClass::Class4),
        (150.0, 15.0, 16.0, 355.0, 2.0, 935.0, 1280.0, SectionClass::Class4),
    ] {
        let (m, f, s) = strut(equal_angle(h, t, r), steel(fy, 470.0), l, 50.0e3);
        let c = check(&m, f, s, &bb);
        assert_eq!(c.status, CheckStatus::Pass, "L{h}x{t}: {c:#?}");
        assert_eq!(c.classes.as_ref().unwrap().compression.class, class, "L{h}x{t} class");
        let b = &c.member.as_ref().unwrap().buckling;
        let fy_pa = fy * 1e6;
        let nb_f = b.chi_y.min(b.chi_z) * b.area * fy_pa;
        let nb_t = b.chi_t.unwrap() * b.area * fy_pa;
        // Keystone/published: +1.3 % to +2.3 % (larger Iv without toe radii).
        assert_close(nb_f / 1e3, f_pub, 0.025, &format!("L{h}x{t} S{fy} F at {l} m"));
        assert_close(nb_t / 1e3, t_pub, 0.03, &format!("L{h}x{t} S{fy} T"));
        assert_close(b.nb_rd, nb_f.min(nb_t), 1e-9, "Nb,Rd = min(F, T)");
    }
    // L150×150×10 S355: Aeff/A = 0.814 (Blue Book effective section properties).
    let (m, f, s) = strut(equal_angle(150.0, 10.0, 16.0), steel(355.0, 470.0), 2.0, 50.0e3);
    let c = check(&m, f, s, &bb);
    let e = c.effective.as_ref().unwrap();
    assert_close(e.aeff / c.member.as_ref().unwrap().buckling.area, 1.0, 1e-12, "Aeff used in buckling");
    let a = keystone_core::SectionShape::properties(&equal_angle(150.0, 10.0, 16.0)).area;
    assert_close(e.aeff / a, 0.814, 0.01, "Aeff/A");
}

/// The same angles on their principal axes (no BB.1.2): flexural buckling
/// about v-v with Lcr = L and torsional-flexural buckling (hand values:
/// L100×100×10 S275, 2 m, curve b, Keystone's properties).
#[test]
fn principal_axis_angle_strut() {
    let (m, f, s) = strut(equal_angle(100.0, 10.0, 12.0), steel(275.0, 430.0), 2.0, 100.0e3);
    let c = check(&m, f, s, &Ec3Params::default());
    assert_eq!(c.status, CheckStatus::Pass, "{c:#?}");
    let b = &c.member.as_ref().unwrap().buckling;
    // v-v: λ̄v = L/(iv·93.9ε) = 2000/(19.5·86.77) = 1.182 (Blue Book iv) → curve b χ ≈ 0.491;
    // BB.1.2 would give λ̄eff,v = 0.35 + 0.7·1.182 = 1.177, almost the same here.
    assert_close(b.lambda_z, 1.182, 0.02, "λ̄v");
    assert_close(b.chi_z, 0.491, 0.02, "χv");
    // Equal angle: the shear centre lies on u-u, so torsional-flexural buckling
    // couples u-u flexure with torsion and is above the pure torsional value.
    assert!(b.ncr_t.unwrap() > 0.0);
    assert!(c.ratio > 0.0 && c.ratio < 1.0);
}

/// SBE SS5 4.1 "diagonal in compression": 2L150×150×15 S355, 10 mm gap,
/// system length 5.464 m; in plane Lcr = 0.9L about the axis without the gap
/// (Iz = 1796 cm⁴ there), out of plane L about the axis of symmetry
/// (Iy = 3737 cm⁴). Published: class 4 with Aeff = A = 86 cm², Nc,Rd = 3053 kN;
/// in plane Ncr = 1539 kN, λ̄ = 1.408, χ = 0.378, Nb,Rd = 1154 kN; out of plane
/// Ncr = 2594 kN, λ̄ = 1.085, χ = 0.544, Nb,Rd = 1661 kN. With the battens at
/// an effective 0.956 m: χv = 0.915 for one angle and χ = 0.378·0.915 = 0.346,
/// Nb,Rd = 1056 kN.
#[test]
fn sbe_double_angle_diagonal() {
    let shape = SectionShape::DoubleAngle {
        depth: 0.15,
        width: 0.15,
        flange_thickness: 0.015,
        web_thickness: 0.015,
        separation: 0.010,
        root_radius: 0.016,
    };
    let (m, f, s) = strut(shape, steel(355.0, 490.0), 5.464, 624.4e3);
    let p = Ec3Params { k33: 0.9, ..Default::default() };
    let c = check(&m, f, s, &p);
    assert_eq!(c.status, CheckStatus::Pass, "{c:#?}");
    assert_eq!(c.classes.as_ref().unwrap().compression.class, SectionClass::Class4);
    let e = c.effective.as_ref().unwrap();
    let b = &c.member.as_ref().unwrap().buckling;
    assert_close(e.aeff, b.area, 1e-12, "Aeff");
    assert_close(b.area, 86.0e-4, 0.01, "A = Aeff");
    // In plane (Keystone local 3): Ncr, λ̄, χ.
    // Keystone's I is 1.7 % to 1.9 % above the tabulated one (toe radii not modelled).
    assert_close(b.ncr_y / 1e3, 1539.0, 0.02, "Ncr in plane");
    assert_close(b.lambda_y, 1.408, 0.01, "λ̄ in plane");
    assert_close(b.chi_y, 0.378, 0.015, "χ in plane");
    // Out of plane (local 2, the axis of symmetry).
    assert_close(b.ncr_z / 1e3, 2594.0, 0.02, "Ncr out of plane");
    assert_close(b.lambda_z, 1.085, 0.01, "λ̄ out of plane");
    assert_close(b.chi_z, 0.544, 0.015, "χ out of plane");
    // SBE does not check torsional-flexural buckling; here it does not govern.
    assert!(b.chi_t.unwrap() > b.chi_y, "TF χ {} vs {}", b.chi_t.unwrap(), b.chi_y);
    assert_close(b.nb_rd / 1e3, 1154.0, 0.02, "Nb,Rd");
    assert_close(c.ratio, 624.4 / 1154.0, 0.02, "ratio 0.541");

    // Battens at an effective 0.956 m (> 15·imin = 440 mm): χ = χ·χv.
    let p = Ec3Params { k33: 0.9, connector_spacing: 0.956, ..Default::default() };
    let c = check(&m, f, s, &p);
    let b = &c.member.as_ref().unwrap().buckling;
    assert_close(b.chi, 0.346, 0.015, "χ with the angle between battens");
    assert_close(b.nb_rd / 1e3, 1056.0, 0.02, "Nb,Rd with the battens");
    assert_close(c.ratio, 0.591, 0.02, "ratio 0.591");
    // Within 15·imin: one integral member, unchanged.
    let p = Ec3Params { k33: 0.9, connector_spacing: 0.40, ..Default::default() };
    let c = check(&m, f, s, &p);
    assert_close(c.member.as_ref().unwrap().buckling.nb_rd / 1e3, 1154.0, 0.02, "integral member");
}

/// A tee 200 × 200 × 16 × 10 mm (no fillets) in S275 under uniform moment
/// about local 3 over 3 m. Hand values: A = 5040 mm², centroid 155.49 mm above
/// the stem tip, I33 = 16.942e6 mm⁴, Wel,min = 108 958 mm³ (to the stem tip).
/// Flange in compression: flange c/t = 5.94 ≤ 9ε = 8.32, the stem (root in
/// compression, tip in tension) 18.4 ≤ 21ε√kσ but > 10ε → class 3, Mc,Rd =
/// Wel,min·fy = 29.963 kN·m. Mono-symmetry zj = 63.31 mm (flange compressed,
/// by hand integration), Mcr = Ncr,z·(√(G·It/Ncr,z + zj²) + zj). Stem in
/// compression: stem c/t = 18.4 > 21ε√kσ = 15.17 (tip in compression, ψ =
/// −0.183) → class 4 in bending, not supported.
#[test]
fn tee_beam_both_senses() {
    let tee = SectionShape::Tee { depth: 0.2, flange_width: 0.2, flange_thickness: 0.016, web_thickness: 0.01, root_radius: 0.0 };
    let props = tee.properties();
    let mat = steel(275.0, 430.0);
    let (e, g) = (mat.e, mat.shear_modulus());
    let mut outcomes = Vec::new();
    for sign in [1.0, -1.0] {
        let mut m = Model::new("tee");
        let st = m.materials.insert(mat.clone());
        let sec = m.sections.insert(FrameSection::new("T", st, tee.clone()));
        let a = m.add_joint([0.0, 0.0, 0.0]);
        let b = m.add_joint([3.0, 0.0, 0.0]);
        m.joints[a].restraint = [true, true, true, true, false, false];
        m.joints[b].restraint = [false, true, true, false, false, false];
        let f = m.add_frame(a, b, sec);
        let (pattern, case) = m.add_pattern_with_case("END", PatternType::Dead, 0.0);
        // Equal and opposite end moments: uniform moment of 10 kN·m.
        m.add_joint_load(pattern, a, [0.0, 0.0, 0.0, 0.0, sign * 10.0e3, 0.0]);
        m.add_joint_load(pattern, b, [0.0, 0.0, 0.0, 0.0, -sign * 10.0e3, 0.0]);
        m.options.output_stations = 5;
        let results = keystone_solver::analyze(&m).unwrap();
        let c = en1993::check_frame(&m, f, &results, &[ResultSource::Case(case)], &Ec3Params::default());
        outcomes.push(c);
    }
    let flange = outcomes.iter().find(|c| matches!(c.status, CheckStatus::Pass | CheckStatus::Overstressed)).expect("flange-compression case checked");
    let stem = outcomes.iter().find(|c| matches!(c.status, CheckStatus::NotSupported(_))).expect("stem-compression case refused");
    match &stem.status {
        CheckStatus::NotSupported(r) => assert!(r.contains("class 4 in bending"), "{r}"),
        _ => unreachable!(),
    }
    let sd = flange.section.as_ref().unwrap();
    assert_eq!(sd.check.class, SectionClass::Class3);
    assert_close(sd.resistance.mc_y_rd, 108_957.7 * 1e-9 * 275.0e6, 1e-5, "Mc,y,Rd");
    assert_close(flange.max_section_ratio, 10.0e3 / 29_963.4, 1e-4, "section ratio");
    let ltb = &flange.member.as_ref().unwrap().ltb;
    assert!(ltb.susceptible);
    let ncr = std::f64::consts::PI.powi(2) * e * props.i22 / 9.0;
    let zj = 0.063_309;
    let mcr = ncr * ((g * props.torsion / ncr + zj * zj).sqrt() + zj);
    assert_close(ltb.mcr, mcr, 1e-4, "Mcr (flange in compression)");
    assert!(flange.trace.is_some());
}
