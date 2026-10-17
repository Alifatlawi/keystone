//! Unit tests of the review's own arithmetic (the checks on whole models are
//! in `tests/review.rs`).

use super::loads::{pattern_resultant, polygon};
use keystone_core::*;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs()))
}

#[test]
fn polygon_area_and_centroid() {
    let (a, c) = polygon(&[[0.0, 0.0, 3.0], [4.0, 0.0, 3.0], [4.0, 2.0, 3.0], [0.0, 2.0, 3.0]]);
    assert!(close(a, 8.0));
    assert!(close(c[0], 2.0) && close(c[1], 1.0) && close(c[2], 3.0));
    // An L-shape: two rectangles 2×1 at x 0..2 and 1×1 at x 0..1, y 1..2.
    let (a, c) = polygon(&[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 1.0, 0.0], [1.0, 1.0, 0.0], [1.0, 2.0, 0.0], [0.0, 2.0, 0.0]]);
    assert!(close(a, 3.0));
    assert!(close(c[0], (2.0 * 1.0 + 1.0 * 0.5) / 3.0) && close(c[1], (2.0 * 0.5 + 1.0 * 1.5) / 3.0));
}

/// A trapezoidal load on part of a sloping member, a point load in local 2,
/// a joint moment and the self weight, summed by hand.
#[test]
fn pattern_resultant_matches_hand_sums() {
    let mut m = Model::new("loads");
    let mat = m.materials.insert(Material::steel("S", 355e6, 490e6));
    let sec = m.sections.insert(FrameSection::new("R", mat, SectionShape::Rectangle { depth: 0.4, width: 0.2 }));
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([8.0, 0.0, 6.0]); // length 10, slope 3:4
    let f = m.add_frame(a, b, sec);
    let p = m.add_pattern("P", PatternType::Dead, 1.0);
    // Gravity trapezoid 2 → 4 kN/m from 0.2 L to 0.7 L.
    m.frame_loads.push(FrameLoad::new(p, f, FrameLoadKind::Distributed {
        direction: LoadDirection::Gravity,
        start: 0.2,
        end: 0.7,
        value_start: 2e3,
        value_end: 4e3,
    }));
    m.frame_loads.push(FrameLoad::new(p, f, FrameLoadKind::Point { direction: LoadDirection::GlobalX, at: 0.5, value: 5e3 }));
    m.joint_loads.push(JointLoad::new(p, b, [0.0, 0.0, 0.0, 0.0, 7e3, 0.0]));
    let r = pattern_resultant(&m, p);
    // Trapezoid: W = 5 m × 3 kN/m = 15 kN at x̄ = 2 + 5·(2 + 2·4)/(3·6) = 2 + 25/9 m along the member.
    let w = 15e3;
    let xbar = 2.0 + 25.0 / 9.0;
    let sw = 7850.0 * GRAVITY * 0.08 * 10.0;
    assert!(close(r.force[0], 5e3));
    assert!(close(r.force[2], -w - sw), "{:?}", r.force);
    // My about the origin: gravity at x = 0.8·xbar (horizontal projection) and
    // self weight at x = 4; the X load at z = 3; plus the joint moment.
    // M = r × F: My = z·Fx − x·Fz.
    let my = 3.0 * 5e3 - (0.8 * xbar) * (-w) - 4.0 * (-sw) + 7e3;
    assert!(close(r.moment[1], my), "{} vs {my}", r.moment[1]);
    assert!(close(r.moment[0], 0.0) && close(r.moment[2], 0.0));
}

#[test]
fn area_loads_and_notional_loads_are_summed() {
    let mut m = templates::slab_building(1, 6.0, 1, 5.0, 1, 3.5, 2);
    let p = m.add_pattern("SDL", PatternType::SuperDead, 0.0);
    for aid in m.areas.ids().collect::<Vec<_>>() {
        m.area_loads.push(AreaLoad::new(p, aid, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 1.5e3 }));
    }
    let r = pattern_resultant(&m, p);
    assert!(close(r.gravity(), 1.5e3 * 30.0), "{}", r.gravity());
    // Notional loads: 0.002 × the gravity of SDL in X.
    let n = m.add_pattern("NX", PatternType::Notional, 0.0);
    m.patterns[n].notional = Some(NotionalLoad { gravity: p, direction: NotionalDirection::X, ratio: 0.002 });
    let rn = pattern_resultant(&m, n);
    assert!((rn.force[0] - 0.002 * 45e3).abs() < 1e-6 * 45e3, "{:?}", rn.force);
}

/// Free loads are summed from their definitions (on the areas they hit)
/// and match the analysis' reactions, force and moment.
#[test]
fn free_loads_are_summed_and_balance_the_reactions() {
    let mut m = templates::slab_building(1, 6.0, 1, 5.0, 1, 3.5, 2);
    let (p, case) = m.add_pattern_with_case("EQ", PatternType::Live, 0.0);
    let mut rect = FreeLoad::new(p, FreePlane::XY, FreeShape::Rectangle { from: [1.0, 1.0], to: [3.0, 2.5] }, [2.0e3, 4.0e3], LoadDirection::Gravity);
    rect.variation = FreeVariation::Linear { from: [1.0, 0.0], to: [3.0, 0.0] };
    m.free_loads.push(rect);
    m.free_loads.push(FreeLoad::new(p, FreePlane::XY, FreeShape::Point { at: [4.3, 3.7] }, [10.0e3, 0.0], LoadDirection::Gravity));
    let r = pattern_resultant(&m, p);
    // 2 × 1.5 m at 3 kPa on average, plus 10 kN.
    assert!(close(r.gravity(), 9.0e3 + 10.0e3), "{}", r.gravity());
    let results = keystone_solver::analyze(&m).unwrap();
    let keystone_solver::CaseResult::Static(s) = &results.cases[&case] else { panic!() };
    for k in 0..3 {
        assert!((s.base_reaction[k] + r.force[k]).abs() < 1e-6 * 19.0e3, "F{k}: {:?} vs {:?}", s.base_reaction, r.force);
        assert!((s.base_reaction[3 + k] + r.moment[k]).abs() < 1e-6 * 19.0e3 * 6.0, "M{k}: {:?} vs {:?}", s.base_reaction, r.moment);
    }
}

#[test]
fn area_loads_and_self_weight_leave_openings_out_and_concave_areas_count_right() {
    let mut m = templates::slab_building(1, 6.0, 1, 5.0, 1, 3.5, 2);
    let p = m.add_pattern("SDL", PatternType::SuperDead, 0.0);
    let aid = m.areas.first_id().unwrap();
    m.area_loads.push(AreaLoad::new(p, aid, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 1e3 }));
    let pts = m.area_points(aid);
    let (x0, x1) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| (a.min(q[0]), b.max(q[0])));
    let (y0, y1) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| (a.min(q[1]), b.max(q[1])));
    let (dx, dy, z) = (x1 - x0, y1 - y0, pts[0][2]);
    let corners = [[x0 + 0.1 * dx, y0 + 0.2 * dy], [x0 + 0.4 * dx, y0 + 0.2 * dy], [x0 + 0.4 * dx, y0 + 0.6 * dy], [x0 + 0.1 * dx, y0 + 0.6 * dy]];
    let o: Vec<JointId> = corners.iter().map(|q| m.add_joint([q[0], q[1], z])).collect();
    m.add_opening(o);
    let (gross, hole) = (dx * dy, 0.3 * dx * 0.4 * dy);
    let r = pattern_resultant(&m, p);
    assert!(close(r.gravity(), 1e3 * (gross - hole)), "{}", r.gravity());
    // The resultant acts at the centroid of what remains.
    let x = (gross * (x0 + 0.5 * dx) - hole * (x0 + 0.25 * dx)) / (gross - hole);
    let w = 1e3 * (gross - hole);
    assert!((r.moment[1] - w * x).abs() < 1e-9 * w * x, "{:?} vs {}", r.moment, w * x);
    // An L-shaped area by fanned triangles from a re-entrant corner: signed, 12 m².
    let l = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 2.0, 0.0], [2.0, 2.0, 0.0], [2.0, 4.0, 0.0], [0.0, 4.0, 0.0]];
    let (a, c) = polygon(&[l[3], l[4], l[5], l[0], l[1], l[2]]);
    assert!(close(a, 12.0) && close(c[0], 5.0 / 3.0) && close(c[1], 5.0 / 3.0), "{a} {c:?}");
}

/// Opening loads are summed from their edge loads (q·A in all) and match
/// the analysis' reactions, force and moment.
#[test]
fn opening_loads_are_summed_and_balance_the_reactions() {
    let mut m = templates::slab_building(1, 6.0, 1, 5.0, 1, 3.5, 2);
    let (p, case) = m.add_pattern_with_case("HATCH", PatternType::SuperDead, 0.0);
    let z = m.area_points(m.areas.first_id().unwrap())[0][2];
    let o: Vec<JointId> = [[0.7, 0.9], [1.9, 0.9], [1.9, 1.7], [0.7, 1.7]].iter().map(|q| m.add_joint([q[0], q[1], z])).collect();
    let o = m.add_opening(o);
    m.mesh_cut_areas();
    m.opening_loads.push(keystone_core::loads::OpeningLoad {
        pattern: p,
        opening: o,
        direction: LoadDirection::Gravity,
        value: 4e3,
        projected: false,
        distribution: Default::default(),
    });
    let r = pattern_resultant(&m, p);
    // 4 kPa on 1.2 × 0.8 m = 3.84 kN at the opening's centroid (1.3, 1.3).
    assert!(close(r.gravity(), 3.84e3), "{}", r.gravity());
    assert!(close(r.moment[0], -3.84e3 * 1.3) && close(r.moment[1], 3.84e3 * 1.3), "{:?}", r.moment);
    let results = keystone_solver::analyze(&m).unwrap();
    let keystone_solver::CaseResult::Static(s) = &results.cases[&case] else { panic!() };
    for k in 0..3 {
        assert!((s.base_reaction[k] + r.force[k]).abs() < 1e-6 * 3.84e3, "F{k}: {:?} vs {:?}", s.base_reaction, r.force);
        assert!((s.base_reaction[3 + k] + r.moment[k]).abs() < 1e-6 * 3.84e3 * 6.0, "M{k}: {:?} vs {:?}", s.base_reaction, r.moment);
    }
}

/// Loads entered in a user coordinate system (turned 30° about Z and 20°
/// about X″) are summed along the system's axes and balance the reactions.
#[test]
fn loads_in_a_user_system_are_summed_and_balance_the_reactions() {
    let mut m = templates::slab_building(1, 6.0, 1, 5.0, 1, 3.5, 2);
    m.grid.coordinate_systems.push(CoordSystem::new("S", [1.0, 2.0, 0.0], [30.0, 0.0, 20.0]));
    let (p, case) = m.add_pattern_with_case("UCS", PatternType::Live, 0.0);
    let sys = Some("S".to_string());
    let top = m.joint_at([6.0, 5.0, 3.5], 1e-6).unwrap();
    m.joint_loads.push(JointLoad { system: sys.clone(), ..JointLoad::new(p, top, [2.0e3, -1.0e3, 3.0e3, 0.0, 0.0, 1.5e3]) });
    let beam = m.frames.ids().find(|&f| {
        let (a, b) = m.frame_endpoints(f);
        a[2] > 3.0 && b[2] > 3.0
    });
    let beam = beam.unwrap();
    m.frame_loads.push(FrameLoad { system: sys.clone(), ..FrameLoad::new(p, beam, FrameLoadKind::uniform(LoadDirection::GlobalY, 2.0e3)) });
    m.frame_loads.push(FrameLoad { system: sys.clone(), projected: true, ..FrameLoad::new(p, beam, FrameLoadKind::uniform(LoadDirection::GlobalZ, 1.0e3)) });
    m.frame_loads.push(FrameLoad { system: sys.clone(), ..FrameLoad::new(p, beam, FrameLoadKind::PointMoment { direction: LoadDirection::GlobalX, at: 0.4, value: 3.0e3 }) });
    let slab = m.areas.first_id().unwrap();
    m.area_loads.push(AreaLoad { system: sys.clone(), ..AreaLoad::new(p, slab, AreaLoadKind::Uniform { direction: LoadDirection::GlobalX, value: 0.5e3 }) });
    let mut free = FreeLoad::new(p, FreePlane::XY, FreeShape::Rectangle { from: [0.5, 0.5], to: [2.0, 1.5] }, [1.0e3, 0.0], LoadDirection::GlobalZ);
    free.system = sys.clone();
    m.free_loads.push(free);
    let r = pattern_resultant(&m, p);
    let results = keystone_solver::analyze(&m).unwrap();
    let keystone_solver::CaseResult::Static(s) = &results.cases[&case] else { panic!() };
    let scale = r.force.iter().fold(0.0f64, |a, v| a.max(v.abs())).max(1.0e3);
    for k in 0..3 {
        assert!((s.base_reaction[k] + r.force[k]).abs() < 1e-6 * scale, "F{k}: {:?} vs {:?}", s.base_reaction, r.force);
        assert!((s.base_reaction[3 + k] + r.moment[k]).abs() < 1e-6 * scale * 6.0, "M{k}: {:?} vs {:?}", s.base_reaction, r.moment);
    }
    // The joint force alone, by hand along X′, Y′, Z′ of S.
    let mut only = m.clone();
    only.frame_loads.clear();
    only.area_loads.clear();
    only.free_loads.clear();
    let rj = pattern_resultant(&only, p);
    let a = system_rotation([30.0, 0.0, 20.0]);
    for k in 0..3 {
        let want = 2.0e3 * a[0][k] - 1.0e3 * a[1][k] + 3.0e3 * a[2][k];
        assert!(close(rj.force[k], want), "{:?}", rj.force);
    }
}
