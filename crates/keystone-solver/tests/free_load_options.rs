//! Free moments and rotated free rectangles against hand calculations.
//!
//! * A free moment M about global Y at a point between the nodes of a
//!   simply supported plate strip (span L along X): the reactions are the
//!   couple ±M/L (Σ FZ = 0, Σ MY of the reactions = −M), on any mesh.
//! * A free moment about the normal of a wall (in its plane): Σ of the base
//!   reaction moments = −M, no net force.
//! * A square rotated 45° whose corner reaches past the strip's end: the
//!   load on the plate is q·(1 − 0.307²) instead of q·0.9 unrotated, and its
//!   moment about the support line matches the clipped polygon.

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

fn close(a: f64, b: f64, scale: f64, rel: f64, what: &str) {
    let err = (a - b).abs() / scale.abs().max(1e-300);
    assert!(err <= rel, "{what}: {a:.9e} vs {b:.9e} (rel err {err:.2e})");
}

/// A 4 m × 1 m shell strip in XY simply supported (UZ) at x = 0 and x = 4,
/// held in plane at one corner (UX, UY) and another (UY), meshed n × 2.
fn strip(n: u32) -> (Model, AreaId, [JointId; 4], PatternId, CaseId) {
    let mut m = Model::new("strip");
    let mat = material(&mut m);
    let sec = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, 0.1));
    let js = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 1.0, 0.0], [0.0, 1.0, 0.0]].map(|p| m.add_joint(p));
    for &j in &js {
        m.joints[j].restraint[2] = true;
    }
    m.joints[js[0]].restraint[0] = true;
    m.joints[js[0]].restraint[1] = true;
    m.joints[js[1]].restraint[1] = true;
    let area = m.add_area(js.to_vec(), sec);
    m.areas[area].mesh = Some(AreaMesh { method: MeshMethod::Divisions { n12: n, n23: 2 }, restrain_edges: false });
    let (p, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    (m, area, js, p, case)
}

/// Σ of the reaction forces.
fn force_sum(r: &StaticResult) -> [f64; 3] {
    std::array::from_fn(|c| r.reactions.values().map(|v| v[c]).sum())
}

#[test]
fn free_moment_on_a_plate_strip() {
    let m0 = 6.0e3;
    for n in [4, 5] {
        let (mut m, _, js, p, case) = strip(n);
        let mut l = FreeLoad::new(p, FreePlane::XY, FreeShape::Point { at: [1.3, 0.37] }, [m0, 0.0], LoadDirection::GlobalY);
        l.moment = true;
        m.free_loads.push(l);
        let r = static_of(&analyze(&m).unwrap(), case);
        let (left, right) = (r.reactions[&js[0]][2] + r.reactions[&js[3]][2], r.reactions[&js[1]][2] + r.reactions[&js[2]][2]);
        // MY = +M turns X into −Z: the support at x = L pushes up by M/L to balance it.
        close(left + right, 0.0, m0 / 4.0, 1e-9, "Σ FZ = 0");
        close(right, m0 / 4.0, m0 / 4.0, 1e-9, "couple M/L at x = L");
        close(left, -m0 / 4.0, m0 / 4.0, 1e-9, "couple −M/L at x = 0");
        // Base reaction moment about Y (about the origin): −M.
        close(r.base_reaction[4], -m0, m0, 1e-9, "base reaction about Y");
    }
}

#[test]
fn free_moment_about_the_normal() {
    // The same strip; MZ (normal to the plate) at a point between nodes.
    let m0 = 5.0e3;
    let (mut m, _, js, p, case) = strip(5);
    let mut l = FreeLoad::new(p, FreePlane::XY, FreeShape::Point { at: [2.3, 0.61] }, [m0, 0.0], LoadDirection::Local3);
    l.moment = true;
    m.free_loads.push(l);
    let r = static_of(&analyze(&m).unwrap(), case);
    let f = force_sum(&r);
    close(f[0], 0.0, m0, 1e-9, "Σ FX = 0");
    close(f[1], 0.0, m0, 1e-9, "Σ FY = 0");
    // Moment of the reactions about Z: only the in-plane supports at y = 0 (x = 0 and 4): 4·FY(x=4) = −M.
    let mz = 4.0 * r.reactions[&js[1]][1] + r.reactions.values().map(|v| v[5]).sum::<f64>();
    close(mz, -m0, m0, 1e-9, "Σ MZ of the reactions = −M");
}

#[test]
fn rotated_rectangle_clipped_by_the_strip() {
    let q = 1.0e3;
    let (mut m, _, js, p, case) = strip(8);
    let mut l = FreeLoad::new(p, FreePlane::XY, FreeShape::Rectangle { from: [3.1, 0.0], to: [4.1, 1.0] }, [q, 0.0], LoadDirection::Gravity);
    // Unrotated: 0.9 m² on the plate.
    m.free_loads.push(l.clone());
    let r = static_of(&analyze(&m).unwrap(), case);
    let total: f64 = r.reactions.values().map(|v| v[2]).sum();
    close(total, 0.9 * q, q, 1e-9, "unrotated");
    // 45° about the centre (3.6, 0.5): a diamond |x − 3.6| + |y − 0.5| ≤ d,
    // d = √2/2. Cut off: past x = 4 a triangle of height h = d − 0.4 (area
    // h², centroid x = 4 + h/3); past y = 0 and y = 1 two triangles of height
    // e = d − 0.5 (area e² each, centroid x = 3.6). On the plate:
    // 1 − h² − 2e² = 0.8199 m² (0.9 m² unrotated).
    l.rotation = 45.0;
    m.free_loads.clear();
    m.free_loads.push(l);
    let r = static_of(&analyze(&m).unwrap(), case);
    let d = std::f64::consts::FRAC_1_SQRT_2;
    let (h, e) = (d - 0.4, d - 0.5);
    let on = 1.0 - h * h - 2.0 * e * e;
    close(on, 0.819_898_987, 1.0, 1e-9, "hand value");
    let total: f64 = r.reactions.values().map(|v| v[2]).sum();
    close(total, on * q, q, 1e-9, "rotated: q·(1 − h² − 2e²)");
    // Lever rule about x = 0: R(x = 4)·4 = the load's moment about that line.
    let moment_x = q * (3.6 * (1.0 - 2.0 * e * e) - h * h * (4.0 + h / 3.0));
    let right = r.reactions[&js[1]][2] + r.reactions[&js[2]][2];
    close(right * 4.0, moment_x, q, 1e-9, "lever rule");
}
