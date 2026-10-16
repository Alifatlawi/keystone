//! Off-screen screenshots of the combination wizard (Define > Combination wizard…).
//!
//! Needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test combo_wizard -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_loads::combinations::is_generated_name;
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

fn generated_count(h: &Harness<'_, KeystoneApp>) -> usize {
    h.state().state().model.combos.values().filter(|c| is_generated_name(&c.name)).count()
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_combo_wizard() {
    let mut h = harness();
    let mut m = templates::slab_building(2, 6.0, 2, 5.0, 1, 3.5, 2);
    m.add_pattern_with_case("WIND", PatternType::Wind, 0.0);
    m.add_pattern_with_case("SNOW", PatternType::Snow, 0.0);
    // A combination of the user's own, which the wizard never touches.
    let dead = m.cases.find("DEAD").unwrap();
    m.add_combo("MY 1.4D", ComboType::LinearAdd, &[(ResultSource::Case(dead), 1.4)]);
    // No saved wizard settings, as in an older model: the wizard opens with EN 1990.
    m.combination_settings = None;
    h.state_mut().state_mut().replace_model(m, None);
    let before = h.state().state().model.combos.len();

    h.get_all_by_label("Define").next().expect("Define menu").click();
    h.run_steps(2);
    h.get_by_label("Combination wizard…").click();
    h.run_steps(3);
    shot(&mut h, "combo_wizard_01_en1990");

    h.get_by_label("ASCE 7-22").click();
    h.run_steps(3);
    shot(&mut h, "combo_wizard_02_asce7");

    h.get_by_label("Add to model").click();
    h.run_steps(3);
    let added = generated_count(&h);
    assert!(added > 10, "{added} generated combinations");
    assert!(h.state().state().model.combos.find("LRFD ENVELOPE").is_some());
    assert!(h.state().state().model.combos.find("ASD ENVELOPE").is_some());
    assert!(h.state().state().model.combos.values().any(|c| c.name.starts_with("LRFD 2: 1.2D + 1.6L")));
    // RSX and RSY: separate directions, alternatives unless chosen otherwise.
    assert!(h.state().state().model.combos.values().any(|c| c.name.contains("1.0E[RSX]")));
    let saved = h.state().state().model.combination_settings.clone().expect("settings saved with the model");
    assert_eq!(saved.code, keystone_core::loads::combination_settings::CombinationCode::Asce7);
    assert_eq!(saved.generated.len(), added);
    let after_add = h.state().state().model.combos.len();
    assert_eq!(after_add, before + added);

    // Replacing swaps the generated set for the new one, keeping the user's own combinations.
    h.get_by_label("Replace generated").click();
    h.run_steps(3);
    assert_eq!(h.state().state().model.combos.len(), after_add);

    // Switching to EN 1990 and replacing leaves only the EN set.
    h.get_by_label("EN 1990").click();
    h.run_steps(3);
    h.get_by_label("Replace generated").click();
    h.run_steps(3);
    let en = h.state().state().model.combos.values().filter(|c| c.name.starts_with("ULS ")).count();
    assert!(en > 5);
    assert!(h.state().state().model.combos.values().all(|c| !c.name.starts_with("LRFD ")));
    assert!(h.state().state().model.combos.find("MY 1.4D").is_some(), "the user's combinations are kept");

    h.get_by_label("Close").click();
    h.run_steps(2);
    h.get_all_by_label("Define").next().expect("Define menu").click();
    h.run_steps(2);
    h.get_by_label("Load combinations…").click();
    h.run_steps(3);
    shot(&mut h, "combo_wizard_03_list");
}

/// The wizard reopens with what was saved: EN 1990, a live case set to
/// category C (stored on its pattern), 6.10a/b, and the 100 % + 30 % rule.
#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_combo_wizard_reopens_saved() {
    use keystone_core::loads::combination_settings::{CombinationCode, CombinationSettings, SeismicDirections, UlsMethod};
    let mut h = harness();
    let mut m = templates::space_frame(1, 6.0, 1, 5.0, 2, 3.5);
    let live = m.patterns.find("LIVE").unwrap();
    m.patterns[live].action = Some(ActionCategory::Imposed(ImposedCategory::C));
    let mut s = CombinationSettings::new(CombinationCode::En1990);
    s.en1990.uls_method = UlsMethod::Eq610ab;
    s.en1990.seismic_directions = SeismicDirections::Percent30;
    m.combination_settings = Some(s);
    let m = keystone_loads::combinations::with_code_combinations(m);
    assert!(m.combos.values().any(|c| c.name.contains("Q(C)")));
    assert!(m.combos.values().any(|c| c.name.contains("1.0E[RSX] + 0.3E[RSY]")));
    h.state_mut().state_mut().replace_model(m, None);
    h.get_all_by_label("Define").next().expect("Define menu").click();
    h.run_steps(2);
    h.get_by_label("Combination wizard…").click();
    h.run_steps(3);
    shot(&mut h, "combo_wizard_04_reopened");
    let before: Vec<String> = h.state().state().model.combos.values().map(|c| c.name.clone()).collect();
    h.get_by_label("Replace generated").click();
    h.run_steps(3);
    let after: Vec<String> = h.state().state().model.combos.values().map(|c| c.name.clone()).collect();
    assert_eq!(before, after, "replacing reproduces the same combinations");
}

/// Define › Load patterns: action category per pattern with ψ0, ψ1, ψ2
/// read-only, and the self-weight line.
#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_load_patterns_categories() {
    let mut h = harness();
    let mut m = templates::portal_frame_2d(2, 6.0, 2, 3.5);
    m.add_pattern_with_case("SNOW", PatternType::Snow, 0.0);
    m.add_pattern_with_case("STORAGE", PatternType::Live, 0.0);
    let storage = m.patterns.find("STORAGE").unwrap();
    m.patterns[storage].action = Some(ActionCategory::Imposed(ImposedCategory::E));
    m.combination_settings = Some(keystone_core::loads::combination_settings::CombinationSettings::default());
    h.state_mut().state_mut().replace_model(m, None);
    h.get_all_by_label("Define").next().expect("Define menu").click();
    h.run_steps(2);
    h.get_by_label("Load patterns…").click();
    h.run_steps(3);
    shot(&mut h, "load_patterns_01_categories");
}
