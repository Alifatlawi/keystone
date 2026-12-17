//! Drawing aids: snap markers of every kind, the work plane in 3D, guide
//! lines, drawing a frame snapped to an intersection, typed lengths, the
//! Shift angle constraint, coordinate entry and formulas in numeric fields.
//! Drives the real application off-screen and saves a screenshot of each step.
//!
//! Needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test drawing_aids -- --ignored`

use eframe::egui::{self, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::drawing::{Guide, SnapKind, WorkPlaneMode};
use keystone_app::state::ViewPlane;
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
    Harness::builder().with_size([1280.0, 800.0]).with_accessibility_check(false).wgpu().build_eframe(|_cc| KeystoneApp::new(None))
}

/// A 3 x 2 bay grid (4 m) with one level at 3.5 m holding: a beam along
/// y = 2 from x = 0 to 10, a diagonal crossing it at (3, 2), and a slab panel
/// between grid lines x = 0..4, y = 4..8.
fn drawing_model() -> Model {
    let mut m = keystone_core::templates::with_legacy_test_combinations(templates::blank(3, 4.0, 2, 4.0, 1, 3.5));
    let sec = m.sections.first_id().expect("a frame section");
    let z = 3.5;
    let j = |m: &mut Model, x: f64, y: f64| m.add_joint([x, y, z]);
    let (a, b) = (j(&mut m, 0.0, 2.0), j(&mut m, 10.0, 2.0));
    m.add_frame(a, b, sec);
    let (c, d) = (j(&mut m, 2.0, 0.5), j(&mut m, 6.0, 6.5));
    m.add_frame(c, d, sec);
    let conc = m.materials.find("CONC").expect("concrete");
    let slab = m.shell_sections.insert(ShellSection::new("SLAB", conc, ShellKind::Shell, 0.2));
    let corners: Vec<JointId> = [(0.0, 4.0), (4.0, 4.0), (4.0, 8.0), (0.0, 8.0)].iter().map(|&(x, y)| j(&mut m, x, y)).collect();
    m.add_area(corners, slab);
    m
}

fn setup(h: &mut Harness<'_, KeystoneApp>, view: ViewPlane) {
    h.state_mut().state_mut().replace_model(drawing_model(), None);
    h.run_steps(3);
    h.get_by_label("One window").click();
    h.run_steps(2);
    {
        let s = h.state_mut().state_mut();
        s.view = view;
        s.fit_requested = true;
    }
    h.run_steps(3);
}

fn screen(h: &Harness<'_, KeystoneApp>, p: [f64; 3]) -> egui::Pos2 {
    let s = h.state().state();
    s.camera.project(s.viewport_rect, p)
}

fn hover(h: &mut Harness<'_, KeystoneApp>, pos: egui::Pos2) {
    h.hover_at(pos);
    h.run_steps(3);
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

/// Drags with the primary button held, in small steps.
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

/// The rectangle of the one open dialog window.
fn window_rect(h: &Harness<'_, KeystoneApp>) -> egui::Rect {
    h.ctx
        .memory(|m| m.layer_ids().filter(|l| l.order == egui::Order::Middle).find_map(|l| m.area_rect(l.id)))
        .expect("an open window")
}

fn last_hit(h: &Harness<'_, KeystoneApp>) -> keystone_app::drawing::SnapHit {
    h.state().state().aids.last_hit.expect("no drawing point under the pointer")
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() < 1e-9)
}

/// Hovers near `p` (a few pixels off) and checks the snap kind and point.
fn expect_snap(h: &mut Harness<'_, KeystoneApp>, p: [f64; 3], kind: SnapKind, name: &str) {
    let pos = screen(h, p) + egui::vec2(3.0, -2.0);
    hover(h, pos);
    let hit = last_hit(h);
    assert_eq!(hit.kind, kind, "{name}: snapped to {:?} at {:?}", hit.kind, hit.point);
    if !matches!(kind, SnapKind::OnLine | SnapKind::OnGuide | SnapKind::WorkPlane) {
        assert!(near(hit.point, p), "{name}: {:?} instead of {p:?}", hit.point);
    }
    shot(h, name);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_drawing_snap_markers() {
    let mut h = harness();
    setup(&mut h, ViewPlane::Plan(1));
    h.get_by_label("Frame").click();
    h.run_steps(2);
    // Turn on the snaps that are off by default from the tool strip.
    h.get_by_label("Snap on frames").click();
    h.get_by_label("Snap to edge midpoints").click();
    h.run_steps(2);
    {
        let snap = h.state().state().snap;
        assert!(snap.joints && snap.grid && snap.ends_mid && snap.intersections && snap.perpendicular && snap.on_line && snap.area_mid && snap.guides);
    }
    h.state_mut().state_mut().aids.guides.push(Guide { a: [6.5, 0.0, 3.5], b: [6.5, 1.0, 3.5] });
    h.run_steps(2);

    expect_snap(&mut h, [0.0, 2.0, 3.5], SnapKind::Joint, "da_01_snap_joint");
    expect_snap(&mut h, [12.0, 8.0, 3.5], SnapKind::Grid, "da_02_snap_grid_point");
    expect_snap(&mut h, [5.0, 2.0, 3.5], SnapKind::Midpoint, "da_03_snap_midpoint");
    expect_snap(&mut h, [3.0, 2.0, 3.5], SnapKind::Intersection, "da_04_snap_frame_crossing");
    expect_snap(&mut h, [4.0, 2.0, 3.5], SnapKind::Intersection, "da_05_snap_frame_grid_crossing");
    expect_snap(&mut h, [6.5, 2.0, 3.5], SnapKind::Intersection, "da_06_snap_guide_crossing");
    expect_snap(&mut h, [0.0, 6.0, 3.5], SnapKind::EdgeMidpoint, "da_07_snap_edge_midpoint");
    expect_snap(&mut h, [1.7, 2.0, 3.5], SnapKind::OnLine, "da_08_snap_on_frame");
    {
        let p = last_hit(&h).point;
        assert!((p[1] - 2.0).abs() < 1e-9 && (p[0] - 1.7).abs() < 0.1, "on frame: {p:?}");
    }
    expect_snap(&mut h, [6.5, 6.0, 3.5], SnapKind::OnGuide, "da_09_snap_on_guide");
    {
        let p = last_hit(&h).point;
        assert!((p[0] - 6.5).abs() < 1e-9, "on guide: {p:?}");
    }
    expect_snap(&mut h, [9.3, 6.3, 3.5], SnapKind::WorkPlane, "da_10_free_point");

    // End points show when joints are not snapped to.
    h.get_by_label("Snap to joints").click();
    h.run_steps(2);
    expect_snap(&mut h, [10.0, 2.0, 3.5], SnapKind::End, "da_11_snap_end_point");
    h.get_by_label("Snap to joints").click();
    h.run_steps(2);

    // Perpendicular foot from the start point onto the beam, with the length readout.
    h.state_mut().state_mut().draw_from = Some([7.0, 6.0, 3.5]);
    expect_snap(&mut h, [7.0, 2.0, 3.5], SnapKind::Perpendicular, "da_12_snap_perpendicular");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().state().draw_from, None);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_drawing_frames_with_aids() {
    let mut h = harness();
    setup(&mut h, ViewPlane::Plan(1));
    h.get_by_label("Frame").click();
    h.run_steps(2);
    let frames = h.state().state().model.frames.len();

    // A frame from the crossing of the two existing frames to a grid point.
    let pos = screen(&h, [3.0, 2.0, 3.5]) + egui::vec2(4.0, 3.0);
    click(&mut h, pos);
    assert_eq!(h.state().state().draw_from, Some([3.0, 2.0, 3.5]), "start not snapped to the crossing");
    let pos = screen(&h, [12.0, 8.0, 3.5]) + egui::vec2(-3.0, 2.0);
    click(&mut h, pos);
    let new_frame = |h: &Harness<'_, KeystoneApp>| {
        let m = &h.state().state().model;
        let id = m.frames.ids().last().unwrap();
        m.frame_endpoints(id)
    };
    assert_eq!(h.state().state().model.frames.len(), frames + 1);
    let (a, b) = new_frame(&h);
    assert!(near(a, [3.0, 2.0, 3.5]) && near(b, [12.0, 8.0, 3.5]), "drawn from {a:?} to {b:?}");
    shot(&mut h, "da_20_frame_from_crossing");

    // Typed length: point down the grid line and type 2*1.5, Enter.
    let pos = screen(&h, [12.0, 4.0, 3.5]);
    hover(&mut h, pos);
    for t in ["2", "*", "1.5"] {
        h.event(egui::Event::Text(t.into()));
    }
    h.run_steps(2);
    assert_eq!(h.state().state().aids.typed, "2*1.5");
    shot(&mut h, "da_21_typed_length");
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    let (a, b) = new_frame(&h);
    assert!(near(a, [12.0, 8.0, 3.5]) && near(b, [12.0, 5.0, 3.5]), "typed length frame {a:?} to {b:?}");
    assert_eq!(h.state().state().draw_from, Some([12.0, 5.0, 3.5]));

    // Shift holds the direction to a multiple of 45 degrees.
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT));
    let off_axis = screen(&h, [9.7, 4.3, 3.5]);
    hover(&mut h, off_axis);
    let hit = last_hit(&h);
    assert!(hit.constrained);
    assert!((hit.point[1] - 5.0).abs() < 1e-9, "not held horizontal: {:?}", hit.point);
    shot(&mut h, "da_22_shift_constraint");
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::default()));
    h.run_steps(2);

    // Coordinate entry in the status bar: relative point.
    let field = h.get_by_role_and_label(Role::TextInput, "Point");
    field.click();
    h.run_steps(2);
    h.event(egui::Event::Text("@0, span_free, 0".into()));
    h.run_steps(1);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert!(h.state().state().status.starts_with("Point entry:"), "{}", h.state().state().status);
    h.state_mut().state_mut().aids.command = "@-2, 0, 0".into();
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, "Point").click();
    h.run_steps(1);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    let (a, b) = new_frame(&h);
    assert!(near(a, [12.0, 5.0, 3.5]) && near(b, [10.0, 5.0, 3.5]), "entered frame {a:?} to {b:?}");
    shot(&mut h, "da_23_coordinate_entry");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_drawing_work_plane_3d() {
    let mut h = harness();
    setup(&mut h, ViewPlane::ThreeD);
    h.get_by_label("Frame").click();
    h.run_steps(2);
    // Automatic: the level under the pointer (the slab level here).
    let p = screen(&h, [9.0, 6.0, 3.5]);
    hover(&mut h, p);
    let hit = last_hit(&h);
    assert_eq!(hit.kind, SnapKind::WorkPlane);
    assert!((hit.point[2] - 3.5).abs() < 1e-9, "auto level {:?}", hit.point);
    shot(&mut h, "da_30_work_plane_auto");

    // XY at Z = 0 from the work plane window, with rounding to 0.5 m.
    h.get_by_label("Draw").click();
    h.run_steps(2);
    h.get_by_label("Work plane…").click();
    h.run_steps(2);
    h.get_by_label("XY plane at Z").click();
    h.get_by_label("Round free points to").click();
    h.run_steps(2);
    h.state_mut().state_mut().aids.increment = 0.5;
    assert_eq!(h.state().state().aids.work_plane, WorkPlaneMode::XY(0.0));
    // The window opens centred over the model (P9-3); move it to the right edge by its title
    // bar, as a user would, so the pointer reaches the work plane. It stays open for "Pick 3
    // points…" below.
    let r = window_rect(&h);
    let vp = h.state().state().viewport_rect;
    let title = egui::pos2(r.center().x, r.top() + 15.0);
    drag(&mut h, title, title + egui::vec2(vp.right() - 40.0 - r.left(), vp.bottom() - r.height() - r.top()));
    let target = screen(&h, [9.1, 6.2, 0.0]);
    assert!(!window_rect(&h).contains(target), "the work plane window still covers the target");
    hover(&mut h, target);
    let hit = last_hit(&h);
    assert_eq!(hit.kind, SnapKind::WorkPlane);
    assert!(near(hit.point, [9.0, 6.0, 0.0]), "rounded free point {:?}", hit.point);
    shot(&mut h, "da_31_work_plane_xy0_window");

    // Draw a frame on the work plane between two free points.
    let frames = h.state().state().model.frames.len();
    let pos = screen(&h, [9.1, 6.2, 0.0]);
    click(&mut h, pos);
    let pos = screen(&h, [10.9, 1.1, 0.0]);
    click(&mut h, pos);
    assert_eq!(h.state().state().model.frames.len(), frames + 1);
    let m = &h.state().state().model;
    let (a, b) = m.frame_endpoints(m.frames.ids().last().unwrap());
    assert!(near(a, [9.0, 6.0, 0.0]) && near(b, [11.0, 1.0, 0.0]), "work plane frame {a:?} to {b:?}");

    // A vertical work plane through three picked points.
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    h.get_by_label("Pick 3 points…").click();
    h.run_steps(2);
    for q in [[0.0, 0.0, 0.0], [12.0, 0.0, 0.0], [0.0, 0.0, 3.5]] {
        let pos = screen(&h, q);
        click(&mut h, pos);
    }
    assert_eq!(h.state().state().aids.work_plane, WorkPlaneMode::Points([[0.0, 0.0, 0.0], [12.0, 0.0, 0.0], [0.0, 0.0, 3.5]]));
    let pos = screen(&h, [7.2, 0.0, 2.1]);
    hover(&mut h, pos);
    let hit = last_hit(&h);
    assert_eq!(hit.kind, SnapKind::WorkPlane);
    assert!(hit.point[1].abs() < 1e-9, "point on the XZ plane {:?}", hit.point);
    shot(&mut h, "da_32_work_plane_three_points");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_drawing_guide_lines() {
    let mut h = harness();
    setup(&mut h, ViewPlane::Plan(1));
    h.get_by_label("View").click();
    h.run_steps(2);
    h.get_by_label("Guide lines…").click();
    h.run_steps(2);
    // Offset of the first grid line (A, x = 0) by 1 m.
    h.get_by_label("Add offset guide").click();
    h.run_steps(2);
    // Parallel to the selected beam at 1 m.
    let beam = h.state().state().model.frames.ids().next().unwrap();
    h.state_mut().state_mut().selection.frames.insert(beam);
    h.run_steps(2);
    h.get_by_label("Add parallel").click();
    h.run_steps(2);
    let guides = h.state().state().aids.guides.clone();
    assert_eq!(guides.len(), 2);
    assert!(guides[0].a[0] == 1.0 && guides[0].b[0] == 1.0 && guides[0].a[2] == 3.5, "offset guide {:?}", guides[0]);
    assert!(guides[1].a[1] == 3.0 && guides[1].b[1] == 3.0, "parallel guide {:?}", guides[1]);
    h.state_mut().state_mut().selection.clear();
    h.get_by_label("Close window").click();
    h.run_steps(2);
    // Their crossing snaps.
    h.get_by_label("Frame").click();
    h.run_steps(2);
    let pos = screen(&h, [1.0, 3.0, 3.5]) + egui::vec2(2.0, 3.0);
    hover(&mut h, pos);
    let hit = last_hit(&h);
    assert_eq!(hit.kind, SnapKind::Intersection);
    assert!(near(hit.point, [1.0, 3.0, 3.5]));
    shot(&mut h, "da_40_guide_lines");
    h.get_by_label("View").click();
    h.run_steps(2);
    h.get_by_label("Guide lines…").click();
    h.run_steps(2);
    shot(&mut h, "da_41_guides_window");
    // Delete the first from the window.
    h.get_all_by_label("Delete").next().expect("delete button").click();
    h.run_steps(2);
    assert_eq!(h.state().state().aids.guides.len(), 1);
    shot(&mut h, "da_42_guide_deleted");
}

/// The spin button to the right of the label `label` inside the window titled `window`.
fn field_right_of(h: &Harness<'_, KeystoneApp>, label: &str) -> egui::Rect {
    let l = h.get_by_label(label).rect();
    h.get_all_by_role(Role::SpinButton)
        .map(|n| n.rect())
        .filter(|r| (r.center().y - l.center().y).abs() < 6.0 && r.left() > l.right())
        .min_by(|a, b| a.left().total_cmp(&b.left()))
        .expect("field")
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_formula_in_fields() {
    let mut h = harness();
    setup(&mut h, ViewPlane::Plan(1));
    // Define > Parameters: span = 2 * 3.
    h.get_by_label("Define").click();
    h.run_steps(2);
    h.get_by_label("Parameters…").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "Name").click();
    h.event(egui::Event::Text("span".into()));
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, "Value").click();
    h.event(egui::Event::Text("2 * 3".into()));
    h.run_steps(1);
    h.get_by_label("Add").click();
    h.run_steps(2);
    assert_eq!(h.state().state().model.parameters.get("span"), Some(&6.0));
    // A bad name is refused with a message.
    h.get_by_role_and_label(Role::TextInput, "Name").click();
    h.event(egui::Event::Text("sin".into()));
    h.get_by_label("Add").click();
    h.run_steps(2);
    assert_eq!(h.state().state().model.parameters.len(), 1);
    shot(&mut h, "da_50_parameters_window");
    // Undo removes the parameter, redo brings it back.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    assert!(h.state().state().model.parameters.is_empty());
    h.key_press_modifiers(egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT), egui::Key::Z);
    h.run_steps(2);
    assert_eq!(h.state().state().model.parameters.get("span"), Some(&6.0));
    h.get_by_label("Close window").click();
    h.run_steps(2);

    // Move the beam's joints by span/2 + 0.3 typed into the dX field.
    let (ja, jb) = {
        let m = &h.state().state().model;
        let f = m.frames.ids().next().unwrap();
        (m.frames[f].joint_i, m.frames[f].joint_j)
    };
    {
        let s = h.state_mut().state_mut();
        s.selection.joints.insert(ja);
        s.selection.joints.insert(jb);
    }
    h.get_by_label("Edit").click();
    h.run_steps(2);
    h.get_by_label("Move…").click();
    h.run_steps(3);
    let dx = field_right_of(&h, "dX");
    click(&mut h, dx.center());
    h.event(egui::Event::Text("span/2 + 0.3".into()));
    h.run_steps(2);
    shot(&mut h, "da_51_formula_typed");
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    hover(&mut h, dx.center());
    h.run_steps(30);
    shot(&mut h, "da_52_formula_evaluated");
    // An invalid formula is not applied and shows an error.
    let dy = field_right_of(&h, "dY");
    click(&mut h, dy.center());
    h.event(egui::Event::Text("span/(1-1)".into()));
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    hover(&mut h, dy.center());
    h.run_steps(30);
    shot(&mut h, "da_53_formula_error");
    h.get_by_role_and_label(Role::Button, "Move").click();
    h.run_steps(3);
    let m = &h.state().state().model;
    assert!(near(m.joints[ja].position, [3.3, 2.0, 3.5]), "moved to {:?}", m.joints[ja].position);
    assert!(near(m.joints[jb].position, [13.3, 2.0, 3.5]), "moved to {:?}", m.joints[jb].position);
}
