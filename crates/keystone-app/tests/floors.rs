//! Floors in the workbench: File › New model with basements, a ground
//! storey, typical storeys and a top storey; Define › Storeys (floors)…
//! (heights moving the model, insert and delete storeys, similar storeys,
//! copy a storey); drawing on similar floors; plans by floor; floor names
//! on the elevation and 3D views.
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test floors -- --ignored --test-threads=1`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::layout::commands::{Cmd, command};
use keystone_app::state::{DisplayMode, ViewPlane};
use keystone_app::{KeystoneApp, StackMode, StoreyAction};
use keystone_core::edit::FloorScope;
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

fn harness(gpu: bool) -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
    let b = if gpu { b.wgpu() } else { b };
    let mut h = b.build_eframe(|_cc| KeystoneApp::new(None));
    h.state_mut().state_mut().replace_model(Model::new("Untitled"), None);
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

fn names(m: &Model) -> Vec<String> {
    m.storeys_bottom_up().into_iter().map(|(_, s)| s.name.clone()).collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn flow(h: &mut Harness<'_, KeystoneApp>, shots: bool) {
    // File › New model: a 3D frame with 2 basements of 3 m, a 4.5 m ground
    // storey, 6 typical storeys of 3.2 m and a 4 m top storey.
    execute(h, Cmd::New);
    h.get_by_label("3D frame").click();
    h.run_steps(2);
    {
        let w = h.state_mut().new_model_window();
        w.floors.mode = StackMode::Typical;
        w.floors.basements = 2;
        w.floors.basement_height = 3.0;
        w.floors.ground_height = 4.5;
        w.floors.typical = 6;
        w.floors.typical_height = 3.2;
        w.floors.top = true;
        w.floors.top_height = 4.0;
    }
    h.run_steps(3);
    if shots {
        shot(h, "floors_01_new_model");
    }
    h.get_by_label("Create").click();
    h.run_steps(4);
    let m = h.state().state().model.clone();
    assert_eq!(m.storeys.len(), 10);
    assert_eq!(names(&m), ["B1", "Ground", "Level 1", "Level 2", "Level 3", "Level 4", "Level 5", "Level 6", "Level 7", "Roof"]);
    let want = [-6.0, -3.0, 0.0, 4.5, 7.7, 10.9, 14.1, 17.3, 20.5, 23.7, 27.7];
    let levels = m.floor_levels();
    assert!(levels.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9), "{levels:?}");
    assert_eq!(m.grid.z.len(), want.len(), "a Z grid line on every level");
    assert!(m.joints.values().filter(|j| j.is_supported()).all(|j| close(j.position[2], -6.0)), "supported at the base");

    // Plans by floor: the window title names the floor.
    {
        let app = h.state_mut();
        app.state_mut().display_mode = DisplayMode::Wireframe;
    }
    let k = h.state().state().model.grid.z.iter().position(|&z| close(z, 4.5)).unwrap();
    h.state_mut().state_mut().view = ViewPlane::Plan(k);
    h.run_steps(2);
    assert_eq!(h.state().state().plan_storey().map(|s| s.1).as_deref(), Some("Level 1"));
    let title = h.state().state().view.title(&h.state().state().model, &UnitSystem::KN_M_C);
    assert_eq!(title, "Plan  Level 1  Z = 4.5 m");

    // Define › Storeys (floors)…: the table; a taller ground storey moves everything above.
    execute(h, Cmd::Storeys);
    h.run_steps(2);
    if shots {
        shot(h, "floors_02_storey_table");
    }
    let top_before = h.state().state().model.joints.values().map(|j| j.position[2]).fold(f64::MIN, f64::max);
    {
        let (d, _, _, _) = h.state_mut().building_windows();
        // "Ground" storey (from -3 to 0) becomes 3.5 m: every floor from Ground up moves 0.5 m.
        for s in d.draft.iter_mut().skip(1) {
            s.elevation += 0.5;
        }
        // Level 2 … Level 6 similar to Level 1.
        for s in d.draft.iter_mut().skip(3).take(5) {
            s.similar_to = Some("Level 1".into());
        }
    }
    h.run_steps(2);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    let m = h.state().state().model.clone();
    let top_after = m.joints.values().map(|j| j.position[2]).fold(f64::MIN, f64::max);
    assert!(close(top_after, top_before + 0.5), "{top_before} → {top_after}: {}", h.state().state().status);
    assert!(m.grid.z.iter().any(|&z| close(z, 5.0)), "Level 1 grid line moved to 5.0");
    assert_eq!(m.storeys_bottom_up()[4].1.similar_to.as_deref(), Some("Level 1"));
    assert_eq!(h.state().state().history().descriptions.last().unwrap(), &"Changed the floor levels (model moved)");

    // Insert a 3 m storey above Level 6 as a copy of Level 6.
    let frames = m.frames.len();
    {
        let (d, _, _, _) = h.state_mut().building_windows();
        d.pending = Some(StoreyAction::Insert { level: 8, heights: "3".into(), names: "Plant".into(), keep_heights: true, copy_from: Some(7) });
    }
    h.run_steps(3);
    h.get_by_label("Insert").click();
    h.run_steps(3);
    let m = h.state().state().model.clone();
    assert_eq!(m.storeys.len(), 11, "{}", h.state().state().status);
    assert_eq!(names(&m)[8], "Plant");
    assert!(m.frames.len() > frames);
    // ... and delete it again with its objects.
    {
        let (d, _, _, _) = h.state_mut().building_windows();
        d.pending = Some(StoreyAction::Delete { k: 8, keep_objects: false });
    }
    h.run_steps(3);
    h.get_by_label("Delete storey").click();
    h.run_steps(3);
    let m = h.state().state().model.clone();
    assert_eq!(m.storeys.len(), 10);
    assert_eq!(m.frames.len(), frames);
    {
        let (d, _, _, _) = h.state_mut().building_windows();
        d.open = false;
    }
    h.run_steps(2);

    // Drawing on similar floors: a beam drawn on Level 3 appears on Level 1 … Level 6.
    let z3 = m.storeys_bottom_up()[4].1.elevation;
    let k3 = m.grid.z.iter().position(|&z| close(z, z3)).unwrap();
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::Plan(k3);
        s.floor_scope = FloorScope::Similar;
        s.tool = keystone_app::state::Tool::DrawFrame;
        keystone_app::drawing::place_point(s, [3.0, 0.0, z3]);
        keystone_app::drawing::place_point(s, [3.0, 5.0, z3]);
        s.tool = keystone_app::state::Tool::Select;
        s.draw_from = None;
    }
    h.run_steps(3);
    let after = h.state().state().model.clone();
    assert_eq!(after.frames.len(), frames + 6, "{}", h.state().state().status);
    assert!(h.state().state().history().descriptions.last().unwrap().contains("similar floors"));
    if shots {
        h.state_mut().state_mut().fit_requested = true;
        shot(h, "floors_03_plan_similar_floors");
    }

    // Elevation with the floor names, then 3D with the level names.
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ElevationXZ(0);
        s.fit_requested = true;
    }
    h.run_steps(3);
    if shots {
        shot(h, "floors_04_elevation_levels");
    }
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.camera.set_view(-58.0, 22.0);
        s.fit_requested = true;
    }
    h.run_steps(3);
    if shots {
        shot(h, "floors_05_3d_levels");
    }

    // Edit › Copy storey to storeys…: Level 1 onto Roof copies the new beam (the rest exists).
    execute(h, Cmd::CopyStorey);
    {
        let (d, _, _, _) = h.state_mut().building_windows();
        d.copy_from = 2;
        d.copy_to = [9].into();
    }
    h.run_steps(3);
    h.get_by_label("Copy storey").click();
    h.run_steps(3);
    let m = h.state().state().model.clone();
    assert_eq!(m.frames.len(), after.frames.len() + 1, "{}", h.state().state().status);
    // One undo step each.
    h.state_mut().state_mut().undo();
    assert_eq!(h.state().state().model.frames.len(), after.frames.len());
}

#[test]
fn workbench_floors_without_gpu() {
    let mut h = harness(false);
    flow(&mut h, false);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_floors() {
    let mut h = harness(true);
    flow(&mut h, true);
}

#[test]
fn new_model_list_of_heights() {
    let mut h = harness(false);
    execute(&mut h, Cmd::New);
    h.get_by_label("Grid only").click();
    h.run_steps(2);
    {
        let w = h.state_mut().new_model_window();
        w.floors.mode = StackMode::List;
        w.floors.list = "4, 3x3.5, 3".into();
        w.floors.list_basements = 1;
    }
    h.run_steps(3);
    h.get_by_label("Create").click();
    h.run_steps(4);
    let m = h.state().state().model.clone();
    assert_eq!(m.joints.len(), 0);
    assert_eq!(m.floor_levels(), vec![-4.0, 0.0, 3.5, 7.0, 10.5, 13.5]);
    assert_eq!(names(&m), ["Ground", "Level 1", "Level 2", "Level 3", "Roof"]);
    assert_eq!(m.grid.z, m.floor_levels());
}
