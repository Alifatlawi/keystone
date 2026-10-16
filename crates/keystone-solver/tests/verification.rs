//! Verification against closed-form solutions of structural mechanics.

use keystone_core::*;
use keystone_solver::*;

mod parity;
use parity::analyze;
use std::collections::BTreeSet;
use std::f64::consts::PI;

const E: f64 = 200.0e9;
const NU: f64 = 0.3;
const G: f64 = E / (2.0 * (1.0 + NU));

fn props(area: f64, i33: f64, i22: f64, j: f64) -> SectionProperties {
    SectionProperties { area, torsion: j, i33, i22, ..Default::default() }
}

fn setup(p: SectionProperties, unit_mass: f64) -> (Model, SectionId) {
    let mut m = Model::new("verification");
    let mat = m.materials.insert(Material {
        name: "M".into(),
        kind: MaterialKind::Other,
        e: E,
        nu: NU,
        alpha: 1.2e-5,
        unit_weight: 0.0,
        unit_mass,
        fy: 0.0,
        fu: 0.0,
        fc: 0.0,
        grade: None,
    });
    let sec = m.sections.insert(FrameSection::new("S", mat, SectionShape::General(p)));
    (m, sec)
}

fn static_result(r: &AnalysisResults, case: CaseId) -> &StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s,
        _ => panic!("not static"),
    }
}

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    let err = (actual - expected).abs() / expected.abs().max(1e-300);
    assert!(err <= rel, "{what}: got {actual:.9e}, expected {expected:.9e} (rel err {err:.2e})");
}

/// A straight member along +X subdivided into `n` elements; returns joint ids.
fn line(m: &mut Model, sec: SectionId, l: f64, n: usize) -> Vec<JointId> {
    let joints: Vec<JointId> = (0..=n).map(|k| m.add_joint([l * k as f64 / n as f64, 0.0, 0.0])).collect();
    for w in joints.windows(2) {
        m.add_frame(w[0], w[1], sec);
    }
    joints
}

#[test]
fn cantilever_tip_load_bending_and_shear() {
    let (l, p) = (3.0, 10.0e3);
    let mut sp = props(0.01, 2.0e-5, 1.0e-5, 3.0e-5);
    sp.as2 = 0.004;
    let (mut m, sec) = setup(sp, 0.0);
    let js = line(&mut m, sec, l, 1);
    m.joints[js[0]].restraint = restraint::FIXED;
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    m.add_joint_load(pat, js[1], [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let tip = s.displacements[&js[1]];
    let expected = -(p * l.powi(3) / (3.0 * E * 2.0e-5) + p * l / (G * 0.004));
    assert_close(tip[2], expected, 1e-10, "tip deflection");
    assert_close(tip[4], p * l * l / (2.0 * E * 2.0e-5), 1e-10, "tip rotation");
    let reaction = s.reactions[&js[0]];
    assert_close(reaction[2], p, 1e-10, "vertical reaction");
    assert_close(reaction[4], -p * l, 1e-10, "base moment");
    let forces = &s.frames.values().next().unwrap().forces;
    assert_close(forces[0][5], -p * l, 1e-10, "M3 at support");
    assert!(forces.last().unwrap()[5].abs() < 1e-6, "M3 at tip should be zero");
}

#[test]
fn fixed_fixed_beam_uniform_load() {
    let (l, w) = (8.0, 12.0e3);
    let (mut m, sec) = setup(props(0.01, 3.0e-5, 1.0e-5, 1.0e-5), 0.0);
    let js = line(&mut m, sec, l, 1);
    m.joints[js[0]].restraint = restraint::FIXED;
    m.joints[js[1]].restraint = restraint::FIXED;
    let (pat, case) = m.add_pattern_with_case("W", PatternType::Dead, 0.0);
    let f = m.frames.first_id().unwrap();
    m.add_frame_load(pat, f, FrameLoadKind::uniform(LoadDirection::Gravity, w));
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let fr = &s.frames[&f];
    assert_close(fr.forces[0][5], -w * l * l / 12.0, 1e-10, "end moment");
    let mid = fr.stations.iter().position(|&x| (x - l / 2.0).abs() < 1e-9).unwrap();
    assert_close(fr.forces[mid][5], w * l * l / 24.0, 1e-10, "midspan moment");
    assert_close(fr.forces[0][1], -w * l / 2.0, 1e-10, "end shear V2");
    assert_close(s.reactions[&js[0]][2], w * l / 2.0, 1e-10, "reaction");
    // Midspan deflection wL⁴/384EI from the curvature integration.
    assert_close(-fr.deflections[mid][2], w * l.powi(4) / (384.0 * E * 3.0e-5), 2e-3, "midspan deflection");
}

#[test]
fn simply_supported_by_releases_and_supports() {
    let (l, w) = (10.0, 5.0e3);
    let i = 4.0e-5;
    // (a) pinned supports, two elements -> exact nodal midspan deflection
    let (mut m, sec) = setup(props(0.01, i, 1.0e-5, 1.0e-5), 0.0);
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let js = line(&mut m, sec, l, 2);
    m.joints[js[0]].restraint = restraint::PINNED;
    m.joints[js[2]].restraint = restraint::ROLLER_Z;
    let (pat, case) = m.add_pattern_with_case("W", PatternType::Dead, 0.0);
    for f in m.frames.ids().collect::<Vec<_>>() {
        m.add_frame_load(pat, f, FrameLoadKind::uniform(LoadDirection::Gravity, w));
    }
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    assert_close(-s.displacements[&js[1]][2], 5.0 * w * l.powi(4) / (384.0 * E * i), 1e-10, "midspan deflection");
    let first = s.frames.values().next().unwrap();
    assert_close(first.forces.last().unwrap()[5], w * l * l / 8.0, 1e-10, "midspan moment");

    // (b) fixed supports but moment releases at both member ends
    let (mut m, sec) = setup(props(0.01, i, 1.0e-5, 1.0e-5), 0.0);
    let js = line(&mut m, sec, l, 1);
    m.joints[js[0]].restraint = restraint::FIXED;
    m.joints[js[1]].restraint = restraint::FIXED;
    let f = m.frames.first_id().unwrap();
    m.frames[f].releases = Releases { i: [false; 6], j: [false, false, false, false, true, true] };
    m.frames[f].releases.i[5] = true;
    m.frames[f].releases.i[4] = true;
    let (pat, case) = m.add_pattern_with_case("W", PatternType::Dead, 0.0);
    m.add_frame_load(pat, f, FrameLoadKind::uniform(LoadDirection::Gravity, w));
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let fr = &s.frames[&f];
    let mid = fr.stations.iter().position(|&x| (x - l / 2.0).abs() < 1e-9).unwrap();
    assert_close(fr.forces[mid][5], w * l * l / 8.0, 1e-10, "released beam midspan moment");
    assert!(fr.forces[0][5].abs() < 1e-6 && s.reactions[&js[0]][4].abs() < 1e-6);
    assert_close(-fr.deflections[mid][2], 5.0 * w * l.powi(4) / (384.0 * E * i), 2e-3, "released beam deflection");
}

#[test]
fn point_load_on_span() {
    let (l, a, p) = (6.0, 2.0, 30.0e3);
    let (mut m, sec) = setup(props(0.01, 2.0e-5, 1.0e-5, 1.0e-5), 0.0);
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let js = line(&mut m, sec, l, 1);
    m.joints[js[0]].restraint = restraint::PINNED;
    m.joints[js[1]].restraint = restraint::ROLLER_Z;
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Live, 0.0);
    let f = m.frames.first_id().unwrap();
    m.add_frame_load(pat, f, FrameLoadKind::Point { direction: LoadDirection::Gravity, at: a / l, value: p });
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    assert_close(s.reactions[&js[0]][2], p * (l - a) / l, 1e-10, "left reaction");
    let fr = &s.frames[&f];
    let k = fr.stations.iter().position(|&x| (x - a).abs() < 1e-9).unwrap();
    assert_close(fr.forces[k][5], p * a * (l - a) / l, 1e-10, "moment under load");
}

#[test]
fn plane_truss_member_forces() {
    let (mut m, sec) = setup(props(0.002, 1.0e-6, 1.0e-6, 1.0e-6), 0.0);
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([6.0, 0.0, 0.0]);
    let c = m.add_joint([3.0, 0.0, 4.0]);
    m.joints[a].restraint = [true, false, true, false, false, false];
    m.joints[b].restraint = restraint::ROLLER_Z;
    let ab = m.add_frame(a, b, sec);
    let ac = m.add_frame(a, c, sec);
    let bc = m.add_frame(b, c, sec);
    for f in [ab, ac, bc] {
        m.frames[f].releases = Releases::PINNED;
    }
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Live, 0.0);
    m.add_joint_load(pat, c, [0.0, 0.0, -100.0e3, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    assert_close(s.frames[&ab].forces[0][0], 37.5e3, 1e-10, "bottom chord tension");
    assert_close(s.frames[&ac].forces[3][0], -62.5e3, 1e-10, "rafter compression");
    assert_close(s.frames[&bc].forces[5][0], -62.5e3, 1e-10, "rafter compression");
    assert_close(s.reactions[&b][2], 50.0e3, 1e-10, "reaction");
}

#[test]
fn portal_frame_sway_with_rigid_beam() {
    let (h, b, hload) = (4.0, 6.0, 20.0e3);
    let ic = 8.0e-5;
    // Axially rigid columns so the closed-form (no axial shortening) applies.
    let (mut m, col) = setup(props(1.0e3, ic, ic, 1.0e-5), 0.0);
    let mat = m.sections[col].material;
    let beam = m.sections.insert(FrameSection::new("RIGID", mat, SectionShape::General(props(10.0, 10.0, 10.0, 10.0))));
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let j1 = m.add_joint([0.0, 0.0, 0.0]);
    let j2 = m.add_joint([0.0, 0.0, h]);
    let j3 = m.add_joint([b, 0.0, h]);
    let j4 = m.add_joint([b, 0.0, 0.0]);
    m.joints[j1].restraint = restraint::FIXED;
    m.joints[j4].restraint = restraint::FIXED;
    m.add_frame(j1, j2, col);
    m.add_frame(j2, j3, beam);
    m.add_frame(j4, j3, col);
    let (pat, case) = m.add_pattern_with_case("H", PatternType::Wind, 0.0);
    m.add_joint_load(pat, j2, [hload, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    assert_close(s.displacements[&j2][0], hload * h.powi(3) / (24.0 * E * ic), 1e-4, "sway");
    assert_close(-s.base_reaction[0], hload, 1e-10, "base shear");
}

#[test]
fn torsion_thermal_and_settlement() {
    let (l, j_t) = (5.0, 4.0e-6);
    // Torsion of a cantilever.
    let (mut m, sec) = setup(props(0.01, 2.0e-5, 2.0e-5, j_t), 0.0);
    let js = line(&mut m, sec, l, 1);
    m.joints[js[0]].restraint = restraint::FIXED;
    let (pat, case) = m.add_pattern_with_case("T", PatternType::Other, 0.0);
    m.add_joint_load(pat, js[1], [0.0, 0.0, 0.0, 2.0e3, 0.0, 0.0]);
    let s = static_result(&analyze(&m).unwrap(), case).clone();
    assert_close(s.displacements[&js[1]][3], 2.0e3 * l / (G * j_t), 1e-10, "twist");

    // Restrained thermal expansion.
    let (mut m, sec) = setup(props(0.01, 2.0e-5, 2.0e-5, j_t), 0.0);
    let js = line(&mut m, sec, l, 1);
    m.joints[js[0]].restraint = restraint::FIXED;
    m.joints[js[1]].restraint = restraint::FIXED;
    let (pat, case) = m.add_pattern_with_case("TEMP", PatternType::Temperature, 0.0);
    let f = m.frames.first_id().unwrap();
    m.add_frame_load(pat, f, FrameLoadKind::Temperature { delta: 30.0 });
    let s = static_result(&analyze(&m).unwrap(), case).clone();
    assert_close(s.frames[&f].forces[0][0], -E * 0.01 * 1.2e-5 * 30.0, 1e-10, "thermal axial force");

    // Support settlement of a fixed-fixed beam.
    let delta = 0.01;
    let (mut m, sec) = setup(props(0.01, 2.0e-5, 2.0e-5, j_t), 0.0);
    let js = line(&mut m, sec, l, 1);
    m.joints[js[0]].restraint = restraint::FIXED;
    m.joints[js[1]].restraint = restraint::FIXED;
    let (pat, case) = m.add_pattern_with_case("SETTLE", PatternType::Other, 0.0);
    m.joint_displacements.push(JointDisplacement { pattern: pat, joint: js[1], values: [0.0, 0.0, -delta, 0.0, 0.0, 0.0] });
    let s = static_result(&analyze(&m).unwrap(), case).clone();
    let f = m.frames.first_id().unwrap();
    assert_close(s.frames[&f].forces[0][5].abs(), 6.0 * E * 2.0e-5 * delta / (l * l), 1e-10, "settlement moment");
    assert_close(s.reactions[&js[1]][2].abs(), 12.0 * E * 2.0e-5 * delta / l.powi(3), 1e-10, "settlement shear");
    assert_eq!(s.displacements[&js[1]][2], -delta);
}

#[test]
fn spring_support_and_rigid_offset() {
    let (l, p, i) = (4.0, 5.0e3, 1.5e-5);
    // Cantilever propped by a spring at the tip.
    let (mut m, sec) = setup(props(0.01, i, i, 1.0e-5), 0.0);
    let js = line(&mut m, sec, l, 1);
    m.joints[js[0]].restraint = restraint::FIXED;
    let k = 2.0e6;
    m.joints[js[1]].spring[2] = k;
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    m.add_joint_load(pat, js[1], [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
    let s = static_result(&analyze(&m).unwrap(), case).clone();
    let expected = -p / (k + 3.0 * E * i / l.powi(3));
    assert_close(s.displacements[&js[1]][2], expected, 1e-10, "spring-propped tip");
    assert_close(s.reactions[&js[1]][2], -k * expected, 1e-10, "spring reaction");

    // Rigid zone at the fixed end shortens the flexible cantilever.
    let a = 0.5;
    let (mut m, sec) = setup(props(0.01, i, i, 1.0e-5), 0.0);
    let js = line(&mut m, sec, l, 1);
    m.joints[js[0]].restraint = restraint::FIXED;
    let f = m.frames.first_id().unwrap();
    m.frames[f].offsets = EndOffsets { i: a, j: 0.0, rigid_factor: 1.0 };
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    m.add_joint_load(pat, js[1], [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
    let s = static_result(&analyze(&m).unwrap(), case).clone();
    assert_close(-s.displacements[&js[1]][2], p * (l - a).powi(3) / (3.0 * E * i), 1e-10, "offset cantilever");
    assert_close(s.frames[&f].forces[0][5], -p * l, 1e-10, "moment at joint face includes rigid zone");
}

#[test]
fn cantilever_and_simple_beam_frequencies() {
    let (l, area, rho) = (6.0, 0.01, 7850.0);
    let (i33, i22) = (8.0e-5, 2.0e-5);
    let mass_per_length = rho * area;
    let (mut m, sec) = setup(props(area, i33, i22, 1.0e-5), rho);
    let js = line(&mut m, sec, l, 40);
    m.joints[js[0]].restraint = restraint::FIXED;
    let case = m.cases.insert(LoadCase { name: "MODAL".into(), kind: LoadCaseKind::Modal { modes: 6, use_pdelta: false } });
    let r = analyze(&m).unwrap();
    let modal = r.modal(case).unwrap();
    let beta1 = 1.875_104_068_7;
    let w_weak = beta1 * beta1 * (E * i22 / (mass_per_length * l.powi(4))).sqrt();
    let w_strong = beta1 * beta1 * (E * i33 / (mass_per_length * l.powi(4))).sqrt();
    assert_close(modal.modes[0].circular_frequency, w_weak, 5e-3, "first weak-axis mode");
    assert_close(modal.modes[1].circular_frequency, w_strong, 5e-3, "first strong-axis mode");
    assert!(modal.modes[0].mass_ratio[1] > 0.6, "weak axis mode should move in Y");
    for w in modal.modes.windows(2) {
        assert!(w[0].period >= w[1].period);
    }

    // Simply supported beam (plane XZ), n-th mode (nπ)²√(EI/mL⁴).
    let (mut m, sec) = setup(props(area, i33, i22, 1.0e-5), rho);
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let js = line(&mut m, sec, l, 40);
    m.joints[js[0]].restraint = restraint::PINNED;
    m.joints[*js.last().unwrap()].restraint = restraint::ROLLER_Z;
    let case = m.cases.insert(LoadCase { name: "MODAL".into(), kind: LoadCaseKind::Modal { modes: 3, use_pdelta: false } });
    let modal = analyze(&m).unwrap().modal(case).unwrap().clone();
    for n in 1..=2 {
        let w = (n as f64 * PI).powi(2) * (E * i33 / (mass_per_length * l.powi(4))).sqrt();
        assert_close(modal.modes[n - 1].circular_frequency, w, 5e-3, "simple beam mode");
    }
}

#[test]
fn mass_participation_reaches_total() {
    let mut m = templates::portal_frame_2d(2, 6.0, 3, 3.5);
    let case = m.cases.find("MODAL").unwrap();
    if let LoadCaseKind::Modal { modes, .. } = &mut m.cases[case].kind {
        *modes = 400;
    }
    let r = analyze(&m).unwrap();
    let modal = r.modal(case).unwrap();
    let last = modal.modes.last().unwrap();
    assert_close(last.cumulative_ratio[0], 1.0, 1e-8, "UX participation");
    assert_close(last.cumulative_ratio[2], 1.0, 1e-8, "UZ participation");
}

#[test]
fn pdelta_amplification_of_a_cantilever_column() {
    let (h, i) = (5.0, 2.0e-5);
    let (mut m, sec) = setup(props(0.01, i, i, 1.0e-5), 0.0);
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let js: Vec<JointId> = (0..=10).map(|k| m.add_joint([0.0, 0.0, h * k as f64 / 10.0])).collect();
    for w in js.windows(2) {
        m.add_frame(w[0], w[1], sec);
    }
    m.joints[js[0]].restraint = restraint::FIXED;
    let pcr = PI * PI * E * i / (4.0 * h * h);
    let p = 0.4 * pcr;
    let hl = 1.0e3;
    let gravity = m.add_pattern("GRAV", PatternType::Dead, 0.0);
    let top = *js.last().unwrap();
    m.add_joint_load(gravity, top, [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
    let lateral = m.add_pattern("LAT", PatternType::Wind, 0.0);
    m.add_joint_load(lateral, top, [hl, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.options.p_delta = Some(PDeltaOptions {
        loads: vec![PatternFactor { pattern: gravity, factor: 1.0 }],
        max_iterations: 30,
        tolerance: 1e-8,
        direct_analysis: None,
    });
    let case = m.cases.insert(LoadCase {
        name: "LAT-PD".into(),
        kind: LoadCaseKind::LinearStatic { loads: vec![PatternFactor { pattern: lateral, factor: 1.0 }], use_pdelta: true },
    });
    let r = analyze(&m).unwrap();
    assert!(r.stats.pdelta_iterations.is_some());
    let s = static_result(&r, case);
    // Exact second-order tip deflection of a cantilever under axial compression.
    let k = (p / (E * i)).sqrt();
    let exact = hl / (p * k) * ((k * h).tan() - k * h);
    assert_close(s.displacements[&top][0], exact, 2e-3, "P-Delta tip deflection");
    let first_order = hl * h.powi(3) / (3.0 * E * i);
    assert!(s.displacements[&top][0] > 1.5 * first_order);

    // Above the buckling load the analysis must report buckling.
    if let Some(pd) = &mut m.options.p_delta {
        pd.loads[0].factor = 1.2 / 0.4;
    }
    assert!(matches!(analyze(&m), Err(AnalysisError::Buckled { .. }) | Err(AnalysisError::PDeltaNotConverged(_))));
}

#[test]
fn equilibrium_and_combinations_on_a_space_frame() {
    let mut m = templates::space_frame(2, 6.0, 2, 5.0, 3, 3.5);
    // The fixed combinations of the templates before T-E (see legacy_test_combinations).
    templates::legacy_test_combinations(&mut m);
    let r = analyze(&m).unwrap();
    let dead = m.cases.find("DEAD").unwrap();
    let live = m.cases.find("LIVE").unwrap();
    let total_beam_length: f64 = m
        .frames
        .iter()
        .filter(|(_, f)| m.sections[f.section].name == "BEAM")
        .map(|(id, _)| m.frame_length(id))
        .sum();
    let self_weight: f64 = m
        .frames
        .iter()
        .map(|(id, f)| {
            let s = &m.sections[f.section];
            m.materials[s.material].unit_weight * s.properties().area * m.frame_length(id)
        })
        .sum();
    let d = static_result(&r, dead);
    assert_close(d.base_reaction[2], self_weight + 10.0e3 * total_beam_length, 1e-9, "dead load equilibrium");
    assert!(d.base_reaction[0].abs() < 1e-6 * d.base_reaction[2]);

    let l = static_result(&r, live);
    let combo = m.combos.find("1.2D+1.6L").unwrap();
    let c = &r.combos[&combo];
    assert_close(c.max.base_reaction[2], 1.2 * d.base_reaction[2] + 1.6 * l.base_reaction[2], 1e-12, "combo");
    assert_eq!(c.max, c.min);
    let env = &r.combos[&m.combos.find("ENVELOPE").unwrap()];
    let joint = *d.displacements.keys().last().unwrap();
    let uz_14 = 1.4 * d.displacements[&joint][2];
    let uz_c2 = c.max.displacements[&joint][2];
    assert_close(env.min.displacements[&joint][2], uz_14.min(uz_c2), 1e-12, "envelope min");
    assert_close(env.max.displacements[&joint][2], uz_14.max(uz_c2), 1e-12, "envelope max");
}

#[test]
fn templates_solve_and_instability_is_reported() {
    for m in [
        templates::continuous_beam(&[6.0, 8.0, 6.0]),
        templates::portal_frame_2d(3, 6.0, 4, 3.5),
        templates::pratt_truss_2d(6, 4.0, 4.0),
        templates::space_frame(3, 6.0, 2, 5.0, 5, 3.5),
    ] {
        let r = analyze(&m).unwrap_or_else(|e| panic!("{}: {e}", m.title));
        assert!(!r.cases.is_empty());
    }
    // Remove all supports: the solver must report a mechanism, not return garbage.
    let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
    let ids: Vec<JointId> = m.joints.ids().collect();
    for id in ids {
        m.joints[id].restraint = restraint::FREE;
    }
    assert!(matches!(analyze(&m), Err(AnalysisError::Unstable { .. })));
}

#[test]
fn deleting_joints_cascades() {
    let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
    let j = m.joints.first_id().unwrap();
    let before = m.frames.len();
    m.delete_joints(&BTreeSet::from([j]));
    assert!(m.frames.len() < before);
    assert!(m.validate().iter().all(|i| i.severity != Severity::Error));
}

// ---- Response spectrum ------------------------------------------------------------------

/// Massless cantilever column(s) with lumped masses; returns (model, joints bottom→top).
fn lumped_column(heights: &[f64], mass: f64, ei: f64, plane: bool, angle: f64) -> (Model, Vec<JointId>) {
    let i = ei / E;
    let (mut m, sec) = setup(props(1.0e3, i, i, 1.0), 0.0);
    if plane {
        m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    }
    let mut js = vec![m.add_joint([0.0, 0.0, 0.0])];
    for &h in heights {
        let j = m.add_joint([0.0, 0.0, h]);
        m.joints[j].mass = [mass, mass, mass, 0.0, 0.0, 0.0];
        let f = m.add_frame(*js.last().unwrap(), j, sec);
        m.frames[f].angle = angle;
        js.push(j);
    }
    m.joints[js[0]].restraint = restraint::FIXED;
    (m, js)
}

fn constant_spectrum(m: &mut Model, sa: f64) -> SpectrumId {
    m.spectra.insert(SpectrumFunction { name: "CONST".into(), kind: SpectrumKind::UserDefined { points: vec![[0.0, sa]] } })
}

fn rs_case(
    m: &mut Model,
    modal: CaseId,
    loads: Vec<SpectrumLoad>,
    mc: ModalCombination,
    dc: DirectionalCombination,
) -> CaseId {
    m.cases.insert(LoadCase {
        name: "RS".into(),
        kind: LoadCaseKind::ResponseSpectrum { modal_case: modal, loads, modal_combination: mc, directional_combination: dc, damping: 0.05 },
    })
}

fn spectrum_result(r: &AnalysisResults, case: CaseId) -> &SpectrumResult {
    r.spectrum(case).expect("spectrum result")
}

#[test]
fn spectrum_single_mass_is_exact() {
    let (l, mass, ei, sa) = (4.0, 2.0e4, 5.0e6, 0.4);
    let (mut m, js) = lumped_column(&[l], mass, ei, true, 0.0);
    let modal = m.cases.insert(LoadCase { name: "MODAL".into(), kind: LoadCaseKind::Modal { modes: 4, use_pdelta: false } });
    let f = constant_spectrum(&mut m, sa);
    let case = rs_case(&mut m, modal, vec![SpectrumLoad { direction: 0, function: f, scale: 1.0 }], ModalCombination::Cqc, DirectionalCombination::Srss);
    let r = analyze(&m).unwrap();
    let s = spectrum_result(&r, case);
    let k = 3.0 * ei / l.powi(3);
    let accel = sa * GRAVITY;
    assert_close(s.max.displacements[&js[1]][0], accel * mass / k, 1e-9, "spectral displacement");
    assert_close(s.max.base_reaction[0], mass * accel, 1e-9, "base shear");
    assert_close(s.min.base_reaction[0], -mass * accel, 1e-9, "negative envelope");
    let fr = s.max.frames.values().next().unwrap();
    assert_close(fr.forces[0][5].abs(), mass * accel * l, 1e-9, "base moment");
    assert!(s.max.displacements[&js[1]][2].abs() < 1e-12, "no vertical response to X shaking");
}

#[test]
fn spectrum_two_mass_column_matches_hand_cqc_and_srss() {
    let (h, mass, ei): (f64, f64, f64) = (3.0, 1.0e4, 4.0e6);
    let spectrum_points = vec![[0.0, 0.3], [0.2, 1.0], [0.6, 1.0], [3.0, 0.2]];
    // Hand solution from the lateral flexibility matrix of a cantilever.
    let f11 = h.powi(3) / (3.0 * ei);
    let f22 = (2.0 * h).powi(3) / (3.0 * ei);
    let f12 = 5.0 * h.powi(3) / (6.0 * ei);
    let det = f11 * f22 - f12 * f12;
    let k = [[f22 / det, -f12 / det], [-f12 / det, f11 / det]];
    // det(K - w² m I) = 0
    let tr = (k[0][0] + k[1][1]) / mass;
    let dt = (k[0][0] * k[1][1] - k[0][1] * k[1][0]) / (mass * mass);
    let disc = (tr * tr / 4.0 - dt).sqrt();
    let w2 = [tr / 2.0 - disc, tr / 2.0 + disc];
    let sa_of = |t: f64| {
        let p = &spectrum_points;
        if t <= p[0][0] {
            return p[0][1];
        }
        for w in p.windows(2) {
            if t <= w[1][0] {
                return w[0][1] + (w[1][1] - w[0][1]) * (t - w[0][0]) / (w[1][0] - w[0][0]);
            }
        }
        p.last().unwrap()[1]
    };
    let mut top = [0.0; 2];
    let mut omega = [0.0; 2];
    for n in 0..2 {
        // Mode shape [1, phi2] from the first row of (K - w² M) φ = 0.
        let phi2 = -(k[0][0] - w2[n] * mass) / k[0][1];
        let norm = (mass * (1.0 + phi2 * phi2)).sqrt();
        let phi = [1.0 / norm, phi2 / norm];
        let gamma = mass * (phi[0] + phi[1]);
        omega[n] = w2[n].sqrt();
        let t = 2.0 * PI / omega[n];
        top[n] = gamma * sa_of(t) * GRAVITY / w2[n] * phi[1];
    }
    let zeta: f64 = 0.05;
    let b = omega[1] / omega[0];
    let rho = 8.0 * zeta * zeta * (1.0 + b) * b.powf(1.5) / ((1.0 - b * b).powi(2) + 4.0 * zeta * zeta * b * (1.0 + b).powi(2));
    let cqc = (top[0] * top[0] + top[1] * top[1] + 2.0 * rho * top[0] * top[1]).sqrt();
    let srss = (top[0] * top[0] + top[1] * top[1]).sqrt();

    for (method, expected) in [(ModalCombination::Cqc, cqc), (ModalCombination::Srss, srss)] {
        let (mut m, js) = lumped_column(&[h, 2.0 * h], mass, ei, true, 0.0);
        let modal = m.cases.insert(LoadCase { name: "MODAL".into(), kind: LoadCaseKind::Modal { modes: 4, use_pdelta: false } });
        let f = m.spectra.insert(SpectrumFunction { name: "S".into(), kind: SpectrumKind::UserDefined { points: spectrum_points.clone() } });
        let case = rs_case(&mut m, modal, vec![SpectrumLoad { direction: 0, function: f, scale: 1.0 }], method, DirectionalCombination::Srss);
        let r = analyze(&m).unwrap();
        let s = spectrum_result(&r, case);
        assert_close(s.max.displacements[&js[2]][0], expected, 1e-8, method.label());
    }
}

#[test]
fn spectrum_directional_combinations() {
    let (l, mass, ei, sa) = (3.0, 5.0e3, 2.0e6, 0.5);
    let v = mass * sa * GRAVITY;
    let component = v * l / 2f64.sqrt();
    for (dc, expected) in [
        (DirectionalCombination::Srss, v * l),
        (DirectionalCombination::Abs, 2.0 * component),
        (DirectionalCombination::Percent30, 1.3 * component),
    ] {
        // Square column with local axes at 45°: X and Y shaking each load both M2 and M3.
        let (mut m, _) = lumped_column(&[l], mass, ei, false, 45.0);
        let modal = m.cases.insert(LoadCase { name: "MODAL".into(), kind: LoadCaseKind::Modal { modes: 6, use_pdelta: false } });
        let f = constant_spectrum(&mut m, sa);
        let loads = vec![
            SpectrumLoad { direction: 0, function: f, scale: 1.0 },
            SpectrumLoad { direction: 1, function: f, scale: 1.0 },
        ];
        let case = rs_case(&mut m, modal, loads, ModalCombination::Cqc, dc);
        let r = analyze(&m).unwrap();
        let fr = spectrum_result(&r, case).max.frames.values().next().unwrap().clone();
        // Two equal periods: eigenvector convergence limits agreement to ~1e-8.
        assert_close(fr.forces[0][5], expected, 1e-6, dc.label());
        assert_close(fr.forces[0][4], expected, 1e-6, dc.label());
    }
}

#[test]
fn spectrum_cases_enter_combinations() {
    let (mut m, js) = lumped_column(&[4.0], 1.0e4, 5.0e6, true, 0.0);
    let (pat, dead) = m.add_pattern_with_case("LAT", PatternType::Other, 0.0);
    m.add_joint_load(pat, js[1], [1.0e3, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let modal = m.cases.insert(LoadCase { name: "MODAL".into(), kind: LoadCaseKind::Modal { modes: 2, use_pdelta: false } });
    let f = constant_spectrum(&mut m, 0.2);
    let rs = rs_case(&mut m, modal, vec![SpectrumLoad { direction: 0, function: f, scale: 1.0 }], ModalCombination::Srss, DirectionalCombination::Srss);
    let combo = m.add_combo("D+E", ComboType::LinearAdd, &[(ResultSource::Case(dead), 1.0), (ResultSource::Case(rs), 1.0)]);
    let r = analyze(&m).unwrap();
    let d = static_result(&r, dead).displacements[&js[1]][0];
    let e = spectrum_result(&r, rs).max.displacements[&js[1]][0];
    let c = &r.combos[&combo];
    assert_close(c.max.displacements[&js[1]][0], d + e, 1e-12, "D+E max");
    assert_close(c.min.displacements[&js[1]][0], d - e, 1e-12, "D+E min");
    // Deleting the modal case removes the dependent spectrum case and its combo items.
    m.delete_case(modal);
    assert!(m.cases.get(rs).is_none());
    assert!(m.validate().iter().all(|i| i.severity != Severity::Error));
}
