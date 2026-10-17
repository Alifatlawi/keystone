//! Joint constraints (body, diaphragm, plate, rod, beam, equal, local, weld)
//! against hand calculations: rigid links that carry forces and moments,
//! equal displacements, welded coincident joints, rotated joints, mass
//! transfer to the master, and constraint forces that balance.

use keystone_core::*;
use keystone_solver::*;

mod parity;
use parity::analyze;

const E: f64 = 200.0e9;
const NU: f64 = 0.25;
const A: f64 = 0.01;
const I: f64 = 2.0e-5;
const J: f64 = 3.0e-5;

fn g() -> f64 {
    E / (2.0 * (1.0 + NU))
}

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

/// A model with a massless square section (I22 = I33 = I, no shear
/// deformation) and a load pattern with its case.
fn setup() -> (Model, SectionId, PatternId, CaseId) {
    let mut m = Model::new("constraints");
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
    let props = SectionProperties { area: A, torsion: J, i33: I, i22: I, ..Default::default() };
    let sec = m.sections.insert(FrameSection::new("S", mat, SectionShape::General(props)));
    let (p, c) = m.add_pattern_with_case("P", PatternType::Live, 0.0);
    (m, sec, p, c)
}

/// A cantilever column fixed at `base`, height `h`; returns its top joint.
fn column(m: &mut Model, sec: SectionId, base: [f64; 3], h: f64) -> JointId {
    let b = m.add_joint(base);
    m.joints[b].restraint = restraint::FIXED;
    let t = m.add_joint([base[0], base[1], base[2] + h]);
    m.add_frame(b, t, sec);
    t
}

fn constrain(m: &mut Model, name: &str, kind: ConstraintKind, joints: &[JointId]) -> ConstraintId {
    let c = m.constraints.insert(JointConstraint { name: name.into(), kind });
    for &j in joints {
        m.joints[j].constraints.push(c);
    }
    c
}

#[test]
fn body_constraint_carries_force_and_moment_to_the_column() {
    // A joint B at e from the top of a cantilever column, tied to it by a
    // body constraint only (no element): a vertical load at B reaches the
    // column as P and the moment P·e.
    let (mut m, sec, pat, case) = setup();
    let (h, e, p) = (3.0, 0.8, 1.0e4);
    let a = column(&mut m, sec, [0.0, 0.0, 0.0], h);
    let b = m.add_joint([e, 0.0, h]);
    constrain(&mut m, "B1", ConstraintKind::Body { dofs: [true; 6] }, &[a, b]);
    m.add_joint_load(pat, b, [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let ua = s.displacements[&a];
    let ub = s.displacements[&b];
    // Column along Z: moment about Y bends it in X (I33 = I22 = I).
    let mom = p * e;
    assert_close(ua[4], mom * h / (E * I), 1e-9, "top rotation θy");
    assert_close(ua[0], mom * h * h / (2.0 * E * I), 1e-9, "top sway");
    assert_close(ua[2], -p * h / (E * A), 1e-9, "top shortening");
    // B moves with the top as a rigid body: uz = uz_A − θy·e, same rotations.
    assert_close(ub[2], ua[2] - ua[4] * e, 1e-9, "B vertical");
    assert_close(ub[4], ua[4], 1e-12, "B rotation");
    // Base reaction: the load and its moment about the origin.
    assert_close(s.base_reaction[2], p, 1e-12, "base Fz");
    assert_close(s.base_reaction[4], -mom, 1e-9, "base My");
    // Constraint forces: B is held up by the constraint (P), the column top
    // receives −P and the moment P·e; together they balance.
    let cb = s.constraint_forces[&b];
    let ca = s.constraint_forces[&a];
    assert_close(cb[2], p, 1e-9, "constraint force on B");
    assert_close(ca[2], -p, 1e-9, "constraint force on A");
    assert_close(ca[4], mom, 1e-9, "constraint moment on A");
    let kind = ConstraintKind::Body { dofs: [true; 6] };
    let imbalance = kind.imbalance(&[(m.joints[a].position, ca), (m.joints[b].position, cb)]);
    assert!(imbalance < 1e-9 * p, "imbalance {imbalance}");
}

#[test]
fn section_cut_through_a_body_constraint_takes_its_force() {
    // The body test's link from the column top A to the loaded joint B, cut
    // half way between them: the summed side (B) passes P down and, about A,
    // the moment P·e.
    let (mut m, sec, pat, case) = setup();
    let (h, e, p) = (3.0, 0.8, 1.0e4);
    let a = column(&mut m, sec, [0.0, 0.0, 0.0], h);
    let b = m.add_joint([e, 0.0, h]);
    constrain(&mut m, "B1", ConstraintKind::Body { dofs: [true; 6] }, &[a, b]);
    m.add_joint_load(pat, b, [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
    let cut = SectionCut {
        name: "LINK".into(),
        definition: CutDefinition::Plane { point: [e / 2.0, 0.0, h], normal: [1.0, 0.0, 0.0], negative: false, limit: None },
        origin: CutOrigin::Point([0.0, 0.0, h]),
        axes: CutAxes::Global,
    };
    let g = post::section_cuts::prepare(&m, &analysis_mesh(&m).unwrap(), &cut).unwrap();
    assert_eq!(g.contributions.len(), 1);
    let r = analyze(&m).unwrap();
    let f = g.evaluate(&m, static_result(&r, case));
    assert_close(f[2], -p, 1e-9, "F3");
    assert_close(f[4], p * e, 1e-9, "M2");
    for k in [0, 1, 3, 5] {
        assert!(f[k].abs() < 1e-9 * p, "{k}: {f:?}");
    }
}

#[test]
fn equal_constraint_makes_displacements_equal() {
    // Two cantilevers of different height tied in UX at their tops: they
    // share the load in proportion to their stiffness 3EI/h³.
    let (mut m, sec, pat, case) = setup();
    let (h1, h2, p) = (3.0, 4.0, 2.0e3);
    let t1 = column(&mut m, sec, [0.0, 0.0, 0.0], h1);
    let t2 = column(&mut m, sec, [5.0, 0.0, 0.0], h2);
    constrain(&mut m, "E1", ConstraintKind::Equal { dofs: [true, false, false, false, false, false] }, &[t1, t2]);
    m.add_joint_load(pat, t1, [p, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.add_joint_load(pat, t2, [0.0, p, 0.0, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let (k1, k2) = (3.0 * E * I / h1.powi(3), 3.0 * E * I / h2.powi(3));
    let u = p / (k1 + k2);
    assert_close(s.displacements[&t1][0], u, 1e-9, "UX of top 1");
    assert_close(s.displacements[&t2][0], u, 1e-9, "UX of top 2");
    // UY is not constrained: only column 2 takes its load.
    assert_close(s.displacements[&t2][1], p / k2, 1e-9, "UY of top 2");
    assert!(s.displacements[&t1][1].abs() < 1e-15);
    // The constraint pulls column 2 with k2·u and holds column 1 back as much.
    assert_close(s.constraint_forces[&t2][0], k2 * u, 1e-9, "constraint force on 2");
    assert_close(s.constraint_forces[&t1][0], -k2 * u, 1e-9, "constraint force on 1");
    assert_eq!(s.constraint_forces[&t1][1], 0.0);
    // A Rod along X is the same thing here.
    let mut rod = m.clone();
    let c = rod.constraints.ids().next().unwrap();
    rod.constraints[c].kind = ConstraintKind::Rod { axis: ConstraintAxis::X };
    let rr = analyze(&rod).unwrap();
    assert_close(static_result(&rr, case).displacements[&t2][0], u, 1e-9, "rod");
}

#[test]
fn weld_connects_coincident_joints() {
    // Two cantilever segments stacked with a gap of 0.4 mm between the top of
    // the lower and the bottom of the upper one: a weld (1 mm) joins them into
    // one cantilever; a third joint 5 mm away stays out.
    let (mut m, sec, pat, case) = setup();
    let (h, p) = (2.0, 1.0e3);
    let mid = column(&mut m, sec, [0.0, 0.0, 0.0], h);
    let mid2 = m.add_joint([0.0, 0.0004, h]);
    let top = m.add_joint([0.0, 0.0004, 2.0 * h]);
    m.add_frame(mid2, top, sec);
    let stray = m.add_joint([0.005, 0.0, h]);
    constrain(&mut m, "W1", ConstraintKind::Weld { dofs: [true; 6], tolerance: 0.001 }, &[mid, mid2, stray]);
    m.add_joint_load(pat, top, [p, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let l = 2.0 * h;
    assert_close(s.displacements[&top][0], p * l.powi(3) / (3.0 * E * I), 1e-6, "tip deflection of the welded cantilever");
    assert!(s.displacements[&stray].iter().all(|v| *v == 0.0), "the stray joint is not welded");
    assert!(!s.constraint_forces.contains_key(&stray));
    // Without the weld the upper segment is loose.
    let mut loose = m.clone();
    loose.constraints = Arena::new();
    for j in loose.joints.ids().collect::<Vec<_>>() {
        loose.joints[j].constraints.clear();
    }
    assert!(keystone_solver::analyze(&loose).is_err());
}

#[test]
fn local_constraint_follows_rotated_joint_axes() {
    // Top 1 has local axes turned 90° about Z (local 1 = global Y); top 2 is
    // global. A Local constraint on U1 ties UY of top 1 to UX of top 2.
    let (mut m, sec, pat, case) = setup();
    let (h, p) = (3.0, 1.5e3);
    let t1 = column(&mut m, sec, [0.0, 0.0, 0.0], h);
    let t2 = column(&mut m, sec, [4.0, 0.0, 0.0], h);
    m.joints[t1].local_axes = Some([90.0, 0.0, 0.0]);
    constrain(&mut m, "L1", ConstraintKind::Local { dofs: [true, false, false, false, false, false] }, &[t1, t2]);
    m.add_joint_load(pat, t2, [p, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let k = 3.0 * E * I / h.powi(3);
    assert_close(s.displacements[&t2][0], p / (2.0 * k), 1e-9, "UX of top 2");
    assert_close(s.displacements[&t1][1], p / (2.0 * k), 1e-9, "UY of top 1 (its local 1)");
    assert!(s.displacements[&t1][0].abs() < 1e-12 * p / k, "UX of top 1");
    // The constraint force on top 1 acts along its local 1 (global Y).
    assert_close(s.constraint_forces[&t1][1], k * p / (2.0 * k), 1e-9, "constraint force on top 1");
    assert!(s.constraint_forces[&t1][0].abs() < 1e-9 * p);
    // An Equal constraint (global UX) would leave top 1 unmoved.
    let mut eq = m.clone();
    let c = eq.constraints.ids().next().unwrap();
    eq.constraints[c].kind = ConstraintKind::Equal { dofs: [true, false, false, false, false, false] };
    let re = analyze(&eq).unwrap();
    assert!(re.warnings.iter().any(|w| w.text.contains("has local axes and is left out of constraint 'L1'")), "{:?}", re.warnings);
}

#[test]
fn plate_constraint_ties_two_cantilevers_out_of_plane() {
    // Two horizontal cantilevers along X at y = 0 and y = 2; their tips are
    // in a plate constraint (normal Z). A load P down at tip 1: half of it
    // bends both beams alike, the other half twists the "plate", resisted by
    // the beams guided at their tips (12EI/L³) and their torsion (GJ/L).
    let (mut m, sec, pat, case) = setup();
    let (l, d, p) = (4.0, 2.0, 1.0e3);
    let mut tips = Vec::new();
    for y in [0.0, d] {
        let a = m.add_joint([0.0, y, 0.0]);
        m.joints[a].restraint = restraint::FIXED;
        let b = m.add_joint([l, y, 0.0]);
        m.add_frame(a, b, sec);
        tips.push(b);
    }
    constrain(&mut m, "P1", ConstraintKind::Plate { axis: ConstraintAxis::Z }, &tips);
    m.add_joint_load(pat, tips[0], [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let sym = (p / 2.0) * l.powi(3) / (3.0 * E * I);
    let twist = (p * d / 2.0) / (2.0 * 12.0 * E * I / l.powi(3) * (d / 2.0).powi(2) + 2.0 * g() * J / l);
    assert_close(-s.displacements[&tips[0]][2], sym + twist * d / 2.0, 1e-9, "tip 1");
    assert_close(-s.displacements[&tips[1]][2], sym - twist * d / 2.0, 1e-9, "tip 2");
    // The same with a body constraint restricted to UZ, RX, RY.
    let mut body = m.clone();
    let c = body.constraints.ids().next().unwrap();
    body.constraints[c].kind = ConstraintKind::Body { dofs: [false, false, true, true, true, false] };
    let rb = analyze(&body).unwrap();
    for t in &tips {
        assert_close(static_result(&rb, case).displacements[t][2], s.displacements[t][2], 1e-12, "body = plate");
    }
}

#[test]
fn beam_constraint_carries_shear_and_moment_along_its_axis() {
    // A cantilever along X and a joint B at e beyond its tip, tied by a beam
    // constraint along X: a load at B reaches the tip as P and P·e.
    let (mut m, sec, pat, case) = setup();
    let (l, e, p) = (3.0, 0.5, 1.0e3);
    let a = m.add_joint([0.0, 0.0, 0.0]);
    m.joints[a].restraint = restraint::FIXED;
    let tip = m.add_joint([l, 0.0, 0.0]);
    m.add_frame(a, tip, sec);
    let b = m.add_joint([l + e, 0.0, 0.0]);
    m.joints[b].restraint = [true, false, false, true, false, false];
    constrain(&mut m, "BM", ConstraintKind::Beam { axis: ConstraintAxis::X }, &[tip, b]);
    m.add_joint_load(pat, b, [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let w = -p * l.powi(3) / (3.0 * E * I) - p * e * l * l / (2.0 * E * I);
    let theta = p * l * l / (2.0 * E * I) + p * e * l / (E * I);
    let ut = s.displacements[&tip];
    assert_close(ut[2], w, 1e-9, "tip deflection");
    assert_close(ut[4], theta, 1e-9, "tip rotation");
    assert_close(s.displacements[&b][2], w - theta * e, 1e-9, "B deflection");
}

/// A building storey of four columns with a rigid floor: as a floor
/// diaphragm or as a Diaphragm joint constraint.
fn storey(as_constraint: bool) -> (Model, Vec<JointId>, CaseId) {
    let (mut m, sec, pat, case) = setup();
    let tops: Vec<JointId> = [[0.0, 0.0], [6.0, 0.0], [6.0, 4.0], [0.0, 4.0]].iter().map(|p| column(&mut m, sec, [p[0], p[1], 0.0], 3.5)).collect();
    for k in 0..4 {
        m.add_frame(tops[k], tops[(k + 1) % 4], sec);
    }
    if as_constraint {
        constrain(&mut m, "D1", ConstraintKind::Diaphragm { axis: ConstraintAxis::Z }, &tops);
    } else {
        let d = m.diaphragms.insert(Diaphragm { name: "D1".into() });
        for &t in &tops {
            m.joints[t].diaphragm = Some(d);
        }
    }
    m.add_joint_load(pat, tops[1], [1.0e4, 3.0e3, -2.0e4, 0.0, 0.0, 0.0]);
    (m, tops, case)
}

#[test]
fn diaphragm_constraint_equals_the_floor_diaphragm() {
    let (floor, tops, case) = storey(false);
    let (constraint, _, _) = storey(true);
    let (a, b) = (analyze(&floor).unwrap(), analyze(&constraint).unwrap());
    for t in &tops {
        let (ua, ub) = (static_result(&a, case).displacements[t], static_result(&b, case).displacements[t]);
        for d in 0..6 {
            assert!((ua[d] - ub[d]).abs() <= 1e-10 * ua[d].abs().max(1e-6), "{d}: {ua:?} vs {ub:?}");
        }
    }
    // Floor diaphragms report no constraint forces (their result files stay
    // as they were); the constraint does, and they balance in the plane.
    assert!(static_result(&a, case).constraint_forces.is_empty());
    let s = static_result(&b, case);
    let forces: Vec<([f64; 3], [f64; 6])> = tops.iter().map(|t| (constraint.joints[*t].position, s.constraint_forces[t])).collect();
    let imbalance = ConstraintKind::Diaphragm { axis: ConstraintAxis::Z }.imbalance(&forces);
    assert!(imbalance < 1e-8 * 1.0e4, "imbalance {imbalance}");
    // In the plane only: no vertical constraint force.
    assert!(forces.iter().all(|f| f.1[2] == 0.0 && f.1[3] == 0.0 && f.1[4] == 0.0));
}

#[test]
fn diaphragm_axis_follows_the_model_turned_on_its_side() {
    // The storey turned by 90° about Y, (x, y, z) → (z, y, −x): its floor is
    // now normal to X, and a Diaphragm constraint about X gives the turned
    // displacements of the floor diaphragm about Z.
    let (m, tops, case) = storey(true);
    let turn = |p: [f64; 3]| [p[2], p[1], -p[0]];
    let mut t = m.clone();
    for j in t.joints.ids().collect::<Vec<_>>() {
        t.joints[j].position = turn(t.joints[j].position);
    }
    let c = t.constraints.ids().next().unwrap();
    t.constraints[c].kind = ConstraintKind::Diaphragm { axis: ConstraintAxis::X };
    for l in t.joint_loads.iter_mut() {
        let f = l.values;
        let (a, b) = (turn([f[0], f[1], f[2]]), turn([f[3], f[4], f[5]]));
        l.values = [a[0], a[1], a[2], b[0], b[1], b[2]];
    }
    let (r0, r1) = (analyze(&m).unwrap(), analyze(&t).unwrap());
    for j in &tops {
        let u0 = static_result(&r0, case).displacements[j];
        let u1 = static_result(&r1, case).displacements[j];
        let (a, b) = (turn([u0[0], u0[1], u0[2]]), turn([u0[3], u0[4], u0[5]]));
        let expected = [a[0], a[1], a[2], b[0], b[1], b[2]];
        for d in 0..6 {
            assert!((u1[d] - expected[d]).abs() <= 1e-9 * expected.iter().fold(0.0f64, |m, v| m.max(v.abs())), "{d}: {u1:?} vs {expected:?}");
        }
    }
}

#[test]
fn constraint_mass_goes_to_the_master() {
    // Two masses m at ±d from the top of a massless column, tied to it by a
    // body constraint: sway in Y has the mass 2m and the column's 3EI/h³
    // (rotation about X carries no mass); torsion has the inertia 2m·d² and
    // GJ/h; the axial mode 2m and EA/h; sway in X couples with rotation about
    // Y (inertia 2m·d²): a 2 × 2 eigenproblem.
    let (mut m, sec, _, _) = setup();
    let (h, d, mass) = (3.0, 1.5, 2.0e3);
    let a = column(&mut m, sec, [0.0, 0.0, 0.0], h);
    let b1 = m.add_joint([d, 0.0, h]);
    let b2 = m.add_joint([-d, 0.0, h]);
    for b in [b1, b2] {
        m.joints[b].mass = [mass, mass, mass, 0.0, 0.0, 0.0];
    }
    constrain(&mut m, "B", ConstraintKind::Body { dofs: [true; 6] }, &[a, b1, b2]);
    let modal = m.cases.insert(LoadCase::new("Modal", LoadCaseKind::Modal { modes: 6, use_pdelta: false, target: None }));
    let r = analyze(&m).unwrap();
    let CaseResult::Modal(md) = &r.cases[&modal] else { panic!() };
    let omegas: Vec<f64> = md.modes.iter().map(|x| x.circular_frequency).collect();
    let k = E * I / h.powi(3);
    let (mt, it) = (2.0 * mass, 2.0 * mass * d * d);
    // UX–RY: det([12k − ω²·mt, −6hk; −6hk, 4h²k − ω²·it]) = 0.
    let (a2, b2c, c2) = (mt * it, -(12.0 * k * it + 4.0 * h * h * k * mt), 48.0 * h * h * k * k - 36.0 * h * h * k * k);
    let disc = (b2c * b2c - 4.0 * a2 * c2).sqrt();
    let expected = [
        (3.0 * k / mt).sqrt(),
        (g() * J / h / it).sqrt(),
        (E * A / h / mt).sqrt(),
        ((-b2c - disc) / (2.0 * a2)).sqrt(),
        ((-b2c + disc) / (2.0 * a2)).sqrt(),
    ];
    for w in expected {
        assert!(omegas.iter().any(|o| (o - w).abs() <= 1e-7 * w), "ω = {w:.6} not among {omegas:?}");
    }
    // The whole mass participates in X, Y and Z.
    assert_close(md.total_mass[0], mt, 1e-12, "total mass X");
    assert_close(md.total_mass[1], mt, 1e-12, "total mass Y");
    assert_close(md.total_mass[2], mt, 1e-12, "total mass Z");
}

#[test]
fn restraint_on_a_constrained_dof_governs() {
    let (mut m, sec, pat, case) = setup();
    let t1 = column(&mut m, sec, [0.0, 0.0, 0.0], 3.0);
    let t2 = m.add_joint([2.0, 0.0, 3.0]);
    m.joints[t2].restraint = [true, false, false, false, false, false];
    constrain(&mut m, "E", ConstraintKind::Equal { dofs: [true, true, false, false, false, false] }, &[t1, t2]);
    m.add_joint_load(pat, t1, [1.0e3, 1.0e3, 0.0, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    assert!(r.warnings.iter().any(|w| w.text.contains("restrained in UX and also in constraint 'E'")), "{:?}", r.warnings);
    let s = static_result(&r, case);
    // UX of t1 is free (t2 left the constraint in UX), UY equal.
    assert!(s.displacements[&t1][0] > 0.0 && s.displacements[&t2][0] == 0.0);
    assert_close(s.displacements[&t2][1], s.displacements[&t1][1], 1e-12, "UY equal");
}

#[test]
fn results_without_constraints_do_not_mention_them() {
    let (mut m, sec, pat, _) = setup();
    let t = column(&mut m, sec, [0.0, 0.0, 0.0], 3.0);
    m.add_joint_load(pat, t, [1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let json = serde_json::to_string(&analyze(&m).unwrap().cases).unwrap();
    assert!(!json.contains("constraint_forces"));
    assert!(!json.contains("springs"));
}

// ---- automatic axes ---------------------------------------------------------------

fn all_displacements(r: &AnalysisResults, case: CaseId) -> Vec<[f64; 6]> {
    static_result(r, case).displacements.values().copied().collect()
}

#[test]
fn auto_axis_is_the_normal_of_the_plane_of_the_joints() {
    // A floor in a horizontal plane: Auto is Z, bit for bit.
    let (m, _, case) = storey(true);
    let mut auto = m.clone();
    let c = auto.constraints.ids().next().unwrap();
    auto.constraints[c].kind = ConstraintKind::Diaphragm { axis: ConstraintAxis::Auto };
    let (r0, r1) = (analyze(&m).unwrap(), analyze(&auto).unwrap());
    assert_eq!(all_displacements(&r0, case), all_displacements(&r1, case));
    assert!(r1.warnings.iter().all(|w| !w.text.contains("Auto")), "{:?}", r1.warnings);
    // The same storey turned on its side (floor normal to X): Auto finds X.
    let turn = |p: [f64; 3]| [p[2], p[1], -p[0]];
    let mut t = auto.clone();
    for j in t.joints.ids().collect::<Vec<_>>() {
        t.joints[j].position = turn(t.joints[j].position);
    }
    let mut x = t.clone();
    x.constraints[c].kind = ConstraintKind::Diaphragm { axis: ConstraintAxis::X };
    let (ra, rx) = (analyze(&t).unwrap(), analyze(&x).unwrap());
    assert_eq!(all_displacements(&ra, case), all_displacements(&rx, case));
    assert_eq!(t.resolved_constraint_kind(c), (ConstraintKind::Diaphragm { axis: ConstraintAxis::X }, None));
}

#[test]
fn auto_rod_axis_is_the_line_of_the_joints() {
    // Two cantilever columns 4 m apart along Y, tops tied by a Rod: Auto is
    // Y, so the tops share a load along Y equally: δ = (P/2)·h³/(3EI).
    let (mut m, sec, pat, case) = setup();
    let h = 3.0;
    let a = column(&mut m, sec, [0.0, 0.0, 0.0], h);
    let b = column(&mut m, sec, [0.0, 4.0, 0.0], h);
    let c = constrain(&mut m, "R1", ConstraintKind::Rod { axis: ConstraintAxis::Auto }, &[a, b]);
    m.add_joint_load(pat, a, [0.0, 1.0e4, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(m.resolved_constraint_kind(c).0, ConstraintKind::Rod { axis: ConstraintAxis::Y });
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let delta = 0.5e4 * h.powi(3) / (3.0 * E * I);
    assert_close(s.displacements[&a][1], delta, 1e-9, "UY of the loaded top");
    assert_close(s.displacements[&b][1], delta, 1e-9, "UY of the other top");
}

#[test]
fn auto_axis_without_a_unique_plane_is_z_with_a_warning() {
    // A Diaphragm on two joints (a line, no plane): Z, and a warning.
    let (mut m, sec, pat, case) = setup();
    let a = column(&mut m, sec, [0.0, 0.0, 0.0], 3.0);
    let b = column(&mut m, sec, [5.0, 0.0, 0.0], 3.0);
    let c = constrain(&mut m, "D1", ConstraintKind::Diaphragm { axis: ConstraintAxis::Auto }, &[a, b]);
    m.add_joint_load(pat, a, [1.0e4, 2.0e3, 0.0, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    assert!(r.warnings.iter().any(|w| w.text.contains("D1") && w.text.contains("unique plane")), "{:?}", r.warnings);
    let mut z = m.clone();
    z.constraints[c].kind = ConstraintKind::Diaphragm { axis: ConstraintAxis::Z };
    assert_eq!(all_displacements(&r, case), all_displacements(&analyze(&z).unwrap(), case));
    // A sloping roof: the nearest global axis (Z) with a note that the
    // plane is turned.
    let (mut m, sec, _, _) = setup();
    let tops: Vec<JointId> = [[0.0, 0.0, 3.0], [6.0, 0.0, 3.0], [6.0, 4.0, 5.0], [0.0, 4.0, 5.0]]
        .iter()
        .map(|p| column(&mut m, sec, [p[0], p[1], 0.0], p[2]))
        .collect();
    let c = constrain(&mut m, "Roof", ConstraintKind::Diaphragm { axis: ConstraintAxis::Auto }, &tops);
    let (kind, note) = m.resolved_constraint_kind(c);
    assert_eq!(kind, ConstraintKind::Diaphragm { axis: ConstraintAxis::Z });
    assert!(note.is_some_and(|n| n.contains("turned")));
}

// ---- meshed areas -----------------------------------------------------------------

/// Four columns under a square slab (6 × 6 m, meshed 4 × 4) whose corners
/// are all (or, with `three`, three of them) in a Body constraint, under a
/// uniform load of 5 kN/m².
fn slab_on_columns(three: bool) -> (Model, AreaId, ConstraintId, Vec<JointId>, CaseId) {
    let (mut m, sec, pat, case) = setup();
    let (a, h, q) = (6.0, 3.0, 5.0e3);
    let tops: Vec<JointId> = [[0.0, 0.0], [a, 0.0], [a, a], [0.0, a]].iter().map(|p| column(&mut m, sec, [p[0], p[1], 0.0], h)).collect();
    let mat = m.materials.ids().next().unwrap();
    let shell = m.shell_sections.insert(ShellSection::new("Slab", mat, ShellKind::Shell, 0.05));
    let area = m.add_area(tops.clone(), shell);
    m.areas[area].mesh = Some(AreaMesh::new(MeshMethod::Divisions { n12: 4, n23: 4 }));
    m.add_area_load(pat, area, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: q });
    let c = constrain(&mut m, "B1", ConstraintKind::Body { dofs: [true; 6] }, &tops[..if three { 3 } else { 4 }]);
    (m, area, c, tops, case)
}

#[test]
fn generated_joints_of_a_meshed_area_join_the_constraint_of_its_corners() {
    // With every corner in the Body constraint the whole slab is rigid: it
    // settles uniformly by the columns' shortening, W·h/(4·EA).
    let (m, area, c, tops, case) = slab_on_columns(false);
    let r = analyze(&m).unwrap();
    assert_eq!(r.mesh.generated_constraints.len(), r.mesh.generated.len());
    assert!(r.mesh.generated_constraints.iter().all(|(_, cs)| cs == &vec![c]));
    let s = static_result(&r, case);
    let settle = 5.0e3 * 36.0 * 3.0 / (4.0 * E * A);
    for d in &s.areas[&area].mesh.as_ref().unwrap().displacements {
        assert_close(-d[2], settle, 1e-9, "uniform settlement of the slab");
    }
    // The constraint forces, generated joints included, balance.
    let mut forces: Vec<([f64; 3], [f64; 6])> = tops.iter().map(|t| (m.joints[*t].position, s.constraint_forces[t])).collect();
    forces.extend(s.generated_constraint_forces.iter().map(|(k, f)| (r.mesh.generated[*k as usize], *f)));
    assert_eq!(s.generated_constraint_forces.len(), r.mesh.generated.len());
    let imbalance = ConstraintKind::Body { dofs: [true; 6] }.imbalance(&forces);
    assert!(imbalance < 1e-8 * 5.0e3 * 36.0, "imbalance {imbalance}");
    // With one corner outside the constraint the mesh joints stay free.
    let (m3, area3, _, _, _) = slab_on_columns(true);
    let r3 = analyze(&m3).unwrap();
    assert!(r3.mesh.generated_constraints.is_empty());
    let s3 = static_result(&r3, case);
    let w: Vec<f64> = s3.areas[&area3].mesh.as_ref().unwrap().displacements.iter().map(|d| d[2]).collect();
    assert!(w.iter().fold(0.0f64, |m, v| m.max((v - w[0]).abs())) > 1e-6, "the free slab bends");
}
