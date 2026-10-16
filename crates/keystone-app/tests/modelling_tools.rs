//! Modelling tools in the workbench: Draw › Quick draw (frames, braces,
//! secondary beams, areas), Assign › Insertion point / Property modifiers /
//! Frame and joint local axes, and the Edit tools (disconnect, connect, add
//! point to area edge, align, trim/extend, change labels).
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test modelling_tools -- --ignored`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_app::state::{DisplayMode, QuickKind, Tool, ViewPlane};
use keystone_core::edit::quick_draw::BraceKind;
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

fn screen(h: &Harness<'_, KeystoneApp>, p: [f64; 3]) -> egui::Pos2 {
    let s = h.state().state();
    s.camera.project(s.viewport_rect, p)
}

fn click(h: &mut Harness<'_, KeystoneApp>, pos: egui::Pos2) {
    h.hover_at(pos);
    h.step();
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.step();
    }
    h.step();
}

fn steps(h: &Harness<'_, KeystoneApp>) -> usize {
    h.state().state().history().descriptions.len()
}

/// One window showing the XZ elevation at y = 0 of a 2 × 1 bay, 2-storey frame.
fn elevation(gpu: bool) -> Harness<'static, KeystoneApp> {
    let mut h = harness(keystone_core::templates::with_legacy_test_combinations(templates::space_frame(2, 6.0, 1, 5.0, 2, 3.5)), gpu);
    h.get_by_label("One window").click();
    h.run_steps(2);
    let s = h.state_mut().state_mut();
    s.view = ViewPlane::ElevationXZ(0);
    s.fit_requested = true;
    h.run_steps(3);
    h
}

#[test]
fn quick_draw_braces_and_beams_by_clicking() {
    let mut h = elevation(false);
    execute(&mut h, Cmd::QuickBraces);
    assert_eq!(h.state().state().tool, Tool::QuickDraw);
    assert_eq!(h.state().state().quick.kind, QuickKind::Braces);
    let n = h.state().state().model.frames.len();
    let before = steps(&h);
    // Chevron in the left bay of the first storey.
    h.state_mut().state_mut().quick.brace = BraceKind::InvertedV;
    let p = screen(&h, [3.0, 0.0, 1.5]);
    click(&mut h, p);
    let s = h.state().state();
    assert_eq!(s.model.frames.len(), n + 2, "{}", s.status);
    assert_eq!(steps(&h), before + 1);
    assert!(s.model.joint_at([3.0, 0.0, 3.5], 1e-6).is_some(), "apex at the beam's midpoint");
    // The same cell again: nothing new.
    click(&mut h, p);
    assert_eq!(h.state().state().model.frames.len(), n + 2);
    // A frame on a grid line: the roof beam exists; a new column line in the
    // middle of the right bay is not a grid line, so nothing is drawn there.
    execute(&mut h, Cmd::QuickFrames);
    let p = screen(&h, [9.0, 0.0, 7.0]);
    click(&mut h, p);
    assert_eq!(h.state().state().model.frames.len(), n + 2);
    // Secondary beams in the plan of the first floor.
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::Plan(1);
        s.fit_requested = true;
    }
    h.run_steps(3);
    execute(&mut h, Cmd::QuickBeams);
    h.state_mut().state_mut().quick.beams = 3;
    let p = screen(&h, [3.0, 2.5, 3.5]);
    click(&mut h, p);
    assert_eq!(h.state().state().model.frames.len(), n + 5, "{}", h.state().state().status);
    // Areas need a shell section: refused, nothing drawn.
    execute(&mut h, Cmd::QuickAreas);
    let p = screen(&h, [9.0, 2.5, 3.5]);
    click(&mut h, p);
    assert!(h.state().state().model.areas.is_empty());
}

#[test]
fn edit_and_assign_commands() {
    let mut h = harness(keystone_core::templates::with_legacy_test_combinations(templates::portal_frame_2d(2, 6.0, 2, 3.5)), false);
    let shared = h.state().state().model.joint_at([6.0, 0.0, 3.5], 1e-6).unwrap();
    h.state_mut().state_mut().selection.joints.insert(shared);
    let joints = h.state().state().model.joints.len();
    execute(&mut h, Cmd::Disconnect);
    assert_eq!(h.state().state().model.joints.len(), joints + 3);
    let at: Vec<JointId> =
        h.state().state().model.joints.iter().filter(|(_, j)| j.position == [6.0, 0.0, 3.5]).map(|(id, _)| id).collect();
    h.state_mut().state_mut().selection.joints.extend(at);
    execute(&mut h, Cmd::Connect);
    assert_eq!(h.state().state().model.joints.len(), joints);
    // The assign windows open with a frame or joint selected.
    let f = h.state().state().model.frames.ids().next().unwrap();
    h.state_mut().state_mut().selection.frames.insert(f);
    for cmd in [Cmd::InsertionPoint, Cmd::PropertyModifiers, Cmd::FrameLocalAxes, Cmd::JointLocalAxes, Cmd::AlignJoints, Cmd::ChangeLabels] {
        execute(&mut h, cmd);
    }
    for title in ["Insertion point", "Property modifiers", "Frame local axes", "Joint local axes", "Align joints", "Change labels"] {
        assert!(h.query_all_by_label(title).next().is_some(), "{title} window");
    }
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_modelling_tools() {
    let mut h = elevation(true);
    // Quick draw braces: the preview under the pointer.
    execute(&mut h, Cmd::QuickBraces);
    let p = screen(&h, [9.0, 0.0, 5.0]);
    h.hover_at(p);
    h.run_steps(3);
    shot(&mut h, "modelling_01_quick_braces_hover");
    click(&mut h, p);
    h.state_mut().state_mut().quick.brace = BraceKind::V;
    let p = screen(&h, [3.0, 0.0, 5.0]);
    click(&mut h, p);
    shot(&mut h, "modelling_02_braces_drawn");

    // Top-of-steel beams in the solid view, with the insertion point window.
    {
        let s = h.state_mut().state_mut();
        s.tool = Tool::Select;
        let beam = s.model.sections.find("BEAM").unwrap();
        s.selection.frames = s.model.frames.iter().filter(|(_, f)| f.section == beam).map(|(id, _)| id).collect();
        s.display_mode = DisplayMode::Extruded;
    }
    execute(&mut h, Cmd::InsertionPoint);
    h.get_by_label("8").click();
    h.run_steps(2);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    assert!(h.state().state().model.frames.values().any(|f| f.insertion.cardinal == CardinalPoint::TopCenter));
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        let default = keystone_app::viewport::camera::Camera::default();
        s.camera.yaw = default.yaw;
        s.camera.pitch = default.pitch;
        s.fit_requested = true;
    }
    shot(&mut h, "modelling_03_insertion_point");
    h.get_by_label("Cancel").click();
    h.run_steps(2);

    // Property modifiers on the beams (cracked section), shown in the properties panel.
    {
        let s = h.state_mut().state_mut();
        let beams = s.selection.frames.clone();
        let r = s.session.assign_frame_modifiers(&beams, Some(PropertyModifiers { i33: 0.35, ..Default::default() }));
        s.apply(r);
    }
    execute(&mut h, Cmd::PropertyModifiers);
    shot(&mut h, "modelling_04_property_modifiers");
    h.get_by_label("Cancel").click();
    h.run_steps(2);

    // Joint local axes of a support.
    {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        let j = s.model.joint_at([0.0, 0.0, 0.0], 1e-6).unwrap();
        s.selection.joints.insert(j);
    }
    execute(&mut h, Cmd::JointLocalAxes);
    shot(&mut h, "modelling_05_joint_axes");
    h.get_by_label("Cancel").click();
    h.run_steps(2);

    // Change labels of the beams.
    {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        let beam = s.model.sections.find("BEAM").unwrap();
        s.selection.frames = s.model.frames.iter().filter(|(_, f)| f.section == beam).map(|(id, _)| id).collect();
    }
    execute(&mut h, Cmd::ChangeLabels);
    shot(&mut h, "modelling_06_change_labels");
}
