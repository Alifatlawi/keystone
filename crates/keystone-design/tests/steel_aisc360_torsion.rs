//! AISC 360 H3 torsion against the AISC Design Examples v16.0 (Companion to
//! the Steel Construction Manual, Vol. 1): H.5A (rectangular HSS torsional
//! strength), H.5B (round HSS), H.5C (rectangular HSS, combined torsion and
//! flexure, H3-6) and H.6 (W-shape torsional strength, the stresses of AISC
//! Design Guide 9, Appendix B Case 3).

use keystone_core::{FrameLoadKind, LoadDirection, Material, SectionShape, templates};
use keystone_design::*;

const IN: f64 = 0.0254;
const KSI: f64 = 6.894_757e6;
const KIP: f64 = 4_448.221_6;
const KIP_IN: f64 = KIP * IN;

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!((actual - expected).abs() <= rel * expected.abs(), "{what}: got {actual}, expected {expected} (rel. tol {rel})");
}

/// ASTM A500 Grade C / A992 with the AISC elastic constants E = 29,000 ksi,
/// G = 11,200 ksi.
fn aisc_steel() -> Material {
    let mut m = Material::steel("Fy 50", 50.0 * KSI, 65.0 * KSI);
    m.e = 29_000.0 * KSI;
    m.nu = 29_000.0 / (2.0 * 11_200.0) - 1.0;
    m
}

#[test]
fn h5a_rectangular_hss_torsional_strength() {
    // HSS6×4×1/4, t = 0.233 in. Published: C = 10.1 in.³, h/t = 22.8 ≤ 59.0 →
    // Fcr = 0.6Fy = 30.0 ksi (H3-3), Tn = 303 kip-in., φTn = 273, Tn/Ω = 181.
    let t = 0.233 * IN;
    let shape = SectionShape::Tube { depth: 6.0 * IN, width: 4.0 * IN, flange_thickness: t, web_thickness: t, corner_radius: 2.0 * t };
    let sec = SteelSection::new(&shape, &aisc_steel()).unwrap();
    let lrfd = hss_torsional_strength(&sec, 3.0, DesignMethod::Lrfd).unwrap();
    // C = 2·0.233·(3.767·5.767 − 2.25·(4 − π)·0.233²) = 10.074 in.³ (Manual 10.1).
    assert_close(lrfd.c / IN.powi(3), 10.1, 0.005, "C");
    assert_close(lrfd.fcr / KSI, 30.0, 1e-12, "Fcr");
    assert_eq!(lrfd.equation, "H3-3");
    assert_close(lrfd.nominal / KIP_IN, 303.0, 0.005, "Tn");
    assert_close(lrfd.available / KIP_IN, 273.0, 0.005, "φTn");
    let asd = hss_torsional_strength(&sec, 3.0, DesignMethod::Asd).unwrap();
    assert_close(asd.available / KIP_IN, 181.0, 0.005, "Tn/Ω");
}

#[test]
fn h5b_round_hss_torsional_strength() {
    // HSS5.000×0.250, t = 0.233 in., 14 ft long. Published: D/t = 21.5,
    // Fcr = max(133 ksi (H3-2a), 175 ksi (H3-2b)) capped at 0.6Fy = 30.0 ksi,
    // C = 7.95 in.³, Tn = 239 kip-in., φTn = 215, Tn/Ω = 143.
    let shape = SectionShape::Pipe { diameter: 5.0 * IN, thickness: 0.233 * IN };
    let sec = SteelSection::new(&shape, &aisc_steel()).unwrap();
    let mut trace = keystone_design::common::trace::CheckTrace::new("H.5B");
    let lrfd = hss_torsional_strength_traced(&sec, 14.0 * 12.0 * IN, DesignMethod::Lrfd, trace.section("H3.1")).unwrap();
    let value = |symbol: &str| {
        trace
            .steps()
            .find_map(|s| match s {
                keystone_design::common::trace::TraceStep::Value { symbol: s, value, .. } if s == symbol => Some(*value),
                _ => None,
            })
            .unwrap()
    };
    assert_close(value("Fcr,a") / KSI, 133.0, 0.005, "H3-2a");
    assert_close(value("Fcr,b") / KSI, 175.0, 0.005, "H3-2b");
    assert_close(lrfd.fcr / KSI, 30.0, 1e-12, "Fcr capped at 0.6Fy");
    assert_close(lrfd.c / IN.powi(3), 7.95, 0.005, "C");
    assert_close(lrfd.nominal / KIP_IN, 239.0, 0.005, "Tn");
    assert_close(lrfd.available / KIP_IN, 215.0, 0.005, "φTn");
    let asd = hss_torsional_strength(&sec, 14.0 * 12.0 * IN, DesignMethod::Asd).unwrap();
    assert_close(asd.available / KIP_IN, 143.0, 0.005, "Tn/Ω");
}

#[test]
fn h5c_combined_torsion_and_flexure() {
    // Published LRFD: at the support Vr = 11.0 kips, Vc = 66.7 kips, Tr = 66.2
    // kip-in., Tc = 273 kip-in. → Tr/Tc = 0.242 > 0.2 → H3-6 = (11.0/66.7 +
    // 66.2/273)² = 0.166.
    let r = h3_interaction(0.0, 0.0, 0.0, 11.0 / 66.7, 0.0, 66.2, 273.0).unwrap();
    assert_eq!(r.equation, "H3-6");
    assert_close(r.ratio, 0.166, 0.005, "H3-6 at the support (LRFD)");
    // ASD: (7.36/44.4 + 44.2/181)² = 0.168.
    let r = h3_interaction(0.0, 0.0, 0.0, 7.36 / 44.4, 0.0, 44.2, 181.0).unwrap();
    assert_close(r.ratio, 0.168, 0.005, "H3-6 at the support (ASD)");
    // Where Tr = 0.2Tc (x = 0.700 ft): Mr = 84.6 kip-in., Mc = 384, Vr = 9.07
    // kips → 84.6/384 + (9.07/66.7 + 0.20)² = 0.333. At 0.2Tc itself H1 applies
    // (H3.2), so the torque is taken just above it.
    let r = h3_interaction(0.0, 84.6 / 384.0, 0.0, 9.07 / 66.7, 0.0, 0.2 * 273.0 * (1.0 + 1e-9), 273.0).unwrap();
    assert_close(r.ratio, 0.333, 0.005, "H3-6 at Tr = 0.2Tc");
    assert!(h3_interaction(0.0, 0.5, 0.0, 0.1, 0.0, 0.2 * 273.0, 273.0).is_none(), "Tr ≤ 0.2Tc: H1");
    // 360-22 H3.2: Vr/Vc is the larger of the two axes.
    let r = h3_interaction(0.0, 0.0, 0.0, 0.1, 0.3, 100.0, 273.0).unwrap();
    assert_close(r.ratio, (0.3 + 100.0 / 273.0f64).powi(2), 1e-12, "larger shear ratio");
}

/// W10×49 with the AISC Manual properties of Example H.6 (A = 14.4 in.², Ix =
/// 272 in.⁴, Sx = 54.6 in.³, J = 1.39 in.⁴, Cw = 2,070 in.⁶).
fn w10x49() -> SteelSection {
    let shape = SectionShape::ISection { depth: 9.98 * IN, flange_width: 10.0 * IN, flange_thickness: 0.56 * IN, web_thickness: 0.34 * IN, root_radius: 0.0 };
    let mut sec = SteelSection::new(&shape, &aisc_steel()).unwrap();
    sec.props.area = 14.4 * IN * IN;
    sec.props.i33 = 272.0 * IN.powi(4);
    sec.props.s33 = 54.6 * IN.powi(3);
    sec.props.z33 = 60.4 * IN.powi(3);
    sec.props.torsion = 1.39 * IN.powi(4);
    sec.cw = 2_070.0 * IN.powi(6);
    sec
}

#[test]
fn h6_w_shape_torsional_strength() {
    // W10×49, 15 ft span, Pu = 15.0 kips at midspan with a 6 in. eccentricity:
    // Tu = 90.0 kip-in., warping free (pinned) at both ends: DG9 Appendix B
    // Case 3 with α = 0.5. The example reads the DG9 charts (θ'·GJ/T = 0.28 at
    // the support, θ''·GJa/T = −0.44 and θ'''·GJa²/T = −0.50 at midspan); the
    // exact functions are 0.2775, −0.4478 and −0.5000 (a = 62.1 in., l/a = 2.90),
    // so the warping normal stress comes out 1.8 % above the published value.
    let sec = w10x49();
    let os = open_section(&sec);
    assert_close(os.a / IN, 62.1, 0.002, "a (DG9 3.6)");
    // Wno = h0·bf/4 = 9.42·10/4 = 23.55 in.² (Manual 23.6); Sw1 = h0·bf²·tf/16 = 32.97 in.⁴ (33.0).
    assert_close(os.wno / (IN * IN), 23.6, 0.003, "Wno");
    assert_close(os.sw_flange / IN.powi(4), 33.0, 0.002, "Sw1");
    let l = 15.0 * 12.0 * IN;
    let xs: Vec<f64> = (0..=10).map(|k| l * k as f64 / 10.0).collect();
    let tu = 90.0 * KIP_IN;
    let torques: Vec<f64> = (0..=10).map(|k| if k < 5 { tu / 2.0 } else { -tu / 2.0 }).collect();
    let mut jumps = vec![false; xs.len()];
    jumps[5] = true;
    let gj = sec.g * sec.props.torsion;
    let twist = twist_derivatives(&xs, &torques, &jumps, l, gj, sec.e * sec.cw, WarpingRestraint::Free);
    let (a, gj_t) = (os.a, gj / tu);
    assert_close(twist[0].d1 * gj_t, 0.2775, 0.001, "θ'·GJ/T at the support (chart 0.28)");
    assert_close(twist[5].d2.abs() * gj_t * a, 0.4478, 0.001, "θ''·GJa/T at midspan (chart 0.44)");
    assert_close(twist[5].d3.abs() * gj_t * a * a, 0.5000, 0.001, "θ'''·GJa²/T at midspan (chart 0.50)");
    assert_close(twist[0].d3.abs() * gj_t * a * a, 0.2225, 0.001, "θ'''·GJa²/T at the support (chart 0.22)");

    // Stresses (Table H.6-1A, LRFD): σw = 28.0, σb = 12.4, total 40.4 ksi at the
    // flange tips at midspan; τw = 1.28 ksi (flange, midspan); at the support
    // τt = 10.2 (flange) and 6.16 (web), τw = 0.563, τb = 0.630 (flange) and
    // 2.42 (web), total 11.4 ksi in the flange.
    let sigma_w = sec.e * os.wno * twist[5].d2.abs();
    assert_close(sigma_w / KSI, 28.0, 0.02, "σw (exact chart function 0.4478 vs 0.44)");
    let mn = 50.0 * KSI * sec.props.z33; // Mn = Mp: compact, Lb within the LTB range gives Cb·Mn > Mp (Example: 65.8 ksi > Fy)
    let mid = open_torsion_check(&sec, &os, [0.0, 7.5 * KIP, 0.0, -tu / 2.0, 0.0, 675.0 * KIP_IN], twist[5], mn, DesignMethod::Lrfd);
    assert_close(mid.normal_stress / KSI, 40.4, 0.015, "fun at midspan");
    assert_close(mid.normal_available / KSI, 45.0, 1e-9, "φT·Fy (H3-7)");
    assert_eq!(mid.equation, "H3-7");
    let support = open_torsion_check(&sec, &os, [0.0, 7.5 * KIP, 0.0, tu / 2.0, 0.0, 0.0], twist[0], mn, DesignMethod::Lrfd);
    assert_close(support.shear_stress / KSI, 11.4, 0.015, "fuv at the support (flange)");
    assert_close(support.shear_available / KSI, 27.0, 1e-9, "φT·0.6Fy (H3-8)");
    // Hand values with the exact functions: 12.363 + 28.47 = 40.83 ksi; 10.063 + 0.569 + 0.628 = 11.26 ksi (the chart value 0.28 gives the published 11.4).
    assert_close(mid.normal_ratio, 40.83 / 45.0, 0.003, "normal ratio");
    assert_close(support.shear_ratio, 11.26 / 27.0, 0.002, "shear ratio");
    // ASD: Fn/ΩT = 50/1.67 = 29.9 ksi, 0.6Fy/ΩT = 18.0 ksi.
    let asd = open_torsion_check(&sec, &os, [0.0, 5.0 * KIP, 0.0, -30.0 * KIP_IN, 0.0, 450.0 * KIP_IN], twist[5], mn, DesignMethod::Asd);
    assert_close(asd.normal_available / KSI, 29.94, 0.001, "Fn/ΩT");
    assert_close(asd.shear_available / KSI, 17.96, 0.001, "0.6Fy/ΩT");
}

#[test]
fn channel_warping_properties_match_the_shapes_database() {
    // AISC Shapes Database v15.0, C12×20.7 (d = 12, bf = 2.94, tw = 0.282,
    // tf = 0.501 in.): Wno = 10.3 in.², Sw1 = 4.60 in.⁴, Sw3 = 1.58 in.⁴ (thin-walled
    // values on the centrelines, DG9 3.2.2), Cw = 112 in.⁶, eo = 0.870 in.
    let shape = SectionShape::Channel { depth: 12.0 * IN, flange_width: 2.94 * IN, flange_thickness: 0.501 * IN, web_thickness: 0.282 * IN, root_radius: 0.0 };
    let sec = SteelSection::new(&shape, &aisc_steel()).unwrap();
    let (wno, sw_flange, sw_web) = warping_properties(&sec).unwrap();
    assert_close(wno / (IN * IN), 10.3, 0.005, "Wno");
    assert_close(sw_flange / IN.powi(4), 4.60, 0.005, "Sw1");
    assert_close(sw_web / IN.powi(4), 1.58, 0.01, "Sw3");
    assert_close(sec.cw / IN.powi(6), 112.0, 0.01, "Cw");
}

/// W10×49 (with its root radius) on a 15 ft span in 3D, twist restrained at
/// both supports, carrying 15 kips at midspan and a 90 kip-in. torque there
/// (Example H.6 loading). The analysis gives ±45 kip-in.; the check finds the
/// jump at the load station and the Case 3 stresses.
#[test]
fn midspan_torque_end_to_end() {
    let mut m = templates::continuous_beam(&[15.0 * 12.0 * IN]);
    m.options.active_dofs = keystone_core::AnalysisOptions::SPACE_FRAME;
    let joints: Vec<_> = m.joints.iter().map(|(id, _)| id).collect();
    m.joints[joints[0]].restraint = [true, true, true, true, false, false];
    m.joints[joints[1]].restraint = [false, true, true, true, false, false];
    let beam = m.sections.find("BEAM").unwrap();
    m.sections[beam].shape = SectionShape::ISection { depth: 9.98 * IN, flange_width: 10.0 * IN, flange_thickness: 0.56 * IN, web_thickness: 0.34 * IN, root_radius: 0.50 * IN };
    let mat = m.sections[beam].material;
    m.materials[mat] = aisc_steel();
    let dead = m.patterns.find("DEAD").unwrap();
    m.patterns[dead].self_weight = 0.0;
    m.frame_loads.clear();
    let frame = m.frames.first_id().unwrap();
    m.add_frame_load(dead, frame, FrameLoadKind::Point { direction: LoadDirection::Gravity, at: 0.5, value: 15.0 * KIP });
    m.add_frame_load(dead, frame, FrameLoadKind::PointMoment { direction: LoadDirection::Local1, at: 0.5, value: 90.0 * KIP_IN });
    m.options.output_stations = 11;
    let case = keystone_core::ResultSource::Case(m.cases.find("DEAD").unwrap());
    let results = keystone_solver::analyze(&m).unwrap();

    let params = SteelDesignParams { torsion: true, ..Default::default() };
    let c = check_frame(&m, frame, &results, &[case], &params);
    let g = c.governing.as_ref().unwrap();
    let t = g.torsion.expect("torsion checked");
    assert_eq!(g.equation, "H3-7 torsion (H3.3)", "{c:#?}");
    assert_close(g.station, 7.5 * 12.0 * IN, 1e-9, "governing station at midspan");

    // Hand value with this section's own properties: Case 3 at midspan.
    let sec = SteelSection::new(&m.sections[beam].shape, &m.materials[mat]).unwrap();
    let os = open_section(&sec);
    let gj = sec.g * sec.props.torsion;
    let half = 7.5 * 12.0 * IN / os.a;
    let phi2 = 90.0 * KIP_IN / (2.0 * gj * os.a) * half.tanh();
    let fun = 675.0 * KIP_IN / sec.props.s33 + sec.e * os.wno * phi2;
    assert_close(t.normal, fun / (0.9 * 50.0 * KSI), 1e-6, "normal stress ratio at midspan");
    assert_close(c.ratio, t.ratio, 1e-12, "torsion governs");
    let trace = c.trace.as_ref().unwrap();
    assert!(trace.sections.iter().any(|s| s.heading == "Torsion and combined stress (H3.3)"));
    let traced = trace
        .steps()
        .filter_map(|s| match s {
            keystone_design::common::trace::TraceStep::Value { symbol, value, .. } if symbol == "ratio" => Some(*value),
            _ => None,
        })
        .last()
        .unwrap();
    assert_close(traced, c.ratio, 1e-12, "the trace computes the same ratio");

    // Torsion off (the default): the check is the one without torsion.
    let off = check_frame(&m, frame, &results, &[case], &SteelDesignParams::default());
    assert!(off.governing.as_ref().unwrap().torsion.is_none());
    assert_eq!(off.max_torsion, 0.0);
    assert!(off.ratio < c.ratio);
}

/// A rectangular HSS cantilever with a tip torque: H3-6 replaces H1 when
/// Tr > 0.2Tc.
#[test]
fn hss_cantilever_uses_h3_6() {
    let mut m = templates::continuous_beam(&[2.0]);
    m.options.active_dofs = keystone_core::AnalysisOptions::SPACE_FRAME;
    let joints: Vec<_> = m.joints.iter().map(|(id, _)| id).collect();
    m.joints[joints[0]].restraint = [true; 6];
    m.joints[joints[1]].restraint = [false; 6];
    let beam = m.sections.find("BEAM").unwrap();
    let t = 0.233 * IN;
    m.sections[beam].shape = SectionShape::Tube { depth: 6.0 * IN, width: 4.0 * IN, flange_thickness: t, web_thickness: t, corner_radius: 2.0 * t };
    let mat = m.sections[beam].material;
    m.materials[mat] = aisc_steel();
    let dead = m.patterns.find("DEAD").unwrap();
    m.patterns[dead].self_weight = 0.0;
    m.frame_loads.clear();
    m.add_joint_load(dead, joints[1], [0.0, 0.0, -5.0e3, 15.0e3, 0.0, 0.0]);
    let case = keystone_core::ResultSource::Case(m.cases.find("DEAD").unwrap());
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let c = check_frame(&m, frame, &results, &[case], &SteelDesignParams { torsion: true, ..Default::default() });
    let g = c.governing.as_ref().unwrap();
    assert_eq!(g.equation, "H3-6");
    let tc = c.capacity.as_ref().unwrap().torsion.as_ref().unwrap().available;
    let tor = g.torsion.unwrap();
    assert_close(tor.normal, 15.0e3 / tc, 1e-9, "Tr/Tc");
    let i = &g.interaction;
    let expected = i.axial + i.flexure_33 + i.flexure_22 + (g.shear_2.max(g.shear_3) + 15.0e3 / tc).powi(2);
    assert_close(c.ratio, expected, 1e-12, "H3-6");
    let traced = c
        .trace
        .as_ref()
        .unwrap()
        .steps()
        .filter_map(|s| match s {
            keystone_design::common::trace::TraceStep::Value { symbol, value, .. } if symbol == "ratio" => Some(*value),
            _ => None,
        })
        .last()
        .unwrap();
    assert_close(traced, c.ratio, 1e-12, "the trace computes the same ratio");
    // Without torsion: H1.
    let off = check_frame(&m, frame, &results, &[case], &SteelDesignParams::default());
    assert!(off.governing.as_ref().unwrap().equation.starts_with("H1"));
}
