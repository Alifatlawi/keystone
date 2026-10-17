//! Live load reduction in design runs and pattern live loads through the session.

use keystone_core::*;
use keystone_loads::live_reduction::{LiveReduction, ReductionCode};
use keystone_session::{DesignKind, Session};

/// 2 × 2 bays (8 × 6 m), three storeys, two-way floor load areas with 2.4 kPa live load.
fn building() -> Model {
    let mut m = templates::space_frame(2, 8.0, 2, 6.0, 3, 3.5);
    let live = m.patterns.find("LIVE").unwrap();
    m.frame_loads.retain(|l| l.pattern != live);
    for k in 1..=3 {
        let z = 3.5 * k as f64;
        for (x0, y0) in [(0.0, 0.0), (8.0, 0.0), (0.0, 6.0), (8.0, 6.0)] {
            let j: Vec<_> = [[x0, y0], [x0 + 8.0, y0], [x0 + 8.0, y0 + 6.0], [x0, y0 + 6.0]]
                .iter()
                .map(|q| m.joint_at([q[0], q[1], z], 1e-6).unwrap())
                .collect();
            m.add_load_area(j, Distribution::TwoWay, vec![LoadAreaLoad::uniform(live, 2400.0, LoadDirection::Gravity)]);
        }
    }
    keystone_loads::area_to_frame::update(&mut m);
    templates::legacy_test_combinations(&mut m);
    m
}

#[test]
fn design_run_with_live_load_reduction() {
    let mut s = Session::new(building());
    s.analyze().unwrap();
    let plain = s.run_design(DesignKind::Steel).unwrap().clone();
    assert!(plain.live_reduction.is_none() && plain.rows.iter().all(|r| r.live_reduction.is_none()));

    s.design.settings.live_reduction = Some(LiveReduction::for_code(ReductionCode::Asce7_22));
    let run = s.run_design(DesignKind::Steel).unwrap().clone();
    let (jb, jt) = (s.model.joint_at([8.0, 6.0, 0.0], 1e-6).unwrap(), s.model.joint_at([8.0, 6.0, 3.5], 1e-6).unwrap());
    let col = s.model.frames.iter().find(|(_, f)| f.joint_i == jb && f.joint_j == jt).map(|(id, _)| id).unwrap();
    let k = 0.25 + 4.57 / 24.0;
    let row = run.row(col).unwrap();
    assert!((row.live_reduction.unwrap() - k).abs() < 1e-12);
    // Less live load: the column's ratio drops.
    assert!(row.ratio.unwrap() < plain.row(col).unwrap().ratio.unwrap());
    // The check sheet starts with the reduction.
    let results = s.results.clone().unwrap();
    let trace = run.trace(&s.model, &results, col).unwrap();
    assert!(trace.sections[0].heading.starts_with("Live load reduction"), "{}", trace.sections[0].heading);
    assert!((run.live_reduction_factor(col).unwrap() - k).abs() < 1e-12);
    // Members without reduction keep their ratio exactly.
    let (ja, jb2) = (s.model.joint_at([0.0, 0.0, 3.5], 1e-6).unwrap(), s.model.joint_at([8.0, 0.0, 3.5], 1e-6).unwrap());
    let edge = s.model.frames.iter().find(|(_, f)| f.joint_i == ja && f.joint_j == jb2).map(|(id, _)| id).unwrap();
    assert_eq!(run.row(edge).unwrap().ratio, plain.row(edge).unwrap().ratio);
}

#[test]
fn pattern_live_loads_as_one_undo_step() {
    let mut m = templates::continuous_beam(&[6.0, 6.0, 6.0]);
    templates::legacy_test_combinations(&mut m);
    let mut s = Session::new(m);
    let before = s.model.clone();
    let live = s.model.patterns.find("LIVE").unwrap();
    let preview = s.preview_pattern_live_loads(&LivePatternSet::new(live)).unwrap();
    assert_eq!(preview.arrangements.len(), 4);
    assert_eq!(s.model, before);
    let g = s.generate_pattern_live_loads(&LivePatternSet::new(live)).unwrap();
    assert!(g.changed.is_some());
    assert_eq!(g.applied.cases.len(), 4);
    assert_eq!(s.model.live_patterns.len(), 1);
    // Generated loads belong to the generator; Disconnect keeps them as ordinary loads.
    assert_eq!(s.model.pattern_owner(g.applied.patterns[0]), Some(LoadOwner::PatternLive(live)));
    s.undo();
    assert_eq!(s.model, before);
    s.redo();
    assert_eq!(s.model.live_patterns.len(), 1);
    s.analyze().unwrap();
    let mut d = s.model.clone();
    let out = disconnect(&mut d, &[LoadOwner::PatternLive(live)]);
    assert_eq!((out.patterns, out.cases), (4, 4));
    assert_eq!(d.pattern_owner(g.applied.patterns[0]), None);
    // Removing puts everything back.
    assert!(s.remove_pattern_live_loads(live).is_some());
    assert_eq!(s.model.combos.values().collect::<Vec<_>>(), before.combos.values().collect::<Vec<_>>());
    assert_eq!(s.model.patterns.len(), before.patterns.len());
}
