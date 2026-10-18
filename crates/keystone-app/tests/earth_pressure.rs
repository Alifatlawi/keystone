//! Define › Earth and water pressure…: the window takes the selected walls,
//! previews the at-rest soil pressure (ground at the top of the walls),
//! generates it as one undo step, adds a water table and regenerates in
//! place, and reopens with the saved definition.
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test earth_pressure -- --ignored`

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

/// A 6 m × 4 m basement, walls 3 m high (Z = 0 … 3) on fixed joints, with
/// a roof slab; the walls are divided at Z = 1 and 2 (three areas each).
fn basement() -> Model {
    let mut m = templates::blank(1, 6.0, 1, 4.0, 1, 3.0);
    let mat = m.materials.find("CONC").unwrap();
    let wall = m.shell_sections.insert(ShellSection::new("WALL", mat, ShellKind::Shell, 0.3));
    let slab = m.shell_sections.insert(ShellSection::new("SLAB", mat, ShellKind::Shell, 0.2));
    let plan = [[0.0, 0.0], [6.0, 0.0], [6.0, 4.0], [0.0, 4.0]];
    let level: Vec<Vec<JointId>> = (0..=3).map(|k| plan.iter().map(|p| m.add_joint([p[0], p[1], k as f64])).collect()).collect();
    for k in 0..3 {
        for s in 0..4 {
            let t = (s + 1) % 4;
            m.add_area(vec![level[k][s], level[k][t], level[k + 1][t], level[k + 1][s]], wall);
        }
    }
    m.add_area(level[3].clone(), slab);
    for &j in &level[0] {
        m.joints[j].restraint = restraint::FIXED;
    }
    m
}

fn select_walls(h: &mut Harness<'_, KeystoneApp>) {
    let s = h.state_mut().state_mut();
    s.selection.clear();
    let walls: Vec<AreaId> = s.model.areas.iter().filter(|(_, a)| s.model.shell_sections[a.section].name == "WALL").map(|(id, _)| id).collect();
    s.selection.areas.extend(walls);
}

fn earth_patterns(h: &Harness<'_, KeystoneApp>) -> Vec<String> {
    let m = &h.state().state().model;
    let mut v: Vec<String> = m.earth.as_ref().map(|e| e.patterns.iter().map(|&p| m.patterns[p].name.clone()).collect()).unwrap_or_default();
    v.sort();
    v
}

#[test]
fn earth_window_generates_and_regenerates() {
    let mut h = harness(basement(), false);
    select_walls(&mut h);
    execute(&mut h, Cmd::EarthPressure);
    // At rest K0 = 0.5, ground at the top of the walls: ½·0.5·18·3² = 40.5 kN/m.
    h.get_by_label("1 set(s), 1 pattern(s)");
    h.get_by_label_contains("40.5");
    let steps = h.state().state().history().descriptions.len();
    click(&mut h, "Generate");
    assert_eq!(earth_patterns(&h), ["EARTH"]);
    assert_eq!(h.state().state().history().descriptions.len(), steps + 1, "one undo step");
    assert!(h.state().state().status.starts_with("Generated earth and water pressure (EARTH)"), "{}", h.state().state().status);
    let m = &h.state().state().model;
    assert_eq!(m.area_loads.len(), 12);
    assert!(m.area_loads.iter().all(|l| matches!(l.kind, AreaLoadKind::ZProfile { .. })));
    let earth = m.patterns.find("EARTH").unwrap();
    assert_eq!(m.pattern_owner(earth), Some(LoadOwner::Earth));

    // A water table 1 m below the ground: a WATER pattern, EARTH kept.
    click(&mut h, "at Z =");
    h.get_by_label("1 set(s), 2 pattern(s)");
    click(&mut h, "Regenerate");
    assert_eq!(earth_patterns(&h), ["EARTH", "WATER"]);
    assert_eq!(h.state().state().model.patterns.find("EARTH"), Some(earth));
    let water = h.state().state().model.earth.as_ref().unwrap().sets[0].water;
    assert_eq!(water, Some(2.0));

    // Undo returns to the soil only; reopening shows the saved definition.
    h.state_mut().state_mut().undo();
    h.run_steps(3);
    assert_eq!(earth_patterns(&h), ["EARTH"]);
    execute(&mut h, Cmd::EarthPressure);
    h.get_by_label("Regenerate");
    click(&mut h, "Remove generated");
    assert!(earth_patterns(&h).is_empty());
    assert!(h.state().state().model.earth.is_none() && h.state().state().model.area_loads.is_empty());
}

#[test]
fn earth_window_reports_problems() {
    // Nothing selected: the set has no walls, Generate is disabled.
    let mut h = harness(basement(), false);
    execute(&mut h, Cmd::EarthPressure);
    h.get_by_label_contains("has no walls");
    let before = h.state().state().model.patterns.len();
    click(&mut h, "Generate");
    assert_eq!(h.state().state().model.patterns.len(), before);
    // The roof slab is no wall.
    {
        let s = h.state_mut().state_mut();
        let all: Vec<AreaId> = s.model.areas.ids().collect();
        s.selection.areas.extend(all);
    }
    click(&mut h, "Set from selection");
    h.get_by_label_contains("closer to horizontal than vertical");
    // As a tank (fluid only) the slab takes the pressure too.
    click(&mut h, "Fluid only (tank)");
    h.get_by_label_contains("1 pattern(s)");
    click(&mut h, "Generate");
    assert_eq!(earth_patterns(&h), ["FLUID"]);
    let m = &h.state().state().model;
    let fluid = m.patterns.find("FLUID").unwrap();
    // Full to the top of the walls: the roof slab at the fluid level gets nothing.
    assert_eq!(m.area_loads.iter().filter(|l| l.pattern == fluid).count(), 12);
    assert_eq!(m.earth.as_ref().unwrap().sets[0].water, Some(3.0));
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_earth_pressure() {
    let mut h = harness(basement(), true);
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.camera.set_view(-60.0, 25.0);
        s.fit_requested = true;
    }
    select_walls(&mut h);
    h.get_all_by_label("Define").next().expect("Define menu").click();
    h.run_steps(2);
    h.get_by_label("Earth and water pressure…").click();
    h.run_steps(3);
    // A water table 1 m below the ground.
    click(&mut h, "at Z =");
    shot(&mut h, "earth_01_preview_water_table");
    click(&mut h, "Calculation trace");
    shot(&mut h, "earth_02_trace");
    click(&mut h, "Generate");
    // The generated loads in the 3D view (a fresh window without the dialog).
    let m = h.state().state().model.clone();
    let mut h = harness(m, true);
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.camera.set_view(-60.0, 25.0);
        s.fit_requested = true;
        s.display.loads = s.model.patterns.find("WATER");
    }
    shot(&mut h, "earth_03_generated_water_loads");
}
