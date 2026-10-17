//! Ribbed, waffle and hollow-block slabs (orthotropic shell sections)
//! against hand calculations: a simply supported strip of one rib module
//! deflects as the T-beam of that rib, in either direction and at any rib
//! angle; self-weight is the concrete of topping and ribs plus the blocks.

use keystone_core::*;
use keystone_solver::*;

mod parity;
use parity::analyze;

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    let err = (actual - expected).abs() / expected.abs().max(1e-300);
    assert!(err <= rel, "{what}: got {actual:.6e}, expected {expected:.6e} (rel err {err:.2e})");
    eprintln!("{what}: {actual:.6e} vs {expected:.6e} (rel err {err:.1e})");
}

const E: f64 = 3.0e10;
const NU: f64 = 0.2;
const GAMMA: f64 = 25.0e3;
const RHO: f64 = 2548.4;

fn concrete(m: &mut Model) -> MaterialId {
    m.materials.insert(Material {
        name: "C30".into(),
        kind: MaterialKind::Concrete,
        e: E,
        nu: NU,
        alpha: 1.0e-5,
        unit_weight: GAMMA,
        unit_mass: RHO,
        fy: 0.0,
        fu: 0.0,
        fc: 30.0e6,
        grade: None,
    })
}

fn static_result(r: &AnalysisResults, case: CaseId) -> &StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s,
        _ => panic!("not static"),
    }
}

/// A plate strip from `origin` along unit vector `dir` (horizontal) of length
/// `l` and width `b`, meshed `n` × 1, simply supported at its two short
/// edges (UZ at the four corners: the elements interpolate w linearly along
/// the edge), loaded by `q` downwards.
fn strip(ribs: RibbedSlab, dir: [f64; 2], l: f64, b: f64, n: u32, q: f64) -> (Model, AreaId, CaseId) {
    let mut m = Model::new("ribbed strip");
    let mat = concrete(&mut m);
    let sec = m.shell_sections.insert(ShellSection::ribbed("R", mat, ShellKind::Plate, 0.07, ribs));
    let perp = [-dir[1], dir[0]];
    let at = |s: f64, t: f64| [s * dir[0] + t * perp[0], s * dir[1] + t * perp[1], 0.0];
    let joints: Vec<JointId> = [at(0.0, 0.0), at(l, 0.0), at(l, b), at(0.0, b)].iter().map(|&p| m.add_joint(p)).collect();
    for &j in &joints {
        m.joints[j].restraint = [false, false, true, false, false, false];
    }
    let area = m.add_area(joints, sec);
    m.areas[area].mesh = Some(AreaMesh::new(MeshMethod::Divisions { n12: n, n23: 1 }));
    let (p, c) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    m.add_area_load(p, area, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: q });
    (m, area, c)
}

/// Mean UZ of the mesh nodes at the middle of the span.
fn midspan_deflection(r: &AnalysisResults, s: &StaticResult, area: AreaId, mid: [f64; 2], radius: f64) -> f64 {
    let geo = &r.mesh.areas[&area];
    let d = &s.areas[&area].mesh.as_ref().unwrap().displacements;
    let at: Vec<f64> = geo
        .positions
        .iter()
        .zip(d)
        .filter(|(p, _)| ((p[0] - mid[0]) * (p[0] - mid[0]) + (p[1] - mid[1]) * (p[1] - mid[1])).sqrt() < radius * 1.0001)
        .map(|(_, u)| u[2])
        .collect();
    assert!(!at.is_empty());
    at.iter().sum::<f64>() / at.len() as f64
}

/// Timoshenko beam: 5wL⁴/(384EI) + wL²/(8·GAv) at midspan.
fn beam_midspan(w: f64, l: f64, ei: f64, gav: f64) -> f64 {
    5.0 * w * l.powi(4) / (384.0 * ei) + w * l * l / (8.0 * gav)
}

/// Hand values of the module used below (70 mm topping, 120 × 250 ribs at
/// 500 mm): I_T = 5.84081e-4 m⁴ (see `keystone_core::properties::ribbed`),
/// shear area of the rib b·h = 0.12 · 0.32.
const IT_500: f64 = 5.84081e-4;

#[test]
fn one_way_strip_deflects_as_the_t_beam() {
    // 48 elements along the span: the error falls as h² (2.7e-3 with 24, 0.7e-3 with 48).
    let (l, s, q) = (6.0, 0.5, 10.0e3);
    let ribs = RibbedSlab::one_way(0.25, 0.12, s);
    let (m, area, case) = strip(ribs, [1.0, 0.0], l, s, 48, q);
    let r = analyze(&m).unwrap();
    let st = static_result(&r, case);
    let w = -midspan_deflection(&r, st, area, [l / 2.0, s / 2.0], s / 2.0);
    let g = E / (2.0 * (1.0 + NU));
    // Per rib: w = q·s; EI = E·I_T; GAv = G·b·h.
    let exact = beam_midspan(q * s, l, E * IT_500, g * 0.12 * 0.32);
    let bending_only = 5.0 * q * s * l.powi(4) / (384.0 * E * IT_500);
    eprintln!("bending only {bending_only:.6e}, with shear {exact:.6e}");
    assert_close(w, exact, 1e-3, "one-way strip midspan deflection (T-beam, 5wL⁴/384EI + shear)");
    // Midspan moment per unit width qL²/8 (M11, ribs along local 1).
    let geo = &r.mesh.areas[&area];
    let forces = &st.areas[&area].mesh.as_ref().unwrap().forces;
    let mut mid = Vec::new();
    for (k, el) in geo.elements.iter().enumerate() {
        for (c, &n) in el.iter().enumerate() {
            if (geo.positions[n as usize][0] - l / 2.0).abs() < 1e-9 {
                mid.push(forces[4 * k + c][3]);
            }
        }
    }
    let m11 = mid.iter().sum::<f64>() / mid.len() as f64;
    assert_close(m11.abs(), q * l * l / 8.0, 5e-3, "midspan M11 = qL²/8");
}

#[test]
fn ribs_across_the_strip_follow_the_rib_angle() {
    let (l, s, q) = (6.0, 0.5, 10.0e3);
    let g = E / (2.0 * (1.0 + NU));
    let exact = beam_midspan(q * s, l, E * IT_500, g * 0.12 * 0.32);
    // Ribs along local 2 (angle 90°) spanning along global Y.
    let ribs = RibbedSlab { angle: 90.0, ..RibbedSlab::one_way(0.25, 0.12, s) };
    let (m, area, case) = strip(ribs, [0.0, 1.0], l, s, 48, q);
    let r = analyze(&m).unwrap();
    let w = -midspan_deflection(&r, static_result(&r, case), area, [-s / 2.0, l / 2.0], s / 2.0);
    assert_close(w, exact, 1e-3, "ribs at 90° spanning along Y");
    // A strip drawn at 30° in plan with the ribs turned 30° from local 1 (global X).
    let a = 30f64.to_radians();
    let ribs = RibbedSlab { angle: 30.0, ..RibbedSlab::one_way(0.25, 0.12, s) };
    let (m, area, case) = strip(ribs, [a.cos(), a.sin()], l, s, 48, q);
    let r = analyze(&m).unwrap();
    let mid = [l / 2.0 * a.cos() - s / 2.0 * a.sin(), l / 2.0 * a.sin() + s / 2.0 * a.cos()];
    let w = -midspan_deflection(&r, static_result(&r, case), area, mid, s / 2.0);
    assert_close(w, exact, 1e-3, "ribs at 30° along a strip drawn at 30°");
    // The same strip with ribs along X (angle 0) is much softer: it spans on the topping.
    let (m, area, case) = strip(RibbedSlab::one_way(0.25, 0.12, s), [a.cos(), a.sin()], l, s, 48, q);
    let r = analyze(&m).unwrap();
    let w0 = -midspan_deflection(&r, static_result(&r, case), area, mid, s / 2.0);
    assert!(w0 > 2.0 * w, "{w0} vs {w}");
}

#[test]
fn waffle_strips_in_both_directions() {
    // Ribs 150 × 300 under a 70 mm topping, at 800 mm along direction 1 and
    // 600 mm along direction 2 (different, so the directions cannot be mixed up).
    let (l, q) = (7.2, 8.0e3);
    let ribs = RibbedSlab { spacing_2: 0.6, ..RibbedSlab::waffle(0.3, 0.15, 0.8) };
    let g = E / (2.0 * (1.0 + NU));
    for (dir, s, second) in [([1.0, 0.0], 0.8, false), ([0.0, 1.0], 0.6, true)] {
        // Hand T-section: flange s × 0.07, web 0.15 × 0.3.
        let af = s * 0.07;
        let aw = 0.045;
        let yb = (af * 0.035 + aw * 0.22) / (af + aw);
        let it = s * 0.07f64.powi(3) / 12.0 + af * (yb - 0.035).powi(2) + 0.15 * 0.027 / 12.0 + aw * (0.22 - yb).powi(2);
        assert_close(ribs.t_section(0.07, second).inertia, it, 1e-12, "waffle T-section by hand");
        let (m, area, case) = strip(ribs, dir, l, s, 48, q);
        let r = analyze(&m).unwrap();
        let mid = if second { [-s / 2.0, l / 2.0] } else { [l / 2.0, s / 2.0] };
        let w = -midspan_deflection(&r, static_result(&r, case), area, mid, s / 2.0);
        let exact = beam_midspan(q * s, l, E * it, g * 0.15 * 0.37);
        assert_close(w, exact, 2e-3, if second { "waffle strip along direction 2" } else { "waffle strip along direction 1" });
    }
}

#[test]
fn self_weight_and_mass_follow_the_true_section() {
    // A 6 × 4 m hollow-block slab on four corner supports: 70 mm topping,
    // 120 × 250 ribs at 520 mm, blocks 1.0 kN/m².
    // Concrete per area 0.07 + 0.03/0.52 = 0.127692 m → 3.19231 kN/m² + 1.0 = 4.19231 kN/m².
    let mut m = Model::new("hollow block");
    let mat = concrete(&mut m);
    let ribs = RibbedSlab::hollow_block(0.25, 0.12, 0.52, 1.0e3);
    let sec = m.shell_sections.insert(ShellSection::ribbed("HB", mat, ShellKind::Shell, 0.07, ribs));
    let joints: Vec<JointId> = [[0.0, 0.0], [6.0, 0.0], [6.0, 4.0], [0.0, 4.0]].iter().map(|p| m.add_joint([p[0], p[1], 0.0])).collect();
    for &j in &joints {
        m.joints[j].restraint = [true, true, true, false, false, false];
    }
    let area = m.add_area(joints, sec);
    m.areas[area].mesh = Some(AreaMesh::new(MeshMethod::Divisions { n12: 6, n23: 4 }));
    let (_, case) = m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
    let r = analyze(&m).unwrap();
    let per_area = GAMMA * (0.07 + 0.03 / 0.52) + 1.0e3;
    assert_close(per_area, 4192.31, 1e-5, "hand weight per area");
    assert_close(static_result(&r, case).base_reaction[2], per_area * 24.0, 1e-9, "self-weight reaction = 4.19231 kN/m² × 24 m²");
    // Joint masses: ρ·t + blocks / g over the area.
    let masses = joint_masses(&m).unwrap();
    let total: f64 = masses.iter().map(|(_, v)| v[0]).sum();
    assert_close(total, (RHO * (0.07 + 0.03 / 0.52) + 1.0e3 / GRAVITY) * 24.0, 1e-9, "mass of the slab");
}

