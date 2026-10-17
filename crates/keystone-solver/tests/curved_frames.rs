//! Curved frames (circular arcs analysed as chains of straight segments)
//! against closed-form results by Castigliano's theorem.
//!
//! Quarter-circle cantilever of radius R, fixed at A, free at B, angle φ
//! measured from B (0) to A (π/2), tip load P:
//!
//! * In its plane, P normal to the chord direction at B (along the line
//!   from the centre to B): M = P·R·sin φ, N = P·sin φ, V = P·cos φ, so
//!   δ = ∫(M²/EI + N²/EA + V²/GAs)/P ds = P·R³·π/(4EI) + P·R·π/(4EA) + P·R·π/(4GAs),
//!   tip rotation θ = ∫M/EI ds = P·R²/EI.
//! * Out of its plane (a bow girder), P normal to the plane: bending
//!   M = P·R·sin φ, torsion T = P·R·(1 − cos φ), shear V = P, so
//!   δ = P·R³·π/(4EI) + P·R³·(3π/4 − 2)/(GJ) + P·R·π/(2GAs).
//!
//! Thin ring of radius R squeezed by two opposite loads P along a diameter
//! (two half-circle frames, bending only): the loads approach each other by
//! P·R³/EI·(π/4 − 2/π) (Roark, Table 9.2 case 1; Timoshenko, Strength of
//! Materials I, §83).
//!
//! The chain of straight segments converges to these with the square of
//! the segment angle.

use keystone_core::*;
use keystone_solver::*;
use std::f64::consts::PI;

mod parity;
use parity::analyze;

const E: f64 = 200.0e9;
const NU: f64 = 0.3;
const R: f64 = 5.0;
const P: f64 = 10.0e3;
const I: f64 = 8.0e-5;
const A: f64 = 0.01;
const AS: f64 = 0.005;
const J: f64 = 1.0e-5;

fn g() -> f64 {
    E / (2.0 * (1.0 + NU))
}

fn setup(props: SectionProperties) -> (Model, SectionId) {
    let mut m = Model::new("curved frames");
    let mat = m.materials.insert(Material {
        name: "M".into(),
        kind: MaterialKind::Other,
        e: E,
        nu: NU,
        alpha: 1.2e-5,
        unit_weight: 0.0,
        unit_mass: 0.0,
        fy: 0.0,
        fu: 0.0,
        fc: 0.0,
        grade: None,
    });
    let sec = m.sections.insert(FrameSection::new("S", mat, SectionShape::General(props)));
    (m, sec)
}

fn props() -> SectionProperties {
    SectionProperties { area: A, i33: I, i22: 0.5 * I, torsion: J, as2: AS, as3: AS, ..Default::default() }
}

fn static_result(r: &AnalysisResults, case: CaseId) -> &StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s,
        _ => panic!("not static"),
    }
}

fn rel(actual: f64, expected: f64) -> f64 {
    (actual - expected).abs() / expected.abs()
}

/// Quarter circle in a vertical plane (XZ), centre at the origin: fixed at
/// A = (R, 0, 0), free at B = (0, 0, R), load P downwards at B. Returns
/// (tip deflection, tip rotation, fixed-end M3 and the model's frame length).
fn in_plane(segments: u32) -> (f64, f64, f64, f64) {
    let (mut m, sec) = setup(props());
    let s = R / 2f64.sqrt();
    let c = FrameCurve::through([R, 0.0, 0.0], [0.0, 0.0, R], [s, 0.0, s], CurveSegments::Count(segments)).unwrap();
    let f = edit::add_curved_frame(&mut m, [R, 0.0, 0.0], [0.0, 0.0, R], c, sec).unwrap();
    let a = m.frames[f].joint_i;
    let b = m.frames[f].joint_j;
    m.joints[a].restraint = restraint::FIXED;
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    m.add_joint_load(pat, b, [0.0, 0.0, -P, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let st = static_result(&r, case);
    let d = st.displacements[&b];
    let fr = &st.frames[&f];
    assert!((fr.stations.last().unwrap() - m.frame_length(f)).abs() < 1e-9, "stations run along the whole object");
    (-d[2], d[4].abs(), fr.forces[0][5].abs(), m.frame_length(f))
}

#[test]
fn quarter_circle_cantilever_in_its_plane_converges_to_castigliano() {
    let exact = P * R.powi(3) * PI / (4.0 * E * I) + P * R * PI / (4.0 * E * A) + P * R * PI / (4.0 * g() * AS);
    let theta = P * R * R / (E * I);
    let mut last = f64::INFINITY;
    let mut report = Vec::new();
    for n in [4u32, 8, 16, 32, 64] {
        let (d, rot, m_fixed, _) = in_plane(n);
        let err = rel(d, exact);
        report.push(format!("n = {n:2}: δ = {:.6} mm (exact {:.6}), error {:.3e}; θ error {:.3e}", d * 1e3, exact * 1e3, err, rel(rot, theta)));
        // The fixed-end moment is P times the lever arm R whatever the segments.
        assert!(rel(m_fixed, P * R) < 1e-9, "M at the support {m_fixed}");
        // Second-order convergence: the error drops about four times per doubling.
        assert!(err < last / 3.0, "{}", report.join("\n"));
        last = err;
    }
    eprintln!("{}", report.join("\n"));
    assert!(last < 1e-3, "{}", report.join("\n"));
    let (_, rot, _, _) = in_plane(64);
    assert!(rel(rot, theta) < 1e-3);
}

/// Quarter circle in plan at Z = 3 (centre at the origin), fixed at
/// (R, 0), free at (0, R), load P downwards: the bow girder.
fn bow_girder(segments: CurveSegments) -> (f64, [f64; 6], Model, FrameId) {
    let (mut m, sec) = setup(props());
    let s = R / 2f64.sqrt();
    let c = FrameCurve::through([R, 0.0, 3.0], [0.0, R, 3.0], [s, s, 3.0], segments).unwrap();
    let f = edit::add_curved_frame(&mut m, [R, 0.0, 3.0], [0.0, R, 3.0], c, sec).unwrap();
    let (a, b) = (m.frames[f].joint_i, m.frames[f].joint_j);
    m.joints[a].restraint = restraint::FIXED;
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    m.add_joint_load(pat, b, [0.0, 0.0, -P, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let st = static_result(&r, case);
    (-st.displacements[&b][2], st.frames[&f].forces[0], m, f)
}

#[test]
fn bow_girder_out_of_its_plane_converges_to_castigliano() {
    let exact = P * R.powi(3) * PI / (4.0 * E * I) + P * R.powi(3) * (0.75 * PI - 2.0) / (g() * J) + P * R * PI / (2.0 * g() * AS);
    let mut last = f64::INFINITY;
    for n in [4u32, 8, 16, 32, 64] {
        let (d, at_support, _, _) = bow_girder(CurveSegments::Count(n));
        let err = rel(d, exact);
        eprintln!("bow girder n = {n:2}: δ = {:.5} mm (exact {:.5}), error {err:.3e}", d * 1e3, exact * 1e3);
        assert!(err < last / 3.0, "n = {n}: error {err:.3e} after {last:.3e}");
        last = err;
        // At the support the moment of P about A is (P·R, P·R) in plan: torsion
        // and bending P·R each about the arc's tangent there (M = P·R·sin 90°,
        // T = P·R·(1 − cos 90°)); the first segment runs along the chord, half
        // a segment angle off the tangent, so it splits the same moment
        // vector differently. Its size and the shear are exact.
        let size = (at_support[3].powi(2) + at_support[4].powi(2) + at_support[5].powi(2)).sqrt();
        assert!(rel(size, 2f64.sqrt() * P * R) < 1e-9, "moment {at_support:?}");
        assert!(rel(at_support[1].abs(), P) < 1e-9, "V2 {}", at_support[1]);
        let half = 0.25 * PI / n as f64;
        assert!(rel(at_support[3].abs(), P * R * (half.cos() - half.sin())) < 1e-9, "T {}", at_support[3]);
    }
    assert!(last < 1e-3);
    // The default (largest angle 5°: 18 segments) is within 0.5 %.
    let (d, ..) = bow_girder(CurveSegments::default());
    eprintln!("bow girder, default segments: error {:.3e}", rel(d, exact));
    assert!(rel(d, exact) < 0.005, "default segments: {:.3e}", rel(d, exact));
}

#[test]
fn ring_squeezed_along_a_diameter() {
    // Bending only: axial and shear stiffness made very large.
    let (mut m, sec) = setup(SectionProperties { area: 1.0e3, i33: I, i22: I, torsion: J, ..Default::default() });
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let (top, bottom) = ([0.0, 0.0, R], [0.0, 0.0, -R]);
    let mut frames = Vec::new();
    for side in [1.0, -1.0] {
        let c = FrameCurve::through(top, bottom, [side * R, 0.0, 0.0], CurveSegments::Count(64)).unwrap();
        frames.push(edit::add_curved_frame(&mut m, top, bottom, c, sec).unwrap());
    }
    // Two frames on the same joints along different paths: not duplicates.
    assert_eq!(m.frames.len(), 2);
    assert!(!keystone_core::check::check(&m, &Default::default()).iter().any(|i| i.kind == keystone_core::check::IssueKind::DuplicateFrames));
    let (t, b) = (m.frames[frames[0]].joint_i, m.frames[frames[0]].joint_j);
    m.joints[b].restraint = [true, false, true, false, false, false];
    m.joints[t].restraint = [true, false, false, false, false, false];
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    m.add_joint_load(pat, t, [0.0, 0.0, -P, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let st = static_result(&r, case);
    let exact = P * R.powi(3) / (E * I) * (PI / 4.0 - 2.0 / PI);
    let d = -st.displacements[&t][2];
    eprintln!("ring: {:.5} mm, exact {:.5} mm", d * 1e3, exact * 1e3);
    assert!(rel(d, exact) < 2e-3, "{d} vs {exact}");
    // Moment under the load P·R/π (Roark), at the support end of each half.
    let m0 = st.frames[&frames[0]].forces[0][5].abs();
    assert!(rel(m0, P * R / PI) < 2e-3, "{m0}");
}

#[test]
fn loads_along_a_curved_frame_reach_the_supports() {
    // A half-circle arch of span 2R, pinned at both springings.
    let (mut m, sec) = setup(props());
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let c = FrameCurve::new([0.0, 0.0, R]);
    let f = edit::add_curved_frame(&mut m, [-R, 0.0, 0.0], [R, 0.0, 0.0], c, sec).unwrap();
    m.frames[f].curve.as_mut().unwrap().segments = CurveSegments::Count(36);
    let (a, b) = (m.frames[f].joint_i, m.frames[f].joint_j);
    for j in [a, b] {
        m.joints[j].restraint = restraint::PINNED;
    }
    let len = m.frame_length(f);
    let w = 2.0e3;
    let pat = |m: &mut Model, name: &str| m.add_pattern_with_case(name, PatternType::Other, 0.0);
    // Gravity per length along the frame, per projected (horizontal) length,
    // a point load at the crown and a radial pressure (local 2 points out of
    // the arch on every segment).
    let (p1, c1) = pat(&mut m, "w");
    m.add_frame_load(p1, f, FrameLoadKind::uniform(LoadDirection::Gravity, w));
    let (p2, c2) = pat(&mut m, "w projected");
    m.frame_loads.push(FrameLoad { projected: true, ..FrameLoad::new(p2, f, FrameLoadKind::uniform(LoadDirection::Gravity, w)) });
    let (p3, c3) = pat(&mut m, "P crown");
    m.add_frame_load(p3, f, FrameLoadKind::Point { direction: LoadDirection::Gravity, at: 0.5, value: P });
    let (p4, c4) = pat(&mut m, "pressure");
    m.add_frame_load(p4, f, FrameLoadKind::uniform(LoadDirection::Local2, -w));
    let r = analyze(&m).unwrap();
    let fz = |case: CaseId| static_result(&r, case).base_reaction[2];
    assert!(rel(fz(c1), w * len) < 1e-9, "{} vs {}", fz(c1), w * len);
    assert!(rel(fz(c2), w * 2.0 * R) < 1e-9, "projected: {} vs {}", fz(c2), w * 2.0 * R);
    assert!(rel(fz(c3), P) < 1e-9);
    // The crown load gives a symmetric arch: equal vertical reactions.
    let s3 = static_result(&r, c3);
    assert!(rel(s3.reactions[&a][2], 0.5 * P) < 1e-9);
    // Radial pressure on a circle is carried by ring compression N = −w·R,
    // with (almost) no bending: the reactions are vertical, w·R each.
    let s4 = static_result(&r, c4);
    assert!(rel(s4.reactions[&a][2], w * R) < 1e-2, "{:?}", s4.reactions[&a]);
    assert!(s4.reactions[&a][0].abs() < 1e-2 * w * R, "{:?}", s4.reactions[&a]);
    let fr = &s4.frames[&f];
    for (x, v) in fr.stations.iter().zip(&fr.forces) {
        assert!(rel(v[0], -w * R) < 1e-2, "N at {x}: {}", v[0]);
        assert!(v[5].abs() < 1e-2 * w * R * R, "M3 at {x}: {}", v[5]);
    }
}

#[test]
fn modal_mass_and_self_weight_of_a_curved_frame() {
    let (mut m, sec) = setup(props());
    let mat = m.sections[sec].material;
    m.materials[mat].unit_mass = 7850.0;
    m.materials[mat].unit_weight = 7850.0 * GRAVITY;
    let s = R / 2f64.sqrt();
    let c = FrameCurve::through([R, 0.0, 0.0], [0.0, R, 0.0], [s, s, 0.0], CurveSegments::Count(18)).unwrap();
    let f = edit::add_curved_frame(&mut m, [R, 0.0, 0.0], [0.0, R, 0.0], c, sec).unwrap();
    let (a, b) = (m.frames[f].joint_i, m.frames[f].joint_j);
    m.joints[a].restraint = restraint::FIXED;
    m.joints[b].restraint = restraint::FIXED;
    let (_, case) = m.add_pattern_with_case("SW", PatternType::Dead, 1.0);
    let r = analyze(&m).unwrap();
    let weight = 7850.0 * GRAVITY * A * m.frame_length(f);
    assert!(rel(static_result(&r, case).base_reaction[2], weight) < 1e-9);
    // The segment points are analysis nodes of their own: the curved frame
    // bends between its ends (a frame of one straight element would not
    // deflect under a load at its fixed ends).
    let mid = &static_result(&r, case).frames[&f];
    let k = mid.deflections.len() / 2;
    assert!(mid.deflections[k][2] < 0.0, "{:?}", mid.deflections[k]);
    // Joint masses lumped to the model joints keep the total.
    let masses = joint_masses(&m).unwrap();
    let total: f64 = masses.iter().map(|v| v.1[0]).sum();
    assert!(rel(total, 7850.0 * A * m.frame_length(f)) < 1e-9, "{total}");
}

#[test]
fn section_cuts_through_a_curved_frame() {
    use keystone_solver::post::section_cuts;
    // A half-circle arch pinned at both springings with a load P at the crown.
    let (mut m, sec) = setup(props());
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let c = FrameCurve { rise: [0.0, 0.0, R], segments: CurveSegments::Count(36) };
    let f = edit::add_curved_frame(&mut m, [-R, 0.0, 0.0], [R, 0.0, 0.0], c, sec).unwrap();
    for j in [m.frames[f].joint_i, m.frames[f].joint_j] {
        m.joints[j].restraint = restraint::PINNED;
    }
    let (p, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    m.add_frame_load(p, f, FrameLoadKind::Point { direction: LoadDirection::Gravity, at: 0.5, value: P });
    let r = analyze(&m).unwrap();
    let mesh = analysis_mesh(&m).unwrap();
    // Cutting both legs between segment points (z = R/2), at segment points
    // (z = R·sin 75°) and at the springings (z = 0), summing the part above:
    // the load P down, no net horizontal force, no moment about the centre
    // of the cut points (symmetry).
    for z in [0.5 * R, R * (75f64).to_radians().sin(), 0.0] {
        let cut = SectionCut::horizontal("c", z);
        let g = section_cuts::prepare(&m, &mesh, &cut).unwrap();
        let fc = section_cuts::cut_forces(&m, &r, &g, ResultSource::Case(case)).unwrap().max;
        assert!((fc[2] + P).abs() < 1e-6 * P, "z = {z}: Fz {}", fc[2]);
        assert!(fc[0].abs() < 1e-6 * P, "z = {z}: Fx {}", fc[0]);
        assert!(fc[4].abs() < 1e-6 * P * R, "z = {z}: My {}", fc[4]);
    }
}

#[test]
fn modal_time_history_of_a_curved_frame_reaches_the_static_solution() {
    // The loads of a curved frame act on its segment points too: modal
    // superposition needs the mode shapes there (`StaticResult::frame_nodes`).
    let (mut m, sec) = setup(props());
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let mat = m.sections[sec].material;
    m.materials[mat].unit_mass = 7850.0;
    let c = FrameCurve { rise: [0.0, 0.0, R], segments: CurveSegments::Count(12) };
    // Away from the origin, so no result is zero only by symmetry.
    let f = edit::add_curved_frame(&mut m, [R, 0.0, 0.0], [3.0 * R, 0.0, 0.0], c, sec).unwrap();
    for j in [m.frames[f].joint_i, m.frames[f].joint_j] {
        m.joints[j].restraint = restraint::PINNED;
    }
    let (p, static_case) = m.add_pattern_with_case("w", PatternType::Live, 0.0);
    m.add_frame_load(p, f, FrameLoadKind::uniform(LoadDirection::Gravity, 2.0e3));
    let modal = m.cases.insert(LoadCase::new("MODAL", LoadCaseKind::Modal { modes: 40, use_pdelta: false, target: None }));
    let t1 = analyze(&m).unwrap().modal(modal).unwrap().modes[0].period;
    let ramp = m.time_functions.insert(TimeFunction { name: "RAMP".into(), kind: TimeFunctionKind::Ramp { rise_time: 20.0 * t1, amplitude: 1.0 } });
    let load = TimeHistoryLoad { source: TimeHistorySource::Pattern(p), function: ramp, scale: 1.0 };
    let th = m.cases.insert(LoadCase::new(
        "TH",
        LoadCaseKind::LinearTimeHistory { method: TimeHistoryMethod::ModalSuperposition { modal_case: modal, damping: 0.5 }, loads: vec![load], steps: 1500, dt: t1 / 50.0 },
    ));
    let r = analyze(&m).unwrap();
    let s = static_result(&r, static_case);
    let t = r.time_history(th).unwrap();
    let k = s.frames[&f].deflections.len() / 2;
    let (stat, dynamic) = (s.frames[&f].deflections[k][2], t.min.frames[&f].deflections[k][2]);
    assert!(stat < 0.0 && rel(dynamic, stat) < 5e-3, "crown deflection: time history {dynamic}, static {stat}");
}
