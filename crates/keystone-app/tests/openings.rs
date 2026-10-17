//! Polygon areas and openings in the app: Draw area with any number of
//! corners, Draw › Opening (polygon and rectangle), Edit › Edit areas › Add
//! opening to selected areas…, openings drawn hatched, and the analysis of
//! the result on the mesh.
//!
//! The first test drives the tools without a GPU. The screenshot test needs
//! a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test openings -- --ignored`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_app::state::{DisplayMode, ResultView, Tool, ViewPlane};
use keystone_core::*;
use std::path::PathBuf;
use std::time::Duration;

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

const Z: f64 = 3.0;

/// A 1 m grid, 10 × 10 m, one level at 3 m, a 0.2 m concrete slab section.
fn model() -> Model {
    let mut m = keystone_core::templates::with_legacy_test_combinations(templates::blank(10, 1.0, 10, 1.0, 1, Z));
    let conc = m.materials.find("CONC").expect("concrete");
    m.shell_sections.insert(ShellSection::new("SLAB", conc, ShellKind::Shell, 0.2));
    m
}

fn harness(gpu: bool) -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    let b = Harness::builder().with_size([1280.0, 800.0]).with_accessibility_check(false);
    let b = if gpu { b.wgpu() } else { b };
    let mut h = b.build_eframe(|_cc| KeystoneApp::new(None));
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
    h
}

fn execute(h: &mut Harness<'_, KeystoneApp>, cmd: Cmd) {
    let ctx = h.ctx.clone();
    let c = command(cmd);
    assert!(c.is_enabled(h.state().state()), "{cmd:?} is disabled");
    (c.execute.expect("implemented"))(h.state_mut(), &ctx);
    h.run_steps(3);
}

fn screen(h: &Harness<'_, KeystoneApp>, x: f64, y: f64) -> egui::Pos2 {
    let s = h.state().state();
    s.camera.project(s.viewport_rect, [x, y, Z])
}

fn click_at(h: &mut Harness<'_, KeystoneApp>, x: f64, y: f64) {
    let pos = screen(h, x, y) + egui::vec2(2.0, -1.0);
    h.hover_at(pos);
    h.step();
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.step();
    }
    h.step();
}

fn hover_at(h: &mut Harness<'_, KeystoneApp>, x: f64, y: f64) {
    h.hover_at(screen(h, x, y) + egui::vec2(2.0, -1.0));
    h.run_steps(3);
}

fn wait_for_results(h: &mut Harness<'_, KeystoneApp>) {
    for _ in 0..1000 {
        h.step();
        if h.state().state().results.is_some() || h.state().state().job.is_none() && !h.state().state().messages.is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("analysis did not finish");
}

/// The L-shaped slab: 6 corners on the 1 m grid.
const L: [(f64, f64); 6] = [(1.0, 1.0), (7.0, 1.0), (7.0, 4.0), (4.0, 4.0), (4.0, 7.0), (1.0, 7.0)];

fn draw_l(h: &mut Harness<'_, KeystoneApp>, shots: bool) {
    execute(h, Cmd::ToolArea);
    assert_eq!(h.state().state().tool, Tool::DrawArea);
    for (k, &(x, y)) in L.iter().enumerate() {
        click_at(h, x, y);
        if shots && k == 4 {
            hover_at(h, 1.0, 7.0);
            shot(h, "openings_01_drawing_polygon_area");
        }
    }
    // More than four corners: the tool keeps going until the first corner is clicked again.
    assert_eq!(h.state().state().area_draft.len(), 6);
    assert!(h.state().state().model.areas.is_empty());
    click_at(h, 1.0, 1.0);
}

#[test]
fn polygon_area_and_openings_drawn_with_the_tools_are_analysed() {
    let mut h = harness(false);
    draw_l(&mut h, false);
    let m = h.state().state().model.clone();
    assert_eq!(m.areas.len(), 1, "{}", h.state().state().status);
    let a = m.areas.first_id().unwrap();
    assert_eq!(m.areas[a].joints.len(), 6);
    assert!(matches!(m.area_mesh(a).method, MeshMethod::Auto { .. }), "polygon areas get the automatic mesh");
    assert!((polygon_area(&m.area_points(a)) - 27.0).abs() < 1e-9);

    // A polygon opening (Enter finishes) and a rectangle (two corners).
    execute(&mut h, Cmd::ToolOpening);
    for (x, y) in [(2.0, 2.0), (3.0, 2.0), (3.0, 3.0)] {
        click_at(&mut h, x, y);
    }
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    execute(&mut h, Cmd::ToolOpeningRect);
    click_at(&mut h, 5.0, 2.0);
    click_at(&mut h, 6.0, 3.0);
    let m = h.state().state().model.clone();
    assert_eq!(m.openings.len(), 2, "{}", h.state().state().status);
    assert_eq!(m.area_openings(a).len(), 2);
    let net = m.area_net(a).unwrap();
    assert!((net.net() - (27.0 - 0.5 - 1.0)).abs() < 1e-9, "{net:?}");
    // The rectangle drawn last is selected; Escape-free delete via the command, then undo.
    assert_eq!(h.state().state().selection.openings.len(), 1);
    execute(&mut h, Cmd::DeleteOpenings);
    assert_eq!(h.state().state().model.openings.len(), 1);
    execute(&mut h, Cmd::Undo);
    assert_eq!(h.state().state().model.openings.len(), 2);

    // Supports at the corners; the self weight leaves the openings out.
    {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        s.selection.joints = s.model.areas[a].joints.iter().copied().collect();
    }
    let joints = h.state().state().selection.joints.clone();
    let r = h.state_mut().state_mut().session.assign_restraint(&joints, [true, true, true, false, false, false], "pins");
    assert!(r.is_some());
    execute(&mut h, Cmd::Run);
    wait_for_results(&mut h);
    let s = h.state().state();
    let res = s.results.as_ref().unwrap_or_else(|| panic!("analysis failed: {:?}", s.messages));
    let dead = s.model.cases.find("DEAD").unwrap();
    let keystone_solver::CaseResult::Static(st) = &res.cases[&dead] else { panic!("static") };
    let gamma = s.model.materials[s.model.materials.find("CONC").unwrap()].unit_weight;
    let w = (27.0 - 1.5) * 0.2 * gamma * s.model.patterns[s.model.patterns.find("DEAD").unwrap()].self_weight;
    assert!((st.base_reaction[2] - w).abs() < 1e-6 * w, "{} vs {w}", st.base_reaction[2]);
    assert!(res.mesh.summary.elements > 50);
}

#[test]
fn add_opening_to_selected_areas_and_validation_messages() {
    let mut h = harness(false);
    // A square slab drawn with four corners stays unmeshed.
    execute(&mut h, Cmd::ToolArea);
    for (x, y) in [(1.0, 1.0), (5.0, 1.0), (5.0, 5.0), (1.0, 5.0)] {
        click_at(&mut h, x, y);
    }
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    let a = h.state().state().model.areas.first_id().expect("area");
    assert!(h.state().state().model.areas[a].mesh.is_none());
    // A bow tie is refused with a message.
    for (x, y) in [(6.0, 1.0), (8.0, 3.0), (8.0, 1.0), (6.0, 3.0)] {
        click_at(&mut h, x, y);
    }
    // (The pointer leaves the model window, whose snap feedback fills the status line.)
    h.hover_at(egui::pos2(640.0, 790.0));
    h.step();
    h.key_press(egui::Key::Enter);
    h.step();
    assert_eq!(h.state().state().model.areas.len(), 1);
    assert!(h.state().state().status.contains("cross"), "{}", h.state().state().status);
    // Edit › Edit areas › Add opening to selected areas….
    execute(&mut h, Cmd::ToolSelect);
    h.state_mut().state_mut().selection.areas.insert(a);
    execute(&mut h, Cmd::AddOpening);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    let m = h.state().state().model.clone();
    assert_eq!(m.openings.len(), 1);
    assert!(m.areas[a].mesh.is_some(), "the area gets the automatic mesh");
    assert!((m.area_net(a).unwrap().net() - 15.0).abs() < 1e-9);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_openings() {
    let mut h = harness(true);
    draw_l(&mut h, true);
    // A polygon opening being drawn, then a rectangle.
    execute(&mut h, Cmd::ToolOpening);
    for (x, y) in [(2.0, 2.0), (3.0, 2.0), (3.0, 3.0)] {
        click_at(&mut h, x, y);
    }
    hover_at(&mut h, 2.0, 3.0);
    shot(&mut h, "openings_02_drawing_opening");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    execute(&mut h, Cmd::ToolOpeningRect);
    click_at(&mut h, 5.0, 2.0);
    hover_at(&mut h, 6.0, 3.0);
    shot(&mut h, "openings_03_drawing_rectangle");
    click_at(&mut h, 6.0, 3.0);
    // A second slab with a circular opening from Add opening to selected areas….
    execute(&mut h, Cmd::ToolArea);
    for (x, y) in [(8.0, 1.0), (10.0, 1.0), (10.0, 7.0), (8.0, 7.0)] {
        click_at(&mut h, x, y);
    }
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    execute(&mut h, Cmd::ToolSelect);
    {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        let last = s.model.areas.ids().last().unwrap();
        s.selection.areas.insert(last);
    }
    execute(&mut h, Cmd::AddOpening);
    h.get_by_label("Circle").click();
    h.run_steps(2);
    shot(&mut h, "openings_04_add_opening_dialog");
    h.get_by_label("Apply").click();
    h.run_steps(2);
    h.get_by_label("Cancel").click();
    {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        s.display_mode = DisplayMode::Wireframe;
    }
    shot(&mut h, "openings_05_plan_hatched");
    {
        let s = h.state_mut().state_mut();
        s.display_mode = DisplayMode::Extruded;
        s.view = ViewPlane::ThreeD;
        s.camera.set_view(-60.0, 32.0);
        s.fit_requested = true;
    }
    shot(&mut h, "openings_06_solid_3d");
    // Supports at the slab corners, then the analysis on the mesh.
    {
        let s = h.state_mut().state_mut();
        let corners: std::collections::BTreeSet<JointId> = s.model.areas.values().flat_map(|a| a.joints.iter().copied()).collect();
        s.session.assign_restraint(&corners, [true, true, true, false, false, false], "pins");
        s.display.show_mesh = true;
    }
    shot(&mut h, "openings_07_mesh_quality");
    h.state_mut().state_mut().display.show_mesh = false;
    execute(&mut h, Cmd::Run);
    wait_for_results(&mut h);
    assert!(h.state().state().results.is_some(), "analysis failed: {:?}", h.state().state().messages);
    h.state_mut().state_mut().show_messages = false;
    let src = ResultSource::Case(h.state().state().model.cases.find("DEAD").unwrap());
    {
        let s = h.state_mut().state_mut();
        s.result_view = ResultView::AreaForces(src, 3);
    }
    shot(&mut h, "openings_08_m11_on_mesh");
    {
        let s = h.state_mut().state_mut();
        s.result_view = ResultView::Deformed(src);
        s.display.scale = 3.0;
    }
    shot(&mut h, "openings_09_deformed");
}

/// A 4 × 4 m slab on pinned corners with a 2 × 1 m opening (selected) and a
/// pattern HATCH (no self weight) shown in the model windows.
fn slab_with_selected_opening(h: &mut Harness<'_, KeystoneApp>) -> (AreaId, OpeningId, CaseId) {
    let s = h.state_mut().state_mut();
    let conc = s.model.shell_sections.find("SLAB").unwrap();
    let pts = [[1.0, 1.0, Z], [5.0, 1.0, Z], [5.0, 5.0, Z], [1.0, 5.0, Z]];
    let r = s.session.add_area(&pts, conc);
    s.apply(r);
    let a = s.model.areas.ids().last().unwrap();
    let r = s.session.add_opening(&[[2.0, 2.5, Z], [4.0, 2.5, Z], [4.0, 3.5, Z], [2.0, 3.5, Z]]).expect("opening");
    let o = r.0;
    let corners: std::collections::BTreeSet<JointId> = s.model.areas[a].joints.iter().copied().collect();
    s.session.assign_restraint(&corners, [true, true, true, false, false, false], "pins");
    let mut case = None;
    s.edit("HATCH", |m| case = Some(m.add_pattern_with_case("HATCH", PatternType::SuperDead, 0.0)));
    let (p, case) = case.unwrap();
    s.display.loads = Some(p);
    s.selection.clear();
    s.selection.openings.insert(o);
    h.run_steps(3);
    (a, o, case)
}

/// Assign › Opening loads…: 1 kPa over a 2 × 1 m opening reaches the
/// supports as 2 kN; Replace and Delete act on the pattern's loads of the
/// selected openings; the Openings table lists the opening.
#[test]
fn opening_loads_window_and_openings_table() {
    let mut h = harness(false);
    let (_, o, case) = slab_with_selected_opening(&mut h);
    execute(&mut h, Cmd::OpeningLoads);
    h.get_by_label("Add").click();
    h.run_steps(3);
    let m = h.state().state().model.clone();
    assert_eq!(m.opening_loads.len(), 1);
    let l = &m.opening_loads[0];
    assert_eq!((l.opening, l.value, l.direction), (o, 1e3, LoadDirection::Gravity));
    assert_eq!(l.pattern, m.patterns.find("HATCH").unwrap(), "the pattern shown in the model windows");
    // The preview names the split: two long edges 0.75 kN, two short 0.25 kN.
    assert!(h.query_by_label_contains("Σ = q·A = 2").is_some(), "the edge preview");
    h.get_by_label("Replace").click();
    h.run_steps(3);
    assert_eq!(h.state().state().model.opening_loads.len(), 1, "replaced, not added");
    // The analysis: Σ reactions = q·A = 2 kN.
    execute(&mut h, Cmd::Run);
    wait_for_results(&mut h);
    let s = h.state().state();
    let res = s.results.as_ref().unwrap_or_else(|| panic!("analysis failed: {:?}", s.messages));
    let keystone_solver::CaseResult::Static(st) = &res.cases[&case] else { panic!("static") };
    assert!((st.base_reaction[2] - 2e3).abs() < 1e-6 * 2e3, "{:?}", st.base_reaction);
    h.get_by_label("Delete").click();
    h.run_steps(3);
    assert!(h.state().state().model.opening_loads.is_empty());
    h.get_by_label("Close").click();
    h.run_steps(2);
    assert!(h.query_by_label("Replace").is_none(), "Close closes the window");
    // The Openings table lists the opening with its shape and area.
    h.state_mut().table_editor_mut().0.open = true;
    h.state_mut().table_editor_mut().0.set_table(keystone_app::tables::schema::TableId::Openings);
    h.run_steps(3);
    assert!(h.query_by_label("Rectangle 2 × 1").is_some(), "the opening's row");
}

/// Screenshots (GPU): the opening loads window with a load on the opening,
/// the loads drawn along the opening's edges, and the Openings table.
#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_opening_loads() {
    let mut h = harness(true);
    slab_with_selected_opening(&mut h);
    h.state_mut().state_mut().display_mode = DisplayMode::Wireframe;
    execute(&mut h, Cmd::OpeningLoads);
    h.get_by_label("Add").click();
    h.run_steps(3);
    shot(&mut h, "openings_10_opening_loads_window");
    h.get_by_label("Close").click();
    h.run_steps(2);
    {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        s.view = ViewPlane::ThreeD;
        s.camera.set_view(-60.0, 32.0);
        s.fit_requested = true;
    }
    shot(&mut h, "openings_11_opening_loads_3d");
    h.state_mut().table_editor_mut().0.open = true;
    h.state_mut().table_editor_mut().0.set_table(keystone_app::tables::schema::TableId::Openings);
    shot(&mut h, "openings_12_openings_table");
}

/// Draw › Circular area… makes a disc of four quarter-circle edges (meshed);
/// Edit › Edit areas › Curved edges… lists them as arcs of that radius; the
/// analysis carries the load on the chords' polygon.
#[test]
fn circular_area_and_curved_edges_windows() {
    let mut h = harness(false);
    execute(&mut h, Cmd::CircularArea);
    h.get_by_label("OK").click();
    h.run_steps(3);
    let m = h.state().state().model.clone();
    let a = m.areas.first_id().expect("the circular area");
    assert!(m.areas[a].is_curved() && m.areas[a].curves.iter().all(|c| c.is_some()), "{}", h.state().state().status);
    assert!(m.areas[a].mesh.is_some(), "meshed");
    // Radius 3 m (the window's default) about the origin.
    let circle = std::f64::consts::PI * 9.0;
    assert!((m.area_size(a) - circle).abs() < 2e-3 * circle, "{}", m.area_size(a));
    {
        let s = h.state_mut().state_mut();
        s.selection.areas.insert(a);
    }
    execute(&mut h, Cmd::CurvedAreaEdges);
    assert_eq!(h.query_all_by_label("Arc").count(), 4, "four edges");
    assert!(h.query_by_label_contains("1: joints").is_some());
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    // Pinned corners with "restrain edges", a load, the analysis.
    {
        let s = h.state_mut().state_mut();
        let joints = s.model.areas[a].joints.iter().copied().collect();
        s.session.assign_restraint(&joints, [true, true, true, false, false, false], "pins");
        let mut case = None;
        s.edit("Load", |m| {
            m.areas[a].mesh.as_mut().unwrap().restrain_edges = true;
            let (p, c) = m.add_pattern_with_case("Q", PatternType::Live, 0.0);
            m.add_area_load(p, a, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 1e3 });
            case = Some(c);
        });
    }
    execute(&mut h, Cmd::Run);
    wait_for_results(&mut h);
    let s = h.state().state();
    let res = s.results.as_ref().unwrap_or_else(|| panic!("analysis failed: {:?}", s.messages));
    let q = s.model.cases.find("Q").unwrap();
    let keystone_solver::CaseResult::Static(st) = &res.cases[&q] else { panic!("static") };
    let area = s.model.area_size(a);
    assert!((st.base_reaction[2] - 1e3 * area).abs() < 1e-6 * 1e3 * area, "{:?} vs {area}", st.base_reaction);
}

/// Screenshots (GPU): the circular area window, the disc in plan and in 3D
/// with its mesh, and the curved edges window on it.
#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_curved_areas() {
    let mut h = harness(true);
    execute(&mut h, Cmd::CircularArea);
    shot(&mut h, "openings_13_circular_area_window");
    h.get_by_label("OK").click();
    h.run_steps(3);
    let a = h.state().state().model.areas.first_id().unwrap();
    h.state_mut().state_mut().selection.areas.insert(a);
    execute(&mut h, Cmd::CurvedAreaEdges);
    shot(&mut h, "openings_14_curved_edges_window");
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        s.display_mode = DisplayMode::Extruded;
        s.view = ViewPlane::ThreeD;
        s.camera.set_view(-60.0, 32.0);
        s.fit_requested = true;
        s.display.show_mesh = true;
    }
    shot(&mut h, "openings_15_circular_area_mesh_3d");
}
