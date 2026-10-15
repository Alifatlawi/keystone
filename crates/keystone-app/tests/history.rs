//! Off-screen screenshots of the History window (View > History…).
//!
//! Needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test history -- --ignored`

use eframe::egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_core::*;
use std::collections::BTreeSet;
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

fn harness() -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    Harness::builder()
        .with_size([1440.0, 900.0])
        .with_accessibility_check(false)
        .wgpu()
        .build_eframe(|_cc| KeystoneApp::new(None))
}

/// Six ordinary modelling steps on the start-up portal frame.
fn make_edits(h: &mut Harness<'_, KeystoneApp>) {
    let s = h.state_mut().state_mut();
    let base: BTreeSet<JointId> =
        s.model.joints.iter().filter(|(_, j)| j.position[2] == 0.0).map(|(id, _)| id).collect();
    s.edit(&format!("Assigned pinned supports to {} joint(s)", base.len()), |m| {
        base.iter().for_each(|&j| m.joints[j].restraint = restraint::PINNED);
    });
    let section = s.model.sections.first_id().unwrap();
    s.edit("Drew frame", |m| {
        m.add_frame_between([0.0, 0.0, 14.0], [18.0, 0.0, 14.0], section);
    });
    let top = s.model.joints.ids().last().unwrap();
    s.edit("Moved 1 joint(s)", |m| m.joints[top].position[2] += 0.5);
    let pattern = s.model.patterns.first_id().unwrap();
    s.edit("Added joint load", |m| m.add_joint_load(pattern, top, [10e3, 0.0, 0.0, 0.0, 0.0, 0.0]));
    let beam = s.model.frames.ids().last().unwrap();
    s.edit("Divided 1 frame(s)", |m| {
        keystone_core::edit_ops::divide_frame(m, beam, 3);
    });
    s.edit("Added joint", |m| {
        m.add_joint([24.0, 0.0, 3.5]);
    });
    let first = s.model.frames.first_id().unwrap();
    s.edit("Deleted 1 object(s)", |m| m.delete_frames(&BTreeSet::from([first])));
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_history_window() {
    let mut h = harness();
    make_edits(&mut h);
    let steps = h.state().state().history().descriptions.len();
    assert!(steps >= 7, "expected at least six undo steps, got {}", steps - 1);

    // The keyboard shortcuts still undo and redo.
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.run_steps(2);
    assert_eq!(h.state().state().history().current, steps - 2);

    h.get_all_by_label("View").next().expect("View menu").click();
    h.run_steps(2);
    h.get_by_label("History…").click();
    h.run_steps(2);
    shot(&mut h, "history_01_window");

    // Clicking an earlier step undoes everything after it.
    h.get_by_label_contains("Drew frame").click();
    h.run_steps(2);
    let info = h.state().state().history();
    assert_eq!(info.descriptions[info.current], "Drew frame");
    assert!(h.state().state().can_redo());
    shot(&mut h, "history_02_jumped_back");

    // And clicking a later one redoes up to it.
    h.get_by_label_contains("Added joint load").click();
    h.run_steps(2);
    let info = h.state().state().history();
    assert_eq!(info.descriptions[info.current], "Added joint load");
}
