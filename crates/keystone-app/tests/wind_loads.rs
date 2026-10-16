//! Off-screen screenshots of Define > Wind loads… on the building
//! verification model: ASCE 7-22 preview, generation (one undo step), the
//! patterns and trace, and the EN 1991-1-4 variant.
//!
//! Needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test wind_loads -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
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
    Harness::builder()
        .with_size([1440.0, 900.0])
        .with_accessibility_check(false)
        .wgpu()
        .build_eframe(|_cc| KeystoneApp::new(None))
}

fn wind_patterns(h: &Harness<'_, KeystoneApp>) -> usize {
    h.state().state().model.patterns.values().filter(|p| p.kind == PatternType::Wind).count()
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_wind_loads() {
    let mut h = harness();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/building.ksm");
    let m = keystone_io::load_model(&path).unwrap();
    h.state_mut().state_mut().replace_model(m, None);

    h.get_all_by_label("Define").next().expect("Define menu").click();
    h.run_steps(2);
    h.get_by_label("Wind loads…").click();
    h.run_steps(3);
    shot(&mut h, "wind_01_asce7_preview");

    let steps = h.state().state().history().descriptions.len();
    h.get_by_label("Generate").click();
    h.run_steps(3);
    assert_eq!(wind_patterns(&h), 14);
    assert_eq!(h.state().state().history().descriptions.len(), steps + 1, "one undo step");
    assert!(h.state().state().status.starts_with("Generated wind loads (ASCE 7-22"), "{}", h.state().state().status);
    // The button now regenerates in place.
    h.get_by_label("Regenerate").click();
    h.run_steps(3);
    assert_eq!(wind_patterns(&h), 14);

    h.get_by_label("Patterns (14)").click();
    h.run_steps(3);
    shot(&mut h, "wind_02_patterns");
    h.get_by_label("Patterns (14)").click();
    h.run_steps(2);
    h.get_by_label("Calculation trace").click();
    h.run_steps(3);
    shot(&mut h, "wind_03_trace");
    h.get_by_label("Calculation trace").click();
    h.run_steps(2);

    h.get_by_label("EN 1991-1-4").click();
    h.run_steps(3);
    shot(&mut h, "wind_04_en1991_preview");
}
