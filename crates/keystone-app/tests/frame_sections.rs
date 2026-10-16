//! Define › Frame sections: the type-ahead Name field (a table entry, a
//! parametric name, a producer name with no table installed), the "Get
//! section tables" panel, the section drawing with its properties, and the
//! "used by" line. Runs without a GPU; the screenshots are a separate,
//! ignored test:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test frame_sections -- --ignored`

use eframe::egui::accesskit::Role;
use eframe::egui::Key;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_core::SectionShape;
use keystone_io::tables::results::fmt_num;
use std::path::PathBuf;

/// An invented table (no producer data).
const OFFICE: &str = include_str!("fixtures/office-sections.csv");

fn out_dir() -> PathBuf {
    std::env::var("KEYSTONE_UI_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-shots"))
}

/// The tests of this binary change the process environment: one at a time.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// An empty section library folder for this test binary.
fn library_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("keystone-ui-frame-sections-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // SAFETY: the tests here run one at a time (SERIAL), before their harness starts.
    unsafe { std::env::set_var("KEYSTONE_SECTION_LIBRARY", &dir) };
    dir
}

fn open_frame_sections(h: &mut Harness<'_, KeystoneApp>) {
    h.get_all_by_label("Define").next().expect("Define menu").click();
    h.run_steps(2);
    h.get_by_label("Frame sections…").click();
    h.run_steps(3);
}

/// Replaces the text of the Name field and lets the list appear.
fn type_name(h: &mut Harness<'_, KeystoneApp>, text: &str) {
    h.get_by_role_and_label(Role::TextInput, "Name").focus();
    h.run_steps(2);
    // Clear it: to the end of the text, then back.
    h.key_press(Key::End);
    for _ in 0..40 {
        h.key_press(Key::Backspace);
    }
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, "Name").type_text(text);
    h.run_steps(3);
}

fn section<'a>(h: &'a Harness<'_, KeystoneApp>, name: &str) -> &'a keystone_core::FrameSection {
    let m = &h.state().state().model;
    let id = m.sections.find(name).unwrap_or_else(|| panic!("section {name} not in the model"));
    &m.sections[id]
}

#[test]
fn type_ahead_get_tables_drawing_and_usage() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = library_dir();
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
    let mut h = b.build_eframe(|_cc| KeystoneApp::new(None));
    h.run_steps(3);
    open_frame_sections(&mut h);

    // The first section of the template is selected: its drawing, its
    // properties and where it is used (the "used by" line as computed by the model).
    let (first, usage) = {
        let m = &h.state().state().model;
        let id = m.sections.first_id().unwrap();
        (m.sections[id].name.clone(), m.section_usage(id))
    };
    assert!(usage.members > 0, "the template uses its first section");
    let mass = if usage.mass >= 1000.0 { format!("{} t", fmt_num(usage.mass / 1000.0)) } else { format!("{} kg", fmt_num(usage.mass)) };
    let line = format!(
        "Used by {} member{} · total length {} m · total mass {mass}",
        usage.members,
        if usage.members == 1 { "" } else { "s" },
        fmt_num(usage.length)
    );
    assert!(h.query_by_label(&line).is_some(), "'{line}' not shown for {first}");
    assert!(h.query_by_label("Section properties").is_some());
    // Property names in the project's naming (no standards: SAP2000 names, EN names on hover).
    assert!(h.query_by_label("I33").is_some() && h.query_by_label("Z33").is_some());

    // A new section, named by a parametric family: the list offers the
    // shape; choosing it fills the shape, Apply commits it.
    h.get_by_label("Add section").click();
    h.run_steps(3);
    type_name(&mut h, "rhs 200x100x8");
    assert!(h.query_by_label("RHS 200x100x8").is_some(), "parametric suggestion listed");
    h.get_by_label("RHS 200x100x8").click();
    h.run_steps(3);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    let s = section(&h, "RHS 200x100x8");
    let SectionShape::Tube { depth, width, flange_thickness, corner_radius, .. } = s.shape else {
        panic!("{:?}", s.shape)
    };
    assert!((depth - 0.2).abs() < 1e-12 && (width - 0.1).abs() < 1e-12 && (flange_thickness - 0.008).abs() < 1e-12);
    assert!((corner_radius - 0.02).abs() < 1e-12, "EN 10219: 2.5·t for t = 8 mm");
    assert!(h.query_by_label("Not used by any member").is_some());

    // Enter takes the first suggestion: a concrete beam.
    h.get_by_label("Add section").click();
    h.run_steps(3);
    type_name(&mut h, "Rect 300x600");
    h.key_press(Key::Enter);
    h.run_steps(3);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    assert_eq!(section(&h, "Rect 300x600").shape, SectionShape::Rectangle { depth: 0.6, width: 0.3 });

    // A producer name with no table installed: what is missing, and the way
    // to the tables.
    h.get_by_label("Add section").click();
    h.run_steps(3);
    type_name(&mut h, "IPE 240");
    assert!(h.query_by_label("No producer table is installed yet.").is_some());
    h.get_by_label("Get section tables…").click();
    h.run_steps(4);
    assert!(h.query_by_label("Get section tables").is_some(), "the panel opens in the library window");
    assert!(h.query_by_label("Import AISC Shapes Database…").is_some());
    assert!(h.query_by_label("Save a blank template…").is_some());
    assert!(h.query_by_label(&format!("Library folder: {}", dir.display())).is_some());

    // Import a table (as "Import table…" does after the file dialog) and save it.
    h.state_mut().import_section_table("office-sections.csv", OFFICE);
    h.run_steps(3);
    h.get_by_label("Save to library").click();
    h.run_steps(4);
    assert!(dir.join("office-sections.csv").exists());

    // Now the table's sections come up in the Name field, with their root radius.
    h.get_by_label("Add section").click();
    h.run_steps(3);
    type_name(&mut h, "of-i 300");
    assert!(h.query_by_label("OF-I 300x150").is_some());
    h.get_by_label("OF-I 300x150").click();
    h.run_steps(3);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    let s = section(&h, "OF-I 300x150");
    assert_eq!(
        s.shape,
        SectionShape::ISection {
            depth: 300.0 * 1e-3,
            flange_width: 150.0 * 1e-3,
            flange_thickness: 10.7 * 1e-3,
            web_thickness: 7.1 * 1e-3,
            root_radius: 15.0 * 1e-3,
        }
    );
    // With the fillets the computed area is the tabulated 5381.2 mm² (53.81 cm²).
    assert!((s.properties().area - 5381.2e-6).abs() < 1e-8, "{}", s.properties().area);
    assert!(h.query_by_label("53.81 cm²").is_some(), "area shown in cm² with the section property decimals");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_frame_sections() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    std::fs::create_dir_all(out_dir()).unwrap();
    let shot = |h: &mut Harness<'_, KeystoneApp>, name: &str| {
        h.run_steps(4);
        let img = h.render().expect("render failed");
        img.save(out_dir().join(format!("{name}.png"))).expect("save failed");
    };
    let harness = || {
        Harness::builder().with_size([1440.0, 900.0]).with_accessibility_check(false).wgpu().build_eframe(|_cc| KeystoneApp::new(None))
    };
    // No table of the user's: the drawing, a producer name, the panel.
    let dir = library_dir();
    let mut h = harness();
    open_frame_sections(&mut h);
    shot(&mut h, "frame_sections_01_drawing");
    h.get_by_label("Add section").click();
    h.run_steps(3);
    type_name(&mut h, "IPE 240");
    shot(&mut h, "frame_sections_02_no_table");
    h.get_by_label("Get section tables…").click();
    shot(&mut h, "frame_sections_03_get_tables");
    drop(h);
    // A table in the library folder: type-ahead, a rolled section with fillets, a parametric tube.
    std::fs::write(dir.join("office-sections.csv"), OFFICE).unwrap();
    let mut h = harness();
    open_frame_sections(&mut h);
    h.get_by_label("Add section").click();
    h.run_steps(3);
    type_name(&mut h, "OF-I");
    shot(&mut h, "frame_sections_04_type_ahead");
    h.get_by_label("OF-I 300x150").click();
    shot(&mut h, "frame_sections_05_rolled_with_fillets");
    type_name(&mut h, "RHS 200x100x8");
    h.key_press(Key::Enter);
    shot(&mut h, "frame_sections_06_parametric_rhs");
    type_name(&mut h, "L 120x80x10");
    h.key_press(Key::Enter);
    shot(&mut h, "frame_sections_07_parametric_angle");
    std::fs::remove_dir_all(&dir).unwrap();
}
