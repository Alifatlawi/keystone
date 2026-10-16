//! AISC 360-22: hand calculations of every clause that changed from 360-16,
//! each with the 360-22 value and, where it differs, the 360-16 value
//! (sources: ANSI/AISC 360-22, August 1, 2022; AISC's "Comparison of
//! ANSI/AISC 360-22 to ANSI/AISC 360-16"), and clauses that did not change
//! giving identical numbers in both editions.
//!
//! Made-up sections use E = 200 GPa, ν = 0.3, Fy = 345 MPa, Fu = 450 MPa;
//! √(E/Fy) = 24.0772. Properties come from the Keystone shapes (no fillets).

use keystone_core::{Material, SectionShape};
use keystone_design::common::trace::{TraceSection, TraceStep};
use keystone_design::steel::aisc360::compression::cross_section_strength;
use keystone_design::steel::aisc360::shear_lag::{HssGusset, hss_gusset_shear_lag};
use keystone_design::steel::aisc360::Spec;
use keystone_design::steel::aisc360_22::{self as a22, BracingOffset};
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

const LRFD: DesignMethod = DesignMethod::Lrfd;

fn symbols(s: &TraceSection) -> Vec<&str> {
    s.steps
        .iter()
        .filter_map(|st| match st {
            TraceStep::Value { symbol, .. } => Some(symbol.as_str()),
            _ => None,
        })
        .collect()
}

fn clauses(s: &TraceSection) -> Vec<&str> {
    s.steps
        .iter()
        .filter_map(|st| match st {
            TraceStep::Value { clause, .. } => Some(clause.as_str()),
            _ => None,
        })
        .collect()
}

fn text(s: &TraceSection) -> String {
    s.steps
        .iter()
        .map(|st| match st {
            TraceStep::Value { title, symbol, expression, .. } => format!("{title} {symbol} {expression}"),
            TraceStep::Note(n) => n.clone(),
            TraceStep::Check { title, symbol, .. } => format!("{title} {symbol}"),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The 450 mm test beam: d = 450, bf = 200, tf = 16, tw = 9.5 mm.
fn beam() -> SteelSection {
    section(SectionShape::ISection { depth: 0.45, flange_width: 0.2, flange_thickness: 0.016, web_thickness: 0.0095, root_radius: 0.0 })
}

// ---------------------------------------------------------------------------
// Chapter E
// ---------------------------------------------------------------------------

#[test]
fn chapter_e_values_are_unchanged_and_the_stress_is_called_fn() {
    // E3/E4/E7 have the same equations in both editions: identical strengths
    // for every shape family, flexural and torsional modes.
    let shapes = [
        SectionShape::ISection { depth: 0.45, flange_width: 0.2, flange_thickness: 0.016, web_thickness: 0.0095, root_radius: 0.0 },
        SectionShape::Channel { depth: 0.2, flange_width: 0.075, flange_thickness: 0.011, web_thickness: 0.008, root_radius: 0.0 },
        SectionShape::Tube { depth: 0.3, width: 0.2, flange_thickness: 0.004, web_thickness: 0.004, corner_radius: 0.008 },
        SectionShape::Pipe { diameter: 0.2, thickness: 0.003 },
        SectionShape::Angle { depth: 0.1, width: 0.1, flange_thickness: 0.006, web_thickness: 0.006, root_radius: 0.0 },
        SectionShape::Tee { depth: 0.15, flange_width: 0.15, flange_thickness: 0.01, web_thickness: 0.006, root_radius: 0.0 },
    ];
    for shape in shapes {
        let s = section(shape.clone());
        let c = s.classify();
        for (l33, l22, lz) in [(3.0, 3.0, 3.0), (8.0, 2.0, 8.0), (0.0, 0.0, 0.0)] {
            let v16 = compression(&s, &c, l33, l22, lz, LRFD).unwrap();
            let v22 = a22::compression(&s, &c, l33, l22, lz, LRFD).unwrap();
            assert_eq!(v16, v22, "{shape:?} {l33} {l22} {lz}");
        }
    }
    // The trace names the stress Fn (360-22) instead of Fcr (360-16).
    let s = beam();
    let c = s.classify();
    let mut t16 = TraceSection::default();
    let mut t22 = TraceSection::default();
    compression_traced(&s, &c, 8.0, 8.0, 8.0, LRFD, &mut t16).unwrap();
    a22::compression_traced(&s, &c, 8.0, 8.0, 8.0, LRFD, BracingOffset::default(), &mut t22).unwrap();
    assert!(symbols(&t16).contains(&"Fcr") && !symbols(&t16).contains(&"Fn"));
    assert!(symbols(&t22).contains(&"Fn") && !symbols(&t22).contains(&"Fcr"), "{}", text(&t22));
    assert!(text(&t22).contains("Nominal stress, elastic buckling") && !text(&t22).contains("Critical stress"));
    assert!(text(&t22).contains("{Fn}·{Ae}"));
}

#[test]
fn e4d_minor_axis_bracing_offset_from_the_shear_centre() {
    // 450 beam: A = 0.010371 m², I33 = 3.59325e-4, I22 = 2.13632e-5 m⁴,
    // J = 6.70167e-7 m⁴, ho = d − tf = 0.434 m, G = E/2.6 = 76.923 GPa.
    // Girts on one flange, ya = d/2 = 0.225 m, Lc22 = 1 m (girt spacing),
    // Lcz = 6 m between points braced against twist, Lc33 = 6 m.
    // ro² = (I33 + I22)/A + ya² = 0.036707 + 0.050625 = 0.087332 m²   (E4-11)
    // Fe = [π²E·I22/Lcz²·(ho²/4 + ya²) + GJ]/(A·ro²)
    //    = [1.171367e6·(0.047089 + 0.050625) + 51 551]/(0.010371·0.087332)
    //    = 166 010/9.05721e-4 = 183.29 MPa                              (E4-10)
    // Fe33 = π²E/(6/0.186137)² = 1900 MPa and Fe22 = 4066 MPa do not govern.
    // Fy/Fe = 1.8823 ≤ 2.25 → Fn = 0.658^1.8823·345 = 156.92 MPa       (E3-2)
    // The slender web (h/tw = 44 > 35.875) is fully effective at Fn:
    // 35.875·√(345/156.92) = 53.19 ≥ 44 → Ae = Ag.
    // Pn = 156.92e6·0.010371 = 1 627 403 N; φPn = 1 464 663 N.
    let s = beam();
    let c = s.classify();
    let ya = BracingOffset { ya: 0.225, xa: 0.0 };
    let p = a22::compression_braced(&s, &c, 6.0, 1.0, 6.0, LRFD, ya).unwrap();
    assert_close(p.fe_torsional.unwrap(), 183.291e6, 1e-5, "Fe (E4-10)");
    assert_close(p.fcr, 156.919e6, 1e-5, "Fn");
    assert_close(p.available, 1_464_662.5, 1e-5, "φPn");
    assert!(p.equation.starts_with("E4(d) torsional buckling"), "{}", p.equation);
    // Without the offset (twisting about the shear centre, E4-2):
    // Fe = (π²E·Cw/Lcz² + GJ)/(I33 + I22) = 280.31 MPa, Fn = 206.11 MPa,
    // φPn = 0.9·206.11e6·0.010371 = 1 923 785 N. 360-16 has no E4(d), so this
    // is also its value for the braced column: the offset lowers φPn by 24 %.
    let p0 = a22::compression(&s, &c, 6.0, 1.0, 6.0, LRFD).unwrap();
    assert_close(p0.fe_torsional.unwrap(), 280.308e6, 1e-5, "Fe (E4-2)");
    assert_close(p0.available, 1_923_785.0, 1e-5, "φPn without offset");
    assert_eq!(compression(&s, &c, 6.0, 1.0, 6.0, LRFD).unwrap(), p0);
    // With ya = 0 E4-10 reduces to E4-2 exactly (Cw = I22·ho²/4).
    let p00 = a22::compression_braced(&s, &c, 6.0, 1.0, 6.0, LRFD, BracingOffset::default()).unwrap();
    assert_eq!(p00, p0);
    // The trace cites E4-10 and E4-11.
    let mut t = TraceSection::default();
    a22::compression_traced(&s, &c, 6.0, 1.0, 6.0, LRFD, ya, &mut t).unwrap();
    assert!(clauses(&t).contains(&"E4-10") && clauses(&t).contains(&"E4-11"), "{:?}", clauses(&t));
}

#[test]
fn e4e_major_axis_bracing_offset_and_e4f_scope() {
    // xa = 0.1 m (bracing at a flange tip side), Lcz = 6 m:
    // ro² = 0.036707 + 0.01 = 0.046707 m²                                (E4-11)
    // Fe = [π²E·I22/Lcz²·(ho²/4 + I33/I22·xa²) + GJ]/(A·ro²)
    //    = [1.171367e6·(0.047089 + 16.8197·0.01) + 51 551]/(0.010371·0.046707)
    //    = 627.03 MPa                                                     (E4-12)
    // Lc22 = 6 m governs then: Fe22 = π²E/(6/0.045386)² = 112.94 MPa.
    let s = beam();
    let c = s.classify();
    let xa = BracingOffset { ya: 0.0, xa: 0.1 };
    let p = a22::compression_braced(&s, &c, 1.0, 6.0, 6.0, LRFD, xa).unwrap();
    assert_close(p.fe_torsional.unwrap(), 627.029e6, 1e-5, "Fe (E4-12)");
    assert!(p.equation.starts_with("E3 flexural buckling"), "{}", p.equation);
    // E4(f): offsets about both axes, or a shape other than a doubly symmetric
    // I, need an elastic buckling analysis: not supported.
    let both = BracingOffset { ya: 0.225, xa: 0.1 };
    assert!(a22::compression_braced(&s, &c, 6.0, 1.0, 6.0, LRFD, both).unwrap_err().contains("E4(f)"));
    let channel = section(SectionShape::Channel { depth: 0.2, flange_width: 0.075, flange_thickness: 0.011, web_thickness: 0.008, root_radius: 0.0 });
    let cc = channel.classify();
    assert!(a22::compression_braced(&channel, &cc, 3.0, 1.0, 3.0, LRFD, xa).unwrap_err().contains("E4(f)"));
    // Closed sections are not prone to torsional buckling: the offset is not used.
    let tube = section(SectionShape::Tube { depth: 0.3, width: 0.2, flange_thickness: 0.008, web_thickness: 0.008, corner_radius: 0.0 });
    let tc = tube.classify();
    assert_eq!(
        a22::compression_braced(&tube, &tc, 3.0, 3.0, 3.0, LRFD, xa).unwrap(),
        a22::compression(&tube, &tc, 3.0, 3.0, 3.0, LRFD).unwrap()
    );
}

#[test]
fn c2_3_cross_section_strength_of_a_slender_element_section() {
    // 450 beam, web h/tw = 44 > λr = 1.49·24.0772 = 35.875 (slender in
    // compression). Ae of E7 at Fn = Fy:
    // Fel = (1.31·35.875/44)²·345 = 393.586 MPa                         (E7-5)
    // he = 0.418·(1 − 0.18·√(393.586/345))·√(393.586/345) = 0.360628 m  (E7-3)
    // Ae = 0.010371 − (0.418 − 0.360628)·0.0095 = 0.00982597 m²
    // Pns = Fy·Ae = 3 389 959 N (Fy·Ag = 3 577 995 N).
    let s = beam();
    assert_close(cross_section_strength(&s, &s.classify()).unwrap(), 3_389_958.9, 1e-6, "Pns");
    // A nonslender section: Pns = Fy·Ag.
    let col = section(SectionShape::ISection { depth: 0.3, flange_width: 0.3, flange_thickness: 0.019, web_thickness: 0.011, root_radius: 0.0 });
    assert_close(cross_section_strength(&col, &col.classify()).unwrap(), 345e6 * col.area(), 1e-12, "Pns = FyAg");
}

// ---------------------------------------------------------------------------
// Chapter F
// ---------------------------------------------------------------------------

#[test]
fn f6_4_coefficient_is_0_70() {
    // d = 300, bf = 400, tf = 8, tw = 6 mm: λf = bf/2tf = 25 > λr = 24.077,
    // slender flanges in minor-axis bending.
    // I22 = 2·tf·bf³/12 + (d − 2tf)·tw³/12 = 8.53384e-5 m⁴, S22 = I22/(bf/2) = 4.26692e-4 m³
    // Z22 = 2·tf·bf²/4 + (d − 2tf)·tw²/4 = 6.42556e-4 m³ → Mn,Y = Fy·Z22 = 221 682 N·m
    // 360-22: Fcr = 0.70·E/λf² = 224.0 MPa → Mn = 224e6·4.26692e-4 = 95 579 N·m (F6-3)
    // 360-16: Fcr = 0.69·E/λf² = 220.8 MPa → Mn = 94 214 N·m (1.45 % lower)
    let s = section(SectionShape::ISection { depth: 0.3, flange_width: 0.4, flange_thickness: 0.008, web_thickness: 0.006, root_radius: 0.0 });
    let c = s.classify();
    assert_close(s.props.s22, 4.26692e-4, 1e-5, "S22");
    let f22 = a22::flexure(&s, &c, BendingAxis::Axis22, 0.0, 1.0, LRFD).unwrap();
    let f16 = flexure(&s, &c, BendingAxis::Axis22, 0.0, 1.0, LRFD).unwrap();
    assert_close(f22.nominal, 95_579.06, 1e-5, "Mn 360-22");
    assert_close(f16.nominal, 94_213.64, 1e-5, "Mn 360-16");
    assert_eq!(f22.equation, "F6-3 flange local buckling");
    let mut t = TraceSection::default();
    a22::flexure_traced(&s, &c, BendingAxis::Axis22, 0.0, 1.0, LRFD, &mut t).unwrap();
    assert!(text(&t).contains("0.70·{E}/{λf}²"), "{}", text(&t));
}

#[test]
fn f7_2_and_f7_6_interpolate_between_the_limits() {
    // Rectangular HSS 400 × 200 × 6 mm, square corners, bending about axis 3.
    // A = 0.007056 m², S33 = 7.57799e-4, Z33 = 9.24432e-4 m³
    // Mp = 318 929 N·m, My = 261 441 N·m
    // Flange b/t = (200 − 18)/6 = 30.333, λp = 26.966, λr = 33.708 (noncompact)
    // Web h/t = (400 − 18)/6 = 63.667, λp = 58.267, λr = 137.240 (noncompact)
    // 360-22 F7-2: Mp − (Mp − My)·(30.333 − 26.966)/(33.708 − 26.966) = 290 218 N·m
    // 360-16 F7-2: Mp − (Mp − My)·(3.57·30.333·√(Fy/E) − 4.0)      = 290 322 N·m
    // 360-22 F7-6: Mp − (Mp − My)·(63.667 − 58.267)/(137.240 − 58.267) = 314 998 N·m
    // 360-16 F7-6: Mp − (Mp − My)·(0.305·63.667·√(Fy/E) − 0.738)     = 314 991 N·m
    // Flange local buckling governs: 290 218 (22) vs 290 322 (16), −0.036 %.
    let s = section(SectionShape::Tube { depth: 0.4, width: 0.2, flange_thickness: 0.006, web_thickness: 0.006, corner_radius: 0.0 });
    let c = s.classify();
    assert_close(s.props.z33, 9.24432e-4, 1e-6, "Z33");
    assert_close(s.props.s33, 7.57799e-4, 1e-6, "S33");
    let f22 = a22::flexure(&s, &c, BendingAxis::Axis33, 0.0, 1.0, LRFD).unwrap();
    let f16 = flexure(&s, &c, BendingAxis::Axis33, 0.0, 1.0, LRFD).unwrap();
    assert_close(f22.nominal, 290_218.18, 1e-6, "Mn FLB 360-22");
    assert_close(f16.nominal, 290_321.65, 1e-6, "Mn FLB 360-16");
    assert_eq!(f22.equation, "F7-2 flange local buckling");
    let mut t22 = TraceSection::default();
    a22::flexure_traced(&s, &c, BendingAxis::Axis33, 0.0, 1.0, LRFD, &mut t22).unwrap();
    let wlb = |t: &TraceSection| {
        t.steps
            .iter()
            .find_map(|st| match st {
                TraceStep::Value { symbol, value, .. } if symbol == "Mn,WLB" => Some(*value),
                _ => None,
            })
            .unwrap()
    };
    assert_close(wlb(&t22), 314_998.19, 1e-6, "Mn WLB 360-22");
    let mut t16 = TraceSection::default();
    flexure_traced(&s, &c, BendingAxis::Axis33, 0.0, 1.0, LRFD, &mut t16).unwrap();
    assert_close(wlb(&t16), 314_990.87, 1e-6, "Mn WLB 360-16");
}

#[test]
fn f7_3c_slender_web_without_flange_local_buckling() {
    // Rectangular HSS 900 × 200 × 6 mm (a box-like section): web h/t =
    // (900 − 18)/6 = 147 > λr = 137.24 (slender), flange b/t = 30.333 (noncompact).
    // 360-22 F7.3(c): aw = 2·h·tw/(b·tf) = 2·0.882·0.006/(0.182·0.006) = 9.6923 (≤ 10)
    // Rpg = 1 − 9.6923/(1200 + 300·9.6923)·(147 − 5.7·24.0772) = 0.976970   (F5-6)
    // S33 = 2.621724e-3 m³ → Mn = Rpg·Fy·S = 0.976970·904 495 = 883 665 N·m (F7-7)
    // (F7-2 gives 1 045 540 N·m, Mp = 1 186 259 N·m.)
    // 360-16 has the extra compression flange local buckling state with
    // kc = 4 (F7-8/F7-9); Keystone does not support slender webs there.
    let s = section(SectionShape::Tube { depth: 0.9, width: 0.2, flange_thickness: 0.006, web_thickness: 0.006, corner_radius: 0.0 });
    let c = s.classify();
    assert_eq!(c.flexure_33[1].class, ElementClass::Slender);
    let f22 = a22::flexure(&s, &c, BendingAxis::Axis33, 0.0, 1.0, LRFD).unwrap();
    assert_close(f22.nominal, 883_664.76, 1e-6, "Mn 360-22");
    assert_eq!(f22.equation, "F7-7 web local buckling");
    assert!(flexure(&s, &c, BendingAxis::Axis33, 0.0, 1.0, LRFD).unwrap_err().contains("slender web"));
    // Slender webs with slender flanges are not addressed by 360-22.
    let s = section(SectionShape::Tube { depth: 0.9, width: 0.4, flange_thickness: 0.006, web_thickness: 0.006, corner_radius: 0.0 });
    assert!(a22::flexure(&s, &s.classify(), BendingAxis::Axis33, 0.0, 1.0, LRFD).unwrap_err().contains("not addressed"));
}

#[test]
fn f7_4_and_f11_follow_the_2022_equation_numbers() {
    // Same LTB values, renumbered: 360-22 F7-8 (inelastic), F7-10 (Lp), F7-11 (Lr).
    let s = section(SectionShape::Tube { depth: 0.4, width: 0.1, flange_thickness: 0.008, web_thickness: 0.008, corner_radius: 0.0 });
    let c = s.classify();
    let f16 = flexure(&s, &c, BendingAxis::Axis33, 20.0, 1.0, LRFD).unwrap();
    let f22 = a22::flexure(&s, &c, BendingAxis::Axis33, 20.0, 1.0, LRFD).unwrap();
    assert_eq!((f16.lp, f16.lr), (f22.lp, f22.lr));
    assert!(f16.equation.contains("LTB"), "{}", f16.equation);
    assert_eq!(f16.nominal, f22.nominal);
    assert_eq!(f16.equation.replace("F7-10", "F7-8").replace("F7-11", "F7-9"), f22.equation);
    let mut t = TraceSection::default();
    a22::flexure_traced(&s, &c, BendingAxis::Axis33, 20.0, 1.0, LRFD, &mut t).unwrap();
    assert!(clauses(&t).contains(&"F7-10") && clauses(&t).contains(&"F7-11") && !clauses(&t).contains(&"F7-12"));

    // F11 rectangular bar 100 × 20 mm about axis 3: Z = b·d²/4 = 5e-5 m³ = 1.5·S,
    // so the 360-22 cap 1.5FySx (F11-1) equals Mp: Mn,Y = 17 250 N·m in both.
    // Lb = 1 m: Lb·d/t² = 250 between 0.08E/Fy = 46.4 and 1.9E/Fy = 1101.4:
    // Mn = (1.52 − 0.274·250·345/200 000)·Fy·S = 16 121.13 N·m
    // (360-22 F11-3, 360-16 F11-2).
    let bar = section(SectionShape::Rectangle { depth: 0.1, width: 0.02 });
    let bc = bar.classify();
    let b16 = flexure(&bar, &bc, BendingAxis::Axis33, 1.0, 1.0, LRFD).unwrap();
    let b22 = a22::flexure(&bar, &bc, BendingAxis::Axis33, 1.0, 1.0, LRFD).unwrap();
    assert_close(b22.nominal, 16_121.13, 1e-6, "Mn bar");
    assert_eq!(b16.nominal, b22.nominal);
    assert_eq!((b16.equation, b22.equation), ("F11-2 LTB (inelastic)", "F11-3 LTB (inelastic)"));
    // Round bar d = 50 mm: Z = d³/6 = 2.08333e-5 > 1.6·S = 1.96350e-5 m³ →
    // Mn = 1.6·Fy·S = 6 774.06 N·m (360-22 F11-2 for rounds; 360-16 F11-1).
    let rod = section(SectionShape::Circle { diameter: 0.05 });
    let rc = rod.classify();
    let r16 = flexure(&rod, &rc, BendingAxis::Axis33, 3.0, 1.0, LRFD).unwrap();
    let r22 = a22::flexure(&rod, &rc, BendingAxis::Axis33, 3.0, 1.0, LRFD).unwrap();
    assert_close(r22.nominal, 6_774.06, 1e-6, "Mn rod");
    assert_eq!(r16.nominal, r22.nominal);
    assert_eq!((r16.equation, r22.equation), ("F11-1 yielding", "F11-2 yielding"));
}

#[test]
fn unchanged_clauses_give_the_same_numbers() {
    // F2 to F5, F8 to F10, G and the unchanged parts of F6/F7: identical values.
    let shapes = [
        SectionShape::ISection { depth: 0.45, flange_width: 0.2, flange_thickness: 0.016, web_thickness: 0.0095, root_radius: 0.0 },
        SectionShape::ISection { depth: 0.3, flange_width: 0.3, flange_thickness: 0.010, web_thickness: 0.006, root_radius: 0.0 },
        SectionShape::Channel { depth: 0.2, flange_width: 0.075, flange_thickness: 0.011, web_thickness: 0.008, root_radius: 0.0 },
        // Compact walls: b/t = (300 − 36)/12 = 22 < 26.97 (F7-2 and F7-6 do not apply).
        SectionShape::Tube { depth: 0.3, width: 0.3, flange_thickness: 0.012, web_thickness: 0.012, corner_radius: 0.024 },
        SectionShape::Pipe { diameter: 0.3, thickness: 0.004 },
        SectionShape::Angle { depth: 0.1, width: 0.075, flange_thickness: 0.008, web_thickness: 0.008, root_radius: 0.0 },
        SectionShape::Tee { depth: 0.15, flange_width: 0.15, flange_thickness: 0.01, web_thickness: 0.008, root_radius: 0.0 },
        SectionShape::DoubleAngle { depth: 0.1, width: 0.1, flange_thickness: 0.008, web_thickness: 0.008, separation: 0.01, root_radius: 0.0 },
    ];
    for shape in shapes {
        let s = section(shape.clone());
        let c = s.classify();
        for axis in [BendingAxis::Axis33, BendingAxis::Axis22] {
            for lb in [0.0, 2.0, 6.0, 12.0] {
                let f16 = flexure(&s, &c, axis, lb, 1.14, LRFD);
                let f22 = a22::flexure(&s, &c, axis, lb, 1.14, LRFD);
                assert_eq!(f16, f22, "{shape:?} {axis:?} {lb}");
            }
            assert_eq!(shear(&s, axis, 4.0, LRFD), a22::shear(&s, axis, 4.0, LRFD), "{shape:?}");
        }
        assert_eq!(tension_with_shear_lag(&s, 0.85, 0.9, LRFD), a22::tension(&s, 0.85, 0.9, LRFD));
    }
    // H1 interaction is the same function (H1.1 changed definitions only).
}

// ---------------------------------------------------------------------------
// Chapter D, Table D3.1 (HSS)
// ---------------------------------------------------------------------------

#[test]
fn table_d3_1_hss_gusset_cases() {
    let l = 0.2;
    // Round HSS D = 168.3 mm, t = 7.1 mm, gusset tp = 12 mm, l = 200 mm.
    // 360-16 Case 5: D ≤ l < 1.3D = 218.8 mm → x̄ = D/π = 53.572 mm,
    //   U = 1 − 53.572/200 = 0.732142
    let round = HssGusset::RoundSingle { d: 0.1683, t: 0.0071, tp: 0.012 };
    let u16 = hss_gusset_shear_lag(Spec::V16, round, l).unwrap();
    assert_close(u16.u, 0.732_142_2, 1e-6, "U 360-16 round");
    // 360-22 Case 5: R = (D − t)/2 = 80.6 mm, θ = π/2 − asin(tp/2R) = 1.496286 rad,
    //   x̄ = R·sinθ/θ − tp/2 = 53.717 − 6 = 47.717 mm,
    //   U = [1 + (47.717/200)^3.2]^−10 = 0.903525
    let u22 = a22::hss_shear_lag(round, l).unwrap();
    assert_close(u22.x_bar.unwrap(), 0.047_717_26, 1e-6, "x̄ 360-22 round");
    assert_close(u22.u, 0.903_524_5, 1e-6, "U 360-22 round");
    // 360-16 needs l ≥ D; 360-22 has no length limit.
    assert!(hss_gusset_shear_lag(Spec::V16, round, 0.1).is_err());
    assert!(a22::hss_shear_lag(round, 0.1).is_ok());

    // Rectangular HSS B = 200 (90° to the gusset), H = 300 mm (in its plane),
    // t = 8 mm, l = 350 mm.
    // 360-16 Case 6, single gusset: x̄ = (B² + 2BH)/(4(B + H)) = 80 mm, U = 0.771429
    // 360-22 Case 5: b = B/2 = 100 mm,
    //   x̄ = b − (2b² + tH − 2t²)/(2H + 4b − 4t) = 100 − 22.272/0.968 = 76.992 mm, U = 0.780024
    let single = HssGusset::RectangularSingle { h: 0.3, b: 0.2, t: 0.008, tp: 0.012 };
    assert_close(hss_gusset_shear_lag(Spec::V16, single, 0.35).unwrap().u, 0.771_428_6, 1e-6, "U 360-16 rect single");
    assert_close(a22::hss_shear_lag(single, 0.35).unwrap().u, 0.780_023_6, 1e-6, "U 360-22 rect single");
    // Two side gussets.
    // 360-16 Case 6: x̄ = B²/(4(B + H)) = 20 mm, U = 1 − 20/350 = 0.942857
    // 360-22 Case 6: UB = 3l²/(3l² + B²) = 0.901840, UH = 3l²/(3l² + H²) = 0.803279,
    //   U = (B·UB + H·UH)/(H + B) = 0.842703
    let two = HssGusset::RectangularTwoSide { h: 0.3, b: 0.2 };
    assert_close(hss_gusset_shear_lag(Spec::V16, two, 0.35).unwrap().u, 0.942_857_1, 1e-6, "U 360-16 two side");
    let u = a22::hss_shear_lag(two, 0.35).unwrap();
    assert_close(u.u, 0.842_703_4, 1e-6, "U 360-22 two side");
    assert_eq!(u.case, "Table D3.1 Case 6");
}

// ---------------------------------------------------------------------------
// AISC Design Examples v16.0 (companion to the 16th Edition Manual, which
// follows AISC 360-22): member examples reproduced with the Manual's
// tabulated properties. US units converted to SI.
// ---------------------------------------------------------------------------

const KSI: f64 = 6.894_757_293_168e6;
const IN: f64 = 0.0254;
const KIP: f64 = 4_448.221_615_26;

/// A W-shape with the dimensions of AISC Manual Table 1-1 and its tabulated
/// A, Ix, Iy, Sx, Zx, J, with E = 29 000 ksi, G = 11 200 ksi and Fy = 50 ksi.
#[allow(clippy::too_many_arguments)]
fn w_shape(d: f64, bf: f64, tf: f64, tw: f64, a: f64, ix: f64, iy: f64, sx: f64, zx: f64, j: f64) -> SteelSection {
    let shape = SectionShape::ISection { depth: d * IN, flange_width: bf * IN, flange_thickness: tf * IN, web_thickness: tw * IN, root_radius: 0.0 };
    let mut s = SteelSection::new(&shape, &Material::steel("A992", 50.0 * KSI, 65.0 * KSI)).unwrap();
    s.e = 29_000.0 * KSI;
    s.g = 11_200.0 * KSI;
    s.props.area = a * IN.powi(2);
    s.props.i33 = ix * IN.powi(4);
    s.props.i22 = iy * IN.powi(4);
    s.props.s33 = sx * IN.powi(3);
    s.props.z33 = zx * IN.powi(3);
    s.props.torsion = j * IN.powi(4);
    s
}

#[test]
fn design_example_e1d_w14x90_column() {
    // AISC Design Examples v16.0, Example E.1D (p. E-10 to E-12): W14×90,
    // ASTM A992, Lcx = 30 ft, Lcy = Lcz = 15 ft. Manual: Ag = 26.5 in²,
    // rx = 6.14 in, ry = 3.70 in (Ix = 999 in⁴, Iy = 362 in⁴), J = 4.06 in⁴,
    // Cw = 16 000 in⁶.
    // Lcx/rx = 360/6.14 = 58.6 governs; Fe = π²·29 000/58.6² = 83.3 ksi (E3-4)
    // Fn = 0.658^(50/83.3)·50 = 38.9 ksi (E3-2); Pn = 38.9·26.5 = 1 030 kips (E3-1)
    // φcPn = 927 kips, Pn/Ωc = 617 kips (the example's results).
    let mut s = w_shape(14.0, 14.5, 0.710, 0.440, 26.5, 26.5 * 6.14 * 6.14, 26.5 * 3.70 * 3.70, 143.0, 157.0, 4.06);
    s.cw = 16_000.0 * IN.powi(6);
    let c = s.classify();
    let (lx, ly) = (30.0 * 12.0 * IN, 15.0 * 12.0 * IN);
    let p = a22::compression(&s, &c, lx, ly, ly, LRFD).unwrap();
    assert_close(p.fe, 83.26 * KSI, 1e-3, "Fe");
    assert_close(p.fcr, 38.89 * KSI, 1e-3, "Fn");
    assert_close(p.nominal / KIP, 1030.0, 1e-3, "Pn");
    assert_close(p.available / KIP, 927.0, 1e-3, "φcPn");
    let asd = a22::compression(&s, &c, lx, ly, ly, DesignMethod::Asd).unwrap();
    assert_close(asd.available / KIP, 617.0, 1e-3, "Pn/Ωc");
    assert!(p.equation.starts_with("E3 flexural buckling (E3-2"), "{}", p.equation);
    // The same in 360-16 (chapter E equations unchanged).
    assert_eq!(compression(&s, &c, lx, ly, ly, LRFD).unwrap(), p);
}

#[test]
fn design_example_f1_3b_w18x50_beam() {
    // AISC Design Examples v16.0, Example F.1-3B (p. F-14, F-15): W18×50,
    // ASTM A992, braced at the ends and midspan, Lb = 17.5 ft, Cb = 1.30.
    // Manual: Sx = 88.9 in³, Zx = 101 in³, Iy = 40.1 in⁴, J = 1.24 in⁴,
    // Cw = 3 040 in⁶ (rts = 1.98 in), ho = 17.4 in, Lr = 16.9 ft < Lb.
    // Fcr = Cb·π²E/(Lb/rts)²·√(1 + 0.078·Jc/(Sx·ho)·(Lb/rts)²) = 43.2 ksi (F2-4)
    // Mn = Fcr·Sx = 3 840 kip-in ≤ Mp = 5 050 kip-in (F2-3)
    // φbMn = 288 kip-ft, Mn/Ωb = 192 kip-ft.
    // Keystone takes ho = d − tf = 17.43 in from the dimensions (17.4 tabulated).
    let mut s = w_shape(18.0, 7.50, 0.570, 0.355, 14.7, 800.0, 40.1, 88.9, 101.0, 1.24);
    s.cw = 3_040.0 * IN.powi(6);
    let c = s.classify();
    let lb = 17.5 * 12.0 * IN;
    let f = a22::flexure(&s, &c, BendingAxis::Axis33, lb, 1.30, LRFD).unwrap();
    assert_eq!(f.equation, "F2-3 LTB (elastic)");
    // Lr = 16.96 ft with ho = 17.43 in and rts = 1.982 in (Manual Table 3-2: 16.9 ft).
    assert_close(f.lr.unwrap() / (12.0 * IN), 16.9, 4e-3, "Lr");
    assert_close(f.nominal / (KIP * IN), 3_840.0, 1e-3, "Mn");
    assert_close(f.available / (KIP * 12.0 * IN), 288.0, 1e-3, "φbMn");
    let asd = a22::flexure(&s, &c, BendingAxis::Axis33, lb, 1.30, DesignMethod::Asd).unwrap();
    assert_close(asd.available / (KIP * 12.0 * IN), 192.0, 2e-3, "Mn/Ωb");
    assert_eq!(flexure(&s, &c, BendingAxis::Axis33, lb, 1.30, LRFD).unwrap(), f);
}

#[test]
fn design_example_f7b_hss_with_noncompact_flanges() {
    // AISC Design Examples v16.0, Example F.7B (p. F-34 to F-36):
    // HSS10×6×3/16, ASTM A500 Gr. C (Fy = 50 ksi), design wall 0.174 in,
    // Ag = 5.37 in², Zx = 18.0 in³, Sx = 14.9 in³, ry = 2.52 in, J = 73.8 in⁴,
    // b/t = 31.5, h/t = 54.5 (compact web), simple span 21 ft, Cb = 1.14.
    // F7-2 (360-22): Mn = 900 − (900 − 50·14.9)·(31.5 − 27.0)/(33.7 − 27.0)
    //   = 796 kip-in = 66.3 kip-ft; φbMn = 59.7 kip-ft, Mn/Ωb = 39.7 kip-ft.
    // Lp = 210 in, Lr = 5 580 in; LTB gives 1 020 > Mp = 900 kip-in.
    // 360-16 F7-2 with 3.57/4.0 gives 796.6 kip-in (+0.04 %).
    let t = 0.174 * IN;
    let shape = SectionShape::Tube { depth: 10.0 * IN, width: 6.0 * IN, flange_thickness: t, web_thickness: t, corner_radius: 2.0 * t };
    let mut s = SteelSection::new(&shape, &Material::steel("A500 Gr. C", 50.0 * KSI, 62.0 * KSI)).unwrap();
    s.e = 29_000.0 * KSI;
    s.g = 11_200.0 * KSI;
    s.props.area = 5.37 * IN.powi(2);
    s.props.i33 = 74.6 * IN.powi(4);
    s.props.i22 = 5.37 * 2.52 * 2.52 * IN.powi(4);
    s.props.s33 = 14.9 * IN.powi(3);
    s.props.z33 = 18.0 * IN.powi(3);
    s.props.torsion = 73.8 * IN.powi(4);
    let c = s.classify();
    assert_close(c.flexure_33[0].ratio, 31.48, 1e-3, "b/t");
    let lb = 21.0 * 12.0 * IN;
    let f = a22::flexure(&s, &c, BendingAxis::Axis33, lb, 1.14, LRFD).unwrap();
    assert_eq!(f.equation, "F7-2 flange local buckling");
    assert_close(f.nominal / (KIP * IN), 796.3, 1e-3, "Mn");
    assert_close(f.available / (KIP * 12.0 * IN), 59.7, 1e-3, "φbMn");
    assert_close(f.lp.unwrap() / IN, 210.0, 1e-3, "Lp");
    assert_close(f.lr.unwrap() / IN, 5_580.0, 1e-3, "Lr");
    let asd = a22::flexure(&s, &c, BendingAxis::Axis33, lb, 1.14, DesignMethod::Asd).unwrap();
    assert_close(asd.available / (KIP * 12.0 * IN), 39.7, 1e-3, "Mn/Ωb");
    let f16 = flexure(&s, &c, BendingAxis::Axis33, lb, 1.14, LRFD).unwrap();
    assert_close(f16.nominal / (KIP * IN), 796.63, 1e-4, "Mn 360-16");
}

#[test]
fn design_example_f13_round_bar() {
    // AISC Design Examples v16.0, Example F.13 (p. F-63, F-64): round bar
    // d = 1.00 in, Fy = 50 ksi. Z = d³/6 = 0.167 in³ > 1.6·S, S = 0.0982 in³:
    // Mn = 1.6·Fy·S = 7.86 kip-in (F11-2 of 360-22); no LTB for rounds (F11.2(a)).
    // φbMn = 0.590 kip-ft (the example rounds Mn to 0.655 kip-ft first).
    let mut s = SteelSection::new(&SectionShape::Circle { diameter: IN }, &Material::steel("A36", 50.0 * KSI, 65.0 * KSI)).unwrap();
    s.e = 29_000.0 * KSI;
    let c = s.classify();
    let f = a22::flexure(&s, &c, BendingAxis::Axis33, 5.0, 1.0, LRFD).unwrap();
    assert_eq!(f.equation, "F11-2 yielding");
    assert_close(f.nominal / (KIP * IN), 7.854, 1e-4, "Mn");
    assert_close(f.available / (KIP * 12.0 * IN), 0.589, 1e-3, "φbMn");
}

#[test]
fn design_example_i13_constrained_axis_torsional_buckling() {
    // AISC Design Examples v16.0, Example I.13 (p. I-128 to I-131): W21×50
    // collector beam, lateral bracing by the slab at the top flange,
    // ya = d/2 = 10.4 in, xa = 0, Lcz = Lcx = 45 ft. Manual: A = 14.7 in²,
    // rx = 8.18 in, ry = 1.30 in, Iy = 24.9 in⁴, J = 1.14 in⁴, ho = 20.3 in.
    // ro² = 8.18² + 1.30² + 10.4² = 177 in² (E4-11)
    // Fez = [π²·29 000·24.9/540²·(20.3²/4 + 10.4²) + 11 200·1.14]/(14.7·177) = 6.89 ksi (E4-10)
    // Fy/Fe = 7.26 > 2.25 → Fn = 0.877·6.89 = 6.04 ksi (E3-3); the slender web
    // is fully effective at Fn; Pn = 6.04·14.7 = 88.8 kips, φcPn = 79.9 kips,
    // Pn/Ωc = 53.2 kips. (Strong-axis flexural buckling: φPn = 455 kips.)
    // Keystone takes ho = d − tf = 20.265 in (20.3 tabulated): Fez = 6.897 ksi.
    let s = w_shape(20.8, 6.53, 0.535, 0.380, 14.7, 14.7 * 8.18 * 8.18, 24.9, 94.5, 110.0, 1.14);
    let c = s.classify();
    let l = 45.0 * 12.0 * IN;
    let slab = BracingOffset { ya: 10.4 * IN, xa: 0.0 };
    // The slab braces the beam laterally all along: no minor-axis flexural buckling.
    let p = a22::compression_braced(&s, &c, l, 0.0, l, LRFD, slab).unwrap();
    assert_close(p.fe_torsional.unwrap() / KSI, 6.897, 1e-3, "Fez");
    assert!(p.equation.starts_with("E4(d)"), "{}", p.equation);
    assert_close(p.fcr / KSI, 6.0485, 1e-3, "Fn");
    assert_close(p.ae, 14.7 * IN * IN, 1e-9, "Ae = Ag");
    assert_close(p.nominal / KIP, 88.8, 2e-3, "Pn");
    assert_close(p.available / KIP, 79.9, 2e-3, "φcPn");
    let asd = a22::compression_braced(&s, &c, l, 0.0, l, DesignMethod::Asd, slab).unwrap();
    assert_close(asd.available / KIP, 53.2, 2e-3, "Pn/Ωc");
}
