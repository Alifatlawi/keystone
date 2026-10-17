//! Line supports and line hinges on area edges against closed-form
//! solutions: a square plate simply supported on four edges (Navier), line
//! springs under a strip (reaction q·L/2 per unit length of each line), two
//! spans joined by a hinge (two simply supported spans) or by a moment
//! spring, and a support in edge axes on a skew edge.

use keystone_core::*;
use keystone_solver::*;

mod parity;
use parity::analyze;

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    let err = (actual - expected).abs() / expected.abs().max(1e-300);
    assert!(err <= rel, "{what}: got {actual:.6e}, expected {expected:.6e} (rel err {err:.2e})");
    eprintln!("{what}: {actual:.6e} vs {expected:.6e} (rel err {err:.1e})");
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

fn static_result(r: &AnalysisResults, case: CaseId) -> &StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s,
        _ => panic!("not static"),
    }
}

fn uz_only() -> LineSupport {
    use DofSupport::{Fixed, Free};
    LineSupport { dofs: [Free, Free, Fixed, Free, Free, Free], axes: EdgeAxes::Global }
}

/// A rectangular area from (x0, 0) to (x1, b) in plane XY, meshed n12 × n23.
fn panel(m: &mut Model, sec: ShellSectionId, x0: f64, x1: f64, b: f64, n12: u32, n23: u32) -> (AreaId, [JointId; 4]) {
    let at = |m: &mut Model, p: [f64; 3]| m.joint_at(p, 1e-9).unwrap_or_else(|| m.add_joint(p));
    let j = [at(m, [x0, 0.0, 0.0]), at(m, [x1, 0.0, 0.0]), at(m, [x1, b, 0.0]), at(m, [x0, b, 0.0])];
    let a = m.add_area(j.to_vec(), sec);
    m.areas[a].mesh = Some(AreaMesh::new(MeshMethod::Divisions { n12, n23 }));
    (a, j)
}

/// Reactions of the nodes on the line x = `x` (model and generated joints).
fn line_reaction(r: &AnalysisResults, m: &Model, s: &StaticResult, x: f64) -> [f64; 6] {
    let mut out = [0.0; 6];
    for (id, v) in &s.reactions {
        if (m.joints[*id].position[0] - x).abs() < 1e-9 {
            (0..6).for_each(|d| out[d] += v[d]);
        }
    }
    for (k, v) in &s.generated_reactions {
        if (r.mesh.generated[*k as usize][0] - x).abs() < 1e-9 {
            (0..6).for_each(|d| out[d] += v[d]);
        }
    }
    out
}

#[test]
fn plate_simply_supported_by_line_supports_matches_navier() {
    // Timoshenko & Woinowsky-Krieger, Table 8: w_max = 0.00406·q·a⁴/D for a
    // square plate, ν = 0.3. Thin plate (a/t = 100) so Mindlin elements
    // approach Kirchhoff's value.
    let (q, a, t, e, nu): (f64, f64, f64, f64, f64) = (1.0e4, 4.0, 0.04, 3.0e10, 0.3);
    let d = e * t.powi(3) / (12.0 * (1.0 - nu * nu));
    let navier = 0.00406 * q * a.powi(4) / d;
    for (kind, support) in [(ShellKind::Plate, uz_only()), (ShellKind::Shell, LineSupportPreset::Hinged.support())] {
        let mut m = Model::new("Navier");
        let mat = material(&mut m, e, nu);
        let sec = m.shell_sections.insert(ShellSection::new("P", mat, kind, t));
        let (area, j) = panel(&mut m, sec, 0.0, a, a, 16, 16);
        for k in 0..4 {
            m.set_area_edge(area, [j[k], j[(k + 1) % 4]], EdgeChange::Support(Some(support)));
        }
        let (p, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
        m.add_area_load(p, area, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: q });
        let r = analyze(&m).unwrap();
        let s = static_result(&r, case);
        let geo = &r.mesh.areas[&area];
        let centre = geo.positions.iter().position(|p| (p[0] - a / 2.0).abs() < 1e-9 && (p[1] - a / 2.0).abs() < 1e-9).unwrap();
        let w = -s.areas[&area].mesh.as_ref().unwrap().displacements[centre][2];
        assert_close(w, navier, 5e-3, &format!("{kind:?}: centre deflection vs 0.00406·qa⁴/D"));
        assert_close(s.base_reaction[2], q * a * a, 1e-9, "Σ reactions = q·a²");
        // The same plate with its edge joints restrained one by one (the mesh's "restrain edges").
        let mut m2 = m.clone();
        m2.areas[area].edges.clear();
        m2.areas[area].mesh.as_mut().unwrap().restrain_edges = true;
        for &jj in &j {
            m2.joints[jj].restraint = if kind == ShellKind::Plate { [false, false, true, false, false, false] } else { [true, true, true, false, false, false] };
        }
        let r2 = analyze(&m2).unwrap();
        let w2 = -static_result(&r2, case).areas[&area].mesh.as_ref().unwrap().displacements[centre][2];
        assert!((w - w2).abs() <= 1e-12 * w, "line supports {w} vs restrained edge joints {w2}");
    }
}

#[test]
fn line_springs_carry_q_l_over_two_per_unit_length() {
    // A strip L × b on vertical line springs k along its two short edges, ν = 0
    // (cylindrical bending): each line carries q·L/2 per unit length, settles
    // (q·L/2)/k, and the midspan deflects (q·L/2)/k + 5qL⁴/(384·D).
    let (q, l, b, t, e, k): (f64, f64, f64, f64, f64, f64) = (1.0e4, 6.0, 1.0, 0.2, 3.0e10, 5.0e6);
    let mut m = Model::new("line springs");
    let mat = material(&mut m, e, 0.0);
    let sec = m.shell_sections.insert(ShellSection::new("P", mat, ShellKind::Plate, t));
    let (area, j) = panel(&mut m, sec, 0.0, l, b, 24, 4);
    let spring = LineSupport { dofs: [DofSupport::Free, DofSupport::Free, DofSupport::Spring(k), DofSupport::Free, DofSupport::Free, DofSupport::Free], axes: EdgeAxes::Edge };
    m.set_area_edge(area, [j[3], j[0]], EdgeChange::Support(Some(spring)));
    m.set_area_edge(area, [j[1], j[2]], EdgeChange::Support(Some(spring)));
    let (p, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    m.add_area_load(p, area, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: q });
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    for x in [0.0, l] {
        assert_close(line_reaction(&r, &m, s, x)[2], q * l / 2.0 * b, 1e-9, &format!("reaction of the line spring at x = {x} (q·L/2 · b)"));
    }
    let geo = &r.mesh.areas[&area];
    let disp = &s.areas[&area].mesh.as_ref().unwrap().displacements;
    let settle = q * l / 2.0 / k;
    for (pos, u) in geo.positions.iter().zip(disp) {
        if pos[0].abs() < 1e-9 {
            assert_close(-u[2], settle, 1e-9, "settlement (q·L/2)/k");
        }
    }
    let mid: Vec<f64> = geo.positions.iter().zip(disp).filter(|(p, _)| (p[0] - l / 2.0).abs() < 1e-9).map(|(_, u)| -u[2]).collect();
    let dd = e * t.powi(3) / 12.0;
    assert_close(mid.iter().sum::<f64>() / mid.len() as f64, settle + 5.0 * q * l.powi(4) / (384.0 * dd), 2e-3, "midspan deflection");
}

/// Two strips of span `l` (x = 0…l and l…2l) on line supports (UZ) at x = 0,
/// l and 2l; `hinge` on the second strip's edge at x = l.
fn two_spans(hinge: Option<LineHinge>) -> (Model, AnalysisResults, CaseId, [AreaId; 2]) {
    let (q, l, b, t) = (1.0e4, 4.0, 1.0, 0.2);
    let mut m = Model::new("two spans");
    let mat = material(&mut m, 3.0e10, 0.0);
    let sec = m.shell_sections.insert(ShellSection::new("P", mat, ShellKind::Plate, t));
    let (a1, j1) = panel(&mut m, sec, 0.0, l, b, 16, 2);
    let (a2, j2) = panel(&mut m, sec, l, 2.0 * l, b, 16, 2);
    m.set_area_edge(a1, [j1[3], j1[0]], EdgeChange::Support(Some(uz_only())));
    m.set_area_edge(a1, [j1[1], j1[2]], EdgeChange::Support(Some(uz_only())));
    m.set_area_edge(a2, [j2[1], j2[2]], EdgeChange::Support(Some(uz_only())));
    if let Some(h) = hinge {
        m.set_area_edge(a2, [j2[3], j2[0]], EdgeChange::Hinge(Some(h)));
    }
    let (p, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    for a in [a1, a2] {
        m.add_area_load(p, a, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: q });
    }
    let r = analyze(&m).unwrap();
    (m, r, case, [a1, a2])
}

#[test]
fn hinged_joint_gives_two_simply_supported_spans() {
    let (q, l, b) = (1.0e4, 4.0, 1.0);
    let d = 3.0e10 * 0.2f64.powi(3) / 12.0;
    // Continuous: middle reaction 10qL/8 per unit width (two-span beam).
    let (m, r, case, _) = two_spans(None);
    let s = static_result(&r, case);
    assert_close(line_reaction(&r, &m, s, l)[2], 1.25 * q * l * b, 2e-3, "continuous: middle line reaction 10qL/8");
    // With a moment hinge on the second strip's edge: qL at the middle, qL/2 at the ends.
    let (m, r, case, [a1, a2]) = two_spans(Some(LineHingePreset::Moment.hinge()));
    let s = static_result(&r, case);
    assert_close(line_reaction(&r, &m, s, l)[2], q * l * b, 1e-6, "hinged: middle line reaction qL");
    assert_close(line_reaction(&r, &m, s, 0.0)[2], 0.5 * q * l * b, 1e-6, "hinged: end reaction qL/2");
    assert_close(s.base_reaction[2], 2.0 * q * l * b, 1e-9, "Σ reactions");
    // Each span deflects as a simply supported one: 5qL⁴/(384D) at its middle.
    let exact = 5.0 * q * l.powi(4) / (384.0 * d);
    for (area, x) in [(a1, l / 2.0), (a2, 1.5 * l)] {
        let geo = &r.mesh.areas[&area];
        let disp = &s.areas[&area].mesh.as_ref().unwrap().displacements;
        let w: Vec<f64> = geo.positions.iter().zip(disp).filter(|(p, _)| (p[0] - x).abs() < 1e-9).map(|(_, u)| -u[2]).collect();
        assert_close(w.iter().sum::<f64>() / w.len() as f64, exact, 3e-3, "span deflection 5qL⁴/384D");
        // The moments at the hinge line are those at a simple support: the
        // same as at the outer ends (the elements' corner values, which are
        // not exactly zero at any simple support, here 12 % of qL²/8 at the
        // first element), against qL²/8 across a continuous support.
        let forces = &s.areas[&area].mesh.as_ref().unwrap().forces;
        let m_at = |x: f64| -> f64 {
            geo.elements
                .iter()
                .enumerate()
                .flat_map(|(k, el)| el.iter().enumerate().map(move |(c, &n)| (k, c, n)))
                .filter(|&(_, _, n)| (geo.positions[n as usize][0] - x).abs() < 1e-9)
                .map(|(k, c, _)| forces[4 * k + c][3].abs())
                .fold(0.0, f64::max)
        };
        let (hinge, end) = (m_at(l), m_at(if area == a1 { 0.0 } else { 2.0 * l }));
        assert!((hinge - end).abs() < 1e-6 * end, "M11 at the hinge {hinge} vs at the simple support {end}");
        assert!(hinge < 0.15 * q * l * l / 8.0, "M11 at the hinge {hinge}");
    }
}

#[test]
fn moment_spring_across_the_joint() {
    // A rotational spring k per unit length between the spans: by symmetry
    // the joint moment is M = (k·qL³/12D) / (1 + 2kL/3D); with k = 1.5·D/L,
    // M = qL²/16 and the middle reaction is qL + 2M/L = 9qL/8.
    let (q, l, b) = (1.0e4, 4.0, 1.0);
    let d = 3.0e10 * 0.2f64.powi(3) / 12.0;
    let k = 1.5 * d / l;
    let hinge = LineHinge { dofs: [DofSupport::Fixed, DofSupport::Fixed, DofSupport::Fixed, DofSupport::Spring(k)] };
    let (m, r, case, _) = two_spans(Some(hinge));
    assert_close(line_reaction(&r, &m, static_result(&r, case), l)[2], 9.0 / 8.0 * q * l * b, 2e-3, "middle line reaction 9qL/8");
}

#[test]
fn edge_axes_support_on_a_skew_edge() {
    // A membrane square turned 30° in plan, pushed against one edge by an
    // in-plane load normal to it; the edge is held only normal to itself
    // (edge axis 2) and its first corner in every direction. The support
    // takes q·A along the normal, the edge nodes do not move along it but
    // slide along the edge (Poisson's expansion).
    let (q, a) = (1.0e3, 2.0);
    let ang = 30f64.to_radians();
    let (c, s) = (ang.cos(), ang.sin());
    let mut m = Model::new("skew");
    let mat = material(&mut m, 3.0e10, 0.2);
    let sec = m.shell_sections.insert(ShellSection::new("W", mat, ShellKind::Membrane, 0.2));
    let at = |u: f64, v: f64| [u * c - v * s, u * s + v * c, 0.0];
    let j: Vec<JointId> = [at(0.0, 0.0), at(a, 0.0), at(a, a), at(0.0, a)].iter().map(|&p| m.add_joint(p)).collect();
    let area = m.add_area(j.clone(), sec);
    m.areas[area].mesh = Some(AreaMesh::new(MeshMethod::Divisions { n12: 6, n23: 6 }));
    m.joints[j[0]].restraint = [true, true, true, false, false, false];
    let held = LineSupport { dofs: [DofSupport::Free, DofSupport::Fixed, DofSupport::Free, DofSupport::Free, DofSupport::Free, DofSupport::Free], axes: EdgeAxes::Edge };
    m.set_area_edge(area, [j[0], j[1]], EdgeChange::Support(Some(held)));
    let (p, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    // Load along −n, n = (−sin, cos): towards the supported edge (u axis at v = 0).
    m.add_area_load(p, area, AreaLoadKind::Uniform { direction: LoadDirection::GlobalX, value: s * q });
    m.add_area_load(p, area, AreaLoadKind::Uniform { direction: LoadDirection::GlobalY, value: -c * q });
    let r = analyze(&m).unwrap();
    let st = static_result(&r, case);
    assert_close(st.base_reaction[0], -s * q * a * a, 1e-9, "reaction X");
    assert_close(st.base_reaction[1], c * q * a * a, 1e-9, "reaction Y");
    let geo = &r.mesh.areas[&area];
    let disp = &st.areas[&area].mesh.as_ref().unwrap().displacements;
    let mut slide = 0.0f64;
    for (p, u) in geo.positions.iter().zip(disp) {
        let v = -p[0] * s + p[1] * c;
        if v.abs() < 1e-9 {
            let normal = -u[0] * s + u[1] * c;
            assert!(normal.abs() < 1e-15, "edge node moves normal to the edge: {normal}");
            slide = slide.max((u[0] * c + u[1] * s).abs());
        }
    }
    assert!(slide > 0.0, "the edge slides along itself");
    // Every edge reaction acts along the normal.
    for (k, v) in &st.generated_reactions {
        let pos = r.mesh.generated[*k as usize];
        if (-pos[0] * s + pos[1] * c).abs() < 1e-9 {
            assert!((v[0] * c + v[1] * s).abs() < 1e-9 * q, "reaction along the edge {v:?}");
        }
    }
}

#[test]
fn modes_of_hinged_spans() {
    // With mass, the hinged two-span strip vibrates as two simply supported
    // spans: ω₁ = (π/L)²·√(D/(ρ·t)) (both spans alike), and the hinge nodes'
    // mass moves with the line (the same total vertical mass as without the hinge).
    let (l, t, rho): (f64, f64, f64) = (4.0, 0.2, 2500.0);
    let d = 3.0e10 * t.powi(3) / 12.0;
    let modal_of = |hinge: Option<LineHinge>| {
        let (mut m, _, _, _) = two_spans(hinge);
        for id in m.materials.ids().collect::<Vec<_>>() {
            m.materials[id].unit_mass = rho;
        }
        let modal = m.cases.insert(LoadCase::new("MODAL", LoadCaseKind::Modal { modes: 4, use_pdelta: false, target: None }));
        let r = analyze(&m).unwrap();
        let CaseResult::Modal(md) = &r.cases[&modal] else { panic!("modal") };
        md.clone()
    };
    let hinged = modal_of(Some(LineHingePreset::Moment.hinge()));
    let continuous = modal_of(None);
    let exact = (std::f64::consts::PI / l).powi(2) * (d / (rho * t)).sqrt();
    assert_close(hinged.modes[0].circular_frequency, exact, 5e-3, "ω₁ of a simply supported span");
    assert_close(hinged.modes[1].circular_frequency, exact, 5e-3, "ω₂ (the other span)");
    assert_close(hinged.total_mass[2], continuous.total_mass[2], 1e-12, "vertical mass with and without the hinge");
}

#[test]
fn slab_hinged_on_walls_spans_simply() {
    // A slab strip (span 6 m along X, 1 m wide) on two walls 3 m high with
    // fixed bases (line supports). With moment hinges on the slab's edges at
    // the wall tops it deflects as a simply supported span, 5qL⁴/(384·D),
    // plus the walls' shortening (q·L/2)·h/(E·t_wall); framed into the walls
    // it deflects less.
    let (q, l, h, t, tw, e): (f64, f64, f64, f64, f64, f64) = (1.0e4, 6.0, 3.0, 0.2, 0.3, 3.0e10);
    let run = |hinged: bool| -> f64 {
        let mut m = Model::new("slab on walls");
        let mat = material(&mut m, e, 0.0);
        let slab = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, t));
        let wall = m.shell_sections.insert(ShellSection::new("W", mat, ShellKind::Shell, tw));
        let (s, js) = panel(&mut m, slab, 0.0, l, 1.0, 24, 2);
        for x in [0.0, l] {
            let jw: Vec<JointId> = [[x, 0.0, -h], [x, 1.0, -h], [x, 1.0, 0.0], [x, 0.0, 0.0]].iter().map(|&p| m.joint_at(p, 1e-9).unwrap_or_else(|| m.add_joint(p))).collect();
            let w = m.add_area(jw.clone(), wall);
            m.areas[w].mesh = Some(AreaMesh::new(MeshMethod::Divisions { n12: 2, n23: 6 }));
            m.set_area_edge(w, [jw[0], jw[1]], EdgeChange::Support(Some(LineSupportPreset::Fixed.support())));
        }
        if hinged {
            m.set_area_edge(s, [js[3], js[0]], EdgeChange::Hinge(Some(LineHingePreset::Moment.hinge())));
            m.set_area_edge(s, [js[1], js[2]], EdgeChange::Hinge(Some(LineHingePreset::Moment.hinge())));
        }
        let (p, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
        m.add_area_load(p, s, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: q });
        let r = analyze(&m).unwrap();
        let st = static_result(&r, case);
        assert_close(st.base_reaction[2], q * l, 1e-9, "Σ reactions = q·L·b");
        let geo = &r.mesh.areas[&s];
        let disp = &st.areas[&s].mesh.as_ref().unwrap().displacements;
        let w: Vec<f64> = geo.positions.iter().zip(disp).filter(|(p, _)| (p[0] - l / 2.0).abs() < 1e-9).map(|(_, u)| -u[2]).collect();
        w.iter().sum::<f64>() / w.len() as f64
    };
    let d = e * t.powi(3) / 12.0;
    let simple = 5.0 * q * l.powi(4) / (384.0 * d) + q * l / 2.0 * h / (e * tw);
    let hinged = run(true);
    assert_close(hinged, simple, 2e-3, "slab hinged on walls: simply supported span");
    let framed = run(false);
    assert!(framed < 0.9 * hinged, "framed into the walls {framed} vs hinged {hinged}");
}
