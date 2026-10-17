//! The second pass of seismic and wind rules in their windows: ASCE 7-22
//! Cs by Method 1 from a pasted multi-period spectrum, EN 1998-1
//! T1 = 2·√d from the static analysis, and the ASCE 7-22 envelope
//! procedure with roof pressures on the roof areas.
//!
//! The tests drive the windows without a GPU. The screenshot test needs a
//! GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test seismic_wind_rules -- --ignored`

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_core::seismic::*;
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
    let b = Harness::builder().with_size([1440.0, 900.0]).with_accessibility_check(false);
    let b = if gpu { b.wgpu() } else { b };
    b.build_eframe(|_cc| KeystoneApp::new(None))
}

fn open(h: &mut Harness<'_, KeystoneApp>, item: &str) {
    h.get_all_by_label("Define").next().expect("Define menu").click();
    h.run_steps(2);
    h.get_by_label(item).click();
    h.run_steps(3);
}

fn click(h: &mut Harness<'_, KeystoneApp>, label: &str) {
    h.get_by_label(label).scroll_to_me();
    h.run_steps(6);
    h.get_by_label(label).click();
    h.run_steps(3);
}

fn building(h: &mut Harness<'_, KeystoneApp>) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/building.ksm");
    h.state_mut().state_mut().replace_model(keystone_io::load_model(&path).unwrap(), None);
}

const SPECTRUM: &str = "T\tSa\n0\t0.40\n0.1\t1.00\n0.2\t0.80\n0.5\t0.47\n1.0\t0.26\n2.0\t0.12\n5.0\t0.04\n10\t0.014";

/// Method 1 with the spectrum pasted into the window (with its header line).
fn method_1(gpu: bool) -> Harness<'static, KeystoneApp> {
    let mut h = harness(gpu);
    building(&mut h);
    open(&mut h, "Seismic loads…");
    click(&mut h, "Spectrum Sa(T) (Method 1)");
    let field = h.get_all_by_role(Role::MultilineTextInput).next().expect("the spectrum field");
    field.focus();
    h.run_steps(2);
    h.get_all_by_role(Role::MultilineTextInput).next().unwrap().type_text(SPECTRUM);
    h.run_steps(4);
    h
}

#[test]
fn seismic_method_1_from_the_window() {
    let mut h = method_1(false);
    h.get_by_label("Generate").click();
    h.run_steps(3);
    let s = h.state().state();
    let def = s.model.seismic.as_ref().expect("generated");
    let SeismicCode::Asce7_22(p) = &def.code else { panic!("ASCE 7") };
    let CsMethod::MultiPeriod(spec) = &p.cs_method else { panic!("Method 1: {:?}", p.cs_method) };
    assert_eq!(spec.points.len(), 8, "the header line is skipped");
    assert_eq!(spec.points[1], [0.1, 1.0]);
}

#[test]
fn en_period_from_the_top_displacement_in_the_window() {
    let mut h = harness(false);
    building(&mut h);
    open(&mut h, "Seismic loads…");
    click(&mut h, "EN 1998-1");
    h.get_all_by_value("All other structures").next().expect("structure type").click();
    h.run_steps(3);
    h.get_by_label("From the top displacement, T1 = 2·√d (4.9)").click();
    h.run_steps(4);
    assert!(h.get_all_by_label("From a static analysis").next().is_some());
    h.get_by_label("Generate").click();
    h.run_steps(3);
    let s = h.state().state();
    let def = s.model.seismic.as_ref().expect("generated");
    let SeismicCode::En1998_1(p) = &def.code else { panic!("EN 1998-1") };
    assert_eq!(p.system, En1998PeriodSystem::TopDisplacement { d: None });
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_seismic_wind_rules() {
    let mut h = method_1(true);
    click(&mut h, "Lateral strength of the elements (0)");
    click(&mut h, "Add element");
    shot(&mut h, "seismic_07_asce7_method1_strength");

    let mut h = harness(true);
    building(&mut h);
    open(&mut h, "Seismic loads…");
    click(&mut h, "EN 1998-1");
    h.get_all_by_value("All other structures").next().expect("structure type").click();
    h.run_steps(3);
    h.get_by_label("From the top displacement, T1 = 2·√d (4.9)").click();
    h.run_steps(4);
    shot(&mut h, "seismic_08_en1998_top_displacement");
}
