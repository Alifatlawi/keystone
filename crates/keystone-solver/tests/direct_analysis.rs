//! AISC 360-16 direct analysis method (Chapter C) in the P-Delta analysis and
//! notional loads (C2.2b), against hand calculations.
//!
//! Exact second-order sway of a cantilever of height h with axial compression
//! P and tip load H (stiffness EI): Δ = H/(P·k)·(tan kh − kh), k = √(P/EI).
//! A column fixed at the base whose top sways without rotating is two such
//! cantilevers of height h/2 (inflection point at mid-height).

use keystone_core::*;
use keystone_loads::notional;
use keystone_solver::*;

mod parity;
use parity::analyze;

const E: f64 = 200.0e9;

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    let err = (actual - expected).abs() / expected.abs().max(1e-300);
    assert!(err <= rel, "{what}: got {actual:.9e}, expected {expected:.9e} (rel err {err:.2e})");
}

fn static_result(r: &AnalysisResults, case: CaseId) -> &StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s,
        _ => panic!("not static"),
    }
}

fn material(m: &mut Model, name: &str, kind: MaterialKind, fy: f64) -> MaterialId {
    m.materials.insert(Material {
        name: name.into(),
        kind,
        e: E,
        nu: 0.3,
        alpha: 1.2e-5,
        unit_weight: 0.0,
        unit_mass: 0.0,
        fy,
        fu: 0.0,
        fc: 0.0,
        grade: None,
    })
}

fn general(m: &mut Model, name: &str, mat: MaterialId, area: f64, i: f64) -> SectionId {
    let p = SectionProperties { area, torsion: 1.0e-5, i33: i, i22: i, ..Default::default() };
    m.sections.insert(FrameSection::new(name, mat, SectionShape::General(p)))
}

/// A vertical member from `base` to `top` divided into `n` frame objects.
fn column(m: &mut Model, sec: SectionId, x: f64, h: f64, n: usize) -> Vec<JointId> {
    let js: Vec<JointId> = (0..=n).map(|k| m.add_joint([x, 0.0, h * k as f64 / n as f64])).collect();
    for w in js.windows(2) {
        m.add_frame(w[0], w[1], sec);
    }
    js
}

/// Cantilever of height 4 m (A = 0.01 m², I = 2·10⁻⁴ m⁴, Fy = 345 MPa) with
/// `p` on top in the P-Delta loads and a lateral 10 kN case using P-Delta.
fn sway_column(p: f64, kind: MaterialKind, dam: Option<DirectAnalysis>) -> (Model, CaseId, JointId, JointId) {
    let mut m = Model::new("sway column");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let mat = material(&mut m, "STEEL", kind, 345.0e6);
    let sec = general(&mut m, "COL", mat, 0.01, 2.0e-4);
    let js = column(&mut m, sec, 0.0, 4.0, 10);
    let (base, top) = (js[0], *js.last().unwrap());
    m.joints[base].restraint = restraint::FIXED;
    let gravity = m.add_pattern("GRAV", PatternType::Dead, 0.0);
    m.add_joint_load(gravity, top, [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
    let lateral = m.add_pattern("LAT", PatternType::Wind, 0.0);
    m.add_joint_load(lateral, top, [10.0e3, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.options.p_delta = Some(PDeltaOptions {
        loads: vec![PatternFactor { pattern: gravity, factor: 1.0 }],
        max_iterations: 50,
        tolerance: 1e-10,
        direct_analysis: dam,
    });
    let case = m.cases.insert(LoadCase::new("LAT-PD", LoadCaseKind::LinearStatic { loads: vec![PatternFactor { pattern: lateral, factor: 1.0 }], use_pdelta: true }));
    (m, case, base, top)
}

fn cantilever_drift(h: f64, p: f64, ei: f64, hl: f64) -> f64 {
    let k = (p / ei).sqrt();
    hl / (p * k) * ((k * h).tan() - k * h)
}

#[test]
fn sway_column_with_reduced_stiffness_and_iterated_tau_b() {
    // Pr = 2500 kN, Pns = Fy·Ag = 345·10⁶·0.01 = 3450 kN.
    // αPr/Pns = 2500/3450 = 0.72464 > 0.5 → τb = 4·0.72464·(1 − 0.72464) = 0.79815 (C2-2b).
    // EI* = 0.8·τb·EI = 0.8·0.79815·200·10⁹·2·10⁻⁴ = 2.55409·10⁷ N·m².
    // k = √(2.5·10⁶/2.55409·10⁷) = 0.312862 1/m, kh = 1.251447, tan kh = 3.024182.
    // Δ = 10⁴/(2.5·10⁶·0.312862)·(3.024182 − 1.251447) = 0.0226648 m
    // (first order with EI*: H·h³/(3EI*) = 0.0083526 m; amplification 2.71).
    // Base moment M = H·h + P·Δ = 40 000 + 2.5·10⁶·0.0226648 = 96 662 N·m.
    let dam = DirectAnalysis { tau_b: TauB::Iterate, asd: false };
    let (m, case, base, top) = sway_column(2.5e6, MaterialKind::Steel, Some(dam));
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let ei_star = 0.8 * 0.798_151_6 * E * 2.0e-4;
    assert_close(cantilever_drift(4.0, 2.5e6, ei_star, 1.0e4), 0.022_664_8, 1e-5, "hand value");
    assert_close(s.displacements[&top][0], 0.022_664_8, 2e-4, "second-order drift with 0.8·τb·EI");
    assert_close(s.reactions[&base][4].abs(), 96_662.0, 2e-4, "second-order base moment");
    // Without the direct analysis method: Δ = 0.0089185 m with the full EI.
    let (m, case, _, top) = sway_column(2.5e6, MaterialKind::Steel, None);
    let r = analyze(&m).unwrap();
    assert_close(static_result(&r, case).displacements[&top][0], 0.008_918_52, 2e-4, "P-Delta with full stiffness");
}

#[test]
fn asd_basis_scales_the_pdelta_forces_by_alpha() {
    // ASD-level P-Delta load 1250 kN; α = 1.6 → αPr = 2000 kN for the
    // geometric stiffness and τb (C2.1(4)).
    // αPr/Pns = 2000/3450 = 0.57971 → τb = 4·0.57971·0.42029 = 0.97459.
    // EI* = 0.8·0.97459·4·10⁷ = 3.11867·10⁷ N·m²; k = √(2·10⁶/3.11867·10⁷) = 0.253239.
    // Δ = 10⁴/(2·10⁶·0.253239)·(tan 1.012955 − 1.012955) = 0.0116441 m: the
    // response of the 1.6× analysis divided by 1.6.
    let dam = DirectAnalysis { tau_b: TauB::Iterate, asd: true };
    let (m, case, _, top) = sway_column(1.25e6, MaterialKind::Steel, Some(dam));
    let r = analyze(&m).unwrap();
    assert_close(static_result(&r, case).displacements[&top][0], 0.011_644_1, 2e-4, "ASD drift");
}

#[test]
fn tau_b_one_and_non_steel_members() {
    // τb = 1: EI* = 0.8·4·10⁷ = 3.2·10⁷; k = √(2.5·10⁶/3.2·10⁷) = 0.279508,
    // kh = 1.118034, tan kh = 2.055640 → Δ = 10⁴/(2.5·10⁶·0.279508)·0.937606 = 0.0134179 m.
    let dam = DirectAnalysis { tau_b: TauB::One, asd: false };
    let (m, case, _, top) = sway_column(2.5e6, MaterialKind::Steel, Some(dam));
    let r = analyze(&m).unwrap();
    let expected = cantilever_drift(4.0, 2.5e6, 0.8 * E * 2.0e-4, 1.0e4);
    assert_close(expected, 0.013_417_9, 1e-5, "hand value");
    assert_close(static_result(&r, case).displacements[&top][0], expected, 2e-4, "τb = 1");
    // A concrete column is not reduced: same drift as plain P-Delta.
    let (m, case, _, top) = sway_column(2.5e6, MaterialKind::Concrete, Some(dam));
    let r = analyze(&m).unwrap();
    assert_close(static_result(&r, case).displacements[&top][0], 0.008_918_52, 2e-4, "concrete keeps EI");
}

#[test]
fn modal_cases_keep_the_unreduced_stiffness() {
    let dam = DirectAnalysis { tau_b: TauB::One, asd: false };
    let periods = |dam: Option<DirectAnalysis>| {
        let (mut m, _, _, top) = sway_column(1.0e6, MaterialKind::Steel, dam);
        m.joints[top].mass = [1.0e4, 0.0, 1.0e4, 0.0, 0.0, 0.0];
        m.options.mass_source.joint_mass = true;
        let modal = m.cases.insert(LoadCase::new("MODAL", LoadCaseKind::Modal { modes: 1, use_pdelta: true, target: None }));
        let r = analyze(&m).unwrap();
        r.modal(modal).unwrap().modes[0].period
    };
    assert_close(periods(Some(dam)), periods(None), 1e-9, "modal period");
}

#[test]
fn portal_frame_drift_and_column_moments() {
    // Two steel columns h = 4 m (I = 5·10⁻⁵ m⁴) fixed at the base, joined by a
    // rigid beam, P = 1500 kN on each column and H = 20 kN at the top, τb = 1.
    // The columns are given a large area so that their axial shortening under
    // the overturning forces does not tilt the beam (the hand formula has
    // rotation-free column tops).
    // Each column sways with fixed ends: two cantilevers of h/2 with H/2.
    // EI* = 0.8·200·10⁹·5·10⁻⁵ = 8·10⁶ N·m²; k = √(1.5·10⁶/8·10⁶) = 0.433013,
    // k·h/2 = 0.866025, tan = 1.175837.
    // Δ = 2·(H/2)/(P·k)·(tan(kh/2) − kh/2) = 2·10⁴/(1.5·10⁶·0.433013)·0.309812 = 0.0095389 m
    // (first order H·h³/(24EI*) = 0.0066667 m, amplification 1.43).
    // Column end moment M = (H/2)(h/2) + P·Δ/2 = 20 000 + 7 154 = 27 154 N·m.
    let mut m = Model::new("portal");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let steel = material(&mut m, "STEEL", MaterialKind::Steel, 345.0e6);
    let stiff = material(&mut m, "RIGID", MaterialKind::Other, 0.0);
    let col = general(&mut m, "COL", steel, 10.0, 5.0e-5);
    let beam = general(&mut m, "BEAM", stiff, 1.0, 10.0);
    let left = column(&mut m, col, 0.0, 4.0, 8);
    let right = column(&mut m, col, 6.0, 4.0, 8);
    let (tl, tr) = (*left.last().unwrap(), *right.last().unwrap());
    m.add_frame(tl, tr, beam);
    for b in [left[0], right[0]] {
        m.joints[b].restraint = restraint::FIXED;
    }
    let gravity = m.add_pattern("GRAV", PatternType::Dead, 0.0);
    for t in [tl, tr] {
        m.add_joint_load(gravity, t, [0.0, 0.0, -1.5e6, 0.0, 0.0, 0.0]);
    }
    let lateral = m.add_pattern("LAT", PatternType::Wind, 0.0);
    m.add_joint_load(lateral, tl, [20.0e3, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.options.p_delta = Some(PDeltaOptions {
        loads: vec![PatternFactor { pattern: gravity, factor: 1.0 }],
        max_iterations: 50,
        tolerance: 1e-10,
        direct_analysis: Some(DirectAnalysis { tau_b: TauB::One, asd: false }),
    });
    let case = m.cases.insert(LoadCase::new("LAT-PD", LoadCaseKind::LinearStatic { loads: vec![PatternFactor { pattern: lateral, factor: 1.0 }], use_pdelta: true }));
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    assert_close(s.displacements[&tl][0], 0.009_538_9, 5e-4, "portal drift");
    for b in [left[0], right[0]] {
        assert_close(s.reactions[&b][4].abs(), 27_154.0, 5e-4, "column base moment");
    }
}

#[test]
fn notional_loads_are_a_fraction_of_the_gravity_at_each_joint() {
    // Portal 6 m wide, 4 m high; the beam (3 frame objects) carries 20 kN/m
    // and the left column top a 100 kN joint load.
    // Yi: beam ends 20·2/2 = 20 kN from their own piece, interior beam joints
    // 2 m · 20 kN/m = 40 kN; left top 20 + 100 = 120 kN; total 220 kN.
    // Ni = 0.002·Yi: 240 N (left top), 80 N (beam joints), 40 N (right top);
    // sum 0.002·220 kN = 440 N, carried by the supports.
    let mut m = Model::new("notional");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let steel = material(&mut m, "STEEL", MaterialKind::Steel, 345.0e6);
    let sec = general(&mut m, "S", steel, 0.01, 1.0e-4);
    let left = column(&mut m, sec, 0.0, 4.0, 1);
    let right = column(&mut m, sec, 6.0, 4.0, 1);
    let (tl, tr) = (left[1], right[1]);
    let b1 = m.add_joint([2.0, 0.0, 4.0]);
    let b2 = m.add_joint([4.0, 0.0, 4.0]);
    let beams = [m.add_frame(tl, b1, sec), m.add_frame(b1, b2, sec), m.add_frame(b2, tr, sec)];
    for b in [left[0], right[0]] {
        m.joints[b].restraint = restraint::FIXED;
    }
    let (dead, dead_case) = m.add_pattern_with_case("DEAD", PatternType::Dead, 0.0);
    for f in beams {
        m.add_frame_load(dead, f, FrameLoadKind::uniform(LoadDirection::Gravity, 20.0e3));
    }
    m.add_joint_load(dead, tl, [0.0, 0.0, -100.0e3, 0.0, 0.0, 0.0]);
    let y: std::collections::BTreeMap<JointId, f64> = gravity_joint_loads(&m, dead).unwrap().into_iter().collect();
    assert_close(y[&tl], 120.0e3, 1e-12, "Y at the left top");
    assert_close(y[&b1], 40.0e3, 1e-12, "Y at a beam joint");
    assert_close(y[&tr], 20.0e3, 1e-12, "Y at the right top");

    let out = notional::add_notional_patterns(
        &mut m,
        &notional::NotionalSpec { gravity: vec![dead], directions: vec![NotionalDirection::X], ratio: 0.002 },
    );
    let n = out.patterns[0];
    let f: std::collections::BTreeMap<JointId, [f64; 3]> = pattern_joint_forces(&m, n).unwrap().into_iter().collect();
    assert_close(f[&tl][0], 240.0, 1e-12, "N at the left top");
    assert_close(f[&b2][0], 80.0, 1e-12, "N at a beam joint");
    assert_close(f[&tr][0], 40.0, 1e-12, "N at the right top");
    assert!(f.values().all(|v| v[1] == 0.0 && v[2] == 0.0));

    let r = analyze(&m).unwrap();
    let total = static_result(&r, dead_case).base_reaction[2];
    assert_close(total, 220.0e3, 1e-9, "gravity");
    let ncase = out.cases[0];
    assert_close(static_result(&r, ncase).base_reaction[0], -0.002 * total, 1e-9, "notional base shear");
}


#[test]
fn given_pns_replaces_fy_ag_for_tau_b() {
    // AISC 360 C2.3: a front end may give Pns (Fy·Ae of a slender-element
    // section). Pns = 3000 kN: αPr/Pns = 2500/3000 = 0.833333 →
    // τb = 4·0.833333·0.166667 = 0.555556; EI* = 0.8·τb·EI.
    let dam = DirectAnalysis { tau_b: TauB::Iterate, asd: false };
    let (m, case, _, top) = sway_column(2.5e6, MaterialKind::Steel, Some(dam));
    let inputs = AnalysisInputs { pns: m.frames.ids().map(|f| (f, 3.0e6)).collect() };
    let r = analyze_with(&m, &inputs).unwrap();
    let ei_star = 0.8 * (4.0 * 2.5 / 3.0 * (1.0 - 2.5 / 3.0)) * E * 2.0e-4;
    assert_close(static_result(&r, case).displacements[&top][0], cantilever_drift(4.0, 2.5e6, ei_star, 1.0e4), 2e-4, "drift with the given Pns");
    // Empty inputs are the plain analysis, bit for bit.
    let plain = keystone_solver::analyze(&m).unwrap();
    let empty = analyze_with(&m, &AnalysisInputs::default()).unwrap();
    assert_eq!(static_result(&plain, case).displacements[&top], static_result(&empty, case).displacements[&top]);
}
