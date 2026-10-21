//! Results and run UX (Phase 9 batch 3), driven through the real UI without
//! a GPU: the value under the pointer pinned as a probe, the member diagram
//! window, the run panel's check and summary, the design overview, the
//! result colours and dialogs opening centred.

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_app::state::{ResultView, ViewPlane};
use keystone_app::viewport::probes::ProbeTarget;
use keystone_core::*;
use std::time::{Duration, Instant};

fn harness(m: Model) -> Harness<'static, KeystoneApp> {
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
    let mut h = b.build_eframe(|_cc| KeystoneApp::new(None));
    h.run_steps(3);
    h.state_mut().state_mut().replace_model(m, None);
    h.run_steps(3);
    h
}

fn run(h: &mut Harness<'_, KeystoneApp>, cmd: Cmd) {
    let ctx = h.ctx.clone();
    (command(cmd).execute.expect("implemented"))(h.state_mut(), &ctx);
    h.run_steps(4);
}

/// A portal analysed on this thread, showing M3 in the XZ elevation.
fn analysed_portal() -> Harness<'static, KeystoneApp> {
    let mut h = harness(templates::portal_frame_2d(1, 6.0, 1, 4.0));
    let s = h.state_mut().state_mut();
    s.session.analyze().unwrap();
    let src = ResultSource::Case(s.model.cases.iter().find(|(_, c)| c.is_static()).unwrap().0);
    s.result_view = ResultView::Forces(src, 5);
    s.view = ViewPlane::ThreeD;
    s.fit_requested = true;
    h.run_steps(4);
    h
}

/// The horizontal member of the portal and its middle on screen.
fn beam_middle(h: &Harness<'_, KeystoneApp>) -> (FrameId, egui::Pos2) {
    let s = h.state().state();
    let f = s.model.frames.ids().find(|&f| {
        let (a, b) = s.model.frame_endpoints(f);
        (a[2] - b[2]).abs() < 1e-9
    });
    let f = f.expect("a beam");
    let (a, b) = s.model.frame_endpoints(f);
    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0];
    (f, s.camera.project(s.viewport_rect, mid))
}

#[test]
fn the_value_under_the_pointer_pins_as_a_probe() {
    let mut h = analysed_portal();
    let (beam, at) = beam_middle(&h);
    h.hover_at(at);
    h.run_steps(3);
    h.key_press(egui::Key::P);
    h.run_steps(3);
    let probes = &h.state().state().probes.pinned;
    assert_eq!(probes.len(), 1, "{}", h.state().state().status);
    match probes[0].target {
        ProbeTarget::Frame { frame, x } => {
            assert_eq!(frame, beam);
            assert!((x - 3.0).abs() < 0.2, "x = {x}");
        }
        t => panic!("{t:?}"),
    }
    // A double-click opens the member diagrams of that frame.
    h.state_mut().state_mut().probes.diagram = None;
    h.hover_at(at);
    h.run_steps(2);
    for pressed in [true, false, true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.step();
    }
    h.run_steps(4);
    assert_eq!(h.state().state().probes.diagram.map(|d| d.frame), Some(beam));
    assert!(h.query_by_label("Member diagrams").is_some());
    assert!(h.query_all_by_label_contains("Deflection").next().is_some());
}

#[test]
fn the_run_panel_checks_runs_and_sums_up() {
    let mut h = harness(templates::portal_frame_2d(1, 6.0, 1, 4.0));
    run(&mut h, Cmd::RunPanel);
    assert!(h.query_by_label("No errors or warnings.").is_some());
    assert!(h.query_by_label_contains("linear static").is_some());
    h.get_by_label("Run analysis").click();
    let t0 = Instant::now();
    while h.state().state().results.is_none() || h.state().state().job.is_some() {
        h.step();
        assert!(t0.elapsed() < Duration::from_secs(60), "analysis did not finish");
        std::thread::sleep(Duration::from_millis(10));
    }
    h.run_steps(4);
    assert!(h.query_by_label("Equations").is_some());
    assert!(h.query_by_label_contains("Σ loads Z").is_some());
    // Without supports the check says so and Run becomes "Run anyway".
    let mut free = templates::portal_frame_2d(1, 6.0, 1, 4.0);
    for j in free.joints.ids().collect::<Vec<_>>() {
        free.joints[j].restraint = [false; 6];
    }
    h.state_mut().state_mut().replace_model(free, None);
    h.run_steps(4);
    assert!(h.query_by_label("Run anyway").is_some());
}

#[test]
fn the_design_overview_counts_the_members() {
    let mut h = harness(templates::portal_frame_2d(2, 6.0, 2, 4.0));
    let s = h.state_mut().state_mut();
    s.session.analyze().unwrap();
    s.session.run_design(keystone_app::design::DesignKind::Steel).unwrap();
    run(&mut h, Cmd::DesignOverview);
    assert!(h.query_by_label("Members by status").is_some());
    assert!(h.query_by_label_contains("Highest ratios").is_some());
    run(&mut h, Cmd::DesignByStatus);
    assert!(h.state().state().design_ui.display.by_status);
}

fn out_dir() -> std::path::PathBuf {
    std::env::var("KEYSTONE_UI_SHOTS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-shots"))
}

fn shot(h: &mut Harness<'_, KeystoneApp>, name: &str) {
    h.run_steps(4);
    std::fs::create_dir_all(out_dir()).unwrap();
    h.render().expect("render failed").save(out_dir().join(format!("{name}.png"))).expect("save failed");
}

fn gpu_harness(m: Model) -> Harness<'static, KeystoneApp> {
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
    let mut h = b.wgpu().build_eframe(|_cc| KeystoneApp::new(None));
    h.run_steps(3);
    h.state_mut().state_mut().replace_model(m, None);
    h.run_steps(3);
    h
}

/// Screenshots of the new windows and the hover readout (GPU):
/// `KEYSTONE_UI_SHOTS=dir cargo test -p keystone-app --test results_ux -- --ignored --test-threads=1`
#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_results_and_run_screens() {
    let mut h = gpu_harness(templates::portal_frame_2d(2, 6.0, 2, 4.0));
    {
        let s = h.state_mut().state_mut();
        s.session.analyze().unwrap();
        let src = ResultSource::Case(s.model.cases.iter().find(|(_, c)| c.is_static()).unwrap().0);
        s.result_view = ResultView::Forces(src, 5);
        s.fit_requested = true;
    }
    h.run_steps(4);
    let (beam, at) = beam_middle(&h);
    h.hover_at(at);
    h.key_press(egui::Key::P);
    h.run_steps(2);
    h.hover_at(at + egui::vec2(25.0, 0.0));
    shot(&mut h, "results_01_hover_and_probe");
    h.state_mut().state_mut().probes.diagram = Some(keystone_app::viewport::probes::DiagramWindow { frame: beam, x: Some(1.5), source: None });
    shot(&mut h, "results_02_member_diagrams");
    h.state_mut().state_mut().probes.diagram = None;
    run(&mut h, Cmd::RunPanel);
    shot(&mut h, "results_03_run_panel");
    h.state_mut().state_mut().session.run_design(keystone_app::design::DesignKind::Steel).ok();
    run(&mut h, Cmd::DesignOverview);
    shot(&mut h, "results_04_design_overview");
    // Shell contours in the colour-blind safe signed scale.
    let mut h = gpu_harness(templates::slab_building(1, 6.0, 1, 5.0, 1, 3.5, 2));
    {
        let s = h.state_mut().state_mut();
        s.session.analyze().unwrap();
        let src = ResultSource::Case(s.model.cases.iter().find(|(_, c)| c.is_static()).unwrap().0);
        s.result_view = ResultView::AreaForces(src, 3);
        s.colours.contour = keystone_app::colours::ContourPalette::BlueRed;
        s.fit_requested = true;
    }
    shot(&mut h, "results_05_contours_blue_red");
}

#[test]
fn dialogs_open_centred_and_result_colours_are_kept() {
    let mut h = harness(templates::portal_frame_2d(1, 6.0, 1, 4.0));
    run(&mut h, Cmd::Colours);
    h.run_steps(4);
    let ws = h.ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("keystone_workspace_rect"))).expect("workspace");
    let rect = h.ctx.memory(|m| m.area_rect(egui::Id::unique(Some("Colours")))).expect("the Colours window");
    assert!((rect.center().x - ws.center().x).abs() < 2.0, "{rect:?} in {ws:?}");
    assert!(rect.top() > ws.top() + 20.0, "{rect:?} in {ws:?}");
    // A colour-blind safe choice stays when another model is opened.
    let s = h.state_mut().state_mut();
    s.colours.contour = keystone_app::colours::ContourPalette::Viridis;
    s.replace_model(templates::portal_frame_2d(1, 5.0, 1, 3.0), None);
    h.run_steps(2);
    assert_eq!(h.state().state().colours.contour, keystone_app::colours::ContourPalette::Viridis);
}
