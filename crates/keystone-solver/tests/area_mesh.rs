//! Analysis-time meshing of area objects (`Area::mesh`, `AnalysisOptions::area_mesh`).
//!
//! Areas stay single objects in the model; the analysis divides them into
//! shell elements. These tests check convergence against classical plate
//! and shell solutions, equality with the same mesh drawn by hand, the
//! connection of beams and columns, conforming meshes between areas, edge
//! constraints to unmeshed areas, general polygons and mesh quality.

use keystone_core::*;
use keystone_solver::*;

mod parity;
use parity::analyze;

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

fn material(m: &mut Model, e: f64, nu: f64) -> MaterialId {
    m.materials.insert(Material {
        name: "M".into(),
        kind: MaterialKind::Other,
        e,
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

/// Index of the mesh node of `area` at `p`.
fn node_at(r: &AnalysisResults, area: AreaId, p: [f64; 3]) -> usize {
    let mesh = &r.mesh.areas[&area];
    mesh.positions
        .iter()
        .position(|q| (0..3).all(|k| (q[k] - p[k]).abs() < 1e-9))
        .unwrap_or_else(|| panic!("no mesh node at {p:?}"))
}

/// Average of resultant `comp` of the mesh elements meeting at node `n`.
fn nodal_resultant(r: &AnalysisResults, s: &StaticResult, area: AreaId, n: usize, comp: usize) -> f64 {
    let mesh = &r.mesh.areas[&area];
    let forces = &s.areas[&area].mesh.as_ref().unwrap().forces;
    let mut v = Vec::new();
    for (e, el) in mesh.elements.iter().enumerate() {
        for k in 0..4 {
            if el[k] as usize == n && (k < 3 || !mesh.is_triangle(e)) {
                v.push(forces[4 * e + k][comp]);
            }
        }
    }
    v.iter().sum::<f64>() / v.len() as f64
}

// ---- plates ------------------------------------------------------------------------

const PLATE: (f64, f64, f64, f64, f64) = (2.0, 0.01, 2.0e11, 0.3, 1.0e3); // a, t, E, ν, q

/// A square plate as one area, meshed at analysis time with elements of at
/// most `size`; edges supported through "restrain edges".
fn auto_plate(size: f64, clamped: bool) -> (Model, AreaId, CaseId) {
    let (a, t, e, nu, q) = PLATE;
    let mut m = Model::new("plate");
    let mat = material(&mut m, e, nu);
    let sec = m.shell_sections.insert(ShellSection::new("P", mat, ShellKind::Plate, t));
    let js: Vec<JointId> = [[0.0, 0.0, 0.0], [a, 0.0, 0.0], [a, a, 0.0], [0.0, a, 0.0]].iter().map(|&p| m.add_joint(p)).collect();
    for &j in &js {
        let r = &mut m.joints[j].restraint;
        r[2] = true;
        if clamped {
            r[3] = true;
            r[4] = true;
        }
    }
    let area = m.add_area(js, sec);
    m.areas[area].mesh = Some(AreaMesh { method: MeshMethod::MaxSize { size }, restrain_edges: true });
    let (p, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    m.add_area_load(p, area, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: q });
    (m, area, case)
}

/// The same plate drawn as n × n areas (the existing hand-meshed model).
fn manual_plate(n: usize) -> (Model, Vec<Vec<JointId>>, CaseId) {
    let (a, t, e, nu, q) = PLATE;
    let mut m = Model::new("plate");
    let mat = material(&mut m, e, nu);
    let sec = m.shell_sections.insert(ShellSection::new("P", mat, ShellKind::Plate, t));
    let grid: Vec<Vec<JointId>> = (0..=n)
        .map(|i| (0..=n).map(|j| m.add_joint([a * i as f64 / n as f64, a * j as f64 / n as f64, 0.0])).collect())
        .collect();
    for i in 0..n {
        for j in 0..n {
            m.add_area(vec![grid[i][j], grid[i + 1][j], grid[i + 1][j + 1], grid[i][j + 1]], sec);
        }
    }
    for i in 0..=n {
        for j in 0..=n {
            if i == 0 || j == 0 || i == n || j == n {
                m.joints[grid[i][j]].restraint[2] = true;
            }
        }
    }
    let (p, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    for id in m.areas.ids().collect::<Vec<_>>() {
        m.add_area_load(p, id, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: q });
    }
    (m, grid, case)
}

fn plate_coefficients(r: &AnalysisResults, area: AreaId, case: CaseId) -> (f64, f64) {
    let (a, t, e, nu, q) = PLATE;
    let d = e * t.powi(3) / (12.0 * (1.0 - nu * nu));
    let s = static_of(r, case);
    let c = node_at(r, area, [a / 2.0, a / 2.0, 0.0]);
    let w = -s.areas[&area].mesh.as_ref().unwrap().displacements[c][2] * d / (q * a.powi(4));
    let mx = nodal_resultant(r, s, area, c, 3) / (q * a * a);
    close(s.base_reaction[2], q * a * a, q * a * a, 1e-9, "plate equilibrium");
    (w, mx)
}

#[test]
fn simply_supported_plate_from_one_area_converges_to_timoshenko() {
    // Timoshenko & Woinowsky-Krieger, Table 8 (ν = 0.3): w = 0.00406 q a⁴/D, Mx = 0.0479 q a².
    let mut errors = Vec::new();
    for n in [4usize, 8, 16] {
        let (m, area, case) = auto_plate(PLATE.0 / n as f64, false);
        let r = analyze(&m).unwrap();
        assert_eq!(r.mesh.areas[&area].elements.len(), n * n, "{n} × {n} mesh");
        assert_eq!(r.mesh.areas[&area].method, "mapped");
        let (w, mx) = plate_coefficients(&r, area, case);
        let (ew, em) = ((w - 0.00406).abs() / 0.00406, (mx.abs() - 0.0479).abs() / 0.0479);
        eprintln!("SS plate {n}×{n}: w = {w:.6} (err {:.2}%), Mx = {:.5} (err {:.2}%)", 100.0 * ew, mx.abs(), 100.0 * em);
        errors.push((ew, em));
        // Identical to the plate drawn as n × n areas.
        let (manual, grid, mcase) = manual_plate(n);
        let rm = analyze(&manual).unwrap();
        let sm = static_of(&rm, mcase);
        let s = static_of(&r, case);
        let mesh = &r.mesh.areas[&area];
        let disp = &s.areas[&area].mesh.as_ref().unwrap().displacements;
        let scale = sm.max_translation();
        for i in 0..=n {
            for j in 0..=n {
                let p = manual.joints[grid[i][j]].position;
                let k = node_at(&r, area, p);
                for d in 0..6 {
                    let ref_scale = if d < 3 { scale } else { sm.displacements.values().map(|v| v[d].abs()).fold(0.0, f64::max).max(1e-30) };
                    close(disp[k][d], sm.displacements[&grid[i][j]][d], ref_scale, 1e-9, &format!("{n}×{n} node ({i},{j}) dof {d}"));
                }
            }
        }
        assert_eq!(mesh.positions.len(), (n + 1) * (n + 1));
        // Mesh quality: all squares.
        assert!(mesh.quality.iter().all(|q| q.band() == QualityBand::Good && (q.aspect - 1.0).abs() < 1e-9));
    }
    assert!(errors[1].0 < errors[0].0 && errors[2].0 < errors[1].0, "deflection converges: {errors:?}");
    assert!(errors[2].0 < 0.01 && errors[2].1 < 0.02, "16 × 16 within 1 % (w) and 2 % (M): {errors:?}");
}

#[test]
fn clamped_plate_from_one_area_converges() {
    // Timoshenko & Woinowsky-Krieger, Table 35: w = 0.00126 q a⁴/D, Mx(centre) = 0.0231 q a².
    let mut prev = f64::INFINITY;
    for n in [4usize, 8, 16] {
        let (m, area, case) = auto_plate(PLATE.0 / n as f64, true);
        let r = analyze(&m).unwrap();
        let (w, mx) = plate_coefficients(&r, area, case);
        let err = (w - 0.00126).abs() / 0.00126;
        eprintln!("clamped plate {n}×{n}: w = {w:.6} (err {:.2}%), Mx = {:.5}", 100.0 * err, mx.abs());
        assert!(err < prev, "converges");
        prev = err;
        if n == 16 {
            assert!(err < 0.02, "{err}");
            assert!((mx.abs() - 0.0231).abs() / 0.0231 < 0.03, "{mx}");
        }
    }
}

// ---- slab on beams -----------------------------------------------------------------

/// One 6 m × 5 m bay at z = 3 m on four columns with whole edge beams and
/// one slab area; `manual`: divided 4 × 4 by Edit > Divide, else meshed at
/// analysis time with elements of at most 1.5 m (which gives 4 × 4).
fn slab_bay(manual: bool) -> (Model, CaseId, FrameId, AreaId) {
    let mut m = Model::new("slab bay");
    let conc = m.materials.insert(Material::concrete("C", 30e6));
    let beam = m.sections.insert(FrameSection::new("B", conc, SectionShape::Rectangle { depth: 0.6, width: 0.3 }));
    let col = m.sections.insert(FrameSection::new("COL", conc, SectionShape::Rectangle { depth: 0.4, width: 0.4 }));
    let slab = m.shell_sections.insert(ShellSection::new("SLAB", conc, ShellKind::Shell, 0.2));
    let corners = [[0.0, 0.0, 3.0], [6.0, 0.0, 3.0], [6.0, 5.0, 3.0], [0.0, 5.0, 3.0]];
    let top: Vec<JointId> = corners.iter().map(|&p| m.add_joint(p)).collect();
    let mut beams = Vec::new();
    for k in 0..4 {
        beams.push(m.add_frame(top[k], top[(k + 1) % 4], beam));
        let b = m.add_joint([corners[k][0], corners[k][1], 0.0]);
        m.joints[b].restraint = restraint::FIXED;
        m.add_frame(b, top[k], col);
    }
    let a = m.add_area(top.clone(), slab);
    let (dead, case) = m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
    m.add_area_load(dead, a, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 5e3 });
    m.add_frame_load(dead, beams[0], FrameLoadKind::uniform(LoadDirection::Gravity, 8e3));
    if manual {
        edit::mesh::divide_area(&mut m, a, 4, 4);
    } else {
        m.areas[a].mesh = Some(AreaMesh::new(MeshMethod::MaxSize { size: 1.5 }));
    }
    (m, case, beams[0], a)
}

#[test]
fn slab_on_beams_from_one_area_matches_manual_division() {
    let (auto, case, beam, area) = slab_bay(false);
    let (manual, mcase, mbeam, _) = slab_bay(true);
    assert_eq!(auto.areas.len(), 1);
    let ra = analyze(&auto).unwrap();
    let rm = analyze(&manual).unwrap();
    assert_eq!(ra.stats.equations, rm.stats.equations);
    assert_eq!(ra.stats.frame_elements, rm.stats.frame_elements, "edge beams split at the mesh joints");
    assert_eq!(ra.stats.area_elements, 16);
    assert_eq!(ra.stats.mesh_joints, 25 - 4);
    let (sa, sm) = (static_of(&ra, case), static_of(&rm, mcase));
    let scale = sm.base_reaction.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    for d in 0..6 {
        close(sa.base_reaction[d], sm.base_reaction[d], scale, 1e-9, "base reaction");
    }
    for (j, r) in &sm.reactions {
        for d in 0..6 {
            close(sa.reactions[j][d], r[d], scale, 1e-9, "column reactions");
        }
    }
    // Every slab joint: the auto mesh node at the same place moves the same.
    let disp = &sa.areas[&area].mesh.as_ref().unwrap().displacements;
    let dscale = sm.max_translation();
    for (jid, j) in manual.joints.iter() {
        if j.position[2] != 3.0 {
            continue;
        }
        let k = node_at(&ra, area, j.position);
        for d in 0..3 {
            close(disp[k][d], sm.displacements[&jid][d], dscale, 1e-9, "slab displacement");
        }
    }
    // The edge beam: same stations and forces.
    let (fa, fm) = (&sa.frames[&beam], &sm.frames[&mbeam]);
    assert_eq!(fa.stations, fm.stations);
    let fscale = fm.forces.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
    for (x, y) in fa.forces.iter().flatten().zip(fm.forces.iter().flatten()) {
        close(*x, *y, fscale, 1e-9, "edge beam forces");
    }
    // The area's own joints report the corner values of the mesh elements.
    assert_eq!(sa.areas[&area].forces.len(), 4);
}

// ---- Scordelis–Lo roof -------------------------------------------------------------

/// The Scordelis–Lo roof (R = 25, L = 50, 40°, t = 0.25, E = 4.32e8, ν = 0,
/// 90 per unit area) as `n` flat panel areas around the arc, each one area
/// from end to end, meshed along its length at analysis time.
fn scordelis_lo(n: usize) -> f64 {
    let (r, l, t) = (25.0, 50.0, 0.25);
    let half = 40f64.to_radians();
    let mut m = Model::new("Scordelis-Lo");
    let mat = material(&mut m, 4.32e8, 0.0);
    let sec = m.shell_sections.insert(ShellSection::new("ROOF", mat, ShellKind::Shell, t));
    let ends: Vec<[JointId; 2]> = (0..=n)
        .map(|j| {
            let phi = -half + 2.0 * half * j as f64 / n as f64;
            let at = |x: f64| [x, r * phi.sin(), r * phi.cos()];
            [m.add_joint(at(0.0)), m.add_joint(at(l))]
        })
        .collect();
    for e in &ends {
        for &j in e {
            let rr = &mut m.joints[j].restraint;
            rr[1] = true;
            rr[2] = true;
        }
    }
    m.joints[ends[n / 2][0]].restraint[0] = true;
    let (pat, case) = m.add_pattern_with_case("G", PatternType::Dead, 0.0);
    let mut first = None;
    for j in 0..n {
        let a = m.add_area(vec![ends[j][0], ends[j][1], ends[j + 1][1], ends[j + 1][0]], sec);
        m.areas[a].mesh = Some(AreaMesh::new(MeshMethod::MaxSize { size: l / n as f64 }));
        m.add_area_load(pat, a, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 90.0 });
        first.get_or_insert(a);
    }
    let res = analyze(&m).unwrap();
    let s = static_of(&res, case);
    let a = first.unwrap();
    assert_eq!(res.mesh.areas[&a].elements.len(), n, "{n} elements along each panel");
    let mid = {
        let p0 = m.joints[ends[0][0]].position;
        node_at(&res, a, [l / 2.0, p0[1], p0[2]])
    };
    -s.areas[&a].mesh.as_ref().unwrap().displacements[mid][2]
}

#[test]
fn scordelis_lo_roof_from_one_area_per_panel_converges() {
    // Reference vertical displacement at the middle of the free edge: 0.3024.
    let mut prev = f64::INFINITY;
    for n in [6usize, 12, 24] {
        let w = scordelis_lo(n);
        let err = (w - 0.3024).abs() / 0.3024;
        eprintln!("Scordelis-Lo {n} panels × {n} elements: w = {w:.4} (err {:.2}%)", 100.0 * err);
        assert!(err < prev, "converges: {w}");
        prev = err;
    }
    assert!(prev < 0.03, "24 × 24 within 3 %: {prev}");
}

// ---- several areas -----------------------------------------------------------------

fn membrane_model() -> (Model, ShellSectionId) {
    let mut m = Model::new("membrane");
    m.options.active_dofs = [true, true, false, false, false, true];
    let mat = material(&mut m, 2.0e10, 0.25);
    let sec = m.shell_sections.insert(ShellSection::new("W", mat, ShellKind::Membrane, 0.2));
    (m, sec)
}

fn rect(m: &mut Model, sec: ShellSectionId, x0: f64, x1: f64, y0: f64, y1: f64) -> AreaId {
    let tol = 1e-6;
    let js = [[x0, y0, 0.0], [x1, y0, 0.0], [x1, y1, 0.0], [x0, y1, 0.0]].map(|p| m.joint_at_or_add(p, tol));
    m.add_area(js.to_vec(), sec)
}

/// Two 2 m × 2 m areas side by side, meshed at 0.5 m and `fine`.
fn two_areas(fine: f64) -> (AreaId, AreaId, AnalysisMesh) {
    let (mut m, sec) = membrane_model();
    let a = rect(&mut m, sec, 0.0, 2.0, 0.0, 2.0);
    let b = rect(&mut m, sec, 2.0, 4.0, 0.0, 2.0);
    m.areas[a].mesh = Some(AreaMesh::new(MeshMethod::MaxSize { size: 0.5 }));
    m.areas[b].mesh = Some(AreaMesh::new(MeshMethod::MaxSize { size: fine }));
    let mesh = analysis_mesh(&m).unwrap();
    (a, b, mesh)
}

fn on_shared_edge(mesh: &AnalysisMesh, area: AreaId) -> Vec<MeshNodeId> {
    let ma = &mesh.areas[&area];
    let mut v: Vec<MeshNodeId> = ma.nodes.iter().zip(&ma.positions).filter(|(_, p)| (p[0] - 2.0).abs() < 1e-9).map(|(n, _)| *n).collect();
    v.sort();
    v
}

#[test]
fn shared_edges_between_areas_are_conforming() {
    // 0.5 m next to 0.25 m: the shared edge takes the finer division (8
    // segments) and both meshes use the same joints on it. The coarser area
    // stays a mapped mesh: its opposite (free) edge is raised to 8 as well.
    let (a, b, mesh) = two_areas(0.25);
    let ea = on_shared_edge(&mesh, a);
    assert_eq!(ea.len(), 9);
    assert_eq!(ea, on_shared_edge(&mesh, b), "the same joints on both sides");
    assert_eq!(mesh.areas[&a].method, "mapped");
    assert_eq!(mesh.areas[&a].elements.len(), 4 * 8);
    assert_eq!(mesh.areas[&b].method, "mapped");
    assert_eq!(mesh.areas[&b].elements.len(), 64);

    // 0.5 m next to 0.1 m: raising the far edge from 4 to 20 segments is too
    // much, so the coarser area gets a free mesh that grades from 20 segments
    // on the shared edge to 4 on the far edge; all quadrilaterals.
    let (a, b, mesh) = two_areas(0.1);
    let ea = on_shared_edge(&mesh, a);
    assert_eq!(ea.len(), 21);
    assert_eq!(ea, on_shared_edge(&mesh, b));
    let ma = &mesh.areas[&a];
    assert_eq!(ma.method, "free");
    assert!((0..ma.elements.len()).all(|e| !ma.is_triangle(e)));
    assert!(ma.quality.iter().all(|q| q.band() != QualityBand::Invalid));
    let far = ma.positions.iter().filter(|p| p[0].abs() < 1e-9).count();
    assert_eq!(far, 5, "the far edge keeps 4 segments");
    let total: f64 = (0..ma.elements.len()).map(|e| polygon_area(&ma.element_points(e))).sum();
    close(total, 4.0, 4.0, 1e-9, "elements cover the area");
    eprintln!("transition mesh: {} elements, bands {:?}", ma.elements.len(), mesh.summary.bands);
}

#[test]
fn edge_constraints_tie_a_meshed_area_to_an_unmeshed_neighbour() {
    // Uniform tension through an unmeshed area (one element) into a meshed
    // one: with the mesh joints on the shared edge tied to it, the stress is
    // uniform everywhere (a patch test of the constraint).
    let (mut m, sec) = membrane_model();
    let a = rect(&mut m, sec, 0.0, 1.0, 0.0, 1.0);
    let b = rect(&mut m, sec, 1.0, 2.0, 0.0, 1.0);
    m.areas[b].mesh = Some(AreaMesh { method: MeshMethod::Divisions { n12: 3, n23: 4 }, restrain_edges: true });
    for p in [[2.0, 0.0, 0.0], [2.0, 1.0, 0.0]] {
        let j = m.joint_at(p, 1e-9).unwrap();
        m.joints[j].restraint[0] = true;
    }
    let j0 = m.joint_at([2.0, 0.0, 0.0], 1e-9).unwrap();
    m.joints[j0].restraint[1] = true;
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    let p = 1.0e5;
    for y in [0.0, 1.0] {
        let j = m.joint_at([0.0, y, 0.0], 1e-9).unwrap();
        m.add_joint_load(pat, j, [-p / 2.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }
    let r = analyze(&m).unwrap();
    assert_eq!(r.mesh.summary.edge_constraints, 3, "three mesh joints on the shared edge");
    let s = static_of(&r, case);
    // F11 = p per unit width (tension) in every element of both areas.
    for f in &s.areas[&a].forces {
        close(f[0], p, p, 1e-9, "unmeshed area F11");
    }
    for f in &s.areas[&b].mesh.as_ref().unwrap().forces {
        close(f[0], p, p, 1e-9, "meshed area F11");
        close(f[1], 0.0, p, 1e-9, "meshed area F22");
    }
    close(s.base_reaction[0], p, p, 1e-9, "equilibrium");
    // Reactions at the restrained mesh edge joints are reported.
    assert_eq!(s.generated_reactions.len(), 3);
}

#[test]
fn l_shaped_polygon_area_is_meshed_with_quadrilaterals() {
    let mut m = Model::new("L");
    let conc = m.materials.insert(Material::concrete("C", 30e6));
    let sec = m.shell_sections.insert(ShellSection::new("S", conc, ShellKind::Shell, 0.2));
    let pts = [[0.0, 0.0, 0.0], [6.0, 0.0, 0.0], [6.0, 3.0, 0.0], [3.0, 3.0, 0.0], [3.0, 6.0, 0.0], [0.0, 6.0, 0.0]];
    let js: Vec<JointId> = pts.iter().map(|&p| m.add_joint(p)).collect();
    for &j in &js {
        m.joints[j].restraint = restraint::PINNED;
    }
    let a = m.add_area(js, sec);
    m.areas[a].mesh = Some(AreaMesh { method: MeshMethod::MaxSize { size: 0.5 }, restrain_edges: true });
    let (pat, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    m.add_area_load(pat, a, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 1e3 });
    let r = analyze(&m).unwrap();
    let mesh = &r.mesh.areas[&a];
    assert!((0..mesh.elements.len()).all(|e| !mesh.is_triangle(e)), "all quadrilaterals");
    let total: f64 = (0..mesh.elements.len()).map(|e| polygon_area(&mesh.element_points(e))).sum();
    close(total, 27.0, 27.0, 1e-9, "elements cover the L");
    let bad = mesh.quality.iter().filter(|q| q.band() >= QualityBand::Poor).count();
    assert_eq!(bad, 0, "no poor elements: {:?}", r.mesh.summary);
    eprintln!("{}", r.mesh.summary.message());
    // Edge joints every 0.5 m along the 24 m perimeter.
    let edge_nodes = mesh.positions.iter().filter(|p| {
        let (x, y) = (p[0], p[1]);
        x.abs() < 1e-9 || y.abs() < 1e-9 || (x - 6.0).abs() < 1e-9 || (y - 6.0).abs() < 1e-9 || ((x - 3.0).abs() < 1e-9 && y >= 3.0) || ((y - 3.0).abs() < 1e-9 && x >= 3.0)
    });
    assert_eq!(edge_nodes.count(), 48);
    let s = static_of(&r, case);
    close(s.base_reaction[2], 27e3, 27e3, 1e-9, "equilibrium");
    // An unmeshed polygon is refused.
    m.areas[a].mesh = None;
    assert!(matches!(analyze(&m), Err(AnalysisError::InvalidModel(_))));
}

#[test]
fn interior_column_and_beam_inside_a_slab_are_connected() {
    // An 8 m × 6 m slab area on edge supports with a column ending at an
    // interior point and a beam crossing it: the mesh has a joint at the
    // column top and joints along the beam, so both carry load.
    let mut m = Model::new("slab");
    let conc = m.materials.insert(Material::concrete("C", 30e6));
    let sec = m.shell_sections.insert(ShellSection::new("S", conc, ShellKind::Shell, 0.2));
    let col = m.sections.insert(FrameSection::new("C", conc, SectionShape::Rectangle { depth: 0.4, width: 0.4 }));
    let js: Vec<JointId> = [[0.0, 0.0, 3.0], [8.0, 0.0, 3.0], [8.0, 6.0, 3.0], [0.0, 6.0, 3.0]].iter().map(|&p| m.add_joint(p)).collect();
    for &j in &js {
        m.joints[j].restraint = restraint::PINNED;
    }
    let a = m.add_area(js.clone(), sec);
    m.areas[a].mesh = Some(AreaMesh { method: MeshMethod::MaxSize { size: 0.5 }, restrain_edges: true });
    let top = m.add_joint([2.7, 3.3, 3.0]);
    let foot = m.add_joint([2.7, 3.3, 0.0]);
    m.joints[foot].restraint = restraint::FIXED;
    m.add_frame(foot, top, col);
    // A beam across the slab at x = 5.5 (from edge to edge).
    let b0 = m.add_joint([5.5, 0.0, 3.0]);
    let b1 = m.add_joint([5.5, 6.0, 3.0]);
    let beam = m.add_frame(b0, b1, col);
    let (pat, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    m.add_area_load(pat, a, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 10e3 });
    let r = analyze(&m).unwrap();
    let mesh = &r.mesh.areas[&a];
    assert!(mesh.nodes.contains(&MeshNodeId::Joint(top)), "the column top is a mesh node");
    assert!(mesh.nodes.contains(&MeshNodeId::Joint(b0)) && mesh.nodes.contains(&MeshNodeId::Joint(b1)));
    let along = mesh.positions.iter().filter(|p| (p[0] - 5.5).abs() < 1e-9).count();
    assert!(along >= 13, "mesh joints along the beam: {along}");
    let s = static_of(&r, case);
    assert!(s.reactions[&foot][2] > 30e3, "the column carries load: {:?}", s.reactions[&foot]);
    assert!(r.stats.frame_elements > 2, "the beam is split at the mesh joints");
    assert!(s.frames[&beam].forces.iter().any(|f| f[5].abs() > 1e3), "the beam bends");
    close(s.base_reaction[2], 10e3 * 48.0, 10e3 * 48.0, 1e-9, "equilibrium");
}

#[test]
fn auto_method_follows_the_grid() {
    // A two-bay slab as one area with grid lines at x = 0, 4, 8: the "auto"
    // method cuts it at x = 4, so the mesh has a joint line there and both
    // bays are mapped meshes.
    let mut m = Model::new("grid");
    m.grid = GridSystem { x: vec![0.0, 4.0, 8.0], y: vec![0.0, 5.0], z: vec![0.0], ..Default::default() };
    let conc = m.materials.insert(Material::concrete("C", 30e6));
    let sec = m.shell_sections.insert(ShellSection::new("S", conc, ShellKind::Shell, 0.2));
    let js: Vec<JointId> = [[0.0, 0.0, 0.0], [8.0, 0.0, 0.0], [8.0, 5.0, 0.0], [0.0, 5.0, 0.0]].iter().map(|&p| m.add_joint(p)).collect();
    let a = m.add_area(js, sec);
    m.options.area_mesh = AreaMesh::new(MeshMethod::Auto { size: 0.7 });
    let mesh = analysis_mesh(&m).unwrap();
    let ma = &mesh.areas[&a];
    assert_eq!(ma.method, "mapped");
    let line = ma.positions.iter().filter(|p| (p[0] - 4.0).abs() < 1e-9).count();
    assert_eq!(line, 9, "a joint line on grid line x = 4 (5 m / 0.7 → 8 segments)");
    assert_eq!(ma.elements.len(), 2 * 6 * 8);
    // Without "auto" (maximum size only) the slab is one mapped region: 12 × 8.
    m.options.area_mesh = AreaMesh::new(MeshMethod::MaxSize { size: 0.7 });
    let plain = analysis_mesh(&m).unwrap();
    assert_eq!(plain.areas[&a].elements.len(), 12 * 8);
}

#[test]
fn masses_and_loads_of_mesh_joints_go_to_the_model_joints() {
    // The public joint masses (used for storey weights) keep the slab's total
    // mass and its centre when the mesh joints' masses are shared out.
    let mut m = Model::new("mass");
    let conc = m.materials.insert(Material::concrete("C", 30e6));
    let sec = m.shell_sections.insert(ShellSection::new("S", conc, ShellKind::Shell, 0.2));
    let js: Vec<JointId> = [[0.0, 0.0, 3.0], [7.0, 0.0, 3.0], [7.0, 4.0, 3.0], [0.0, 4.0, 3.0]].iter().map(|&p| m.add_joint(p)).collect();
    for &j in &js {
        m.joints[j].restraint = restraint::PINNED;
    }
    let a = m.add_area(js.clone(), sec);
    let unmeshed = joint_masses(&m).unwrap();
    m.areas[a].mesh = Some(AreaMesh::new(MeshMethod::MaxSize { size: 0.5 }));
    let meshed = joint_masses(&m).unwrap();
    let total = |v: &[(JointId, [f64; 6])]| v.iter().map(|(_, x)| x[0]).sum::<f64>();
    let moment = |v: &[(JointId, [f64; 6])]| v.iter().map(|(j, x)| x[0] * m.joints[*j].position[0]).sum::<f64>();
    close(total(&meshed), total(&unmeshed), total(&unmeshed), 1e-12, "total mass");
    close(moment(&meshed), moment(&unmeshed), moment(&unmeshed), 1e-9, "first moment");
}

#[test]
fn default_none_leaves_results_unchanged() {
    // An area with an explicit "none" and the default: one element each, no mesh in the results.
    let (m, case, _, _) = slab_bay(true);
    let r = analyze(&m).unwrap();
    assert!(r.mesh.is_empty());
    assert_eq!(r.stats.area_elements, 0);
    let json = serde_json::to_string(&r).unwrap();
    assert!(!json.contains("\"mesh\"") && !json.contains("generated_reactions") && !json.contains("area_elements"));
    assert!(static_of(&r, case).areas.values().all(|a| a.mesh.is_none()));
}
