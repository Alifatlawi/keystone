//! Joint constraints and distributed springs in the workbench: Define ›
//! Joint constraints…, Assign › Joint › Constraints…, Assign › Frame › Line
//! springs…, Assign › Area › Area springs…, their properties rows and their
//! display (constraint links, spring symbols).
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test constraints_ui -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_app::state::ViewPlane;
use keystone_core::*;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;

fn wait_for_results(h: &mut Harness<'_, KeystoneApp>) {
    for _ in 0..1000 {
        h.step();
        if h.state().state().results.is_some() || h.state().state().job.is_none() && !h.state().state().messages.is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("analysis did not finish");
}

/// The model with rotational and translational line springs on two beams
/// and an area spring under the slab, analysed, the first beam selected.
fn with_spring_results(h: &mut Harness<'_, KeystoneApp>) -> FrameId {
    let beam = {
        let s = h.state_mut().state_mut();
        let beams: BTreeSet<FrameId> = s.model.frames.iter().filter(|(_, f)| s.model.sections.name_of(f.section) == "BEAM").map(|(id, _)| id).take(2).collect();
        let mut spring = LineSpring::new([0.0, 2.0e7, 1.0e7], false);
        spring.rotation[0] = 5.0e5;
        let r = s.session.assign_line_springs(&beams, Some(spring));
        s.apply(r);
        let a: BTreeSet<AreaId> = s.model.areas.ids().collect();
        let r = s.session.assign_area_springs(&a, Some(AreaSpring { normal: 5.0e7, in_plane: 1.0e6 }));
        s.apply(r);
        s.selection.clear();
        let f = *beams.iter().next().unwrap();
        s.selection.frames.insert(f);
        f
    };
    execute(h, Cmd::Run);
    wait_for_results(h);
    assert!(h.state().state().results.is_some(), "analysis failed: {:?}", h.state().state().messages);
    h.state_mut().state_mut().show_messages = false;
    h.run_steps(3);
    beam
}

fn out_dir() -> PathBuf {
    std::env::var("KEYSTONE_UI_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-shots"))
}

fn shot(h: &mut Harness<'_, KeystoneApp>, name: &str) {
    h.run_steps(4);
    let img = h.render().expect("render failed");
    img.save(out_dir().join(format!("{name}.png"))).expect("save failed");
}

fn harness(m: Model, gpu: bool) -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
    let b = if gpu { b.wgpu() } else { b };
    let mut h = b.build_eframe(|_cc| KeystoneApp::new(None));
    h.state_mut().state_mut().replace_model(m, None);
    h.run_steps(3);
    h
}

fn execute(h: &mut Harness<'_, KeystoneApp>, cmd: Cmd) {
    let ctx = h.ctx.clone();
    let c = command(cmd);
    assert!(!c.is_planned(), "{cmd:?} is still planned");
    assert!(c.is_enabled(h.state().state()), "{cmd:?} is disabled");
    (c.execute.expect("implemented"))(h.state_mut(), &ctx);
    h.run_steps(3);
}

/// A one-storey 2 × 1 bay frame with a slab panel.
fn model() -> Model {
    let mut m = keystone_core::templates::with_legacy_test_combinations(templates::space_frame(2, 6.0, 1, 5.0, 1, 3.5));
    let mat = m.materials.ids().next().unwrap();
    let slab = m.shell_sections.insert(ShellSection::new("SLAB", mat, ShellKind::Shell, 0.2));
    let corners: Vec<JointId> = [[0.0, 0.0], [6.0, 0.0], [6.0, 5.0], [0.0, 5.0]].iter().map(|p| m.joint_at([p[0], p[1], 3.5], 1e-6).unwrap()).collect();
    m.add_area(corners, slab);
    m
}

fn roof(h: &Harness<'_, KeystoneApp>) -> BTreeSet<JointId> {
    let m = &h.state().state().model;
    [[6.0, 0.0], [12.0, 0.0]].iter().map(|p| m.joint_at([p[0], p[1], 3.5], 1e-6).unwrap()).collect()
}

#[test]
fn define_and_assign_constraints_and_springs() {
    let mut h = harness(model(), false);
    // Define › Joint constraints…: add a body constraint.
    execute(&mut h, Cmd::JointConstraints);
    h.get_by_label("+ Body").click();
    h.run_steps(2);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    let id = h.state().state().model.constraints.find("B1").expect("B1 defined");
    assert_eq!(h.state().state().model.constraints[id].kind, ConstraintKind::Body { dofs: [true; 6] });
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    // Assign › Joint › Constraints…: two roof joints join it.
    let joints = roof(&h);
    h.state_mut().state_mut().selection.joints = joints.clone();
    execute(&mut h, Cmd::AssignConstraints);
    h.get_by_label("Add to it").click();
    h.run_steps(3);
    assert_eq!(h.state().state().model.constraint_joints(id).into_iter().collect::<BTreeSet<_>>(), joints);
    h.get_by_label("Close").click();
    h.run_steps(2);
    // Line springs: the dialog starts from the frame's spring; "Remove springs" removes it.
    let beam = {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        let f = s.model.frames.iter().find(|(_, f)| s.model.sections.name_of(f.section) == "BEAM").map(|(id, _)| id).unwrap();
        let r = s.session.assign_line_springs(&BTreeSet::from([f]), Some(LineSpring::new([0.0, 2.0e7, 0.0], false)));
        s.apply(r);
        s.selection.frames.insert(f);
        f
    };
    execute(&mut h, Cmd::LineSprings);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    assert!(h.state().state().model.frames[beam].line_spring.is_some());
    h.get_by_label("Remove springs").click();
    h.run_steps(3);
    assert!(h.state().state().model.frames[beam].line_spring.is_none());
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    // Area springs the same way.
    let area = {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        let a = s.model.areas.ids().next().unwrap();
        let r = s.session.assign_area_springs(&BTreeSet::from([a]), Some(AreaSpring { normal: 5.0e7, in_plane: 0.0 }));
        s.apply(r);
        s.selection.areas.insert(a);
        a
    };
    execute(&mut h, Cmd::AreaSprings);
    h.get_by_label("Remove springs").click();
    h.run_steps(3);
    assert!(h.state().state().model.areas[area].springs.is_none());
    // The commands need a selection of their kind.
    h.state_mut().state_mut().selection.clear();
    for cmd in [Cmd::AssignConstraints, Cmd::LineSprings, Cmd::AreaSprings] {
        assert!(!command(cmd).is_enabled(h.state().state()), "{cmd:?}");
    }
    // The model analyses with the constraint (constraint forces in the results).
    let r = h.state_mut().state_mut().session.analyze().expect("analysis");
    let has_forces = r.cases.values().any(|c| matches!(c, keystone_solver::CaseResult::Static(s) if !s.constraint_forces.is_empty()));
    assert!(has_forces);
}

#[test]
fn automatic_axes_rotational_springs_and_spring_results() {
    let mut h = harness(model(), false);
    // A new diaphragm finds its axis from its joints.
    execute(&mut h, Cmd::JointConstraints);
    h.get_by_label("+ Diaphragm").click();
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(3);
    let id = h.state().state().model.constraints.find("D1").expect("D1 defined");
    assert_eq!(h.state().state().model.constraints[id].kind, ConstraintKind::Diaphragm { axis: ConstraintAxis::Auto });
    // The line springs window has the rotational springs.
    let beam = {
        let s = h.state_mut().state_mut();
        let f = s.model.frames.iter().find(|(_, f)| s.model.sections.name_of(f.section) == "BEAM").map(|(id, _)| id).unwrap();
        s.selection.frames.insert(f);
        f
    };
    execute(&mut h, Cmd::LineSprings);
    h.get_by_label("Rotational, per unit length");
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    assert!(h.state().state().model.frames[beam].line_spring.is_none());
    // After the analysis the inspector shows the spring forces of the beam.
    let beam = with_spring_results(&mut h);
    let s = h.state().state();
    let res = s.results.as_ref().unwrap();
    let st = res.cases.values().find_map(|c| match c {
        keystone_solver::CaseResult::Static(st) if st.line_springs.contains_key(&beam) => Some(st),
        _ => None,
    });
    assert!(st.is_some_and(|st| !st.area_springs.is_empty()));
    h.get_by_label_contains("Line spring forces per length (");
    h.get_by_label_contains("Spring resultant (");
    let tables = keystone_io::tables::results::all_tables(&s.model, res, &s.units());
    for name in ["Line spring forces", "Area spring forces", "Spring resultants"] {
        assert!(tables.iter().any(|t| t.name == name && !t.rows.is_empty()), "{name}");
    }
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_spring_results() {
    let mut h = harness(model(), true);
    h.get_by_label("One window").click();
    h.run_steps(2);
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.fit_requested = true;
    }
    with_spring_results(&mut h);
    shot(&mut h, "constraints_06_spring_results");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_constraints_and_springs() {
    let mut h = harness(model(), true);
    h.get_by_label("One window").click();
    h.run_steps(2);
    {
        let s = h.state_mut().state_mut();
        let body = JointConstraint { name: "B1".into(), kind: ConstraintKind::Body { dofs: [true; 6] } };
        let weld = JointConstraint { name: "W1".into(), kind: ConstraintKind::Weld { dofs: [true; 6], tolerance: 0.001 } };
        let r = s.session.set_joint_constraints(&[(None, body), (None, weld)]);
        s.apply(r);
        let id = s.model.constraints.find("B1").unwrap();
        let joints: BTreeSet<JointId> = [[6.0, 0.0], [12.0, 0.0]].iter().map(|p| s.model.joint_at([p[0], p[1], 3.5], 1e-6).unwrap()).collect();
        let r = s.session.assign_joint_constraint(&joints, id, keystone_session::ConstraintAssign::Add);
        s.apply(r);
        let beams: BTreeSet<FrameId> = s.model.frames.iter().filter(|(_, f)| s.model.sections.name_of(f.section) == "BEAM").map(|(id, _)| id).take(2).collect();
        let r = s.session.assign_line_springs(&beams, Some(LineSpring::new([0.0, 2.0e7, 1.0e7], false)));
        s.apply(r);
        let a: BTreeSet<AreaId> = s.model.areas.ids().collect();
        let r = s.session.assign_area_springs(&a, Some(AreaSpring { normal: 5.0e7, in_plane: 1.0e6 }));
        s.apply(r);
        s.view = ViewPlane::ThreeD;
        s.fit_requested = true;
        s.selection.joints = joints;
    }
    shot(&mut h, "constraints_01_model");
    execute(&mut h, Cmd::JointConstraints);
    shot(&mut h, "constraints_02_define");
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    execute(&mut h, Cmd::AssignConstraints);
    shot(&mut h, "constraints_03_assign");
    h.get_by_label("Close").click();
    h.run_steps(2);
    {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        let f = s.model.frames.iter().find(|(_, f)| f.line_spring.is_some()).map(|(id, _)| id).unwrap();
        s.selection.frames.insert(f);
    }
    execute(&mut h, Cmd::LineSprings);
    shot(&mut h, "constraints_04_line_springs");
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        let a = s.model.areas.ids().next().unwrap();
        s.selection.areas.insert(a);
    }
    execute(&mut h, Cmd::AreaSprings);
    shot(&mut h, "constraints_05_area_springs");
}
