//! Section cuts and centres of rigidity against equilibrium and hand
//! calculations.

use keystone_core::*;
use keystone_solver::post::section_cuts::{self, CutForces};
use keystone_solver::*;

const E: f64 = 200.0e9;

fn setup() -> (Model, SectionId) {
    let mut m = Model::new("cuts");
    let mat = m.materials.insert(Material {
        name: "M".into(),
        kind: MaterialKind::Other,
        e: E,
        nu: 0.3,
        alpha: 0.0,
        unit_weight: 0.0,
        unit_mass: 0.0,
        fy: 0.0,
        fu: 0.0,
        fc: 0.0,
        grade: None,
    });
    let p = SectionProperties { area: 0.01, torsion: 1e-5, i33: 2e-4, i22: 1e-4, ..Default::default() };
    let sec = m.sections.insert(FrameSection::new("S", mat, SectionShape::General(p)));
    (m, sec)
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol, "{what}: {a} vs {b}");
}

fn forces(m: &Model, r: &AnalysisResults, cut: &SectionCut, case: CaseId) -> CutForces {
    let g = section_cuts::prepare(m, &analysis_mesh(m).unwrap(), cut).unwrap();
    section_cuts::cut_forces(m, r, &g, ResultSource::Case(case)).unwrap()
}

/// A plane portal (fixed bases, 6 m span, 4 m high) with a lateral load at the
/// top of the left column and a uniform load on the beam.
#[test]
fn portal_frame_cut_against_hand_results() {
    let (mut m, s) = setup();
    let j: Vec<JointId> = [[0.0, 0.0, 0.0], [0.0, 0.0, 4.0], [6.0, 0.0, 4.0], [6.0, 0.0, 0.0]].iter().map(|&p| m.add_joint(p)).collect();
    m.joints[j[0]].restraint = restraint::FIXED;
    m.joints[j[3]].restraint = restraint::FIXED;
    let c1 = m.add_frame(j[0], j[1], s);
    let beam = m.add_frame(j[1], j[2], s);
    m.add_frame(j[3], j[2], s);
    let (p, case) = m.add_pattern_with_case("L", PatternType::Other, 0.0);
    let (h, w) = (10e3, 5e3);
    m.add_joint_load(p, j[1], [h, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.add_frame_load(p, beam, FrameLoadKind::uniform(LoadDirection::Gravity, w));
    let r = analyze(&m).unwrap();
    // Through both columns at mid-height, summing the part above: the loads
    // above, H and w·L, with My = H·2 m about the centroid (3, 0, 2) of the
    // cut points (the beam load's resultant passes through it).
    let mid = SectionCut::horizontal("mid", 2.0);
    let f = forces(&m, &r, &mid, case);
    assert_eq!(f.max, f.min);
    let tol = 1e-6 * h;
    close(f.max[0], h, tol, "Fx");
    close(f.max[1], 0.0, tol, "Fy");
    close(f.max[2], -w * 6.0, tol, "Fz");
    close(f.max[3], 0.0, tol, "Mx");
    close(f.max[4], h * 2.0, tol, "My");
    close(f.max[5], 0.0, tol, "Mz");
    // Summing the part below instead gives the opposite.
    let mut below = mid.clone();
    if let CutDefinition::Plane { negative, .. } = &mut below.definition {
        *negative = true;
    }
    let b = forces(&m, &r, &below, case);
    for k in 0..6 {
        close(b.max[k], -f.max[k], tol, "below");
    }
    // At the base the cut carries what the supports take: minus the reactions,
    // about the origin.
    let mut base = SectionCut::horizontal("base", 0.0);
    base.origin = CutOrigin::Point([0.0; 3]);
    let fb = forces(&m, &r, &base, case);
    let CaseResult::Static(st) = &r.cases[&case] else { panic!() };
    for k in 0..6 {
        close(fb.max[k], -st.base_reaction[k], tol, "base");
    }
    // A cut limited to the left column gives that column's section forces at
    // mid-height (local 1 = +Z, 2 = +X, 3 = +Y): V2 → Fx, P → Fz, M3 → My.
    let mut left = SectionCut::vertical_through("x", [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]);
    left.definition = CutDefinition::Plane { point: [0.0, 0.0, 2.0], normal: [0.0, 0.0, 1.0], negative: false, limit: Some([[-1.0, 0.0, 2.0], [1.0, 0.0, 2.0]]) };
    left.origin = CutOrigin::Point([0.0, 0.0, 2.0]);
    let fl = forces(&m, &r, &left, case);
    let col = &st.frames[&c1];
    let k = col.stations.iter().position(|&x| (x - 2.0).abs() < 1e-9).expect("station at mid-height");
    let s = col.forces[k];
    close(fl.max[0], s[1], tol, "column V2");
    close(fl.max[2], s[0], tol, "column P");
    close(fl.max[4], s[5], tol, "column M3");
    // Rotated axes: 90° about Z turns Fx into −F2.
    let mut turned = mid.clone();
    turned.axes = CutAxes::AngleZ(90.0);
    let ft = forces(&m, &r, &turned, case);
    close(ft.max[1], -h, tol, "rotated F2");
}

/// Crossing a member between stations: forces interpolated, moments carried
/// on by the shear, exact for a uniform load.
#[test]
fn cut_between_stations_of_a_loaded_beam() {
    let (mut m, s) = setup();
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([5.0, 0.0, 0.0]);
    m.joints[a].restraint = restraint::FIXED;
    let f = m.add_frame(a, b, s);
    let (p, case) = m.add_pattern_with_case("W", PatternType::Other, 0.0);
    let w = 2e3;
    m.add_frame_load(p, f, FrameLoadKind::uniform(LoadDirection::Gravity, w));
    let r = analyze(&m).unwrap();
    // Cantilever, cut at x = 1.234 m (not a station), summing the free end:
    // V = w·(L − x) downward, moment of the load about the cut point.
    let x = 1.234;
    let mut cut = SectionCut::horizontal("c", 0.0);
    cut.definition = CutDefinition::Plane { point: [x, 0.0, 0.0], normal: [1.0, 0.0, 0.0], negative: false, limit: None };
    let g = section_cuts::prepare(&m, &analysis_mesh(&m).unwrap(), &cut).unwrap();
    assert_eq!(g.origin, [x, 0.0, 0.0]);
    let fr = forces(&m, &r, &cut, case);
    let rest = 5.0 - x;
    close(fr.max[2], -w * rest, 1e-6 * w, "shear");
    // Load resultant at (x + rest/2): r × F = (rest/2, 0, 0) × (0, 0, −w·rest) = (0, w·rest²/2, 0).
    close(fr.max[4], w * rest * rest / 2.0, 1e-6 * w, "moment");
}

/// A building with lateral joint loads at every floor: cuts through all
/// columns of a storey carry the loads above; cuts by group equal cuts by plane.
#[test]
fn building_storey_cuts_equal_the_loads_above() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../verification/building.ksm")).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut m: Model = serde_json::from_value(doc["model"].clone()).unwrap();
    let (p, case) = m.add_pattern_with_case("LAT", PatternType::Wind, 0.0);
    let levels = m.grid.z.clone();
    let ids: Vec<JointId> = m.joints.ids().collect();
    for &id in &ids {
        let z = m.joints[id].position[2];
        if let Some(k) = levels.iter().position(|&l| (l - z).abs() < 1e-9).filter(|&k| k > 0) {
            m.add_joint_load(p, id, [1e3 * k as f64, 0.5e3, 0.0, 0.0, 0.0, 0.0]);
        }
    }
    let r = analyze(&m).unwrap();
    for k in 1..levels.len() {
        let above: Vec<JointId> = ids.iter().copied().filter(|&id| m.joints[id].position[2] > levels[k - 1] + 1e-9).collect();
        let fx: f64 = above.iter().map(|&id| 1e3 * levels.iter().position(|&l| (l - m.joints[id].position[2]).abs() < 1e-9).unwrap() as f64).sum();
        let fy = 0.5e3 * above.len() as f64;
        let plane = SectionCut::horizontal("storey", levels[k - 1]);
        let f = forces(&m, &r, &plane, case);
        close(f.max[0], fx, 1e-7 * fx, "storey shear X");
        close(f.max[1], fy, 1e-7 * fx, "storey shear Y");
        close(f.max[2], 0.0, 1e-7 * fx, "no vertical load");
        // The same cut by group: the storey's columns and their bottom joints.
        let mut set = groups::ObjectSet::default();
        for (fid, fr) in m.frames.iter() {
            let (a, b) = (m.joints[fr.joint_i].position, m.joints[fr.joint_j].position);
            let vertical = (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9;
            if vertical && (a[2].min(b[2]) - levels[k - 1]).abs() < 1e-9 {
                set.frames.insert(fid);
                set.joints.insert(if a[2] < b[2] { fr.joint_i } else { fr.joint_j });
            }
        }
        let g = m.add_group(&format!("S{k}"), &set);
        let by_group = SectionCut::by_group("group", g);
        let fg = forces(&m, &r, &by_group, case);
        for c in 0..6 {
            close(fg.max[c], f.max[c], 1e-7 * fx.max(f.max[c].abs()), "group vs plane");
        }
        let mut rev = by_group.clone();
        rev.definition = CutDefinition::Group { group: g, reverse: true };
        close(forces(&m, &r, &rev, case).max[0], -fx, 1e-7 * fx, "reversed");
    }
    // Response spectrum: the base cut is combined mode by mode like the base
    // reaction, so their peaks agree.
    let rsx = m.cases.find("RSX").unwrap();
    let base = SectionCut::horizontal("base", 0.0);
    let g = section_cuts::prepare(&m, &analysis_mesh(&m).unwrap(), &base).unwrap();
    let f = section_cuts::cut_forces(&m, &r, &g, ResultSource::Case(rsx)).unwrap();
    let reaction = r.spectrum(rsx).unwrap().max.base_reaction;
    close(f.max[0], reaction[0], 1e-6 * reaction[0], "RS base shear");
    assert_eq!(f.min[0], -f.max[0]);
    // Combinations: linear and envelope applied to the cut's components.
    let dead = m.cases.find("DEAD").unwrap();
    let live = m.cases.find("LIVE").unwrap();
    let lin = m.add_combo("LIN", ComboType::LinearAdd, &[(ResultSource::Case(dead), 1.2), (ResultSource::Case(case), -1.5)]);
    let env = m.add_combo("ENV", ComboType::Envelope, &[(ResultSource::Case(live), 1.0), (ResultSource::Case(case), 1.0)]);
    let r = analyze(&m).unwrap();
    let one = |c: CaseId| section_cuts::cut_forces(&m, &r, &g, ResultSource::Case(c)).unwrap().max;
    let (d, l, w) = (one(dead), one(live), one(case));
    let fl = section_cuts::cut_forces(&m, &r, &g, ResultSource::Combo(lin)).unwrap();
    let fe = section_cuts::cut_forces(&m, &r, &g, ResultSource::Combo(env)).unwrap();
    for c in 0..6 {
        let s = d[c].abs().max(w[c].abs()).max(1.0);
        close(fl.max[c], 1.2 * d[c] - 1.5 * w[c], 1e-9 * s, "linear combination");
        close(fe.max[c], l[c].max(w[c]), 1e-9 * s, "envelope max");
        close(fe.min[c], l[c].min(w[c]), 1e-9 * s, "envelope min");
    }
    // Every cut and source at once.
    m.section_cuts.insert(base.clone());
    let all = section_cuts::section_cut_results(&m, &r);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].forces.len(), m.cases.len() - 1 + m.combos.len(), "every case but the modal one, every combination");
}

/// A rigid diaphragm on four cantilever columns: the centre of rigidity is
/// Σk·x / Σk with k = 3EI/h³ of each column (top rotations free).
#[test]
fn centre_of_rigidity_of_a_single_storey() {
    let h = 3.0;
    let build = |stiff: [f64; 4]| {
        let (mut m, _) = setup();
        let mat = m.materials.first_id().unwrap();
        let d = m.diaphragms.insert(Diaphragm { name: "D1".into() });
        let corners = [[0.0, 0.0], [8.0, 0.0], [8.0, 5.0], [0.0, 5.0]];
        for (k, c) in corners.iter().enumerate() {
            // I33 bends the column in X (local 2 = +X), I22 in Y.
            let p = SectionProperties { area: 0.02, torsion: 1e-6, i33: 1e-4 * stiff[k], i22: 2e-4 * stiff[k] * if k == 1 { 3.0 } else { 1.0 }, ..Default::default() };
            let s = m.sections.insert(FrameSection::new(format!("C{k}"), mat, SectionShape::General(p)));
            let b = m.add_joint([c[0], c[1], 0.0]);
            let t = m.add_joint([c[0], c[1], h]);
            m.joints[b].restraint = restraint::FIXED;
            m.joints[t].diaphragm = Some(d);
            m.add_frame(b, t, s);
        }
        (m, d, corners)
    };
    for stiff in [[1.0; 4], [1.0, 2.0, 1.0, 0.5]] {
        let (m, d, corners) = build(stiff);
        let cr = centres_of_rigidity(&m).unwrap();
        assert_eq!(cr.len(), 1);
        assert_eq!(cr[0].diaphragm, d);
        let kx: Vec<f64> = (0..4).map(|k| 3.0 * E * 1e-4 * stiff[k] / h.powi(3)).collect();
        let ky: Vec<f64> = (0..4).map(|k| 3.0 * E * 2e-4 * stiff[k] * if k == 1 { 3.0 } else { 1.0 } / h.powi(3)).collect();
        let x = (0..4).map(|k| ky[k] * corners[k][0]).sum::<f64>() / ky.iter().sum::<f64>();
        let y = (0..4).map(|k| kx[k] * corners[k][1]).sum::<f64>() / kx.iter().sum::<f64>();
        let c = cr[0].centre.unwrap();
        eprintln!("stiffness factors {stiff:?}: centre of rigidity ({:.6}, {:.6}), hand ({x:.6}, {y:.6})", c[0], c[1]);
        close(c[0], x, 1e-9 * 8.0, "x of the centre of rigidity");
        close(c[1], y, 1e-9 * 5.0, "y of the centre of rigidity");
        // The storey's lateral flexibility under Fx = 1 at the master is 1/Σkx
        // when the master lies on the line of the stiffness centre in y.
        if stiff == [1.0; 4] {
            close(cr[0].translations[0], 1.0 / kx.iter().sum::<f64>(), 1e-9 / kx.iter().sum::<f64>(), "ux");
        }
    }
}

/// A cantilever shear wall of shell areas (2 m wide, 3 m high, 4 × 6 areas)
/// with a horizontal load at the top: the stress resultants integrated along
/// a horizontal cut give the load and its moment (to the accuracy of the
/// recovered resultants), along element edges and across elements.
#[test]
fn shear_wall_cut_by_stress_resultants() {
    let (mut m, _) = setup();
    let mat = m.materials.first_id().unwrap();
    let sec = m.shell_sections.insert(ShellSection::new("W", mat, ShellKind::Shell, 0.2));
    let (nx, nz, w, h) = (4usize, 6usize, 2.0, 3.0);
    let mut grid = vec![vec![JointId(0); nx + 1]; nz + 1];
    for (k, row) in grid.iter_mut().enumerate() {
        for (i, j) in row.iter_mut().enumerate() {
            *j = m.add_joint([w * i as f64 / nx as f64, 0.0, h * k as f64 / nz as f64]);
        }
    }
    for i in 0..=nx {
        m.joints[grid[0][i]].restraint = restraint::FIXED;
    }
    for k in 0..nz {
        for i in 0..nx {
            m.add_area(vec![grid[k][i], grid[k][i + 1], grid[k + 1][i + 1], grid[k + 1][i]], sec);
        }
    }
    let (p, case) = m.add_pattern_with_case("H", PatternType::Other, 0.0);
    let load = 100e3;
    for i in 0..=nx {
        m.add_joint_load(p, grid[nz][i], [load / (nx + 1) as f64, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }
    let r = analyze(&m).unwrap();
    // Along element edges (joints in the cut) the nodal forces make it exact;
    // across elements the shear is the membrane F12, which leaves out the
    // small skew-symmetric shear of the drilling stiffness (coupled to the
    // in-plane rotation, so it carries a little of the shear: 1.2e-6 of it
    // here), and the moment is the element's mean (exact at mid-height, off
    // by at most V·(element height)/2).
    let dz = h / nz as f64;
    for (z, rel, moment_tol) in [(1.0, 1e-9, 1e-9), (0.0, 1e-9, 1e-9), (1.25, 1e-5, 1e-5 * load * h), (1.1, 1e-5, 0.5 * dz * load)] {
        let mut cut = SectionCut::horizontal("wall", z);
        cut.origin = CutOrigin::Point([1.0, 0.0, z]);
        let f = forces(&m, &r, &cut, case);
        let moment = load * (h - z);
        eprintln!("wall cut at z = {z}: V = {:.1} N (load {load}), M = {:.1} N·m (statics {moment}), N = {:.2e}", f.max[0], f.max[4], f.max[2]);
        close(f.max[0], load, rel * load, "wall shear");
        close(f.max[4], moment, moment_tol.max(1e-9 * moment), "wall moment");
        close(f.max[2], 0.0, 1e-9 * load, "wall axial");
    }
    // By group: the wall's areas of the first row and its base joints.
    let mut set = groups::ObjectSet::default();
    set.joints.extend(grid[0].iter().copied());
    set.areas.extend(m.areas.ids().take(nx));
    let g = m.add_group("Base", &set);
    let mut cut = SectionCut::by_group("base", g);
    cut.origin = CutOrigin::Point([1.0, 0.0, 0.0]);
    let f = forces(&m, &r, &cut, case);
    close(f.max[0], load, 1e-9 * load, "group shear");
    close(f.max[4], load * h, 1e-9 * load * h, "group moment");
}

/// The same wall as one area meshed at analysis time (4 × 6 elements): cuts
/// through rows of mesh joints use the mesh elements' nodal forces (exact),
/// and a group of the wall with its two base joints takes the generated base
/// joints between them too.
#[test]
fn meshed_wall_cut() {
    let (mut m, _) = setup();
    let mat = m.materials.first_id().unwrap();
    let sec = m.shell_sections.insert(ShellSection::new("W", mat, ShellKind::Shell, 0.2));
    let c: Vec<JointId> = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 0.0, 3.0], [0.0, 0.0, 3.0]].iter().map(|&p| m.add_joint(p)).collect();
    let a = m.add_area(c.clone(), sec);
    m.areas[a].mesh = Some(AreaMesh::new(MeshMethod::Divisions { n12: 4, n23: 6 }));
    // Supports along the base edge: the edge's generated joints take the restraint.
    m.joints[c[0]].restraint = restraint::FIXED;
    m.joints[c[1]].restraint = restraint::FIXED;
    let (p, case) = m.add_pattern_with_case("H", PatternType::Other, 0.0);
    let load = 100e3;
    m.add_joint_load(p, c[2], [load / 2.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.add_joint_load(p, c[3], [load / 2.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    assert!(!analysis_mesh(&m).unwrap().is_empty(), "the area is meshed");
    for z in [1.0, 2.5] {
        let mut cut = SectionCut::horizontal("wall", z);
        cut.origin = CutOrigin::Point([1.0, 0.0, z]);
        let f = forces(&m, &r, &cut, case);
        close(f.max[0], load, 1e-9 * load, "meshed wall shear");
        close(f.max[4], load * (3.0 - z), 1e-9 * load, "meshed wall moment");
    }
    let g = m.add_group("Wall", &groups::ObjectSet { joints: [c[0], c[1]].into(), areas: [a].into(), ..Default::default() });
    let mut cut = SectionCut::by_group("base", g);
    cut.origin = CutOrigin::Point([1.0, 0.0, 0.0]);
    let f = forces(&m, &r, &cut, case);
    close(f.max[0], load, 1e-9 * load, "meshed group shear");
    close(f.max[4], load * 3.0, 1e-9 * load, "meshed group moment");
}
