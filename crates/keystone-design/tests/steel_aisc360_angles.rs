//! AISC 360-16 single angles, tees and double angles against hand
//! calculations. E = 200 GPa, ν = 0.3 (G = 76.923 GPa), Fy = 345 MPa,
//! Fu = 450 MPa, √(E/Fy) = 24.0772. Sections are plate models without fillets.

use keystone_core::*;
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

/// L 100×100×10.
fn l100() -> SteelSection {
    section(SectionShape::Angle { depth: 0.1, width: 0.1, flange_thickness: 0.01, web_thickness: 0.01, root_radius: 0.0 })
}

/// Tee 200 deep, flange 200×16, stem `tw`.
fn tee(tw: f64) -> SteelSection {
    section(SectionShape::Tee { depth: 0.2, flange_width: 0.2, flange_thickness: 0.016, web_thickness: tw, root_radius: 0.0 })
}

/// 2L 100×100×10 with a 10 mm gap.
fn double_angle() -> SteelSection {
    section(SectionShape::DoubleAngle {
        depth: 0.1,
        width: 0.1,
        flange_thickness: 0.01,
        web_thickness: 0.01,
        separation: 0.01,
        root_radius: 0.0,
    })
}

fn positive() -> MomentSense {
    MomentSense { at_point: Some(true), segment_positive: true, segment_negative: false }
}

fn negative() -> MomentSense {
    MomentSense { at_point: Some(false), segment_positive: false, segment_negative: true }
}

#[test]
fn angle_tension_with_shear_lag() {
    // Ag = 0.1·0.01 + 0.09·0.01 = 0.0019 m².
    // Yielding: φ·Fy·Ag = 0.9·345e6·0.0019 = 589.95 kN (D2-1).
    // Rupture: An/Ag = 0.85, U = 0.80 → Ae = 0.8·0.85·0.0019 = 1.292e-3 m²;
    // φ·Fu·Ae = 0.75·450e6·1.292e-3 = 436.05 kN (D2-2, D3-1) governs.
    let s = l100();
    assert_close(s.area(), 0.0019, 1e-12, "Ag");
    let t = tension_with_shear_lag(&s, 0.85, 0.8, LRFD);
    assert_close(t.pn_yield * 0.9, 589_950.0, 1e-9, "φPn yield");
    assert_close(t.available, 436_050.0, 1e-9, "φPn rupture");
    assert_eq!(t.equation, "D2-2 tensile rupture");
}

#[test]
fn angle_classification() {
    // Legs b/t = 10 ≤ 0.45·24.0772 = 10.835 (Table B4.1a case 3): nonslender.
    // Flexure (case 12): λp = 0.54·24.0772 = 13.002 → compact.
    let c = l100().classify();
    assert_eq!(c.compression.len(), 2);
    assert!(c.compression.iter().all(|e| e.class == ElementClass::Nonslender));
    assert_close(c.compression[0].lambda_r, 10.8347, 1e-5, "λr leg");
    assert_close(c.flexure_33[0].lambda_p.unwrap(), 13.0017, 1e-5, "λp leg");
    assert_eq!(c.flexure_33_class(), ElementClass::Compact);
    // A thinner angle, L 100×100×6: b/t = 16.7 > 10.83 → slender (E7).
    let thin = section(SectionShape::Angle { depth: 0.1, width: 0.1, flange_thickness: 0.006, web_thickness: 0.006, root_radius: 0.0 });
    assert!(thin.classify().has_slender_compression_element());
}

#[test]
fn angle_compression_e5_planar_truss() {
    // L 100×100×10, L = 2.5 m between work points, connected through the leg
    // along axis 2. Geometric axis parallel to that leg: I22 = 1.80004e-6 m⁴,
    // ra = √(I22/A) = √(1.80004e-6/0.0019) = 0.030780 m.
    // L/ra = 2.5/0.030780 = 81.222 > 80 → E5-2: Lc/r = 32 + 1.25·81.222 = 133.528.
    // Fe = π²·200e9/133.528² = 110.710 MPa; Fy/Fe = 3.1163 > 2.25 →
    // Fcr = 0.877·Fe = 97.092 MPa (E3-3); Pn = 97.092e6·0.0019 = 184.476 kN;
    // φPn = 166.028 kN. b/t = 10 ≤ 0.71·24.0772 = 17.09: no FTB (E4/E5).
    let s = l100();
    let class = s.classify();
    let member = AngleMember { length: 2.5, mode: AngleCompression::PlanarTruss, leg: AngleLeg::Vertical, connectors: None };
    let c = compression_of_member(&s, &class, 2.5, 2.5, 2.5, LRFD, member).unwrap();
    assert_close(c.slenderness_22, 133.528, 1e-5, "E5-2 Lc/r");
    assert_close(c.fe, 110.7098e6, 1e-5, "Fe");
    assert_close(c.fcr, 97.0925e6, 1e-5, "Fcr");
    assert_close(c.available, 166_028.1, 1e-5, "φPn");
    assert!(c.fe_torsional.is_none());
    assert!(c.equation.starts_with("E5 flexural buckling"), "{}", c.equation);
    // The principal-axis approach of plain `compression` uses rz instead:
    // rz = √(7.34254e-7/0.0019) = 0.019658, Lc/rz = 127.17 → a smaller strength
    // than E5 for this short member is not guaranteed; just check it is E3.
    let general = compression(&s, &class, 2.5, 2.5, 2.5, LRFD).unwrap();
    assert_close(general.slenderness_22, 2.5 / 0.019_658_32, 1e-5, "Lc/rz");
    assert!(general.equation.starts_with("E3"));
}

#[test]
fn tee_compression_flexural_torsional_e4() {
    // Tee d = 200, bf = 200, tf = 16, tw = 12 mm; Lc33 = Lc22 = Lcz = 3 m.
    // A = 0.2·0.016 + 0.184·0.012 = 5.408e-3 m²; ȳ (from the stem tip) = 0.151172 m;
    // I33 = 1.93629e-5, I22 = 1.06932e-5 m⁴; J = (0.2·0.016³ + 0.192·0.012³)/3 = 3.83659e-7 m⁴.
    // Elements: flange 6.25 ≤ 13.48, stem 16.67 ≤ 0.75·24.0772 = 18.06: nonslender.
    // Fe33 = π²E/(3/0.059837)² = 785.27 MPa; Fe22 = π²E/(3/0.044467)² = 433.67 MPa.
    // yo = 0.2 − 0.008 − 0.151172 = 0.040828 m; ro² = yo² + (I33 + I22)/A = 7.22465e-3 m²;
    // H = 1 − yo²/ro² = 0.769268; Fez = G·J/(A·ro²) = 755.35 MPa (Cw omitted).
    // E4-5: Fe = (Fe22 + Fez)/(2H)·[1 − √(1 − 4·Fe22·Fez·H/(Fe22 + Fez)²)] = 358.776 MPa.
    // Fy/Fe = 0.96160 → Fcr = 0.658^0.96160·345 = 230.688 MPa;
    // Pn = 230.688e6·5.408e-3 = 1247.56 kN; φPn = 1122.80 kN.
    let s = tee(0.012);
    let class = s.classify();
    assert!(!class.has_slender_compression_element());
    let c = compression(&s, &class, 3.0, 3.0, 3.0, LRFD).unwrap();
    assert_close(c.fe_33, 785.272e6, 1e-5, "Fe33");
    assert_close(c.fe_22, 433.667e6, 1e-5, "Fe22");
    assert_close(c.fe_torsional.unwrap(), 358.776e6, 1e-5, "Fe (E4-5)");
    assert_close(c.fcr, 230.688e6, 1e-5, "Fcr");
    assert_close(c.available, 1_122_803.7, 1e-5, "φPn");
    assert!(c.equation.starts_with("E4 flexural-torsional"), "{}", c.equation);
}

#[test]
fn tee_flexure_stem_in_tension() {
    // Tee d = 200, bf = 200, tf = 16, tw = 8 mm, Lb = 3 m, positive M3
    // (flange in compression, stem in tension).
    // A = 4.672e-3 m², ȳ = 0.160493 m, I33 = 1.43035e-5 m⁴, I22 = 1.06745e-5 m⁴,
    // J = (0.2·0.016³ + 0.192·0.008³)/3 = 3.05835e-7 m⁴.
    // S to the stem tip = I33/ȳ = 8.91219e-5 m³ (= Sx), My = Fy·Sx = 30.747 kN·m.
    // Z33 = 1.57292e-4 m³ (PNA 11.7 mm below the flange top): Fy·Z = 54.266 kN·m,
    // 1.6My = 49.195 kN·m → Mp = 49.195 kN·m (F9-2).
    // Lp = 1.76·ry·√(E/Fy) = 1.76·0.047799·24.0772 = 2.02554 m (F9-8);
    // Lr = 1.95(E/Fy)·√(Iy·J)/Sx·√(2.36(Fy/E)·d·Sx/J + 1) = 25.4923 m (F9-9).
    // Lp < Lb ≤ Lr: Mn = Mp − (Mp − My)(Lb − Lp)/(Lr − Lp) = 48.4292 kN·m (F9-6).
    // Flange bf/2tf = 6.25 ≤ λp = 9.149: no FLB. φMn = 43.586 kN·m.
    let s = tee(0.008);
    let class = s.classify();
    let f = flexure_for(&s, &class, BendingAxis::Axis33, 3.0, 1.0, LRFD, positive()).unwrap();
    assert_close(f.mp, 49_195.31, 1e-5, "Mp");
    assert_close(f.lp.unwrap(), 2.025_540, 1e-5, "Lp");
    assert_close(f.lr.unwrap(), 25.492_31, 1e-5, "Lr");
    assert_close(f.nominal, 48_429.25, 1e-5, "Mn");
    assert_close(f.available, 43_586.32, 1e-5, "φMn");
    assert_eq!(f.equation, "F9-6 LTB (inelastic)");
}

#[test]
fn tee_flexure_stem_in_compression() {
    // Same tee, negative M3 (stem in compression), Lb = 3 m.
    // Yielding: Mp = My = 30.747 kN·m (F9-4).
    // LTB (F9.2(b)): B = −2.3·(d/Lb)·√(Iy/J) = −2.3·(0.2/3)·√(1.06745e-5/3.05835e-7) = −0.905873;
    // Mcr = 1.95·E/Lb·√(Iy·J)·(B + √(1 + B²)) = 104.155 kN·m → Mn = min(Mcr, My) = My (F9-13).
    // Stem local buckling: d/tw = 25, 0.84·24.0772 = 20.22 < 25 ≤ 1.52·24.0772 = 36.60:
    // Fcr = (1.43 − 0.515·25·√(345/200000))·345 = 308.865 MPa (F9-18);
    // Mn = Fcr·Sx = 308.865e6·8.91219e-5 = 27.5267 kN·m (F9-16) governs; φMn = 24.774 kN·m.
    let s = tee(0.008);
    let class = s.classify();
    let f = flexure_for(&s, &class, BendingAxis::Axis33, 3.0, 1.0, LRFD, negative()).unwrap();
    assert_close(f.mp, 30_747.07, 1e-5, "Mp = My");
    assert_close(f.nominal, 27_526.66, 1e-5, "Mn");
    assert_close(f.available, 24_773.99, 1e-5, "φMn");
    assert_eq!(f.equation, "F9-16 stem local buckling");
    // Unknown sense: the weaker (stem in compression) governs.
    let either = flexure(&s, &class, BendingAxis::Axis33, 3.0, 1.0, LRFD).unwrap();
    assert_eq!(either.nominal, f.nominal);
}

#[test]
fn double_angle_compression() {
    // 2L 100×100×10, 10 mm apart (outstanding legs at +2): Lc33 = 1.5 m,
    // Lc22 = Lcz = 3 m.
    // A = 3.8e-3 m², ȳ = 0.071316 m, I33 = 3.60009e-6 m⁴, I22 = 7.91167e-6 m⁴,
    // J = 2·(0.095 + 0.095)·0.01³/3 = 1.26667e-7 m⁴. Legs b/t = 10 ≤ 10.83 (case 3).
    // Fe33 = π²E/(1.5/0.030780)² = 831.14 MPa; Fe22 = π²E/(3/0.045629)² = 456.64 MPa;
    // yo = 0.1 − 0.005 − 0.071316 = 0.023684 m; ro² = 3.59035e-3 m²; H = 0.843764;
    // Fez = G·J/(A·ro²) = 714.16 MPa; E4-5: Fe = 385.812 MPa.
    // Fy/Fe = 0.894218 → Fcr = 0.658^0.894218·345 = 237.287 MPa;
    // Pn = 901.689 kN; φPn = 811.520 kN. (E6 connector spacing not checked.)
    let s = double_angle();
    let class = s.classify();
    assert!(!class.has_slender_compression_element());
    let c = compression(&s, &class, 1.5, 3.0, 3.0, LRFD).unwrap();
    assert_close(c.fe_33, 831.145e6, 1e-5, "Fe33");
    assert_close(c.fe_22, 456.638e6, 1e-5, "Fe22");
    assert_close(c.fe_torsional.unwrap(), 385.812e6, 1e-5, "Fe (E4-5)");
    assert_close(c.fcr, 237.287e6, 1e-5, "Fcr");
    assert_close(c.available, 811_520.5, 1e-5, "φPn");
}

#[test]
fn single_angle_flexure_about_principal_axes() {
    // L 100×100×10: principal axes at 45°, Iw = 2.86583e-6, Iz = 7.34254e-7 m⁴,
    // rz = 0.0196583 m. Farthest corner from w (the axis of symmetry) is a leg
    // tip outer corner at 0.1/√2 = 0.070711 m: Sw = 4.05288e-5 m³,
    // My = 13.9824 kN·m, yielding 1.5My = 20.9736 kN·m (F10-1).
    // F10-4 with βw = 0, Lb = 2 m, Cb = 1, t = 0.01:
    // Mcr = 9·E·A·rz·t·Cb/(8·Lb) = 9·200e9·0.0019·0.0196583·0.01/16 = 42.0196 kN·m.
    // My/Mcr = 0.332759 ≤ 1 → Mn = (1.92 − 1.17·√0.332759)·My = 17.4092 kN·m (F10-2).
    // Legs compact (10 ≤ 13.0): no leg local buckling. φMn = 15.6683 kN·m.
    let s = l100();
    let class = s.classify();
    let ax = angle_axes(&s).unwrap();
    assert_close(ax.iw, 2.865_833e-6, 1e-6, "Iw");
    assert_close(ax.iz, 7.342_544e-7, 1e-6, "Iz");
    let f = flexure_for(&s, &class, BendingAxis::Axis33, 2.0, 1.0, LRFD, positive()).unwrap();
    assert_close(f.mp, 20_973.6, 1e-4, "1.5My");
    assert_close(f.nominal, 17_409.2, 1e-4, "Mn (F10-2)");
    assert_eq!(f.equation, "F10-2 LTB (inelastic)");
    // Minor axis: heel 2·z̄/√2 = 0.040566 m from z → Sz = 1.81003e-5 m³,
    // My = 6.2446 kN·m, Mn = 1.5My = 9.3669 kN·m (no LTB, compact legs).
    let z = flexure_for(&s, &class, BendingAxis::Axis22, 2.0, 1.0, LRFD, negative()).unwrap();
    assert_close(z.nominal, 9_366.9, 1e-4, "Mn,z");
}

#[test]
fn single_angle_h2_interaction() {
    // Axial compression with bending about w only (Mz = 0): H2 adds the axial
    // and flexural terms at the compressed tip: Pr/Pc + Mrw/Mcw.
    // Pr = −50 kN, Pc = 166.028 kN → 0.301154; Mw = 3 kN·m, Mcw = 15.6683 kN·m
    // → 0.191470; H2 = 0.492624 (H1-1a would give 0.301154 + 8/9·0.19147 = 0.47135).
    let s = l100();
    let r = h2_interaction(&s, -50.0e3, 166_028.1, 3.0e3, 15_668.3, 0.0, 9_366.9);
    assert_close(r.axial, 0.301_154, 1e-5, "Pr/Pc");
    assert_close(r.flexure_33, 0.191_470, 1e-5, "Mrw/Mcw");
    assert_close(r.ratio, 0.492_624, 1e-5, "H2");
    assert_eq!(r.equation, "H2-1");
}

#[test]
fn shear_g3_of_legs_and_stems() {
    // Angle leg along 2: b/t = 10 ≤ 1.10·√(1.2·E/Fy) = 29.0 → Cv2 = 1;
    // Vn = 0.6·Fy·b·t = 0.6·345e6·0.1·0.01 = 207 kN (G3-1), φVn = 186.3 kN.
    let v = shear(&l100(), BendingAxis::Axis33, 3.0, LRFD);
    assert_close(v.available, 186_300.0, 1e-9, "angle φVn");
    // Tee stem: 0.6·Fy·d·tw = 0.6·345e6·0.2·0.008 = 331.2 kN (d/tw = 25 ≤ 29.0).
    let v = shear(&tee(0.008), BendingAxis::Axis33, 3.0, LRFD);
    assert_close(v.nominal, 331_200.0, 1e-9, "tee Vn");
    // Double angle flange legs (shear along 3): 2·0.6·Fy·b·t = 414 kN.
    let v = shear(&double_angle(), BendingAxis::Axis22, 3.0, LRFD);
    assert_close(v.nominal, 414_000.0, 1e-9, "2L Vn");
}

/// A pin-ended brace of L 100×100×10 (2.5 m) in a planar truss-like model,
/// checked end to end, and a tee beam with the trace at any station.
#[test]
fn angle_brace_and_tee_beam_end_to_end() {
    let mut m = Model::new("angles");
    let steel = m.materials.insert(steel());
    let angle = m.sections.insert(FrameSection::new(
        "L100",
        steel,
        SectionShape::Angle { depth: 0.1, width: 0.1, flange_thickness: 0.01, web_thickness: 0.01, root_radius: 0.0 },
    ));
    let teesec = m.sections.insert(FrameSection::new(
        "T200",
        steel,
        SectionShape::Tee { depth: 0.2, flange_width: 0.2, flange_thickness: 0.016, web_thickness: 0.008, root_radius: 0.0 },
    ));
    // Brace along X with pinned ends and 100 kN compression.
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([2.5, 0.0, 0.0]);
    m.joints[a].restraint = [true, true, true, true, false, false];
    m.joints[b].restraint = [false, true, true, true, false, false];
    let brace = m.add_frame(a, b, angle);
    // Simply supported tee beam, 4 m, 6 kN/m down (local 2 up: flange on top).
    let c = m.add_joint([0.0, 5.0, 0.0]);
    let d = m.add_joint([4.0, 5.0, 0.0]);
    m.joints[c].restraint = [true, true, true, true, false, false];
    m.joints[d].restraint = [false, true, true, false, false, false];
    let beam = m.add_frame(c, d, teesec);
    let (pat, case) = m.add_pattern_with_case("LOAD", PatternType::Dead, 0.0);
    m.add_joint_load(pat, b, [-100.0e3, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.add_frame_load(pat, beam, FrameLoadKind::uniform(LoadDirection::Gravity, 6.0e3));
    let r = keystone_solver::analyze(&m).unwrap();
    let source = ResultSource::Case(case);
    let mut settings = SteelDesignSettings::default();
    settings.defaults.unbraced_length_ratio_ltb = 1.0;
    let checks = check_model(&m, &r, &[source], &settings);
    let by = |f| checks.iter().find(|c| c.frame == f).unwrap();

    // Brace: 100 kN / 166.028 kN = 0.60231 ≥ 0.2; no moment → H2 = Pr/Pc.
    let br = by(brace);
    assert_eq!(br.status, CheckStatus::Pass, "{:?}", br.notes);
    assert_close(br.ratio, 100.0e3 / 166_028.1, 1e-4, "brace ratio");
    assert_eq!(br.governing.as_ref().unwrap().equation, "H2-1");

    // Tee: Mmax = 6·4²/8 = 12 kN·m positive (stem in tension), Lb = 4 m:
    // Mn by F9-6 with Lb = 4 m: 49.1953 − (49.1953 − 30.7471)·(4 − 2.02554)/(25.4923 − 2.02554)
    // = 47.6431 kN·m; Cb is not used by F9. φMn = 42.8788 kN·m → ratio 12/42.8788 = 0.27986.
    let tb = by(beam);
    assert_eq!(tb.status, CheckStatus::Pass);
    assert_close(tb.ratio, 12.0e3 / 42_878.8, 1e-4, "tee ratio");
    let g = tb.governing.as_ref().unwrap();
    let trace = trace_frame_at(&m, beam, &r, g.source, g.side, g.station_index, settings.params_for(beam)).unwrap();
    assert_eq!(Some(&trace), tb.trace.as_ref());
    assert!(trace.steps().any(|s| matches!(s, keystone_design::common::trace::TraceStep::Value { clause, .. } if clause == "F9-6")));
    // Trace at the support (no moment): it still renders.
    assert!(trace_frame_at(&m, beam, &r, g.source, g.side, 0, settings.params_for(beam)).is_some());
}

/// With the direct analysis method the checks take K = 1 whatever the K
/// factors of the parameters.
#[test]
fn direct_analysis_uses_k_equal_one() {
    let mut m = Model::new("dam");
    let steel = m.materials.insert(steel());
    let sec = m.sections.insert(FrameSection::new(
        "W",
        steel,
        SectionShape::ISection { depth: 0.3, flange_width: 0.2, flange_thickness: 0.015, web_thickness: 0.01, root_radius: 0.0 },
    ));
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([0.0, 0.0, 4.0]);
    m.joints[a].restraint = [true; 6];
    let col = m.add_frame(a, b, sec);
    let (gravity, case) = m.add_pattern_with_case("GRAV", PatternType::Dead, 0.0);
    m.add_joint_load(gravity, b, [1.0e3, 0.0, -200.0e3, 0.0, 0.0, 0.0]);
    m.options.p_delta = Some(PDeltaOptions {
        loads: vec![PatternFactor { pattern: gravity, factor: 1.0 }],
        direct_analysis: Some(DirectAnalysis::default()),
        ..Default::default()
    });
    if let LoadCaseKind::LinearStatic { use_pdelta, .. } = &mut m.cases[case].kind {
        *use_pdelta = true;
    }
    let r = keystone_solver::analyze(&m).unwrap();
    let mut settings = SteelDesignSettings::default();
    settings.defaults.k33 = 2.0;
    settings.defaults.k22 = 2.0;
    let c = check_frame(&m, col, &r, &[ResultSource::Case(case)], &settings.defaults);
    let comp = &c.capacity.as_ref().unwrap_or_else(|| panic!("{:?} {:?}", c.status, c.notes)).compression;
    assert_close(comp.lc33, 4.0, 1e-12, "Lc33 with K = 1");
    assert_close(comp.lc22, 4.0, 1e-12, "Lc22 with K = 1");
    assert!(c.notes.iter().any(|n| n.contains("K = 1")));
    let trace = c.trace.as_ref().unwrap();
    assert!(trace.steps().any(|s| matches!(s, keystone_design::common::trace::TraceStep::Note(n) if n.contains("Direct analysis"))));
    // Without the method the K factors apply.
    m.options.p_delta.as_mut().unwrap().direct_analysis = None;
    let r = keystone_solver::analyze(&m).unwrap();
    let c = check_frame(&m, col, &r, &[ResultSource::Case(case)], &settings.defaults);
    assert_close(c.capacity.as_ref().unwrap().compression.lc33, 8.0, 1e-12, "Lc33 with K = 2");
}
