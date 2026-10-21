//! File › Project information… and File › Report…: the project data are
//! entered through the window (OK applies one undo step and keeps the
//! analysis results), the report window shows the chapter tree, the
//! options of the selected chapter and the page preview, and its settings
//! are saved with the model by Apply. The screenshot test needs a GPU
//! adapter, so it is ignored:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test report_ui -- --ignored`

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_core::{ChapterKind, templates};
use std::path::PathBuf;

fn out_dir() -> PathBuf {
    std::env::var("KEYSTONE_UI_SHOTS").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-shots"))
}

fn analysed(h: &mut Harness<'_, KeystoneApp>) {
    let model = templates::with_legacy_test_combinations(templates::portal_frame_2d(2, 6.0, 2, 3.5));
    let s = h.state_mut().state_mut();
    s.replace_model(model, None);
    s.session.analyze().unwrap();
    h.run_steps(3);
}

fn run(h: &mut Harness<'_, KeystoneApp>, cmd: Cmd) {
    let ctx = h.ctx.clone();
    (command(cmd).execute.expect("implemented"))(h.state_mut(), &ctx);
    h.run_steps(4);
}

fn click(h: &mut Harness<'_, KeystoneApp>, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(4);
}

/// Types into the text field labelled `label`.
fn type_into(h: &mut Harness<'_, KeystoneApp>, label: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, label).focus();
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, label).type_text(text);
    h.run_steps(4);
}

fn fill_project(h: &mut Harness<'_, KeystoneApp>) {
    run(h, Cmd::ProjectInfo);
    type_into(h, "Project", "Warehouse extension");
    type_into(h, "Project number", "2026-117");
    type_into(h, "Engineer", "A. Engineer");
}

#[test]
fn project_information_and_report_settings_are_applied_as_undo_steps() {
    let mut h = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false).build_eframe(|_cc| KeystoneApp::new(None));
    h.run_steps(4);
    analysed(&mut h);
    let before = h.state().state().history().current;
    fill_project(&mut h);
    assert!(h.state().state().model.project.is_none(), "nothing applied before OK");
    click(&mut h, "OK");
    {
        let s = h.state().state();
        let p = s.model.project.as_ref().expect("applied");
        assert_eq!((p.name.as_str(), p.number.as_str(), p.engineer.as_str()), ("Warehouse extension", "2026-117", "A. Engineer"));
        assert_eq!(s.history().current, before + 1, "one undo step");
        assert!(s.results.is_some(), "results are kept");
    }
    assert!(h.query_by_label("Cancel").is_none(), "OK closes the window");

    // The report window: switch a chapter off, Apply saves it with the model.
    run(&mut h, Cmd::Report);
    assert!(h.query_by_label("Export PDF…").is_some());
    assert!(h.query_by_label_contains("pages").is_some(), "the preview is built");
    click(&mut h, "Modal results");
    h.get_by_label("Print this chapter").click();
    h.run_steps(4);
    assert!(h.query_by_label("Changes not applied yet").is_some(), "the switched-off chapter is an unapplied edit");
    click(&mut h, "Apply");
    {
        let s = h.state().state();
        let r = s.model.report.as_ref().unwrap_or_else(|| panic!("settings saved; status: {}", s.status));
        assert!(!r.includes(ChapterKind::Modal));
        assert_eq!(s.history().current, before + 2);
        assert!(s.results.is_some());
    }
    click(&mut h, "Cancel");
    h.state_mut().state_mut().undo();
    assert!(h.state().state().model.report.is_none(), "undo removes the settings");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_project_information_and_report_windows() {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut h = Harness::builder().with_size([1440.0, 900.0]).with_accessibility_check(false).wgpu().build_eframe(|_cc| KeystoneApp::new(None));
    h.run_steps(3);
    analysed(&mut h);
    let shot = |h: &mut Harness<'_, KeystoneApp>, name: &str| {
        h.run_steps(4);
        let img = h.render().expect("render failed");
        img.save(out_dir().join(format!("{name}.png"))).expect("save failed");
    };
    h.get_by_label("File").click();
    h.run_steps(2);
    shot(&mut h, "report_00_file_menu");
    h.get_by_label("Project information…").click();
    h.run_steps(4);
    for (label, text) in [("Project", "Warehouse extension"), ("Project number", "2026-117"), ("Client", "Example Holdings"), ("Engineer", "A. Engineer"), ("Checked by", "B. Checker"), ("Revision", "B")] {
        type_into(&mut h, label, text);
    }
    shot(&mut h, "report_01_project_information");
    click(&mut h, "OK");

    run(&mut h, Cmd::Report);
    shot(&mut h, "report_02_window");
    click(&mut h, "Support reactions");
    shot(&mut h, "report_03_reactions_chapter");
    h.get_by_label("Only these:").click();
    h.run_steps(4);
    shot(&mut h, "report_04_case_filter");
}
