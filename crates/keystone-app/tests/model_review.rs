//! The model review window: the checklist of an analysed portal frame with a
//! load put on a loose joint (equilibrium fails), selecting the objects of a
//! clicked item, and the design criteria window. Needs a GPU adapter, so it
//! is ignored:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test model_review -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_core::check::ObjectRef;
use keystone_core::*;
use keystone_session::review::Status;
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

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_model_review_window() {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut h = Harness::builder()
        .with_size([1440.0, 900.0])
        .with_accessibility_check(false)
        .wgpu()
        .build_eframe(|_cc| KeystoneApp::new(None));
    let mut model = keystone_core::templates::with_legacy_test_combinations(templates::portal_frame_2d(2, 6.0, 2, 3.5));
    let p = model.patterns.first_id().unwrap();
    let loose = model.add_joint([6.0, 0.0, 9.0]);
    model.joint_loads.push(JointLoad::new(p, loose, [0.0, 0.0, -40e3, 0.0, 0.0, 0.0]));
    h.state_mut().state_mut().replace_model(model, None);
    h.state_mut().state_mut().session.analyze().unwrap();
    h.run_steps(3);

    h.get_by_label("Analyze").click();
    h.run_steps(2);
    shot(&mut h, "review_00_menu");
    h.get_by_label("Model review…").click();
    h.run_steps(4);
    shot(&mut h, "review_01_window");

    // The failing equilibrium item names the loose joint; clicking selects it.
    let review = h.state().state().session.model_review();
    let failing = review.items.iter().find(|i| i.status == Status::Fail).expect("a failing item").clone();
    assert!(failing.objects.contains(&ObjectRef::Joint(loose)), "{failing:?}");
    h.get_by_label(&failing.message).click();
    h.run_steps(3);
    {
        let s = h.state().state();
        assert!(s.selection.joints.contains(&loose));
        assert!(s.selection.frames.is_empty());
    }
    shot(&mut h, "review_02_selected");

    h.get_by_label("Design criteria…").click();
    h.run_steps(4);
    shot(&mut h, "review_03_design_criteria");
}
