//! Joint constraints, line springs and area springs through the session:
//! each command is one undo step, refuses what it cannot do, and the
//! analysis sees the result.

use keystone_core::*;
use keystone_session::{ConstraintAssign, Session};
use std::collections::BTreeSet;

fn portal() -> Session {
    Session::new(templates::portal_frame_2d(2, 6.0, 2, 3.5))
}

fn roof_drift(s: &mut Session) -> f64 {
    let id = s.model.cases.find("WIND").unwrap();
    let roof = s.model.joint_at([0.0, 0.0, 7.0], 1e-6).unwrap();
    let r = s.analyze().expect("analysis");
    match &r.cases[&id] {
        keystone_solver::CaseResult::Static(x) => x.displacements[&roof][0],
        _ => panic!("not static"),
    }
}

#[test]
fn define_assign_and_undo_joint_constraints() {
    let mut s = portal();
    let free = roof_drift(&mut s);
    let steps = s.history().descriptions.len();
    // Two definitions in one step; a bad one is refused.
    assert!(s.set_joint_constraints(&[(None, JointConstraint { name: " ".into(), kind: ConstraintKind::default_of(0) })]).is_err());
    let bad = JointConstraint { name: "W".into(), kind: ConstraintKind::Weld { dofs: [true; 6], tolerance: -1.0 } };
    assert!(s.set_joint_constraints(&[(None, bad)]).is_err());
    let floor = JointConstraint { name: "ROOF".into(), kind: ConstraintKind::Equal { dofs: [true, false, false, false, false, false] } };
    let spare = JointConstraint { name: "SPARE".into(), kind: ConstraintKind::Body { dofs: [true; 6] } };
    s.set_joint_constraints(&[(None, floor), (None, spare)]).unwrap();
    assert_eq!(s.model.constraints.len(), 2);
    let roof_id = s.model.constraints.find("ROOF").unwrap();
    // The roof joints move together in X: the drift of the loaded corner drops.
    let roof: BTreeSet<JointId> = s.model.joints.iter().filter(|(_, j)| j.position[2] > 6.9).map(|(id, _)| id).collect();
    assert_eq!(roof.len(), 3);
    s.assign_joint_constraint(&roof, roof_id, ConstraintAssign::Add).unwrap();
    assert_eq!(s.assign_joint_constraint(&roof, roof_id, ConstraintAssign::Add).unwrap(), None, "nothing to change");
    let tied = roof_drift(&mut s);
    assert!(tied.abs() < free.abs(), "{tied} vs {free}");
    assert_eq!(s.history().descriptions.len(), steps + 2);
    // Deleting the definition releases the joints.
    let spare_id = s.model.constraints.find("SPARE").unwrap();
    let keep: Vec<(Option<ConstraintId>, JointConstraint)> = vec![(Some(spare_id), s.model.constraints[spare_id].clone())];
    s.set_joint_constraints(&keep).unwrap();
    assert!(s.model.joints.values().all(|j| j.constraints.is_empty()));
    assert!((roof_drift(&mut s) - free).abs() < 1e-12 * free.abs());
    s.undo();
    assert_eq!(s.model.constraint_joints(roof_id).len(), 3);
    s.assign_joint_constraint(&roof, roof_id, ConstraintAssign::Remove).unwrap();
    assert!(s.model.constraint_joints(roof_id).is_empty());
    s.assign_joint_constraint(&roof, spare_id, ConstraintAssign::Replace).unwrap();
    assert!(roof.iter().all(|j| s.model.joints[*j].constraints == vec![spare_id]));
    s.clear_joint_constraints(&roof).unwrap();
    assert!(s.model.joints.values().all(|j| j.constraints.is_empty()));
    assert!(s.assign_joint_constraint(&BTreeSet::new(), spare_id, ConstraintAssign::Add).is_err());
}

#[test]
fn model_review_checks_that_constraint_forces_balance() {
    let mut s = portal();
    let body = JointConstraint { name: "ROOF".into(), kind: ConstraintKind::Body { dofs: [true; 6] } };
    s.set_joint_constraints(&[(None, body)]).unwrap();
    let id = s.model.constraints.find("ROOF").unwrap();
    let roof: BTreeSet<JointId> = s.model.joints.iter().filter(|(_, j)| j.position[2] > 6.9).map(|(id, _)| id).collect();
    s.assign_joint_constraint(&roof, id, ConstraintAssign::Add).unwrap();
    s.analyze().unwrap();
    let review = s.model_review();
    let items: Vec<_> = review.items.iter().filter(|i| i.id.starts_with("equilibrium.constraints.")).collect();
    assert!(!items.is_empty());
    for i in &items {
        assert_eq!(i.status, keystone_session::review::Status::Pass, "{}: {}", i.title, i.message);
    }
    // Applied loads still match the reactions.
    for i in review.items.iter().filter(|i| i.id.starts_with("equilibrium.case.")) {
        assert_eq!(i.status, keystone_session::review::Status::Pass, "{}: {}", i.title, i.message);
    }
    let basis = s.design_basis();
    let text = format!("{basis:?}");
    assert!(text.contains("1 joint constraint(s): ROOF (Body, all DOFs, 3 joints)"), "{text}");
}

#[test]
fn equilibrium_counts_the_net_force_of_unbalanced_constraints() {
    // Two cantilevers of different height tied in UX by an Equal constraint:
    // the pair of constraint forces sits at different heights, so it carries
    // a moment the reactions balance. The review counts it.
    let mut m = Model::new("equal");
    let mat = m.materials.insert(Material::steel("S", 355e6, 490e6));
    let sec = m.sections.insert(FrameSection::new("C", mat, SectionShape::Rectangle { depth: 0.3, width: 0.3 }));
    let mut tops = BTreeSet::new();
    for (x, h) in [(0.0, 3.0), (5.0, 4.5)] {
        let b = m.add_joint([x, 0.0, 0.0]);
        m.joints[b].restraint = restraint::FIXED;
        let t = m.add_joint([x, 0.0, h]);
        m.add_frame(b, t, sec);
        tops.insert(t);
    }
    let (p, _) = m.add_pattern_with_case("LAT", PatternType::Wind, 0.0);
    m.add_joint_load(p, *tops.iter().next().unwrap(), [1.0e4, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let mut s = Session::new(m);
    let eq = JointConstraint { name: "EQ".into(), kind: ConstraintKind::Equal { dofs: [true, false, false, false, false, false] } };
    s.set_joint_constraints(&[(None, eq)]).unwrap();
    let id = s.model.constraints.find("EQ").unwrap();
    s.assign_joint_constraint(&tops, id, ConstraintAssign::Add).unwrap();
    s.analyze().unwrap();
    let review = s.model_review();
    let item = review.items.iter().find(|i| i.id == "equilibrium.case.LAT").expect("equilibrium item");
    assert_eq!(item.status, keystone_session::review::Status::Pass, "{}", item.message);
    assert!(item.message.contains("joint constraints that do not balance"), "{}", item.message);
}

#[test]
fn line_and_area_springs_are_assigned_and_removed() {
    let mut s = portal();
    let beams: BTreeSet<FrameId> = s.model.frames.iter().filter(|(_, f)| s.model.sections.name_of(f.section) == "BEAM").map(|(id, _)| id).collect();
    let free = roof_drift(&mut s);
    assert!(s.assign_line_springs(&beams, Some(LineSpring { stiffness: [-1.0, 0.0, 0.0], global: false })).is_err());
    s.assign_line_springs(&beams, Some(LineSpring { stiffness: [5.0e6, 0.0, 0.0], global: false })).unwrap();
    assert!(beams.iter().all(|f| s.model.frames[*f].line_spring.is_some()));
    // Axial springs along the beams hold the frame back.
    assert!(roof_drift(&mut s).abs() < free.abs());
    // All-zero stiffness removes the spring.
    s.assign_line_springs(&beams, Some(LineSpring::default())).unwrap();
    assert!(beams.iter().all(|f| s.model.frames[*f].line_spring.is_none()));
    assert_eq!(s.assign_line_springs(&beams, None).unwrap(), None);
    assert!(s.assign_area_springs(&BTreeSet::new(), None).is_err());
}
