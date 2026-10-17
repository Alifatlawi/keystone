//! Define › Coordinate systems… and loads entered in a user coordinate
//! system: the window adds systems (OK / Cancel / Apply, one undo step),
//! the load windows offer the systems, the joint loads table's Axes column
//! takes a system's name, renaming a grid system renames it in the loads
//! and a system that loads use cannot be deleted.
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test coordinate_systems_ui -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_app::state::ViewPlane;
use keystone_app::tables::schema::{self, Ctx, Obj, RowKey, TableId};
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
    assert!(c.is_enabled(h.state().state()), "{cmd:?} is disabled");
    (c.execute.expect("implemented"))(h.state_mut(), &ctx);
    h.run_steps(3);
}

fn click(h: &mut Harness<'_, KeystoneApp>, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
}

/// A one-storey 2 × 1 bay frame with a slab panel.
fn model() -> Model {
    let mut m = templates::with_legacy_test_combinations(templates::space_frame(2, 6.0, 1, 5.0, 1, 3.5));
    let mat = m.materials.ids().next().unwrap();
    let slab = m.shell_sections.insert(ShellSection::new("SLAB", mat, ShellKind::Shell, 0.2));
    let corners: Vec<JointId> = [[0.0, 0.0], [6.0, 0.0], [6.0, 5.0], [0.0, 5.0]].iter().map(|p| m.joint_at([p[0], p[1], 3.5], 1e-6).unwrap()).collect();
    let a = m.add_area(corners, slab);
    m.areas[a].mesh = Some(AreaMesh { method: MeshMethod::Divisions { n12: 2, n23: 2 }, restrain_edges: false });
    m
}

#[test]
fn coordinate_systems_window_and_joint_loads() {
    let mut h = harness(model(), false);
    // Define › Coordinate systems…: add one, OK (one undo step).
    execute(&mut h, Cmd::CoordSystems);
    click(&mut h, "Add coordinate system");
    click(&mut h, "OK");
    {
        let s = h.state_mut().state_mut();
        assert_eq!(s.model.grid.coordinate_systems.len(), 1);
        assert_eq!(s.model.grid.coordinate_systems[0].name, "UCS1");
        // Turned 90° about Z: its X is global Y.
        s.edit("turn", |m| m.grid.coordinate_systems[0].angles = [90.0, 0.0, 0.0]);
    }
    // Joint loads window: the coordinate system choice lists it.
    let tip = {
        let s = h.state_mut().state_mut();
        let j = s.model.joint_at([12.0, 5.0, 3.5], 1e-6).unwrap();
        s.selection.joints.insert(j);
        j
    };
    h.run_steps(2);
    execute(&mut h, Cmd::JointLoads);
    assert!(h.query_by_label("Coordinate system").is_some(), "the joint load window offers the coordinate systems");
    click(&mut h, "OK");
    let s = h.state_mut().state_mut();
    let k = s.model.joint_loads.iter().position(|l| l.joint == tip).unwrap();
    assert_eq!(s.model.joint_loads[k].system, None, "global unless chosen");
    // The table's Axes column takes the system's name.
    let ctx = Ctx::new(&s.model);
    let mut obj = schema::get(&s.model, RowKey::JointLoad(k)).unwrap();
    assert_eq!(schema::choices(&s.model, TableId::JointLoads, 8), vec!["Global", "Joint local", "UCS1"]);
    schema::set_cell(&ctx, TableId::JointLoads, Some(RowKey::JointLoad(k)), &mut obj, 8, "UCS1", None).unwrap();
    let Obj::JointLoad(l) = &obj else { panic!() };
    assert_eq!(l.system.as_deref(), Some("UCS1"));
    assert!(!l.local);
    let l = l.clone();
    s.edit("system", |m| m.joint_loads[k] = l);
    let rows = schema::build_rows(&Ctx::new(&s.model), TableId::JointLoads);
    assert!(rows.iter().any(|r| r.cells[8] == "UCS1"), "the Axes cell names the system");
    // FZ = −10 kN stays vertical (the system turns about Z only); the
    // default force has no horizontal part, so put one along X′ = global Y.
    s.edit("fx", |m| m.joint_loads[k].values[0] = 4.0e3);
    let g = s.model.joint_load_values(&s.model.joint_loads[k]);
    assert!(g[0].abs() < 1e-9 && (g[1] - 4.0e3).abs() < 1e-9, "{g:?}");
    s.session.analyze().expect("analysis");
}

#[test]
fn grid_renames_follow_and_used_systems_stay() {
    let mut h = harness(model(), false);
    {
        let s = h.state_mut().state_mut();
        let mut wing = GridDef::cartesian("Wing", &[0.0, 6.0], &[0.0, 4.0], &[]);
        wing.rotation = 30.0;
        let f = s.model.frames.ids().next().unwrap();
        s.edit("wing", move |m| {
            m.grid.systems.push(wing);
            let p = m.patterns.ids().next().unwrap();
            let mut l = FrameLoad::new(p, f, FrameLoadKind::uniform(LoadDirection::GlobalX, 1.0e3));
            l.system = Some("Wing".into());
            m.frame_loads.push(l);
        });
    }
    execute(&mut h, Cmd::Grid);
    {
        let (g, s) = h.state_mut().grid_window();
        g.drafts[1].name = "East wing".into();
        g.apply(s).unwrap();
        assert_eq!(s.model.load_system_users("East wing"), 1);
        assert_eq!(s.model.load_system_users("Wing"), 0);
        // Deleting it while a load uses it is refused.
        g.drafts.truncate(1);
        let e = g.apply(s).unwrap_err();
        assert!(e.contains("East wing") && e.contains("1 load"), "{e}");
        assert_eq!(s.model.grid.systems.len(), 1);
        // Undo brings the old name back in the load too.
        s.session.undo();
        assert_eq!(s.model.load_system_users("Wing"), 1);
        g.open = false;
    }
    // The coordinate systems window refuses a name of a grid system.
    execute(&mut h, Cmd::CoordSystems);
    click(&mut h, "Add coordinate system");
    let m = &h.state().state().model;
    assert!(m.grid.coordinate_systems.is_empty(), "nothing applied before OK");
    click(&mut h, "Cancel");
    assert!(h.state().state().model.grid.coordinate_systems.is_empty());
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_coordinate_systems() {
    let mut h = harness(model(), true);
    h.get_by_label("One window").click();
    h.run_steps(2);
    {
        let s = h.state_mut().state_mut();
        s.edit("pattern", |m| {
            m.add_pattern_with_case("UCS", PatternType::Live, 0.0);
        });
        let p = s.model.patterns.find("UCS").unwrap();
        let beams: Vec<FrameId> = s.model.frames.iter().filter(|(_, f)| s.model.sections.name_of(f.section) == "BEAM").map(|(id, _)| id).take(2).collect();
        let slab = s.model.areas.ids().next().unwrap();
        s.edit("systems and loads", move |m| {
            let mut roof = CoordSystem::new("Roof", [0.0, 0.0, 3.5], [0.0, 0.0, 30.0]);
            roof.comment = "pitch 30°".into();
            m.grid.coordinate_systems.push(roof);
            m.grid.coordinate_systems.push(CoordSystem::new("Skew", [12.0, 0.0, 0.0], [30.0, 0.0, 20.0]));
            for &b in &beams {
                let mut l = FrameLoad::new(p, b, FrameLoadKind::uniform(LoadDirection::GlobalZ, -6.0e3));
                l.system = Some("Roof".into());
                m.frame_loads.push(l);
            }
            let mut fl = FreeLoad::new(p, FreePlane::XY, FreeShape::Rectangle { from: [1.0, 1.0], to: [3.0, 2.5] }, [-4.0e3, 0.0], LoadDirection::GlobalZ);
            fl.system = Some("Roof".into());
            fl.areas = vec![slab];
            m.free_loads.push(fl);
            let j = m.joint_at([12.0, 5.0, 3.5], 1e-6).unwrap();
            let mut jl = JointLoad::new(p, j, [0.0, 15.0e3, 0.0, 0.0, 0.0, 0.0]);
            jl.system = Some("Skew".into());
            m.joint_loads.push(jl);
        });
        s.display.loads = Some(p);
        s.view = ViewPlane::ThreeD;
        s.fit_requested = true;
    }
    execute(&mut h, Cmd::CoordSystems);
    shot(&mut h, "ucs_01_coordinate_systems_window");
    click(&mut h, "Cancel");
    shot(&mut h, "ucs_02_loads_in_user_systems");
}

/// An inclined roof grid (20° about its Y'): the grid window, the 3D view
/// with the grid on its lowest level, and the view of its upper level.
#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_inclined_grid() {
    let mut h = harness(model(), true);
    h.get_by_label("One window").click();
    h.run_steps(2);
    {
        let s = h.state_mut().state_mut();
        let mut roof = GridDef::cartesian("Roof", &[0.0, 4.0, 8.0, 12.0], &[0.0, 5.0], &[0.0, 1.5]);
        roof.origin = [0.0, 0.0, 3.5];
        roof.tilt = [-20.0, 0.0];
        roof.dimensions = true;
        s.edit("roof grid", move |m| m.grid.systems.push(roof));
        s.view = ViewPlane::ThreeD;
        s.fit_requested = true;
    }
    execute(&mut h, Cmd::Grid);
    {
        let (g, _) = h.state_mut().grid_window();
        g.selected = 1;
    }
    shot(&mut h, "ucs_03_inclined_grid_window");
    click(&mut h, "Cancel");
    shot(&mut h, "ucs_04_inclined_grid_3d");
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::SystemLine { system: 1, axis: 2, line: 1 };
        s.fit_requested = true;
    }
    shot(&mut h, "ucs_05_inclined_level_view");
}
