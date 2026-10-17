//! AISC 360 E6 (built-up double angles with intermediate connectors) and H2
//! for shapes other than single angles, against the AISC Design Examples
//! v16.0: E.5 (2L4×3½×⅜ LLBB strut with welded or pretensioned connectors)
//! and H.2 (W14×99 checked by H2).

use keystone_core::{Material, SectionShape};
use keystone_design::*;

const IN: f64 = 0.0254;
const KSI: f64 = 6.894_757e6;

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!((actual - expected).abs() <= rel * expected.abs(), "{what}: got {actual}, expected {expected} (rel. tol {rel})");
}

#[test]
fn e5_modified_slenderness() {
    // Example E.5: Lcy/ry = 96/1.69 = 56.8, two connectors (a = 32.0 in.),
    // ri = rz = 0.719 in. → a/ri = 44.5 > 40 → E6-2b with Ki = 0.50:
    // (Lc/r)m = √(56.8² + (0.50·44.5)²) = 61.0; Fey = π²·29,000/61.0² = 76.9 ksi.
    let (m, eq) = modified_slenderness(56.8, 32.0, 0.719, ConnectorKind::WeldedOrPretensioned, 0.50);
    assert_eq!(eq, "E6-2b");
    assert_close(m, 61.0, 0.001, "(Lc/r)m");
    assert_close(std::f64::consts::PI.powi(2) * 29_000.0 / (m * m), 76.9, 0.002, "Fey");
    // a/ri ≤ 40: unchanged (E6-2a); snug-tight bolts: E6-1 = √(56.8² + 44.5²).
    assert_eq!(modified_slenderness(56.8, 28.0, 0.719, ConnectorKind::WeldedOrPretensioned, 0.5), (56.8, "E6-2a"));
    let (s, eq) = modified_slenderness(56.8, 32.0, 0.719, ConnectorKind::SnugTight, 0.5);
    assert_eq!(eq, "E6-1");
    assert_close(s, (56.8f64.powi(2) + (32.0f64 / 0.719).powi(2)).sqrt(), 1e-12, "E6-1");
    // E6.2(a): a ≤ 3/4·(Lc/r)max·ri = 0.75·76.8·0.719 = 41.4 in.: two connectors
    // (a = 32 in.) are adequate, one (a = 48 in.) is not.
    let (a_ri, limit) = e6_spacing_limit(32.0, 0.719, 76.8);
    assert!(a_ri <= limit);
    assert_close(limit * 0.719, 41.4, 0.001, "largest spacing");
    let (a_ri, limit) = e6_spacing_limit(48.0, 0.719, 76.8);
    assert!(a_ri > limit);
}

/// 2L4×3½×⅜ LLBB, ¾ in. apart, A572 Grade 50, 8 ft, pinned (Example E.5).
fn e5_strut() -> SteelSection {
    let shape = SectionShape::DoubleAngle {
        depth: 4.0 * IN,
        width: 3.5 * IN,
        flange_thickness: 0.375 * IN,
        web_thickness: 0.375 * IN,
        separation: 0.75 * IN,
        root_radius: 0.0,
    };
    let mut mat = Material::steel("A572-50", 50.0 * KSI, 65.0 * KSI);
    mat.e = 29_000.0 * KSI;
    mat.nu = 29_000.0 / (2.0 * 11_200.0) - 1.0;
    SteelSection::new(&shape, &mat).unwrap()
}

#[test]
fn e5_double_angle_with_connectors() {
    let sec = e5_strut();
    let class = sec.classify();
    let l = 96.0 * IN;
    // ri of one L4×3½×⅜ from the two-plate model against the Manual's rz = 0.719 in.
    let ri = double_angle_ri(&sec).unwrap();
    assert_close(ri / IN, 0.719, 0.02, "rz of one angle (plates, no fillets)");
    // ry of the pair (¾ in. apart): Manual 1.69 in.
    assert_close(sec.r22() / IN, 1.69, 0.02, "ry of the pair");

    let plain = AngleMember::new(l, AngleCompression::PlanarTruss, AngleLeg::Vertical);
    let without = compression_of_member(&sec, &class, l, l, l, DesignMethod::Lrfd, plain).unwrap();
    assert!(without.built_up.is_none());
    let member = AngleMember { connectors: Some(Connectors { spacing: 32.0 * IN, kind: ConnectorKind::WeldedOrPretensioned }), ..plain };
    let with = compression_of_member(&sec, &class, l, l, l, DesignMethod::Lrfd, member).unwrap();
    let b = with.built_up.expect("E6 applied");
    let o = l / sec.r22();
    assert_close(b.slenderness_o, o, 1e-12, "(Lc/r)o");
    assert_close(b.a_ri, 32.0 * IN / ri, 1e-12, "a/ri");
    assert_eq!(b.equation, "E6-2b");
    assert_close(with.slenderness_22, (o * o + (0.5 * b.a_ri).powi(2)).sqrt(), 1e-12, "(Lc/r)m");
    // Published: (Lc/r)m = 61.0, Fey = 76.9 ksi; the plate model's ry and rz are
    // within 2 % of the Manual's, so are these.
    assert_close(with.slenderness_22, 61.0, 0.02, "(Lc/r)m vs E.5");
    assert_close(with.fe_22 / KSI, 76.9, 0.04, "Fey vs E.5");
    assert!(b.spacing_ok());
    // Flexural buckling about x governs in E.5 (Fex = 48.5 ksi, φPn = 157 kips):
    // the connectors do not change the strength here.
    assert_close(with.available, without.available, 1e-12, "x-x buckling governs");
    assert_close(with.fe_33 / KSI, 48.5, 0.02, "Fex");
}

#[test]
fn h2_matches_example_h2() {
    // W14×99, Pu = 360 kips, Mux = 250 kip-ft, Muy = 80.0 kip-ft with φPn =
    // 1,130 kips, φMnx = 642 kip-ft, φMny = 311 kip-ft (Manual Table 6-1):
    // H2-1 = 12.4/38.8 + 19.1/49.1 + 17.4/67.6 = 0.966 (LRFD).
    let shape = SectionShape::ISection { depth: 14.2 * IN, flange_width: 14.6 * IN, flange_thickness: 0.78 * IN, web_thickness: 0.485 * IN, root_radius: 0.0 };
    let sec = SteelSection::new(&shape, &Material::steel("A992", 50.0 * KSI, 65.0 * KSI)).unwrap();
    let r = h2_general(&sec, -360.0, 1130.0, 250.0, 642.0, 80.0, 311.0);
    assert_eq!(r.equation, "H2-1");
    assert_close(r.ratio, 0.966, 0.002, "H2-1 (LRFD)");
    // Signs of the moments do not matter for a doubly symmetric shape: one
    // corner always has all three stresses of one sign.
    let r2 = h2_general(&sec, -360.0, 1130.0, -250.0, 642.0, 80.0, 311.0);
    assert_close(r2.ratio, r.ratio, 1e-12, "sign");
    // ASD: 240/750 + 167/427 + 53.3/207 = 0.969 (published 0.970 from rounded stresses).
    let r = h2_general(&sec, -240.0, 750.0, 167.0, 427.0, 53.3, 207.0);
    assert_close(r.ratio, 0.970, 0.002, "H2-1 (ASD)");
}

#[test]
fn h2_tee_uses_the_sense_of_the_stresses() {
    // Hand values. Tee in axial tension Pr/Pc = 0.30 with positive M33 (flange
    // in compression, stem tip in tension), Mr33/Mc33 = 0.50: flange tips
    // 0.30 − 0.50 = −0.20, stem tip 0.30 + 0.50 = 0.80 → 0.80. With the moment
    // reversed (stem tip in compression): flange 0.80, stem −0.20 → 0.80;
    // with compression Pr/Pc = −0.30 instead: stem tip −0.30 − 0.50 → 0.80.
    let shape = SectionShape::Tee { depth: 0.2, flange_width: 0.2, flange_thickness: 0.015, web_thickness: 0.01, root_radius: 0.0 };
    let sec = SteelSection::new(&shape, &Material::steel("S", 345e6, 450e6)).unwrap();
    assert_close(h2_general(&sec, 300.0, 1000.0, 50.0, 100.0, 0.0, 1.0).ratio, 0.80, 1e-12, "tension + positive M33");
    assert_close(h2_general(&sec, 300.0, 1000.0, -50.0, 100.0, 0.0, 1.0).ratio, 0.80, 1e-12, "tension + negative M33");
    // Tension with a small moment: 0.30 + 0.10 at one fibre, 0.30 − 0.10 at the other.
    assert_close(h2_general(&sec, 300.0, 1000.0, 10.0, 100.0, 0.0, 1.0).ratio, 0.40, 1e-12, "small moment");
    // Biaxial: M22 adds at one flange tip: |0.30 − 0.50 − 0.20| = 0.40 and the stem
    // tips (z = ±tw/2) 0.30 + 0.50 ± 0.20 → 1.00.
    assert_close(h2_general(&sec, 300.0, 1000.0, 50.0, 100.0, 20.0, 100.0).ratio, 1.00, 1e-12, "biaxial");
}

#[test]
fn h2_round_section_uses_the_resultant() {
    // Pipe: |Pr/Pc| + √((M33/Mc)² + (M22/Mc)²) = 0.2 + √(0.3² + 0.4²) = 0.7.
    let sec = SteelSection::new(&SectionShape::Pipe { diameter: 0.2, thickness: 0.008 }, &Material::steel("S", 355e6, 490e6)).unwrap();
    assert_close(h2_general(&sec, -200.0, 1000.0, 30.0, 100.0, 40.0, 100.0).ratio, 0.7, 1e-12, "round");
}
