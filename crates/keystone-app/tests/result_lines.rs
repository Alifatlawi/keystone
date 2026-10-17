//! Result lines in the workbench: Draw › Result line in a plan window, the
//! diagram along it with its integral in the plan and 3D windows, Define ›
//! Result lines… with the diagram and values, the navigator and the result
//! table; and the storey stiffness choice of the storey response window.
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test result_lines -- --ignored --test-threads=1`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_app::state::{ResultView, ViewPlane};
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

fn model() -> Model {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/slab.ksm");
    keystone_io::load_document(&path).unwrap().model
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

fn drag(h: &mut Harness<'_, KeystoneApp>, from: egui::Pos2, to: egui::Pos2) {
    h.hover_at(from);
    h.step();
    h.event(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
    h.step();
    for k in 1..=6 {
        h.hover_at(from + (to - from) * (k as f32 / 6.0));
        h.step();
    }
    h.event(egui::Event::PointerButton { pos: to, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
    h.step();
    h.remove_cursor();
    h.run_steps(2);
}

fn flow(h: &mut Harness<'_, KeystoneApp>, shots: bool) {
    h.state_mut().state_mut().session.analyze().unwrap();
    h.run_steps(2);
    // Draw > Result line across the first floor's slab at x = 6.75 m (inside a row of elements).
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::Plan(1);
        s.fit_requested = true;
    }
    h.run_steps(4);
    assert!(!command(Cmd::ResultLineTable).is_enabled(h.state().state()));
    execute(h, Cmd::DrawResultLine);
    assert!(h.state().state().draw_result_line);
    let (from, to) = {
        let s = h.state().state();
        (s.camera.project(s.viewport_rect, [6.75, -1.0, 3.5]), s.camera.project(s.viewport_rect, [6.75, 11.0, 3.5]))
    };
    drag(h, from, to);
    let s = h.state().state();
    assert!(!s.draw_result_line);
    assert_eq!(s.model.result_lines.len(), 1, "{}", s.status);
    assert!(s.results.is_some(), "a result line keeps the results");
    assert_eq!(s.history().descriptions.last().unwrap(), &"Added result line RL1");
    let (id, line) = s.model.result_lines.iter().next().unwrap();
    assert_eq!(line.projection, ProjectionAxis::Z);
    assert!((line.start[0] - 6.75).abs() < 0.05 && (line.end[0] - 6.75).abs() < 0.05, "{line:?}");
    let geometry = s.post.line_geometry(&s.session);
    let g = geometry[0].1.as_ref().unwrap();
    assert!((g.covered - 10.0).abs() < 1e-6, "across the 10 m slab: {}", g.covered);
    // The drawn end points are approximate: set them exactly in the window.
    {
        let (d, st) = h.state_mut().result_lines_window();
        d.open_at(st, Some(id));
        let draft = d.draft.as_mut().unwrap();
        draft.start = [6.75, -1.0, 3.5];
        draft.end = [6.75, 11.0, 3.5];
    }
    h.run_steps(2);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    let s = h.state().state();
    assert_eq!(s.model.result_lines[id].start, [6.75, -1.0, 3.5]);
    let dead = s.model.cases.find("DEAD").unwrap();
    let lines = s.post.lines(&s.session);
    let d = lines[0].diagrams_of(ResultSource::Case(dead))[0].clone();
    assert!(d.integral.is_some_and(|v| v.abs() > 0.0));
    if shots {
        shot(h, "result_lines_01_window");
    }
    {
        let (d, _) = h.state_mut().result_lines_window();
        d.open = false;
    }
    {
        let s = h.state_mut().state_mut();
        s.result_view = ResultView::AreaForces(ResultSource::Case(dead), 3);
        s.display.show_values = false;
    }
    h.run_steps(3);
    if shots {
        shot(h, "result_lines_02_plan_diagram");
    }
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.camera.set_view(-58.0, 22.0);
        s.fit_requested = true;
    }
    h.run_steps(4);
    if shots {
        shot(h, "result_lines_03_3d_diagram");
    }
    // The result table: one row per output case and step.
    execute(h, Cmd::ResultLineTable);
    h.run_steps(4);
    let sources = keystone_io::tables::results::static_sources(&h.state().state().model, h.state().state().results.as_ref().unwrap());
    let rows: usize = sources.iter().map(|(src, _)| if h.state().state().results.as_ref().unwrap().is_envelope(*src) { 2 } else { 1 }).sum();
    assert_eq!(h.state().table_editor().shown_keys().len(), rows);
    if shots {
        shot(h, "result_lines_04_table");
    }
    // Undo removes the line in one step and keeps the results.
    {
        let s = h.state_mut().state_mut();
        let c = s.session.undo().unwrap();
        assert!(!c.results_cleared);
        let c = s.session.undo().unwrap();
        assert!(!c.results_cleared);
    }
    h.run_steps(2);
    assert!(h.state().state().model.result_lines.is_empty());
}

#[test]
fn workbench_result_lines_without_gpu() {
    let mut h = harness(model(), false);
    flow(&mut h, false);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_result_lines() {
    let mut h = harness(model(), true);
    flow(&mut h, true);
}
