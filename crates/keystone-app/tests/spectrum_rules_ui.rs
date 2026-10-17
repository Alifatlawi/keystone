//! Response spectrum code rules and the user seismic loads in their windows,
//! on the building verification model: a user coefficient definition with
//! torsion patterns for spectrum cases, then RSX scaled to its base shear
//! with accidental torsion, analysed, with the factor table in the case
//! window.
//!
//! The behaviour tests run without a GPU. The screenshots need a GPU adapter
//! and are ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test spectrum_rules_ui -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_core::seismic::*;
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

fn click(h: &mut Harness<'_, KeystoneApp>, label: &str) {
    h.get_by_label(label).scroll_to_me();
    h.run_steps(4);
    h.get_by_label(label).click();
    h.run_steps(3);
}

fn shot(h: &mut Harness<'_, KeystoneApp>, name: &str) {
    h.run_steps(4);
    let img = h.render().expect("render failed");
    img.save(out_dir().join(format!("{name}.png"))).expect("save failed");
}

/// Seismic window: user coefficient (defaults C = 0.1, k = 1) with torsion
/// patterns for spectrum cases, generated.
fn user_coefficient_steps(h: &mut Harness<'_, KeystoneApp>) {
    run(h, Cmd::SeismicLoads);
    click(h, "User coefficient");
    click(h, "Torsion patterns for response spectrum cases");
}

fn generate(h: &mut Harness<'_, KeystoneApp>) {
    click(h, "Generate");
    let def = h.state().state().model.seismic.clone().expect("generated");
    assert!(matches!(def.code, SeismicCode::UserCoefficient(_)));
    assert!(def.spectrum_torsion);
    assert_eq!(def.generated.len(), 2);
    assert!(def.generated.iter().all(|g| g.torsion.is_some()));
    // V = 0.1·W in both directions.
    assert!(def.generated.iter().all(|g| (g.base_shear - 0.1 * g.weight).abs() < 1e-9 * g.weight));
}

/// Load cases window: RSX with scaling and torsion, applied and analysed.
fn rules_steps(h: &mut Harness<'_, KeystoneApp>) {
    run(h, Cmd::LoadCases);
    h.get_by_label("RSX (Response spectrum)").click();
    h.run_steps(2);
    click(h, "Scale to the static base shear where the spectrum gives less");
    click(h, "Add the accidental torsion of the seismic loads");
    click(h, "Apply");
    let m = &h.state().state().model;
    let LoadCaseKind::ResponseSpectrum { rules, .. } = &m.cases[m.cases.find("RSX").unwrap()].kind else { panic!("RSX") };
    assert_eq!(*rules, SpectrumRules { scaling: Some(BaseShearScaling::default()), torsion: true });
    h.state_mut().state_mut().session.analyze().expect("analysis");
    h.run_steps(3);
}

#[test]
fn user_coefficient_and_spectrum_rules_from_the_windows() {
    let mut h = harness(false);
    user_coefficient_steps(&mut h);
    generate(&mut h);
    rules_steps(&mut h);
    let s = h.state().state();
    let id = s.model.cases.find("RSX").unwrap();
    let r = s.results.as_ref().unwrap().spectrum(id).unwrap().rules.as_ref().expect("rules applied");
    let d = &r.directions[0];
    let v = s.model.seismic.as_ref().unwrap().generated_direction(0).unwrap().base_shear;
    assert_eq!(d.static_base_shear, Some(v));
    assert!((d.force_factor - (v / d.spectrum_base_shear).max(1.0)).abs() < 1e-12);
    assert!(d.torsion.as_deref().is_some_and(|p| p.ends_with("X-T")));
    h.get_by_label("Last analysis");
}

#[test]
fn user_storey_forces_table() {
    let mut h = harness(false);
    run(&mut h, Cmd::SeismicLoads);
    click(&mut h, "User storey forces");
    h.run_steps(4);
    click(&mut h, "Generate");
    let def = h.state().state().model.seismic.clone().expect("generated");
    let SeismicCode::UserForces(p) = &def.code else { panic!("user forces: {:?}", def.code) };
    // One row per storey found, all zero until typed.
    assert_eq!(p.rows.len(), 5);
    assert!(p.rows.iter().all(|r| r.force == [0.0, 0.0]));
}

#[test]
fn new_cases_follow_the_project_region() {
    let mut h = harness(false);
    h.state_mut().state_mut().model.standards = Some(keystone_core::model::standards::ProjectStandards::for_region(keystone_core::model::standards::Region::Us));
    run(&mut h, Cmd::LoadCases);
    click(&mut h, "Add response spectrum case");
    let m = &h.state().state().model;
    let mut rules = m.cases.values().filter_map(|c| match &c.kind {
        LoadCaseKind::ResponseSpectrum { rules, .. } => Some(*rules),
        _ => None,
    });
    assert!(rules.any(|r| r == SpectrumRules::for_code(true)), "the new case scales and adds torsion");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_spectrum_rules_screens() {
    let mut h = harness(true);
    user_coefficient_steps(&mut h);
    shot(&mut h, "rs_01_seismic_user_coefficient");
    generate(&mut h);
    rules_steps(&mut h);
    shot(&mut h, "rs_02_case_rules_after_analysis");

    let mut h = harness(true);
    run(&mut h, Cmd::SeismicLoads);
    click(&mut h, "User storey forces");
    h.run_steps(4);
    shot(&mut h, "rs_03_seismic_user_storey_forces");
}
