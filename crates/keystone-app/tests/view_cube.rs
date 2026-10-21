//! The view cube of 3D model windows, View › Set view angles… and the light
//! interface theme. Drives the real application off-screen and saves a
//! screenshot of each step.
//!
//! Needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test view_cube -- --ignored --test-threads=1`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::state::ViewPlane;
use keystone_app::viewport::view_cube::{self, CubeRegion};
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

fn harness(theme: egui::Theme) -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut h = Harness::builder().with_size([1440.0, 900.0]).with_theme(theme).with_accessibility_check(false).wgpu().build_eframe(|_cc| KeystoneApp::new(None));
    let m = keystone_core::templates::with_legacy_test_combinations(templates::slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2));
    h.state_mut().state_mut().replace_model(m, None);
    h.run_steps(3);
    h
}

fn click(h: &mut Harness<'_, KeystoneApp>, pos: egui::Pos2) {
    h.hover_at(pos);
    h.step();
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.step();
    }
}

fn angles(h: &Harness<'_, KeystoneApp>) -> (f64, f64) {
    let c = h.state().state().camera;
    (c.yaw.to_degrees(), c.pitch.to_degrees())
}

fn close(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_view_cube() {
    let mut h = harness(egui::Theme::Dark);
    assert_eq!(h.state().state().view, ViewPlane::ThreeD);
    shot(&mut h, "cube_01_default");

    // Hovering the corner nearest the eye highlights it and names it.
    let (cam, rect) = (h.state().state().camera, h.state().state().viewport_rect);
    let corner = view_cube::region_point(&cam, rect, CubeRegion([1, -1, 1]));
    h.hover_at(corner);
    h.run_steps(3);
    shot(&mut h, "cube_02_hover_corner");

    // A click on the front face looks along +Y, as the XZ elevation does,
    // and selects nothing behind the cube.
    let front = view_cube::region_point(&cam, rect, CubeRegion::FRONT);
    click(&mut h, front);
    h.run_steps(3);
    assert!(close(angles(&h), (-90.0, 0.0)), "front view: {:?}", angles(&h));
    assert!(h.state().state().selection.is_empty(), "the click went through the cube");
    h.remove_cursor();
    shot(&mut h, "cube_03_front");

    // An edge between top and right, then the home button back to the default view.
    let cam = h.state().state().camera;
    click(&mut h, view_cube::region_point(&cam, rect, CubeRegion([0, -1, 1])));
    h.run_steps(3);
    assert!(close(angles(&h), (-90.0, 45.0)), "top front edge: {:?}", angles(&h));
    click(&mut h, view_cube::home_point(rect));
    h.run_steps(3);
    assert!(close(angles(&h), view_cube::HOME), "home: {:?}", angles(&h));

    // The plan window (window 2) shows no cube; its legend room is unchanged.
    let plan_rect = h.state().windows().windows[1].rect;
    let before = h.state().windows().windows[1].camera;
    click(&mut h, view_cube::home_point(plan_rect));
    h.run_steps(2);
    assert_eq!(h.state().windows().active, 1, "the click did not activate the plan window");
    assert_eq!(h.state().state().view, ViewPlane::Plan(2));
    assert!(close(angles(&h), (before.yaw.to_degrees(), before.pitch.to_degrees())));

    // Turned off in Options › Colours: no cube, clicks reach the model.
    h.state_mut().state_mut().view_cube = false;
    h.run_steps(2);
    h.remove_cursor();
    shot(&mut h, "cube_04_turned_off");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_set_view_angles() {
    let mut h = harness(egui::Theme::Dark);
    h.get_all_by_label("View").next().expect("View menu").click();
    h.run_steps(2);
    h.get_by_label("Set view angles…").click();
    h.run_steps(3);
    {
        let (w, s) = h.state_mut().view_angles_window();
        assert!(w.open);
        let d = w.draft().expect("draft");
        assert!((d.azimuth - s.camera.yaw.to_degrees()).abs() < 1e-9);
    }
    shot(&mut h, "angles_01_window");

    // Typed angles wait for Apply; Apply turns the view.
    {
        let (w, _) = h.state_mut().view_angles_window();
        let d = w.draft_mut().expect("draft");
        d.azimuth = 30.0;
        d.elevation = 20.0;
    }
    h.run_steps(2);
    assert!(close(angles(&h), view_cube::HOME), "applied before Apply");
    shot(&mut h, "angles_02_typed");
    h.get_by_label("Apply").click();
    h.run_steps(3);
    assert!(close(angles(&h), (30.0, 20.0)), "after Apply: {:?}", angles(&h));
    shot(&mut h, "angles_03_applied");

    // A preset, then OK closes the window.
    h.get_by_label("Top").click();
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(3);
    assert!(close(angles(&h), (-90.0, 90.0)), "top preset: {:?}", angles(&h));
    assert!(!h.state_mut().view_angles_window().0.open);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_light_theme() {
    let mut h = harness(egui::Theme::Light);
    // The model windows follow the theme: near-white in the light theme.
    assert_eq!(h.state().state().background, keystone_app::state::LIGHT_BACKGROUND);
    shot(&mut h, "light_01_main_window");
    h.get_all_by_label("Define").next().expect("Define menu").click();
    h.run_steps(2);
    h.get_by_label("Frame sections…").click();
    h.run_steps(3);
    shot(&mut h, "light_02_frame_sections");
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    h.get_all_by_label("View").next().expect("View menu").click();
    h.run_steps(2);
    h.get_by_label("Set view angles…").click();
    h.run_steps(3);
    shot(&mut h, "light_03_set_view_angles");
}
