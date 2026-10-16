//! Background layers (DXF), dimensions and the measure tool through the
//! real application: the Background layers window (import, Apply, OK), the
//! Draw › Dimension and Tools › Measure commands, picking points in a plan,
//! and the screenshots of a plan traced over an architectural drawing.
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test background_layers -- --ignored`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::dimensions::{Along, DimPoint, Dimension};
use keystone_app::drawing::{Picking, SnapKind};
use keystone_app::layout::commands::{Cmd, command};
use keystone_app::state::{Tool, ViewPlane};
use keystone_core::*;
use std::path::PathBuf;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../keystone-io/tests/fixtures/dxf/plan.dxf")
}

fn out_dir() -> PathBuf {
    std::env::var("KEYSTONE_UI_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-shots"))
}

/// The office of the test drawing: grid 0 / 6 / 12 m by 0 / 4 / 8 m, one storey of 3.5 m.
fn office() -> Model {
    keystone_core::templates::with_legacy_test_combinations(templates::blank(2, 6.0, 2, 4.0, 1, 3.5))
}

fn setup(h: &mut Harness<'_, KeystoneApp>) {
    h.state_mut().state_mut().replace_model(office(), None);
    h.run_steps(3);
    h.get_by_label("One window").click();
    h.run_steps(2);
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::Plan(1);
        s.fit_requested = true;
    }
    h.run_steps(3);
}

fn run(h: &mut Harness<'_, KeystoneApp>, cmd: Cmd) {
    let ctx = h.ctx.clone();
    (command(cmd).execute.expect("implemented"))(h.state_mut(), &ctx);
    h.run_steps(4);
}

fn screen(h: &Harness<'_, KeystoneApp>, p: [f64; 3]) -> egui::Pos2 {
    let s = h.state().state();
    s.camera.project(s.viewport_rect, p)
}

fn click_at(h: &mut Harness<'_, KeystoneApp>, p: [f64; 3]) {
    let pos = screen(h, p) + egui::vec2(2.0, -1.0);
    h.hover_at(pos);
    h.step();
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.step();
    }
    h.step();
}

fn import(h: &mut Harness<'_, KeystoneApp>) {
    h.state_mut().import_background(&fixture());
    h.run_steps(4);
}

#[test]
fn background_window_import_apply_ok() {
    let mut h = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false).build_eframe(|_cc| KeystoneApp::new(None));
    h.run_steps(4);
    setup(&mut h);
    import(&mut h);
    assert!(h.query_by_label("Import DXF…").is_some(), "the window is open");
    assert!(h.query_by_label_contains("'plan':").is_some(), "the import report is shown");
    assert!(h.query_by_label("Changes not applied yet").is_some());
    assert!(h.state().state().backgrounds.is_empty(), "nothing applied before Apply");
    h.get_by_label("Apply").click();
    h.run_steps(4);
    {
        let s = h.state().state();
        assert_eq!(s.backgrounds.layers().len(), 1);
        let l = &s.backgrounds.layers()[0];
        assert_eq!(l.placement.plane, keystone_app::background::BgPlane::Plan { z: 3.5, all_plans: false });
        assert!(s.dirty, "a background layer is an unsaved change of the model");
    }
    h.get_by_label("OK").click();
    h.run_steps(4);
    assert!(h.query_by_label("Import DXF…").is_none(), "OK closes");
    // The command reopens it with the layer.
    run(&mut h, Cmd::BackgroundLayers);
    assert!(h.query_by_label("DXF layers (6)").is_some());
    h.get_by_label("Cancel").click();
    h.run_steps(4);
}

#[test]
fn dimensions_and_measuring_by_clicking() {
    let mut h = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false).build_eframe(|_cc| KeystoneApp::new(None));
    h.run_steps(4);
    setup(&mut h);
    // Two joints to dimension.
    let (a, b) = {
        let s = h.state_mut().state_mut();
        let ids = (s.model.add_joint([0.0, 0.0, 3.5]), s.model.add_joint([6.0, 4.0, 3.5]));
        s.model_rev += 1;
        ids
    };
    h.run_steps(2);
    run(&mut h, Cmd::DimHorizontal);
    assert!(matches!(h.state().state().aids.picking, Some(Picking::Dimension(..))));
    click_at(&mut h, [0.0, 0.0, 3.5]);
    click_at(&mut h, [6.0, 4.0, 3.5]);
    click_at(&mut h, [3.0, -1.0, 3.5]);
    {
        let s = h.state().state();
        assert_eq!(s.dimensions.items().len(), 1, "{}", s.status);
        let Dimension::Linear { a: pa, b: pb, along, offset, .. } = s.dimensions.items()[0].clone() else { panic!() };
        assert_eq!((pa, pb, along), (DimPoint::Joint(a), DimPoint::Joint(b), Along::X));
        // A free point (no snap): within the pointer offset.
        assert!((offset + 1.0).abs() < 0.1, "{offset}");
    }
    // The list window shows it with its value.
    run(&mut h, Cmd::EditDimensions);
    assert!(h.query_by_label("Show dimensions in the model windows").is_some());
    assert!(h.query_by_label("6.000").is_some());
    h.get_by_label("Cancel").click();
    h.run_steps(2);

    // Measure a distance: the Measure window shows the result with ΔX/ΔY/ΔZ.
    run(&mut h, Cmd::MeasureDistance);
    click_at(&mut h, [0.0, 0.0, 3.5]);
    click_at(&mut h, [6.0, 4.0, 3.5]);
    let m = h.state().state().aids.measured.clone().expect("a measurement");
    assert_eq!(m.points.len(), 2);
    assert!(h.query_by_label("Distance 7.211 m").is_some());
    assert!(h.query_by_label("ΔY 4.000 m").is_some());
    // Closing the window ends the tool; nothing was saved.
    h.get_by_label("Close").click();
    h.run_steps(3);
    assert!(h.state().state().aids.picking.is_none() && h.state().state().aids.measured.is_none());
    assert_eq!(h.state().state().model.frames.len(), 0);
}

fn shot(h: &mut Harness<'_, KeystoneApp>, name: &str) {
    h.run_steps(4);
    let img = h.render().expect("render failed");
    img.save(out_dir().join(format!("{name}.png"))).expect("save failed");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_background_plan_traced_with_dimensions() {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut h = Harness::builder().with_size([1280.0, 800.0]).with_accessibility_check(false).wgpu().build_eframe(|_cc| KeystoneApp::new(None));
    setup(&mut h);
    import(&mut h);
    shot(&mut h, "bg_01_background_window");
    h.get_by_label("OK").click();
    h.run_steps(3);
    shot(&mut h, "bg_02_plan_with_background");

    // Trace: frames between snap points of the drawing.
    h.state_mut().state_mut().tool = Tool::DrawFrame;
    h.run_steps(2);
    let corner = [6.0 - 0.2, 4.0 - 0.2, 3.5];
    h.hover_at(screen(&h, corner) + egui::vec2(2.0, 1.0));
    h.run_steps(3);
    let hit = h.state().state().aids.last_hit.expect("snap");
    assert_eq!(hit.kind, SnapKind::BackgroundEnd, "{hit:?}");
    shot(&mut h, "bg_03_snap_background_column_corner");
    click_at(&mut h, [0.0, 8.0, 3.5]);
    click_at(&mut h, [6.0, 9.0, 3.5]);
    click_at(&mut h, [6.0, 10.0, 3.5]);
    assert_eq!(h.state().state().model.frames.len(), 2, "{}", h.state().state().status);
    h.state_mut().state_mut().draw_from = None;
    shot(&mut h, "bg_04_traced_frames");

    // Dimensions: along the grid, a level mark, an angle.
    run(&mut h, Cmd::DimHorizontal);
    for p in [[0.0, 0.0, 3.5], [12.0, 0.0, 3.5], [6.0, -1.5, 3.5]] {
        click_at(&mut h, p);
    }
    run(&mut h, Cmd::DimVertical);
    for p in [[12.0, 0.0, 3.5], [12.0, 8.0, 3.5], [13.5, 4.0, 3.5]] {
        click_at(&mut h, p);
    }
    run(&mut h, Cmd::DimAngular);
    for p in [[6.0, 0.0, 3.5], [0.0, 0.0, 3.5], [6.0, 4.0, 3.5]] {
        click_at(&mut h, p);
    }
    run(&mut h, Cmd::DimLevel);
    click_at(&mut h, [6.0, 9.0, 3.5]);
    h.state_mut().state_mut().aids.picking = None;
    assert_eq!(h.state().state().dimensions.items().len(), 4);
    shot(&mut h, "bg_05_dimensions");

    // Measure an area: the room between the grid lines.
    run(&mut h, Cmd::MeasureArea);
    for p in [[0.0, 0.0, 3.5], [6.0, 0.0, 3.5], [6.0, 4.0, 3.5], [0.0, 4.0, 3.5], [0.0, 0.0, 3.5]] {
        click_at(&mut h, p);
    }
    assert!(h.query_by_label("Area 24.000 m²").is_some());
    shot(&mut h, "bg_06_measure_area");

    // 3D: the drawing at its level under the model.
    h.state_mut().state_mut().aids.picking = None;
    h.state_mut().state_mut().aids.measured = None;
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.fit_requested = true;
    }
    shot(&mut h, "bg_07_background_in_3d");
}
