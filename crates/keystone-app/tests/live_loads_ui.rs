//! Define › Pattern live loads… and Design › Live load reduction…: the
//! pattern window previews and generates the arrangements of a three-span
//! beam as one undo step and removes them; the reduction window turns the
//! reduction on with OK, and the design table then shows the factor.
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test live_loads_ui -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_app::state::ViewPlane;
use keystone_core::*;
use keystone_session::DesignKind;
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

fn three_spans() -> Model {
    let mut m = templates::continuous_beam(&[6.0, 6.0, 6.0]);
    templates::legacy_test_combinations(&mut m);
    m
}

/// 2 × 2 bays (8 × 6 m), three storeys, two-way floor load areas with 2.4 kPa live load.
fn building() -> Model {
    let mut m = templates::space_frame(2, 8.0, 2, 6.0, 3, 3.5);
    let live = m.patterns.find("LIVE").unwrap();
    m.frame_loads.retain(|l| l.pattern != live);
    for k in 1..=3 {
        let z = 3.5 * k as f64;
        for (x0, y0) in [(0.0, 0.0), (8.0, 0.0), (0.0, 6.0), (8.0, 6.0)] {
            let j: Vec<_> = [[x0, y0], [x0 + 8.0, y0], [x0 + 8.0, y0 + 6.0], [x0, y0 + 6.0]]
                .iter()
                .map(|q| m.joint_at([q[0], q[1], z], 1e-6).unwrap())
                .collect();
            m.add_load_area(j, Distribution::TwoWay, vec![LoadAreaLoad::uniform(live, 2400.0, LoadDirection::Gravity)]);
        }
    }
    keystone_loads::area_to_frame::update(&mut m);
    templates::legacy_test_combinations(&mut m);
    m
}

fn live_patterns(h: &Harness<'_, KeystoneApp>) -> Vec<String> {
    let m = &h.state().state().model;
    m.patterns.values().filter(|p| p.kind == PatternType::Live).map(|p| p.name.clone()).collect()
}

#[test]
fn pattern_live_window_generates_and_removes() {
    let mut h = harness(three_spans(), false);
    execute(&mut h, Cmd::PatternLiveLoads);
    h.get_by_label("4 arrangement(s)");
    h.get_by_label_contains("Alternate spans along X loaded (spans 1, 3)");
    let steps = h.state().state().history().descriptions.len();
    click(&mut h, "Generate");
    assert_eq!(live_patterns(&h), ["LIVE", "LIVE X odd", "LIVE X even", "LIVE X 1-2", "LIVE X 2-3"]);
    assert_eq!(h.state().state().history().descriptions.len(), steps + 1, "one undo step");
    assert!(h.state().state().status.starts_with("Generated pattern live loads of LIVE"), "{}", h.state().state().status);
    assert!(h.state().state().model.combos.find("LIVE patterns").is_some());
    // Alternate spans only: regenerated in place.
    click(&mut h, "All spans or alternate spans only");
    click(&mut h, "Regenerate");
    assert_eq!(live_patterns(&h), ["LIVE", "LIVE X odd", "LIVE X even"]);
    click(&mut h, "Remove generated");
    assert_eq!(live_patterns(&h), ["LIVE"]);
    assert!(h.state().state().model.live_patterns.is_empty());
}

#[test]
fn live_reduction_window_and_design_table() {
    let mut h = harness(building(), false);
    execute(&mut h, Cmd::LiveLoadReduction);
    click(&mut h, "Reduce the live load forces in design");
    click(&mut h, "ASCE 7-22 4.7 / 4.8");
    // The members' tributary areas show before applying.
    h.get_by_label_contains("with a tributary area");
    assert!(h.state().state().design.settings.live_reduction.is_none());
    click(&mut h, "OK");
    assert!(h.state().state().design.settings.live_reduction.is_some());
    // Design with it: the table gets the factor column.
    {
        let s = h.state_mut().state_mut();
        s.session.analyze().unwrap();
        s.session.run_design(DesignKind::Steel).unwrap();
    }
    h.run_steps(2);
    let (headers, rows) = keystone_app::design::table::build(h.state().state(), &UnitSystem::default());
    let k = headers.iter().position(|x| x == "LL factor").expect("factor column");
    assert!(rows.iter().any(|(_, r)| r[k] == format!("{:.3}", 0.25 + 4.57 / 24.0)));
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_live_loads() {
    let mut h = harness(three_spans(), true);
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.camera.set_view(-90.0, 10.0);
        s.fit_requested = true;
    }
    execute(&mut h, Cmd::PatternLiveLoads);
    shot(&mut h, "live_loads_pattern_window");

    let mut h = harness(building(), true);
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.camera.set_view(-60.0, 25.0);
        s.fit_requested = true;
    }
    execute(&mut h, Cmd::LiveLoadReduction);
    click(&mut h, "Reduce the live load forces in design");
    click(&mut h, "ASCE 7-22 4.7 / 4.8");
    shot(&mut h, "live_loads_reduction_window");
}
