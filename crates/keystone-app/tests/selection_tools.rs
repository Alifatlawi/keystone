//! Selection and organisation tools in the workbench: polygon and lasso
//! selection (window and crossing), selecting and assigning on similar
//! floors (one undo step), the group brush (Assign › To group by clicking),
//! colour by group, find by label and select in plane by three points.
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test selection_tools -- --ignored --test-threads=1`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_app::state::{ColorMode, DisplayMode, SelectShape, ViewPlane};
use keystone_app::tables::schema::TableId;
use keystone_core::edit::FloorScope;
use keystone_core::groups::{ObjectKind, ObjectSet};
use keystone_core::model::storeys::{self, StoreySource};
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

/// A 2 × 2 bay frame (x 0, 6, 12; y 0, 5, 10) of four 3.5 m storeys whose
/// storeys 3 and 4 are similar to storey 2 (floor at z = 7).
fn building() -> Model {
    let mut m = keystone_core::templates::with_legacy_test_combinations(templates::space_frame(2, 6.0, 2, 5.0, 4, 3.5));
    let mut st = storeys::generate(&m, &StoreySource::GridZ, None).unwrap().storeys;
    let master = st[1].name.clone();
    st[2].similar_to = Some(master.clone());
    st[3].similar_to = Some(master);
    m.set_storeys(st);
    m
}

fn harness(gpu: bool) -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
    let b = if gpu { b.wgpu() } else { b };
    let mut h = b.build_eframe(|_cc| KeystoneApp::new(None));
    h.state_mut().state_mut().replace_model(building(), None);
    h.run_steps(3);
    h.get_by_label("One window").click();
    h.run_steps(2);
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

/// The plan of the floor at `z`, fitted.
fn plan(h: &mut Harness<'_, KeystoneApp>, z: f64) {
    let s = h.state_mut().state_mut();
    let k = s.model.grid.z.iter().position(|&g| (g - z).abs() < 1e-9).unwrap();
    s.view = ViewPlane::Plan(k);
    s.display_mode = DisplayMode::Wireframe;
    s.fit_requested = true;
    h.run_steps(4);
}

fn screen(h: &Harness<'_, KeystoneApp>, p: [f64; 3]) -> egui::Pos2 {
    let s = h.state().state();
    s.camera.project(s.viewport_rect, p)
}

fn click_with(h: &mut Harness<'_, KeystoneApp>, pos: egui::Pos2, modifiers: egui::Modifiers) {
    h.hover_at(pos);
    h.step();
    h.step();
    h.event(egui::Event::ModifiersChanged(modifiers));
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers });
        h.step();
    }
    h.event(egui::Event::ModifiersChanged(Default::default()));
    // Wait out the double-click time between clicks.
    h.run_steps(8);
}

fn click(h: &mut Harness<'_, KeystoneApp>, pos: egui::Pos2) {
    click_with(h, pos, Default::default());
}

/// A drag through `path` with the primary button.
fn drag(h: &mut Harness<'_, KeystoneApp>, path: &[egui::Pos2]) {
    h.hover_at(path[0]);
    h.step();
    h.event(egui::Event::PointerButton { pos: path[0], button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
    h.step();
    for w in path.windows(2) {
        for k in 1..=4 {
            h.hover_at(w[0] + (w[1] - w[0]) * (k as f32 / 4.0));
            h.step();
        }
    }
    let last = *path.last().unwrap();
    h.event(egui::Event::PointerButton { pos: last, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
    h.step();
    h.remove_cursor();
    h.run_steps(2);
}

fn steps(h: &Harness<'_, KeystoneApp>) -> usize {
    h.state().state().history().descriptions.len()
}

/// Plan corners (x, y) at height `z` as screen points.
fn outline(h: &Harness<'_, KeystoneApp>, z: f64, pts: &[(f64, f64)]) -> Vec<egui::Pos2> {
    pts.iter().map(|&(x, y)| screen(h, [x, y, z])).collect()
}

/// Around the first bay column (x −1 .. 7, all y), clockwise as seen in the
/// plan: a window.
const AROUND: [(f64, f64); 4] = [(-1.0, -1.0), (-1.0, 11.0), (7.0, 11.0), (7.0, -1.0)];

fn frames_at(m: &Model, z: f64) -> usize {
    m.frames.ids().filter(|&f| {
        let (a, b) = m.frame_endpoints(f);
        (a[2] - z).abs() < 1e-9 && (b[2] - z).abs() < 1e-9
    }).count()
}

fn selected_frames_at(h: &Harness<'_, KeystoneApp>, z: f64) -> usize {
    let s = h.state().state();
    s.selection.frames.iter().filter(|&&f| {
        let (a, b) = s.model.frame_endpoints(f);
        (a[2] - z).abs() < 1e-9 && (b[2] - z).abs() < 1e-9
    }).count()
}

#[test]
fn polygon_and_lasso_window_and_crossing() {
    let mut h = harness(false);
    plan(&mut h, 7.0);
    execute(&mut h, Cmd::SelectPolygon);
    assert_eq!(h.state().state().select_shape, SelectShape::Polygon);
    // Window (clockwise on screen): the joints at x = 0 and 6 and the seven
    // beams between them; closed by clicking the first corner.
    let pts = outline(&h, 7.0, &AROUND);
    for p in &pts {
        click(&mut h, *p);
    }
    assert_eq!(h.state().state().polygon.points.len(), 4);
    click(&mut h, pts[0]);
    {
        let s = h.state().state();
        assert!(s.polygon.points.is_empty(), "closed");
        assert_eq!(s.selection.joints.len(), 6, "{}", s.status);
        assert_eq!(s.selection.frames.len(), 7);
    }
    // Crossing (counter-clockwise on screen), closed with Enter: the beams
    // from x = 6 to 12 cross its right edge.
    for p in pts.iter().rev() {
        click(&mut h, *p);
    }
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().state().selection.frames.len(), 10);
    // Escape cancels a polygon in progress.
    click(&mut h, pts[0]);
    click(&mut h, pts[1]);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().state().polygon.points.is_empty());

    // Lasso: a freehand drag around the same bays; the same rules.
    execute(&mut h, Cmd::SelectLasso);
    let mut path = outline(&h, 7.0, &[(-1.0, -1.0), (-1.5, 5.0), (-1.0, 11.0), (3.0, 11.5), (7.0, 11.0), (7.5, 5.0), (7.0, -1.0), (3.0, -1.5)]);
    path.push(path[0]);
    drag(&mut h, &path);
    assert_eq!(h.state().state().selection.frames.len(), 7, "{}", h.state().state().status);
    path.reverse();
    drag(&mut h, &path);
    assert_eq!(h.state().state().selection.frames.len(), 10);
    // Selection changes are not undo steps.
    assert_eq!(h.state().state().history().descriptions.len(), 1);
    execute(&mut h, Cmd::SelectLasso);
    assert_eq!(h.state().state().select_shape, SelectShape::Box);
}

#[test]
fn selecting_and_assigning_on_similar_floors() {
    let mut h = harness(false);
    plan(&mut h, 7.0);
    let m = h.state().state().model.clone();
    let beams_per_floor = frames_at(&m, 7.0);
    assert_eq!(beams_per_floor, 12);
    // A box around the whole floor of storey 2 with similar floors: the
    // same beams on the floors of storeys 3 and 4 come along (not storey 1).
    h.state_mut().state_mut().floor_scope = FloorScope::Similar;
    let (a, b) = (screen(&h, [-1.0, 11.0, 7.0]), screen(&h, [13.0, -1.0, 7.0]));
    drag(&mut h, &[a, b]);
    assert_eq!(selected_frames_at(&h, 7.0), 12);
    assert_eq!(selected_frames_at(&h, 10.5), 12);
    assert_eq!(selected_frames_at(&h, 14.0), 12);
    assert_eq!(selected_frames_at(&h, 3.5), 0);
    assert!(h.state().state().status.contains("similar floors"), "{}", h.state().state().status);
    // A click on one beam (replacing the selection) takes its counterparts;
    // Shift-click on it again drops all three.
    let beam = screen(&h, [3.0, 0.0, 7.0]);
    click(&mut h, beam);
    assert_eq!(h.state().state().selection.frames.len(), 3);
    click_with(&mut h, beam, egui::Modifiers::SHIFT);
    assert!(h.state().state().selection.frames.is_empty());

    // Assigning: one beam selected on this floor only, then the scope set to
    // similar floors: Assign › Drawing section gives the section to the
    // three corresponding beams in one undo step.
    h.state_mut().state_mut().floor_scope = FloorScope::One;
    click(&mut h, beam);
    assert_eq!(h.state().state().selection.frames.len(), 1);
    let first = *h.state().state().selection.frames.first().unwrap();
    let new_section = {
        let s = h.state_mut().state_mut();
        let mat = s.model.materials.ids().next().unwrap();
        let id = s.model.sections.insert(FrameSection::new("BIG", mat, SectionShape::Rectangle { depth: 0.8, width: 0.4 }));
        s.active_section = Some(id);
        s.floor_scope = FloorScope::Similar;
        id
    };
    let before = steps(&h);
    let targets = h.state().state().assign_targets();
    assert_eq!(targets.frames.len(), 3);
    assert!(targets.frames.contains(&first));
    execute(&mut h, Cmd::AssignSection);
    let s = h.state().state();
    assert_eq!(steps(&h), before + 1, "one undo step");
    assert_eq!(s.model.frames.values().filter(|f| f.section == new_section).count(), 3);
    assert_eq!(s.selection.frames.len(), 1, "the selection itself is unchanged");
    h.state_mut().state_mut().undo();
    assert_eq!(h.state().state().model.frames.values().filter(|f| f.section == new_section).count(), 0);
}

#[test]
fn group_brush_assigns_by_clicking_in_one_undo_step_each() {
    let mut h = harness(false);
    plan(&mut h, 7.0);
    {
        let s = h.state_mut().state_mut();
        let r = s.session.create_group("EDGE", &ObjectSet::default());
        s.apply(r);
        s.session.analyze().unwrap();
    }
    let g = h.state().state().model.groups.find("EDGE").unwrap();
    execute(&mut h, Cmd::GroupBrush);
    assert_eq!(h.state().state().group_brush, Some(g));
    let before = steps(&h);
    // A click adds the beam (and, with similar floors, its counterparts).
    h.state_mut().state_mut().floor_scope = FloorScope::Similar;
    let beam = screen(&h, [3.0, 0.0, 7.0]);
    click(&mut h, beam);
    {
        let s = h.state().state();
        assert_eq!(s.model.groups[g].objects.frames.len(), 3, "{}", s.status);
        assert!(s.selection.is_empty(), "the brush does not select");
        assert!(s.results.is_some(), "group edits keep the analysis results");
    }
    assert_eq!(steps(&h), before + 1);
    // A drag around the second column line adds its joints and beams (one step).
    let (a, b) = (screen(&h, [5.0, 11.0, 7.0]), screen(&h, [7.0, -1.0, 7.0]));
    h.state_mut().state_mut().floor_scope = FloorScope::One;
    drag(&mut h, &[a, b]);
    assert_eq!(steps(&h), before + 2);
    let objects = h.state().state().model.groups[g].objects.clone();
    assert_eq!((objects.joints.len(), objects.frames.len()), (3, 5));
    // Shift-click removes; undo restores; Escape ends the brush.
    click_with(&mut h, beam, egui::Modifiers::SHIFT);
    assert_eq!(h.state().state().model.groups[g].objects.frames.len(), 4);
    h.state_mut().state_mut().undo();
    assert_eq!(h.state().state().model.groups[g].objects.frames.len(), 5);
    h.state_mut().state_mut().undo();
    assert_eq!(h.state().state().model.groups[g].objects.frames.len(), 3);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().state().group_brush, None);
}

#[test]
fn colour_by_group_find_and_plane() {
    let mut h = harness(false);
    // Two groups; "B" left out of the colouring.
    let (ga, gb, beam, col) = {
        let s = h.state_mut().state_mut();
        let m = &s.model;
        let beam = m.frames.ids().find(|&f| {
            let (a, b) = m.frame_endpoints(f);
            a[2] == 7.0 && b[2] == 7.0
        }).unwrap();
        let col = m.frames.ids().find(|&f| {
            let (a, b) = m.frame_endpoints(f);
            a[2] != b[2]
        }).unwrap();
        let r = s.session.create_group("A", &ObjectSet { frames: [beam].into(), ..Default::default() });
        s.apply(r);
        let r = s.session.create_group("B", &ObjectSet { frames: [beam, col].into(), ..Default::default() });
        s.apply(r);
        (s.model.groups.find("A").unwrap(), s.model.groups.find("B").unwrap(), beam, col)
    };
    {
        let s = h.state_mut().state_mut();
        s.display.color_mode = ColorMode::Group;
        let c = keystone_app::selection::group_colours(s).unwrap();
        let ca = keystone_render::mesh_builder::group_color(&s.model, ga);
        let cb = keystone_render::mesh_builder::group_color(&s.model, gb);
        assert_eq!((c.frames.get(&beam), c.frames.get(&col)), (Some(&ca), Some(&cb)));
        s.display.uncoloured_groups.insert(ga);
        let c = keystone_app::selection::group_colours(s).unwrap();
        assert_eq!(c.frames.get(&beam), Some(&cb), "B takes over");
        s.display.color_mode = ColorMode::Section;
        assert!(keystone_app::selection::group_colours(s).is_none());
    }
    h.run_steps(2);

    // Find by label: a column, from the plan of a floor (it is not in the
    // plan, so the window turns to 3D); the arrow goes with the next click.
    plan(&mut h, 7.0);
    execute(&mut h, Cmd::FindObject);
    let label = h.state().state().model.frames[col].name.clone();
    {
        let (w, s) = h.state_mut().find_window();
        assert!(w.open);
        w.kind = Some(ObjectKind::Frame);
        w.text = label.clone();
        let _ = s;
    }
    h.run_steps(2);
    h.get_by_label("Find").click();
    h.run_steps(3);
    {
        let s = h.state().state();
        assert_eq!(s.selection.frames, [col].into(), "{}", s.status);
        assert_eq!(s.find_marker.len(), 1);
        assert_eq!(s.view, ViewPlane::ThreeD);
    }
    h.state_mut().find_window().0.open = false;
    h.run_steps(2);
    let empty = h.state().state().viewport_rect.left_top() + egui::vec2(30.0, 60.0);
    click(&mut h, empty);
    assert!(h.state().state().find_marker.is_empty());
    assert_eq!(h.state_mut().state_mut().find_and_show(None, "no such label"), 0);

    // Select in plane by three points: the frame line y = 0 (picked points
    // need not be joints).
    execute(&mut h, Cmd::SelectPlanePoints);
    for p in [[1.0, 0.0, 0.0], [12.0, 0.0, 2.0], [4.0, 0.0, 14.0]] {
        keystone_app::drawing::place_point(h.state_mut().state_mut(), p);
    }
    h.run_steps(2);
    let s = h.state().state();
    assert!(s.aids.picking.is_none());
    // 3 × 5 joints, 3 × 4 columns and 2 × 4 beams in the plane y = 0.
    assert_eq!((s.selection.joints.len(), s.selection.frames.len()), (15, 20), "{}", s.status);
}

#[test]
fn groups_table_lists_and_edits_groups() {
    let mut h = harness(false);
    {
        let s = h.state_mut().state_mut();
        let f = s.model.frames.first_id().unwrap();
        let r = s.session.create_group("CORE", &ObjectSet { frames: [f].into(), ..Default::default() });
        s.apply(r);
    }
    h.state_mut().table_editor_mut().0.open = true;
    h.state_mut().table_editor_mut().0.set_table(TableId::Groups);
    h.run_steps(3);
    assert!(h.query_by_label("CORE").is_some(), "the group's row");
    assert!(TableId::Groups.keeps_results());
}

/// Screenshots (GPU): polygon and lasso in progress, selection on similar
/// floors, colour by group with its legend, the find marker and the groups table.
#[test]
#[ignore = "needs a GPU adapter; writes screenshots"]
fn selection_screenshots() {
    let mut h = harness(true);
    plan(&mut h, 7.0);
    h.state_mut().state_mut().display_mode = DisplayMode::Extruded;
    execute(&mut h, Cmd::SelectPolygon);
    let pts = outline(&h, 7.0, &[(-1.0, -1.0), (7.0, -1.0), (8.0, 6.0), (2.0, 11.0), (-1.0, 8.0)]);
    for p in &pts[..4] {
        click(&mut h, *p);
    }
    h.hover_at(pts[4]);
    shot(&mut h, "selection_01_polygon_window");
    click(&mut h, pts[4]);
    click(&mut h, pts[0]);
    shot(&mut h, "selection_02_polygon_selected");
    execute(&mut h, Cmd::SelectLasso);
    let path = outline(&h, 7.0, &[(13.0, 11.0), (9.0, 11.5), (5.0, 9.0), (5.5, 4.0), (9.0, 1.0), (13.0, 2.0)]);
    h.hover_at(path[0]);
    h.step();
    h.event(egui::Event::PointerButton { pos: path[0], button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
    for w in path.windows(2) {
        for k in 1..=4 {
            h.hover_at(w[0] + (w[1] - w[0]) * (k as f32 / 4.0));
            h.step();
        }
    }
    shot(&mut h, "selection_03_lasso_crossing");
    h.event(egui::Event::PointerButton { pos: path[5], button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
    h.run_steps(3);
    execute(&mut h, Cmd::SelectLasso);
    // Similar floors: a box on the floor of storey 2 selects storeys 3 and 4 too.
    h.state_mut().state_mut().floor_scope = FloorScope::Similar;
    let (a, b) = (screen(&h, [-1.0, 11.0, 7.0]), screen(&h, [13.0, -1.0, 7.0]));
    drag(&mut h, &[a, b]);
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.camera.set_view(-58.0, 22.0);
        s.fit_requested = true;
    }
    shot(&mut h, "selection_04_similar_floors_3d");
    // Colour by group with the legend.
    {
        let s = h.state_mut().state_mut();
        let m = &s.model;
        let cols: std::collections::BTreeSet<FrameId> = m.frames.ids().filter(|&f| { let (a, b) = m.frame_endpoints(f); a[2] != b[2] }).collect();
        let roof: std::collections::BTreeSet<FrameId> = m.frames.ids().filter(|&f| { let (a, b) = m.frame_endpoints(f); a[2] == 14.0 && b[2] == 14.0 }).collect();
        for (name, frames) in [("Columns", cols), ("Roof beams", roof)] {
            let r = s.session.create_group(name, &ObjectSet { frames, ..Default::default() });
            s.apply(r);
        }
        s.selection.clear();
        s.display.color_mode = ColorMode::Group;
    }
    shot(&mut h, "selection_05_colour_by_group");
    // The find marker.
    let label = h.state().state().model.frames.values().nth(5).unwrap().name.clone();
    h.state_mut().state_mut().find_and_show(None, &label);
    shot(&mut h, "selection_06_find_marker");
    // The groups table.
    h.state_mut().table_editor_mut().0.open = true;
    h.state_mut().table_editor_mut().0.set_table(TableId::Groups);
    shot(&mut h, "selection_07_groups_table");
}
