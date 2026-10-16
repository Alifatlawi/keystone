//! Section lists, auto-select assignment and steel optimisation on the 3D
//! building template. Needs a GPU adapter, so it is ignored:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test optimise -- --ignored`

use eframe::egui::{self, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_core::*;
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

/// The 3D building template (New model dialog defaults) plus two families of
/// rolled I-sections, as if imported from a section table.
fn building() -> Model {
    let mut m = keystone_core::templates::with_legacy_test_combinations(templates::space_frame(3, 6.0, 2, 5.0, 4, 3.5));
    let steel = m.materials.find("STEEL").unwrap();
    let mut add = |prefix: &str, base: [f64; 4]| {
        for k in 0..6 {
            let s = 0.7 + 0.15 * k as f64;
            let [d, b, tf, tw] = base.map(|v| v * s);
            let shape = SectionShape::ISection { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, root_radius: 0.0 };
            m.sections.insert(FrameSection::new(format!("{prefix}{:.0}", d * 1000.0), steel, shape));
        }
    };
    add("HE", [0.30, 0.30, 0.019, 0.011]);
    add("IPE", [0.40, 0.18, 0.0135, 0.0086]);
    m
}

fn rename_list(h: &mut Harness<'_, KeystoneApp>, name: &str) {
    h.get_by_role_and_label(Role::TextInput, "List name").click();
    h.run_steps(2);
    for _ in 0..8 {
        h.key_press(egui::Key::Backspace);
    }
    h.event(egui::Event::Text(name.into()));
    h.run_steps(1);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_section_lists_and_optimisation() {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut h = Harness::builder()
        .with_size([1440.0, 900.0])
        .with_accessibility_check(false)
        .wgpu()
        .build_eframe(|_cc| KeystoneApp::new(None));
    h.state_mut().state_mut().replace_model(building(), None);
    h.run_steps(3);

    // Define > Section lists…: two lists built from the imported shapes.
    h.get_by_label("Define").click();
    h.run_steps(2);
    h.get_by_label("Section lists…").click();
    h.run_steps(3);
    h.get_by_label("New list").click();
    h.run_steps(2);
    rename_list(&mut h, "BEAMS");
    for name in ["IPE280", "IPE340", "IPE400", "IPE460", "IPE520", "IPE580"] {
        h.get_by_label(name).click();
        h.run_steps(3);
    }
    h.get_by_label("New list").click();
    h.run_steps(2);
    rename_list(&mut h, "COLUMNS");
    for name in ["HE210", "HE255", "HE300", "HE345", "HE390", "HE435"] {
        h.get_by_label(name).click();
        h.run_steps(3);
    }
    {
        let m = &h.state().state().model;
        let beams = m.section_lists.find("BEAMS").expect("BEAMS list");
        let cols = m.section_lists.find("COLUMNS").expect("COLUMNS list");
        assert_eq!(m.section_lists[beams].sections.len(), 6);
        assert_eq!(m.section_lists[cols].sections.len(), 6);
        // Stored lightest first.
        let w: Vec<f64> = m.section_lists[cols]
            .sections
            .iter()
            .map(|&s| keystone_design::section_weight_per_length(m, s).unwrap())
            .collect();
        assert!(w.windows(2).all(|p| p[0] <= p[1]), "{w:?}");
    }
    shot(&mut h, "opt_01_section_lists");
    h.get_by_label("Close").click();
    h.run_steps(2);

    // Assign > Auto-select list… for the beams.
    let (beam_frames, col_frames, beam_list, col_list) = {
        let m = &h.state().state().model;
        let beam = m.sections.find("BEAM").unwrap();
        let col = m.sections.find("COL").unwrap();
        let of = |s| m.frames.iter().filter(|(_, f)| f.section == s).map(|(id, _)| id).collect::<std::collections::BTreeSet<_>>();
        (of(beam), of(col), m.section_lists.find("BEAMS").unwrap(), m.section_lists.find("COLUMNS").unwrap())
    };
    h.state_mut().state_mut().selection.frames = beam_frames.clone();
    h.run_steps(2);
    h.get_by_label("Assign").click();
    h.run_steps(2);
    h.get_by_label("Auto-select list…").click();
    h.run_steps(3);
    shot(&mut h, "opt_02_assign_window");
    h.get_by_label(&format!("Assign to {} frame(s)", beam_frames.len())).click();
    h.run_steps(2);
    {
        let m = &h.state().state().model;
        assert!(beam_frames.iter().all(|&f| m.frames[f].auto_select == Some(beam_list)));
        assert!(col_frames.iter().all(|&f| m.frames[f].auto_select.is_none()));
    }

    // The columns get theirs through the inspector's Auto-select field.
    h.state_mut().state_mut().selection.frames = col_frames.clone();
    h.run_steps(3);
    // Several inspector fields can show "None"; open each until the one listing
    // the section lists (the Auto-select field) is found.
    let combos = h.get_all_by_value("None").count();
    let mut found = false;
    for i in 0..combos {
        h.get_all_by_value("None").nth(i).expect("inspector combo").click();
        h.run_steps(2);
        if h.query_all_by_label("COLUMNS").next().is_some() {
            found = true;
            break;
        }
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
    }
    assert!(found, "inspector auto-select combo");
    h.get_all_by_label("COLUMNS").last().expect("COLUMNS entry").click();
    h.run_steps(2);
    assert!(col_frames.iter().all(|&f| h.state().state().model.frames[f].auto_select == Some(col_list)));
    shot(&mut h, "opt_03_inspector_auto_select");
    h.get_by_label("Close").click();
    h.run_steps(2);
    h.state_mut().state_mut().selection.clear();
    h.run_steps(2);

    // Design > Optimise steel sections…
    let before = h.state().state().model.clone();
    let steps_before = h.state().state().history().descriptions.len();
    // (Design > Steel frame design > Optimise steel sections…)
    {
        let ctx = h.ctx.clone();
        let c = command(Cmd::OptimiseSteel);
        assert!(c.is_enabled(h.state().state()), "optimise is disabled");
        (c.execute.expect("implemented"))(h.state_mut(), &ctx);
    }
    h.run_steps(3);
    shot(&mut h, "opt_04_optimise_window");
    h.get_by_label("Optimise").click();
    h.run_steps(2);
    assert!(h.state().optimisation_running());
    let start = std::time::Instant::now();
    while h.state().optimisation_running() {
        assert!(start.elapsed().as_secs() < 300, "optimisation did not finish");
        std::thread::sleep(std::time::Duration::from_millis(50));
        h.run_steps(1);
    }
    h.run_steps(3);
    // The optimiser re-runs the steel design on the final sections; wait for it so
    // the screenshots don't depend on how fast that run is.
    let start = std::time::Instant::now();
    while h.state().state().design.busy_with().is_some() {
        assert!(start.elapsed().as_secs() < 300, "design after optimisation did not finish");
        std::thread::sleep(std::time::Duration::from_millis(20));
        h.run_steps(1);
    }
    h.run_steps(5);
    let s = h.state().state();
    let history = s.history();
    assert_eq!(history.descriptions.len(), steps_before + 1, "one undoable step");
    let last = *history.descriptions.last().unwrap();
    assert!(last.starts_with("Optimised steel sections"), "{last}");
    eprintln!("{last}\n{}", s.status);
    let after = s.model.clone();
    let changed = after.frames.iter().filter(|(id, f)| before.frames[*id].section != f.section).count();
    assert!(changed > 0);
    for (id, f) in after.frames.iter() {
        let sec = &after.sections[f.section].name;
        if beam_frames.contains(&id) {
            assert!(sec.starts_with("IPE"), "beam {} got {sec}", f.name);
        } else if col_frames.contains(&id) {
            assert!(sec.starts_with("HE"), "column {} got {sec}", f.name);
        } else {
            assert_eq!(f.section, before.frames[id].section);
        }
    }
    let wb = keystone_design::total_steel_weight(&before);
    let wa = keystone_design::total_steel_weight(&after);
    eprintln!("steel weight {:.1} kN -> {:.1} kN, {changed} members changed", wb / 1e3, wa / 1e3);
    h.get_by_label_contains("Steel weight before: ");
    h.get_by_label_contains("Steel weight after: ");
    shot(&mut h, "opt_05_optimisation_summary");
    h.get_by_label(&format!("Changed members ({changed})")).click();
    h.run_steps(20);
    shot(&mut h, "opt_06_changed_members");

    // One undo returns every section.
    h.state_mut().state_mut().undo();
    h.run_steps(2);
    assert_eq!(h.state().state().model, before);
}
