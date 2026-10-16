//! Load types of the load dialogs (T-F) against hand calculations: loads
//! per projected length on an inclined rafter, a point moment on a simple
//! beam (absolute and relative distance), several point loads in one entry,
//! a temperature gradient, hydrostatic and linear pressure on a wall,
//! projected area loads, joint loads in joint local axes and an imposed
//! support settlement.

use keystone_core::*;
use keystone_solver::*;
use std::collections::BTreeSet;

mod parity;
use parity::analyze;

const E: f64 = 200.0e9;
const ALPHA: f64 = 1.2e-5;

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    let err = (actual - expected).abs() / expected.abs().max(1e-300);
    assert!(err <= rel, "{what}: got {actual:.9e}, expected {expected:.9e} (rel err {err:.2e})");
}

fn material(m: &mut Model) -> MaterialId {
    m.materials.insert(Material {
        name: "M".into(),
        kind: MaterialKind::Other,
        e: E,
        nu: 0.3,
        alpha: ALPHA,
        unit_weight: 0.0,
        unit_mass: 0.0,
        fy: 0.0,
        fu: 0.0,
        fc: 0.0,
        grade: None,
    })
}

fn section(m: &mut Model) -> SectionId {
    let mat = material(m);
    let p = SectionProperties { area: 0.01, torsion: 3.0e-5, i33: 2.0e-5, i22: 1.0e-5, ..Default::default() };
    m.sections.insert(FrameSection::new("S", mat, SectionShape::General(p)))
}

fn static_result(r: &AnalysisResults, case: CaseId) -> StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s.clone(),
        _ => panic!("not static"),
    }
}

/// Section forces of frame `f` at station `x` (one of its stations).
fn at_station(s: &StaticResult, f: FrameId, x: f64) -> [f64; 6] {
    let fr = &s.frames[&f];
    let k = fr.stations.iter().position(|&st| (st - x).abs() < 1e-9).unwrap_or_else(|| panic!("no station at {x}: {:?}", fr.stations));
    fr.forces[k]
}

/// A rafter at 30° carrying gravity per horizontal metre (snow): the total
/// vertical load is w·L·cos α, the bending moment that of the horizontal
/// span L·cos α, and the end shear and axial force the vertical reaction's
/// components.
#[test]
fn projected_load_on_a_30_degree_rafter() {
    let (l, w) = (5.0, 2.0e3);
    let alpha = 30f64.to_radians();
    let (s, c) = alpha.sin_cos();
    let mut m = Model::new("rafter");
    let sec = section(&mut m);
    let i = m.add_joint([0.0, 0.0, 0.0]);
    let j = m.add_joint([l * c, 0.0, l * s]);
    let f = m.add_frame(i, j, sec);
    // Pinned at the eaves (twist and out-of-plane rotation held), a vertical roller at the ridge.
    m.joints[i].restraint = [true, true, true, true, false, true];
    m.joints[j].restraint = [false, true, true, false, false, false];
    let (p, case) = m.add_pattern_with_case("SNOW", PatternType::Snow, 0.0);
    m.assign_frame_loads(&BTreeSet::from([f]), p, &[FrameLoad { projected: true, ..FrameLoad::new(p, f, FrameLoadKind::uniform(LoadDirection::Gravity, w)) }], AssignMode::Add);
    let r = static_result(&analyze(&m).unwrap(), case);

    let total = w * l * c; // w per horizontal metre over the plan length L·cos α
    let (ri, rj) = (r.reactions[&i], r.reactions[&j]);
    assert_close(ri[2] + rj[2], total, 1e-10, "total vertical load = w·L·cos α");
    assert_close(ri[2], total / 2.0, 1e-10, "eaves reaction");
    assert_close(rj[2], total / 2.0, 1e-10, "ridge reaction");
    assert!(ri[0].abs() < 1e-6 * total, "no horizontal reaction: {}", ri[0]);
    // Mid-span moment of the plan span: w·(L·cos α)²/8.
    assert_close(at_station(&r, f, l / 2.0)[5], w * (l * c).powi(2) / 8.0, 1e-9, "M3 at mid-span");
    // End forces: the reaction W/2 split along and across the rafter.
    let end = at_station(&r, f, 0.0);
    assert_close(end[1].abs(), total / 2.0 * c, 1e-9, "V2 at the eaves = W/2·cos α");
    assert_close(end[0], -total / 2.0 * s, 1e-9, "P at the eaves = −W/2·sin α (compression)");

    // The same value per true length carries w·L.
    let mut m2 = m.clone();
    m2.frame_loads.iter_mut().for_each(|l| l.projected = false);
    let r2 = static_result(&analyze(&m2).unwrap(), case);
    assert_close(r2.reactions[&i][2] + r2.reactions[&j][2], w * l, 1e-10, "true length: w·L");
}

/// Simple beam with a concentrated moment M0 at a = L/3: reactions ∓M0/L, the
/// moment diagram jumps by M0 at the load (from a·M0/L to a·M0/L − M0).
#[test]
fn point_moment_on_a_simple_beam() {
    let (l, m0) = (6.0, 12.0e3);
    let a = l / 3.0;
    for absolute in [false, true] {
        let mut m = Model::new("beam");
        let sec = section(&mut m);
        let i = m.add_joint([0.0, 0.0, 0.0]);
        let j = m.add_joint([l, 0.0, 0.0]);
        let f = m.add_frame(i, j, sec);
        m.options.output_stations = 7; // stations every L/6: 0, 1, 2 (= a), ...
        m.joints[i].restraint = [true, true, true, true, false, false];
        m.joints[j].restraint = [false, true, true, false, false, false];
        let (p, case) = m.add_pattern_with_case("M", PatternType::Other, 0.0);
        let mut load = FrameLoad::new(p, f, FrameLoadKind::PointMoment { direction: LoadDirection::Local3, at: if absolute { a } else { 1.0 / 3.0 }, value: m0 });
        load.absolute = absolute;
        m.frame_loads.push(load);
        let r = static_result(&analyze(&m).unwrap(), case);
        // Local 2 is +Z for a beam along X: R_i = +M0/L, R_j = −M0/L.
        assert_close(r.reactions[&i][2], m0 / l, 1e-10, "R_i = M0/L");
        assert_close(r.reactions[&j][2], -m0 / l, 1e-10, "R_j = −M0/L");
        assert_close(at_station(&r, f, 1.0)[5], 1.0 * m0 / l, 1e-9, "M3 left of the load");
        // At the load's station the moment just right of it.
        assert_close(at_station(&r, f, a)[5], a * m0 / l - m0, 1e-9, "M3 right of the load (jump of M0)");
        assert_close(at_station(&r, f, 3.0)[5], 3.0 * m0 / l - m0, 1e-9, "M3 beyond the load");
        assert!(at_station(&r, f, l)[5].abs() < 1e-6 * m0, "M3 = 0 at the roller");
        assert_close(at_station(&r, f, 3.0)[1].abs(), m0 / l, 1e-9, "constant shear M0/L");
    }
}

/// A fixed-fixed beam with a mid-span moment: the fixed-end moments are M0/4
/// at each end and the reactions ±3M0/(2L) (Roark, moment at mid-span).
#[test]
fn point_moment_fixed_end_forces() {
    let (l, m0) = (4.0, 8.0e3);
    let mut m = Model::new("fixed");
    let sec = section(&mut m);
    let i = m.add_joint([0.0, 0.0, 0.0]);
    let j = m.add_joint([l, 0.0, 0.0]);
    let f = m.add_frame(i, j, sec);
    m.joints[i].restraint = restraint::FIXED;
    m.joints[j].restraint = restraint::FIXED;
    let (p, case) = m.add_pattern_with_case("M", PatternType::Other, 0.0);
    m.add_frame_load(p, f, FrameLoadKind::PointMoment { direction: LoadDirection::Local3, at: 0.5, value: m0 });
    let r = static_result(&analyze(&m).unwrap(), case);
    assert_close(r.reactions[&i][2].abs(), 1.5 * m0 / l, 1e-10, "reaction 3M0/2L");
    assert_close(at_station(&r, f, 0.0)[5].abs(), m0 / 4.0, 1e-10, "end moment M0/4");
    assert_close(at_station(&r, f, l)[5].abs(), m0 / 4.0, 1e-10, "end moment M0/4");
    // Torque about local 1 at a third: shared 2:1 between the fixed ends.
    let mut m = m.clone();
    m.frame_loads.clear();
    m.add_frame_load(p, f, FrameLoadKind::PointMoment { direction: LoadDirection::Local1, at: 1.0 / 3.0, value: 3.0e3 });
    let r = static_result(&analyze(&m).unwrap(), case);
    assert_close(r.reactions[&i][3], -2.0e3, 1e-10, "torque reaction at the near end");
    assert_close(r.reactions[&j][3], -1.0e3, 1e-10, "torque reaction at the far end");
}

/// Two point loads in one entry (at 1/3 and 2/3): the end shears are P and
/// the moment between them P·L/3.
#[test]
fn several_point_loads_in_one_assignment() {
    let (l, pv) = (6.0, 5.0e3);
    let mut m = Model::new("beam");
    let sec = section(&mut m);
    let i = m.add_joint([0.0, 0.0, 0.0]);
    let j = m.add_joint([l, 0.0, 0.0]);
    let f = m.add_frame(i, j, sec);
    m.options.output_stations = 7;
    m.joints[i].restraint = [true, true, true, true, false, false];
    m.joints[j].restraint = [false, true, true, false, false, false];
    let (p, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    let loads: Vec<FrameLoad> = [2.0, 4.0]
        .iter()
        .map(|&at| FrameLoad { absolute: true, ..FrameLoad::new(p, f, FrameLoadKind::Point { direction: LoadDirection::Gravity, at, value: pv }) })
        .collect();
    m.assign_frame_loads(&BTreeSet::from([f]), p, &loads, AssignMode::Replace);
    assert_eq!(m.frame_loads.len(), 2);
    let r = static_result(&analyze(&m).unwrap(), case);
    assert_close(r.reactions[&i][2], pv, 1e-10, "end reaction P");
    assert_close(at_station(&r, f, 3.0)[5], pv * l / 3.0, 1e-9, "M between the loads = P·L/3");
}

/// Temperature 10 K hotter on the top (+2) face of a 0.4 m deep beam: a
/// fixed-fixed beam gets M = E·I·α·ΔT/h (sagging, no shear); a simple beam
/// stays unstressed and lifts α·ΔT·L²/(8h) at mid-span. (Not through the
/// solver-parity helper: every reaction is a round-off zero, compared to
/// which the two solvers' round-off differs.)
#[test]
fn temperature_gradient_through_the_depth() {
    let (l, h, b, dt) = (6.0, 0.4, 0.2, 10.0);
    let build = |fixed: bool| {
        let mut m = Model::new("gradient");
        let mat = material(&mut m);
        let sec = m.sections.insert(FrameSection::new("R", mat, SectionShape::Rectangle { depth: h, width: b }));
        let a = m.add_joint([0.0, 0.0, 0.0]);
        let mid = m.add_joint([l / 2.0, 0.0, 0.0]);
        let c = m.add_joint([l, 0.0, 0.0]);
        let f1 = m.add_frame(a, mid, sec);
        let f2 = m.add_frame(mid, c, sec);
        if fixed {
            m.joints[a].restraint = restraint::FIXED;
            m.joints[c].restraint = restraint::FIXED;
        } else {
            m.joints[a].restraint = [true, true, true, true, false, false];
            m.joints[c].restraint = [false, true, true, false, false, false];
        }
        let (p, case) = m.add_pattern_with_case("GRAD", PatternType::Temperature, 0.0);
        let load = FrameLoad::new(p, f1, FrameLoadKind::TemperatureGradient { direction: LoadDirection::Local2, delta: dt });
        m.assign_frame_loads(&BTreeSet::from([f1, f2]), p, &[load], AssignMode::Add);
        (m, case, [a, mid, c], f1)
    };
    let i33 = b * h.powi(3) / 12.0;
    let (m, case, _, f) = build(true);
    let r = static_result(&keystone_solver::analyze(&m).unwrap(), case);
    let expected = E * i33 * ALPHA * dt / h;
    assert_close(at_station(&r, f, 0.0)[5], expected, 1e-9, "restrained gradient moment");
    assert_close(at_station(&r, f, l / 2.0)[5], expected, 1e-9, "uniform along the beam");
    assert!(at_station(&r, f, 0.0)[1].abs() < 1e-6 * expected, "no shear");
    let (m, case, [_, mid, _], f) = build(false);
    let r = static_result(&keystone_solver::analyze(&m).unwrap(), case);
    assert_close(r.displacements[&mid][2], ALPHA * dt * l * l / (8.0 * h), 1e-9, "free bow at mid-span");
    assert!(at_station(&r, f, l / 4.0)[5].abs() < 1e-6 * expected, "no moment in a simple beam");
    // The drawn deflection includes the thermal curvature: zero rise at the support, the bow at mid-span.
    let d = &r.frames[&f].deflections;
    assert_close(d.last().unwrap()[2], ALPHA * dt * l * l / (8.0 * h), 1e-6, "drawn deflection at mid-span");
}

/// A wall 4 m wide and 3 m high, fixed at its base, under water to its top
/// (γ = 10 kN/m³) and to 2 m: resultant γ·d²·B/2 at d/3 above the base.
#[test]
fn hydrostatic_pressure_on_a_wall() {
    let (bw, h, gamma) = (4.0, 3.0, 10.0e3);
    for depth in [3.0, 2.0] {
        let mut m = Model::new("wall");
        let mat = material(&mut m);
        let sec = m.shell_sections.insert(ShellSection::new("W", mat, ShellKind::Shell, 0.3));
        let (nx, nz) = (4, 6);
        let grid: Vec<Vec<JointId>> =
            (0..=nx).map(|ix| (0..=nz).map(|iz| m.add_joint([bw * ix as f64 / nx as f64, 0.0, h * iz as f64 / nz as f64])).collect()).collect();
        let mut areas = BTreeSet::new();
        for ix in 0..nx {
            for iz in 0..nz {
                areas.insert(m.add_area(vec![grid[ix][iz], grid[ix + 1][iz], grid[ix + 1][iz + 1], grid[ix][iz + 1]], sec));
            }
        }
        for row in &grid {
            m.joints[row[0]].restraint = restraint::FIXED;
        }
        let (p, case) = m.add_pattern_with_case("WATER", PatternType::Other, 0.0);
        // Corners anticlockwise seen from −Y: local 3 is −Y.
        let load = AreaLoad::new(p, AreaId(0), AreaLoadKind::Hydrostatic { direction: LoadDirection::Local3, level: depth, unit_weight: gamma });
        m.assign_area_loads(&areas, p, &[load], AssignMode::Add);
        let r = static_result(&analyze(&m).unwrap(), case);
        let (fy, mx): (f64, f64) = grid.iter().map(|row| r.reactions[&row[0]]).fold((0.0, 0.0), |(a, b), v| (a + v[1], b + v[3]));
        let resultant = gamma * depth * depth * bw / 2.0;
        assert_close(fy, resultant, 1e-9, "Σ reactions = γ·d²·B/2");
        assert_close(-mx / fy, depth / 3.0, 1e-9, "resultant at d/3 above the base");

        // The same pressure as a linear load through three points.
        let mut m2 = m.clone();
        m2.area_loads.clear();
        let lin = AreaLoad::new(
            p,
            AreaId(0),
            AreaLoadKind::Linear { direction: LoadDirection::Local3, points: [[0.0, 0.0, 0.0], [bw, 0.0, 0.0], [0.0, 0.0, depth]], values: [gamma * depth, gamma * depth, 0.0] },
        );
        m2.assign_area_loads(&areas, p, &[lin], AssignMode::Add);
        if depth == h {
            let r2 = static_result(&analyze(&m2).unwrap(), case);
            let fy2: f64 = grid.iter().map(|row| r2.reactions[&row[0]][1]).sum();
            assert_close(fy2, resultant, 1e-9, "linear load equals the hydrostatic one when fully submerged");
        }
    }
}

/// A roof plane at 30° with snow per plan area: Σ vertical reactions = s ×
/// plan area (= s·A·cos α per true area).
#[test]
fn projected_area_load_on_a_pitched_roof() {
    let (bx, by, snow) = (4.0, 3.0, 1.0e3);
    let alpha = 30f64.to_radians();
    let mut m = Model::new("roof");
    let mat = material(&mut m);
    let sec = m.shell_sections.insert(ShellSection::new("R", mat, ShellKind::Shell, 0.2));
    let rise = bx * alpha.tan();
    let pts = [[0.0, 0.0, 0.0], [bx, 0.0, rise], [bx, by, rise], [0.0, by, 0.0]];
    let joints: Vec<JointId> = pts.iter().map(|&q| m.add_joint(q)).collect();
    for &j in &joints {
        m.joints[j].restraint = restraint::FIXED;
    }
    let a = m.add_area(joints.clone(), sec);
    let (p, case) = m.add_pattern_with_case("SNOW", PatternType::Snow, 0.0);
    m.area_loads.push(AreaLoad { projected: true, ..AreaLoad::new(p, a, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: snow }) });
    let r = static_result(&analyze(&m).unwrap(), case);
    let fz: f64 = joints.iter().map(|j| r.reactions[j][2]).sum();
    assert_close(fz, snow * bx * by, 1e-9, "snow × plan area");
}

/// A cantilever tip joint with local axes turned 30° about Z: 10 kN along
/// its local 1 is (10 cos 30°, 10 sin 30°) kN globally.
#[test]
fn joint_load_in_joint_local_axes() {
    let mut m = Model::new("local");
    let sec = section(&mut m);
    let i = m.add_joint([0.0, 0.0, 0.0]);
    let j = m.add_joint([3.0, 0.0, 0.0]);
    m.add_frame(i, j, sec);
    m.joints[i].restraint = restraint::FIXED;
    m.joints[j].local_axes = Some([30.0, 0.0, 0.0]);
    let (p, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    m.assign_joint_loads(&BTreeSet::from([j]), p, [10.0e3, 0.0, 0.0, 0.0, 0.0, 0.0], true, AssignMode::Add);
    let r = static_result(&analyze(&m).unwrap(), case);
    let (s, c) = 30f64.to_radians().sin_cos();
    assert_close(r.reactions[&i][0], -10.0e3 * c, 1e-10, "RX");
    assert_close(r.reactions[&i][1], -10.0e3 * s, 1e-10, "RY");
    assert_close(r.reactions[&i][5], -10.0e3 * s * 3.0, 1e-10, "MZ = −F·sin 30°·L");
}

/// Settlement δ of one end of a fixed-fixed beam, assigned like the dialog
/// does: end moments 6EIδ/L², shear 12EIδ/L³.
#[test]
fn imposed_settlement_from_the_dialog() {
    let (l, delta) = (5.0, 0.012);
    let mut m = Model::new("settle");
    let sec = section(&mut m);
    let i = m.add_joint([0.0, 0.0, 0.0]);
    let j = m.add_joint([l, 0.0, 0.0]);
    let f = m.add_frame(i, j, sec);
    m.joints[i].restraint = restraint::FIXED;
    m.joints[j].restraint = restraint::FIXED;
    let (p, case) = m.add_pattern_with_case("SETTLE", PatternType::Other, 0.0);
    m.assign_joint_displacements(&BTreeSet::from([j]), p, [0.0, 0.0, -delta, 0.0, 0.0, 0.0], AssignMode::Replace);
    // Replace again: still one displacement.
    m.assign_joint_displacements(&BTreeSet::from([j]), p, [0.0, 0.0, -delta, 0.0, 0.0, 0.0], AssignMode::Replace);
    assert_eq!(m.joint_displacements.len(), 1);
    let r = static_result(&analyze(&m).unwrap(), case);
    let ei = E * 2.0e-5;
    assert_close(at_station(&r, f, 0.0)[5].abs(), 6.0 * ei * delta / (l * l), 1e-10, "6EIδ/L²");
    assert_close(r.reactions[&j][2].abs(), 12.0 * ei * delta / l.powi(3), 1e-10, "12EIδ/L³");
    assert_eq!(r.displacements[&j][2], -delta);
}
