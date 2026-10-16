//! The model check window: lists deliberate problems, selects the objects of a
//! clicked issue and applies a quick fix. Needs a GPU adapter, so it is ignored:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test issues -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_core::check::{self, CheckOptions, IssueKind, ObjectRef, Severity};
use keystone_core::*;
use std::path::PathBuf;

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

/// A portal frame with a duplicate frame, two coincident joints, a loose joint,
/// a crossing member and a long thin slab.
fn flawed_model() -> Model {
    let mut m = keystone_core::templates::with_legacy_test_combinations(templates::portal_frame_2d(2, 6.0, 2, 3.5));
    let sec = m.sections.first_id().unwrap();
    let f0 = m.frames.first_id().unwrap();
    let (a, b) = (m.frames[f0].joint_i, m.frames[f0].joint_j);
    m.add_frame(b, a, sec); // duplicate
    let p = m.joints[b].position;
    let twin = m.add_joint(p);
    let far = m.add_joint([p[0], p[1], p[2] + 8.0]);
    m.add_frame(twin, far, sec);
    m.add_joint([3.0, 0.0, 12.0]); // loose
    m.add_frame_between([3.0, -1.0, 3.5], [3.0, 1.0, 3.5], sec); // crosses a beam without a joint
    let mat = m.materials.first_id().unwrap();
    let shell = m.shell_sections.insert(properties::shell::ShellSection::new("SLAB", mat, properties::shell::ShellKind::Shell, 0.2));
    let j: Vec<JointId> = [[20.0, 0.0, 0.0], [45.0, 0.0, 0.0], [45.0, 1.0, 0.0], [20.0, 1.0, 0.0]].iter().map(|&q| m.add_joint(q)).collect();
    m.add_area(j, shell);
    m
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_model_check_window() {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut h = Harness::builder()
        .with_size([1440.0, 900.0])
        .with_accessibility_check(false)
        .wgpu()
        .build_eframe(|_cc| KeystoneApp::new(None));
    let model = flawed_model();
    let issues = check::check(&model, &CheckOptions::default());
    let has = |k: IssueKind| issues.iter().any(|i| i.kind == k);
    assert!(has(IssueKind::DuplicateFrames) && has(IssueKind::CoincidentJoints) && has(IssueKind::UnconnectedJoints));
    assert!(has(IssueKind::PoorAspectRatio));
    h.state_mut().state_mut().replace_model(model, None);
    h.run_steps(3);

    h.get_by_label("Analyze").click();
    h.run_steps(2);
    h.get_by_label("Check model…").click();
    h.run_steps(4);
    shot(&mut h, "issues_01_window");

    // Clicking the duplicate-frame issue selects both frames.
    let dup = issues.iter().find(|i| i.kind == IssueKind::DuplicateFrames).unwrap();
    h.get_by_label(&dup.message).click();
    h.run_steps(3);
    {
        let s = h.state().state();
        let frames: Vec<_> = dup.objects.iter().filter_map(|o| if let ObjectRef::Frame(f) = o { Some(*f) } else { None }).collect();
        assert_eq!(s.selection.frames.iter().copied().collect::<Vec<_>>(), frames);
        assert!(s.selection.joints.is_empty());
    }
    shot(&mut h, "issues_02_selected");

    // Collapse the errors to reach the warnings, then pick the loose joint.
    let n_err = issues.iter().filter(|i| i.severity == Severity::Error).count();
    h.get_by_label(&format!("Errors ({n_err})")).click();
    h.run_steps(3);
    shot(&mut h, "issues_02b_warnings");
    let loose = issues.iter().find(|i| i.kind == IssueKind::UnconnectedJoints).unwrap();
    h.get_by_label(&loose.message).click();
    h.run_steps(3);
    assert_eq!(h.state().state().selection.joints.len(), loose.objects.len());
    assert!(h.state().state().selection.frames.is_empty());

    h.get_by_label(&format!("Errors ({n_err})")).click();
    h.run_steps(3);

    // Fix the duplicate frames: one undoable edit.
    let before = h.state().state().model.frames.len();
    h.get_all_by_label("Fix: Delete duplicates").next().expect("fix button").click();
    h.run_steps(3);
    assert_eq!(h.state().state().model.frames.len(), before - 1);
    assert!(h.state().state().can_undo());
    let after = check::check(&h.state().state().model, &CheckOptions::default());
    assert!(!after.iter().any(|i| i.kind == IssueKind::DuplicateFrames));
    assert!(after.iter().any(|i| i.severity == Severity::Warning));
    shot(&mut h, "issues_03_after_fix");
    h.state_mut().state_mut().undo();
    assert_eq!(h.state().state().model.frames.len(), before);
}
