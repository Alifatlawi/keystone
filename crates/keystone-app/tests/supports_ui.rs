//! Assign › Supports… and Assign › Releases… (T-G): quick types assign to
//! the selection, the type windows list types with counts, an unstable
//! release type opens the messages window with the cause and the fix, the
//! navigator lists the types, and the property modifier and shell section
//! windows offer the cracked-stiffness presets.
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test supports_ui -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_core::*;
use std::path::PathBuf;

fn out_dir() -> PathBuf {
    std::env::var("KEYSTONE_UI_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-shots"))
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
    assert!(c.is_enabled(h.state().state()), "{cmd:?} is disabled");
    (c.execute.expect("implemented"))(h.state_mut(), &ctx);
    h.run_steps(3);
}

fn click(h: &mut Harness<'_, KeystoneApp>, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
}

fn model() -> Model {
    templates::portal_frame_2d(2, 6.0, 1, 3.5)
}

fn bases(m: &Model) -> Vec<JointId> {
    m.joints.iter().filter(|(_, j)| j.position[2] == 0.0).map(|(id, _)| id).collect()
}

fn beams(m: &Model) -> Vec<FrameId> {
    m.frames.iter().filter(|(_, f)| m.sections.name_of(f.section) == "BEAM").map(|(id, _)| id).collect()
}

#[test]
fn quick_support_types_assign_to_the_selection() {
    let mut h = harness(model(), false);
    let joints = bases(&h.state().state().model);
    h.state_mut().state_mut().selection.joints.extend(joints.iter().copied());
    execute(&mut h, Cmd::Supports);
    click(&mut h, "Roller in X");
    let m = &h.state().state().model;
    let id = m.support_types.find("Roller in X").expect("type created");
    for &j in &joints {
        assert_eq!(m.joints[j].restraint, [false, true, true, false, false, false]);
        assert_eq!(m.support_type_of(j), Some(id));
    }
    // The menu's quick command does the same in one step, and undo restores.
    execute(&mut h, Cmd::SupportFixed);
    assert!(joints.iter().all(|&j| h.state().state().model.joints[j].restraint == restraint::FIXED));
    execute(&mut h, Cmd::Undo);
    assert!(joints.iter().all(|&j| h.state().state().model.joints[j].restraint == [false, true, true, false, false, false]));
    // The navigator shows the types; a type stands for its joints.
    use keystone_app::panels::navigator::{Class, Entry, Item, objects};
    let m = &h.state().state().model;
    assert!(Class::SupportTypes.is_shown(m));
    let sel = objects(m, Entry::Item(Item::SupportType(id)));
    assert_eq!(sel.joints.len(), joints.len());
}

#[test]
fn unstable_release_type_opens_the_messages() {
    let mut h = harness(model(), false);
    let frames = beams(&h.state().state().model);
    h.state_mut().state_mut().selection.frames.extend(frames.iter().copied());
    execute(&mut h, Cmd::Releases);
    click(&mut h, "Truss bar");
    let m = &h.state().state().model;
    let truss = m.release_types.find("Truss bar").expect("type");
    assert!(frames.iter().all(|&f| m.release_type_of(f) == Some(truss)));
    assert!(!h.state().state().show_messages, "a truss bar is stable");
    // Release torsion at end j too: unstable, the window says why.
    let s = h.state_mut().state_mut();
    let mut t = s.model.release_types[truss].clone();
    t.releases.j[3] = true;
    let r = s.session.edit_release_type(truss, t).unwrap();
    assert_eq!(r.1.len(), 1);
    let r = s.session.assign_release_type(&frames.iter().copied().collect(), truss).unwrap();
    s.messages = r.1;
    s.show_messages = true;
    h.run_steps(3);
    h.get_by_label_contains("torsion T is released at both ends");
}

#[test]
fn cracked_stiffness_presets_fill_the_modifiers() {
    let mut h = harness(model(), false);
    let frames = beams(&h.state().state().model);
    h.state_mut().state_mut().selection.frames.extend(frames.iter().copied());
    execute(&mut h, Cmd::PropertyModifiers);
    // The frames column comes first (the areas column has its own box).
    h.get_all_by_label("Cracked stiffness preset…").next().expect("preset box").click();
    h.run_steps(3);
    click(&mut h, "Beams, cracked 0.35 Ig (ACI 318-19 Table 6.6.3.1.1(a))");
    click(&mut h, "Apply");
    let m = &h.state().state().model;
    for &f in &frames {
        let md = m.frames[f].modifiers.expect("assigned");
        assert_eq!((md.i22, md.i33, md.area, md.torsion), (0.35, 0.35, 1.0, 1.0));
    }
}

#[test]
#[ignore = "needs a GPU adapter; writes screenshots"]
fn supports_and_releases_screenshots() {
    let mut h = harness(model(), true);
    let joints = bases(&h.state().state().model);
    h.state_mut().state_mut().selection.joints.extend(joints.iter().copied());
    execute(&mut h, Cmd::Supports);
    click(&mut h, "Pinned");
    h.run_steps(4);
    h.render().expect("render").save(out_dir().join("supports_dialog.png")).unwrap();
    let mut h = harness(model(), true);
    let frames = beams(&h.state().state().model);
    h.state_mut().state_mut().selection.frames.extend(frames.iter().copied());
    execute(&mut h, Cmd::Releases);
    click(&mut h, "Pinned at end (j)");
    h.run_steps(4);
    h.render().expect("render").save(out_dir().join("releases_dialog.png")).unwrap();
}
