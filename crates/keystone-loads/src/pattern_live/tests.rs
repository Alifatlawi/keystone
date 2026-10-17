//! Pattern live loads checked against hand values.

use super::*;
use keystone_core::{ComboType, Distribution, FrameId, LoadAreaLoad, LoadDirection, PatternRule, ResultSource, templates};

/// Three equal spans of 6 m, live load 10 kN/m on every span.
fn three_spans() -> Model {
    let mut m = templates::continuous_beam(&[6.0, 6.0, 6.0]);
    templates::legacy_test_combinations(&mut m);
    m
}

#[test]
fn arrangements_of_a_continuous_beam() {
    let m = three_spans();
    let live = m.patterns.find("LIVE").unwrap();
    let plan = compute(&m, &LivePatternSet::new(live)).unwrap();
    assert_eq!(plan.units.len(), 3);
    assert_eq!(plan.spans, vec![(vec![1, 2, 3], vec![])]);
    let names: Vec<&str> = plan.arrangements.iter().map(|a| a.suffix.as_str()).collect();
    assert_eq!(names, ["X odd", "X even", "X 1-2", "X 2-3"]);
    // Alternate spans only: no adjacent pairs.
    let plan = compute(&m, &LivePatternSet { rule: PatternRule::AlternateOnly, ..LivePatternSet::new(live) }).unwrap();
    assert_eq!(plan.arrangements.len(), 2);
    // Dead load is not a live pattern.
    assert!(compute(&m, &LivePatternSet::new(m.patterns.find("DEAD").unwrap())).is_err());
}

/// Moments of three equal spans under w on chosen spans (three-moment
/// equation; StructuralBasics "3 span continuous beam" table): support
/// moments (MB, MC) per arrangement in w·L².
fn hand_moment(x: f64, span: usize, loaded: [bool; 3]) -> f64 {
    // Clapeyron with MA = MD = 0: 4MB + MC = −(q1 + q2)/4, MB + 4MC = −(q2 + q3)/4.
    let q = loaded.map(|b| if b { 1.0 } else { 0.0 });
    let (r1, r2) = (-(q[0] + q[1]) / 4.0, -(q[1] + q[2]) / 4.0);
    let mb = (4.0 * r1 - r2) / 15.0;
    let mc = (4.0 * r2 - r1) / 15.0;
    let ends = [(0.0, mb), (mb, mc), (mc, 0.0)][span];
    let w = q[span];
    // Simple-span moment plus the line between the end moments (x as a fraction).
    w * x * (1.0 - x) / 2.0 + ends.0 * (1.0 - x) + ends.1 * x
}

#[test]
fn three_span_envelope_against_hand_values() {
    let mut m = three_spans();
    let live = m.patterns.find("LIVE").unwrap();
    let (plan, applied) = apply(&mut m, &LivePatternSet::new(live)).unwrap();
    assert_eq!((applied.patterns.len(), applied.cases.len()), (4, 4));
    let env = applied.envelope.unwrap();
    assert_eq!(m.combos[env].kind, ComboType::Envelope);
    assert_eq!(m.combos[env].items.len(), 5);
    // 1.2D+1.6L and its envelope now use the patterns.
    let c2 = m.combos.find("1.2D+1.6L").unwrap();
    assert!(m.combos[c2].items.iter().any(|i| i.source == ResultSource::Combo(env)));
    assert_eq!(applied.replaced, vec![c2]);
    assert_eq!(plan.arrangements[0].title, "Alternate spans along X loaded (spans 1, 3)");

    let r = keystone_solver::analyze(&m).unwrap();
    let (max, min) = r.envelope(ResultSource::Combo(env)).unwrap();
    let wl2 = 10.0e3 * 36.0;
    let frames: Vec<FrameId> = {
        let mut v: Vec<_> = m.frames.iter().map(|(id, f)| (m.joints[f.joint_i].position[0], id)).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v.into_iter().map(|x| x.1).collect()
    };
    let arrangements = [[true; 3], [true, false, true], [false, true, false], [true, true, false], [false, true, true]];
    for (span, f) in frames.iter().enumerate() {
        let (hi, lo) = (&max.frames[f], &min.frames[f]);
        for (k, &x) in hi.stations.iter().enumerate() {
            let t = x / 6.0;
            let want_hi = arrangements.iter().map(|a| hand_moment(t, span, *a)).fold(f64::NEG_INFINITY, f64::max) * wl2;
            let want_lo = arrangements.iter().map(|a| hand_moment(t, span, *a)).fold(f64::INFINITY, f64::min) * wl2;
            // Sagging is positive M3 for this beam's axes.
            assert!((hi.forces[k][5] - want_hi).abs() < 2e-3 * wl2, "span {} x {x}: {} vs {want_hi}", span + 1, hi.forces[k][5]);
            assert!((lo.forces[k][5] - want_lo).abs() < 2e-3 * wl2, "span {} x {x}: {} vs {want_lo}", span + 1, lo.forces[k][5]);
        }
    }
    // The published coefficients: support B −0.1167 wL² (spans 1 + 2),
    // middle span +0.075 wL² (span 2 alone), end span +0.10 wL² at 0.4L (spans 1 + 3).
    assert!((min.frames[&frames[0]].forces[10][5] / wl2 + 7.0 / 60.0).abs() < 2e-3);
    assert!((max.frames[&frames[1]].forces[5][5] / wl2 - 0.075).abs() < 2e-3);
    assert!((max.frames[&frames[0]].forces[4][5] / wl2 - 0.100).abs() < 2e-3);
}

#[test]
fn regenerate_and_remove() {
    let mut m = three_spans();
    let live = m.patterns.find("LIVE").unwrap();
    let before = m.clone();
    let (_, a) = apply(&mut m, &LivePatternSet::new(live)).unwrap();
    assert_eq!(m.pattern_owner(a.patterns[0]), Some(keystone_core::LoadOwner::PatternLive(live)));
    // Again with alternate spans only: two arrangements, the same envelope id.
    let (_, b) = apply(&mut m, &LivePatternSet { rule: PatternRule::AlternateOnly, ..LivePatternSet::new(live) }).unwrap();
    assert_eq!(b.patterns.len(), 2);
    assert_eq!(a.envelope, b.envelope);
    assert_eq!(m.live_patterns.len(), 1);
    assert_eq!(m.patterns.len(), before.patterns.len() + 2);
    // Removing puts the combinations back.
    assert_eq!(remove(&mut m, live), (2, 2));
    assert_eq!(m.combos.values().collect::<Vec<_>>(), before.combos.values().collect::<Vec<_>>());
    assert_eq!(m.patterns.len(), before.patterns.len());
    assert_eq!(m.frame_loads.len(), before.frame_loads.len());
    assert!(m.live_patterns.is_empty());
}

#[test]
fn checkerboard_on_a_floor_of_load_areas() {
    // 3 × 2 bays of 6 × 5 m, one storey, floor load areas with 3 kPa live.
    let mut m = templates::space_frame(3, 6.0, 2, 5.0, 1, 3.5);
    let live = m.patterns.find("LIVE").unwrap();
    m.frame_loads.retain(|l| l.pattern != live);
    for i in 0..3 {
        for j in 0..2 {
            let (x0, y0) = (6.0 * i as f64, 5.0 * j as f64);
            let jj: Vec<_> = [[x0, y0], [x0 + 6.0, y0], [x0 + 6.0, y0 + 5.0], [x0, y0 + 5.0]].iter().map(|q| m.joint_at([q[0], q[1], 3.5], 1e-6).unwrap()).collect();
            m.add_load_area(jj, Distribution::TwoWay, vec![LoadAreaLoad::uniform(live, 3000.0, LoadDirection::Gravity)]);
        }
    }
    crate::area_to_frame::update(&mut m);
    let plan = compute(&m, &LivePatternSet::new(live)).unwrap();
    assert_eq!(plan.spans, vec![(vec![1, 2, 3], vec![1, 2])]);
    let names: Vec<&str> = plan.arrangements.iter().map(|a| a.suffix.as_str()).collect();
    // X odd/even, Y odd/even, two checkerboards, X 1-2 and X 2-3 (Y has two spans only).
    assert_eq!(names, ["X odd", "X even", "Y odd", "Y even", "C1", "C2", "X 1-2", "X 2-3"]);
    let c1 = &plan.arrangements[4];
    assert_eq!(c1.loaded.len(), 3);
    let (_, a) = apply(&mut m, &LivePatternSet::new(live)).unwrap();
    // The checkerboard loads 3 of the 6 panels: half the floor.
    let total = |p: PatternId| -> f64 {
        m.load_areas.values().flat_map(|la| la.loads.iter().filter(move |l| l.pattern == p).map(move |l| (l.value, la))).map(|(v, _)| v * 30.0).sum()
    };
    assert!((total(a.patterns[4]) - 0.5 * total(live)).abs() < 1e-6);
    // The load areas distribute the arrangement patterns too.
    assert!(m.frame_loads.iter().any(|l| l.pattern == a.patterns[4] && l.generated.is_some()));
}
