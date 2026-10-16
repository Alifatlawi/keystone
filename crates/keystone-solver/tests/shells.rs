//! Shell and diaphragm verification against classical plate/shell solutions.

use keystone_core::*;
use keystone_solver::*;

mod parity;
use parity::analyze;

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    let err = (actual - expected).abs() / expected.abs().max(1e-300);
    assert!(err <= rel, "{what}: got {actual:.6e}, expected {expected:.6e} (rel err {err:.2e})");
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

/// Square a × a plate in the XY plane meshed n × n; returns joint grid [i][j].
fn square_plate(m: &mut Model, section: ShellSectionId, a: f64, n: usize) -> Vec<Vec<JointId>> {
    let grid: Vec<Vec<JointId>> = (0..=n)
        .map(|i| (0..=n).map(|j| m.add_joint([a * i as f64 / n as f64, a * j as f64 / n as f64, 0.0])).collect())
        .collect();
    for i in 0..n {
        for j in 0..n {
            m.add_area(vec![grid[i][j], grid[i + 1][j], grid[i + 1][j + 1], grid[i][j + 1]], section);
        }
    }
    grid
}

fn plate_case(clamped: bool) -> (f64, f64) {
    let (a, t, e, nu, q, n) = (2.0, 0.01, 2.0e11, 0.3, 1.0e3, 16);
    let mut m = Model::new("plate");
    let mat = material(&mut m, e, nu);
    let sec = m.shell_sections.insert(ShellSection::new("P", mat, ShellKind::Plate, t));
    let grid = square_plate(&mut m, sec, a, n);
    for i in 0..=n {
        for j in 0..=n {
            if i == 0 || j == 0 || i == n || j == n {
                let r = &mut m.joints[grid[i][j]].restraint;
                r[2] = true;
                if clamped {
                    r[3] = true;
                    r[4] = true;
                }
            }
        }
    }
    let (p, case) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
    for id in m.areas.ids().collect::<Vec<_>>() {
        m.add_area_load(p, id, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: q });
    }
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let d = e * t.powi(3) / (12.0 * (1.0 - nu * nu));
    let centre = grid[n / 2][n / 2];
    let w = -s.displacements[&centre][2] * d / (q * a.powi(4));
    // Bending moment at the centre: average M11 of the four elements meeting there.
    let mut m11 = Vec::new();
    for (aid, area) in m.areas.iter() {
        if let Some(k) = area.joints.iter().position(|&j| j == centre) {
            m11.push(s.areas[&aid].forces[k][3]);
        }
    }
    let mx = m11.iter().sum::<f64>() / m11.len() as f64 / (q * a * a);
    // Equilibrium: reactions carry the whole load.
    assert_close(s.base_reaction[2], q * a * a, 1e-9, "plate equilibrium");
    (w, mx)
}

#[test]
fn simply_supported_square_plate_matches_timoshenko() {
    // Timoshenko & Woinowsky-Krieger, Table 8 (ν = 0.3): w = 0.00406 q a⁴/D, Mx = 0.0479 q a².
    let (w, mx) = plate_case(false);
    assert_close(w, 0.00406, 0.01, "centre deflection coefficient");
    // Load acts downward, so the centre moment sags (bottom fibre in tension: M11 negative
    // with local 3 pointing up).
    assert_close(mx.abs(), 0.0479, 0.02, "centre moment coefficient");
}

#[test]
fn clamped_square_plate_matches_timoshenko() {
    // Timoshenko & Woinowsky-Krieger, Table 35: w = 0.00126 q a⁴/D.
    let (w, _) = plate_case(true);
    assert_close(w, 0.00126, 0.02, "clamped centre deflection coefficient");
}

#[test]
fn membrane_cantilever_matches_beam_theory() {
    // A deep cantilever modelled as a membrane wall in the XZ plane.
    let (l, h, t, e, nu, p) = (10.0, 1.0, 0.1, 2.0e10, 0.25, 1.0e4);
    let (nx, nz) = (20, 2);
    let mut m = Model::new("wall");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let mat = material(&mut m, e, nu);
    let sec = m.shell_sections.insert(ShellSection::new("W", mat, ShellKind::Membrane, t));
    let grid: Vec<Vec<JointId>> = (0..=nx)
        .map(|i| (0..=nz).map(|k| m.add_joint([l * i as f64 / nx as f64, 0.0, h * k as f64 / nz as f64])).collect())
        .collect();
    for i in 0..nx {
        for k in 0..nz {
            m.add_area(vec![grid[i][k], grid[i + 1][k], grid[i + 1][k + 1], grid[i][k + 1]], sec);
        }
    }
    for k in 0..=nz {
        m.joints[grid[0][k]].restraint = [true, false, true, false, false, false];
    }
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    // Parabolic-free simple split of the tip shear: ends get a quarter each.
    let share = [0.25, 0.5, 0.25];
    for k in 0..=nz {
        m.add_joint_load(pat, grid[nx][k], [0.0, 0.0, -p * share[k], 0.0, 0.0, 0.0]);
    }
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let i = t * h.powi(3) / 12.0;
    let g = e / (2.0 * (1.0 + nu));
    let expected = p * l.powi(3) / (3.0 * e * i) + p * l / (5.0 / 6.0 * g * t * h);
    let tip = -s.displacements[&grid[nx][1]][2];
    assert_close(tip, expected, 0.03, "membrane cantilever tip deflection");
}

#[test]
fn scordelis_lo_roof() {
    // Classic shell benchmark: R = 25, L = 50, 40° half-angle, t = 0.25, E = 4.32e8,
    // ν = 0, self-weight 90 per unit area; ends supported by rigid diaphragms.
    // Reference vertical displacement at the middle of the free edge: 0.3024.
    let (r, l, t, n) = (25.0, 50.0, 0.25, 20);
    let half = 40f64.to_radians();
    let mut m = Model::new("Scordelis-Lo");
    let mat = material(&mut m, 4.32e8, 0.0);
    let sec = m.shell_sections.insert(ShellSection::new("ROOF", mat, ShellKind::Shell, t));
    let grid: Vec<Vec<JointId>> = (0..=n)
        .map(|i| {
            (0..=n)
                .map(|j| {
                    let phi = -half + 2.0 * half * j as f64 / n as f64;
                    m.add_joint([l * i as f64 / n as f64, r * phi.sin(), r * phi.cos()])
                })
                .collect()
        })
        .collect();
    for i in 0..n {
        for j in 0..n {
            m.add_area(vec![grid[i][j], grid[i + 1][j], grid[i + 1][j + 1], grid[i][j + 1]], sec);
        }
    }
    for j in 0..=n {
        for i in [0, n] {
            let rr = &mut m.joints[grid[i][j]].restraint;
            rr[1] = true;
            rr[2] = true;
        }
    }
    m.joints[grid[0][n / 2]].restraint[0] = true;
    let (pat, case) = m.add_pattern_with_case("G", PatternType::Dead, 0.0);
    for id in m.areas.ids().collect::<Vec<_>>() {
        m.add_area_load(pat, id, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 90.0 });
    }
    let res = analyze(&m).unwrap();
    let s = static_result(&res, case);
    let w = -s.displacements[&grid[n / 2][0]][2];
    assert_close(w, 0.3024, 0.04, "Scordelis-Lo free-edge midpoint deflection");
    // Total load = 90 × area of the flat facets (slightly less than the curved surface).
    let facets: f64 = m.areas.ids().map(|a| polygon_area(&m.area_points(a))).sum();
    assert_close(s.base_reaction[2], 90.0 * facets, 1e-9, "roof equilibrium");
}

#[test]
fn self_weight_temperature_and_triangles() {
    // A slab of triangles and quads under self-weight: reactions equal the weight.
    let mut m = Model::new("mixed");
    let mat = m.materials.insert(Material::concrete("C", 30e6));
    let sec = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, 0.2));
    let p: Vec<JointId> = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 3.0, 0.0], [0.0, 3.0, 0.0], [6.0, 1.5, 0.0]]
        .iter()
        .map(|&q| m.add_joint(q))
        .collect();
    m.add_area(vec![p[0], p[1], p[2], p[3]], sec);
    m.add_area(vec![p[1], p[4], p[2]], sec);
    for &j in &[p[0], p[3], p[4]] {
        m.joints[j].restraint = restraint::PINNED;
    }
    m.joints[p[0]].restraint = restraint::FIXED;
    let (_, case) = m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let weight = m.materials[mat].unit_weight * 0.2 * (12.0 + 0.5 * 3.0 * 2.0);
    assert_close(s.base_reaction[2], weight, 1e-9, "self-weight equilibrium");

    // Restrained thermal expansion of a membrane strip: F11 = -E t α ΔT / (1 - ν) (biaxial).
    let mut m = Model::new("thermal");
    let mat = material(&mut m, 2.0e11, 0.3);
    let sec = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Membrane, 0.01));
    let grid = square_plate(&mut m, sec, 1.0, 2);
    for row in &grid {
        for &j in row {
            m.joints[j].restraint = [true, true, true, false, false, false];
        }
    }
    let (pat, case) = m.add_pattern_with_case("T", PatternType::Temperature, 0.0);
    for id in m.areas.ids().collect::<Vec<_>>() {
        m.add_area_load(pat, id, AreaLoadKind::Temperature { delta: 20.0 });
    }
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let expected = -2.0e11 * 0.01 * 1.0e-5 * 20.0 / (1.0 - 0.3);
    for a in s.areas.values() {
        for f in &a.forces {
            assert_close(f[0], expected, 1e-9, "thermal F11");
            assert_close(f[1], expected, 1e-9, "thermal F22");
        }
    }
}

#[test]
fn rigid_diaphragm_ties_columns() {
    // Four cantilever columns (tops free to rotate about X/Y) tied by a floor diaphragm.
    let (h, s, ei, mass) = (3.0, 6.0, 4.0e7, 2.0e4);
    let mut m = Model::new("diaphragm");
    let mat = material(&mut m, 2.0e11, 0.3);
    let i = ei / 2.0e11;
    let sec = m.sections.insert(FrameSection::new(
        "C",
        mat,
        SectionShape::General(SectionProperties { area: 1.0, torsion: 1.0e-6, i33: i, i22: i, ..Default::default() }),
    ));
    let d = m.diaphragms.insert(Diaphragm { name: "D1".into() });
    let mut tops = Vec::new();
    for (x, y) in [(0.0, 0.0), (s, 0.0), (s, s), (0.0, s)] {
        let b = m.add_joint([x, y, 0.0]);
        let t = m.add_joint([x, y, h]);
        m.joints[b].restraint = restraint::FIXED;
        m.joints[t].diaphragm = Some(d);
        m.joints[t].mass = [mass, mass, mass, 0.0, 0.0, 0.0];
        m.add_frame(b, t, sec);
        tops.push(t);
    }
    let (pat, case) = m.add_pattern_with_case("H", PatternType::Wind, 0.0);
    let force = 1.0e4;
    m.add_joint_load(pat, tops[0], [force, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let modal = m.cases.insert(LoadCase::new("MODAL", LoadCaseKind::Modal { modes: 6, use_pdelta: false, target: None }));
    let r = analyze(&m).unwrap();
    let st = static_result(&r, case);
    let k = 3.0 * ei / h.powi(3);
    // The load is off-centre (at y = 0), so the floor also twists; the average
    // UX of the four corners is the pure translation H / 4k.
    let mean_ux: f64 = tops.iter().map(|t| st.displacements[t][0]).sum::<f64>() / 4.0;
    assert_close(mean_ux, force / (4.0 * k), 1e-9, "diaphragm translation");
    let rz: Vec<f64> = tops.iter().map(|t| st.displacements[t][5]).collect();
    assert!(rz.iter().all(|v| (v - rz[0]).abs() < 1e-12 * rz[0].abs().max(1e-30)), "equal floor rotation");
    // Rigid-body kinematics: UY difference across the floor equals s · θ.
    assert_close(st.displacements[&tops[1]][1] - st.displacements[&tops[0]][1], s * rz[0], 1e-9, "rigid floor");
    assert_close(-st.base_reaction[0], force, 1e-9, "base shear");

    // Translational modes: ω² = 4k / 4m.
    let modes = &r.modal(modal).unwrap().modes;
    let w = (k / mass).sqrt();
    assert_close(modes[0].circular_frequency, w, 1e-6, "first translational mode");
    assert_close(modes[1].circular_frequency, w, 1e-6, "second translational mode");
    // Mass participation of the floor modes reaches 100% in X and Y.
    let last = modes.last().unwrap();
    assert!(last.cumulative_ratio[0] > 0.999 && last.cumulative_ratio[1] > 0.999);
}

#[test]
fn divided_slab_on_edge_beams_stays_connected() {
    // One slab area on four edge beams, divided 6 × 6: the beams stay whole and
    // the analysis connects them to the slab's edge joints, so the slab load
    // reaches the columns through them.
    let mut m = Model::new("slab");
    let mat = m.materials.insert(Material::concrete("C", 30e6));
    let beam = m.sections.insert(FrameSection::new("B", mat, SectionShape::Rectangle { depth: 0.6, width: 0.3 }));
    let col = m.sections.insert(FrameSection::new("COL", mat, SectionShape::Rectangle { depth: 0.4, width: 0.4 }));
    let slab = m.shell_sections.insert(ShellSection::new("SLAB", mat, ShellKind::Shell, 0.2));
    let corners = [[0.0, 0.0, 3.0], [6.0, 0.0, 3.0], [6.0, 5.0, 3.0], [0.0, 5.0, 3.0]];
    let top: Vec<JointId> = corners.iter().map(|&p| m.add_joint(p)).collect();
    for k in 0..4 {
        m.add_frame(top[k], top[(k + 1) % 4], beam);
        let b = m.add_joint([corners[k][0], corners[k][1], 0.0]);
        m.joints[b].restraint = restraint::FIXED;
        m.add_frame(b, top[k], col);
    }
    let a = m.add_area(top.clone(), slab);
    let (pat, case) = m.add_pattern_with_case("LIVE", PatternType::Live, 0.0);
    m.add_area_load(pat, a, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 5.0e3 });
    edit::mesh::divide_area(&mut m, a, 6, 6);
    assert_eq!(m.areas.len(), 36);
    assert_eq!(m.frames.len(), 4 + 4);
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    assert_close(s.base_reaction[2], 5.0e3 * 30.0, 1e-9, "slab load reaches the supports");
    assert_eq!(r.stats.frame_elements, 4 * 6 + 4);
}

/// A 6 m × 5 m shell slab (4 × 4 elements) on four corner columns, loaded
/// in torsion about Z: by a couple of horizontal forces at two edge joints
/// and by a joint moment Mz at a slab joint (the drilling DOF), each with
/// and without a floor diaphragm. The drilling stiffness must leave every
/// element in equilibrium: the base reactions balance the applied torque to
/// round-off (with the former uncoupled drilling penalty part of the torque
/// went to ground through the drilling springs: 0.3 % of the couple with a
/// diaphragm, all of a moment on a slab joint without one).
#[test]
fn shell_slab_in_torsion_is_in_equilibrium() {
    let (nx, ny, a, b, h) = (4, 4, 6.0, 5.0, 3.0);
    for diaphragm in [false, true] {
        for by_moment in [false, true] {
            let mut m = Model::new("torsion");
            let mat = m.materials.insert(Material::concrete("C", 30e6));
            let col = m.sections.insert(FrameSection::new("COL", mat, SectionShape::Rectangle { depth: 0.4, width: 0.4 }));
            let slab = m.shell_sections.insert(ShellSection::new("SLAB", mat, ShellKind::Shell, 0.2));
            let d = m.diaphragms.insert(Diaphragm { name: "D1".into() });
            let grid: Vec<Vec<JointId>> = (0..=nx)
                .map(|i| (0..=ny).map(|j| m.add_joint([a * i as f64 / nx as f64, b * j as f64 / ny as f64, h])).collect())
                .collect();
            for i in 0..nx {
                for j in 0..ny {
                    m.add_area(vec![grid[i][j], grid[i + 1][j], grid[i + 1][j + 1], grid[i][j + 1]], slab);
                }
            }
            if diaphragm {
                for row in &grid {
                    for &j in row {
                        m.joints[j].diaphragm = Some(d);
                    }
                }
            }
            for (i, j) in [(0, 0), (nx, 0), (nx, ny), (0, ny)] {
                let base = m.add_joint([a * i as f64 / nx as f64, b * j as f64 / ny as f64, 0.0]);
                m.joints[base].restraint = restraint::FIXED;
                m.add_frame(base, grid[i][j], col);
            }
            let (pat, case) = m.add_pattern_with_case("T", PatternType::Other, 0.0);
            let torque = 100e3;
            if by_moment {
                m.add_joint_load(pat, grid[1][2], [0.0, 0.0, 0.0, 0.0, 0.0, torque]);
            } else {
                // ±F in Y at the two ends of the middle line: a couple F·a about Z.
                let f = torque / a;
                m.add_joint_load(pat, grid[0][ny / 2], [0.0, -f, 0.0, 0.0, 0.0, 0.0]);
                m.add_joint_load(pat, grid[nx][ny / 2], [0.0, f, 0.0, 0.0, 0.0, 0.0]);
            }
            let r = analyze(&m).unwrap();
            let s = static_result(&r, case);
            let what = format!("diaphragm {diaphragm}, by moment {by_moment}: base Mz");
            assert!(s.base_reaction[..3].iter().all(|f| f.abs() < 1e-9 * torque), "{what}: forces {:?}", s.base_reaction);
            assert_close(-s.base_reaction[5], torque, 1e-9, &what);
        }
    }
}

/// A beam framing into the edge of a shell wall in the wall's plane, with a
/// moment at its free end: the moment reaches the wall through the coupled
/// drilling stiffness and the wall's base carries it (with the uncoupled
/// drilling penalty all of it went to ground at the wall joint and the base
/// moment was zero). The connection is flexible (a drilling stiffness is a
/// numerical device, not a moment connection): the beam's end turns far more
/// than the wall.
#[test]
fn moment_about_a_shell_normal_reaches_the_supports() {
    let (lw, hw, n) = (4.0, 3.0, 4);
    let mut m = Model::new("beam into wall");
    let conc = material(&mut m, 3.0e10, 0.2);
    let steel = material(&mut m, 2.0e11, 0.3);
    let wall = m.shell_sections.insert(ShellSection::new("W", conc, ShellKind::Shell, 0.2));
    let beam = m.sections.insert(FrameSection::new("B", steel, SectionShape::Rectangle { depth: 0.4, width: 0.2 }));
    let grid: Vec<Vec<JointId>> = (0..=n)
        .map(|i| (0..=n).map(|k| m.add_joint([lw * i as f64 / n as f64, 0.0, hw * k as f64 / n as f64])).collect())
        .collect();
    for i in 0..n {
        for k in 0..n {
            m.add_area(vec![grid[i][k], grid[i + 1][k], grid[i + 1][k + 1], grid[i][k + 1]], wall);
        }
    }
    for row in &grid {
        m.joints[row[0]].restraint = restraint::FIXED;
    }
    let tip = m.add_joint([lw + 3.0, 0.0, hw / 2.0]);
    m.add_frame(grid[n][n / 2], tip, beam);
    let (pat, case) = m.add_pattern_with_case("M", PatternType::Other, 0.0);
    let moment = 10e3;
    m.add_joint_load(pat, tip, [0.0, 0.0, 0.0, 0.0, moment, 0.0]);
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    assert_close(-s.base_reaction[4], moment, 1e-9, "base My");
    assert!(s.base_reaction[..3].iter().all(|f| f.abs() < 1e-9 * moment), "{:?}", s.base_reaction);
}
