//! Off-screen screenshots of Define > Frame sections > Add from library… and
//! its table import, driving the real window: filter, select, add (one undo
//! step), import a table into the user's library folder.
//!
//! Needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test section_library -- --ignored`

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use std::path::PathBuf;

/// An invented table in the user's library folder (no producer data).
const OFFICE: &str = include_str!("fixtures/office-sections.csv");

/// Invented rows in the AISC export layout, for the import window.
const AISC_LIKE: &str = "\
Type,AISC_Manual_Label,T_F,W,A,d,bf,tw,tf,Ix,Iy,J
W,TEST-W10,F,20,5.9,10,6,0.25,0.4,100,10,0.3
W,TEST-W12,F,26,7.7,12,6.5,0.23,0.38,200,17,0.3
C,TEST-C6,F,10,2.9,6,2.2,0.31,0.34,15,0.7,0.08
";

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
fn ui_section_library() {
    std::fs::create_dir_all(out_dir()).unwrap();
    let dir = std::env::temp_dir().join(format!("keystone-ui-section-library-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("office-sections.csv"), OFFICE).unwrap();
    // SAFETY: this test binary has one test; nothing else reads the environment concurrently.
    unsafe { std::env::set_var("KEYSTONE_SECTION_LIBRARY", &dir) };

    let mut h = Harness::builder()
        .with_size([1440.0, 900.0])
        .with_accessibility_check(false)
        .wgpu()
        .build_eframe(|_cc| KeystoneApp::new(None));
    let before = h.state().state().model.sections.len();

    h.get_all_by_label("Define").next().expect("Define menu").click();
    h.run_steps(2);
    h.get_by_label("Frame sections…").click();
    h.run_steps(3);
    h.get_by_label("Add from library…").click();
    shot(&mut h, "section_library_01_all");

    // Only the office table, then everything in it.
    h.get_by_value("All tables").click();
    h.run_steps(3);
    h.get_by_label("Office sections (example) (test)").click();
    h.run_steps(3);
    h.get_by_label("Select shown").click();
    h.run_steps(2);
    h.get_by_label("OF-RHS 100x50x4").click();
    shot(&mut h, "section_library_02_office_selected");

    h.get_by_label("Add 6 sections").click();
    h.run_steps(3);
    let model = &h.state().state().model;
    assert_eq!(model.sections.len(), before + 6);
    for n in ["OF-I 300x150", "OF-RHS 100x50x4", "OF-L 80x80x8", "OF-CHS 168.3x6.3"] {
        assert!(model.sections.find(n).is_some(), "{n} not added");
    }
    shot(&mut h, "section_library_03_added");
    // One undo step removes all six.
    h.state_mut().state_mut().undo();
    h.run_steps(2);
    assert_eq!(h.state().state().model.sections.len(), before);
    h.state_mut().state_mut().redo();
    h.run_steps(2);
    assert_eq!(h.state().state().model.sections.len(), before + 6);

    // Search: words in any order, x ignored.
    h.get_by_value("Office sections (example) (test)").click();
    h.run_steps(2);
    h.get_by_label("All tables").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "Search").focus();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "Search").type_text("rd 20");
    shot(&mut h, "section_library_04_search");
    // In the list and as the previewed section.
    assert_eq!(h.query_all_by_label("RD 20").count(), 2);
    assert!(h.query_by_label("1 section shown, 0 selected").is_some());

    // Import: an AISC-style export is converted and saved in the library folder.
    h.state_mut().import_section_table("aisc-like.csv", AISC_LIKE);
    h.run_steps(3);
    shot(&mut h, "section_library_05_import");
    h.get_by_label("Save to library").click();
    h.run_steps(3);
    let saved = dir.join("aisc-like.csv");
    let text = std::fs::read_to_string(&saved).expect("imported table saved");
    assert!(text.starts_with("# keystone-section-table: 1"));
    assert!(text.contains("TEST-W12") && text.contains("# length_unit: in"));
    assert!(h.state().state().status.contains("Saved 3 sections"), "{}", h.state().state().status);
    std::fs::remove_dir_all(&dir).unwrap();
}
