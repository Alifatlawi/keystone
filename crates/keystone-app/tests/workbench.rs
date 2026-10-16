//! The familiar workbench: tiled model windows, menus, toolbars, editing
//! dialogs, the information window, the status bar and fly-through. Drives the
//! real application off-screen and saves a screenshot of each step.
//!
//! Needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test workbench -- --ignored`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use keystone_app::KeystoneApp;
use keystone_app::layout::menus::MENUS;
use keystone_app::layout::windows::WindowArrangement;
use keystone_app::state::{DisplayMode, ViewPlane};
use keystone_app::viewport::Picked;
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

fn harness() -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    Harness::builder().with_size([1440.0, 900.0]).with_accessibility_check(false).wgpu().build_eframe(|_cc| KeystoneApp::new(None))
}

fn slab_building() -> Model {
    keystone_core::templates::with_legacy_test_combinations(templates::slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2))
}

fn load(h: &mut Harness<'_, KeystoneApp>, m: Model) {
    h.state_mut().state_mut().replace_model(m, None);
    h.run_steps(3);
}

fn click(h: &mut Harness<'_, KeystoneApp>, pos: egui::Pos2, button: egui::PointerButton) {
    h.hover_at(pos);
    h.step();
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() });
        h.step();
    }
}

/// Screen position of the midpoint of frame `f` in the active window.
fn frame_mid(h: &Harness<'_, KeystoneApp>, f: FrameId) -> egui::Pos2 {
    let s = h.state().state();
    let (a, b) = s.model.frame_endpoints(f);
    s.camera.project(s.viewport_rect, [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0])
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_workbench_windows_and_menus() {
    let mut h = harness();
    load(&mut h, slab_building());
    {
        let app = h.state();
        let w = app.windows();
        assert_eq!(w.arrangement, WindowArrangement::TwoVertical);
        assert_eq!(w.views(app.state()), vec![ViewPlane::ThreeD, ViewPlane::Plan(2)]);
        assert_eq!(w.modes(app.state()), vec![DisplayMode::Extruded; 2]);
        assert_eq!(w.title(app.state(), 1), "Plan  Z = 7 m");
        assert_eq!(app.gpu_window_count(), 2);
    }
    shot(&mut h, "wb_01_default_two_windows");

    // Drawing works in the window under the pointer: draw a frame in the plan
    // (the inactive window); the first click activates it.
    h.get_by_label("Frame").click();
    h.run_steps(2);
    let frames_before = h.state().state().model.frames.len();
    let (cam, rect) = {
        let w = &h.state().windows().windows[1];
        (w.camera, w.rect)
    };
    click(&mut h, cam.project(rect, [0.0, 0.0, 7.0]), egui::PointerButton::Primary);
    assert_eq!(h.state().windows().active, 1, "the click did not activate the plan window");
    let p = {
        let s = h.state().state();
        s.camera.project(s.viewport_rect, [6.0, 5.0, 7.0])
    };
    click(&mut h, p, egui::PointerButton::Primary);
    assert_eq!(h.state().state().model.frames.len(), frames_before + 1, "no frame drawn in the plan window");
    // Right-click ends the chain, Ctrl/Cmd+Z removes the frame again.
    click(&mut h, p, egui::PointerButton::Secondary);
    assert_eq!(h.state().state().draw_from, None);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    assert_eq!(h.state().state().model.frames.len(), frames_before);
    h.get_by_label("Select").click();
    h.run_steps(2);

    // The splitter between the windows can be dragged.
    let (left, right) = (h.state().windows().windows[0].rect, h.state().state().viewport_rect);
    let from = egui::pos2((left.right() + right.left()) / 2.0, right.center().y);
    h.hover_at(from);
    h.step();
    h.event(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
    h.step();
    for k in 1..=5 {
        h.hover_at(from + egui::vec2(20.0 * k as f32, 0.0));
        h.step();
    }
    h.event(egui::Event::PointerButton { pos: from + egui::vec2(100.0, 0.0), button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
    h.step();
    h.remove_cursor();
    let split = h.state().windows().split[0];
    assert!(split > 0.55, "splitter did not move ({split})");
    h.state_mut().windows_mut().0.split[0] = 0.5;
    h.run_steps(2);

    // Four windows; pressing in the elevation window activates it.
    h.get_by_label("Four windows").click();
    h.run_steps(3);
    assert_eq!(h.state().windows().len(), 4);
    assert_eq!(h.state().gpu_window_count(), 4);
    let r = h.state().windows().windows[2].rect;
    click(&mut h, r.center() + egui::vec2(0.0, r.height() * 0.4), egui::PointerButton::Primary);
    assert_eq!(h.state().windows().active, 2);
    assert_eq!(h.state().state().view, ViewPlane::ElevationXZ(0));
    // Toolbar view buttons act on the active window only.
    h.get_by_label("YZ").click();
    h.run_steps(2);
    let views = h.state().windows().views(h.state().state());
    assert_eq!(views, vec![ViewPlane::ThreeD, ViewPlane::Plan(2), ViewPlane::ElevationYZ(0), ViewPlane::ElevationYZ(0)]);
    h.get_by_label("XZ").click();
    h.run_steps(2);
    // Window 4 in wireframe from its own title bar.
    h.get_by_label("Wireframe (window 4)").click();
    h.run_steps(2);
    assert_eq!(h.state().windows().modes(h.state().state())[3], DisplayMode::Wireframe);
    shot(&mut h, "wb_02_four_windows");

    // Maximise and restore.
    h.get_by_label("Show only this window (1)").click();
    h.run_steps(3);
    assert!(h.state().windows().maximised);
    assert_eq!(h.state().windows().active, 0);
    shot(&mut h, "wb_03_maximised");
    h.get_by_label("Restore the tiled windows (1)").click();
    h.run_steps(2);
    // Close window 4: its GPU target is released.
    h.get_by_label("Close window 4").click();
    h.run_steps(3);
    assert_eq!(h.state().windows().len(), 3);
    assert_eq!(h.state().gpu_window_count(), 3);
    h.get_by_label("Two windows").click();
    h.run_steps(3);
    assert_eq!(h.state().gpu_window_count(), 2);

    // Every top-level menu.
    for (k, (title, _)) in MENUS.iter().enumerate() {
        let label = if *title == "Select" { "Select menu" } else { title };
        // The menu bar comes first ("Display" is also a heading in the explorer).
        h.get_all_by_label(label).next().expect("menu").click();
        shot(&mut h, &format!("wb_menu_{:02}_{}", k + 1, title.to_lowercase()));
        h.get_all_by_label(label).next().expect("menu").click();
        h.run_steps(2);
    }
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_workbench_replicate() {
    let mut h = harness();
    load(&mut h, slab_building());
    // The top storey: columns from 3.5 m to 7 m, roof beams and roof slabs.
    let (frames, areas, before) = {
        let m = &h.state().state().model;
        let top = |p: [f64; 3]| p[2] >= 3.5 - 1e-6;
        let frames: Vec<FrameId> = m.frames.ids().filter(|&f| {
            let (a, b) = m.frame_endpoints(f);
            top(a) && top(b) && a[2].max(b[2]) > 7.0 - 1e-6
        }).collect();
        let areas: Vec<AreaId> = m.areas.ids().filter(|&a| m.area_points(a).iter().all(|p| p[2] > 7.0 - 1e-6)).collect();
        (frames, areas, (m.joints.len(), m.frames.len(), m.areas.len()))
    };
    {
        let s = h.state_mut().state_mut();
        s.selection.frames.extend(frames.iter().copied());
        s.selection.areas.extend(areas.iter().copied());
    }
    h.get_by_label("Edit").click();
    h.run_steps(2);
    h.get_by_label("Replicate…").click();
    h.run_steps(2);
    h.get_by_label("Storey height").click();
    shot(&mut h, "wb_10_replicate_dialog");
    h.get_by_label("Replicate").click();
    h.run_steps(3);
    let m = &h.state().state().model;
    // Nothing exists above the roof yet, so every selected object is copied.
    assert_eq!(m.frames.len(), before.1 + frames.len(), "frames");
    assert_eq!(m.areas.len(), before.2 + areas.len(), "areas");
    assert!(m.joints.len() > before.0);
    let top = m.joints.values().map(|j| j.position[2]).fold(f64::MIN, f64::max);
    assert!((top - 10.5).abs() < 1e-9, "the copy sits one storey higher (top at {top})");
    h.state_mut().state_mut().selection.clear();
    h.get_by_label("Fit").click();
    shot(&mut h, "wb_11_replicate_result");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_workbench_info_status_and_fly() {
    let mut h = harness();
    load(&mut h, keystone_core::templates::with_legacy_test_combinations(templates::space_frame(3, 6.0, 2, 5.0, 3, 3.5)));
    h.get_by_label("One window").click();
    h.run_steps(3);

    // Right-click on a front roof beam opens the information window.
    let beam = {
        let m = &h.state().state().model;
        m.frames
            .ids()
            .find(|&f| {
                let (a, b) = m.frame_endpoints(f);
                a[1] == 0.0 && b[1] == 0.0 && a[2] == 10.5 && b[2] == 10.5 && a[0].min(b[0]) == 6.0
            })
            .unwrap()
    };
    let pos = frame_mid(&h, beam);
    click(&mut h, pos, egui::PointerButton::Secondary);
    assert_eq!(h.state().info_target(), Some(Picked::Frame(beam)));
    shot(&mut h, "wb_20_info_frame_geometry");
    h.get_by_label("Assignments").click();
    shot(&mut h, "wb_21_info_frame_assignments");
    h.get_by_label("Loads").click();
    shot(&mut h, "wb_22_info_frame_loads");
    h.get_by_label("Run").click();
    for _ in 0..500 {
        h.step();
        if h.state().state().results.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(h.state().state().results.is_some());
    h.state_mut().state_mut().show_messages = false;
    // (The inspector also has a "Results" heading.)
    h.get_all_by_label("Results").find(|n| n.accesskit_node().role() != egui::accesskit::Role::Label).expect("Results tab").click();
    shot(&mut h, "wb_23_info_frame_results");
    // Close the window again.
    h.get_by_label("Close window").click();
    h.run_steps(2);
    assert_eq!(h.state().info_target(), None);

    // Right-click on empty space: the context menu.
    let r = h.state().state().viewport_rect;
    let empty = r.left_bottom() + egui::vec2(r.width() * 0.75, -60.0);
    click(&mut h, empty, egui::PointerButton::Secondary);
    assert!(h.state().context_menu_open());
    shot(&mut h, "wb_24_context_menu");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().context_menu_open());

    // Status bar: the cursor position in a plan is the exact point on the plane.
    {
        let s = h.state_mut().state_mut();
        s.result_view = keystone_app::state::ResultView::None;
        s.view = ViewPlane::Plan(2);
        s.fit_requested = true;
    }
    h.run_steps(3);
    let target = [7.5, 2.5, 7.0];
    let p = {
        let s = h.state().state();
        s.camera.project(s.viewport_rect, target)
    };
    h.hover_at(p);
    h.run_steps(3);
    let c = h.state().state().cursor.expect("cursor position");
    assert_eq!(c[2], 7.0);
    assert!((c[0] - target[0]).abs() < 0.05 && (c[1] - target[1]).abs() < 0.05, "cursor {c:?}");
    shot(&mut h, "wb_30_status_cursor");
    h.remove_cursor();

    // Fly-through.
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.camera.set_view(-70.0, 12.0);
        s.fit_requested = true;
        s.display.joint_labels = true;
    }
    h.run_steps(2);
    h.get_by_label("Fly through").click();
    h.run_steps(2);
    assert!(h.state().state().flying);
    assert!(h.state().state().camera.perspective);
    let before = h.state().state().camera.target;
    // Fly forward until the eye is inside the first bay (the view looks along +Y).
    h.key_down(egui::Key::W);
    for _ in 0..160 {
        h.step();
        let s = h.state().state();
        if s.camera.eye(s.viewport_rect).y > 1.5 {
            break;
        }
    }
    h.key_up(egui::Key::W);
    // S is "backward" while flying, not the select tool.
    h.key_press(egui::Key::A);
    h.run_steps(2);
    let after = h.state().state().camera.target;
    assert_ne!(before, after, "W did not move the camera");
    let eye = {
        let s = h.state().state();
        s.camera.eye(s.viewport_rect)
    };
    assert!(eye.y > 1.0 && eye.y < 5.0, "the eye should be inside the first bay: {eye:?}");
    assert_eq!(h.state().state().tool, keystone_app::state::Tool::Select, "tool hotkeys are off while flying");
    shot(&mut h, "wb_40_fly_through");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().state().flying);
}
