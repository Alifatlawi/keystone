//! Areas with curved (circular arc) edges (`Area::curves`): the arcs are
//! divided into chords on the arc for the mesh, finer than the element size.
//!
//! Check: a circular plate of radius a under a uniform load q against
//! Timoshenko, *Theory of Plates and Shells* (1940), Ch. III §16 "Uniformly
//! loaded circular plates": centre deflection w = q·a⁴/(64·D) clamped and
//! w = (5 + ν)·q·a⁴/(64·(1 + ν)·D) simply supported (Eq. 68), with
//! D = E·t³/(12·(1 − ν²)). The plate is one area with four corners and four
//! quarter-circle edges; "restrain edges" puts the corners' supports on
//! every boundary node. Also: the meshed area equals the polygon of the
//! chords, and the reactions carry the load on it.

use keystone_core::*;
use keystone_solver::*;

mod parity;
use parity::analyze;

const A: f64 = 2.5; // radius (m)
const T: f64 = 0.05; // thickness (m): a/t = 50, thin
const E: f64 = 30e9;
const NU: f64 = 0.3;
const Q: f64 = 10e3; // N/m²

fn d() -> f64 {
    E * T.powi(3) / (12.0 * (1.0 - NU * NU))
}

fn static_of(r: &AnalysisResults, case: CaseId) -> &StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s,
        _ => panic!("not a static case"),
    }
}

/// The plate meshed at `size`, supported on its rim (`clamped` or pinned),
/// with a joint at the centre for the deflection.
fn plate(size: f64, clamped: bool) -> (Model, AreaId, JointId, CaseId) {
    let mut m = Model::new("circular plate");
    let mat = m.materials.insert(Material {
        name: "M".into(),
        kind: MaterialKind::Other,
        e: E,
        nu: NU,
        alpha: 1e-5,
        unit_weight: 0.0,
        unit_mass: 0.0,
        fy: 0.0,
        fu: 0.0,
        fc: 0.0,
        grade: None,
    });
    let sec = m.shell_sections.insert(ShellSection::new("PLATE", mat, ShellKind::Shell, T));
    let rim: Vec<[f64; 3]> = (0..4).map(|k| {
        let phi = std::f64::consts::FRAC_PI_2 * k as f64;
        [A * phi.cos(), A * phi.sin(), 0.0]
    }).collect();
    let js: Vec<JointId> = rim.iter().map(|&p| m.add_joint(p)).collect();
    for &j in &js {
        m.joints[j].restraint = if clamped { [true; 6] } else { [true, true, true, false, false, false] };
    }
    let a = m.add_area(js.clone(), sec);
    for k in 0..4 {
        let mid = std::f64::consts::FRAC_PI_4 * (2 * k + 1) as f64;
        let on_arc = [A * mid.cos(), A * mid.sin(), 0.0];
        let c = FrameCurve::through(rim[k], rim[(k + 1) % 4], on_arc, CurveSegments::default()).expect("an arc");
        m.areas[a].set_curve(k, Some(c));
    }
    let mut mesh = AreaMesh::new(MeshMethod::MaxSize { size });
    mesh.restrain_edges = true;
    m.areas[a].mesh = Some(mesh);
    let centre = m.add_joint([0.0, 0.0, 0.0]);
    let (p, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    m.add_area_load(p, a, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: Q });
    // A zero joint load keeps the centre joint as a mesh node.
    m.joint_loads.push(JointLoad::new(p, centre, [0.0; 6]));
    (m, a, centre, case)
}

fn centre_deflection(size: f64, clamped: bool) -> (f64, f64, f64) {
    let (m, a, centre, case) = plate(size, clamped);
    assert!(m.validate().iter().all(|i| i.severity != Severity::Error), "{:?}", m.validate());
    let r = analyze(&m).expect("analysis");
    let s = static_of(&r, case);
    let w = -s.displacements[&centre][2];
    // The mesh fills the polygon of the arcs' chords.
    let mesh = &r.mesh.areas[&a];
    let meshed: f64 = (0..mesh.elements.len()).map(|e| polygon_area(&mesh.element_points(e))).sum();
    let outline = m.area_size(a);
    assert!((meshed - outline).abs() < 1e-9 * outline, "size {size}: mesh {meshed} vs outline {outline}");
    // Reactions carry q times that area.
    assert!((s.base_reaction[2] - Q * outline).abs() < 1e-6 * Q * outline, "size {size}: {:?}", s.base_reaction);
    (w, outline, mesh.elements.len() as f64)
}

#[test]
fn clamped_circular_plate_matches_timoshenko() {
    let exact = Q * A.powi(4) / (64.0 * d());
    let mut errors = Vec::new();
    for size in [0.5, 0.25, 0.125] {
        let (w, area, _) = centre_deflection(size, true);
        // The chords' polygon is within 0.1 % of the circle at these sizes.
        assert!(area < std::f64::consts::PI * A * A && area > 0.995 * std::f64::consts::PI * A * A, "{area}");
        errors.push((w - exact) / exact);
    }
    eprintln!("clamped: exact {exact:.6} m, relative errors {errors:?}");
    assert!(errors[2].abs() < 0.02, "{errors:?}");
    assert!(errors[2].abs() <= errors[0].abs() + 1e-3, "converges: {errors:?}");
}

#[test]
fn simply_supported_circular_plate_matches_timoshenko() {
    let exact = (5.0 + NU) * Q * A.powi(4) / (64.0 * (1.0 + NU) * d());
    let mut errors = Vec::new();
    for size in [0.5, 0.25, 0.125] {
        let (w, _, _) = centre_deflection(size, false);
        errors.push((w - exact) / exact);
    }
    eprintln!("simply supported: exact {exact:.6} m, relative errors {errors:?}");
    assert!(errors[2].abs() < 0.02, "{errors:?}");
}

/// Two half-discs sharing a straight diameter, and a ring sector next to a
/// disc quarter sharing the arc: shared curved edges are meshed alike.
#[test]
fn areas_sharing_an_arc_have_one_set_of_nodes_on_it() {
    let mut m = Model::new("shared arc");
    let mat = m.materials.insert(Material::concrete("C", 30e9));
    let sec = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, 0.2));
    let p = |x: f64, y: f64| [x, y, 0.0];
    let o = m.add_joint(p(0.0, 0.0));
    let a1 = m.add_joint(p(2.0, 0.0));
    let b1 = m.add_joint(p(0.0, 2.0));
    let a2 = m.add_joint(p(3.0, 0.0));
    let b2 = m.add_joint(p(0.0, 3.0));
    for j in [o, a1, a2] {
        m.joints[j].restraint = [true; 6];
    }
    let quarter = m.add_area(vec![o, a1, b1], sec);
    let s = std::f64::consts::FRAC_1_SQRT_2;
    m.areas[quarter].set_curve(1, FrameCurve::through(p(2.0, 0.0), p(0.0, 2.0), p(2.0 * s, 2.0 * s), CurveSegments::Count(6)));
    let ring = m.add_area(vec![a1, a2, b2, b1], sec);
    m.areas[ring].set_curve(1, FrameCurve::through(p(3.0, 0.0), p(0.0, 3.0), p(3.0 * s, 3.0 * s), CurveSegments::Count(6)));
    m.areas[ring].set_curve(3, FrameCurve::through(p(0.0, 2.0), p(2.0, 0.0), p(2.0 * s, 2.0 * s), CurveSegments::Count(6)));
    m.areas[quarter].mesh = Some(AreaMesh::new(MeshMethod::MaxSize { size: 0.25 }));
    m.areas[ring].mesh = Some(AreaMesh::new(MeshMethod::MaxSize { size: 0.5 }));
    let (pat, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    m.add_area_load(pat, quarter, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 1e3 });
    m.add_area_load(pat, ring, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 1e3 });
    let r = analyze(&m).expect("analysis");
    // Nodes on the shared arc (radius 2) are the same in both meshes.
    let on_arc = |a: AreaId| -> std::collections::BTreeSet<MeshNodeId> {
        let mesh = &r.mesh.areas[&a];
        mesh.nodes.iter().zip(&mesh.positions).filter(|(_, q)| ((q[0] * q[0] + q[1] * q[1]).sqrt() - 2.0).abs() < 1e-9).map(|(n, _)| *n).collect()
    };
    let (n1, n2) = (on_arc(quarter), on_arc(ring));
    assert!(n1.len() > 7, "the finer quarter divides the arc by its element size: {}", n1.len());
    assert_eq!(n1, n2, "conforming along the arc");
    // Equilibrium with the load on both meshed areas.
    let total: f64 = [quarter, ring].iter().map(|&a| {
        let mesh = &r.mesh.areas[&a];
        (0..mesh.elements.len()).map(|e| polygon_area(&mesh.element_points(e))).sum::<f64>()
    }).sum();
    assert!((static_of(&r, case).base_reaction[2] - 1e3 * total).abs() < 1e-6 * 1e3 * total);
}
