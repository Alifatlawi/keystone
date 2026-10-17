//! Loads entered in a user coordinate system against hand calculations.
//!
//! The system "S" is turned 30° about Z, then 20° about the turned X″
//! (origin (5, −2, 1)): by hand its axes are
//!   X′ = (cos 30, sin 30, 0),
//!   Y′ = (−sin 30·cos 20, cos 30·cos 20, sin 20),
//!   Z′ = (sin 30·sin 20, −cos 30·sin 20, cos 20).
//!
//! * A joint force P along Y′ and a moment M about Z′ at the tip of a
//!   cantilever along X (length L): reactions −P·Y′ and the moments
//!   −(r × P·Y′) − M·Z′.
//! * A uniform frame load w along Z′ on the same cantilever: −w·L·Z′ and
//!   the moment of the resultant at L/2; projected (per length normal to
//!   Z′): times |X × Z′|.
//! * A point frame load and a point moment in S.
//! * A uniform area pressure q along X′ on a 3 × 2 plate: Σ R = −q·A·X′;
//!   projected along Z′: times |n·Z′| = cos 20.
//! * A free rectangle drawn in the XY plane of a system tilted 30° about X
//!   and projected along its Z′ onto a horizontal slab: Σ R = −q·a·b·Z′
//!   per load plane, and −q·a·b/cos 30·Z′ per true area of the slab; the
//!   load lands where the tilted projection puts it.
//! * A grid system turned 90° about Z: "X" of the load is global Y.
//! * Gravity in a user system stays global −Z.

use keystone_core::*;
use keystone_solver::*;

mod parity;
use parity::analyze;

fn material(m: &mut Model) -> MaterialId {
    m.materials.insert(Material {
        name: "M".into(),
        kind: MaterialKind::Other,
        e: 2.0e11,
        nu: 0.3,
        alpha: 1.0e-5,
        unit_weight: 0.0,
        unit_mass: 0.0,
        fy: 0.0,
        fu: 0.0,
        fc: 0.0,
        grade: None,
    })
}

fn static_of(r: &AnalysisResults, case: CaseId) -> StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s.clone(),
        _ => panic!("not a static case"),
    }
}

fn close(a: f64, b: f64, scale: f64, what: &str) {
    let err = (a - b).abs() / scale.abs().max(1e-300);
    assert!(err <= 1e-9, "{what}: got {a:.9e}, expected {b:.9e} (rel err {err:.2e})");
}

fn axes_s() -> [[f64; 3]; 3] {
    let (s30, c30) = 30f64.to_radians().sin_cos();
    let (s20, c20) = 20f64.to_radians().sin_cos();
    [[c30, s30, 0.0], [-s30 * c20, c30 * c20, s20], [s30 * s20, -c30 * s20, c20]]
}

fn add_system(m: &mut Model) {
    m.grid.coordinate_systems.push(CoordSystem::new("S", [5.0, -2.0, 1.0], [30.0, 0.0, 20.0]));
}

/// A cantilever along X from the origin, fixed at the root.
fn cantilever(l: f64) -> (Model, JointId, JointId, FrameId, PatternId, CaseId) {
    let mut m = Model::new("cantilever");
    let mat = material(&mut m);
    let p = SectionProperties { area: 0.01, torsion: 3.0e-5, i33: 2.0e-5, i22: 1.0e-5, ..Default::default() };
    let sec = m.sections.insert(FrameSection::new("S", mat, SectionShape::General(p)));
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([l, 0.0, 0.0]);
    m.joints[a].restraint = [true; 6];
    let f = m.add_frame(a, b, sec);
    add_system(&mut m);
    let (pat, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    (m, a, b, f, pat, case)
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Checks the root reactions of the cantilever against a force `f` at `at`
/// and a couple `c` (the reactions balance them).
fn check_root(r: &StaticResult, root: JointId, f: [f64; 3], at: [f64; 3], c: [f64; 3], what: &str) {
    let rr = r.reactions[&root];
    let scale = f.iter().chain(c.iter()).fold(0.0f64, |s, v| s.max(v.abs())).max(1.0);
    let m = cross(at, f);
    for k in 0..3 {
        close(rr[k], -f[k], scale, &format!("{what}: R{k}"));
        close(rr[k + 3], -(m[k] + c[k]), scale * 4.0, &format!("{what}: M{k}"));
    }
}

#[test]
fn joint_load_in_a_rotated_and_tilted_system() {
    let (l, p, mo) = (4.0, 10.0e3, 3.0e3);
    let (mut m, root, tip, _, pat, case) = cantilever(l);
    let mut load = JointLoad::new(pat, tip, [0.0, p, 0.0, 0.0, 0.0, mo]);
    load.system = Some("S".into());
    m.joint_loads.push(load);
    let r = static_of(&analyze(&m).unwrap(), case);
    let a = axes_s();
    // Hand: F = P·Y′ = 10 kN·(−0.469846, 0.813798, 0.342020); couple M·Z′.
    let f = a[1].map(|c| c * p);
    let c = a[2].map(|v| v * mo);
    assert!((f[0] + 4.698463e3).abs() < 1.0 && (f[1] - 8.137977e3).abs() < 1.0 && (f[2] - 3.420201e3).abs() < 1.0, "{f:?}");
    check_root(&r, root, f, [l, 0.0, 0.0], c, "joint load in S");
}

#[test]
fn frame_loads_in_a_user_system() {
    let (l, w) = (4.0, 2.0e3);
    let a = axes_s();
    // Uniform along Z′: resultant w·L·Z′ at L/2.
    let (mut m, root, _, f, pat, case) = cantilever(l);
    let mut load = FrameLoad::new(pat, f, FrameLoadKind::uniform(LoadDirection::GlobalZ, w));
    load.system = Some("S".into());
    m.frame_loads.push(load.clone());
    let r = static_of(&analyze(&m).unwrap(), case);
    check_root(&r, root, a[2].map(|c| c * w * l), [l / 2.0, 0.0, 0.0], [0.0; 3], "uniform along Z′");

    // Projected: per length normal to Z′, times |X × Z′| = √(1 − (sin 30·sin 20)²).
    load.projected = true;
    m.frame_loads.clear();
    m.frame_loads.push(load.clone());
    let r = static_of(&analyze(&m).unwrap(), case);
    let k = (1.0 - (0.5 * 20f64.to_radians().sin()).powi(2)).sqrt();
    assert!((k - 0.985269).abs() < 1e-6, "{k}");
    check_root(&r, root, a[2].map(|c| c * w * l * k), [l / 2.0, 0.0, 0.0], [0.0; 3], "projected along Z′");

    // A point force along X′ at 3 m and a point moment about Y′ at 1 m.
    let (p, mo) = (5.0e3, 1.5e3);
    m.frame_loads.clear();
    let mut pl = FrameLoad::new(pat, f, FrameLoadKind::Point { direction: LoadDirection::GlobalX, at: 0.75, value: p });
    pl.system = Some("S".into());
    m.frame_loads.push(pl);
    let mut ml = FrameLoad::new(pat, f, FrameLoadKind::PointMoment { direction: LoadDirection::GlobalY, at: 0.25, value: mo });
    ml.system = Some("S".into());
    m.frame_loads.push(ml);
    let r = static_of(&analyze(&m).unwrap(), case);
    check_root(&r, root, a[0].map(|c| c * p), [3.0, 0.0, 0.0], a[1].map(|c| c * mo), "point force and moment in S");

    // Gravity stays global −Z in a user system.
    m.frame_loads.clear();
    let mut g = FrameLoad::new(pat, f, FrameLoadKind::uniform(LoadDirection::Gravity, w));
    g.system = Some("S".into());
    m.frame_loads.push(g);
    let r = static_of(&analyze(&m).unwrap(), case);
    check_root(&r, root, [0.0, 0.0, -w * l], [l / 2.0, 0.0, 0.0], [0.0; 3], "gravity in S");
}

#[test]
fn grid_system_axes_for_loads() {
    // A grid system turned 90° about Z: its X is global Y.
    let (l, p) = (4.0, 7.0e3);
    let (mut m, root, tip, _, pat, case) = cantilever(l);
    let mut wing = GridDef::cartesian("Wing", &[0.0, 6.0], &[0.0, 8.0], &[]);
    wing.rotation = 90.0;
    wing.origin = [10.0, 0.0, 0.0];
    m.grid.systems.push(wing);
    let mut load = JointLoad::new(pat, tip, [p, 0.0, 0.0, 0.0, 0.0, 0.0]);
    load.system = Some("Wing".into());
    m.joint_loads.push(load);
    let r = static_of(&analyze(&m).unwrap(), case);
    check_root(&r, root, [0.0, p, 0.0], [l, 0.0, 0.0], [0.0; 3], "joint load along Wing X");
}

/// A 3 m × 2 m plate in XY (z = 0) supported at its corners, meshed 3 × 2.
fn plate() -> (Model, Vec<JointId>, AreaId, PatternId, CaseId) {
    let mut m = Model::new("plate");
    let mat = material(&mut m);
    let sec = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, 0.2));
    let js: Vec<JointId> = [[0.0, 0.0, 0.0], [3.0, 0.0, 0.0], [3.0, 2.0, 0.0], [0.0, 2.0, 0.0]].iter().map(|&p| m.add_joint(p)).collect();
    for &j in &js {
        m.joints[j].restraint = [true, true, true, false, false, false];
    }
    let area = m.add_area(js.clone(), sec);
    m.areas[area].mesh = Some(AreaMesh { method: MeshMethod::Divisions { n12: 3, n23: 2 }, restrain_edges: false });
    add_system(&mut m);
    let (p, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    (m, js, area, p, case)
}

fn force_sum(r: &StaticResult) -> [f64; 3] {
    std::array::from_fn(|c| r.reactions.values().map(|v| v[c]).sum())
}

#[test]
fn area_loads_in_a_user_system() {
    let q = 4.0e3;
    let a = axes_s();
    let (mut m, _, area, pat, case) = plate();
    let mut load = AreaLoad::new(pat, area, AreaLoadKind::Uniform { direction: LoadDirection::GlobalX, value: q });
    load.system = Some("S".into());
    m.area_loads.push(load.clone());
    let r = static_of(&analyze(&m).unwrap(), case);
    let s = force_sum(&r);
    for k in 0..3 {
        close(s[k], -q * 6.0 * a[0][k], q * 6.0, &format!("Σ R{k}, pressure along X′"));
    }
    // Along Z′, per area projected normal to Z′: times |n·Z′| = cos 20.
    m.area_loads.clear();
    load.kind = AreaLoadKind::Uniform { direction: LoadDirection::GlobalZ, value: q };
    load.projected = true;
    m.area_loads.push(load);
    let r = static_of(&analyze(&m).unwrap(), case);
    let s = force_sum(&r);
    let c20 = 20f64.to_radians().cos();
    for k in 0..3 {
        close(s[k], -q * 6.0 * c20 * a[2][k], q * 6.0, &format!("Σ R{k}, projected along Z′"));
    }
}

#[test]
fn free_load_in_a_tilted_system() {
    // System T: origin (0, 0, 5), turned 30° about X: Y′ = (0, cos 30, sin 30),
    // Z′ = (0, −sin 30, cos 30). A 1 m × 0.5 m rectangle at u ∈ [1, 2],
    // v ∈ [0.5, 1] of T's XY plane, projected along Z′ onto the slab z = 0.
    let q = 3.0e3;
    let (s30, c30) = 30f64.to_radians().sin_cos();
    let (mut m, js, _, pat, case) = plate();
    m.grid.coordinate_systems.push(CoordSystem::new("T", [0.0, 0.0, 5.0], [0.0, 0.0, 30.0]));
    // Where it lands: a rectangle centred at v = vc of T has its centre at
    // the global point (1.5, vc·cos 30, 5 + vc·sin 30); along Z′ down to
    // z = 0 it reaches y = vc·cos 30 + (5 + vc·sin 30)·tan 30, which is
    // 1.0 for vc = (1 − 5·tan 30)·cos 30 = −1.634.
    let vc: f64 = (1.0 - 5.0 * s30 / c30) * c30;
    let yc = vc * c30 + (5.0 + vc * s30) * s30 / c30;
    assert!((yc - 1.0).abs() < 1e-12 && (vc + 1.633975).abs() < 1e-6, "{yc} {vc}");
    let mut l2 = FreeLoad::new(pat, FreePlane::XY, FreeShape::Rectangle { from: [1.0, vc - 0.25], to: [2.0, vc + 0.25] }, [q, 0.0], LoadDirection::GlobalZ);
    l2.system = Some("T".into());
    l2.projected = true;
    m.free_loads.push(l2.clone());
    let z = [0.0, -s30, c30];
    // Per unit of the load plane: total q·a·b along Z′.
    let r = static_of(&analyze(&m).unwrap(), case);
    let s = force_sum(&r);
    for k in 0..3 {
        close(s[k], -q * 0.5 * z[k], q * 0.5, &format!("Σ R{k} per load plane"));
    }
    // The resultant's moment about the X axis (y = 0, z = 0): the vertical
    // part q·a·b·cos 30 acts at y = yc on the slab: Σ (y·R_z) = −F_z·yc
    // (the horizontal part acts at z = 0 and adds no moment about X).
    let my: f64 = js.iter().map(|j| m.joints[*j].position[1] * r.reactions[j][2]).sum();
    close(my, -q * 0.5 * c30 * yc, q * 0.5 * yc, "Σ y·RZ (lands at yc)");
    // Per true area of the slab: the slab piece is a·b / cos 30, so q·a·b/cos 30.
    m.free_loads.clear();
    l2.projected = false;
    m.free_loads.push(l2);
    let r = static_of(&analyze(&m).unwrap(), case);
    let s = force_sum(&r);
    for k in 0..3 {
        close(s[k], -q * 0.5 / c30 * z[k], q * 0.5, &format!("Σ R{k} per true area"));
    }
}

#[test]
fn missing_system_stops_the_analysis() {
    let (mut m, _, tip, _, pat, _) = cantilever(4.0);
    let mut load = JointLoad::new(pat, tip, [1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    load.system = Some("Nowhere".into());
    m.joint_loads.push(load);
    let issues = m.validate();
    assert!(issues.iter().any(|i| i.message.contains("'Nowhere'")), "{issues:?}");
    assert!(analyze(&m).is_err(), "a load in a missing system must not be analysed as global");
}
