//! Dynamics windows (T-H) on the building verification model: the modal
//! case's mass participation target and readout, the mass source preset in
//! Analysis options, and the EC8 spectrum parameters (γI, vertical
//! component, values table).
//!
//! The behaviour tests run without a GPU. The screenshots need a GPU adapter
//! and are ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test dynamics_ui -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_core::*;
use std::path::PathBuf;

fn building_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/building.ksm")
}

fn out_dir() -> PathBuf {
    std::env::var("KEYSTONE_UI_SHOTS").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-shots"))
}

fn harness(gpu: bool) -> Harness<'static, KeystoneApp> {
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
    let mut h = if gpu {
        std::fs::create_dir_all(out_dir()).unwrap();
        b.wgpu().build_eframe(|_cc| KeystoneApp::new(Some(building_path())))
    } else {
        b.build_eframe(|_cc| KeystoneApp::new(Some(building_path())))
    };
    h.run_steps(5);
    h
}

fn run(h: &mut Harness<'_, KeystoneApp>, cmd: Cmd) {
    let ctx = h.ctx.clone();
    let c = command(cmd);
    (c.execute.expect("implemented"))(h.state_mut(), &ctx);
    h.run_steps(3);
}

fn shot(h: &mut Harness<'_, KeystoneApp>, name: &str) {
    h.run_steps(4);
    let img = h.render().expect("render failed");
    img.save(out_dir().join(format!("{name}.png"))).expect("save failed");
}

fn modal_case(h: &Harness<'_, KeystoneApp>) -> LoadCase {
    let m = &h.state().state().model;
    m.cases[m.cases.find("MODAL").unwrap()].clone()
}

/// Load cases window: switch MODAL to "until 90 % in X and Y", apply, analyse;
/// the readout then shows the participation table and that the target is reached.
fn modal_target_steps(h: &mut Harness<'_, KeystoneApp>) {
    run(h, Cmd::LoadCases);
    h.get_by_label("MODAL (Modal)").click();
    h.run_steps(2);
    h.get_by_label("Until a mass participation target").click();
    h.run_steps(2);
    h.get_by_label("Apply").click();
    h.run_steps(2);
    let c = modal_case(h);
    assert_eq!(c.kind, LoadCaseKind::Modal { modes: 100, use_pdelta: false, target: Some(MassTarget::default()) });
    h.state_mut().state_mut().session.analyze().expect("analysis");
    h.run_steps(3);
}

#[test]
fn modal_target_and_participation_readout() {
    let mut h = harness(false);
    modal_target_steps(&mut h);
    h.get_by_label_contains("90 % reached in the checked directions");
    h.get_by_label("Effective modal mass (last analysis)");
    // Description and the "to solve" flag.
    h.get_by_label("Analyse this case").click();
    h.run_steps(2);
    h.get_by_label("Apply").click();
    h.run_steps(2);
    assert!(!modal_case(&h).solve);
}

/// Analysis options: the EN 1998-1 preset shows the factor of every pattern;
/// the self-weight basis switch removes the double counting.
#[test]
fn mass_source_preset_in_analysis_options() {
    let mut h = harness(false);
    run(&mut h, Cmd::AnalysisOptions);
    h.get_by_label("EN 1998-1").click();
    h.run_steps(2);
    // LIVE is ASCE live (EN category B): ψE = 0.8 × 0.3.
    h.get_by_label_contains("ψE = φ·ψ2 = 0.8 × 0.3 = 0.24");
    h.get_by_label("Element self mass + applied loads").click();
    h.run_steps(2);
    h.get_by_label("Apply").click();
    h.run_steps(2);
    let ms = h.state().state().model.options.mass_source.clone();
    assert_eq!(ms.preset, Some(MassPreset::En1998 { occupancy: En1998Occupancy::Correlated }));
    assert!(ms.element_self_mass && !ms.pattern_self_weight);
}

/// Spectrum functions: a new EC8 function with importance class III (γI =
/// 1.2) and the vertical component.
#[test]
fn ec8_spectrum_importance_and_vertical() {
    let mut h = harness(false);
    run(&mut h, Cmd::Spectra);
    h.get_by_label("Add Eurocode 8").click();
    h.run_steps(2);
    h.get_by_label("Vertical").click();
    h.run_steps(2);
    h.get_by_label("Apply").click();
    h.run_steps(2);
    let m = &h.state().state().model;
    let f = m.spectra.values().find(|f| f.name == "EC8").expect("EC8 function");
    let SpectrumKind::Eurocode8(e) = &f.kind else { panic!() };
    assert_eq!(e.component, Ec8Component::Vertical);
    h.get_by_label("Vertical design ground acceleration");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_dynamics_screens() {
    let mut h = harness(true);
    modal_target_steps(&mut h);
    shot(&mut h, "dyn_01_modal_target_readout");

    let mut h = harness(true);
    run(&mut h, Cmd::AnalysisOptions);
    h.get_by_label("EN 1998-1").click();
    shot(&mut h, "dyn_02_mass_source_en1998");
    h.get_by_label("ASCE 7-22").click();
    shot(&mut h, "dyn_03_mass_source_asce7");

    let mut h = harness(true);
    run(&mut h, Cmd::Spectra);
    h.get_by_label("Add Eurocode 8").click();
    h.run_steps(2);
    h.get_by_label("Values").click();
    shot(&mut h, "dyn_04_spectrum_ec8");
    h.get_by_label("Vertical").click();
    shot(&mut h, "dyn_05_spectrum_ec8_vertical");
    // Switching functions with unapplied edits asks first: apply them.
    h.get_by_label("Apply").click();
    h.run_steps(2);
    h.get_by_label("ASCE7 (ASCE 7)").click();
    h.run_steps(2);
    h.get_by_label("Divide by R/Ie").click();
    shot(&mut h, "dyn_06_spectrum_asce7");

    let mut h = harness(true);
    run(&mut h, Cmd::TimeFunctions);
    h.get_by_label("Add table").click();
    shot(&mut h, "dyn_07_time_function_import_unit");
}
