//! Analysis-time area meshing in the app: Assign › Area mesh…, Display ›
//! Analysis mesh (elements coloured by quality), and the deformed shape and
//! shell contours drawn on the mesh.
//!
//! Needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test area_mesh -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::state::{DisplayMode, ResultView, ViewPlane};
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

/// One storey, 2 × 2 bays of 6 m × 5 m, one slab area per bay meshed at
/// analysis time ("auto", 1 m), and a triangular canopy area beside it.
fn model() -> Model {
    let mut m = keystone_core::templates::with_legacy_test_combinations(templates::slab_building(2, 6.0, 2, 5.0, 1, 3.5, 1));
    m.options.area_mesh = AreaMesh::new(MeshMethod::Auto { size: 1.0 });
    let slab = m.shell_sections.first_id().unwrap();
    let tol = m.merge_tolerance();
    let a = m.joint_at([12.0, 0.0, 3.5], tol).unwrap();
    let b = m.joint_at([12.0, 5.0, 3.5], tol).unwrap();
    let tip = m.add_joint([15.0, 1.0, 3.5]);
    m.add_area(vec![a, tip, b], slab);
    m
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_area_mesh() {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut h = Harness::builder().with_size([1440.0, 900.0]).with_accessibility_check(false).wgpu().build_eframe(|_cc| KeystoneApp::new(None));
    h.state_mut().state_mut().replace_model(model(), None);
    h.run_steps(3);
    h.get_by_label("One window").click();
    h.run_steps(2);

    // Assign › Area mesh… with two bays selected.
    {
        let s = h.state_mut().state_mut();
        let some: Vec<_> = s.model.areas.ids().take(2).collect();
        s.selection.areas.extend(some);
    }
    h.get_by_label("Assign").click();
    h.run_steps(2);
    h.get_by_label("Area mesh…").click();
    h.run_steps(3);
    h.get_by_label("Preview").click();
    h.run_steps(3);
    shot(&mut h, "mesh_01_dialog");
    h.get_by_label("Cancel").click();
    h.run_steps(2);

    // Display › Analysis mesh, in plan and in 3D.
    {
        let s = h.state_mut().state_mut();
        s.selection.areas.clear();
        s.display.show_mesh = true;
        s.view = ViewPlane::Plan(1);
        s.fit_requested = true;
        s.display_mode = DisplayMode::Extruded;
    }
    shot(&mut h, "mesh_02_quality_plan");
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::ThreeD;
        s.camera.set_view(-60.0, 28.0);
        s.fit_requested = true;
    }
    shot(&mut h, "mesh_03_quality_3d");

    // Results on the mesh.
    h.get_by_label("Run").click();
    wait_for_results(&mut h);
    assert!(h.state().state().results.is_some(), "analysis failed: {:?}", h.state().state().messages);
    let res = h.state().state().results.clone().unwrap();
    assert!(res.mesh.summary.elements > 100, "{:?}", res.mesh.summary);
    assert!(h.state().state().messages.iter().any(|m| m.text.starts_with("Area mesh:")), "{:?}", h.state().state().messages);
    h.state_mut().state_mut().show_messages = false;
    let src = ResultSource::Case(h.state().state().model.cases.find("DEAD").unwrap());
    {
        let s = h.state_mut().state_mut();
        s.result_view = ResultView::Deformed(src);
        s.display.scale = 3.0;
    }
    shot(&mut h, "mesh_04_deformed");
    {
        let s = h.state_mut().state_mut();
        s.result_view = ResultView::AreaForces(src, 3);
        s.display.scale = 1.0;
    }
    shot(&mut h, "mesh_05_m11_contour");
    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::Plan(1);
        s.fit_requested = true;
        s.display_mode = DisplayMode::Wireframe;
    }
    shot(&mut h, "mesh_06_m11_plan_wire");
}
