//! Properties panel: single and multi-selection editing with "varies".
//!
//! Needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test properties -- --ignored`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_core::*;
use std::path::PathBuf;
use std::sync::Arc;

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

fn harness(m: Model) -> Harness<'static, KeystoneApp> {
    harness_sized(m, 900.0)
}

fn harness_sized(m: Model, height: f32) -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut h = Harness::builder().with_size([1440.0, height]).with_accessibility_check(false).wgpu().build_eframe(|_cc| KeystoneApp::new(None));
    h.state_mut().state_mut().replace_model(m, None);
    h.run_steps(3);
    h
}

fn frame_ids(h: &Harness<'_, KeystoneApp>) -> Vec<FrameId> {
    h.state().state().model.frames.iter().map(|(i, _)| i).collect()
}

fn angles(h: &Harness<'_, KeystoneApp>) -> Vec<f64> {
    h.state().state().model.frames.values().map(|f| f.angle).collect()
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn properties_single_frame() {
    let mut h = harness(keystone_core::templates::with_legacy_test_combinations(templates::portal_frame_2d(2, 6.0, 2, 3.5)));
    let ids = frame_ids(&h);
    h.state_mut().state_mut().selection.frames.insert(ids[0]);
    h.run_steps(3);
    h.get_by_label("Properties");
    h.get_by_label("Assign tools");
    shot(&mut h, "props_01_single_frame");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn properties_multi_frame_varies_and_edit() {
    let mut h = harness(keystone_core::templates::with_legacy_test_combinations(templates::portal_frame_2d(2, 6.0, 2, 3.5)));
    let ids = frame_ids(&h);
    {
        let s = h.state_mut().state_mut();
        s.edit("test", |m| m.frames.get_mut(ids[0]).unwrap().angle = 45.0);
        s.selection.frames = ids.iter().copied().collect();
    }
    h.run_steps(3);
    shot(&mut h, "props_02_multi_frame_varies");

    // Editing a shared field (offset I) applies to every selected frame in one undo step.
    let before = angles(&h);
    h.get_by_label("Offset I (m)").focus();
    h.run_steps(2);
    h.get_by_label("Offset I (m)").type_text("0.25");
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    {
        let s = h.state().state();
        assert!(s.model.frames.values().all(|f| (f.offsets.i - 0.25).abs() < 1e-12), "offset not applied to all");
        assert_eq!(angles(&h), before, "other properties untouched");
    }
    shot(&mut h, "props_03_multi_frame_edited");

    h.state_mut().state_mut().undo();
    h.run_steps(3);
    assert!(h.state().state().model.frames.values().all(|f| f.offsets.i == 0.0), "undo restores all in one step");
    assert_eq!(angles(&h), before);

    // Editing the varying field makes everything equal.
    h.get_by_label("Angle (deg)").focus();
    h.run_steps(2);
    h.get_by_label("Angle (deg)").type_text("10");
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert!(angles(&h).iter().all(|&a| a == 10.0));
    shot(&mut h, "props_04_varies_resolved");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn properties_mixed_selection_with_results() {
    let mut h = harness_sized(keystone_core::templates::with_legacy_test_combinations(templates::slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2)), 1500.0);
    {
        let s = h.state_mut().state_mut();
        let res = keystone_solver::analyze(&s.model).expect("analysis");
        s.results = Some(Arc::new(res));
        s.select_all();
        let first = s.model.joints.iter().find(|(_, j)| !j.is_supported()).map(|(i, _)| i).unwrap();
        s.selection.joints = [first].into();
        s.selection.frames = s.selection.frames.iter().copied().take(3).collect();
        s.selection.areas = s.selection.areas.iter().copied().take(2).collect();
        let support = s.model.joints.iter().find(|(_, j)| j.restraint.iter().any(|&r| r)).map(|(i, _)| i).unwrap();
        s.selection.joints.insert(support);
    }
    h.run_steps(3);
    shot(&mut h, "props_05_mixed_with_results");
    {
        let s = h.state_mut().state_mut();
        let j = s.model.joints.iter().find(|(_, j)| j.position[2] > 6.0).map(|(i, _)| i).unwrap();
        s.selection.joints = [j].into();
        s.selection.frames.clear();
        s.selection.areas.clear();
    }
    h.run_steps(3);
    shot(&mut h, "props_06_single_joint_results");
}
