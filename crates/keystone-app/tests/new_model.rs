//! File › New model: creating a new model replaces the one on screen, with or
//! without unsaved changes, and keeps the units chosen in the window.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_core::*;
use std::path::PathBuf;

fn building_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/building.ksm")
}

fn harness() -> Harness<'static, KeystoneApp> {
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
    let mut h = b.build_eframe(|_cc| KeystoneApp::new(Some(building_path())));
    h.run_steps(5);
    h
}

fn new_model_window(h: &mut Harness<'_, KeystoneApp>) {
    let ctx = h.ctx.clone();
    let c = command(Cmd::New);
    (c.execute.expect("implemented"))(h.state_mut(), &ctx);
    h.run_steps(3);
}

fn create_grid_only(h: &mut Harness<'_, KeystoneApp>) {
    h.get_by_label("Grid only").click();
    h.run_steps(2);
    h.get_by_label("Create").click();
    h.run_steps(4);
}

#[test]
fn new_grid_replaces_the_opened_model() {
    let mut h = harness();
    assert!(h.state().state().model.frames.len() > 50, "the example building is open");
    new_model_window(&mut h);
    create_grid_only(&mut h);
    let s = h.state().state();
    assert_eq!(s.model.frames.len(), 0, "a grid-only model has no frames");
    assert_eq!(s.model.joints.len(), 0, "a grid-only model has no joints");
    assert!(s.path.is_none(), "a new model has no file yet");
}

#[test]
fn new_grid_after_edits_asks_and_replaces_on_discard() {
    let mut h = harness();
    {
        let s = h.state_mut().state_mut();
        s.edit("Move joint", |m| {
            let j = m.joints.ids().next().unwrap();
            m.joints[j].position[0] += 0.1;
        });
        assert!(s.dirty);
    }
    h.run_steps(2);
    new_model_window(&mut h);
    create_grid_only(&mut h);
    h.get_by_label("Discard").click();
    h.run_steps(4);
    let s = h.state().state();
    assert_eq!(s.model.frames.len(), 0);
    assert!(!s.dirty);
}

#[test]
fn starting_without_a_file_is_empty_and_opens_the_new_model_window() {
    // No recovery files from other runs may interfere.
    let dir = std::env::temp_dir().join(format!("keystone-new-model-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // SAFETY: set before the app starts; this test file runs no other thread that reads it.
    unsafe { std::env::set_var("KEYSTONE_RECOVERY_DIR", &dir) };
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
    let mut h = b.build_eframe(|_cc| KeystoneApp::with_recovery(None));
    h.run_steps(5);
    {
        let s = h.state().state();
        assert_eq!(s.model.joints.len(), 0, "no example model at start");
        assert_eq!(s.model.frames.len(), 0);
        assert!(!s.dirty);
    }
    // The New model window is open with "Grid only" chosen; creating gives an empty grid.
    h.get_by_label("Create").click();
    h.run_steps(4);
    let s = h.state().state();
    assert_eq!(s.model.frames.len(), 0);
    assert!(!s.model.grid.x.is_empty(), "the grid-only template has grid lines");
    let _ = std::fs::remove_dir_all(&dir);
}
