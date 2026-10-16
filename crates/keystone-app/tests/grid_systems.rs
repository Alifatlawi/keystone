//! Define › Grid systems…: the RFEM/SAP-style grid window (spacing and
//! ordinate editing, patterns, labels, Apply and undo, glue joints to grid
//! lines), further rotated and cylindrical grid systems, views along their
//! lines, and File › New model with non-uniform bays.
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test grid_systems -- --ignored --test-threads=1`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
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

/// A one-storey 2 × 1 bay frame on the grid X 0, 6, 12 / Y 0, 5 / Z 0, 3.5.
fn frame() -> Model {
    templates::space_frame(2, 6.0, 1, 5.0, 1, 3.5)
}

fn harness(model: Model, gpu: bool) -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
    let b = if gpu { b.wgpu() } else { b };
    let mut h = b.build_eframe(|_cc| KeystoneApp::new(None));
    h.state_mut().state_mut().replace_model(model, None);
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

fn close(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
}

#[test]
fn edit_a_spacing_apply_and_undo() {
    let mut h = harness(frame(), false);
    execute(&mut h, Cmd::Grid);
    assert!(h.state_mut().grid_window().0.open);
    // The second X spacing (B → C) from 6 to 7.5: C moves, A and B stay.
    {
        let (w, _) = h.state_mut().grid_window();
        assert_eq!(w.drafts.len(), 1);
        let d = &mut w.drafts[0];
        assert_eq!(d.rows[0].iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["A", "B", "C"]);
        d.set_spacing(0, 2, 7.5);
        // And the first Y line's label.
        d.rows[1][0].label = "Front".into();
        d.rows[1][0].auto = false;
    }
    h.run_steps(2);
    // The window keeps its size from frame to frame (no layout feedback).
    let at = h.get_by_label("Apply").rect();
    h.run_steps(5);
    assert_eq!(h.get_by_label("Apply").rect(), at);
    assert!(at.max.y < 900.0);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    let (w, s) = h.state_mut().grid_window();
    assert!(w.open, "Apply keeps the window open");
    assert_eq!(w.message(), Some("Applied"));
    assert!(close(&s.model.grid.x, &[0.0, 6.0, 13.5]), "{:?}", s.model.grid.x);
    assert_eq!(s.model.grid.label(1, 0), "Front");
    assert_eq!(s.model.grid.label(0, 2), "C");
    // Without glue the joints stay where they were.
    assert!(s.model.joints.values().all(|j| j.position[0] <= 12.0 + 1e-9));
    // One undo step brings the grid back.
    s.undo();
    assert!(close(&s.model.grid.x, &[0.0, 6.0, 12.0]));
    assert!(s.model.grid.styles.is_empty());
}

#[test]
fn ordinate_and_pattern_editing() {
    let mut h = harness(frame(), false);
    execute(&mut h, Cmd::Grid);
    let (w, s) = h.state_mut().grid_window();
    let u = UnitSystem::KN_MM_C;
    let d = &mut w.drafts[0];
    // An ordinate moves its line only: spacings on both sides change.
    d.set_ordinate(0, 1, 5.0);
    assert_eq!((d.spacing(0, 1), d.spacing(0, 2)), (Some(5.0), Some(7.0)));
    // A pattern in millimetres, first value then spacings.
    d.set_pattern(0, "0, 4*6000, 7500", PatternMode::Spacing, &u).unwrap();
    assert!(close(&d.rows[0].iter().map(|r| r.ordinate).collect::<Vec<_>>(), &[0.0, 6.0, 12.0, 18.0, 24.0, 31.5]));
    assert_eq!(d.rows[0].iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["A", "B", "C", "D", "E", "F"]);
    assert_eq!(d.pattern(0, PatternMode::Spacing, &u), "0, 4*6000, 7500");
    assert_eq!(d.pattern(0, PatternMode::Ordinates, &u), "0, 4*6000, 31500");
    let e = d.set_pattern(0, "0, 4*6000, 7500", PatternMode::Ordinates, &u).unwrap_err();
    assert!(e.contains("must increase"), "{e}");
    // Insert before B: halfway; delete it again.
    d.insert(0, 1);
    assert_eq!(d.rows[0][1].ordinate, 3.0);
    assert_eq!(d.rows[0][1].label, "B");
    d.delete(0, 1);
    assert_eq!(d.rows[0][1].label, "B");
    d.label_all(1, true);
    assert_eq!(d.rows[1].iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["A", "B"]);
    w.apply(s).unwrap();
    assert_eq!(s.model.grid.x.len(), 6);
    assert_eq!(s.model.grid.label(1, 1), "B");
}

#[test]
fn glue_moves_joints_with_their_grid_lines_in_one_step() {
    let mut h = harness(frame(), false);
    execute(&mut h, Cmd::Grid);
    let (w, s) = h.state_mut().grid_window();
    let before = s.model.clone();
    let on_c = before.joints.iter().filter(|(_, j)| (j.position[0] - 12.0).abs() < 1e-9).count();
    assert!(on_c > 0);
    w.glue = true;
    w.drafts[0].set_ordinate(0, 2, 14.0);
    let moved = w.apply(s).unwrap();
    assert_eq!(moved, on_c);
    assert_eq!(s.model.joints.values().filter(|j| (j.position[0] - 14.0).abs() < 1e-9).count(), on_c);
    // The frames on line C got longer with it; nothing else moved.
    assert_eq!(s.model.joints.values().filter(|j| (j.position[0] - 6.0).abs() < 1e-9).count(), before.joints.values().filter(|j| (j.position[0] - 6.0).abs() < 1e-9).count());
    s.undo();
    assert_eq!(s.model, before, "grid and joints in one undo step");
}

#[test]
fn rotated_and_cylindrical_systems_views_and_coordinates() {
    let mut h = harness(frame(), false);
    execute(&mut h, Cmd::Grid);
    {
        let (w, s) = h.state_mut().grid_window();
        let mut wing = GridDef::cartesian("Wing", &[0.0, 4.0], &[0.0, 5.0, 10.0], &[]);
        wing.origin = [12.0, 0.0, 0.0];
        wing.rotation = 30.0;
        let mut ring = GridDef::cylindrical("Ring", &[3.0, 6.0], &(0..12).map(|k| k as f64 * 30.0).collect::<Vec<_>>(), &[0.0, 3.5]);
        ring.origin = [-10.0, 0.0, 0.0];
        let mut all = s.model.grid.all();
        all.push(wing);
        all.push(ring);
        s.edit("Add grid systems", |m| m.grid.set_all(&all));
        w.load(s);
        assert_eq!(w.drafts.len(), 3);
        // The window keeps them through Apply.
        w.drafts[1].dimensions = true;
        w.apply(s).unwrap();
        assert_eq!(s.model.grid.names(), ["Global", "Wing", "Ring"]);
        assert!(s.model.grid.systems[0].dimensions);
    }
    // Elevation along the wing's Y line 2 (y = 5, rotated 30°): a vertical plane.
    let wing = h.state().state().model.grid.systems[0].clone();
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::SystemLine { system: 1, axis: 1, line: 1 };
        let p = wing.to_global([2.0, 5.0, 1.0]);
        assert!(s.view.contains(&s.model.grid, p, 1e-6));
        assert!(!s.view.contains(&s.model.grid, wing.to_global([2.0, 0.0, 1.0]), 1e-6));
        assert!(s.view.coordinate(&s.model.grid).is_none(), "not an axis-aligned plane");
        let (yaw, pitch) = s.view.camera_angles(&s.model.grid).unwrap();
        assert!((yaw - (30.0 - 90.0)).abs() < 1e-9 && pitch == 0.0);
        assert_eq!(s.view.title(&s.model, &s.units()), "Elevation  Wing  Y 2");
        // Next grid line: Y 3.
        let g = s.model.grid.clone();
        s.view.step(&g, 1);
        assert_eq!(s.view, ViewPlane::SystemLine { system: 1, axis: 1, line: 2 });
        // A plan at the ring's level Z2.
        s.view = ViewPlane::SystemLine { system: 2, axis: 2, line: 1 };
        assert_eq!(s.view.coordinate(&s.model.grid), Some((2, 3.5)));
        // Typed coordinates in the ring: r = 6, θ = 90°, z = 3.5.
        s.aids.csys = 2;
        let p = keystone_app::drawing::parse_point(s, "6, 90, 3.5").unwrap();
        assert!(close(&p, &[-10.0, 6.0, 3.5]), "{p:?}");
        // In the wing, relative entries follow its axes.
        s.aids.csys = 1;
        let p = keystone_app::drawing::parse_point(s, "4, 5, 0").unwrap();
        assert!(close(&p, &wing.to_global([4.0, 5.0, 0.0])));
    }
    h.run_steps(3);
    // Deleting the system the view shows turns the window to 3D.
    let (w, s) = h.state_mut().grid_window();
    w.selected = 2;
    w.drafts.remove(2);
    w.selected = 1;
    w.apply(s).unwrap();
    assert_eq!(s.view, ViewPlane::ThreeD);
    assert_eq!(s.aids.csys, 1);
}

#[test]
fn new_model_with_bays_pattern_and_labels() {
    let mut h = harness(Model::new("Untitled"), false);
    execute(&mut h, Cmd::New);
    h.get_by_label("3D frame").click();
    h.run_steps(2);
    {
        let w = h.state_mut().new_model_window();
        w.x_bays = "3*6, 7.5".into();
        w.y_bays = "5, 6".into();
        w.numbers_along_x = true;
    }
    h.run_steps(3);
    h.get_by_label("Create").click();
    h.run_steps(4);
    let m = h.state().state().model.clone();
    assert!(close(&m.grid.x, &[0.0, 6.0, 12.0, 18.0, 25.5]), "{:?}", m.grid.x);
    assert!(close(&m.grid.y, &[0.0, 5.0, 11.0]));
    assert_eq!((m.grid.label(0, 0), m.grid.label(0, 4), m.grid.label(1, 0), m.grid.label(1, 2)), ("1".into(), "5".into(), "A".into(), "C".into()));
    // Columns on every grid intersection, the 7.5 m bay included.
    assert!(m.joints.values().any(|j| close(&j.position, &[25.5, 11.0, 0.0])));
    // A bad pattern disables Create and says why.
    execute(&mut h, Cmd::New);
    h.get_by_label("3D frame").click();
    h.state_mut().new_model_window().x_bays = "3*6, x".into();
    h.run_steps(3);
    let before = h.state().state().model.clone();
    h.get_by_label("Create").click();
    h.run_steps(3);
    assert_eq!(h.state().state().model, before, "nothing created from an invalid pattern");
}

/// Screenshots: the grid window (global grid with labels and dimensions),
/// a plan with a rotated and a cylindrical grid with dimension strings, and
/// an elevation along a rotated grid line.
#[test]
#[ignore]
fn screenshots() {
    let mut m = frame();
    m.grid.dimensions = true;
    let mut wing = GridDef::cartesian("Wing", &[0.0, 5.0, 10.0], &[0.0, 5.0], &[0.0, 3.5]);
    wing.origin = [12.0, 5.0, 0.0];
    wing.rotation = 30.0;
    wing.dimensions = true;
    let mut ring = GridDef::cylindrical("Ring", &[4.0, 8.0], &(0..12).map(|k| k as f64 * 30.0).collect::<Vec<_>>(), &[]);
    ring.origin = [-14.0, 2.5, 0.0];
    ring.dimensions = true;
    m.grid.systems = vec![wing, ring];
    let mut g = m.grid.global();
    g.lines[0][1].label = "B'".into();
    g.lines[1][1].bubble = BubbleEnd::Both;
    m.grid.set_global(&g);
    let mut h = harness(m, true);
    execute(&mut h, Cmd::OneWindow);
    execute(&mut h, Cmd::Grid);
    shot(&mut h, "grid_01_window");
    {
        let (w, _) = h.state_mut().grid_window();
        w.selected = 2;
    }
    shot(&mut h, "grid_02_window_cylindrical");
    h.state_mut().grid_window().0.open = false;
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::Plan(1);
        s.fit_requested = true;
    }
    execute(&mut h, Cmd::Wire);
    shot(&mut h, "grid_03_plan_rotated_cylindrical");
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::SystemLine { system: 1, axis: 0, line: 1 };
        s.fit_requested = true;
    }
    shot(&mut h, "grid_04_elevation_rotated_line");
}
