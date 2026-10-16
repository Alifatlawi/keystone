//! Define › Materials and its library window, driven through the real UI:
//! filter by region, type and search, add grades (one undo step), see the
//! source and the values changed from the library, restore them, add a
//! custom material; File › New model starts with library grades.
//!
//! The flow runs without a GPU; `ui_material_library` renders the same
//! steps and is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test materials -- --ignored`

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_core::{MaterialKind, UnitSystem};
use std::path::PathBuf;

fn out_dir() -> PathBuf {
    std::env::var("KEYSTONE_UI_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-shots"))
}

fn harness(gpu: bool) -> Harness<'static, KeystoneApp> {
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
    let mut h = if gpu { b.wgpu().build_eframe(|_cc| KeystoneApp::new(None)) } else { b.build_eframe(|_cc| KeystoneApp::new(None)) };
    h.run_steps(4);
    h
}

fn run(h: &mut Harness<'_, KeystoneApp>, cmd: Cmd) {
    let ctx = h.ctx.clone();
    (command(cmd).execute.expect("implemented"))(h.state_mut(), &ctx);
    h.run_steps(3);
}

fn search(h: &mut Harness<'_, KeystoneApp>, text: &str) {
    let field = h.get_by_role_and_label(Role::TextInput, "Search");
    field.focus();
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, "Search").type_text(text);
    h.run_steps(3);
}

fn clear_search(h: &mut Harness<'_, KeystoneApp>, n: usize) {
    h.get_by_role_and_label(Role::TextInput, "Search").focus();
    h.run_steps(1);
    for _ in 0..n {
        h.key_press(eframe::egui::Key::Backspace);
    }
    h.run_steps(3);
}

/// The whole flow; with `shots`, a screenshot after each step.
fn flow(h: &mut Harness<'_, KeystoneApp>, shots: bool) {
    let shot = |h: &mut Harness<'_, KeystoneApp>, name: &str| {
        if shots {
            h.run_steps(4);
            let img = h.render().expect("render failed");
            img.save(out_dir().join(format!("{name}.png"))).expect("save failed");
        }
    };
    let before = h.state().state().model.materials.len();
    run(h, Cmd::Materials);
    assert!(h.query_by_label("User-defined material (not from the library).").is_some(), "the template's STEEL is a user material");
    shot(h, "materials_01_window");

    // The library opens on the model's region (kN, m: Eurocode) and type Concrete.
    h.get_by_label("Add from library…").click();
    h.run_steps(3);
    assert!(h.query_by_label("14 grades shown, 0 selected").is_some(), "C12/15 … C90/105");
    assert!(h.query_by_label("C30/37").is_some());
    shot(h, "materials_02_library_concrete");

    search(h, "C30");
    assert!(h.query_by_label("1 grade shown, 0 selected").is_some());
    h.get_by_label("Select shown").click();
    h.run_steps(2);
    h.get_by_label("Add 1 material").click();
    h.run_steps(3);
    {
        let m = &h.state().state().model;
        assert_eq!(m.materials.len(), before + 1);
        let c30 = &m.materials[m.materials.find("C30/37").expect("C30/37 added")];
        assert_eq!((c30.kind, c30.fc, c30.e), (MaterialKind::Concrete, 30.0e6, 33.0e9));
        assert_eq!(c30.grade.as_ref().unwrap().library_id, "en1992-c30-37");
    }
    // One undo step.
    h.state_mut().state_mut().undo();
    h.run_steps(2);
    assert!(h.state().state().model.materials.find("C30/37").is_none());
    h.state_mut().state_mut().redo();
    h.run_steps(2);
    assert!(h.state().state().model.materials.find("C30/37").is_some());
    clear_search(h, 3);
    // (The Materials window now edits C30/37; show STEEL so the type filter is the only "Concrete" value.)
    h.get_by_label("STEEL  ·  Steel").click();
    h.run_steps(2);

    // Structural steel: S355 and its hollow-section grades, with the product standard's ranges.
    h.get(By::new().role(Role::ComboBox).value("Concrete")).click();
    h.run_steps(2);
    h.get_by_label("Structural steel").click();
    h.run_steps(3);
    search(h, "S355");
    assert!(h.query_by_label("3 grades shown, 0 selected").is_some());
    h.get_by_label("Select shown").click();
    h.run_steps(2);
    h.get_by_label("product standard (EN 10025-2)").click();
    h.run_steps(2);
    shot(h, "materials_03_library_steel");
    h.get_by_label("Add 3 materials").click();
    h.run_steps(3);
    {
        let m = &h.state().state().model;
        let s355 = &m.materials[m.materials.find("S355").expect("S355 added")];
        let g = s355.grade.as_ref().unwrap();
        assert!(g.thickness_source.starts_with("EN 10025-2"), "{}", g.thickness_source);
        assert_eq!(s355.strengths_for_thickness(0.020), Some((345.0e6, 470.0e6)));
        assert!(m.materials.find("S355H (EN 10210)").is_some() && m.materials.find("S355H (EN 10219)").is_some());
    }
    // Adding the same grades again adds nothing.
    h.get_by_label("Select shown").click();
    h.run_steps(2);
    h.get_by_label("Add 3 materials").click();
    h.run_steps(3);
    assert!(h.state().state().status.starts_with("Nothing added"), "{}", h.state().state().status);

    // A library material whose E was changed shows the change and restores it.
    {
        let s = h.state_mut().state_mut();
        s.edit("Change E", |m| {
            let id = m.materials.find("C30/37").unwrap();
            m.materials[id].e = 30.0e9;
        });
    }
    h.run_steps(2);
    h.get_all_by_label("C30/37  ·  Concrete").next().expect("listed").click();
    h.run_steps(3);
    assert!(h.query_by_label("C30/37  ·  EN 1992-1-1:2004").is_some(), "grade and standard shown");
    assert!(
        h.query_by_label("Changed from the library: E = 30000 MPa (library 33000 MPa)").is_some(),
        "the change is listed"
    );
    shot(h, "materials_04_changed_from_library");
    h.get_by_label("Restore library values").click();
    h.run_steps(2);
    assert!(h.query_by_label("Changes not applied yet").is_some());
    // Switching material with unapplied edits asks first; Keep editing stays.
    h.get_by_label("STEEL  ·  Steel").click();
    h.run_steps(3);
    assert!(h.query_by_label("'C30/37' has changes that are not applied.").is_some(), "asks before dropping edits");
    shot(h, "materials_05_unapplied_changes");
    h.get_by_label("Keep editing").click();
    h.run_steps(2);
    assert!(h.query_by_label("'C30/37' has changes that are not applied.").is_none());
    assert_eq!(h.state().state().model.materials[h.state().state().model.materials.find("C30/37").unwrap()].e, 30.0e9);
    // Asked again, Apply changes commits the edit, then switches.
    h.get_by_label("STEEL  ·  Steel").click();
    h.run_steps(3);
    h.get_by_label("Apply changes").click();
    h.run_steps(3);
    {
        let m = &h.state().state().model;
        assert_eq!(m.materials[m.materials.find("C30/37").unwrap()].e, 33.0e9);
    }

    // A custom rebar.
    assert!(h.query_by_label("Changes not applied yet").is_none(), "now editing STEEL");
    h.get_by_label("Add custom").click();
    h.run_steps(2);
    h.get_by_label("Rebar").click();
    h.run_steps(3);
    {
        let m = &h.state().state().model;
        let r = &m.materials[m.materials.find("REBAR").expect("custom rebar")];
        assert_eq!((r.kind, r.fy), (MaterialKind::Rebar, 500.0e6), "SI units: B500B values");
        assert!(r.grade.is_none(), "custom materials carry no grade data");
    }

    // Typing a grade name offers the library values.
    h.get_by_role_and_label(Role::TextInput, "Name").focus();
    h.run_steps(1);
    for _ in 0..5 {
        h.key_press(eframe::egui::Key::Backspace);
    }
    h.get_by_role_and_label(Role::TextInput, "Name").type_text("c25/30");
    h.run_steps(3);
    h.get_by_label("Use library grade C25/30 (EN 1992-1-1:2004)").click();
    h.run_steps(2);
    h.get_by_label("Apply").click();
    h.run_steps(3);
    let m = &h.state().state().model;
    let c = &m.materials[m.materials.find("c25/30").expect("renamed, name kept as typed")];
    assert_eq!((c.kind, c.fc, c.e), (MaterialKind::Concrete, 25.0e6, 31.0e9));
    assert_eq!(c.grade.as_ref().unwrap().library_id, "en1992-c25-30");
}

#[test]
fn material_library_flow() {
    let mut h = harness(false);
    flow(&mut h, false);
}

#[test]
fn new_models_start_with_library_grades() {
    let mut h = harness(false);
    run(&mut h, Cmd::New);
    h.get_by_label("2D frame").click();
    h.run_steps(2);
    assert!(h.query_by_value("Eurocode: C30/37, S355, B500B").is_some(), "SI units: Eurocode grades");
    h.get_by_label("Create").click();
    h.run_steps(4);
    let m = &h.state().state().model;
    let names: Vec<&str> = m.materials.iter().map(|(_, x)| x.name.as_str()).collect();
    assert_eq!(names, ["S355", "C30/37", "B500B"]);
    let steel = m.materials.find("S355").unwrap();
    assert!(m.sections.iter().all(|(_, s)| s.material == steel), "the template's sections use S355");

    // US customary units choose US grades unless a set was picked.
    run(&mut h, Cmd::New);
    let units = UnitSystem::KN_M_C.to_string();
    h.get_all_by_value(units.as_str()).last().expect("units combo").click();
    h.run_steps(2);
    h.get_by_label(UnitSystem::KIP_IN_F.to_string().as_str()).click();
    h.run_steps(3);
    assert!(h.query_by_value("US (ACI/AISC): 4000 psi, A992, A615 Gr 60").is_some());
    h.get_by_label("Grid only").click();
    h.run_steps(2);
    h.get_by_label("Create").click();
    h.run_steps(4);
    let m = &h.state().state().model;
    for n in ["A992", "f'c 4000 psi", "A615 Gr 60"] {
        assert!(m.materials.find(n).is_some(), "{n}");
    }
}

#[test]
fn concrete_preferences_take_fy_from_a_rebar_grade() {
    let mut h = harness(false);
    {
        let s = h.state_mut().state_mut();
        let lib = keystone_library::materials::MaterialLibrary::built_in();
        let b500b = lib.get("en1992-b500b").unwrap().to_material(false);
        s.edit("Add rebar", |m| {
            m.materials.insert(b500b);
        });
        keystone_app::design::windows::open_preferences(s, keystone_app::design::DesignKind::Concrete);
    }
    h.run_steps(3);
    // The longitudinal bars reference the grade (T-I): its fy is used, the number stays as a fallback.
    h.get_all(By::new().role(Role::ComboBox).value("Value")).next().expect("bar grade").click();
    h.run_steps(2);
    h.get_by_label("B500B").click();
    h.run_steps(3);
    assert!(h.query(By::new().role(Role::ComboBox).value("B500B")).is_some(), "shows the grade now used");
    let s = h.state().state();
    let p = &s.design.settings.concrete.defaults;
    assert!(p.rebar_material.is_some());
    assert_eq!(p.resolved(&s.model).fy, 500.0e6);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_material_library() {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut h = harness(true);
    flow(&mut h, true);
}
