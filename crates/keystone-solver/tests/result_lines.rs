//! Result lines along slabs against plate theory and statics: a simply
//! supported square plate against Navier's series (Timoshenko &
//! Woinowsky-Krieger, Theory of Plates and Shells, §30 and Table 8), and a
//! one-way slab whose line integral of the moment across its width is the
//! beam moment q·b·L²/8.

use keystone_core::*;
use keystone_solver::post::result_lines::{self, LineGeometry};
use keystone_solver::*;
use std::f64::consts::PI;

const PLATE: (f64, f64, f64, f64, f64) = (2.0, 0.01, 2.0e11, 0.3, 1.0e3); // a, t, E, ν, q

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

fn static_of(r: &AnalysisResults, case: CaseId) -> &StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s,
        _ => panic!("not a static case"),
    }
}

fn rel(a: f64, b: f64) -> f64 {
    (a - b).abs() / b.abs()
}

/// A simply supported square plate as one area meshed into n × n elements.
fn plate(n: usize) -> (Model, CaseId) {
    let (a, t, e, nu, q) = PLATE;
    let mut m = Model::new("plate");
    let mat = material(&mut m, e, nu);
    let sec = m.shell_sections.insert(ShellSection::new("P", mat, ShellKind::Plate, t));
    let js: Vec<JointId> = [[0.0, 0.0, 0.0], [a, 0.0, 0.0], [a, a, 0.0], [0.0, a, 0.0]].iter().map(|&p| m.add_joint(p)).collect();
    for &j in &js {
        m.joints[j].restraint[2] = true;
    }
    let area = m.add_area(js, sec);
    m.areas[area].mesh = Some(AreaMesh { method: MeshMethod::MaxSize { size: a / n as f64 }, restrain_edges: true });
    let (p, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    m.add_area_load(p, area, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: q });
    (m, case)
}

/// Navier's series for the simply supported square plate: Mx at (x, y) and
/// ∫ Mx dx along y from 0 to a (odd terms up to `terms`).
fn navier_mx(x: f64, y: f64) -> (f64, f64) {
    let (a, t, e, nu, q) = PLATE;
    let d = e * t.powi(3) / (12.0 * (1.0 - nu * nu));
    let (mut mx, mut integral) = (0.0, 0.0);
    for m in (1..200).step_by(2) {
        for n in (1..200).step_by(2) {
            let (mf, nf) = (m as f64, n as f64);
            let amn = 16.0 * q / (PI.powi(6) * d * mf * nf * ((mf / a).powi(2) + (nf / a).powi(2)).powi(2));
            let (al, be) = (mf * PI / a, nf * PI / a);
            let c = d * amn * (al * al + nu * be * be);
            mx += c * (al * x).sin() * (be * y).sin();
            integral += c * (2.0 * a / (mf * PI)) * (be * y).sin();
        }
    }
    (mx, integral)
}

fn geometry(m: &Model, line: &ResultLine) -> LineGeometry {
    result_lines::prepare(m, &analysis_mesh(m).unwrap(), line).unwrap()
}

/// The value of the diagram at distance `s` (the mean of the samples there).
fn value_at(g: &LineGeometry, m: &Model, r: &StaticResult, q: LineQuantity, s: f64) -> f64 {
    let v: Vec<f64> = g.samples(m, r, q).into_iter().flatten().filter(|x| (x.s - s).abs() < 1e-9).map(|x| x.value).collect();
    assert!(!v.is_empty(), "no sample at {s}");
    v.iter().sum::<f64>() / v.len() as f64
}

#[test]
fn simply_supported_plate_against_navier() {
    let (a, t, e, nu, q) = PLATE;
    let d = e * t.powi(3) / (12.0 * (1.0 - nu * nu));
    let (m, case) = plate(16);
    let r = analyze(&m).unwrap();
    let s = static_of(&r, case);
    // Through the centre along X (on a mesh line: the elements on both sides averaged).
    let line = ResultLine::new("C", [0.0, a / 2.0, 0.0], [a, a / 2.0, 0.0], ProjectionAxis::Z);
    let g = geometry(&m, &line);
    assert!((g.covered - a).abs() < 1e-9 && (g.length - a).abs() < 1e-9);
    assert!(g.segments.iter().all(|seg| seg.parts.len() == 2), "a line on a mesh line reads both neighbours");
    // Centre: Table 8 (ν = 0.3) Mx = 0.0479 q a², w = 0.00406 q a⁴/D.
    let mx = value_at(&g, &m, s, LineQuantity::M11, a / 2.0).abs() / (q * a * a);
    let w = -value_at(&g, &m, s, LineQuantity::Uz, a / 2.0) * d / (q * a.powi(4));
    eprintln!("centre: Mx = {mx:.5} q a² (Table 8: 0.0479), w = {w:.6} q a⁴/D (0.00406)");
    assert!(rel(mx, 0.0479) < 0.02 && rel(w, 0.00406) < 0.01);
    // The section moment on a line along X is My (n = −Y): equal to Mx at the centre by symmetry.
    let mn = value_at(&g, &m, s, LineQuantity::Mn, a / 2.0).abs() / (q * a * a);
    assert!(rel(mn, 0.0479) < 0.02, "Mn = M22 at the centre: {mn}");
    // Quarter point and the integral along the line, against the series.
    let (navier_q, navier_int) = navier_mx(a / 4.0, a / 2.0);
    let mq = value_at(&g, &m, s, LineQuantity::M11, a / 4.0).abs();
    let int = g.integral(&m, s, LineQuantity::M11).abs();
    eprintln!("x = a/4: Mx = {mq:.4} N·m/m (Navier {navier_q:.4}); ∫ Mx dx = {int:.4} N·m (Navier {navier_int:.4})");
    assert!(rel(mq, navier_q) < 0.02, "Mx at a/4");
    assert!(rel(int, navier_int) < 0.02, "integral of Mx along y = a/2");
    // A diagonal through the centre: the section moment is Mx there too (M12 = 0, Mx = My).
    let diag = ResultLine::new("D", [0.1, 0.1, 0.0], [a - 0.1, a - 0.1, 0.0], ProjectionAxis::Z);
    let gd = geometry(&m, &diag);
    let c = 2f64.sqrt() * (a / 2.0 - 0.1);
    let mut near: Vec<(f64, f64)> = gd.samples(&m, s, LineQuantity::Mn).into_iter().flatten().map(|x| ((x.s - c).abs(), x.value)).collect();
    near.sort_by(|x, y| x.0.total_cmp(&y.0));
    eprintln!("diagonal at the centre: Mn = {:.5} q a²", near[0].1.abs() / (q * a * a));
    assert!(near[0].0 < 1e-9 && rel(near[0].1.abs() / (q * a * a), 0.0479) < 0.03);
}

/// A one-way slab (span L in X on line supports at x = 0 and L, free edges
/// at y = 0 and b) drawn as n × m areas (one element each): the integral of
/// the section moment across the width at midspan is the beam moment
/// q·b·L²/8 whatever its distribution across the width; at L/4 the moment
/// is q·b·3L²/32 and the shear q·b·L/4 (statics).
#[test]
fn one_way_slab_line_integral_is_the_beam_moment() {
    let (l, b, t, e, nu, q) = (4.0, 2.0, 0.2, 30.0e9, 0.2, 5.0e3);
    let (nx, ny) = (16, 8);
    let mut m = Model::new("one-way");
    let mat = material(&mut m, e, nu);
    let sec = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Plate, t));
    let grid: Vec<Vec<JointId>> = (0..=nx).map(|i| (0..=ny).map(|j| m.add_joint([l * i as f64 / nx as f64, b * j as f64 / ny as f64, 0.0])).collect()).collect();
    for i in 0..nx {
        for j in 0..ny {
            m.add_area(vec![grid[i][j], grid[i + 1][j], grid[i + 1][j + 1], grid[i][j + 1]], sec);
        }
    }
    for j in 0..=ny {
        m.joints[grid[0][j]].restraint[2] = true;
        m.joints[grid[nx][j]].restraint[2] = true;
    }
    // In-plane and drilling freedoms of a plate model.
    m.joints[grid[0][0]].restraint = [true, true, true, false, false, true];
    m.joints[grid[0][ny]].restraint[0] = true;
    let (p, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    for id in m.areas.ids().collect::<Vec<_>>() {
        m.add_area_load(p, id, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: q });
    }
    let (p2, case2) = m.add_pattern_with_case("Q2", PatternType::Live, 0.0);
    for id in m.areas.ids().collect::<Vec<_>>().into_iter().step_by(2) {
        m.add_area_load(p2, id, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: q });
    }
    let combo = m.add_combo("C", ComboType::LinearAdd, &[(ResultSource::Case(case), 1.35), (ResultSource::Case(case2), -0.5)]);
    let env = m.add_combo("E", ComboType::Envelope, &[(ResultSource::Case(case), 1.0), (ResultSource::Case(case2), 1.0)]);
    let r = analyze(&m).unwrap();
    let s = static_of(&r, case);
    let beam = q * b * l * l / 8.0;
    // At midspan, on an element edge (both sides averaged); the line runs across the width.
    let mid = ResultLine::new("M", [l / 2.0, 0.0, 0.0], [l / 2.0, b, 0.0], ProjectionAxis::Z);
    let g = geometry(&m, &mid);
    let int = g.integral(&m, s, LineQuantity::Mn);
    eprintln!("midspan: ∫ Mn ds = {int:.2} N·m, q·b·L²/8 = {beam:.2} N·m ({:.3} %)", 100.0 * rel(int.abs(), beam));
    assert!(rel(int.abs(), beam) < 0.01);
    // Mn = M11 here (n = ±X); the twisting moment integrates to ~0 by symmetry.
    close_rel(g.integral(&m, s, LineQuantity::M11), int, 1e-12, "Mn = M11 across the span");
    assert!(g.integral(&m, s, LineQuantity::Mnt).abs() < 1e-6 * beam);
    // At L/4 + an offset inside the elements (not on a mesh line).
    let x = 1.1;
    let quarter = ResultLine::new("Q", [x, -0.5, 0.0], [x, b + 0.5, 0.0], ProjectionAxis::Z);
    let gq = geometry(&m, &quarter);
    assert!((gq.length - (b + 1.0)).abs() < 1e-12 && (gq.covered - b).abs() < 1e-9, "only over the slab");
    assert!(gq.notes.iter().any(|n| n.contains("crosses areas over")));
    let mx = q * b * (l * x - x * x) / 2.0;
    let vx = q * b * (l / 2.0 - x);
    let (im, iv) = (gq.integral(&m, s, LineQuantity::Mn), gq.integral(&m, s, LineQuantity::Vn));
    eprintln!("x = {x}: ∫ Mn = {im:.2} (statics {mx:.2}), ∫ Vn = {iv:.2} (statics {vx:.2})");
    assert!(rel(im.abs(), mx) < 0.02, "moment at x = {x}");
    // The transverse shear is constant per element: its value is exact at the element centre (x = 1.125).
    assert!(rel(iv.abs(), q * b * (l / 2.0 - 1.125)) < 1e-6, "shear at x = {x}");
    // Combinations: the integral is combined like the results.
    let diagrams = |src| result_lines::line_diagrams(&m, &r, &g, LineQuantity::Mn, src);
    let one = |c| diagrams(ResultSource::Case(c))[0].integral.unwrap();
    let lin = diagrams(ResultSource::Combo(combo));
    close_rel(lin[0].integral.unwrap(), 1.35 * one(case) - 0.5 * one(case2), 1e-9, "linear combination of the integral");
    let en = diagrams(ResultSource::Combo(env));
    assert_eq!(en.iter().map(|d| d.step).collect::<Vec<_>>(), ["Max", "Min"]);
    close_rel(en[0].integral.unwrap(), one(case).max(one(case2)), 1e-12, "envelope max");
    close_rel(en[1].integral.unwrap(), one(case).min(one(case2)), 1e-12, "envelope min");
    // Every line of the model at once.
    let mut m2 = m.clone();
    m2.result_lines.insert(mid.clone());
    let all = result_lines::result_line_results(&m2, &r);
    assert_eq!(all.len(), 1);
    assert!(all[0].diagrams.iter().any(|d| d.source == ResultSource::Case(case) && d.integral.is_some_and(|v| rel(v.abs(), beam) < 0.01)));
}

fn close_rel(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol * b.abs().max(1e-12), "{what}: {a} vs {b}");
}

#[test]
fn lines_that_cross_nothing_are_reported() {
    let (m, _) = plate(4);
    let away = ResultLine::new("A", [5.0, 0.0, 0.0], [6.0, 0.0, 0.0], ProjectionAxis::Z);
    assert!(result_lines::prepare(&m, &analysis_mesh(&m).unwrap(), &away).unwrap_err().contains("crosses no area"));
    let vertical = ResultLine::new("V", [1.0, 1.0, 0.0], [1.0, 1.0, 3.0], ProjectionAxis::Z);
    assert!(result_lines::prepare(&m, &analysis_mesh(&m).unwrap(), &vertical).is_err());
}
