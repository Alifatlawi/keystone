//! Building tools in the workbench: Define > Storeys…, Define > Section
//! cuts…, Draw > Section cut, the storey results table, the storey response
//! plot and View > Show only storey with the model's storeys.
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test building -- --ignored --test-threads=1`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_app::state::{DisplayMode, ResultView, ViewPlane};
use keystone_app::tables::schema::{ResultTable, TableId};
use keystone_app::SourcePick;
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
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/building.ksm");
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

fn close_windows(h: &mut Harness<'_, KeystoneApp>) {
    let (a, b, c, _) = h.state_mut().building_windows();
    a.open = false;
    b.open = false;
    c.open = false;
    h.run_steps(2);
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
    {
        let s = h.state_mut().state_mut();
        s.camera.set_view(-58.0, 22.0);
        s.fit_requested = true;
        s.display_mode = DisplayMode::Extruded;
    }
    // Define > Storeys…: generate from the grid and apply (one undo step).
    assert!(!command(Cmd::StoreyTable).is_enabled(h.state().state()));
    execute(h, Cmd::Storeys);
    h.state_mut().building_windows().0.source = SourcePick::GridZ;
    h.run_steps(2);
    h.get_by_label("Generate").click();
    // The window grows with the new rows (and its sections animate open)
    // before its footer settles.
    h.run_steps(4);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    let m = h.state().state().model.clone();
    assert_eq!(m.storeys.len(), 5);
    assert_eq!(h.state().state().history().descriptions.last().unwrap(), &"Set 5 storey(s)");
    if shots {
        shot(h, "building_01_storeys");
    }
    close_windows(h);
    // Show only storey uses the storeys.
    assert_eq!(keystone_app::views::storey_label(&m, 2), "Storey 2  (Z = 3.5 .. 7 m)");
    assert_eq!(keystone_app::views::storey_objects(&m, 2).frames.len(), 16 + 24);

    // Analyse, then Define > Section cuts…: a horizontal cut at the base.
    h.state_mut().state_mut().session.analyze().unwrap();
    h.run_steps(2);
    execute(h, Cmd::SectionCuts);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    let s = h.state().state();
    assert_eq!(s.model.section_cuts.len(), 1);
    assert!(s.results.is_some(), "adding a cut keeps the results");
    let geometry = s.post.geometry(&s.session);
    let g = geometry[0].1.as_ref().unwrap();
    assert_eq!(g.contributions.len(), 16, "the base cut passes through the 16 columns");
    let cuts = s.post.cuts(&s.session);
    let dead = s.model.cases.find("DEAD").unwrap();
    let f = cuts[0].forces.iter().find(|(src, _)| *src == ResultSource::Case(dead)).unwrap().1.unwrap();
    let keystone_solver::CaseResult::Static(r) = &s.results.as_ref().unwrap().cases[&dead] else { panic!() };
    assert!((f.max[2] + r.base_reaction[2]).abs() < 1e-6 * r.base_reaction[2].abs(), "weight above the base");
    if shots {
        shot(h, "building_02_section_cuts");
    }
    close_windows(h);

    // Draw > Section cut: a line across the first floor's plan at y = 9 m.
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::Plan(1);
        s.fit_requested = true;
    }
    h.run_steps(4);
    execute(h, Cmd::DrawSectionCut);
    assert!(h.state().state().draw_cut);
    let (from, to) = {
        let s = h.state().state();
        (s.camera.project(s.viewport_rect, [-2.0, 9.0, 3.5]), s.camera.project(s.viewport_rect, [20.0, 9.0, 3.5]))
    };
    drag(h, from, to);
    let s = h.state().state();
    assert!(!s.draw_cut);
    assert_eq!(s.model.section_cuts.len(), 2, "{}", s.status);
    let (id, cut) = s.model.section_cuts.iter().last().unwrap();
    let CutDefinition::Plane { normal, limit, .. } = cut.definition else { panic!() };
    assert!(normal[0].abs() < 1e-6 && normal[2].abs() < 1e-6 && limit.is_some(), "{normal:?}");
    let geometry = s.post.geometry(&s.session);
    let g = geometry.iter().find(|(c, _)| *c == id).unwrap().1.as_ref().unwrap();
    assert_eq!(g.contributions.len(), 4 * 5, "the beams along Y crossing y = 9, every floor");
    let rsx = s.model.cases.find("RSX").unwrap();
    h.state_mut().state_mut().result_view = ResultView::Forces(ResultSource::Case(rsx), 5);
    h.run_steps(3);
    if shots {
        shot(h, "building_03_drawn_cut_with_forces");
    }

    // Storey results table and the storey response plot.
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.result_view = ResultView::None;
        s.camera.set_view(-58.0, 22.0);
        s.fit_requested = true;
    }
    execute(h, Cmd::StoreyTable);
    h.run_steps(4);
    let sources = keystone_io::tables::results::static_sources(&m, h.state().state().results.as_ref().unwrap());
    let rows: usize = sources.iter().map(|(src, _)| if h.state().state().results.as_ref().unwrap().is_envelope(*src) { 2 } else { 1 }).sum::<usize>() * 5;
    assert_eq!(h.state().table_editor().shown_keys().len(), rows);
    if shots {
        shot(h, "building_04_storey_results_table");
    }
    {
        let (ed, _) = h.state_mut().table_editor_mut();
        ed.set_table(TableId::Result(ResultTable::StoreyProperties));
    }
    h.run_steps(3);
    assert_eq!(h.state().table_editor().shown_keys().len(), 5);
    {
        let (ed, _) = h.state_mut().table_editor_mut();
        ed.open = false;
    }
    execute(h, Cmd::StoreyPlot);
    h.state_mut().building_windows().2.source = Some(ResultSource::Case(rsx));
    h.run_steps(3);
    if shots {
        shot(h, "building_05_storey_response_plot");
    }
    close_windows(h);
}

#[test]
fn workbench_building_tools_without_gpu() {
    let mut h = harness(model(), false);
    flow(&mut h, false);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_building_tools() {
    let mut h = harness(model(), true);
    flow(&mut h, true);
}
