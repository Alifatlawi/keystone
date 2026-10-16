//! Analysis messages (roadmap U2): a mechanism names its joint, the likely
//! cause found there and what to do; warnings name their objects.

use keystone_core::message::{ObjectRef, Topic};
use keystone_core::*;
use keystone_solver::*;

fn section(m: &mut Model) -> SectionId {
    let mat = m.materials.insert(Material::steel("S355", 355e6, 490e6));
    m.sections.insert(FrameSection::new("R", mat, SectionShape::Rectangle { depth: 0.4, width: 0.2 }))
}

/// Fixed-ended beam of two frames along X with a load case.
fn beam() -> (Model, [JointId; 3], [FrameId; 2]) {
    let mut m = Model::new("beam");
    let s = section(&mut m);
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([3.0, 0.0, 0.0]);
    let c = m.add_joint([6.0, 0.0, 0.0]);
    m.joints[a].restraint = restraint::FIXED;
    m.joints[c].restraint = restraint::FIXED;
    let f1 = m.add_frame(a, b, s);
    let f2 = m.add_frame(b, c, s);
    let (p, _) = m.add_pattern_with_case("D", PatternType::Dead, 0.0);
    m.add_joint_load(p, b, [0.0, 0.0, -1e3, 0.0, 0.0, 0.0]);
    (m, [a, b, c], [f1, f2])
}

fn mechanism(m: &Model) -> Message {
    match analyze(m) {
        Err(e @ AnalysisError::Unstable { .. }) => {
            let msg = e.message(m);
            assert_eq!(e.to_string(), msg.text, "Display gives the message text");
            msg
        }
        other => panic!("expected a mechanism, got {other:?}"),
    }
}

#[test]
fn a_direction_without_any_support_is_a_missing_support() {
    // Vertical rollers only: nothing holds the frame sideways.
    let mut m = templates::space_frame(1, 6.0, 1, 6.0, 1, 3.5);
    let supported: Vec<JointId> = m.joints.iter().filter(|(_, j)| j.is_supported()).map(|(id, _)| id).collect();
    for j in supported {
        m.joints[j].restraint = restraint::ROLLER_Z;
    }
    let msg = mechanism(&m);
    assert!(msg.cause.as_deref().unwrap().starts_with("a missing support: no joint of the model is supported in"), "{msg:?}");
    assert_eq!(msg.open, Some(Topic::AnalysisOptions));
    assert!(matches!(msg.objects[0], ObjectRef::Joint(_)));
}

#[test]
fn a_sway_mechanism_points_at_supports_and_releases() {
    // A portal on pins with a beam pinned at both ends sways.
    let mut m = Model::new("portal");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let s = section(&mut m);
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([0.0, 0.0, 4.0]);
    let c = m.add_joint([6.0, 0.0, 4.0]);
    let d = m.add_joint([6.0, 0.0, 0.0]);
    m.joints[a].restraint = restraint::PINNED;
    m.joints[d].restraint = restraint::PINNED;
    m.add_frame(a, b, s);
    let beam = m.add_frame(b, c, s);
    m.frames[beam].releases = Releases::PINNED;
    m.add_frame(d, c, s);
    m.add_pattern_with_case("D", PatternType::Dead, 1.0);
    let msg = mechanism(&m);
    let cause = msg.cause.as_deref().unwrap();
    assert!(cause.contains("missing support") && cause.contains("released at both ends"), "{msg:?}");
    assert_eq!(msg.open, Some(Topic::ModelCheck));
    assert!(msg.full_text().contains("Likely cause:"));
}

#[test]
fn warnings_name_their_objects() {
    // An imposed displacement on a free direction is ignored, naming the joint.
    let (mut m, [_, b, _], _) = beam();
    let p = m.patterns.first_id().unwrap();
    m.joint_displacements.push(JointDisplacement { pattern: p, joint: b, values: [0.0, 0.0, -0.01, 0.0, 0.0, 0.0] });
    let r = analyze(&m).unwrap();
    let w = r.warnings.iter().find(|w| w.text.contains("imposed displacement")).expect("a warning");
    assert_eq!(w.objects, vec![ObjectRef::Joint(b)]);
    assert!(w.help.as_deref().unwrap().contains("Restrain joint"), "{w:?}");
    // Combinations that refer to themselves are named.
    let (mut m, _, _) = beam();
    let c = m.add_combo("LOOP", ComboType::LinearAdd, &[]);
    m.combos[c].items.push(ComboItem { source: ResultSource::Combo(c), factor: 1.0 });
    let e = analyze(&m).unwrap_err();
    let msg = e.message(&m);
    assert!(msg.text.contains("combination 'LOOP' refers to itself"), "{}", msg.text);
    assert_eq!(msg.open, Some(Topic::Combinations));
}
