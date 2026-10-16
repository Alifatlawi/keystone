//! Groups and rule-based selections in the workbench: the Select menu
//! commands, Define > Groups…, Select > By group… (and the other "select by"
//! pages), Select > Rule-based selection…, the navigator's "Groups and
//! selections" folder and the table editor's object filter.
//!
//! The screenshot tests need a GPU adapter, so they are ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test groups -- --ignored --test-threads=1`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_app::panels::navigator::{Category, Class, Node};
use keystone_app::state::{DisplayMode, State};
use keystone_app::tables::ObjectFilter;
use keystone_app::tables::schema::TableId;
use keystone_app::{Property, SelectBy};
use keystone_core::groups::*;
use keystone_core::*;
use std::collections::BTreeSet;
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

/// Two bays by one, two storeys.
fn model() -> Model {
    keystone_core::templates::with_legacy_test_combinations(templates::space_frame(2, 6.0, 1, 5.0, 2, 3.5))
}

fn columns(m: &Model) -> BTreeSet<FrameId> {
    let col = m.sections.find("COL").unwrap();
    m.frames.iter().filter(|(_, f)| f.section == col).map(|(id, _)| id).collect()
}

fn run(app: &mut KeystoneApp, cmd: Cmd, ctx: &egui::Context) {
    let c = command(cmd);
    assert!(!c.is_planned(), "{cmd:?} is still planned");
    assert!(c.is_enabled(app.state()), "{cmd:?} is disabled");
    (c.execute.expect("implemented"))(app, ctx);
}

fn harness(m: Model, gpu: bool) -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
    let b = if gpu { b.wgpu() } else { b };
    let mut h = b.build_eframe(|_cc| KeystoneApp::new(None));
    h.state_mut().state_mut().replace_model(m, None);
    h.run_steps(3);
    h
}

fn execute(h: &mut Harness<'_, KeystoneApp>, cmd: Cmd) {
    let ctx = h.ctx.clone();
    run(h.state_mut(), cmd, &ctx);
    h.run_steps(3);
}

fn close_windows(h: &mut Harness<'_, KeystoneApp>) {
    let (g, b, r, _) = h.state_mut().selection_windows();
    g.open = false;
    b.open = false;
    r.open = false;
    h.run_steps(2);
}

// ---------------------------------------------------------------------------------------------
// Without a GPU
// ---------------------------------------------------------------------------------------------

#[test]
fn select_commands_select_and_open_their_windows() {
    let ctx = egui::Context::default();
    let mut app = KeystoneApp::new(None);
    app.state_mut().replace_model(model(), None);
    let m = app.state().model.clone();
    run(&mut app, Cmd::SelectAllFrames, &ctx);
    assert_eq!(app.state().selection.frames.len(), m.frames.len());
    assert!(app.state().selection.joints.is_empty());
    run(&mut app, Cmd::SelectAllJoints, &ctx);
    assert_eq!((app.state().selection.joints.len(), app.state().selection.frames.len()), (m.joints.len(), 0));
    let steps = app.state().history().descriptions.len();
    // Intersecting line arms the select tool's next drag; again disarms it.
    run(&mut app, Cmd::SelectIntersecting, &ctx);
    assert!(app.state().select_line);
    run(&mut app, Cmd::SelectIntersecting, &ctx);
    assert!(!app.state().select_line);
    for (cmd, page) in [
        (Cmd::SelectGroup, SelectBy::Group),
        (Cmd::SelectCoordinates, SelectBy::Coordinates),
        (Cmd::SelectPlane, SelectBy::Plane),
        (Cmd::SelectLabel, SelectBy::Label),
        (Cmd::SelectProperty, SelectBy::Property),
    ] {
        run(&mut app, cmd, &ctx);
        let (_, b, _, _) = app.selection_windows();
        assert!(b.open && b.page == page, "{cmd:?}");
    }
    run(&mut app, Cmd::Groups, &ctx);
    run(&mut app, Cmd::SelectRule, &ctx);
    let (g, _, r, state) = app.selection_windows();
    assert!(g.open && r.open);
    // The new rule starts from the first frame section.
    assert_eq!(r.matches(state).frames.len(), columns(&m).len());
    // Selecting is never an undo step.
    assert_eq!(app.state().history().descriptions.len(), steps);
}

#[test]
fn select_by_pages_build_rules() {
    let mut s = State::new(model());
    let m = s.model.clone();
    let mut b = keystone_app::SelectByDialog::default();
    // Coordinates: the ground floor (Z from 0 to 3.5) with its columns.
    b.page = SelectBy::Coordinates;
    b.lo = [-1.0, -1.0, -0.1];
    b.hi = [100.0, 100.0, 3.6];
    b.kinds = [true, true, false, false];
    let found = b.matches(&s).unwrap();
    let low_cols = columns(&m).into_iter().filter(|&f| m.frame_endpoints(f).1[2] < 3.6 && m.frame_endpoints(f).0[2] < 3.6).count();
    let low_joints = m.joints.values().filter(|j| j.position[2] < 3.6).count();
    assert_eq!(found.frames.len(), low_cols + m.frames.iter().filter(|(id, _)| { let (a, c) = m.frame_endpoints(*id); (a[2] - 3.5).abs() < 1e-9 && (c[2] - 3.5).abs() < 1e-9 }).count());
    assert_eq!(found.joints.len(), low_joints);
    // Plane: Y = 0.
    b.page = SelectBy::Plane;
    b.point = [0.0; 3];
    b.normal = [0.0, 1.0, 0.0];
    let in_plane = b.matches(&s).unwrap();
    assert_eq!(in_plane.joints.len(), m.joints.values().filter(|j| j.position[1].abs() < 1e-9).count());
    // Label with wildcards.
    b.page = SelectBy::Label;
    b.label = "1?".into();
    b.kinds = [false, true, false, false];
    assert_eq!(b.matches(&s).unwrap().frames.len(), m.frames.values().filter(|f| f.name.len() == 2 && f.name.starts_with('1')).count());
    // Property.
    b.page = SelectBy::Property;
    b.property = Some(Property::Section(m.sections.find("COL").unwrap()));
    assert_eq!(b.matches(&s).unwrap().frames, columns(&m));
    // Group.
    let g = s.model.groups.insert(Group::new("G", [1, 2, 3]));
    s.model.add_to_group(g, &ObjectSet { frames: columns(&m), ..Default::default() });
    s.model_rev += 1;
    b.page = SelectBy::Group;
    b.groups = [g].into();
    b.kinds = [true, true, true, true];
    assert_eq!(b.matches(&s).unwrap().frames, columns(&m));
}

/// Creates a group from the selection in Define > Groups…, hides it, selects
/// it through Select > By group…, saves a rule as a named selection and
/// filters the table editor by it.
fn flow(h: &mut Harness<'_, KeystoneApp>, shots: bool) {
    {
        let s = h.state_mut().state_mut();
        s.camera.set_view(-58.0, 26.0);
        s.fit_requested = true;
        s.display_mode = DisplayMode::Extruded;
    }
    let m = h.state().state().model.clone();
    let cols = columns(&m);
    h.state_mut().state_mut().selection.frames = cols.clone();
    execute(h, Cmd::Groups);
    h.get_by_label(&format!("Create from selection ({})", cols.len())).click();
    h.run_steps(3);
    let g = h.state().state().model.groups.find("G1").expect("group created");
    assert_eq!(h.state().state().model.groups[g].objects.frames, cols);
    assert_eq!(h.state().state().history().descriptions.last().unwrap(), &format!("Created group G1 ({} object(s))", cols.len()));
    if shots {
        shot(h, "groups_01_define_groups");
    }
    h.get_by_label("Hide group").click();
    h.run_steps(2);
    assert_eq!(h.state().state().visibility.hidden_counts().1, cols.len());
    h.get_by_label("Show group again").click();
    h.run_steps(2);
    assert!(h.state().state().visibility.is_empty());
    close_windows(h);

    // Select > By group…
    h.state_mut().state_mut().selection.clear();
    execute(h, Cmd::SelectGroup);
    h.state_mut().selection_windows().1.groups.insert(g);
    h.run_steps(2);
    h.get_by_label(&format!("Matches: {} frames", cols.len()));
    h.get_by_label("Add to selection").click();
    h.run_steps(2);
    assert_eq!(h.state().state().selection.frames, cols);
    if shots {
        shot(h, "groups_02_select_by_group");
    }
    close_windows(h);

    // Select > Rule-based selection…: beams of the roof, or anything in G1.
    let beam = m.sections.find("BEAM").unwrap();
    let top = *m.grid.z.last().unwrap();
    {
        let (_, _, r, _) = h.state_mut().selection_windows();
        r.open = true;
        r.saved = None;
        r.rule = SelectionRule::new(
            "Roof beams and G1",
            &[ObjectKind::Frame],
            vec![
                RuleCondition::and(Condition::Section(beam)),
                RuleCondition::and(Condition::Elevation { min: Some(top), max: None }),
                RuleCondition::or(Condition::InGroup(g)),
            ],
        );
    }
    h.run_steps(3);
    let roof: BTreeSet<FrameId> = m.frames.iter().filter(|(id, f)| f.section == beam && m.frame_endpoints(*id).0[2] >= top - 1e-9).map(|(id, _)| id).collect();
    let expected = roof.len() + cols.len();
    h.get_by_label(&format!("Matches: {expected} frames"));
    h.get_by_label("Save as named selection").click();
    h.run_steps(3);
    let saved = h.state().state().model.selection_rules.find("Roof beams and G1").expect("saved");
    if shots {
        shot(h, "groups_03_rule_based_selection");
    }
    close_windows(h);

    // The navigator lists both under "Groups and selections".
    {
        let nav = h.state_mut().navigator_mut();
        for c in [Category::Structure, Category::Properties, Category::Loading, Category::Functions, Category::Design] {
            nav.set_expanded(Node::Category(c), false);
        }
        nav.set_expanded(Node::Class(Class::Groups), true);
        nav.set_expanded(Node::Class(Class::SavedSelections), true);
    }
    h.run_steps(3);
    h.get_by_label("Groups and selections (2 classes)");
    h.get_by_label("Group G1").click();
    h.run_steps(2);
    assert_eq!(h.state().state().selection.frames, cols);

    // The table editor shows only the rows of the saved selection.
    {
        let (ed, _) = h.state_mut().table_editor_mut();
        ed.open = true;
        ed.set_table(TableId::Frames);
        ed.object_filter = Some(ObjectFilter::Saved(saved));
    }
    h.run_steps(4);
    assert_eq!(h.state().table_editor().shown_keys().len(), expected);
    if shots {
        shot(h, "groups_04_navigator_and_table_filter");
    }
    // Deleting the group's columns empties it; the rule follows.
    h.state_mut().state_mut().selection.frames = cols.clone();
    h.state_mut().state_mut().delete_selection();
    h.run_steps(3);
    assert!(h.state().state().model.groups[g].objects.is_empty());
    assert_eq!(h.state().table_editor().shown_keys().len(), roof.len());
}

#[test]
fn workbench_groups_and_rules_without_gpu() {
    let mut h = harness(model(), false);
    flow(&mut h, false);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_groups_and_rule_based_selection() {
    let mut h = harness(model(), true);
    flow(&mut h, true);
}
