//! Openings in meshed areas (`Model::openings`): holes in the analysis mesh.
//!
//! A plate with a central opening is meshed without elements in the
//! opening, its element area is the net area exactly and its self weight
//! reaction is (A − A_open)·t·γ; the stress concentration at a circular
//! hole in a plate under uniaxial tension tends to Kirsch's factor 3 as the
//! mesh is refined; a slab on beams with an opening crossing two panels is
//! in equilibrium and the beams along the opening are connected; an opening
//! crossing the edge of an area changes its outline.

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

fn material(m: &mut Model, e: f64, nu: f64, gamma: f64) -> MaterialId {
    m.materials.insert(Material {
        name: "M".into(),
        kind: MaterialKind::Other,
        e,
        nu,
        alpha: 1.0e-5,
        unit_weight: gamma,
        unit_mass: gamma / GRAVITY,
        fy: 0.0,
        fu: 0.0,
        fc: 0.0,
        grade: None,
    })
}

fn polygon(m: &mut Model, pts: &[[f64; 3]]) -> Vec<JointId> {
    let tol = m.merge_tolerance();
    pts.iter().map(|&p| m.joint_at_or_add(p, tol)).collect()
}

fn element_area(mesh: &MeshedArea, e: usize) -> f64 {
    polygon_area(&mesh.element_points(e))
}

/// A 6 × 4 m slab on four pinned corners with a 1 × 2 m opening.
fn slab_with_opening(size: f64) -> (Model, AreaId, OpeningId, CaseId) {
    let mut m = Model::new("opening");
    let mat = material(&mut m, 30e9, 0.2, 25e3);
    let sec = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, 0.2));
    let js = polygon(&mut m, &[[0.0, 0.0, 0.0], [6.0, 0.0, 0.0], [6.0, 4.0, 0.0], [0.0, 4.0, 0.0]]);
    for &j in &js {
        m.joints[j].restraint = [true, true, true, false, false, false];
    }
    let area = m.add_area(js, sec);
    m.areas[area].mesh = Some(AreaMesh::new(MeshMethod::MaxSize { size }));
    let o = polygon(&mut m, &[[2.0, 1.0, 0.0], [3.0, 1.0, 0.0], [3.0, 3.0, 0.0], [2.0, 3.0, 0.0]]);
    let opening = m.add_opening(o);
    let (_, case) = m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
    (m, area, opening, case)
}

#[test]
fn plate_with_a_central_opening_is_meshed_around_it() {
    for size in [0.5, 0.25, 0.3] {
        let (m, area, opening, case) = slab_with_opening(size);
        let r = analyze(&m).expect("analysis");
        let mesh = &r.mesh.areas[&area];
        // Valid elements, none inside the opening.
        assert!(mesh.quality.iter().all(|q| q.band() != QualityBand::Invalid), "size {size}: invalid elements");
        for e in 0..mesh.elements.len() {
            let p = mesh.element_points(e);
            let c = p.iter().fold([0.0; 3], |s, q| [s[0] + q[0] / p.len() as f64, s[1] + q[1] / p.len() as f64, 0.0]);
            assert!(!(c[0] > 2.0 && c[0] < 3.0 && c[1] > 1.0 && c[1] < 3.0), "size {size}: element {e} lies in the opening");
        }
        // The element areas add up to the net area exactly.
        let total: f64 = (0..mesh.elements.len()).map(|e| element_area(mesh, e)).sum();
        assert!((total - 22.0).abs() < 1e-9, "size {size}: element area {total}");
        let net = m.area_net(area).unwrap();
        assert!((net.net() - 22.0).abs() < 1e-12);
        // The opening's corners are mesh nodes (model joints).
        for &j in &m.openings[opening].joints {
            assert!(mesh.nodes.contains(&MeshNodeId::Joint(j)), "size {size}: opening corner not in the mesh");
        }
        // Self weight: (A − A_open)·t·γ.
        let s = static_of(&r, case);
        let w = 22.0 * 0.2 * 25e3;
        assert!((s.base_reaction[2] - w).abs() < 1e-6 * w, "size {size}: reaction {} vs {w}", s.base_reaction[2]);
        assert!(r.mesh.summary.triangles == 0 || size == 0.3, "size {size}: {} triangles", r.mesh.summary.triangles);
    }
}

#[test]
fn area_loads_and_masses_leave_the_opening_out() {
    let (mut m, area, _, _) = slab_with_opening(0.5);
    let (p, case) = m.add_pattern_with_case("LIVE", PatternType::Live, 0.0);
    m.add_area_load(p, area, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 2e3 });
    let r = analyze(&m).expect("analysis");
    let s = static_of(&r, case);
    assert!((s.base_reaction[2] - 22.0 * 2e3).abs() < 1e-6 * 44e3, "{}", s.base_reaction[2]);
    let total: f64 = joint_masses(&m).unwrap().iter().map(|(_, v)| v[2]).sum();
    let expected = 22.0 * 0.2 * 25e3 / GRAVITY;
    assert!((total - expected).abs() < 1e-9 * expected, "mass {total} vs {expected}");
}

/// Kirsch: a small circular hole of radius `a` in a plate under uniaxial
/// tension σ has σ_xx = 3σ at the edge of the hole across the load. A
/// quarter plate (symmetry on x = 0 and y = 0) of half-width 10a: a fine
/// square area of size 3a around the hole (elements of size `h`) and a
/// coarse L-shaped area around it. The hole is a 4n-gon with sides about
/// `h` long whose edges (not corners) cross the symmetry lines, so the
/// stress is read on a straight boundary (a corner of the polygon would be
/// a re-entrant corner of the plate with a stress singularity). Returns the
/// concentration factor at x = 0 on the hole and the number of elements.
fn kirsch(h: f64) -> (f64, usize) {
    let a = 1.0;
    let l = 10.0 * a;
    let (t, sigma) = (0.01, 1.0e6);
    let mut m = Model::new("kirsch");
    let mat = material(&mut m, 2.0e11, 0.3, 0.0);
    let sec = m.shell_sections.insert(ShellSection::new("M", mat, ShellKind::Membrane, t));
    let r_in = 3.0 * a;
    let coarse = (4.0 * h).min(1.0);
    let n_edge = 10usize;
    let mut outer: Vec<[f64; 3]> = vec![[r_in, 0.0, 0.0], [l, 0.0, 0.0]];
    for k in 1..n_edge {
        outer.push([l, l * k as f64 / n_edge as f64, 0.0]);
    }
    outer.extend([[l, l, 0.0], [0.0, l, 0.0], [0.0, r_in, 0.0], [r_in, r_in, 0.0]]);
    let outer_joints = polygon(&mut m, &outer);
    let inner_joints = polygon(&mut m, &[[0.0, 0.0, 0.0], [r_in, 0.0, 0.0], [r_in, r_in, 0.0], [0.0, r_in, 0.0]]);
    let inner = m.add_area(inner_joints, sec);
    let outer_area = m.add_area(outer_joints.clone(), sec);
    m.areas[inner].mesh = Some(AreaMesh { method: MeshMethod::MaxSize { size: h }, restrain_edges: true });
    m.areas[outer_area].mesh = Some(AreaMesh { method: MeshMethod::MaxSize { size: coarse }, restrain_edges: true });
    let n = 4 * ((std::f64::consts::FRAC_PI_2 * a / h).ceil() as usize).max(2);
    let hole: Vec<[f64; 3]> = (0..n)
        .map(|k| {
            let th = std::f64::consts::TAU * (k as f64 + 0.5) / n as f64;
            [a * th.cos(), a * th.sin(), 0.0]
        })
        .collect();
    let hole_joints = polygon(&mut m, &hole);
    m.add_opening(hole_joints);
    // Symmetry: UX = 0 on x = 0, UY = 0 on y = 0 (the corners of both
    // areas; the mesh joints on these edges follow by "restrain edges").
    for (_, j) in m.joints.iter_mut() {
        let p = j.position;
        for d in 2..6 {
            j.restraint[d] = true;
        }
        j.restraint[0] = p[0].abs() < 1e-9;
        j.restraint[1] = p[1].abs() < 1e-9;
    }
    // Tension σ on x = l: joint forces by tributary length.
    let (pat, case) = m.add_pattern_with_case("T", PatternType::Other, 0.0);
    let edge: Vec<JointId> = outer_joints.iter().copied().filter(|&j| (m.joints[j].position[0] - l).abs() < 1e-9).collect();
    for &j in &edge {
        let y = m.joints[j].position[1];
        let s = l / n_edge as f64;
        let trib = if y.abs() < 1e-9 || (y - l).abs() < 1e-9 { s / 2.0 } else { s };
        m.add_joint_load(pat, j, [sigma * t * trib, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }
    let r = analyze(&m).expect("analysis");
    let s = static_of(&r, case);
    let mesh = &r.mesh.areas[&inner];
    // The node where the hole meets x = 0.
    let y_top = a * (std::f64::consts::PI / n as f64).cos();
    let node = mesh
        .positions
        .iter()
        .position(|p| p[0].abs() < 1e-9 && (p[1] - y_top).abs() < 1e-9)
        .expect("hole edge on the symmetry line is a mesh node");
    let forces = &s.areas[&inner].mesh.as_ref().unwrap().forces;
    let mut v = Vec::new();
    for (e, el) in mesh.elements.iter().enumerate() {
        for k in 0..4 {
            if el[k] as usize == node && (k < 3 || !mesh.is_triangle(e)) {
                v.push(forces[4 * e + k][0]);
            }
        }
    }
    let f11 = v.iter().sum::<f64>() / v.len() as f64;
    (f11 / t / sigma, r.mesh.summary.elements)
}

#[test]
fn stress_concentration_at_a_circular_opening_tends_to_kirsch() {
    let mut out = Vec::new();
    for h in [0.5, 0.25, 0.125, 0.0625] {
        let (k, n) = kirsch(h);
        println!("Kirsch: element size a/{:.0}: {n} elements, SCF {k:.3}", 1.0 / h);
        out.push(k);
    }
    // Finite width (d/W = 0.1): Heywood's gross-section factor 3.03. The
    // node value converges from below at about first order (measured
    // 2.47, 2.69, 2.83, 2.94; Richardson from the last two: 3.04).
    assert!(out.windows(2).all(|w| w[1] > w[0] && (w[1] - 3.03).abs() < 0.7 * (w[0] - 3.03).abs()), "{out:?}");
    let k = out.len();
    let extrapolated = 2.0 * out[k - 1] - out[k - 2];
    println!("Kirsch: Richardson estimate {extrapolated:.3}");
    assert!((out[k - 1] - 3.03).abs() < 0.15 && (extrapolated - 3.03).abs() < 0.05, "{out:?}");
}

#[test]
fn slab_on_beams_with_an_opening_across_two_panels_is_in_equilibrium() {
    let mut m = Model::new("slab");
    let mat = material(&mut m, 30e9, 0.2, 25e3);
    let beam = m.sections.insert(FrameSection::new("B", mat, SectionShape::Rectangle { depth: 0.5, width: 0.3 }));
    let sec = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, 0.2));
    // Two 5 × 4 m panels on beams, columns as pinned supports at the corners.
    let xs = [0.0, 5.0, 10.0];
    let ys = [0.0, 4.0];
    let mut grid = Vec::new();
    for &x in &xs {
        let mut row = Vec::new();
        for &y in &ys {
            let j = m.add_joint([x, y, 3.0]);
            m.joints[j].restraint = [true, true, true, false, false, false];
            row.push(j);
        }
        grid.push(row);
    }
    for i in 0..2 {
        m.add_frame(grid[i][0], grid[i + 1][0], beam);
        m.add_frame(grid[i][1], grid[i + 1][1], beam);
    }
    for row in &grid {
        m.add_frame(row[0], row[1], beam);
    }
    let mut panels = Vec::new();
    for i in 0..2 {
        let a = m.add_area(vec![grid[i][0], grid[i + 1][0], grid[i + 1][1], grid[i][1]], sec);
        m.areas[a].mesh = Some(AreaMesh::new(MeshMethod::MaxSize { size: 0.5 }));
        panels.push(a);
    }
    // A 2 × 1 m opening across the middle beam, with trimmer beams along its long sides.
    let o = polygon(&mut m, &[[4.0, 1.5, 3.0], [6.0, 1.5, 3.0], [6.0, 2.5, 3.0], [4.0, 2.5, 3.0]]);
    m.add_opening(o.clone());
    m.add_frame(o[0], o[1], beam);
    m.add_frame(o[3], o[2], beam);
    let (p, case) = m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
    for &a in &panels {
        m.add_area_load(p, a, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 3e3 });
    }
    assert_eq!(m.opening_areas(m.openings.first_id().unwrap()), panels);
    let r = analyze(&m).expect("analysis");
    let s = static_of(&r, case);
    let net = 40.0 - 2.0;
    let beams: f64 = m.frames.ids().map(|f| m.frame_length(f)).sum::<f64>() * 0.15 * 25e3;
    let expected = net * (0.2 * 25e3 + 3e3) + beams;
    assert!((s.base_reaction[2] - expected).abs() < 1e-6 * expected, "{} vs {expected}", s.base_reaction[2]);
    // The middle beam is cut at the opening edges (mesh nodes on it) and the
    // trimmer beams are split at the mesh nodes along them: connected.
    let total: f64 = panels.iter().map(|a| {
        let mesh = &r.mesh.areas[a];
        (0..mesh.elements.len()).map(|e| element_area(mesh, e)).sum::<f64>()
    }).sum();
    assert!((total - net).abs() < 1e-9, "{total}");
    let trimmer = m.frame_between(o[0], o[1]).unwrap();
    assert!(s.frames[&trimmer].forces.len() > 2);
    let mid = m.frame_between(grid[1][0], grid[1][1]).unwrap();
    // The middle beam carries load on both sides of the opening.
    assert!(s.frames[&mid].forces.iter().map(|f| f[5].abs()).fold(0.0, f64::max) > 1e3, "{:?}", s.frames[&mid].forces);
}

#[test]
fn an_opening_across_the_edge_of_an_area_changes_its_outline() {
    let mut m = Model::new("edge");
    let mat = material(&mut m, 30e9, 0.2, 25e3);
    let sec = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, 0.2));
    let js = polygon(&mut m, &[[0.0, 0.0, 0.0], [6.0, 0.0, 0.0], [6.0, 4.0, 0.0], [0.0, 4.0, 0.0]]);
    for &j in &js {
        m.joints[j].restraint = [true, true, true, false, false, false];
    }
    let area = m.add_area(js, sec);
    m.areas[area].mesh = Some(AreaMesh::new(MeshMethod::MaxSize { size: 0.4 }));
    // Notch at the top edge and an opening at the corner (6, 0) without that support.
    let o = polygon(&mut m, &[[2.0, 3.0, 0.0], [3.0, 3.0, 0.0], [3.0, 5.0, 0.0], [2.0, 5.0, 0.0]]);
    m.add_opening(o);
    let (_, case) = m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
    let r = analyze(&m).expect("analysis");
    let mesh = &r.mesh.areas[&area];
    let total: f64 = (0..mesh.elements.len()).map(|e| element_area(mesh, e)).sum();
    assert!((total - 23.0).abs() < 1e-9, "{total}");
    let w = 23.0 * 0.2 * 25e3;
    assert!((static_of(&r, case).base_reaction[2] - w).abs() < 1e-6 * w);
    // An opening covering the whole area is an error.
    let o = polygon(&mut m, &[[-1.0, -1.0, 0.0], [7.0, -1.0, 0.0], [7.0, 5.0, 0.0], [-1.0, 5.0, 0.0]]);
    let all = m.add_opening(o);
    assert!(analyze(&m).is_err());
    m.openings.remove(all);
    // An opening touching the edge at a single point is reported.
    let o = polygon(&mut m, &[[4.0, 4.0, 0.0], [5.0, 3.0, 0.0], [5.0, 3.5, 0.0]]);
    m.add_opening(o);
    let e = analyze(&m).err().map(|e| e.to_string()).unwrap_or_default();
    assert!(e.contains("single point"), "{e}");
}
