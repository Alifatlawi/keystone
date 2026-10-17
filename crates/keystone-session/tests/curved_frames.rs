//! Σ loads = Σ reactions with loads on curved frames: the review sums the
//! loads segment by segment from their definitions, independently of the
//! solver's load assembly.

use keystone_core::*;
use keystone_session::review::balance::load_balance;

#[test]
fn loads_on_a_curved_frame_balance_the_reactions() {
    let mut m = Model::new("arch");
    let mat = m.materials.insert(Material::steel("S", 345e6, 450e6));
    let sec = m.sections.insert(FrameSection::new("B", mat, SectionShape::Rectangle { depth: 0.5, width: 0.3 }));
    // A quarter-circle arch rising from (0, 0, 0) to (4, 3, 5): any plane,
    // fixed at its foot, free at its top.
    let (a, b) = ([0.0, 0.0, 0.0], [4.0, 3.0, 5.0]);
    let c = FrameCurve::through(a, b, [3.0, 2.0, 1.5], CurveSegments::default()).unwrap();
    let f = edit::add_curved_frame(&mut m, a, b, c, sec).unwrap();
    m.joints[m.frames[f].joint_i].restraint = restraint::FIXED;
    let (p, _) = m.add_pattern_with_case("L", PatternType::Live, 0.0);
    m.add_frame_load(p, f, FrameLoadKind::Distributed { direction: LoadDirection::Gravity, start: 0.1, end: 0.8, value_start: 2e3, value_end: 5e3 });
    m.frame_loads.push(FrameLoad { projected: true, ..FrameLoad::new(p, f, FrameLoadKind::uniform(LoadDirection::GlobalX, 1.5e3)) });
    m.add_frame_load(p, f, FrameLoadKind::uniform(LoadDirection::Local2, -1e3));
    m.add_frame_load(p, f, FrameLoadKind::uniform(LoadDirection::Local3, 0.7e3));
    m.add_frame_load(p, f, FrameLoadKind::Point { direction: LoadDirection::Local2, at: 0.37, value: 4e3 });
    m.add_frame_load(p, f, FrameLoadKind::PointMoment { direction: LoadDirection::Local1, at: 0.61, value: 2e3 });
    let r = keystone_solver::analyze(&m).unwrap();
    let balance = load_balance(&m, &r);
    assert!(!balance.is_empty());
    for b in balance {
        let d = b.difference.expect("applicable");
        assert!(d < 1e-9, "{}: Σ loads {:?} vs reactions {:?} ({d:e})", b.name, b.loads, b.reactions);
    }
}
