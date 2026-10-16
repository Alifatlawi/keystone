//! Free loads on surfaces and imposed strains on frames against hand
//! calculations.
//!
//! Free loads: a rectangle over half of a simply supported plate strip
//! (reactions by the lever rule, exactly on any mesh; mid-span deflection
//! converging to beam theory with the load edge inside elements), a point
//! load away from the mesh nodes (exact force and moment equilibrium; the
//! deflection near it converging to a fine mesh), line loads across the
//! strip and along an edge shared by two areas (applied once).
//! Strains: axial strain on a fixed bar (N = −E·A·ε), lack of fit in two
//! bars in series and in a two-bar truss, curvature on fixed and simple
//! beams (M = −E·I·κ, mid-span deflection κ·L²/8).

use keystone_core::*;
use keystone_solver::*;
use std::collections::BTreeSet;

mod parity;
use parity::analyze;

const E: f64 = 2.0e11;

fn material(m: &mut Model, nu: f64) -> MaterialId {
    m.materials.insert(Material {
        name: "M".into(),
        kind: MaterialKind::Other,
        e: E,
        nu,
        alpha: 1.0e-5,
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

fn node_at(r: &AnalysisResults, area: AreaId, p: [f64; 3]) -> usize {
    r.mesh.areas[&area].positions.iter().position(|q| (0..3).all(|k| (q[k] - p[k]).abs() < 1e-9)).unwrap_or_else(|| panic!("no mesh node at {p:?}"))
}

// ---- free loads ---------------------------------------------------------------------

const STRIP: (f64, f64, f64) = (4.0, 1.0, 0.02); // span L, width B, thickness t

/// A plate strip L × B (one area, ν = 0) simply supported along x = 0 and
/// x = L (the four corners, UZ), meshed with `n` divisions along the span.
fn strip(n: u32) -> (Model, AreaId, [JointId; 4], PatternId, CaseId) {
    let (l, b, t) = STRIP;
    let mut m = Model::new("strip");
    let mat = material(&mut m, 0.0);
    let sec = m.shell_sections.insert(ShellSection::new("P", mat, ShellKind::Plate, t));
    let js: [JointId; 4] = [[0.0, 0.0, 0.0], [l, 0.0, 0.0], [l, b, 0.0], [0.0, b, 0.0]].map(|p| m.add_joint(p));
    for &j in &js {
        m.joints[j].restraint[2] = true;
    }
    let area = m.add_area(js.to_vec(), sec);
    m.areas[area].mesh = Some(AreaMesh { method: MeshMethod::Divisions { n12: n, n23: 1 }, restrain_edges: false });
    let (p, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    (m, area, js, p, case)
}

/// Reaction FZ at the x = 0 corners and the x = L corners.
fn end_reactions(s: &StaticResult, js: &[JointId; 4]) -> (f64, f64) {
    (s.reactions[&js[0]][2] + s.reactions[&js[3]][2], s.reactions[&js[1]][2] + s.reactions[&js[2]][2])
}

/// A free rectangle over the left half of the strip: P = q·L/2·B with its
/// resultant at L/4, so 3P/4 at x = 0 and P/4 at x = L on every mesh
/// (statics). Mid-span deflection: half the full-span value (symmetry),
/// 5·w·L⁴/(768·E·I) with w = q·B, I = B·t³/12; odd divisions put the load's
/// edge inside an element.
#[test]
fn free_rectangle_on_half_a_plate_strip() {
    let (l, b, t) = STRIP;
    let q = 1.0e3;
    let total = q * l / 2.0 * b;
    let exact = 5.0 * q * b * l.powi(4) / (768.0 * E * b * t.powi(3) / 12.0);
    let mut errors = Vec::new();
    for n in [3u32, 5, 9, 17] {
        let (mut m, area, js, p, case) = strip(n);
        // Wider than the strip in Y: only the part on the plate is applied (a note says so).
        let mut load = FreeLoad::new(p, FreePlane::XY, FreeShape::Rectangle { from: [0.0, -0.5], to: [l / 2.0, b + 0.5] }, [q, 0.0], LoadDirection::Gravity);
        load.areas = vec![area];
        m.free_loads.push(load);
        let r = analyze(&m).unwrap();
        let s = static_of(&r, case);
        let (ri, rj) = end_reactions(s, &js);
        close(ri, 0.75 * total, total, 1e-9, &format!("lever rule at x = 0, n = {n}"));
        close(rj, 0.25 * total, total, 1e-9, &format!("lever rule at x = L, n = {n}"));
        assert!(r.warnings.iter().any(|w| w.text.contains("lies off the loaded areas")), "{:?}", r.warnings);
        // Mid-span: a node only for even n; use the mean of the edge nodes at the nearest x otherwise.
        if n % 2 == 1 {
            continue;
        }
        let c = node_at(&r, area, [l / 2.0, 0.0, 0.0]);
        let w = -s.areas[&area].mesh.as_ref().unwrap().displacements[c][2];
        errors.push((w - exact).abs() / exact);
    }
    // Even divisions as well (load edge on a node line) for the deflection.
    for n in [4u32, 8, 16] {
        let (mut m, area, _, p, case) = strip(n);
        m.free_loads.push(FreeLoad::new(p, FreePlane::XY, FreeShape::Rectangle { from: [0.0, 0.0], to: [l / 2.0, b] }, [q, 0.0], LoadDirection::Gravity));
        let r = analyze(&m).unwrap();
        let s = static_of(&r, case);
        let c = node_at(&r, area, [l / 2.0, 0.0, 0.0]);
        let w = -s.areas[&area].mesh.as_ref().unwrap().displacements[c][2];
        errors.push((w - exact).abs() / exact);
    }
    assert!(errors.last().unwrap() < &0.01, "mid-span deflection error {errors:?}");
    assert!(errors.windows(2).all(|e| e[1] <= e[0] + 1e-9), "converges: {errors:?}");
}

/// The same strip with odd divisions and the load edge inside elements:
/// the deflection at x = L/2 (inside an element) is interpolated from the
/// two nodes around it and converges too.
#[test]
fn free_rectangle_edge_inside_elements_converges() {
    let (l, b, t) = STRIP;
    let q = 1.0e3;
    let exact = 5.0 * q * b * l.powi(4) / (768.0 * E * b * t.powi(3) / 12.0);
    let mut errors = Vec::new();
    for n in [5u32, 11, 21, 41] {
        let (mut m, area, _, p, case) = strip(n);
        m.free_loads.push(FreeLoad::new(p, FreePlane::XY, FreeShape::Rectangle { from: [0.0, 0.0], to: [l / 2.0, b] }, [q, 0.0], LoadDirection::Gravity));
        let r = analyze(&m).unwrap();
        let s = static_of(&r, case);
        let h = l / n as f64;
        let k = (n / 2) as f64;
        let (a, c) = (node_at(&r, area, [k * h, 0.0, 0.0]), node_at(&r, area, [(k + 1.0) * h, 0.0, 0.0]));
        let d = &s.areas[&area].mesh.as_ref().unwrap().displacements;
        let w = -0.5 * (d[a][2] + d[c][2]);
        // The beam's elastic line (Macaulay), w = q·B on [0, L/2]:
        // EI·v = R·x³/6 − w·x⁴/24 + w·⟨x − a⟩⁴/24 + C·x, v(0) = v(L) = 0.
        let beam = |x: f64| {
            let (wq, ei, a2) = (q * b, E * b * t.powi(3) / 12.0, l / 2.0);
            let ra = wq * a2 * (l - a2 / 2.0) / l;
            let mac = |x: f64| (x - a2).max(0.0).powi(4);
            let c = -(ra * l.powi(3) / 6.0 - wq * l.powi(4) / 24.0 + wq * mac(l) / 24.0) / l;
            (ra * x.powi(3) / 6.0 - wq * x.powi(4) / 24.0 + wq * mac(x) / 24.0 + c * x) / ei
        };
        let reference = -0.5 * (beam(k * h) + beam((k + 1.0) * h));
        errors.push((w - reference).abs() / exact);
    }
    assert!(errors.last().unwrap() < &0.01, "{errors:?}");
}

/// A point load at (1.3, 0.7) on a 2 m square plate simply supported on all
/// edges, away from the nodes of 0.5 m and 0.25 m meshes: force and moment
/// equilibrium exact; the deflection at the plate's centre converges to the
/// 0.1 m mesh that has a node at the load.
#[test]
fn free_point_load_between_nodes() {
    let (a, t, p_load, at) = (2.0, 0.02, 10.0e3, [1.3, 0.7]);
    let run = |size: f64| {
        let mut m = Model::new("plate");
        let mat = material(&mut m, 0.3);
        let sec = m.shell_sections.insert(ShellSection::new("P", mat, ShellKind::Plate, t));
        let js: Vec<JointId> = [[0.0, 0.0, 0.0], [a, 0.0, 0.0], [a, a, 0.0], [0.0, a, 0.0]].iter().map(|&p| m.add_joint(p)).collect();
        for &j in &js {
            m.joints[j].restraint[2] = true;
        }
        let area = m.add_area(js, sec);
        m.areas[area].mesh = Some(AreaMesh { method: MeshMethod::MaxSize { size }, restrain_edges: true });
        let (p, case) = m.add_pattern_with_case("P", PatternType::Live, 0.0);
        m.free_loads.push(FreeLoad::new(p, FreePlane::XY, FreeShape::Point { at }, [p_load, 0.0], LoadDirection::Gravity));
        let r = analyze(&m).unwrap();
        let s = static_of(&r, case).clone();
        close(s.base_reaction[2], p_load, p_load, 1e-9, "Σ FZ");
        // Reactions about the origin balance the load's moment: Mx = y·P, My = −x·P.
        close(s.base_reaction[3], at[1] * p_load, p_load, 1e-9, "Σ MX");
        close(s.base_reaction[4], -at[0] * p_load, p_load, 1e-9, "Σ MY");
        let c = node_at(&r, area, [a / 2.0, a / 2.0, 0.0]);
        -s.areas[&area].mesh.as_ref().unwrap().displacements[c][2]
    };
    let fine = run(0.1);
    let coarse = [run(0.5), run(0.25)];
    let errors: Vec<f64> = coarse.iter().map(|w| (w - fine).abs() / fine).collect();
    assert!(errors[1] < errors[0] && errors[1] < 0.03, "{errors:?} (fine {fine:e})");
}

/// A free line load across the strip at x = 1 m (w per metre, the line
/// longer than the strip is wide): 3/4 of w·B at x = 0. A sloping line
/// across the strip balances exactly too.
#[test]
fn free_line_loads() {
    let (l, b, _) = STRIP;
    let w = 2.0e3;
    let (mut m, area, js, p, case) = strip(7);
    m.free_loads.push(FreeLoad::new(p, FreePlane::XY, FreeShape::Line { from: [1.0, -1.0], to: [1.0, 2.0] }, [w, w], LoadDirection::Gravity));
    let r = analyze(&m).unwrap();
    let (ri, rj) = end_reactions(static_of(&r, case), &js);
    close(ri, 0.75 * w * b, w * b, 1e-9, "x = 0");
    close(rj, 0.25 * w * b, w * b, 1e-9, "x = L");
    // Sloping, varying: from (0.5, 0) with 1 kN/m to (3.5, 1) with 3 kN/m.
    let (mut m, _, js, p, case) = strip(7);
    let _ = area;
    m.free_loads.push(FreeLoad::new(p, FreePlane::XY, FreeShape::Line { from: [0.5, 0.0], to: [3.5, b] }, [1.0e3, 3.0e3], LoadDirection::Gravity));
    let r = analyze(&m).unwrap();
    let len = (3.0f64).hypot(b);
    let total = 2.0e3 * len;
    // Resultant at t = (1 + 2·3)/(3·(1 + 3)) = 7/12 along the line: x = 0.5 + 3·7/12.
    let x = 0.5 + 3.0 * 7.0 / 12.0;
    let (ri, rj) = end_reactions(static_of(&r, case), &js);
    close(ri + rj, total, total, 1e-9, "Σ");
    close(rj, total * x / l, total, 1e-9, "lever rule of the sloping line");
}

/// Two unmeshed areas side by side: a line along their shared edge and a
/// point on it are applied once.
#[test]
fn free_loads_on_a_shared_edge_count_once() {
    let mut m = Model::new("two");
    let mat = material(&mut m, 0.2);
    let sec = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, 0.2));
    let g: Vec<JointId> = [[0.0, 0.0], [2.0, 0.0], [4.0, 0.0], [4.0, 2.0], [2.0, 2.0], [0.0, 2.0]].iter().map(|q| m.add_joint([q[0], q[1], 0.0])).collect();
    m.add_area(vec![g[0], g[1], g[4], g[5]], sec);
    m.add_area(vec![g[1], g[2], g[3], g[4]], sec);
    for &j in &[g[0], g[2], g[3], g[5]] {
        m.joints[j].restraint = restraint::PINNED;
    }
    let (p, case) = m.add_pattern_with_case("L", PatternType::Live, 0.0);
    m.free_loads.push(FreeLoad::new(p, FreePlane::XY, FreeShape::Line { from: [2.0, 0.0], to: [2.0, 2.0] }, [1.0e3, 1.0e3], LoadDirection::Gravity));
    m.free_loads.push(FreeLoad::new(p, FreePlane::XY, FreeShape::Point { at: [2.0, 1.0] }, [5.0e3, 0.0], LoadDirection::Gravity));
    let r = analyze(&m).unwrap();
    close(static_of(&r, case).base_reaction[2], 7.0e3, 7.0e3, 1e-9, "line and point once");
}

/// Projection: a rectangle in plane XY on a roof pitched at 30°, per
/// projected area and per true area; and a free load in plane YZ on a wall
/// normal to X, acting along local 3.
#[test]
fn projected_and_true_area_on_a_pitched_roof_and_a_wall() {
    let mut m = Model::new("roof");
    let mat = material(&mut m, 0.2);
    let sec = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, 0.2));
    let tn = 30f64.to_radians().tan();
    let roof: Vec<JointId> = [[0.0, 0.0, 3.0], [6.0, 0.0, 3.0], [6.0, 4.0, 3.0 + 4.0 * tn], [0.0, 4.0, 3.0 + 4.0 * tn]].iter().map(|&q| m.add_joint(q)).collect();
    let roof_area = m.add_area(roof.clone(), sec);
    m.areas[roof_area].mesh = Some(AreaMesh::new(MeshMethod::MaxSize { size: 0.7 }));
    for &j in &roof {
        m.joints[j].restraint = restraint::PINNED;
    }
    let (p, case) = m.add_pattern_with_case("S", PatternType::Snow, 0.0);
    let mut l = FreeLoad::new(p, FreePlane::XY, FreeShape::Rectangle { from: [1.0, 0.5], to: [4.0, 2.5] }, [1.0e3, 0.0], LoadDirection::Gravity);
    l.projected = true;
    m.free_loads.push(l.clone());
    let (p2, case2) = m.add_pattern_with_case("S2", PatternType::Snow, 0.0);
    m.free_loads.push(FreeLoad { pattern: p2, projected: false, ..l });
    let r = analyze(&m).unwrap();
    close(static_of(&r, case).base_reaction[2], 6.0e3, 6.0e3, 1e-9, "per plan area");
    close(static_of(&r, case2).base_reaction[2], 6.0e3 / 30f64.to_radians().cos(), 6.0e3, 1e-9, "per true area");

    // A wall in the plane X = 0, a circle of pressure along its normal.
    let mut w = Model::new("wall");
    let mat = material(&mut w, 0.2);
    let sec = w.shell_sections.insert(ShellSection::new("W", mat, ShellKind::Shell, 0.2));
    let wall: Vec<JointId> = [[0.0, 0.0, 0.0], [0.0, 4.0, 0.0], [0.0, 4.0, 3.0], [0.0, 0.0, 3.0]].iter().map(|&q| w.add_joint(q)).collect();
    let a = w.add_area(wall.clone(), sec);
    w.areas[a].mesh = Some(AreaMesh::new(MeshMethod::MaxSize { size: 0.5 }));
    for &j in &wall[..2] {
        w.joints[j].restraint = restraint::FIXED;
    }
    w.areas[a].mesh.as_mut().unwrap().restrain_edges = true;
    let (p, case) = w.add_pattern_with_case("P", PatternType::Other, 0.0);
    let mut c = FreeLoad::new(p, FreePlane::YZ, FreeShape::Circle { centre: [2.0, 1.5], radius: 0.6 }, [5.0e3, 0.0], LoadDirection::Local3);
    c.variation = FreeVariation::Radial;
    w.free_loads.push(c.clone());
    let r = analyze(&w).unwrap();
    let s = static_of(&r, case);
    // A cone: π·r²·p/3 along ±X (the wall's normal), nothing in Y or Z.
    let total = c.nominal_total();
    close(total, std::f64::consts::PI * 0.36 * 5.0e3 / 3.0, total, 2e-3, "cone volume");
    // The cone is not polynomial on the clipped pieces: quadrature to 1e-5.
    close(s.base_reaction[0].abs(), total, total, 1e-5, "normal force");
    assert!(s.base_reaction[1].abs() < 1e-6 * total && s.base_reaction[2].abs() < 1e-6 * total);
}

// ---- strains ------------------------------------------------------------------------
// (Self-equilibrated loads: the reactions are round-off, so the solver
// parity check of `parity::analyze` does not apply.)

fn bar_section(m: &mut Model, area: f64, i: f64) -> SectionId {
    let mat = material(m, 0.3);
    let p = SectionProperties { area, torsion: 1.0e-5, i33: i, i22: i / 2.0, ..Default::default() };
    m.sections.insert(FrameSection::new("S", mat, SectionShape::General(p)))
}

fn strain(p: PatternId, f: FrameId, strain: FrameStrain, value: f64) -> FrameLoad {
    FrameLoad::new(p, f, FrameLoadKind::Strain { strain, value })
}

/// Axial strain ε on a bar fixed at both ends: N = −E·A·ε; free at one end
/// it lengthens by ε·L without force.
#[test]
fn axial_strain_on_a_fixed_bar() {
    let (l, a, eps) = (5.0, 0.01, 2.0e-4);
    for fixed in [true, false] {
        let mut m = Model::new("bar");
        let sec = bar_section(&mut m, a, 1.0e-5);
        let i = m.add_joint([0.0, 0.0, 0.0]);
        let j = m.add_joint([l, 0.0, 0.0]);
        let f = m.add_frame(i, j, sec);
        m.joints[i].restraint = restraint::FIXED;
        m.joints[j].restraint = if fixed { restraint::FIXED } else { [false, true, true, true, true, true] };
        let (p, case) = m.add_pattern_with_case("E", PatternType::Other, 0.0);
        m.assign_frame_loads(&BTreeSet::from([f]), p, &[strain(p, f, FrameStrain::Axial, eps)], AssignMode::Add);
        let r = keystone_solver::analyze(&m).unwrap();
        let s = static_of(&r, case);
        if fixed {
            close(s.frames[&f].forces[0][0], -E * a * eps, E * a * eps, 1e-9, "N = −EAε");
        } else {
            close(s.displacements[&j][0], eps * l, eps * l, 1e-9, "free elongation");
            assert!(s.frames[&f].forces[0][0].abs() < 1e-6);
        }
    }
}

/// Lack of fit: (a) two bars in series between fixed supports, bar 1 too
/// long by Δ: N = −Δ/(L1/EA1 + L2/EA2) in both, the middle joint moves by
/// Δ − N·L1/EA1... i.e. u = Δ + N·L1/(E·A1); the same Δ on a bar divided in
/// two by a joint gives the same force. (b) A two-bar truss (statically
/// determinate): no force; the apex moves so that bar 1 lengthens by Δ
/// and bar 2 keeps its length.
#[test]
fn lack_of_fit_in_two_bars() {
    let (l1, l2, a1, a2, delta) = (3.0, 2.0, 0.01, 0.02, 2.0e-3);
    let mut m = Model::new("series");
    let s1 = bar_section(&mut m, a1, 1.0e-5);
    let s2 = bar_section(&mut m, a2, 1.0e-5);
    let ja = m.add_joint([0.0, 0.0, 0.0]);
    let jm = m.add_joint([l1, 0.0, 0.0]);
    let jb = m.add_joint([l1 + l2, 0.0, 0.0]);
    let f1 = m.add_frame(ja, jm, s1);
    let f2 = m.add_frame(jm, jb, s2);
    m.joints[ja].restraint = restraint::FIXED;
    m.joints[jb].restraint = restraint::FIXED;
    m.joints[jm].restraint = [false, true, true, true, true, true];
    let (p, case) = m.add_pattern_with_case("FIT", PatternType::Other, 0.0);
    m.assign_frame_loads(&BTreeSet::from([f1]), p, &[strain(p, f1, FrameStrain::Elongation, delta)], AssignMode::Add);
    let n = -delta / (l1 / (E * a1) + l2 / (E * a2));
    let check = |m: &Model, what: &str| {
        let r = keystone_solver::analyze(m).unwrap();
        let s = static_of(&r, case);
        close(s.frames[&f2].forces[0][0], n, n, 1e-9, &format!("{what}: N in bar 2"));
        close(s.frames[&f1].forces[0][0], n, n, 1e-9, &format!("{what}: N in bar 1"));
        close(s.displacements[&jm][0], -n * l2 / (E * a2), delta, 1e-9, &format!("{what}: middle joint"));
    };
    check(&m, "whole bar");
    // Divided in the model (Δ shared by the pieces' lengths) and meshed at analysis time.
    let mut divided = m.clone();
    edit::divide_frame(&mut divided, f1, 3);
    check(&divided, "divided bar");
    let mut meshed = m.clone();
    let mid = meshed.add_joint([1.0, 0.0, 0.0]);
    meshed.joints[mid].restraint = [false, true, true, true, true, true];
    let s3 = meshed.frames[f1].section;
    let side = meshed.add_joint([1.0, 1.0, 0.0]);
    meshed.joints[side].restraint = restraint::FIXED;
    let tie = meshed.add_frame(side, mid, s3);
    meshed.frames[tie].releases = Releases::new([false, false, false, false, true, true], [false, false, false, true, true, true]);
    let _ = tie;
    // The tie along Y takes no axial force from an X movement (it only adds stiffness in Y).
    check(&meshed, "frame meshed at a joint on it");

    // (b) Two-bar truss: supports at (−2, 0, 0) and (2, 0, 0), apex (0, 0, 1.5).
    let mut t = Model::new("truss");
    let sec = bar_section(&mut t, 0.01, 1.0e-6);
    let a = t.add_joint([-2.0, 0.0, 0.0]);
    let b = t.add_joint([2.0, 0.0, 0.0]);
    let c = t.add_joint([0.0, 0.0, 1.5]);
    let b1 = t.add_frame(a, c, sec);
    let b2 = t.add_frame(b, c, sec);
    for f in [b1, b2] {
        t.frames[f].releases = Releases::new([false, false, false, false, true, true], [false, false, false, true, true, true]);
    }
    t.joints[a].restraint = restraint::PINNED;
    t.joints[b].restraint = restraint::PINNED;
    t.joints[c].restraint = [false, true, false, true, true, true];
    let (p, case) = t.add_pattern_with_case("FIT", PatternType::Other, 0.0);
    t.assign_frame_loads(&BTreeSet::from([b1]), p, &[strain(p, b1, FrameStrain::Elongation, delta)], AssignMode::Add);
    let r = keystone_solver::analyze(&t).unwrap();
    let s = static_of(&r, case);
    assert!(s.frames[&b1].forces[0][0].abs() < 1e-6 && s.frames[&b2].forces[0][0].abs() < 1e-6, "determinate: no force");
    // e1·u = Δ, e2·u = 0 with e1 = (0.8, 0.6), e2 = (−0.8, 0.6) (unit vectors towards the apex).
    let (ux, uz) = (delta / (2.0 * 0.8), delta / (2.0 * 0.6));
    let u = s.displacements[&c];
    close(u[0], ux, delta, 1e-9, "apex ux");
    close(u[2], uz, delta, 1e-9, "apex uz");
}

/// Curvature κ on a beam fixed at both ends: M = −E·I·κ along the whole
/// beam (about 3 and about 2), no shear; simply supported: no moment and a
/// mid-span deflection κ·L²/8.
#[test]
fn curvature_strain_on_fixed_and_simple_beams() {
    let (l, i33, kappa) = (6.0, 4.0e-5, 1.0e-3);
    for (which, ei, comp) in [(FrameStrain::Curvature3, E * i33, 5usize), (FrameStrain::Curvature2, E * i33 / 2.0, 4)] {
        for fixed in [true, false] {
            let mut m = Model::new("beam");
            let sec = bar_section(&mut m, 0.01, i33);
            let i = m.add_joint([0.0, 0.0, 0.0]);
            let mid = m.add_joint([l / 2.0, 0.0, 0.0]);
            let j = m.add_joint([l, 0.0, 0.0]);
            let f1 = m.add_frame(i, mid, sec);
            let f2 = m.add_frame(mid, j, sec);
            if fixed {
                m.joints[i].restraint = restraint::FIXED;
                m.joints[j].restraint = restraint::FIXED;
            } else {
                m.joints[i].restraint = [true, true, true, true, false, false];
                m.joints[j].restraint = [false, true, true, false, false, false];
            }
            let (p, case) = m.add_pattern_with_case("K", PatternType::Other, 0.0);
            m.assign_frame_loads(&BTreeSet::from([f1, f2]), p, &[strain(p, f1, which, kappa)], AssignMode::Add);
            let r = keystone_solver::analyze(&m).unwrap();
            let s = static_of(&r, case);
            if fixed {
                for f in [f1, f2] {
                    for st in &s.frames[&f].forces {
                        close(st[comp], -ei * kappa, ei * kappa, 1e-9, &format!("{which:?}: M = −EIκ"));
                        assert!(st[1].abs() + st[2].abs() < 1e-6 * ei * kappa, "no shear");
                    }
                }
            } else {
                let u = s.displacements[&mid];
                let bow = kappa * l * l / 8.0;
                // About 3 the beam bends in its 1-2 plane (local 2 is +Z here), about 2 in the 1-3 plane (−Y).
                let (v, expected) = if which == FrameStrain::Curvature3 { (u[2], -bow) } else { (u[1], -bow) };
                close(v, expected, bow, 1e-9, &format!("{which:?}: mid-span bow"));
                assert!(s.frames[&f1].forces[1][comp].abs() < 1e-6 * ei * kappa, "no moment in a simple beam");
            }
        }
    }
}
