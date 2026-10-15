//! Drives the real application off-screen and saves a screenshot of each step.
//!
//! Needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test ui_walkthrough -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::state::{ResultView, ViewPlane};
use keystone_core::ResultSource;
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
    img.save(out_dir().join(format!("{name}.png"))).expect("save failed");
}

fn wait_for_results(h: &mut Harness<'_, KeystoneApp>) {
    for _ in 0..500 {
        h.step();
        if h.state().state().results.is_some() || h.state().state().job.is_none() && !h.state().state().messages.is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("analysis did not finish");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_walkthrough() {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut h = Harness::builder().with_size([1440.0, 900.0]).with_accessibility_check(false).wgpu().build_eframe(|_cc| KeystoneApp::new(None));
    shot(&mut h, "01_start_portal_template");

    h.get_by_label("New").click();
    shot(&mut h, "02_new_model_dialog");
    h.get_by_label("3D frame").click();
    h.run_steps(2);
    h.get_by_label("Create").click();
    shot(&mut h, "03_building_3d");

    h.get_by_label("Run").click();
    wait_for_results(&mut h);
    assert!(h.state().state().results.is_some(), "analysis failed: {:?}", h.state().state().messages);
    h.state_mut().state_mut().show_messages = false;
    shot(&mut h, "04_deformed_dead");

    let src = match h.state().state().result_view {
        ResultView::Deformed(s) => s,
        _ => ResultSource::Case(h.state().state().model.cases.first_id().unwrap()),
    };
    h.state_mut().state_mut().result_view = ResultView::Forces(src, 5);
    shot(&mut h, "05_moment_m3");

    let modal = h.state().state().model.cases.find("MODAL").unwrap();
    {
        let s = h.state_mut().state_mut();
        s.display.animate = false;
        s.result_view = ResultView::Mode(modal, 0);
    }
    shot(&mut h, "06_mode_1");

    h.state_mut().state_mut().result_view = ResultView::Reactions(src);
    shot(&mut h, "07_reactions");

    h.state_mut().state_mut().result_view = ResultView::Forces(src, 5);
    h.get_by_label("XZ").click();
    shot(&mut h, "08_elevation_moment");

    h.get_by_label("Tables").click();
    shot(&mut h, "09_tables");

    // Back to the model: a plan view with a selection and the inspector.
    {
        let s = h.state_mut().state_mut();
        s.result_view = ResultView::None;
        s.view = ViewPlane::Plan(1);
        s.fit_requested = true;
        let some: Vec<_> = s.model.frames.ids().take(6).collect();
        s.selection.frames.extend(some);
        s.display.loads = s.model.patterns.find("DEAD");
    }
    shot(&mut h, "10_plan_selection_loads");

    h.get_by_label("Define").click();
    h.run_steps(2);
    h.get_by_label("Frame sections…").click();
    shot(&mut h, "11_sections_dialog");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_response_spectrum() {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut h = Harness::builder().with_size([1440.0, 900.0]).with_accessibility_check(false).wgpu().build_eframe(|_cc| KeystoneApp::new(None));
    h.get_by_label("New").click();
    h.run_steps(2);
    h.get_by_label("3D frame").click();
    h.run_steps(2);
    h.get_by_label("Create").click();
    h.run_steps(2);

    h.get_by_label("Define").click();
    h.run_steps(2);
    h.get_by_label("Response spectrum functions…").click();
    shot(&mut h, "20_spectrum_functions");
    h.get_by_label("Add Eurocode 8").click();
    shot(&mut h, "21_spectrum_ec8");

    h.get_by_label("Run").click();
    wait_for_results(&mut h);
    assert!(h.state().state().results.is_some(), "analysis failed: {:?}", h.state().state().messages);
    let rsx = h.state().state().model.cases.find("RSX").unwrap();
    {
        let s = h.state_mut().state_mut();
        s.show_messages = false;
        s.result_view = ResultView::Forces(ResultSource::Case(rsx), 5);
    }
    shot(&mut h, "22_rsx_moment");
    h.get_by_label("Tables").click();
    shot(&mut h, "23_rsx_tables");
}
