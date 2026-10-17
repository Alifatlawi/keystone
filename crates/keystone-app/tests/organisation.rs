//! Organisation and selection, continued: locked groups (refused edits with
//! the group named), the current group that drawn objects join (status
//! bar), joints coloured by group and a clickable colour-by-group legend;
//! rhomboid, ellipse and ring selection; select in plane by a polygon
//! boundary; find FE elements and FE nodes by number; named property sets;
//! the joint constraints in the navigator; reactions in joint local axes.
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test organisation -- --ignored --test-threads=1`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_app::state::{ColorMode, DisplayMode, SelectShape, Tool, ViewPlane};
use keystone_core::groups::ObjectSet;
use keystone_core::*;
use std::collections::BTreeSet;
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

/// A 2 × 2 bay frame (x 0, 6, 12; y 0, 5, 10) of four 3.5 m storeys.
fn building() -> Model {
    keystone_core::templates::with_legacy_test_combinations(templates::space_frame(2, 6.0, 2, 5.0, 4, 3.5))
}

fn harness_with(m: Model, gpu: bool) -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
    let b = if gpu { b.wgpu() } else { b };
    let mut h = b.build_eframe(|_cc| KeystoneApp::new(None));
    h.state_mut().state_mut().replace_model(m, None);
    h.run_steps(3);
    h.get_by_label("One window").click();
    h.run_steps(2);
    h
}

fn harness(gpu: bool) -> Harness<'static, KeystoneApp> {
    harness_with(building(), gpu)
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

/// Plan points (x, y) at height `z` as screen points.
fn at(h: &Harness<'_, KeystoneApp>, z: f64, pts: &[(f64, f64)]) -> Vec<egui::Pos2> {
    pts.iter().map(|&(x, y)| screen(h, [x, y, z])).collect()
}

fn selected(h: &Harness<'_, KeystoneApp>) -> (usize, usize) {
    let s = &h.state().state().selection;
    (s.joints.len(), s.frames.len())
}

fn beams_at(m: &Model, z: f64) -> BTreeSet<FrameId> {
    m.frames
        .ids()
        .filter(|&f| {
            let (a, b) = m.frame_endpoints(f);
            (a[2] - z).abs() < 1e-9 && (b[2] - z).abs() < 1e-9
        })
        .collect()
}

#[test]
fn locked_group_refuses_edits_and_current_group_takes_drawn_objects() {
    let mut h = harness(false);
    let roof = beams_at(&h.state().state().model, 14.0);
    {
        let s = h.state_mut().state_mut();
        let r = s.session.create_group("ROOF", &ObjectSet { frames: roof.clone(), ..Default::default() });
        s.apply(r);
        let r = s.session.create_group("NEW", &ObjectSet::default());
        s.apply(r);
    }
    let (roof_g, new_g) = {
        let m = &h.state().state().model;
        (m.groups.find("ROOF").unwrap(), m.groups.find("NEW").unwrap())
    };
    // Lock from the navigator's group menu command.
    {
        let s = h.state_mut().state_mut();
        let r = s.session.set_group_locked(roof_g, true);
        s.apply(r);
    }
    h.run_steps(2);
    // Deleting a locked roof beam (Backspace) is refused and the status line says why.
    let beam = *roof.iter().next().unwrap();
    h.state_mut().state_mut().selection.frames = [beam].into();
    h.key_press(egui::Key::Backspace);
    h.run_steps(3);
    {
        let s = h.state().state();
        assert!(s.model.frames.contains(beam));
        assert!(s.status.contains("group ROOF is locked"), "{}", s.status);
        assert!(s.status.contains(&s.model.frames[beam].name), "{}", s.status);
    }

    // The current group: shown in the status bar, drawn frames join it.
    h.state_mut().state_mut().session.set_current_group(Some(new_g)).unwrap();
    h.run_steps(2);
    assert!(h.query_by_label("Group NEW").is_some(), "status bar shows the current group");
    {
        let s = h.state_mut().state_mut();
        s.tool = Tool::DrawFrame;
        keystone_app::drawing::place_point(s, [0.0, 0.0, 15.0]);
        keystone_app::drawing::place_point(s, [6.0, 0.0, 15.0]);
        s.draw_from = None;
        s.tool = Tool::Select;
    }
    h.run_steps(2);
    {
        let s = h.state().state();
        let g = &s.model.groups[new_g];
        assert_eq!((g.objects.frames.len(), g.objects.joints.len()), (1, 2), "{}", s.status);
        assert!(s.status.contains("(to group NEW)"), "{}", s.status);
    }
    // One undo removes the frame and its membership.
    h.state_mut().state_mut().undo();
    assert!(h.state().state().model.groups[new_g].objects.is_empty());
}

#[test]
fn joints_coloured_by_group_and_legend_selects_the_group() {
    let mut h = harness(false);
    plan(&mut h, 7.0);
    let (g, joints) = {
        let s = h.state_mut().state_mut();
        let joints: BTreeSet<JointId> = s.model.joints.iter().filter(|(_, j)| j.position[2] == 7.0 && j.position[0] == 0.0).map(|(id, _)| id).collect();
        let r = s.session.create_group("LINE A", &ObjectSet { joints: joints.clone(), frames: beams_at(&s.model, 7.0), ..Default::default() });
        s.apply(r);
        s.display.color_mode = ColorMode::Group;
        (s.model.groups.find("LINE A").unwrap(), joints)
    };
    {
        let s = h.state().state();
        let c = keystone_app::selection::group_colours(s).unwrap();
        let colour = keystone_render::mesh_builder::group_color(&s.model, g);
        let j = *joints.iter().next().unwrap();
        assert_eq!(c.joint(j), Some(colour));
        let other = s.model.joints.ids().find(|j| !joints.contains(j)).unwrap();
        assert_eq!(c.joint(other), Some(keystone_render::mesh_builder::UNGROUPED));
    }
    h.run_steps(2);
    // The legend: one group line and the "in no shown group" line.
    let rect = h.state().state().viewport_rect;
    let height = 2.0 * 16.0 + 30.0;
    let first_line = egui::pos2(rect.left() + 40.0, rect.bottom() - 40.0 - height + 26.0 + 7.0);
    click(&mut h, first_line);
    let s = h.state().state();
    assert_eq!(s.selection.joints, joints, "{}", s.status);
    assert_eq!(s.selection.frames, beams_at(&s.model, 7.0));
    assert!(s.status.contains("group LINE A"), "{}", s.status);
}

#[test]
fn rhomboid_ellipse_and_ring_selection() {
    let mut h = harness(false);
    plan(&mut h, 7.0);
    // Rhomboid around the first bay column, first side to the right: a
    // window (the joints at x = 0 and 6 and the seven beams between them).
    execute(&mut h, Cmd::SelectRhomboid);
    assert_eq!(h.state().state().select_shape, SelectShape::Rhomboid);
    for p in at(&h, 7.0, &[(-1.0, -1.0), (7.0, -1.0), (7.0, 11.0)]) {
        click(&mut h, p);
    }
    assert_eq!(selected(&h), (6, 7), "{}", h.state().state().status);
    assert!(h.state().state().polygon.points.is_empty());
    // First side to the left: crossing (the beams from x = 6 to 12 too).
    for p in at(&h, 7.0, &[(7.0, -1.0), (-1.0, -1.0), (-1.0, 11.0)]) {
        click(&mut h, p);
    }
    assert_eq!(selected(&h).1, 10);

    // Ellipse: centre (3, 5), semi-axes 5 along x and 7 along y: the same
    // six joints and seven beams lie wholly inside.
    execute(&mut h, Cmd::SelectEllipse);
    for p in at(&h, 7.0, &[(3.0, 5.0), (8.0, 5.0), (3.0, 12.0)]) {
        click(&mut h, p);
    }
    assert_eq!(selected(&h), (6, 7), "{}", h.state().state().status);

    // Ring around the middle joint (6, 5), radii 1 and 8.3: every joint but
    // the centre, and the eight beams that do not reach it.
    execute(&mut h, Cmd::SelectRing);
    for p in at(&h, 7.0, &[(6.0, 5.0), (13.0, 9.5), (7.0, 5.0)]) {
        click(&mut h, p);
    }
    assert_eq!(selected(&h), (8, 8), "{}", h.state().state().status);
    // Esc cancels a shape in progress; the command again returns to the box.
    let centre = screen(&h, [6.0, 5.0, 7.0]);
    click(&mut h, centre);
    assert_eq!(h.state().state().polygon.points.len(), 1);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().state().polygon.points.is_empty());
    execute(&mut h, Cmd::SelectRing);
    assert_eq!(h.state().state().select_shape, SelectShape::Box);
    // Selection changes are not undo steps.
    assert_eq!(h.state().state().history().descriptions.len(), 1);
}

#[test]
fn select_in_plane_by_polygon_boundary() {
    let mut h = harness(false);
    execute(&mut h, Cmd::SelectPlanePolygon);
    for p in [[-1.0, -1.0, 7.0], [7.0, -1.0, 7.0], [7.0, 11.0, 7.0], [-1.0, 11.0, 7.0]] {
        keystone_app::drawing::place_point(h.state_mut().state_mut(), p);
    }
    assert!(h.state().state().aids.picking.is_some(), "open until closed");
    // The first corner again closes it.
    keystone_app::drawing::place_point(h.state_mut().state_mut(), [-1.0, -1.0, 7.0]);
    h.run_steps(2);
    let s = h.state().state();
    assert!(s.aids.picking.is_none());
    // In the plane z = 7 within x ≤ 7: six joints and seven beams (no columns).
    assert_eq!(selected(&h), (6, 7), "{}", s.status);
    // Enter closes too; corners on one line span no plane.
    execute(&mut h, Cmd::SelectPlanePolygon);
    for p in [[0.0, 0.0, 0.0], [6.0, 0.0, 0.0], [12.0, 0.0, 0.0]] {
        keystone_app::drawing::place_point(h.state_mut().state_mut(), p);
    }
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert!(h.state().state().status.contains("span no plane"), "{}", h.state().state().status);
}

#[test]
fn find_fe_elements_and_nodes_by_number() {
    let mut m = building();
    let section = m.shell_sections.insert(ShellSection::new("SLAB", m.materials.first_id().unwrap(), ShellKind::Shell, 0.2));
    let c: Vec<JointId> = [[0.0, 0.0], [6.0, 0.0], [6.0, 5.0], [0.0, 5.0]]
        .iter()
        .map(|p| m.joints.iter().find(|(_, j)| j.position == [p[0], p[1], 14.0]).unwrap().0)
        .collect();
    let a = m.add_area(c, section);
    m.areas[a].mesh = Some(AreaMesh::new(MeshMethod::Divisions { n12: 2, n23: 3 }));
    let mut h = harness_with(m, false);
    execute(&mut h, Cmd::FindObject);
    let ok = h.state_mut().state_mut().find_mesh_object(keystone_app::selection::MeshFind::Element, "6");
    {
        let s = h.state().state();
        assert!(ok, "{}", s.status);
        assert_eq!(s.selection.areas, [a].into());
        let marker = s.find_mesh.as_ref().unwrap();
        assert!(marker.label.starts_with("FE element 6 (area"), "{}", marker.label);
        assert_eq!(marker.outline.len(), 4);
        assert!((marker.point[2] - 14.0).abs() < 1e-9);
    }
    assert!(!h.state_mut().state_mut().find_mesh_object(keystone_app::selection::MeshFind::Element, "7"));
    assert!(h.state().state().status.contains("the mesh has 6 elements"), "{}", h.state().state().status);
    // 3 × 4 mesh nodes, 4 of them the area's corners: ~1 … ~8.
    assert!(h.state_mut().state_mut().find_mesh_object(keystone_app::selection::MeshFind::Node, "~8"));
    assert!(h.state().state().find_mesh.as_ref().unwrap().outline.is_empty());
    assert!(!h.state_mut().state_mut().find_mesh_object(keystone_app::selection::MeshFind::Node, "9"));
    // Esc removes the marker.
    assert!(h.state_mut().state_mut().find_mesh_object(keystone_app::selection::MeshFind::Node, "1"));
    h.state_mut().find_window().0.open = false;
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().state().find_mesh.is_none());
}

#[test]
fn named_property_sets_window() {
    let mut h = harness(false);
    execute(&mut h, Cmd::NamedSets);
    {
        let (w, _) = h.state_mut().named_sets_window();
        assert!(w.open);
    }
    h.run_steps(2);
    h.get_by_label("Add set").click();
    h.run_steps(2);
    {
        let (w, s) = h.state_mut().named_sets_window();
        assert_eq!(w.frame_draft.len(), 1);
        assert!(w.dirty(s));
        w.frame_draft[0].1.name = "Cracked beams".into();
        w.frame_draft[0].1.modifiers.i33 = 0.35;
    }
    h.run_steps(2);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    let id = h.state().state().model.frame_modifier_sets.find("Cracked beams").expect("applied");
    // Assign to the selected roof beams.
    let roof = beams_at(&h.state().state().model, 14.0);
    h.state_mut().state_mut().selection.frames = roof.clone();
    h.run_steps(2);
    h.get_by_label("Assign to selection").click();
    h.run_steps(3);
    let s = h.state().state();
    assert!(roof.iter().all(|&f| s.model.frame_modifier_set_of(f) == Some(id)), "{}", s.status);
    assert!(roof.iter().all(|&f| s.model.frames[f].modifiers.unwrap().i33 == 0.35));
    // Area sets on their own tab.
    let (w, _) = h.state_mut().named_sets_window();
    w.kind = keystone_app::SetKind::Area;
    h.run_steps(2);
    assert!(h.query_by_label("Area modifiers").is_some());
}

#[test]
fn constraints_column_and_reactions_in_local_axes() {
    let mut m = building();
    let body = m.constraints.insert(JointConstraint { name: "BODY1".into(), kind: ConstraintKind::default_of(0) });
    let roof: Vec<JointId> = m.joints.iter().filter(|(_, j)| j.position[2] == 14.0).map(|(id, _)| id).take(2).collect();
    for &j in &roof {
        m.joints[j].constraints.push(body);
    }
    // One base joint on a support tilted 30° about global Y.
    let base = m.joints.iter().find(|(_, j)| j.position == [12.0, 10.0, 0.0]).unwrap().0;
    m.joints[base].local_axes = Some([0.0, 30.0, 0.0]);
    let mut h = harness_with(m, false);
    // The joints table lists the constraint of the roof joints.
    h.state_mut().table_editor_mut().0.open = true;
    h.state_mut().table_editor_mut().0.set_table(keystone_app::tables::schema::TableId::Joints);
    h.run_steps(3);
    assert!(h.query_by_label("Constraints").is_some(), "the constraints column");
    h.state_mut().state_mut().session.analyze().unwrap();
    let s = h.state_mut().state_mut();
    let r = s.results.clone().unwrap();
    let case = s.model.cases.first_id().unwrap();
    let src = ResultSource::Case(case);
    let global = r.envelope(src).unwrap().0.reactions[&base];
    let local = s.model.joints[base].to_local6(&global);
    // Rotating back gives the global values (Rᵀ·R = I).
    let rot = s.model.joints[base].rotation().unwrap();
    for k in 0..3 {
        let back: f64 = (0..3).map(|i| rot[i][k] * local[i]).sum();
        assert!((back - global[k]).abs() < 1e-9 * global[k].abs().max(1.0));
    }
    assert!(!s.display.reactions_local, "global by default");
    s.display.reactions_local = true;
}

/// Screenshots (GPU): lock and current group, joints coloured by group with
/// the legend, the three selection shapes in progress, the plane polygon,
/// an FE element found by number and the named property sets window.
#[test]
#[ignore = "needs a GPU adapter; writes screenshots"]
fn organisation_screenshots() {
    let mut h = harness(true);
    plan(&mut h, 7.0);
    h.state_mut().state_mut().display_mode = DisplayMode::Extruded;
    {
        let s = h.state_mut().state_mut();
        let joints: BTreeSet<JointId> = s.model.joints.iter().filter(|(_, j)| j.position[2] == 7.0 && j.position[0] == 0.0).map(|(id, _)| id).collect();
        let r = s.session.create_group("Line A", &ObjectSet { joints, ..Default::default() });
        s.apply(r);
        let r = s.session.create_group("Floor 2 beams", &ObjectSet { frames: beams_at(&s.model, 7.0), ..Default::default() });
        s.apply(r);
        let g = s.model.groups.find("Floor 2 beams").unwrap();
        let r = s.session.set_group_locked(g, true);
        s.apply(r);
        s.session.set_current_group(Some(g)).unwrap();
        s.display.color_mode = ColorMode::Group;
    }
    shot(&mut h, "organisation_01_joints_by_group_legend_current_group");
    execute(&mut h, Cmd::SelectRhomboid);
    let p = at(&h, 7.0, &[(-1.0, -1.0), (7.0, -1.0), (9.0, 11.0)]);
    click(&mut h, p[0]);
    click(&mut h, p[1]);
    h.hover_at(p[2]);
    shot(&mut h, "organisation_02_rhomboid_window");
    h.key_press(egui::Key::Escape);
    execute(&mut h, Cmd::SelectEllipse);
    let p = at(&h, 7.0, &[(6.0, 5.0), (0.0, 5.0), (6.0, 11.0)]);
    click(&mut h, p[0]);
    click(&mut h, p[1]);
    h.hover_at(p[2]);
    shot(&mut h, "organisation_03_ellipse_crossing");
    h.key_press(egui::Key::Escape);
    execute(&mut h, Cmd::SelectRing);
    let p = at(&h, 7.0, &[(6.0, 5.0), (8.0, 5.0), (14.0, 5.0)]);
    click(&mut h, p[0]);
    click(&mut h, p[1]);
    h.hover_at(p[2]);
    shot(&mut h, "organisation_04_ring");
    h.key_press(egui::Key::Escape);
    execute(&mut h, Cmd::SelectRing);
    execute(&mut h, Cmd::SelectPlanePolygon);
    for q in [[-1.0, -1.0, 7.0], [7.0, -1.0, 7.0], [7.0, 11.0, 7.0]] {
        keystone_app::drawing::place_point(h.state_mut().state_mut(), q);
    }
    shot(&mut h, "organisation_05_plane_polygon");
    h.key_press(egui::Key::Escape);
    execute(&mut h, Cmd::NamedSets);
    h.get_by_label("Add set").click();
    shot(&mut h, "organisation_06_named_property_sets");
}
