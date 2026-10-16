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
        m.area_loads.push(AreaLoad { pattern: p, area: aid, kind: AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 1.5e3 } });
    }
    let r = pattern_resultant(&m, p);
    assert!(close(r.gravity(), 1.5e3 * 30.0), "{}", r.gravity());
    // Notional loads: 0.002 × the gravity of SDL in X.
    let n = m.add_pattern("NX", PatternType::Notional, 0.0);
    m.patterns[n].notional = Some(NotionalLoad { gravity: p, direction: NotionalDirection::X, ratio: 0.002 });
    let rn = pattern_resultant(&m, n);
    assert!((rn.force[0] - 0.002 * 45e3).abs() < 1e-6 * 45e3, "{:?}", rn.force);
}
