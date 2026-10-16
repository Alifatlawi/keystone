//! Hand-checked strengths for made-up sections. Section properties come from
//! keystone_core's SectionShape so each test is self-consistent; the expected
//! values below were worked by hand from the AISC 360-16 equations with
//! E = 200 GPa, ν = 0.3 (G = 76.92 GPa), Fy = 345 MPa, Fu = 450 MPa.
//! √(E/Fy) = √579.71 = 24.0772.

use keystone_core::{Material, SectionShape};
use keystone_design::*;

fn steel() -> Material {
    Material::steel("S345", 345.0e6, 450.0e6)
}

fn section(shape: SectionShape) -> SteelSection {
    SteelSection::new(&shape, &steel()).unwrap()
}

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= rel * expected.abs(),
        "{what}: got {actual}, expected {expected} (rel. tol {rel})"
    );
}

/// Beam: d = 450, bf = 200, tf = 16, tw = 9.5 mm.
fn beam() -> SteelSection {
    section(SectionShape::ISection {
        depth: 0.45,
        flange_width: 0.2,
        flange_thickness: 0.016,
        web_thickness: 0.0095,
        root_radius: 0.0,
    })
}

const LRFD: DesignMethod = DesignMethod::Lrfd;
const ASD: DesignMethod = DesignMethod::Asd;

#[test]
fn beam_properties_and_classification() {
    let s = beam();
    // Zx = bf·tf·(d − tf) + tw·(d − 2tf)²/4 = 0.2·0.016·0.434 + 0.0095·0.418²/4
    //    = 1.3888e-3 + 4.1497e-4 = 1.80377e-3 m³
    assert_close(s.props.z33, 1.80377e-3, 1e-5, "Zx");
    // Sx = [bf·d³ − (bf − tw)(d − 2tf)³]/12 / (d/2) = 3.59325e-4/0.225 = 1.59700e-3 m³
    assert_close(s.props.s33, 1.59700e-3, 1e-5, "Sx");
    // Cw = Iy·ho²/4 = 2.13632e-5 · 0.434²/4 = 1.00597e-6 m⁶
    assert_close(s.cw, 1.00597e-6, 1e-5, "Cw");
    let c = s.classify();
    // Flange b/t = 200/(2·16) = 6.25; λp = 0.38·24.0772 = 9.149, λr = 1.0·24.0772.
    let f = &c.flexure_33[0];
    assert_close(f.ratio, 6.25, 1e-12, "bf/2tf");
    assert_close(f.lambda_p.unwrap(), 9.14932, 1e-5, "λpf");
    assert_close(f.lambda_r, 24.0772, 1e-5, "λrf");
    assert_eq!(f.class, ElementClass::Compact);
    // Web h/tw = 418/9.5 = 44.0; λp = 3.76·24.0772 = 90.530.
    let w = &c.flexure_33[1];
    assert_close(w.ratio, 44.0, 1e-12, "h/tw");
    assert_close(w.lambda_p.unwrap(), 90.5302, 1e-5, "λpw");
    assert_eq!(w.class, ElementClass::Compact);
    // Compression: flange 6.25 ≤ 0.56·24.0772 = 13.48; web 44.0 > 1.49·24.0772 = 35.875 → slender web.
    assert_eq!(c.compression[0].class, ElementClass::Nonslender);
    assert_close(
        c.compression[1].lambda_r,
        35.8750,
        1e-5,
        "λr web (compression)",
    );
    assert_eq!(c.compression[1].class, ElementClass::Slender);
}

#[test]
fn compact_beam_fully_braced_reaches_plastic_moment() {
    let s = beam();
    let c = s.classify();
    // Mn = Mp = Fy·Zx = 345e6 · 1.80377e-3 = 622 300 N·m (F2-1)
    let f = flexure(&s, &c, BendingAxis::Axis33, 0.0, 1.0, LRFD).unwrap();
    assert_close(f.nominal, 622_300.5, 1e-5, "Mn");
    assert_eq!(f.equation, "F2-1 yielding");
    // φMn = 0.9 · 622 300 = 560 070 N·m
    assert_close(f.available, 560_070.4, 1e-5, "φMn");
    // Mn/Ω = 622 300 / 1.67 = 372 635 N·m
    let f = flexure(&s, &c, BendingAxis::Axis33, 1.5, 1.0, ASD).unwrap();
    assert_close(f.available, 372_635.0, 1e-5, "Mn/Ω");
}

#[test]
fn beam_limiting_lengths() {
    let s = beam();
    let c = s.classify();
    let f = flexure(&s, &c, BendingAxis::Axis33, 0.0, 1.0, LRFD).unwrap();
    // ry = √(Iy/A) = √(2.13632e-5/0.010371) = 0.045386 m
    // Lp = 1.76·ry·√(E/Fy) = 1.76·0.045386·24.0772 = 1.9233 m (F2-5)
    assert_close(f.lp.unwrap(), 1.92327, 1e-5, "Lp");
    // rts = √(√(Iy·Cw)/Sx) = √(√(2.13632e-5·1.00597e-6)/1.59700e-3) = 0.053878 m
    // Jc/(Sx·ho) = 6.70167e-7/(1.59700e-3·0.434) = 9.6691e-4
    // Lr = 1.95·rts·E/(0.7Fy)·√(9.6691e-4 + √(9.6691e-4² + 6.76·(0.7·345/200000)²))
    //    = 1.95·0.053878·828.16·√(9.6691e-4 + 3.2128e-3) = 87.006·0.064651 = 5.6735 m (F2-6)
    assert_close(f.lr.unwrap(), 5.67350, 1e-5, "Lr");
}

#[test]
fn beam_inelastic_ltb() {
    let s = beam();
    let c = s.classify();
    // Lb = 4 m between Lp = 1.9233 and Lr = 5.6735; 0.7·Fy·Sx = 0.7·345e6·1.59700e-3 = 385 676 N·m
    // Mn = Cb·[Mp − (Mp − 0.7FySx)(Lb − Lp)/(Lr − Lp)]
    //    = 1.0·[622 300 − 236 625·(2.07673/3.75023)] = 622 300 − 131 033 = 491 267 N·m (F2-2)
    let f = flexure(&s, &c, BendingAxis::Axis33, 4.0, 1.0, LRFD).unwrap();
    assert_close(f.nominal, 491_267.2, 1e-5, "Mn, Cb = 1");
    assert_eq!(f.equation, "F2-2 LTB (inelastic)");
    // Cb = 12.5/11 = 1.13636 → 1.13636·491 267 = 558 258 N·m (< Mp)
    let f = flexure(&s, &c, BendingAxis::Axis33, 4.0, 12.5 / 11.0, LRFD).unwrap();
    assert_close(f.nominal, 558_258.2, 1e-5, "Mn, Cb = 1.136");
    // Cb = 1.5 would exceed Mp: 1.5·491 267 = 736 901 → capped at Mp.
    let f = flexure(&s, &c, BendingAxis::Axis33, 4.0, 1.5, LRFD).unwrap();
    assert_close(f.nominal, 622_300.5, 1e-5, "Mn capped at Mp");
}

#[test]
fn beam_elastic_ltb_with_cb_from_uniform_load() {
    let s = beam();
    let c = s.classify();
    // Lb = 12 m > Lr; Lb/rts = 12/0.053878 = 222.726
    // Fcr = Cb·π²E/(Lb/rts)²·√(1 + 0.078·(Jc/Sx·ho)·(Lb/rts)²)            (F2-4)
    //     = π²·200e9/49 607 · √(1 + 0.078·9.6691e-4·49 607) = 39.792e6·√4.7413 = 86.644 MPa
    // Mn = Fcr·Sx = 86.644e6·1.59700e-3 = 138 370 N·m (F2-3)
    let f = flexure(&s, &c, BendingAxis::Axis33, 12.0, 1.0, LRFD).unwrap();
    assert_close(f.nominal, 138_370.2, 1e-5, "Mn, Cb = 1");
    assert_eq!(f.equation, "F2-3 LTB (elastic)");
    // Uniformly loaded simple span: Cb from the moment diagram M ∝ x(L − x):
    // Mmax = MB = 1, MA = MC = 0.75 → 12.5/(2.5 + 2.25 + 4 + 2.25) = 1.13636
    let xs: Vec<f64> = (0..=24).map(|k| 0.5 * k as f64).collect();
    let ms: Vec<f64> = xs.iter().map(|x| x * (12.0 - x)).collect();
    let cb = cb_for_segment(&xs, &ms, 0.0, 12.0);
    assert_close(cb, 1.136_364, 1e-6, "Cb");
    // Mn = 1.13636·138 370 = 157 239 N·m
    let f = flexure(&s, &c, BendingAxis::Axis33, 12.0, cb, LRFD).unwrap();
    assert_close(f.nominal, 157_238.9, 1e-5, "Mn, Cb = 1.136");
}

#[test]
fn ltb_branches_meet_at_lr() {
    // At Lb = Lr both F2-2 and F2-3 give 0.7·Fy·Sx = 385 676 N·m for Cb = 1.
    // F2-6 is the closed-form root of F2-4 = 0.7Fy with its constants rounded
    // (1.95 and 6.76), so the elastic branch matches only to about 0.1 %.
    let s = beam();
    let c = s.classify();
    let lr = flexure(&s, &c, BendingAxis::Axis33, 0.0, 1.0, LRFD)
        .unwrap()
        .lr
        .unwrap();
    let below = flexure(&s, &c, BendingAxis::Axis33, lr * (1.0 - 1e-9), 1.0, LRFD)
        .unwrap()
        .nominal;
    let above = flexure(&s, &c, BendingAxis::Axis33, lr * (1.0 + 1e-9), 1.0, LRFD)
        .unwrap()
        .nominal;
    assert_close(below, 385_675.7, 1e-6, "inelastic at Lr");
    assert_close(above, 385_675.7, 2e-3, "elastic at Lr");
}

#[test]
fn rolled_web_shear_with_cv1_equal_one() {
    let s = beam();
    // h/tw = 44.0 ≤ 2.24·√(E/Fy) = 53.93 → G2.1(a): Cv1 = 1, φv = 1.00, Ωv = 1.50.
    // Vn = 0.6·Fy·d·tw = 0.6·345e6·0.45·0.0095 = 884 925 N
    let v = shear(&s, BendingAxis::Axis33, 8.0, LRFD);
    assert_close(v.nominal, 884_925.0, 1e-9, "Vn");
    assert_eq!((v.phi, v.cv), (1.0, 1.0));
    assert_close(v.available, 884_925.0, 1e-9, "φVn");
    // ASD: 884 925/1.50 = 589 950 N
    assert_close(
        shear(&s, BendingAxis::Axis33, 8.0, ASD).available,
        589_950.0,
        1e-9,
        "Vn/Ω",
    );
}

#[test]
fn tension_yielding_versus_rupture() {
    let s = beam();
    // Yielding: Fy·Ag = 345e6·0.010371 = 3 577 995 N; φ = 0.90 → 3 220 196 N
    let t = tension(&s, 1.0, LRFD);
    assert_close(t.pn_yield, 3_577_995.0, 1e-9, "Fy·Ag");
    assert_eq!(t.equation, "D2-1 tensile yielding");
    assert_close(t.available, 3_220_195.5, 1e-9, "φPn yielding");
    // Ae/Ag = 0.75: Fu·Ae = 450e6·0.75·0.010371 = 3 500 213 N; φ = 0.75 → 2 625 159 N < 3 220 196
    let t = tension(&s, 0.75, LRFD);
    assert_eq!(t.equation, "D2-2 tensile rupture");
    assert_close(t.available, 2_625_159.4, 1e-7, "φPn rupture");
}

/// Column: d = 300, bf = 300, tf = 20, tw = 12 mm (nonslender: 7.5 < 13.48, 21.7 < 35.9).
fn column() -> SteelSection {
    section(SectionShape::ISection {
        depth: 0.3,
        flange_width: 0.3,
        flange_thickness: 0.02,
        web_thickness: 0.012,
        root_radius: 0.0,
    })
}

#[test]
fn column_inelastic_flexural_buckling() {
    let s = column();
    let c = s.classify();
    assert!(!c.has_slender_compression_element());
    // A = 2·0.3·0.02 + 0.26·0.012 = 0.01512 m²; Iy = (2·0.02·0.3³ + 0.26·0.012³)/12 = 9.00374e-5 m⁴
    // ry = √(9.00374e-5/0.01512) = 0.077168 m; L = 4 m → Lc/r = 51.835 < 4.71√(E/Fy) = 113.4
    // Fe = π²E/(Lc/r)² = π²·200e9/2686.9 = 734.65 MPa; Fy/Fe = 0.46961
    // Fcr = 0.658^0.46961 · 345 = 0.82156·345 = 283.44 MPa (E3-2)
    // Pn = 283.44e6 · 0.01512 = 4 285 562 N; φPn = 3 857 006 N; Pn/Ω = 2 566 205 N
    let p = compression(&s, &c, 4.0, 4.0, 4.0, LRFD).unwrap();
    assert_close(p.slenderness_22, 51.8351, 1e-5, "Lc/r");
    assert_close(p.fe, 734.651e6, 1e-5, "Fe");
    assert_close(p.fcr, 283.4367e6, 1e-5, "Fcr");
    assert_close(p.nominal, 4_285_562.0, 1e-5, "Pn");
    assert_close(p.available, 3_857_006.0, 1e-5, "φPn");
    assert!(p.equation.contains("E3-2"));
    // Torsional buckling (E4-2): Fe = (π²E·Cw/Lcz² + G·J)/(Ix + Iy)
    //   = (π²·200e9·1.76473e-6/16 + 76.923e9·1.76128e-6)/(2.53176e-4 + 9.00374e-5) = 1029.1 MPa → E3 governs.
    assert_close(p.fe_torsional.unwrap(), 1029.09e6, 1e-5, "Fez");
    let p = compression(&s, &c, 4.0, 4.0, 4.0, ASD).unwrap();
    assert_close(p.available, 2_566_205.0, 1e-5, "Pn/Ω");
}

#[test]
fn column_elastic_flexural_buckling() {
    let s = column();
    let c = s.classify();
    // L = 10 m → Lc/r = 10/0.077168 = 129.59 > 113.4
    // Fe = π²·200e9/129.59² = 117.54 MPa; Fy/Fe = 2.935 > 2.25 → Fcr = 0.877·Fe = 103.09 MPa (E3-3)
    // Pn = 103.086e6·0.01512 = 1 558 664 N; φPn = 1 402 797 N
    let p = compression(&s, &c, 10.0, 10.0, 10.0, LRFD).unwrap();
    assert_close(p.slenderness_22, 129.588, 1e-5, "Lc/r");
    assert_close(p.fcr, 103.0862e6, 1e-5, "Fcr");
    assert_close(p.available, 1_402_797.0, 1e-5, "φPn");
    assert!(p.equation.contains("E3-3"));
}

#[test]
fn slender_web_i_column_effective_area() {
    // d = 600, bf = 250, tf = 20, tw = 6 mm: h/tw = 560/6 = 93.33 > λr = 1.49·24.077 = 35.875.
    let s = section(SectionShape::ISection {
        depth: 0.6,
        flange_width: 0.25,
        flange_thickness: 0.02,
        web_thickness: 0.006,
        root_radius: 0.0,
    });
    let c = s.classify();
    assert!(c.has_slender_compression_element());
    // Ag = 0.01336 m²; ry = √(5.20934e-5/0.01336) = 0.062444 m; L = 3 m → Lc/r = 48.043
    // Fe = 855.19 MPa (torsional 1087.0 MPa does not govern); Fcr = 0.658^(345/855.19)·345 = 291.40 MPa
    // Web: λ = 93.33 > λr·√(Fy/Fcr) = 35.875·√(345/291.40) = 39.04 → reduce (E7-3)
    // Fel = (c2·λr/λ)²·Fy = (1.31·35.875/93.33)²·345 = 87.47 MPa; √(Fel/Fcr) = 0.54788
    // he = h·(1 − c1·0.54788)·0.54788 = 0.56·0.90138·0.54788 = 0.27656 m
    // Ae = Ag − (h − he)·tw = 0.01336 − 0.28344·0.006 = 0.0116594 m²
    // Pn = Fcr·Ae = 291.40e6·0.0116594 = 3 397 524 N (E7-1)
    let p = compression(&s, &c, 3.0, 3.0, 3.0, LRFD).unwrap();
    assert_close(p.fcr, 291.399e6, 1e-5, "Fcr");
    assert_close(p.ae, 0.011_659_35, 1e-5, "Ae");
    assert_close(p.nominal, 3_397_524.0, 1e-5, "Pn");
    assert!(p.equation.contains("E7"));
}

#[test]
fn noncompact_web_beam_uses_f4() {
    // Same 600 mm section in flexure: h/tw = 93.33 between λpw = 90.53 and λrw = 137.24.
    let s = section(SectionShape::ISection {
        depth: 0.6,
        flange_width: 0.25,
        flange_thickness: 0.02,
        web_thickness: 0.006,
        root_radius: 0.0,
    });
    let c = s.classify();
    assert_eq!(c.flexure_33_class(), ElementClass::Noncompact);
    // Sx = 3.09714e-3, Zx = 3.3704e-3; Myc = Fy·Sx = 1 068 513 N·m; Mp = min(Fy·Zx, 1.6·Myc) = 1 162 788
    // Rpc = Mp/Myc − (Mp/Myc − 1)(λ − λpw)/(λrw − λpw) = 1.088230 − 0.088230·(2.80317/46.7097) = 1.082936
    // Fully braced: Mn = Rpc·Myc = 1 157 130 N·m (compression flange yielding)
    let f = flexure(&s, &c, BendingAxis::Axis33, 0.0, 1.0, LRFD).unwrap();
    assert_close(f.nominal, 1_157_130.3, 1e-5, "Mn");
    assert!(f.equation.starts_with("F4"));
}

#[test]
fn slender_web_beam_uses_f5() {
    // tw = 4 mm: h/tw = 140 > 137.24 → slender web.
    let s = section(SectionShape::ISection {
        depth: 0.6,
        flange_width: 0.25,
        flange_thickness: 0.02,
        web_thickness: 0.004,
        root_radius: 0.0,
    });
    let c = s.classify();
    // aw = h·tw/(bf·tf) = 0.56·0.004/(0.25·0.02) = 0.448
    // Rpg = 1 − 0.448/(1200 + 134.4)·(140 − 5.7·24.0772) = 1 − 3.3573e-4·2.7601 = 0.999073
    // Mn = Rpg·Fy·Sx = 0.999073·345e6·2.99957e-3 = 1 033 894 N·m
    let f = flexure(&s, &c, BendingAxis::Axis33, 0.0, 1.0, LRFD).unwrap();
    assert_close(f.nominal, 1_033_894.0, 1e-5, "Mn");
    assert!(f.equation.starts_with("F5"));
}

#[test]
fn rectangular_hss_compact_with_ltb() {
    // 250 × 150 × 10 mm tube. Flange b/t = (150 − 30)/10 = 12 ≤ 1.12·24.077 = 26.97;
    // web h/t = (250 − 30)/10 = 22 ≤ 2.42·24.077 = 58.27 → compact.
    let s = section(SectionShape::Tube {
        depth: 0.25,
        width: 0.15,
        flange_thickness: 0.01,
        web_thickness: 0.01,
        corner_radius: 0.0,
    });
    let c = s.classify();
    assert_eq!(c.flexure_33_class(), ElementClass::Compact);
    // Z = b·d²/4 − (b − 2t)(d − 2t)²/4 = 0.15·0.0625/4 − 0.13·0.23²/4 = 6.245e-4 → Mp = 215 452.5 N·m
    let f = flexure(&s, &c, BendingAxis::Axis33, 3.0, 1.0, LRFD).unwrap();
    assert_close(f.nominal, 215_452.5, 1e-6, "Mp");
    // ry = √(2.82033e-5/7.6e-3) = 0.060918 m; √(J·A) = √(5.94190e-5·7.6e-3) = 6.7201e-4
    // Lp = 0.13·E·ry·√(JA)/Mp = 0.13·200e9·0.060918·6.7201e-4/215 452.5 = 4.9401 m
    assert_close(f.lp.unwrap(), 4.94009, 1e-5, "Lp");
    // Lr = 2·E·ry·√(JA)/(0.7·Fy·Sx) = 2·200e9·0.060918·6.7201e-4/(0.7·345e6·5.08027e-4) = 133.47 m
    assert_close(f.lr.unwrap(), 133.4655, 1e-5, "Lr");
    // Lb = 6 m: Mn = Mp − (Mp − 0.7FySx)(6 − 4.9401)/(133.47 − 4.9401)
    //           = 215 452.5 − 92 768.0·0.0082467 = 214 687.5 N·m
    let f = flexure(&s, &c, BendingAxis::Axis33, 6.0, 1.0, LRFD).unwrap();
    assert_close(f.nominal, 214_687.5, 1e-6, "Mn (LTB)");
    // Minor axis: no LTB; Mn = Fy·Z22 = 345e6·4.345e-4 = 149 902.5 N·m
    let f = flexure(&s, &c, BendingAxis::Axis22, 6.0, 1.0, LRFD).unwrap();
    assert_close(f.nominal, 149_902.5, 1e-6, "Mn22");
}

#[test]
fn rectangular_hss_corner_radius() {
    // 250 × 150 × 10 mm tube as above with an outside corner radius of 2t.
    let tube = |r: f64| {
        section(SectionShape::Tube {
            depth: 0.25,
            width: 0.15,
            flange_thickness: 0.01,
            web_thickness: 0.01,
            corner_radius: r,
        })
    };
    let (sq, rd) = (tube(0.0), tube(0.02));
    // B4.1(b): the flat widths stay B − 3t, independent of the radius, so the
    // classification is the same.
    let (cs, cr) = (sq.classify(), rd.classify());
    for (a, b) in cs.flexure_33.iter().zip(&cr.flexure_33) {
        assert_eq!((a.ratio, a.class), (b.ratio, b.class));
    }
    // The radius enters through the section properties: ro = 20, ri = 10 mm,
    // Z33 = Zo − Zi of the two rounded rectangles (core closed form) and
    // Mp = Fy·Z33 (F7-1), below the square-cornered 215 452.5 N·m.
    assert_eq!(rd.props, SectionShape::Tube {
        depth: 0.25,
        width: 0.15,
        flange_thickness: 0.01,
        web_thickness: 0.01,
        corner_radius: 0.02,
    }
    .properties());
    let f = flexure(&rd, &cr, BendingAxis::Axis33, 3.0, 1.0, LRFD).unwrap();
    assert_close(f.nominal, 345.0e6 * rd.props.z33, 1e-12, "Mp");
    // By hand: each outer corner removes 0.02·(0.125² − 0.105²)/2 − (0.105·π·0.02²/4
    // + 0.02³/3) = 1.0347e-5 m³ of Z/4, each inner corner (ri = 0.01, yc = 0.105)
    // 2.4200e-6: Z33 = 6.245e-4 − 4·1.0347e-5 + 4·2.4200e-6 = 5.9279e-4 m³,
    // Mp = 345e6·5.9279e-4 = 204 514 N·m (5.1 % below the square corners).
    assert_close(f.nominal, 204_514.0, 1e-4, "Mp rounded");
    // Square corners: unchanged.
    let f = flexure(&sq, &cs, BendingAxis::Axis33, 3.0, 1.0, LRFD).unwrap();
    assert_close(f.nominal, 215_452.5, 1e-6, "Mp square");
}

#[test]
fn rectangular_hss_noncompact_flange() {
    // 200 × 200 × 6 mm: b/t = (200 − 18)/6 = 30.333, between 26.97 and 1.40·24.077 = 33.71.
    let s = section(SectionShape::Tube {
        depth: 0.2,
        width: 0.2,
        flange_thickness: 0.006,
        web_thickness: 0.006,
        corner_radius: 0.0,
    });
    let c = s.classify();
    assert_eq!(c.flexure_33[0].class, ElementClass::Noncompact);
    // Mp = 345e6·3.38832e-4 = 116 897.0; My = 345e6·2.92335e-4 = 100 855.5
    // Mn = Mp − (Mp − My)·(3.57·(b/t)·√(Fy/E) − 4.0) = 116 897.0 − 16 041.6·0.497621 = 108 914.4 N·m (F7-2)
    let f = flexure(&s, &c, BendingAxis::Axis33, 4.0, 1.0, LRFD).unwrap();
    assert_close(f.nominal, 108_914.4, 1e-6, "Mn");
    assert_eq!(f.lp, None, "square tube: no LTB");
}

#[test]
fn rectangular_hss_slender_flange() {
    // 200 × 200 × 5 mm: b/t = 185/5 = 37 > 33.71 → slender.
    let s = section(SectionShape::Tube {
        depth: 0.2,
        width: 0.2,
        flange_thickness: 0.005,
        web_thickness: 0.005,
        corner_radius: 0.0,
    });
    let c = s.classify();
    assert_eq!(c.flexure_33[0].class, ElementClass::Slender);
    // be = 1.92·t·√(E/Fy)·[1 − 0.38/(b/t)·√(E/Fy)] = 1.92·0.005·24.0772·(1 − 0.24728) = 0.173985 m
    // Removed strip 0.185 − 0.173985 = 0.011015 m × 5 mm = 5.5077e-5 m² at 0.0975 m from the axis.
    // Neutral axis shift = 5.5077e-5·0.0975/(3.9e-3 − 5.5077e-5) = 1.39666e-3 m
    // Ieff = 2.47325e-5 − (0.011015·0.005³/12 + 5.5077e-5·0.0975²) − 3.84492e-3·1.39666e-3² = 2.42013e-5 m⁴
    // Se = Ieff/(0.1 + 1.39666e-3) = 2.38680e-4 m³ → Mn = Fy·Se = 82 344.4 N·m (F7-3)
    let f = flexure(&s, &c, BendingAxis::Axis33, 4.0, 1.0, LRFD).unwrap();
    assert_close(f.nominal, 82_344.44, 1e-6, "Mn");
}

#[test]
fn round_hss_compression() {
    // D = 219, t = 8 mm: D/t = 27.375 ≤ 0.11E/Fy = 63.77 → nonslender.
    let s = section(SectionShape::Pipe {
        diameter: 0.219,
        thickness: 0.008,
    });
    let c = s.classify();
    assert!(!c.has_slender_compression_element());
    // A = π(0.1095² − 0.1015²) = 5.30301e-3 m²; I = π(0.1095⁴ − 0.1015⁴)/4 = 2.95543e-5 m⁴
    // r = 0.074653 m; L = 5 m → Lc/r = 66.976; Fe = π²E/66.976² = 440.04 MPa
    // Fcr = 0.658^(345/440.04)·345 = 248.49 MPa; Pn = 248.487e6·5.30301e-3 = 1 317 728 N
    // φPn = 1 185 955 N
    let p = compression(&s, &c, 5.0, 5.0, 5.0, LRFD).unwrap();
    assert_close(p.fcr, 248.4869e6, 1e-5, "Fcr");
    assert_close(p.available, 1_185_955.0, 1e-5, "φPn");
    assert_eq!(p.fe_torsional, None);
}

#[test]
fn slender_round_hss_compression() {
    // D = 500, t = 6 mm: D/t = 83.33 between 0.11E/Fy = 63.77 and 0.45E/Fy = 260.9.
    let s = section(SectionShape::Pipe {
        diameter: 0.5,
        thickness: 0.006,
    });
    let c = s.classify();
    assert!(c.has_slender_compression_element());
    // Ae = [0.038·E/(Fy·D/t) + 2/3]·Ag = (0.038·579.71/83.33 + 0.66667)·9.31168e-3
    //    = 0.93102·9.31168e-3 = 8.66931e-3 m² (E7-7)
    // L = 5 m → Lc/r = 5/0.174668 = 28.626; Fe = 2408.9 MPa; Fcr = 0.658^0.14322·345 = 324.93 MPa
    // Pn = 324.927e6·8.66931e-3 = 2 816 891 N
    let p = compression(&s, &c, 5.0, 5.0, 5.0, LRFD).unwrap();
    assert_close(p.ae, 8.669_31e-3, 1e-5, "Ae");
    assert_close(p.nominal, 2_816_891.0, 1e-5, "Pn");
}

#[test]
fn round_hss_flexure_compact() {
    // D/t = 27.375 ≤ 0.07E/Fy = 40.58 → compact: Mn = Fy·Z,
    // Z = 4/3·(0.1095³ − 0.1015³) = 4/3·(1.312932e-3 − 1.045678e-3) = 3.56339e-4 → Mn = 122 937 N·m
    let s = section(SectionShape::Pipe {
        diameter: 0.219,
        thickness: 0.008,
    });
    let c = s.classify();
    let f = flexure(&s, &c, BendingAxis::Axis33, 5.0, 1.0, LRFD).unwrap();
    assert_close(f.nominal, 122_936.8, 1e-5, "Mn");
}

#[test]
fn channel_flexural_torsional_buckling_is_below_its_components() {
    let s = section(SectionShape::Channel {
        depth: 0.2,
        flange_width: 0.075,
        flange_thickness: 0.011,
        web_thickness: 0.008,
        root_radius: 0.0,
    });
    let c = s.classify();
    let p = compression(&s, &c, 3.0, 3.0, 3.0, LRFD).unwrap();
    let ft = p.fe_torsional.unwrap();
    // E4-5 combines flexure about the symmetry axis (local 3) with torsion; the
    // coupled value lies below the uncoupled flexural one.
    assert!(ft < p.fe_33, "{ft} vs {}", p.fe_33);
    assert!(p.fe <= p.fe_22.min(ft));
}
