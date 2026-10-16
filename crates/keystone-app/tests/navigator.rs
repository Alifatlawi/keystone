//! The navigator panel: data tree, context menu, selection kept in step with
//! the model windows, display options, windows and results. Drives the real
//! application off-screen and saves a screenshot of each step.
//!
//! Needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test navigator -- --ignored`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use keystone_app::KeystoneApp;
use keystone_app::panels::navigator::{Class, Item, Node, Tab};
use keystone_app::state::{ColorMode, DisplayMode, ResultView};
use keystone_core::*;
use std::path::PathBuf;
use std::time::{Duration, Instant};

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

fn harness() -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    Harness::builder().with_size([1440.0, 900.0]).with_accessibility_check(false).wgpu().build_eframe(|_cc| KeystoneApp::new(None))
}

fn load(h: &mut Harness<'_, KeystoneApp>, m: Model) {
    h.state_mut().state_mut().replace_model(m, None);
    h.run_steps(3);
}

fn click_at(h: &mut Harness<'_, KeystoneApp>, pos: egui::Pos2) {
    h.hover_at(pos);
    h.step();
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.step();
    }
}

/// Accessible name of a class row ("Frames (24)").
fn class_row(h: &Harness<'_, KeystoneApp>, label: &str, n: usize) -> String {
    let _ = h;
    format!("{label} ({n})")
}

fn is_selected(h: &Harness<'_, KeystoneApp>, label: &str) -> bool {
    // egui reports a selected tree row as "toggled on".
    // (The properties panel may show the same name; take the tree row.)
    h.get_all_by_label(label)
        .find(|n| n.accesskit_node().role() == egui::accesskit::Role::TreeItem)
        .expect("tree row")
        .accesskit_node()
        .toggled()
        == Some(egui::accesskit::Toggled::True)
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_navigator_tree_and_selection_sync() {
    let mut h = harness();
    load(&mut h, keystone_core::templates::with_legacy_test_combinations(templates::slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2)));
    assert_eq!(h.state().navigator().tab, Tab::Data);
    shot(&mut h, "nav_01_data_tree");

    // Open the frames, the beams and the areas.
    let (n_frames, n_areas, beam, n_beams, slab, n_slab) = {
        let m = &h.state().state().model;
        let beam = m.sections.find("BEAM").unwrap();
        let slab = m.shell_sections.find("SLAB").unwrap();
        let nb = m.frames.values().filter(|f| f.section == beam).count();
        let ns = m.areas.values().filter(|a| a.section == slab).count();
        (m.frames.len(), m.areas.len(), beam, nb, slab, ns)
    };
    // (Rows below the visible part of the tree are not laid out, so open from the bottom up.)
    h.get_by_label(&class_row(&h, "Materials", 2)).click();
    h.run_steps(2);
    h.get_by_label(&class_row(&h, "Areas", n_areas)).click();
    h.run_steps(2);
    h.get_by_label(&class_row(&h, "Frames", n_frames)).click();
    h.run_steps(2);
    h.get_by_label(&format!("Frames with BEAM ({n_beams})")).click();
    h.run_steps(2);
    shot(&mut h, "nav_02_data_expanded");

    // Tree -> model: a click on a frame row selects that frame.
    let first_beam = {
        let m = &h.state().state().model;
        m.frames.iter().find(|(_, f)| f.section == beam).map(|(id, _)| id).unwrap()
    };
    let name = h.state().state().model.frames[first_beam].name.clone();
    h.get_by_label(&format!("Frame {name}")).click();
    h.run_steps(2);
    {
        let s = h.state().state();
        assert_eq!(s.selection.frames.iter().copied().collect::<Vec<_>>(), vec![first_beam]);
        assert!(s.selection.joints.is_empty() && s.selection.areas.is_empty());
    }
    assert!(is_selected(&h, &format!("Frame {name}")));
    // Ctrl/Cmd+click adds the next beam.
    let second = {
        let m = &h.state().state().model;
        m.frames.iter().filter(|(_, f)| f.section == beam).nth(1).map(|(id, _)| id).unwrap()
    };
    let second_name = h.state().state().model.frames[second].name.clone();
    h.get_by_label(&format!("Frame {second_name}")).click_modifiers(egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().state().selection.frames.len(), 2);
    shot(&mut h, "nav_03_tree_selects_frames");

    // Model -> tree: picking a column in the 3D window highlights its row
    // (opening the collapsed COL group) and scrolls to it.
    let column = {
        let m = &h.state().state().model;
        let col = m.sections.find("COL").unwrap();
        m.frames
            .iter()
            .filter(|(_, f)| f.section == col)
            .map(|(id, _)| id)
            .find(|&f| {
                let (a, b) = m.frame_endpoints(f);
                a[0] == 12.0 && a[1] == 0.0 && b[0] == 12.0 && a[2].min(b[2]) == 3.5
            })
            .unwrap()
    };
    let col_name = h.state().state().model.frames[column].name.clone();
    let pos = {
        let s = h.state().state();
        let (a, b) = s.model.frame_endpoints(column);
        s.camera.project(s.viewport_rect, [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0])
    };
    click_at(&mut h, pos);
    h.run_steps(3);
    assert_eq!(h.state().state().selection.frames.iter().copied().collect::<Vec<_>>(), vec![column], "the window pick did not select the column");
    assert_eq!(h.state().navigator().revealed(), Some(Item::Frame(column)));
    assert!(is_selected(&h, &format!("Frame {col_name}")), "the column's tree row is not highlighted");
    // The beam rows are no longer highlighted.
    assert!(!is_selected(&h, &format!("Frame {name}")));
    h.remove_cursor();
    shot(&mut h, "nav_04_window_pick_reveals_row");

    // Context menu of the slab group: show only the slabs. (Fold the frames
    // away first so the area rows are in view.)
    h.state_mut().navigator_mut().set_expanded(Node::Class(Class::Frames), false);
    h.run_steps(3);
    h.get_by_label(&format!("Areas with SLAB ({n_slab})")).click_secondary();
    h.run_steps(2);
    shot(&mut h, "nav_05_context_menu");
    h.get_by_label("Show only these").click();
    h.run_steps(3);
    {
        let s = h.state().state();
        // The navigator hides through the active window's partial view.
        assert!(s.model.frames.ids().all(|f| !s.visibility.frame_visible(f)), "every frame should be hidden");
        assert!(s.model.areas.iter().all(|(a, x)| s.visibility.area_visible(a) == (x.section == slab)));
    }
    shot(&mut h, "nav_06_show_only_slabs");

    // "Select all of this kind" from a property: the materials' objects.
    h.get_by_label("Material STEEL").click_secondary();
    h.run_steps(2);
    h.get_by_label("Select all of this kind").click();
    h.run_steps(2);
    assert_eq!(h.state().state().selection.frames.len(), n_frames);

    // Display tab: colour by material, show everything again.
    h.get_by_label("Display tab").click();
    h.run_steps(2);
    h.get_by_label("By material").click();
    h.run_steps(2);
    assert_eq!(h.state().state().display.color_mode, ColorMode::Material);
    shot(&mut h, "nav_07_display_tab");
    h.get_by_label("Show all objects").click();
    h.run_steps(2);
    assert!(h.state().state().visibility.is_empty());
    h.state_mut().state_mut().selection.clear();
    h.get_by_label("By object type").click();
    shot(&mut h, "nav_08_colour_by_type");
    // The wireframe follows the colour mode and hidden objects too.
    h.get_by_label("Data tab").click();
    h.run_steps(2);
    h.get_by_label(&format!("Areas with SLAB ({n_slab})")).click_secondary();
    h.run_steps(2);
    h.get_by_label("Hide these").click();
    h.run_steps(2);
    assert_eq!(h.state().state().visibility.hidden_counts().2, n_slab);
    h.state_mut().state_mut().display_mode = DisplayMode::Wireframe;
    h.get_by_label("Display tab").click();
    shot(&mut h, "nav_08b_wireframe_by_type_slabs_hidden");
    h.state_mut().state_mut().display_mode = DisplayMode::Extruded;
    h.get_by_label("Show all objects").click();
    h.get_by_label("By section").click();

    // Views tab: the second window becomes active.
    h.get_by_label("Views tab").click();
    h.run_steps(2);
    shot(&mut h, "nav_09_views_tab");
    let title = h.state().windows().title(h.state().state(), 1);
    h.get_by_label(&format!("2  {title}")).click();
    h.run_steps(2);
    assert_eq!(h.state().windows().active, 1);
    // Saved views: save the plan, change the view, restore it from the list.
    h.get_by_label("Save current view…").click();
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(2);
    assert_eq!(h.state().state().saved_views.len(), 1);
    let saved = h.state().state().view;
    h.state_mut().state_mut().view = keystone_app::state::ViewPlane::ThreeD;
    h.run_steps(2);
    h.get_by_label("Restore view View 1").click();
    h.run_steps(2);
    assert_eq!(h.state().state().view, saved);
    shot(&mut h, "nav_09b_saved_views");

    // Results tab after an analysis.
    h.get_by_label("Results tab").click();
    h.run_steps(2);
    shot(&mut h, "nav_10_results_before_run");
    h.get_by_label("Run").click();
    for _ in 0..500 {
        h.step();
        if h.state().state().results.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(h.state().state().results.is_some(), "analysis failed: {:?}", h.state().state().messages);
    h.state_mut().state_mut().show_messages = false;
    h.run_steps(2);
    // The results tree: member forces by name (SAP names without project standards).
    h.get_all_by_label("M3").next().unwrap().click();
    h.run_steps(2);
    assert!(matches!(h.state().state().result_view, ResultView::Forces(_, 5)));
    // (The inspector shows the same components; the navigator comes first.)
    h.get_all_by_label("M2").next().unwrap().click();
    h.run_steps(2);
    assert!(matches!(h.state().state().result_view, ResultView::Forces(_, 4)));
    shot(&mut h, "nav_11_results_frame_forces");
    // Mode shapes: one row per modal case.
    let modal = {
        let st = h.state().state();
        let res = st.results.as_ref().unwrap();
        st.model.cases.iter().find(|(id, _)| res.modal(*id).is_some()).map(|(_, c)| c.name.clone()).expect("a modal case")
    };
    h.get_all_by_label(&modal).next().unwrap().click();
    h.state_mut().state_mut().display.animate = false;
    h.run_steps(2);
    assert!(matches!(h.state().state().result_view, ResultView::Mode(_, 0)));
    h.get_by_label("Next mode").click();
    h.run_steps(2);
    assert!(matches!(h.state().state().result_view, ResultView::Mode(_, 1)));
    shot(&mut h, "nav_12_results_modes");

    // Search on the data tab.
    h.get_by_label("Data tab").click();
    h.state_mut().navigator_mut().search = "slab".into();
    h.run_steps(2);
    shot(&mut h, "nav_13_search");
    h.state_mut().navigator_mut().search.clear();

    // The panel is a command-table toggle (View > Navigator).
    h.get_all_by_label("View").next().expect("menu").click();
    h.run_steps(2);
    h.get_by_label("Navigator").click();
    h.run_steps(2);
    assert!(h.query_by_label("Data tab").is_none(), "the navigator is still shown");
    h.get_all_by_label("View").next().expect("menu").click();
    h.run_steps(2);
    h.get_by_label("Navigator").click();
    h.run_steps(2);
    assert!(h.query_by_label("Data tab").is_some());

    // "Edit..." on a frame section opens its define window at that section.
    h.get_by_label("Frame sections (3)").click();
    h.run_steps(2);
    h.get_by_label("Frame section BEAM").click_secondary();
    h.run_steps(2);
    h.get_by_label("Edit…").click();
    shot(&mut h, "nav_14_edit_section_window");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_navigator_large_model() {
    let mut h = harness();
    load(&mut h, keystone_core::templates::with_legacy_test_combinations(templates::slab_building(10, 6.0, 10, 5.0, 8, 3.5, 2)));
    let (n_frames, n_beams, last_beam) = {
        let m = &h.state().state().model;
        let beam = m.sections.find("BEAM").unwrap();
        let beams: Vec<FrameId> = m.frames.iter().filter(|(_, f)| f.section == beam).map(|(id, _)| id).collect();
        (m.frames.len(), beams.len(), *beams.last().unwrap())
    };
    assert!(n_frames > 2000);
    h.get_by_label(&format!("Frames ({n_frames})")).click();
    h.run_steps(2);
    h.get_by_label(&format!("Frames with BEAM ({n_beams})")).click();
    h.run_steps(2);
    // Only the visible rows are laid out, so a frame stays cheap.
    let t = Instant::now();
    h.run_steps(10);
    let per_frame = t.elapsed() / 10;
    // Selecting the last beam elsewhere scrolls the long list down to it.
    h.state_mut().state_mut().selection.frames.insert(last_beam);
    h.run_steps(4);
    let name = h.state().state().model.frames[last_beam].name.clone();
    assert!(is_selected(&h, &format!("Frame {name}")), "the last beam was not scrolled into view");
    shot(&mut h, "nav_20_large_model_scrolled");
    assert!(per_frame < Duration::from_millis(500), "a frame took {per_frame:?}");
}
