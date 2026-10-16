//! Modelling assignments checked against hand calculations: insertion points
//! (eccentric frames), property modifiers by assignment, advanced frame local
//! axes and joint local axes (inclined supports).

use keystone_core::*;
use keystone_solver::*;

mod parity;
use parity::analyze;

const E: f64 = 200.0e9;

fn setup() -> (Model, MaterialId) {
    let mut m = Model::new("modelling");
    let mat = m.materials.insert(Material {
        name: "M".into(),
        kind: MaterialKind::Other,
        e: E,
        nu: 0.3,
        alpha: 1.2e-5,
        unit_weight: 0.0,
        unit_mass: 7850.0,
        fy: 0.0,
        fu: 0.0,
        fc: 0.0,
        grade: None,
    });
    (m, mat)
}

fn static_result(r: &AnalysisResults, case: CaseId) -> &StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s,
        _ => panic!("not static"),
    }
}

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    let err = (actual - expected).abs() / expected.abs().max(1e-300);
    assert!(err <= rel, "{what}: got {actual:.9e}, expected {expected:.9e} (rel err {err:.2e})");
}

/// A 0.4 m deep, 0.2 m wide rectangular beam along X in the XZ plane.
fn plane_beam(l: f64) -> (Model, [JointId; 2], FrameId) {
    let (mut m, mat) = setup();
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let sec = m.sections.insert(FrameSection::new("R", mat, SectionShape::Rectangle { depth: 0.4, width: 0.2 }));
    let a = m.add_joint([0.0, 0.0, 3.5]);
    let b = m.add_joint([l, 0.0, 3.5]);
    let f = m.add_frame(a, b, sec);
    (m, [a, b], f)
}

fn top_of_steel(m: &mut Model, f: FrameId) {
    m.frames[f].insertion = InsertionPoint { cardinal: CardinalPoint::TopCenter, ..Default::default() };
}

/// A cantilever at slab level whose top flange is on the joint line, pulled
/// along its axis at the free joint: the force acts e = d/2 above the
/// centroid, so the member also bends (axial–bending coupling):
/// u = PL/EA + P·e²·L/EI along the axis, w = −P·e·L²/2EI, M = P·e throughout.
#[test]
fn top_of_steel_cantilever_couples_axial_force_and_bending() {
    let (l, p, e) = (5.0, 100.0e3, 0.2);
    let (mut m, [a, b], f) = plane_beam(l);
    top_of_steel(&mut m, f);
    m.joints[a].restraint = restraint::FIXED;
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    m.add_joint_load(pat, b, [p, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let (area, i) = (0.2 * 0.4, 0.2 * 0.4f64.powi(3) / 12.0);
    let tip = s.displacements[&b];
    assert_close(tip[0], p * l / (E * area) + p * e * e * l / (E * i), 1e-10, "axial displacement of the joint");
    assert_close(tip[2], -p * e * l * l / (2.0 * E * i), 1e-10, "deflection of the joint");
    let forces = &s.frames[&f].forces;
    for st in forces {
        assert_close(st[0], p, 1e-10, "axial force");
        assert_close(st[5].abs(), p * e, 1e-9, "M3 = P·e");
    }
    // Reactions balance the load at the joint line (no moment from the offset there).
    let reaction = s.reactions[&a];
    assert_close(reaction[0], -p, 1e-10, "horizontal reaction");
    assert!(reaction[4].abs() < 1e-6 * p, "base moment {}", reaction[4]);
}

/// A simply supported beam hung below its supports (top of steel on the
/// joint line, both supports pinned): the supports hold the top fibre's
/// length, so the beam develops a tension T = e·q·L² / (12·(r² + e²)), with
/// r² = I/A, and the midspan moment drops to qL²/8 − T·e.
#[test]
fn top_of_steel_beam_on_pins_carries_tension() {
    let (l, q, e) = (8.0, 20.0e3, 0.2);
    let (mut m, [a, b], f) = plane_beam(l);
    top_of_steel(&mut m, f);
    m.joints[a].restraint = restraint::PINNED;
    m.joints[b].restraint = restraint::PINNED;
    let (pat, case) = m.add_pattern_with_case("q", PatternType::Other, 0.0);
    m.add_frame_load(
        pat,
        f,
        FrameLoadKind::Distributed { direction: LoadDirection::Gravity, start: 0.0, end: 1.0, value_start: q, value_end: q },
    );
    m.options.output_stations = 3;
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let (area, i) = (0.2 * 0.4, 0.2 * 0.4f64.powi(3) / 12.0);
    let t = e * q * l * l / (12.0 * (i / area + e * e));
    let forces = &s.frames[&f].forces;
    let mid = forces[forces.len() / 2];
    assert_close(mid[0], t, 1e-9, "tension");
    assert_close(mid[5], q * l * l / 8.0 - t * e, 1e-9, "midspan moment");
    // Each support takes half the load and the tension.
    assert_close(s.reactions[&a][2], q * l / 2.0, 1e-9, "vertical reaction");
    assert_close(s.reactions[&a][0], -t, 1e-9, "horizontal reaction");
    // On rollers the beam is free to slide: no tension, the plain qL²/8.
    m.joints[b].restraint = [false, false, true, false, false, false];
    let r = analyze(&m).unwrap();
    let mid = static_result(&r, case).frames[&f].forces[1];
    assert!(mid[0].abs() < 1e-6 * q * l, "no tension on a roller: {}", mid[0]);
    assert_close(mid[5], q * l * l / 8.0, 1e-9, "midspan moment on a roller");
}

/// The default insertion, an explicit centroid, and an insertion point whose
/// stiffness is not transformed all give the results of a plain frame, bit
/// for bit.
#[test]
fn centroid_and_untransformed_insertion_change_nothing() {
    let run = |set: &dyn Fn(&mut Model, FrameId)| {
        let mut m = templates::portal_frame_2d(2, 6.0, 2, 3.5);
        let ids: Vec<FrameId> = m.frames.ids().collect();
        for f in ids {
            set(&mut m, f);
        }
        let r = keystone_solver::analyze(&m).unwrap();
        serde_json::to_string(&(&r.cases, &r.combos, &r.warnings)).unwrap()
    };
    let plain = run(&|_, _| {});
    let centroid = run(&|m, f| m.frames[f].insertion = InsertionPoint { cardinal: CardinalPoint::Centroid, ..Default::default() });
    let display_only = run(&|m, f| {
        m.frames[f].insertion =
            InsertionPoint { cardinal: CardinalPoint::TopLeft, offset_i: [0.1, 0.0, 0.2], transform_stiffness: false, ..Default::default() }
    });
    let ones = run(&|m, f| m.frames[f].modifiers = Some(PropertyModifiers::default()));
    assert!(plain == centroid, "centroid");
    assert!(plain == display_only, "display only");
    assert!(plain == ones, "unit modifiers");
    let eccentric = run(&|m, f| m.frames[f].insertion = InsertionPoint { cardinal: CardinalPoint::TopCenter, ..Default::default() });
    assert!(plain != eccentric);
}

/// Joint offsets move the element ends: a cantilever whose end i is offset
/// 0.5 m along the member from its support is 0.5 m shorter, and a tip load
/// gives P(L − 0.5)³/3EI.
#[test]
fn joint_offsets_shorten_the_element() {
    let (l, p) = (4.0, 10.0e3);
    let (mut m, [a, b], f) = plane_beam(l);
    m.sections[m.frames[f].section].shape = SectionShape::General(SectionProperties {
        area: 0.08,
        i33: 1.0e-3,
        i22: 2.0e-4,
        torsion: 1.0e-4,
        ..Default::default()
    });
    m.frames[f].insertion = InsertionPoint { offset_i: [0.5, 0.0, 0.0], ..Default::default() };
    m.joints[a].restraint = restraint::FIXED;
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    m.add_joint_load(pat, b, [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let lf = l - 0.5;
    assert_close(s.displacements[&b][2], -p * lf.powi(3) / (3.0 * E * 1.0e-3), 1e-10, "tip deflection");
    assert_close(s.reactions[&a][4], -p * l, 1e-10, "support moment includes the rigid offset");
}

/// Cracked-section modifiers on beams: I33 × 0.35 makes a simply supported
/// beam (no shear deformation) deflect 1/0.35 times as much; an assigned
/// modifier multiplies the section's own.
#[test]
fn cracked_section_modifier_scales_deflection() {
    let (l, q) = (6.0, 15.0e3);
    let deflection = |section: f64, assigned: Option<f64>| {
        let (mut m, [a, b], f) = plane_beam(l);
        let sid = m.frames[f].section;
        m.sections[sid].shape =
            SectionShape::General(SectionProperties { area: 0.08, i33: 1.0e-3, i22: 2.0e-4, torsion: 1.0e-4, ..Default::default() });
        m.sections[sid].modifiers.i33 = section;
        m.frames[f].modifiers = assigned.map(|v| PropertyModifiers { i33: v, ..Default::default() });
        m.joints[a].restraint = restraint::PINNED;
        m.joints[b].restraint = [false, false, true, false, false, false];
        let (pat, case) = m.add_pattern_with_case("q", PatternType::Other, 0.0);
        m.add_frame_load(
            pat,
            f,
            FrameLoadKind::Distributed { direction: LoadDirection::Gravity, start: 0.0, end: 1.0, value_start: q, value_end: q },
        );
        m.options.output_stations = 3;
        let r = analyze(&m).unwrap();
        static_result(&r, case).frames[&f].deflections[1][2]
    };
    let full = deflection(1.0, None);
    // (Deflections are integrated numerically along the member: 1e-3.)
    assert_close(full, -5.0 * q * l.powi(4) / (384.0 * E * 1.0e-3), 1e-3, "uncracked midspan deflection");
    assert_close(deflection(1.0, Some(0.35)), full / 0.35, 1e-12, "assigned 0.35");
    assert_close(deflection(0.5, Some(0.7)), full / 0.35, 1e-12, "section 0.5 × assigned 0.7");
}

/// Mass modifiers by assignment: four times the mass doubles the period.
#[test]
fn mass_modifier_scales_period() {
    let period = |mass: f64| {
        let (mut m, [a, _], f) = plane_beam(4.0);
        m.joints[a].restraint = restraint::FIXED;
        m.frames[f].modifiers = Some(PropertyModifiers { mass, ..Default::default() });
        let case = m.cases.insert(LoadCase { name: "Modal".into(), kind: LoadCaseKind::Modal { modes: 1, use_pdelta: false } });
        let r = analyze(&m).unwrap();
        r.modal(case).unwrap().modes[0].period
    };
    assert_close(period(4.0), 2.0 * period(1.0), 1e-9, "period with 4 × mass");
}

/// Area modifiers: halving every stiffness term of a slab doubles its
/// deflection; halving only the bending terms leaves the membrane alone.
#[test]
fn area_modifiers_scale_plate_stiffness() {
    let deflection = |mods: Option<ShellModifiers>| {
        let mut m = templates::slab_building(1, 6.0, 1, 6.0, 1, 3.5, 4);
        let ids: Vec<AreaId> = m.areas.ids().collect();
        for a in ids {
            m.areas[a].modifiers = mods;
        }
        let case = m.cases.ids().next().unwrap();
        let r = keystone_solver::analyze(&m).unwrap();
        let s = static_result(&r, case);
        s.displacements.values().map(|u| u[2]).fold(0.0, f64::min)
    };
    let base = deflection(None);
    let half = ShellModifiers { m11: 0.5, m22: 0.5, m12: 0.5, v13: 0.5, v23: 0.5, ..ShellModifiers::ONE };
    let soft = deflection(Some(half));
    assert!(soft < base * 1.2, "softer slab deflects more: {soft} vs {base}");
    assert_eq!(deflection(Some(ShellModifiers::ONE)), base, "unit modifiers change nothing");
}

/// A plate alone (no frames): halving every bending and shear term halves
/// the stiffness exactly.
#[test]
fn area_modifiers_on_a_plate_are_exact() {
    let deflection = |mods: Option<ShellModifiers>| {
        let (mut m, mat) = setup();
        let ss = m.shell_sections.insert(ShellSection::new("P", mat, ShellKind::Plate, 0.2));
        let n = 4;
        let mut ids = vec![vec![JointId(0); n + 1]; n + 1];
        for (i, row) in ids.iter_mut().enumerate() {
            for (j, id) in row.iter_mut().enumerate() {
                *id = m.add_joint([i as f64, j as f64, 0.0]);
            }
        }
        for i in 0..n {
            for j in 0..n {
                let a = m.add_area(vec![ids[i][j], ids[i + 1][j], ids[i + 1][j + 1], ids[i][j + 1]], ss);
                m.areas[a].modifiers = mods;
            }
        }
        for k in 0..=n {
            for id in [ids[0][k], ids[n][k], ids[k][0], ids[k][n]] {
                m.joints[id].restraint = [false, false, true, false, false, false];
            }
        }
        let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
        m.add_joint_load(pat, ids[n / 2][n / 2], [0.0, 0.0, -1.0e4, 0.0, 0.0, 0.0]);
        let r = analyze(&m).unwrap();
        static_result(&r, case).displacements[&ids[n / 2][n / 2]][2]
    };
    let base = deflection(None);
    let half = ShellModifiers { m11: 0.5, m22: 0.5, m12: 0.5, v13: 0.5, v23: 0.5, ..ShellModifiers::ONE };
    assert_close(deflection(Some(half)), 2.0 * base, 1e-9, "half stiffness, twice the deflection");
    // f11.. do not touch a plate.
    let membrane = ShellModifiers { f11: 0.1, f22: 0.1, f12: 0.1, ..ShellModifiers::ONE };
    assert_close(deflection(Some(membrane)), base, 1e-12, "membrane modifiers on a plate");
}

/// Advanced local axes: a column whose 1-2 plane passes through +Y is the
/// column with angle 90°.
#[test]
fn reference_vector_axes_match_the_angle() {
    let run = |set: &dyn Fn(&mut Frame)| {
        let (mut m, mat) = setup();
        let sec = m.sections.insert(FrameSection::new("R", mat, SectionShape::Rectangle { depth: 0.5, width: 0.2 }));
        let a = m.add_joint([0.0, 0.0, 0.0]);
        let b = m.add_joint([0.0, 0.0, 3.0]);
        let f = m.add_frame(a, b, sec);
        set(&mut m.frames[f]);
        m.joints[a].restraint = restraint::FIXED;
        let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
        m.add_joint_load(pat, b, [1.0e3, 2.0e3, 0.0, 0.0, 0.0, 0.0]);
        let r = analyze(&m).unwrap();
        static_result(&r, case).displacements[&b]
    };
    let by_angle = run(&|f| f.angle = 90.0);
    let by_vector = run(&|f| {
        f.axes_reference = Some(AxesReference { plane: AxesPlane::Plane12, target: AxesTarget::Vector([0.0, 1.0, 0.0]) })
    });
    let by_point = run(&|f| {
        f.axes_reference = Some(AxesReference { plane: AxesPlane::Plane13, target: AxesTarget::Point([-4.0, 0.0, 1.5]) })
    });
    let plain = run(&|_| {});
    for d in 0..6 {
        assert_close(by_vector[d] + 1.0, by_angle[d] + 1.0, 1e-12, "vector reference");
        assert_close(by_point[d] + 1.0, by_angle[d] + 1.0, 1e-12, "point reference");
    }
    assert!((plain[0] - by_angle[0]).abs() > 1e-6, "the orientation matters");
}

/// An inclined roller: a beam on a pin and a roller whose rolling plane is
/// tilted 30° (joint local axes B = 30°, restrained along local 3). The roller
/// reaction is normal to the rolling plane, R = P / (2 cos 30°); its
/// horizontal part puts the beam in axial force P/2 · tan 30°.
#[test]
fn inclined_roller_reaction_is_normal_to_its_plane() {
    let (l, p) = (6.0, 40.0e3);
    let (mut m, [a, b], f) = plane_beam(l);
    m.joints[a].restraint = restraint::PINNED;
    m.joints[b].restraint = [false, false, true, false, false, false];
    m.joints[b].local_axes = Some([0.0, 30.0, 0.0]);
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    m.add_frame_load(pat, f, FrameLoadKind::Point { direction: LoadDirection::Gravity, at: 0.5, value: p });
    let r = analyze(&m).unwrap();
    let s = static_result(&r, case);
    let (sn, cs) = 30f64.to_radians().sin_cos();
    let rb = s.reactions[&b];
    let n = [-sn, 0.0, cs]; // local 3 of the roller
    let size = p / (2.0 * cs);
    for d in 0..3 {
        assert!((rb[d] - size * n[d]).abs() < 1e-9 * p, "roller reaction {rb:?} not along {n:?}");
    }
    let ra = s.reactions[&a];
    assert_close(ra[2], p / 2.0, 1e-10, "pin vertical reaction");
    assert_close(ra[0], p / 2.0 * sn / cs, 1e-10, "pin horizontal reaction");
    assert_close(s.frames[&f].forces[0][0].abs(), p / 2.0 * sn / cs, 1e-10, "axial force");
    // The roller moves along its plane only.
    let u = s.displacements[&b];
    assert!((u[0] * n[0] + u[2] * n[2]).abs() < 1e-15, "moved off the plane: {u:?}");
    assert!(u[0].abs() > 0.0);

    // Imposed displacements at a joint with local axes are local: settling
    // the roller 10 mm along local 3 moves it 10 mm normal to its plane.
    let (pat2, case2) = m.add_pattern_with_case("settle", PatternType::Other, 0.0);
    m.joint_displacements.push(JointDisplacement { pattern: pat2, joint: b, values: [0.0, 0.0, -0.01, 0.0, 0.0, 0.0] });
    let r = analyze(&m).unwrap();
    let u = static_result(&r, case2).displacements[&b];
    assert_close(u[0] * n[0] + u[2] * n[2], -0.01, 1e-10, "settlement normal to the plane");
}

/// Springs at a joint with local axes act along those axes: the joint's
/// global stiffness is Rᵀ·diag(k)·R.
#[test]
fn springs_follow_joint_local_axes() {
    let (mut m, mat) = setup();
    let sec = m.sections.insert(FrameSection::new("R", mat, SectionShape::Rectangle { depth: 0.4, width: 0.2 }));
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([0.0, 0.0, 3.0]);
    m.add_frame(a, b, sec);
    m.joints[a].restraint = restraint::FIXED;
    let s = m.add_joint([10.0, 0.0, 0.0]);
    let k = [1.0e6, 2.0e6, 4.0e6, 1.0e5, 2.0e5, 3.0e5];
    m.joints[s].spring = k;
    let angles = [35.0, -20.0, 10.0];
    m.joints[s].local_axes = Some(angles);
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    let f = [1.0e3, -2.0e3, 3.0e3, 0.0, 0.0, 0.0];
    m.add_joint_load(pat, s, f);
    let r = analyze(&m).unwrap();
    let res = static_result(&r, case);
    let u = res.displacements[&s];
    let rot = keystone_core::model::axes::joint_rotation(angles);
    // u_local = R·f / k, u = Rᵀ·u_local.
    let fl: Vec<f64> = (0..3).map(|l| (0..3).map(|g| rot[l][g] * f[g]).sum::<f64>() / k[l]).collect();
    for g in 0..3 {
        let expected: f64 = (0..3).map(|l| rot[l][g] * fl[l]).sum();
        assert_close(u[g], expected, 1e-10, "spring displacement");
    }
    // The spring reaction balances the load.
    let rs = res.reactions[&s];
    for d in 0..3 {
        assert_close(rs[d], -f[d], 1e-9, "spring reaction");
    }
}
