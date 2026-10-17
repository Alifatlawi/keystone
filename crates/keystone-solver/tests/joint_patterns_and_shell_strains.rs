//! Joint patterns and shell strain loads against hand calculations.
//!
//! * Hydrostatic wall by joint pattern (γ·(level − z), zero above the
//!   level): Σ reactions γ·d²·B/2 at d/3 above the base, with the formula,
//!   with values assigned to the joints and on an area meshed at analysis
//!   time (level on a mesh line).
//! * Restrained plates: uniform membrane strain ε both ways gives
//!   σ = −E·ε/(1 − ν); ε11 alone gives F11 = −E·t·ε/(1 − ν²) and
//!   F22 = ν·F11; curvature κ both ways gives M = −E·t³·κ/(12·(1 − ν));
//!   a temperature gradient ΔT through the thickness gives κ = α·ΔT/t.
//! * A free plate (held at one point) under curvature κ: no forces and
//!   w = −κ·r²/2 (it curls away from the lengthened +3 face).
//! * A fixed bar with a temperature by joint pattern from 0 to T along it:
//!   N = −E·A·α·T/2.

use keystone_core::*;
use keystone_solver::*;
use std::collections::BTreeSet;

mod parity;
use parity::analyze;

const E: f64 = 2.0e11;
const NU: f64 = 0.3;
const ALPHA: f64 = 1.0e-5;

fn material(m: &mut Model) -> MaterialId {
    m.materials.insert(Material {
        name: "M".into(),
        kind: MaterialKind::Other,
        e: E,
        nu: NU,
        alpha: ALPHA,
        unit_weight: 0.0,
        unit_mass: 0.0,
        fy: 0.0,
        fu: 0.0,
        fc: 0.0,
        grade: None,
    })
}

fn static_of(r: &AnalysisResults, case: CaseId) -> &StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s,
        _ => panic!("not a static case"),
    }
}

fn close(a: f64, b: f64, scale: f64, rel: f64, what: &str) {
    let err = (a - b).abs() / scale.abs().max(1e-300);
    assert!(err <= rel, "{what}: {a:.9e} vs {b:.9e} (rel err {err:.2e})");
}

// ---- hydrostatic wall by joint pattern ----------------------------------------------

/// A wall B × H in the XZ plane fixed at its base, as nx × nz areas; the
/// pressure acts along local 3 (−Y).
fn wall(nx: usize, nz: usize) -> (Model, Vec<Vec<JointId>>, BTreeSet<AreaId>, PatternId, CaseId) {
    let (bw, h) = (4.0, 3.0);
    let mut m = Model::new("wall");
    let mat = material(&mut m);
    let sec = m.shell_sections.insert(ShellSection::new("W", mat, ShellKind::Shell, 0.3));
    let grid: Vec<Vec<JointId>> =
        (0..=nx).map(|ix| (0..=nz).map(|iz| m.add_joint([bw * ix as f64 / nx as f64, 0.0, h * iz as f64 / nz as f64])).collect()).collect();
    let mut areas = BTreeSet::new();
    for ix in 0..nx {
        for iz in 0..nz {
            areas.insert(m.add_area(vec![grid[ix][iz], grid[ix + 1][iz], grid[ix + 1][iz + 1], grid[ix][iz + 1]], sec));
        }
    }
    for row in &grid {
        m.joints[row[0]].restraint = restraint::FIXED;
    }
    let (p, case) = m.add_pattern_with_case("WATER", PatternType::Other, 0.0);
    (m, grid, areas, p, case)
}

fn base_resultant(r: &StaticResult, grid: &[Vec<JointId>]) -> (f64, f64) {
    grid.iter().map(|row| r.reactions[&row[0]]).fold((0.0, 0.0), |(a, b), v| (a + v[1], b + v[3]))
}

#[test]
fn hydrostatic_wall_by_joint_pattern() {
    let (bw, gamma) = (4.0, 10.0e3);
    for depth in [3.0, 2.0] {
        let (mut m, grid, areas, p, case) = wall(4, 6);
        let water = m.add_joint_pattern("Water", Some(PatternFormula::hydrostatic(gamma, depth)));
        // Pressure = 1 × the pattern value.
        let load = AreaLoad { joint_pattern: Some(water), ..AreaLoad::new(p, AreaId(0), AreaLoadKind::Uniform { direction: LoadDirection::Local3, value: 1.0 }) };
        m.assign_area_loads(&areas, p, &[load], AssignMode::Add);
        let r = static_of(&analyze(&m).unwrap(), case).clone();
        let (fy, mx) = base_resultant(&r, &grid);
        let resultant = gamma * depth * depth * bw / 2.0;
        close(fy, resultant, resultant, 1e-9, "Σ reactions = γ·d²·B/2 (formula)");
        close(-mx / fy, depth / 3.0, depth, 1e-9, "resultant at d/3 above the base");

        // The same values written to the joints (Assign › Joint patterns… from the formula).
        let mut m2 = m.clone();
        m2.joint_patterns[water].formula = None;
        let all: BTreeSet<JointId> = m2.joints.ids().collect();
        m2.assign_joint_pattern(water, &all, PatternFormula::hydrostatic(gamma, depth), PatternAssign::Replace);
        let r2 = static_of(&analyze(&m2).unwrap(), case).clone();
        close(base_resultant(&r2, &grid).0, resultant, resultant, 1e-9, "joint values");
        // A multiplier scales it (pressure = multiplier × pattern).
        let mut m3 = m.clone();
        for l in m3.area_loads.iter_mut() {
            l.kind = AreaLoadKind::Uniform { direction: LoadDirection::Local3, value: 0.5 };
        }
        let r3 = static_of(&analyze(&m3).unwrap(), case).clone();
        close(base_resultant(&r3, &grid).0, 0.5 * resultant, resultant, 1e-9, "multiplier");
    }
}

#[test]
fn hydrostatic_wall_meshed_at_analysis_time() {
    // One area meshed 4 × 6 by the analysis: the pattern formula at the
    // generated nodes; the level 2 m falls on a mesh line.
    let (bw, gamma, depth) = (4.0, 10.0e3, 2.0);
    let (mut m, grid, areas, p, case) = wall(1, 1);
    let a = *areas.first().unwrap();
    m.areas[a].mesh = Some(AreaMesh { method: MeshMethod::Divisions { n12: 4, n23: 6 }, restrain_edges: false });
    let water = m.add_joint_pattern("Water", Some(PatternFormula::hydrostatic(gamma, depth)));
    m.area_loads.push(AreaLoad { joint_pattern: Some(water), ..AreaLoad::new(p, a, AreaLoadKind::Uniform { direction: LoadDirection::Local3, value: 1.0 }) });
    let r = static_of(&analyze(&m).unwrap(), case).clone();
    let (fy, mx) = (r.base_reaction[1], r.base_reaction[3]);
    let resultant = gamma * depth * depth * bw / 2.0;
    close(fy, resultant, resultant, 1e-9, "Σ reactions (meshed area)");
    close(-mx / fy, depth / 3.0, depth, 1e-9, "centroid (meshed area)");
    let _ = grid;
}

// ---- restrained plates under shell strains -----------------------------------------

/// A 2 m × 2 m plate in XY as four areas round a free centre joint; the
/// edge joints restrained in every direction.
fn restrained_plate(t: f64) -> (Model, BTreeSet<AreaId>, JointId, PatternId, CaseId) {
    let mut m = Model::new("plate");
    let mat = material(&mut m);
    let sec = m.shell_sections.insert(ShellSection::new("P", mat, ShellKind::Shell, t));
    let g: Vec<Vec<JointId>> = (0..3).map(|i| (0..3).map(|j| m.add_joint([i as f64, j as f64, 0.0])).collect()).collect();
    let mut areas = BTreeSet::new();
    for i in 0..2 {
        for j in 0..2 {
            areas.insert(m.add_area(vec![g[i][j], g[i + 1][j], g[i + 1][j + 1], g[i][j + 1]], sec));
        }
    }
    for (i, row) in g.iter().enumerate() {
        for (j, &jt) in row.iter().enumerate() {
            if i != 1 || j != 1 {
                m.joints[jt].restraint = restraint::FIXED;
            }
        }
    }
    let (p, case) = m.add_pattern_with_case("S", PatternType::Other, 0.0);
    (m, areas, g[1][1], p, case)
}

fn strain_loads(p: PatternId, parts: &[(ShellStrain, f64)]) -> Vec<AreaLoad> {
    parts.iter().map(|&(strain, value)| AreaLoad::new(p, AreaId(0), AreaLoadKind::Strain { strain, value })).collect()
}

fn forces(r: &StaticResult, areas: &BTreeSet<AreaId>) -> Vec<[f64; 8]> {
    areas.iter().flat_map(|a| r.areas[a].forces.clone()).collect()
}

#[test]
fn restrained_plate_membrane_strain() {
    let (t, eps) = (0.2, 1.0e-4);
    // Equal strains both ways: σ = −E·ε/(1 − ν) = −28.571 MPa.
    let (mut m, areas, centre, p, case) = restrained_plate(t);
    m.assign_area_loads(&areas, p, &strain_loads(p, &[(ShellStrain::E11, eps), (ShellStrain::E22, eps)]), AssignMode::Add);
    let r = static_of(&analyze(&m).unwrap(), case).clone();
    let sigma = -E * eps / (1.0 - NU);
    close(sigma, -28.571_428_571e6, 28.57e6, 1e-9, "hand value");
    for f in forces(&r, &areas) {
        close(f[0], sigma * t, sigma * t, 1e-9, "F11 = σ·t");
        close(f[1], sigma * t, sigma * t, 1e-9, "F22 = σ·t");
        assert!(f[2].abs() < 1e-6 * sigma.abs() * t && f[3..].iter().all(|v| v.abs() < 1e-6 * sigma.abs() * t));
    }
    assert!(r.displacements[&centre].iter().all(|v| v.abs() < 1e-15));
    // ε11 alone: F11 = −E·t·ε/(1 − ν²), F22 = ν·F11.
    let (mut m, areas, _, p, case) = restrained_plate(t);
    m.assign_area_loads(&areas, p, &strain_loads(p, &[(ShellStrain::E11, eps)]), AssignMode::Add);
    let r = static_of(&analyze(&m).unwrap(), case).clone();
    let f11 = -E * t * eps / (1.0 - NU * NU);
    for f in forces(&r, &areas) {
        close(f[0], f11, f11, 1e-9, "F11 (ε11 alone)");
        close(f[1], NU * f11, f11, 1e-9, "F22 = ν·F11");
    }
    // Shear strain γ12: F12 = −G·t·γ.
    let (mut m, areas, _, p, case) = restrained_plate(t);
    m.assign_area_loads(&areas, p, &strain_loads(p, &[(ShellStrain::G12, eps)]), AssignMode::Add);
    let r = static_of(&analyze(&m).unwrap(), case).clone();
    let f12 = -E / (2.0 * (1.0 + NU)) * t * eps;
    for f in forces(&r, &areas) {
        close(f[2], f12, f12, 1e-9, "F12 = −G·t·γ12");
    }
}

#[test]
fn restrained_plate_curvature_and_gradient() {
    let (t, kappa) = (0.2, 2.0e-4);
    let (mut m, areas, _, p, case) = restrained_plate(t);
    m.assign_area_loads(&areas, p, &strain_loads(p, &[(ShellStrain::K11, kappa), (ShellStrain::K22, kappa)]), AssignMode::Add);
    let r = static_of(&analyze(&m).unwrap(), case).clone();
    // M = −D·(1 + ν)·κ = −E·t³·κ/(12·(1 − ν)) = −38.095 kN·m/m.
    let mm = -E * t.powi(3) * kappa / (12.0 * (1.0 - NU));
    close(mm, -38_095.238_095, 38_095.0, 1e-9, "hand value");
    for f in forces(&r, &areas) {
        close(f[3], mm, mm, 1e-9, "M11");
        close(f[4], mm, mm, 1e-9, "M22");
        assert!(f[0].abs() < 1e-6 && f[5].abs() < 1e-9 * mm.abs());
    }
    // A temperature gradient ΔT = 40 °C through 0.2 m: κ = α·ΔT/t = 2e-3 1/m.
    let dt = 40.0;
    let (mut m, areas, _, p, case) = restrained_plate(t);
    m.assign_area_loads(&areas, p, &[AreaLoad::new(p, AreaId(0), AreaLoadKind::TemperatureGradient { delta: dt })], AssignMode::Add);
    let r = static_of(&analyze(&m).unwrap(), case).clone();
    let mg = -E * t.powi(3) * (ALPHA * dt / t) / (12.0 * (1.0 - NU));
    for f in forces(&r, &areas) {
        close(f[3], mg, mg, 1e-9, "M11 from ΔT");
        close(f[4], mg, mg, 1e-9, "M22 from ΔT");
    }
    // The gradient by a joint pattern of constant 2: twice the moment.
    let mut m2 = m.clone();
    let two = m2.add_joint_pattern("Two", Some(PatternFormula { d: 2.0, ..Default::default() }));
    for l in m2.area_loads.iter_mut() {
        l.joint_pattern = Some(two);
    }
    let r2 = static_of(&analyze(&m2).unwrap(), case).clone();
    for f in forces(&r2, &areas) {
        close(f[3], 2.0 * mg, mg, 1e-9, "M11 from ΔT × pattern");
    }
}

#[test]
fn free_plate_curls_without_forces() {
    let (t, kappa) = (0.2, 1.0e-3);
    let (mut m, areas, centre, p, case) = restrained_plate(t);
    for (id, j) in m.joints.iter_mut() {
        j.restraint = if id == centre { restraint::FIXED } else { [false; 6] };
    }
    m.assign_area_loads(&areas, p, &strain_loads(p, &[(ShellStrain::K11, kappa), (ShellStrain::K22, kappa)]), AssignMode::Add);
    let r = static_of(&keystone_solver::analyze(&m).unwrap(), case).clone();
    for f in forces(&r, &areas) {
        assert!(f.iter().all(|v| v.abs() < 1e-6), "no forces in a free plate: {f:?}");
    }
    // w = −κ·r²/2 at the corners (r² = 2) and mid-edges (r² = 1), exact for the bilinear plate.
    for (id, j) in m.joints.iter() {
        let p = j.position;
        let r2 = (p[0] - 1.0).powi(2) + (p[1] - 1.0).powi(2);
        let w = r.displacements[&id][2];
        close(w, -kappa * r2 / 2.0, kappa, 1e-9, "w = −κ·r²/2");
    }
}

// ---- frame temperature by joint pattern ---------------------------------------------

#[test]
fn fixed_bar_with_temperature_by_joint_pattern() {
    let (l, area, temp) = (6.0, 0.01, 20.0);
    let mut m = Model::new("bar");
    let mat = material(&mut m);
    let sec = m.sections.insert(FrameSection::new("B", mat, SectionShape::General(SectionProperties { area, torsion: 1.0e-4, i33: 1.0e-4, i22: 1.0e-4, ..Default::default() })));
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([l, 0.0, 0.0]);
    let mid = m.add_joint([l / 2.0, 0.0, 0.0]);
    let f1 = m.add_frame(a, mid, sec);
    let f2 = m.add_frame(mid, b, sec);
    m.joints[a].restraint = restraint::FIXED;
    m.joints[b].restraint = restraint::FIXED;
    m.joints[mid].restraint = [false, true, true, true, true, true];
    let (p, case) = m.add_pattern_with_case("T", PatternType::Temperature, 0.0);
    // T = temp·x/L along the bar.
    let field = m.add_joint_pattern("Field", Some(PatternFormula { a: temp / l, ..Default::default() }));
    for f in [f1, f2] {
        m.frame_loads.push(FrameLoad { joint_pattern: Some(field), ..FrameLoad::new(p, f, FrameLoadKind::Temperature { delta: 1.0 }) });
    }
    let r = static_of(&analyze(&m).unwrap(), case).clone();
    let n = -E * area * ALPHA * temp / 2.0;
    for f in [f1, f2] {
        for v in &r.frames[&f].forces {
            close(v[0], n, n, 1e-9, "N = −E·A·α·T_mean");
        }
    }
    // The mid joint moves toward the cooler end: u = α·∫T dx over the first half − N·L/2/(EA).
    let u = ALPHA * temp / l * (l / 2.0).powi(2) / 2.0 + n * (l / 2.0) / (E * area);
    close(r.displacements[&mid][0], u, u.abs(), 1e-9, "mid-joint displacement");
}
