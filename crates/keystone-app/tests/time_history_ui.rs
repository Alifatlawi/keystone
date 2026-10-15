//! Off-screen screenshots of the time history dialogs and results.
//!
//! Needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test time_history_ui -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::state::ResultView;
use keystone_core::*;
use std::path::PathBuf;
use std::time::Duration;

fn out_dir() -> PathBuf {
    std::env::var("KEYSTONE_UI_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-shots"))
}

fn shot(h: &mut Harness<'_, KeystoneApp>, name: &str) {
    h.run_steps(4);
    let img = h.render().expect("render failed");
    img.save(out_dir().join(format!("{name}.png")))
        .expect("save failed");
}

fn harness() -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    Harness::builder()
        .with_size([1440.0, 900.0])
        .with_accessibility_check(false)
        .wgpu()
        .build_eframe(|_cc| KeystoneApp::new(None))
}

/// Adds a 20 s synthetic accelerogram (in g, every 0.01 s) to the app's model.
fn add_record(h: &mut Harness<'_, KeystoneApp>) {
    let values: Vec<f64> = (0..2000)
        .map(|n| {
            let t = n as f64 * 0.01;
            let envelope = if t < 2.0 {
                t / 2.0
            } else if t < 8.0 {
                1.0
            } else {
                (-(t - 8.0) * 0.4).exp()
            };
            envelope
                * (0.25 * (2.0 * std::f64::consts::PI * t / 0.45).sin()
                    + 0.12 * (2.0 * std::f64::consts::PI * t / 0.17 + 1.0).sin())
        })
        .collect();
    let f = TimeFunction {
        name: "EQ1".into(),
        kind: TimeFunctionKind::Table { dt: 0.01, values },
    };
    h.state_mut().state_mut().edit("Added time function", |m| {
        m.time_functions.insert(f);
    });
}

fn open_menu_item(h: &mut Harness<'_, KeystoneApp>, menu: &str, item: &str) {
    h.get_all_by_label(menu).next().expect("menu").click();
    h.run_steps(2);
    h.get_by_label(item).click();
    h.run_steps(2);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_time_functions_dialog() {
    let mut h = harness();
    add_record(&mut h);
    open_menu_item(&mut h, "Define", "Time functions…");
    shot(&mut h, "50_time_function_record");
    h.get_by_label("Add sine").click();
    shot(&mut h, "51_time_function_sine");
    h.get_by_label("Add points").click();
    shot(&mut h, "52_time_function_points");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_time_history_case_and_results() {
    let mut h = harness();
    add_record(&mut h);
    open_menu_item(&mut h, "Define", "Load cases…");
    h.get_by_label("Add time history case").click();
    shot(&mut h, "53_time_history_case_modal");
    // The direct integration settings (the draft only; the case stays modal).
    h.get_by_label("Direct integration").click();
    shot(&mut h, "53b_time_history_case_direct");

    h.run_steps(2);
    h.get_by_label("Run").click();
    for _ in 0..1000 {
        h.step();
        let s = h.state().state();
        if s.results.is_some() || s.job.is_none() && !s.messages.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        h.state().state().results.is_some(),
        "analysis failed: {:?}",
        h.state().state().messages
    );
    let th = h
        .state()
        .state()
        .model
        .cases
        .find("TH")
        .expect("time history case");
    assert!(
        h.state()
            .state()
            .results
            .as_ref()
            .unwrap()
            .time_history(th)
            .is_some()
    );
    {
        let s = h.state_mut().state_mut();
        s.show_messages = false;
        s.result_view = ResultView::Forces(ResultSource::Case(th), 5);
    }
    open_menu_item(&mut h, "Display", "Time history plot…");
    shot(&mut h, "54_time_history_envelope_and_plot");
    h.get_by_label("Base reaction").click();
    shot(&mut h, "55_time_history_base_reaction");
}
