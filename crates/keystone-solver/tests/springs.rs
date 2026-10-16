//! Line springs (beams on elastic foundation) and area springs (plates on
//! elastic foundation) against closed-form solutions.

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

// ---- beams on elastic foundation ------------------------------------------------

const E: f64 = 3.0e10;
const I: f64 = 0.0072;
/// Foundation modulus per unit length of beam, N/m².
const K: f64 = 2.0e7;

fn beta() -> f64 {
    (K / (4.0 * E * I)).powf(0.25)
}

/// A free–free beam along X of length `l` on a vertical Winkler foundation
/// (local 2 = +Z), made of `pieces` frame objects; plane XZ, UX held at the
/// first joint. Returns the model, the joints and the load case.
fn foundation_beam(l: f64, pieces: usize, spring: LineSpring) -> (Model, Vec<JointId>, PatternId, CaseId) {
    let mut m = Model::new("beam on elastic foundation");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let mat = material(&mut m, E, 0.2);
    let props = SectionProperties { area: 0.24, torsion: 1.0e-3, i33: I, i22: 0.0032, ..Default::default() };
    let sec = m.sections.insert(FrameSection::new("B", mat, SectionShape::General(props)));
    let joints: Vec<JointId> = (0..=pieces).map(|k| m.add_joint([l * k as f64 / pieces as f64, 0.0, 0.0])).collect();
    m.joints[joints[0]].restraint[0] = true;
    for w in joints.windows(2) {
        let f = m.add_frame(w[0], w[1], sec);
        m.frames[f].line_spring = Some(spring);
    }
    let (p, c) = m.add_pattern_with_case("P", PatternType::Live, 0.0);
    (m, joints, p, c)
}

fn vertical() -> LineSpring {
    LineSpring { stiffness: [0.0, K, 0.0], global: false }
}

/// Hetényi (1946): free–free beam of length l, load P at the middle:
/// w = Pβ/2k·(cosh βl + cos βl + 2)/(sinh βl + sin βl),
/// M = P/4β·(cosh βl − cos βl)/(sinh βl + sin βl).
fn hetenyi_centre(p: f64, l: f64) -> (f64, f64) {
    let (b, x) = (beta(), beta() * l);
    let d = x.sinh() + x.sin();
    (p * b / (2.0 * K) * (x.cosh() + x.cos() + 2.0) / d, p / (4.0 * b) * (x.cosh() - x.cos()) / d)
}

/// Hetényi: free–free beam, load P at one end:
/// w = 2Pβ/k·(sinh βl·cosh βl − sin βl·cos βl)/(sinh² βl − sin² βl).
fn hetenyi_end(p: f64, l: f64) -> f64 {
    let (b, x) = (beta(), beta() * l);
    2.0 * p * b / K * (x.sinh() * x.cosh() - x.sin() * x.cos()) / (x.sinh().powi(2) - x.sin().powi(2))
}

#[test]
fn beam_on_elastic_foundation_centre_load_matches_hetenyi() {
    let (p, l) = (1.0e5, 8.0);
    let (w, mc) = hetenyi_centre(p, l);
    eprintln!("beta·l = {:.3}", beta() * l);
    // Two frame objects meeting at the load (a joint load), and one object
    // with a point load at mid-span.
    for objects in [2, 1] {
        let (mut m, joints, pat, case) = foundation_beam(l, objects, vertical());
        if objects == 2 {
            m.add_joint_load(pat, joints[1], [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
        } else {
            let f = m.frames.ids().next().unwrap();
            m.add_frame_load(pat, f, FrameLoadKind::Point { direction: LoadDirection::Gravity, at: 0.5, value: p });
        }
        let r = analyze(&m).unwrap();
        let s = static_result(&r, case);
        let f = m.frames.ids().next().unwrap();
        let fr = &s.frames[&f];
        // Deflection and moment under the load.
        let (wc, m3) = if objects == 2 {
            (-s.displacements[&joints[1]][2], fr.forces.last().unwrap()[5])
        } else {
            let k = fr.stations.iter().position(|&x| (x - l / 2.0).abs() < 1e-9).unwrap();
            (-fr.deflections[k][2], fr.forces[k][5])
        };
        assert_close(wc, w, 2e-4, &format!("{objects} object(s): deflection under the load"));
        assert_close(m3, mc, 2e-4, &format!("{objects} object(s): moment under the load"));
        // The foundation carries the whole load: base reaction = P.
        assert_close(s.base_reaction[2], p, 1e-9, "base reaction Fz");
        // Free ends: no moment, no shear.
        let ends = [fr.forces[0], s.frames[&m.frames.ids().last().unwrap()].forces.last().copied().unwrap()];
        for e in ends {
            assert!(e[5].abs() < 1e-6 * mc && e[1].abs() < 1e-6 * p, "free end forces {e:?}");
        }
    }
}

#[test]
fn beam_on_elastic_foundation_end_load_matches_hetenyi() {
    let (p, l) = (5.0e4, 8.0);
    let (mut m, joints, pat, case) = foundation_beam(l, 1, vertical());
    m.add_joint_load(pat, joints[1], [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    assert_close(-s.displacements[&joints[1]][2], hetenyi_end(p, l), 2e-4, "end deflection");
    assert_close(s.base_reaction[2], p, 1e-9, "base reaction Fz");
    // Moment equilibrium about the origin: the load at x = l against the
    // foundation's reactions.
    assert_close(s.base_reaction[4], -p * l, 1e-9, "base reaction My");
}

#[test]
fn global_line_springs_equal_local_ones_on_a_horizontal_beam() {
    let (p, l) = (1.0e5, 8.0);
    let mut out = Vec::new();
    // Local 2 is +Z on a horizontal beam along X: kZ (global) = k2 (local).
    for spring in [vertical(), LineSpring { stiffness: [0.0, 0.0, K], global: true }] {
        let (mut m, joints, pat, case) = foundation_beam(l, 2, spring);
        m.add_joint_load(pat, joints[1], [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
        let r = analyze(&m).unwrap();
        out.push(static_result(&r, case).displacements[&joints[1]][2]);
    }
    assert!((out[0] - out[1]).abs() < 1e-12 * out[0].abs(), "{out:?}");
}

#[test]
fn rigid_beam_on_springs_settles_uniformly() {
    // A very stiff beam under a uniform load q on a foundation k settles q/k
    // everywhere and carries no moment worth speaking of.
    let (q, l) = (2.0e4, 6.0);
    let (mut m, joints, pat, case) = foundation_beam(l, 3, vertical());
    let sec = m.sections.ids().next().unwrap();
    if let SectionShape::General(p) = &mut m.sections[sec].shape {
        p.i33 *= 1.0e6;
    }
    for f in m.frames.ids().collect::<Vec<_>>() {
        m.add_frame_load(pat, f, FrameLoadKind::uniform(LoadDirection::Gravity, q));
    }
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    for j in &joints {
        assert_close(-s.displacements[j][2], q / K, 1e-6, "settlement");
    }
    assert_close(s.base_reaction[2], q * l, 1e-9, "base reaction");
}

#[test]
fn released_free_ends_and_rigid_offsets_on_a_foundation() {
    // Moment releases at the free ends of a beam on an elastic foundation
    // change nothing (there is no moment there); the released DOFs are
    // recovered from the element's own equilibrium.
    let (p, l) = (1.0e5, 8.0);
    let run = |release: bool, offsets: bool| {
        let (mut m, joints, pat, case) = foundation_beam(l, 2, vertical());
        let ids: Vec<FrameId> = m.frames.ids().collect();
        if release {
            m.frames[ids[0]].releases.i[5] = true;
            m.frames[ids[1]].releases.j[5] = true;
        }
        if offsets {
            m.frames[ids[0]].offsets.i = 0.3;
            m.frames[ids[1]].offsets.j = 0.3;
        }
        m.add_joint_load(pat, joints[1], [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
        let r = analyze(&m).unwrap();
        let s = static_result(&r, case).clone();
        (s, ids)
    };
    let (plain, ids) = run(false, false);
    let (released, _) = run(true, false);
    for f in &ids {
        let (a, b) = (&plain.frames[f], &released.frames[f]);
        for (x, y) in a.forces.iter().zip(&b.forces) {
            assert!((x[5] - y[5]).abs() < 1e-6 * 7.0e4 && (x[1] - y[1]).abs() < 1e-6 * p, "{x:?} vs {y:?}");
        }
        for (x, y) in a.deflections.iter().zip(&b.deflections) {
            assert!((x[2] - y[2]).abs() < 1e-9, "{x:?} vs {y:?}");
        }
    }
    // Rigid end zones carry no foundation: the beam settles more, and the
    // foundation still carries the whole load.
    let (offset, _) = run(false, true);
    assert_close(offset.base_reaction[2], p, 1e-9, "base reaction with rigid end zones");
    let mid = |s: &StaticResult| s.frames[&ids[0]].deflections.last().unwrap()[2];
    assert!(mid(&offset) < mid(&plain), "{} vs {}", mid(&offset), mid(&plain));
}

// ---- plates on elastic foundation -------------------------------------------------

/// Square plate a × a in the XY plane from one meshed area, on a normal
/// area spring `ks` (N/m³).
fn raft(a: f64, t: f64, ks: f64, divisions: u32) -> (Model, AreaId, PatternId, CaseId) {
    let mut m = Model::new("raft");
    let mat = material(&mut m, 3.0e10, 0.2);
    let sec = m.shell_sections.insert(ShellSection::new("R", mat, ShellKind::Shell, t));
    let joints: Vec<JointId> = [[0.0, 0.0], [a, 0.0], [a, a], [0.0, a]].iter().map(|p| m.add_joint([p[0], p[1], 0.0])).collect();
    let area = m.add_area(joints, sec);
    m.areas[area].mesh = Some(AreaMesh::new(MeshMethod::Divisions { n12: divisions, n23: divisions }));
    m.areas[area].springs = Some(AreaSpring { normal: ks, in_plane: ks });
    let (p, c) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    (m, area, p, c)
}

#[test]
fn uniform_pressure_on_a_raft_settles_q_over_k() {
    let (q, ks) = (5.0e4, 2.0e7);
    let (mut m, area, pat, case) = raft(6.0, 0.4, ks, 6);
    m.add_area_load(pat, area, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: q });
    // (Not through the parity check: every moment is round-off of zero here.)
    let r = keystone_solver::analyze(&m).unwrap();
    let s = static_result(&r, case);
    let mesh = s.areas[&area].mesh.as_ref().unwrap();
    for d in &mesh.displacements {
        assert!((-d[2] - q / ks).abs() < 1e-9 * q / ks, "settlement {} vs {}", -d[2], q / ks);
        assert!(d[3].abs() < 1e-12 && d[4].abs() < 1e-12, "rotation {d:?}");
    }
    // No bending in a uniformly supported, uniformly loaded raft.
    let fmax = mesh.forces.iter().map(|f| f[3].abs().max(f[4].abs())).fold(0.0, f64::max);
    assert!(fmax < 1e-6 * q, "moments {fmax}");
    assert_close(s.base_reaction[2], q * 36.0, 1e-9, "base reaction");
    // Corner and generated joints report their spring reactions.
    let total: f64 = s.reactions.values().chain(s.generated_reactions.values()).map(|r| r[2]).sum();
    assert_close(total, q * 36.0, 1e-9, "sum of joint reactions");
}

#[test]
fn in_plane_area_springs_resist_sliding() {
    // A uniform shear q along X on a raft on in-plane springs moves it by q/k.
    let (q, ks, a) = (1.0e3, 1.0e7, 4.0);
    let (mut m, area, pat, case) = raft(a, 0.3, ks, 4);
    m.add_area_load(pat, area, AreaLoadKind::Uniform { direction: LoadDirection::GlobalX, value: q });
    // (Not through the parity check: the membrane forces are round-off of zero.)
    let r = keystone_solver::analyze(&m).unwrap();
    let s = static_result(&r, case);
    for d in &s.areas[&area].mesh.as_ref().unwrap().displacements {
        assert!((d[0] - q / ks).abs() < 1e-9 * q / ks && d[2].abs() < 1e-12, "{d:?}");
    }
    assert_close(s.base_reaction[0], -q * a * a, 1e-9, "base reaction Fx");
}

/// Navier-type series for a simply supported plate on a Winkler foundation
/// under uniform load: w(x, y) = Σ 16q/(π² m n) sin(mπx/a) sin(nπy/a) /
/// (D π⁴ (m² + n²)²/a⁴ + k), odd m, n.
fn winkler_plate_centre(q: f64, a: f64, d: f64, k: f64) -> f64 {
    let pi = std::f64::consts::PI;
    let mut w = 0.0;
    for m in (1..200).step_by(2) {
        for n in (1..200).step_by(2) {
            let (mf, nf) = (m as f64, n as f64);
            let sm = (mf * pi / 2.0).sin();
            let sn = (nf * pi / 2.0).sin();
            w += 16.0 * q / (pi * pi * mf * nf) * sm * sn / (d * pi.powi(4) * (mf * mf + nf * nf).powi(2) / a.powi(4) + k);
        }
    }
    w
}

#[test]
fn simply_supported_plate_on_elastic_foundation_converges_to_navier() {
    // A thin plate (a/t = 100), so the Mindlin elements approach Kirchhoff's
    // solution; the foundation takes about half and 90 % of the load.
    for ks in [2.5e5, 2.5e6] {
        let (q, a, t, e, nu): (f64, f64, f64, f64, f64) = (1.0e4, 4.0, 0.04, 3.0e10, 0.2);
    let d = e * t.powi(3) / (12.0 * (1.0 - nu * nu));
    let exact = winkler_plate_centre(q, a, d, ks);
    let mut errors = Vec::new();
    for n in [4u32, 8, 16] {
        let (mut m, area, pat, case) = raft(a, t, ks, n);
        for id in m.shell_sections.ids().collect::<Vec<_>>() {
            m.shell_sections[id].kind = ShellKind::Plate;
        }
        m.areas[area].mesh.as_mut().unwrap().restrain_edges = true;
        for j in m.joints.ids().collect::<Vec<_>>() {
            m.joints[j].restraint = [false, false, true, false, false, false];
        }
        m.add_area_load(pat, area, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: q });
        let r = analyze(&m).unwrap();
        let s = static_result(&r, case);
        let mesh_geo = &r.mesh.areas[&area];
        let centre = mesh_geo
            .positions
            .iter()
            .position(|p| (p[0] - a / 2.0).abs() < 1e-9 && (p[1] - a / 2.0).abs() < 1e-9)
            .expect("a node at the centre");
        let w = -s.areas[&area].mesh.as_ref().unwrap().displacements[centre][2];
        let err = (w - exact).abs() / exact;
        eprintln!("{n} × {n}: w = {w:.6e}, Navier {exact:.6e}, error {err:.2e}");
        errors.push(err);
    }
        assert!(errors[2] < errors[1] && errors[1] < errors[0] && errors[2] < 2.5e-3, "{errors:?}");
    }
}
