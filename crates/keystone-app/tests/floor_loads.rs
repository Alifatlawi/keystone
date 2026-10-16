//! Floor load areas in the app: the floor load tool picking cells in plan,
//! corner picking, the Define › Floor load areas window, the generated
//! trapezoids in the load display and the tributary map.
//!
//! Needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test floor_loads -- --ignored`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::state::{Tool, ViewPlane};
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

/// A two-storey frame, 2 × 2 bays of 6 m × 5 m (beams on every grid line).
fn model() -> Model {
    let mut m = keystone_core::templates::with_legacy_test_combinations(templates::space_frame(2, 6.0, 2, 5.0, 2, 3.5));
    m.frame_loads.retain(|_| false);
    m
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_floor_load_areas() {
    let mut h = harness();
    h.state_mut().state_mut().replace_model(model(), None);
    h.run_steps(3);
    h.get_by_label("One window").click();
    h.run_steps(2);
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::Plan(1);
        s.fit_requested = true;
    }
    h.run_steps(3);

    // The tool opens the window for the loads of new areas.
    h.get_by_label("Floor load area").click();
    h.run_steps(3);
    assert_eq!(h.state().state().tool, Tool::DrawLoadArea);
    {
        let s = h.state_mut().state_mut();
        let dead = s.model.patterns.find("DEAD").unwrap();
        let live = s.model.patterns.find("LIVE").unwrap();
        s.floor.loads = vec![
            LoadAreaLoad { pattern: dead, value: 2.0e3, direction: LoadDirection::Gravity, projected: false },
            LoadAreaLoad { pattern: live, value: 3.0e3, direction: LoadDirection::Gravity, projected: false },
        ];
    }
    shot(&mut h, "floor_01_tool_window");
    h.get_by_label("Draw floor load areas").click();
    h.run_steps(3);
    assert_eq!(h.state().state().tool, Tool::DrawLoadArea);

    // Hover a cell: it is highlighted; click adds it (one undo step).
    let z = 3.5;
    let steps = h.state().state().history().descriptions.len();
    let p = screen(&h, [3.0, 2.5, z]);
    h.hover_at(p);
    h.run_steps(3);
    shot(&mut h, "floor_02_cell_hover");
    click(&mut h, p);
    h.run_steps(2);
    assert_eq!(h.state().state().model.load_areas.len(), 1, "{}", h.state().state().status);
    assert_eq!(h.state().state().history().descriptions.len(), steps + 1);
    // One-way for the next one, along Y, then two more cells.
    h.state_mut().state_mut().floor.distribution = Distribution::OneWay { angle: 90.0 };
    for c in [[9.0, 2.5], [3.0, 7.5]] {
        let p = screen(&h, [c[0], c[1], z]);
        click(&mut h, p);
    }
    // Corner mode: the last bay by its four corner joints.
    h.state_mut().state_mut().floor.cells = false;
    h.state_mut().state_mut().floor.distribution = Distribution::Tributary;
    for c in [[6.0, 5.0], [12.0, 5.0], [12.0, 10.0], [6.0, 10.0], [6.0, 5.0]] {
        let p = screen(&h, [c[0], c[1], z]);
        click(&mut h, p);
    }
    h.run_steps(2);
    let s = h.state().state();
    assert_eq!(s.model.load_areas.len(), 4, "{}", s.status);
    assert!(!s.floor_loads_stale());

    // The generated trapezoids in the load display, then the tributary map.
    {
        let s = h.state_mut().state_mut();
        s.tool = Tool::Select;
        s.display.loads = s.model.patterns.find("LIVE");
        s.selection.clear();
    }
    shot(&mut h, "floor_03_generated_loads");
    {
        let s = h.state_mut().state_mut();
        s.display.tributary_map = true;
        s.display.loads = None;
    }
    shot(&mut h, "floor_04_tributary_map");

    // Selecting a load area by clicking inside it: properties and the window.
    let p = screen(&h, [9.0, 7.5, z]);
    click(&mut h, p);
    h.run_steps(2);
    assert_eq!(h.state().state().selection.load_areas.len(), 1);
    h.get_all_by_label("Define").next().expect("Define menu").click();
    h.run_steps(2);
    h.get_by_label("Floor load areas…").click();
    h.run_steps(3);
    shot(&mut h, "floor_05_selected_window");

    // 3D view of both levels.
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.camera.set_view(-60.0, 30.0);
        s.fit_requested = true;
        s.display.tributary_map = false;
        s.display.loads = s.model.patterns.find("DEAD");
    }
    shot(&mut h, "floor_06_3d_loads");
}
