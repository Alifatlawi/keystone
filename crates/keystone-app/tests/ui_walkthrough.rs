//! Drives the real application off-screen and saves a screenshot of each step.
//!
//! Needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test ui_walkthrough -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::state::{ResultView, ViewPlane};
use eframe::egui;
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

/// A 6 m x 5 m slab on four columns with edge beams, meshed 4 x 4, with a
/// uniform area load and a rigid diaphragm on the slab joints.
fn slab_model() -> Model {
    let mut m = Model::new("Slab on columns");
    m.grid = GridSystem { x: vec![0.0, 6.0], y: vec![0.0, 5.0], z: vec![0.0, 3.5], ..Default::default() };
    let mat = m.materials.insert(Material::concrete("C30", 30.0e6));
    let col = m.sections.insert(FrameSection::new("COL400", mat, SectionShape::Rectangle { depth: 0.4, width: 0.4 }));
    let beam = m.sections.insert(FrameSection::new("B300x500", mat, SectionShape::Rectangle { depth: 0.5, width: 0.3 }));
    let slab = m.shell_sections.insert(ShellSection::new("SLAB200", mat, ShellKind::Shell, 0.2));
    let corners = [[0.0, 0.0], [6.0, 0.0], [6.0, 5.0], [0.0, 5.0]];
    let top: Vec<JointId> = corners.iter().map(|&[x, y]| m.add_joint([x, y, 3.5])).collect();
    for (&[x, y], &t) in corners.iter().zip(&top) {
        let base = m.add_joint([x, y, 0.0]);
        m.joints[base].restraint = restraint::FIXED;
        m.add_frame(base, t, col);
    }
    for k in 0..4 {
        m.add_frame(top[k], top[(k + 1) % 4], beam);
    }
    let area = m.add_area(top, slab);
    let (dead, _) = m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
    m.add_area_load(dead, area, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 3.0e3 });
    keystone_core::edit::mesh::divide_area(&mut m, area, 4, 4);
    let d = m.diaphragms.insert(Diaphragm { name: "D1".into() });
    for (_, j) in m.joints.iter_mut() {
        if (j.position[2] - 3.5).abs() < 1e-9 {
            j.diaphragm = Some(d);
        }
    }
    m
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_shells() {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut h = Harness::builder().with_size([1440.0, 900.0]).with_accessibility_check(false).wgpu().build_eframe(|_cc| KeystoneApp::new(None));
    h.state_mut().state_mut().replace_model(slab_model(), None);
    shot(&mut h, "30_shell_model");

    {
        let s = h.state_mut().state_mut();
        s.display.loads = s.model.patterns.find("DEAD");
        s.display.frame_labels = true;
    }
    shot(&mut h, "31_area_loads");
    h.state_mut().state_mut().display.frame_labels = false;

    h.get_by_label("Run").click();
    wait_for_results(&mut h);
    assert!(h.state().state().results.is_some(), "analysis failed: {:?}", h.state().state().messages);
    h.state_mut().state_mut().show_messages = false;
    shot(&mut h, "32_deformed");

    let src = ResultSource::Case(h.state().state().model.cases.find("DEAD").unwrap());
    h.state_mut().state_mut().result_view = ResultView::AreaForces(src, 3);
    shot(&mut h, "33_m11_contour");

    {
        let s = h.state_mut().state_mut();
        s.view = ViewPlane::Plan(1);
        s.fit_requested = true;
    }
    h.run_steps(2);
    h.hover_at(egui::pos2(720.0, 500.0));
    for _ in 0..10 {
        h.step();
        std::thread::sleep(Duration::from_millis(60));
    }
    shot(&mut h, "34_m11_plan_tooltip");
    h.remove_cursor();

    {
        let s = h.state_mut().state_mut();
        s.result_view = ResultView::None;
        let some: Vec<_> = s.model.areas.ids().take(4).collect();
        s.selection.areas.extend(some);
    }
    shot(&mut h, "35_area_selection");

    {
        let s = h.state_mut().state_mut();
        s.selection.clear();
        let slab_joints: Vec<_> = s.model.joints.iter().filter(|(_, j)| j.diaphragm.is_some()).map(|(id, _)| id).take(5).collect();
        s.selection.joints.extend(slab_joints);
    }
    shot(&mut h, "36_joint_diaphragm");

    h.state_mut().state_mut().selection.clear();
    h.get_by_label("Area").click();
    h.run_steps(2);
    h.state_mut().state_mut().area_draft = vec![[0.0, 0.0, 3.5], [1.5, 0.0, 3.5]];
    h.hover_at(egui::pos2(705.0, 465.0));
    shot(&mut h, "37_draw_area_tool");

    // Draw a real area with four clicks on the corners of the first slab panel
    // (the tool takes any number of corners; Enter finishes).
    h.state_mut().state_mut().area_draft.clear();
    let before = h.state().state().model.areas.len();
    for (x, y) in [(0.0, 0.0), (1.5, 0.0), (1.5, 1.25), (0.0, 1.25)] {
        let s = h.state().state();
        let pos = s.camera.project(s.viewport_rect, [x, y, 3.5]);
        h.hover_at(pos);
        h.step();
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            h.step();
        }
    }
    h.key_press(egui::Key::Enter);
    h.step();
    assert_eq!(h.state().state().model.areas.len(), before + 1, "area tool did not create an area");
    h.remove_cursor();
    h.get_by_label("Select").click();
    h.run_steps(2);

    // Divide the new area 2 x 2 from the inspector.
    {
        let s = h.state_mut().state_mut();
        let last = s.model.areas.ids().last().unwrap();
        s.selection.clear();
        s.selection.areas.insert(last);
    }
    h.run_steps(2);
    // The assign forms live under the collapsed "Assign tools" header below the properties.
    h.get_by_label("Assign tools").click();
    h.run_steps(2);
    h.get_by_label("Divide").click();
    h.run_steps(2);
    h.get_by_label("Divide 1 quadrilateral area(s)").click();
    h.run_steps(2);
    assert_eq!(h.state().state().model.areas.len(), before + 4, "divide did not mesh the area");
    assert_eq!(h.state().state().selection.areas.len(), 4);
    shot(&mut h, "38_drawn_and_divided");
    h.state_mut().state_mut().selection.clear();

    h.get_by_label("Define").click();
    h.run_steps(2);
    h.get_by_label("Shell sections…").click();
    shot(&mut h, "39_shell_sections_dialog");

    h.get_by_label("Define").click();
    h.run_steps(2);
    h.get_by_label("Diaphragms…").click();
    shot(&mut h, "40_diaphragms_dialog");
}
