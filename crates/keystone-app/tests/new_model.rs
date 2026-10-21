//! File › New model: creating a new model replaces the one on screen, with or
//! without unsaved changes, and keeps the units chosen in the window.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use std::path::PathBuf;

fn building_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/building.ksm")
}

fn harness() -> Harness<'static, KeystoneApp> {
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
    let mut h = b.build_eframe(|_cc| KeystoneApp::new(Some(building_path())));
    h.run_steps(5);
    h
}

fn new_model_window(h: &mut Harness<'_, KeystoneApp>) {
    let ctx = h.ctx.clone();
    let c = command(Cmd::New);
    (c.execute.expect("implemented"))(h.state_mut(), &ctx);
    h.run_steps(3);
}

fn create_grid_only(h: &mut Harness<'_, KeystoneApp>) {
    h.get_by_label("Grid only").click();
    h.run_steps(2);
    h.get_by_label("Create").click();
    h.run_steps(4);
}

#[test]
fn new_grid_replaces_the_opened_model() {
    let mut h = harness();
    assert!(h.state().state().model.frames.len() > 50, "the example building is open");
    new_model_window(&mut h);
    create_grid_only(&mut h);
    let s = h.state().state();
    assert_eq!(s.model.frames.len(), 0, "a grid-only model has no frames");
    assert_eq!(s.model.joints.len(), 0, "a grid-only model has no joints");
    assert!(s.path.is_none(), "a new model has no file yet");
}

#[test]
fn new_grid_after_edits_asks_and_replaces_on_discard() {
    let mut h = harness();
    {
        let s = h.state_mut().state_mut();
        s.edit("Move joint", |m| {
            let j = m.joints.ids().next().unwrap();
            m.joints[j].position[0] += 0.1;
        });
        assert!(s.dirty);
    }
    h.run_steps(2);
    new_model_window(&mut h);
    create_grid_only(&mut h);
    h.get_by_label("Discard").click();
    h.run_steps(4);
    let s = h.state().state();
    assert_eq!(s.model.frames.len(), 0);
    assert!(!s.dirty);
}

#[test]
fn starting_without_a_file_is_empty_and_shows_home() {
    // No recovery files from other runs may interfere.
    let dir = std::env::temp_dir().join(format!("keystone-new-model-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // SAFETY: set before the app starts; this test file runs no other thread that reads it.
    unsafe { std::env::set_var("KEYSTONE_RECOVERY_DIR", &dir) };
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
    let mut h = b.build_eframe(|_cc| KeystoneApp::with_recovery(None));
    h.run_steps(5);
    {
        let s = h.state().state();
        assert_eq!(s.model.joints.len(), 0, "no example model at start");
        assert_eq!(s.model.frames.len(), 0);
        assert!(!s.dirty);
    }
    // Home is shown (the settings are the defaults: no KEYSTONE_SETTINGS_DIR here).
    assert!(h.state().home().open, "Home at start-up");
    assert!(!h.state_mut().new_model_window().open);
    h.get_by_label("New model…").click();
    h.run_steps(3);
    // The New model window is open with "Grid only" chosen; creating gives an empty grid.
    h.get_by_label("Create").click();
    h.run_steps(4);
    let s = h.state().state();
    assert_eq!(s.model.frames.len(), 0);
    assert!(!s.model.grid.x.is_empty(), "the grid-only template has grid lines");
    assert!(!h.state().home().open, "a new model closes Home");
    // The standards and units used are kept for the next New model window.
    let kept = h.state().settings().settings.new_model.clone().expect("New model defaults kept");
    assert_eq!(kept.units, h.state().state().model.display_units);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- Project standards (T-A) -------------------------------------------------------------------

use keystone_app::layout::commands::Cmd as C;
use keystone_core::loads::combination_settings::CombinationCode;
use keystone_core::{MassPreset, Quantity, Region, UnitSystem};

fn run(h: &mut Harness<'_, KeystoneApp>, cmd: C) {
    let ctx = h.ctx.clone();
    (command(cmd).execute.expect("implemented"))(h.state_mut(), &ctx);
    h.run_steps(3);
}

fn choose_region(h: &mut Harness<'_, KeystoneApp>, current: &str, region: Region) {
    h.get_by_value(current).click();
    h.run_steps(2);
    h.get_by_label(region.label()).click();
    h.run_steps(3);
}

fn create(h: &mut Harness<'_, KeystoneApp>, template: &str) {
    h.get_by_label(template).click();
    h.run_steps(2);
    h.get_by_label("Create").click();
    h.run_steps(4);
    if h.query_by_label("Discard").is_some() {
        h.get_by_label("Discard").click();
        h.run_steps(4);
    }
}

#[test]
fn a_eurocode_model_gets_eurocode_defaults_everywhere() {
    let mut h = harness();
    new_model_window(&mut h);
    // The window opens with the Eurocodes (CEN recommended values).
    assert!(h.query_by_value("Eurocode (EN)").is_some());
    assert!(h.query_by_value("CEN (recommended values)").is_some());
    create(&mut h, "2D frame");
    let s = h.state().state();
    let m = &s.model;
    let st = m.standards.as_ref().expect("standards saved with the model");
    assert_eq!(st.region, Region::Eurocode);
    assert_eq!(m.display_units, UnitSystem::KN_M_C);
    // Materials, combinations, design codes and mass follow EN.
    assert!(m.materials.find("S355").is_some() && m.materials.find("C30/37").is_some());
    assert_eq!(m.combination_settings.as_ref().unwrap().code, CombinationCode::En1990);
    assert!(m.combos.values().any(|c| c.name.starts_with("ULS 6.10")), "EN 1990 combinations");
    assert!(!m.combos.values().any(|c| c.name.starts_with("LRFD")));
    assert_eq!(s.design.settings.steel.code, keystone_design::DesignCode::En1993_1_1);
    assert_eq!(s.design.settings.concrete_code, keystone_design::ConcreteCode::En1992_1_1);
    let live = m.patterns.find("LIVE").unwrap();
    let ms = &m.options.mass_source;
    assert!(matches!(ms.preset, Some(MassPreset::En1998 { .. })), "the EN 1998-1 mass source preset");
    assert!(ms.pattern_factors(m).iter().any(|p| p.pattern == live && (p.factor - 0.24).abs() < 1e-12), "G + 0.8·0.3 Q");
    // Section dimensions in mm and properties in cm^4 in this unit system.
    assert_eq!(m.display_units.label(Quantity::SectionDimension), "mm");
    assert_eq!(m.display_units.label(Quantity::Inertia), "cm^4");
}

#[test]
fn us_and_egyptian_standards() {
    let mut h = harness();
    new_model_window(&mut h);
    choose_region(&mut h, "Eurocode (EN)", Region::Us);
    // US customary units and US grades with the US standards.
    assert!(h.query_by_value("US (ACI/AISC): 4000 psi, A992, A615 Gr 60").is_some());
    h.get_by_label("20 % snow").click();
    h.run_steps(2);
    create(&mut h, "2D frame");
    {
        let s = h.state().state();
        let m = &s.model;
        assert_eq!(m.display_units, UnitSystem::KIP_FT_F);
        let preset = Some(MassPreset::Asce7 { storage_live: true, partitions: None, roof_snow: true });
        assert_eq!(m.standards.as_ref().unwrap().seismic_mass, preset);
        assert_eq!(m.options.mass_source.preset, preset);
        assert!(m.combos.values().any(|c| c.name.starts_with("LRFD")), "ASCE 7-22 combinations");
        assert!(s.design.settings.is_default(), "AISC 360-16 LRFD and ACI 318-19");
        assert!(m.materials.find("A992").is_some());
        // The template's live load is not storage: the mass is the dead load.
        assert_eq!(m.options.mass_source.pattern_factors(m).len(), 1);
    }
    // Egypt: framework only, no code combinations; the window says so.
    new_model_window(&mut h);
    choose_region(&mut h, "United States (ASCE 7 / AISC / ACI)", Region::Egypt);
    assert!(h.query_by_label_contains("Framework only").is_some());
    create(&mut h, "2D frame");
    let m = &h.state().state().model;
    assert_eq!(m.standards.as_ref().unwrap().region, Region::Egypt);
    assert!(m.combos.is_empty(), "no ECP combinations are implemented");
    assert!(m.combination_settings.is_none());
}

#[test]
fn project_standards_of_an_open_model() {
    let mut h = harness();
    assert!(h.state().state().model.standards.is_none(), "the example building predates project standards");
    run(&mut h, C::ProjectStandards);
    // It opens with what the model uses (US design codes).
    choose_region(&mut h, "United States (ASCE 7 / AISC / ACI)", Region::Eurocode);
    h.get_by_label("OK").click();
    h.run_steps(3);
    let s = h.state().state();
    assert_eq!(s.model.standards.as_ref().unwrap().region, Region::Eurocode);
    assert_eq!(s.design.settings.steel.code, keystone_design::DesignCode::En1993_1_1);
    assert_eq!(s.model.combination_settings.as_ref().unwrap().code, CombinationCode::En1990);
    assert!(s.dirty);
    // One undo step restores the model's standards and combinations.
    h.state_mut().state_mut().undo();
    assert!(h.state().state().model.standards.is_none());
}

#[test]
fn units_and_decimals_window() {
    let mut h = harness();
    run(&mut h, C::UnitsDecimals);
    h.get_by_label("US customary (kip, ft, in, ksi)").click();
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(3);
    let u = h.state().state().units();
    assert_eq!(u, UnitSystem::KIP_FT_F);
    assert_eq!(u.label(Quantity::SectionDimension), "in");
}

// ---- screenshots (need a GPU; run with --ignored) ------------------------------------------------

fn shots_dir() -> PathBuf {
    std::env::var("KEYSTONE_UI_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-shots"))
}

fn shot(h: &mut Harness<'_, KeystoneApp>, name: &str) {
    h.run_steps(4);
    let img = h.render().expect("render failed");
    std::fs::create_dir_all(shots_dir()).unwrap();
    img.save(shots_dir().join(format!("{name}.png"))).expect("save failed");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_standards() {
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
    let mut h = b.wgpu().build_eframe(|_cc| KeystoneApp::new(Some(building_path())));
    h.run_steps(5);
    new_model_window(&mut h);
    h.get_by_label("3D frame").click();
    shot(&mut h, "standards_01_new_model_eurocode");
    choose_region(&mut h, "Eurocode (EN)", Region::Us);
    shot(&mut h, "standards_02_new_model_us");
    h.get_by_label("Next ›").click();
    shot(&mut h, "standards_03_new_model_dimensions");
    create(&mut h, "3D frame");
    run(&mut h, C::ProjectStandards);
    shot(&mut h, "standards_04_project_standards");
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    run(&mut h, C::UnitsDecimals);
    shot(&mut h, "standards_05_units_and_decimals");
}
