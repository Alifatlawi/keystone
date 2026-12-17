//! The docked table editor: tables under the model windows, selection kept in
//! step with the model windows in both directions, cell editing with undo,
//! pasting rows from a spreadsheet and result tables. Drives the real
//! application off-screen and saves a screenshot of each step.
//!
//! Needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test table_editor -- --ignored`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::tables::schema::{ResultTable, RowKey, TableId};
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
    img.save(out_dir().join(format!("{name}.png")))
        .expect("save failed");
}

fn harness() -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    Harness::builder()
        .with_size([1440.0, 900.0])
        .with_step_dt(0.05)
        .with_accessibility_check(false)
        .wgpu()
        .build_eframe(|_cc| KeystoneApp::new(None))
}

fn press(
    h: &mut Harness<'_, KeystoneApp>,
    pos: egui::Pos2,
    pressed: bool,
    modifiers: egui::Modifiers,
) {
    h.event(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers,
    });
    h.step();
}

fn click_at(h: &mut Harness<'_, KeystoneApp>, pos: egui::Pos2, modifiers: egui::Modifiers) {
    h.hover_at(pos);
    h.event(egui::Event::ModifiersChanged(modifiers));
    h.step();
    press(h, pos, true, modifiers);
    press(h, pos, false, modifiers);
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.step();
}

fn double_click_at(h: &mut Harness<'_, KeystoneApp>, pos: egui::Pos2) {
    h.hover_at(pos);
    h.step();
    for _ in 0..2 {
        press(h, pos, true, egui::Modifiers::NONE);
        press(h, pos, false, egui::Modifiers::NONE);
    }
    h.run_steps(2);
}

/// Opens the table editor from the View menu.
fn open_editor(h: &mut Harness<'_, KeystoneApp>) {
    h.get_by_label("View").click();
    h.run_steps(2);
    h.get_by_label("Table editor").click();
    h.run_steps(3);
    assert!(
        h.state().table_editor().open,
        "View > Table editor did not open the editor"
    );
}

/// Centre of the cell in the row whose first cell reads `row` and the column
/// whose header reads `header`.
fn cell(h: &Harness<'_, KeystoneApp>, row: &str, header: &str) -> egui::Pos2 {
    let panel = h.state().table_editor().rect();
    let name = h
        .query_all_by_label(row)
        .filter(|n| panel.contains(n.rect().center()))
        .min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
        .unwrap_or_else(|| panic!("no row '{row}' shown in the table"));
    let col = h
        .query_all_by_label(header)
        .find(|n| panel.contains(n.rect().center()))
        .unwrap_or_else(|| panic!("no column '{header}' shown in the table"));
    egui::pos2(col.rect().center().x, name.rect().center().y)
}

/// True if a row whose first cell reads `label` is drawn in the table.
fn row_shown(h: &Harness<'_, KeystoneApp>, label: &str) -> bool {
    let panel = h.state().table_editor().rect();
    h.query_all_by_label(label)
        .any(|n| panel.contains(n.rect().center()) && n.rect().left() < panel.left() + 40.0)
}

fn slab_building() -> Model {
    keystone_core::templates::with_legacy_test_combinations(templates::slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2))
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_table_editor_selection_and_editing() {
    let mut h = harness();
    h.state_mut()
        .state_mut()
        .replace_model(slab_building(), None);
    h.run_steps(3);
    open_editor(&mut h);
    {
        let app = h.state();
        let ed = app.table_editor();
        assert_eq!(ed.table(), TableId::Joints);
        assert_eq!(ed.total_rows(), app.state().model.joints.len());
        // Docked under both model windows, above the status bar.
        for w in &app.windows().windows {
            assert!(
                w.rect.bottom() <= ed.rect().top() + 1.0,
                "window {:?} overlaps the table editor {:?}",
                w.rect,
                ed.rect()
            );
        }
        assert!(ed.rect().height() > 150.0);
    }
    shot(&mut h, "te_01_joints_docked");

    // Rows -> model: a click selects the joint, Ctrl/Cmd-click adds another.
    let keys = h.state().table_editor().shown_keys();
    let name = |h: &Harness<'_, KeystoneApp>, k: RowKey| match k {
        RowKey::Joint(j) => h.state().state().model.joints[j].name.clone(),
        RowKey::Frame(f) => h.state().state().model.frames[f].name.clone(),
        _ => unreachable!(),
    };
    let (n2, n4) = (name(&h, keys[2]), name(&h, keys[4]));
    let p = cell(&h, &n2, "Y (m)");
    click_at(&mut h, p, egui::Modifiers::NONE);
    let RowKey::Joint(j2) = keys[2] else { panic!() };
    assert_eq!(
        h.state()
            .state()
            .selection
            .joints
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![j2]
    );
    let p = cell(&h, &n4, "Y (m)");
    click_at(&mut h, p, egui::Modifiers::COMMAND);
    assert_eq!(h.state().state().selection.joints.len(), 2);
    assert!(
        h.state()
            .table_editor()
            .is_row_selected(h.state().state(), keys[4])
    );
    shot(&mut h, "te_02_rows_select_joints");

    // Model -> rows: picking a column in the 3D window selects and scrolls to its row.
    h.get_by_label("Frames table").click();
    h.run_steps(3);
    assert_eq!(h.state().table_editor().table(), TableId::Frames);
    let column = {
        let m = &h.state().state().model;
        m.frames
            .ids()
            .find(|&f| {
                let (a, b) = m.frame_endpoints(f);
                a[0] == 12.0 && b[0] == 12.0 && a[1] == 0.0 && b[1] == 0.0 && a[2].min(b[2]) == 3.5
            })
            .expect("front corner column of the upper storey")
    };
    let column_name = h.state().state().model.frames[column].name.clone();
    assert!(
        !row_shown(&h, &column_name),
        "the column row should start out of view"
    );
    let pos = {
        let s = h.state().state();
        let (a, b) = s.model.frame_endpoints(column);
        s.camera.project(
            s.viewport_rect,
            [
                (a[0] + b[0]) / 2.0,
                (a[1] + b[1]) / 2.0,
                (a[2] + b[2]) / 2.0,
            ],
        )
    };
    click_at(&mut h, pos, egui::Modifiers::NONE);
    h.run_steps(4);
    assert_eq!(
        h.state()
            .state()
            .selection
            .frames
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![column],
        "the click did not pick the column"
    );
    assert!(
        h.state()
            .table_editor()
            .is_row_selected(h.state().state(), RowKey::Frame(column))
    );
    assert!(
        row_shown(&h, &column_name),
        "the selected row was not scrolled into view"
    );
    shot(&mut h, "te_03_viewport_selects_row");

    // "Selection only" keeps the selected rows.
    h.get_by_label("Selection only").click();
    h.run_steps(3);
    assert_eq!(
        h.state().table_editor().shown_keys(),
        vec![RowKey::Frame(column)]
    );
    shot(&mut h, "te_04_selection_only");
    h.get_by_label("Selection only").click();
    h.run_steps(2);

    // Edit a cell: double-click, type, Enter. One undoable edit.
    h.get_by_label("Joints table").click();
    h.run_steps(3);
    let before = h.state().state().model.joints[j2].position;
    let p = cell(&h, &n2, "X (m)");
    double_click_at(&mut h, p);
    h.event(egui::Event::Text("1.25".into()));
    h.step();
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    {
        let s = h.state().state();
        assert_eq!(
            s.model.joints[j2].position[0], 1.25,
            "the edited X was not applied"
        );
        assert_eq!(s.status, format!("Edited Joints {n2} X"));
        assert_eq!(h.state().table_editor().cells(keys[2]).unwrap()[1], "1.25");
    }
    shot(&mut h, "te_05_cell_edited");

    // Invalid text is rejected with an error tooltip and not applied.
    let model_before = h.state().state().model.clone();
    let p = cell(&h, &n2, "Z (m)");
    double_click_at(&mut h, p);
    h.event(egui::Event::Text("abc".into()));
    h.step();
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(
        h.state()
            .table_editor()
            .edit_error()
            .is_some_and(|e| e.contains("not a number")),
        "{:?}",
        h.state().table_editor().edit_error()
    );
    assert_eq!(h.state().state().model, model_before);
    shot(&mut h, "te_06_invalid_cell");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().table_editor().editing_cell().is_none());
    // Escape only cancelled the edit; the row stays selected.
    assert_eq!(
        h.state()
            .state()
            .selection
            .joints
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![j2]
    );
    assert!(h.state().table_editor().edit_error().is_none());

    // Undo restores the edited value.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(3);
    assert_eq!(h.state().state().model.joints[j2].position, before);
    assert_eq!(
        h.state().table_editor().cells(keys[2]).unwrap()[1],
        keystone_io::tables::results::fmt_num(before[0])
    );

    // Copy the selected rows as tab-separated text.
    let p = cell(&h, &n4, "Y (m)");
    click_at(&mut h, p, egui::Modifiers::COMMAND);
    h.event(egui::Event::Copy);
    h.step();
    let copied = h
        .output()
        .platform_output
        .commands
        .iter()
        .find_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
        .expect("nothing copied");
    let lines: Vec<&str> = copied.lines().collect();
    assert!(
        // Rows of named objects carry their stable ID first (P9-2).
        lines[0].starts_with("ID\tName\tX (m)\tY (m)\tZ (m)\tUX"),
        "{}",
        lines[0]
    );
    assert_eq!(
        lines.len(),
        3,
        "header and the two selected joints: {copied}"
    );
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_table_editor_paste_and_results() {
    let mut h = harness();
    h.state_mut()
        .state_mut()
        .replace_model(slab_building(), None);
    h.run_steps(3);
    open_editor(&mut h);
    let joints = h.state().state().model.joints.len();
    let first = h
        .state()
        .state()
        .model
        .joints
        .values()
        .next()
        .unwrap()
        .name
        .clone();
    // Make the table the target of keyboard paste.
    let p = cell(&h, &first, "Y (m)");
    click_at(&mut h, p, egui::Modifiers::NONE);

    // Paste from a spreadsheet: one known name (updated), one new (added), one bad row.
    let tsv = format!(
        "Name\tX (m)\tY (m)\tZ (mm)\tUZ\n{first}\t0.5\t0\t0\tYes\nP1\t13\t11\t7000\tNo\nP2\tabc\t0\t0\tNo\n"
    );
    h.event(egui::Event::Paste(tsv));
    h.run_steps(4);
    {
        let app = h.state();
        let m = &app.state().model;
        assert_eq!(m.joints.len(), joints + 1);
        let p1 = m.joints.find("P1").expect("pasted joint P1");
        assert_eq!(m.joints[p1].position, [13.0, 11.0, 7.0]);
        assert_eq!(m.joints[m.joints.find(&first).unwrap()].position[0], 0.5);
        let msg = app.table_editor().message().unwrap();
        assert!(
            msg.starts_with(
                "Pasted into Joints: 1 updated, 1 added, 1 skipped (row 4: X: 'abc' is not a number"
            ),
            "{msg}"
        );
        // The new row is selected and shown.
        assert!(app.state().selection.joints.contains(&p1));
    }
    assert!(row_shown(&h, "P1"));
    shot(&mut h, "te_07_paste_summary");
    // The whole paste is one undo step.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(3);
    assert_eq!(h.state().state().model.joints.len(), joints);
    assert_eq!(
        h.state().state().model.joints[h.state().state().model.joints.find(&first).unwrap()]
            .position[0],
        0.0
    );

    // Property and load tables.
    h.get_by_label("Properties tables").click();
    h.run_steps(2);
    h.get_by_label("Frame sections table").click();
    h.run_steps(3);
    assert_eq!(h.state().table_editor().table(), TableId::FrameSections);
    assert_eq!(
        h.state().table_editor().total_rows(),
        h.state().state().model.sections.len()
    );
    shot(&mut h, "te_11_frame_sections");
    h.get_by_label("Loads tables").click();
    h.run_steps(2);
    h.get_by_label("Area loads table").click();
    h.run_steps(3);
    assert_eq!(
        h.state().table_editor().total_rows(),
        h.state().state().model.area_loads.len()
    );
    shot(&mut h, "te_12_area_loads");
    h.get_by_label("Combinations table").click();
    h.run_steps(3);
    shot(&mut h, "te_13_combinations");
    h.get_by_label("Geometry tables").click();
    h.run_steps(2);
    assert_eq!(
        h.state().table_editor().table(),
        TableId::Joints,
        "the category remembers its table"
    );

    // Results: read-only tables for the output case shown in the windows.
    h.get_by_label("Run").click();
    for _ in 0..500 {
        h.step();
        if h.state().state().results.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(h.state().state().results.is_some());
    h.state_mut().state_mut().show_messages = false;
    h.get_by_label("Results tables").click();
    h.run_steps(2);
    h.get_by_label("Reactions table").click();
    h.run_steps(3);
    {
        let app = h.state();
        let ed = app.table_editor();
        assert_eq!(ed.table(), TableId::Result(ResultTable::JointReactions));
        let supports = app
            .state()
            .model
            .joints
            .values()
            .filter(|j| j.is_supported())
            .count();
        // One case: one row per support.
        assert_eq!(ed.total_rows(), supports);
        assert!(ed.headers()[3].starts_with("F1 ("));
    }
    shot(&mut h, "te_08_results_reactions");
    // Clicking a result row selects its joint.
    let key = h.state().table_editor().shown_keys()[0];
    let joint = h.state().table_editor().cells(key).unwrap()[0].clone();
    let p = cell(&h, &joint, "Output case");
    click_at(&mut h, p, egui::Modifiers::NONE);
    let jid = h.state().state().model.joints.find(&joint).unwrap();
    assert_eq!(
        h.state()
            .state()
            .selection
            .joints
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![jid]
    );
    h.get_by_label("Frame forces table").click();
    h.run_steps(2);
    h.get_by_label("All output cases").click();
    h.run_steps(3);
    shot(&mut h, "te_09_results_frame_forces_all_cases");
    // Collapsing keeps only the tabs.
    h.get_by_label("Collapse").click();
    h.run_steps(3);
    assert!(h.state().table_editor().rect().height() < 40.0);
    shot(&mut h, "te_10_collapsed");
}
