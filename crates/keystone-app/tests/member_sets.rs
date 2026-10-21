//! Member sets in the workbench: the Design > Member sets commands, the
//! Design branch of the navigator's Data tab, the member sets table, steel
//! design and check sheets per set, and the analysis vs design section check
//! with the "re-analyse and repeat" optimisation.
//!
//! The screenshot tests need a GPU adapter, so they are ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test member_sets -- --ignored --test-threads=1`

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::design::{self as design_ui, DesignKind};
use keystone_app::layout::commands::{Cmd, command};
use keystone_app::panels::navigator::{self, Category, Class, Entry, Item, Node};
use keystone_app::state::{DisplayMode, ResultView, State};
use keystone_app::tables::schema::{self, Ctx, Obj, RowKey, TableId};
use keystone_core::*;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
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

/// Two-bay, two-storey steel frame whose roof beams along X are split at
/// mid-span, where secondary beams frame in: four beams of two frames each.
fn building() -> (Model, Vec<Vec<FrameId>>) {
    let mut m = keystone_core::templates::with_legacy_test_combinations(templates::space_frame(2, 6.0, 1, 5.0, 2, 3.5));
    let beam = m.sections.find("BEAM").unwrap();
    let roof: Vec<FrameId> = m
        .frames
        .ids()
        .filter(|&f| {
            let (a, b) = m.frame_endpoints(f);
            a[2] > 6.0 && b[2] > 6.0 && (a[1] - b[1]).abs() < 1e-9
        })
        .collect();
    let dead = m.patterns.find("DEAD").unwrap();
    let mut split = Vec::new();
    for f in roof {
        split.push(edit::divide_frame(&mut m, f, 2));
    }
    for x in [3.0, 9.0] {
        let s = m.add_frame_between([x, 0.0, 7.0], [x, 5.0, 7.0], beam);
        m.add_frame_load(dead, s, FrameLoadKind::uniform(LoadDirection::Gravity, 6.0e3));
    }
    (m, split)
}

fn run(app: &mut KeystoneApp, cmd: Cmd, ctx: &egui::Context) {
    let c = command(cmd);
    assert!(c.is_enabled(app.state()), "{cmd:?} is disabled");
    (c.execute.expect("implemented"))(app, ctx);
}

/// Runs the analysis synchronously.
fn analyse(state: &mut State) {
    let res = keystone_solver::analyze(&state.model).expect("analysis");
    state.results = Some(Arc::new(res));
    state.results_rev = keystone_app::state::next_revision();
    state.result_view = ResultView::None;
}

fn steel_run(state: &mut State) {
    let res = state.results.clone().unwrap();
    let run = design_ui::run_design(DesignKind::Steel, &state.model, &res, state.results_rev, &state.design.settings);
    state.design.steel = Some(run);
    state.design_ui.set_shown(DesignKind::Steel, true);
}

// ---------------------------------------------------------------------------------------------
// Without a GPU
// ---------------------------------------------------------------------------------------------

#[test]
fn commands_create_generate_and_dissolve_sets() {
    let (m, split) = building();
    let ctx = egui::Context::default();
    let mut app = KeystoneApp::new(None);
    app.state_mut().replace_model(m, None);
    run(&mut app, Cmd::GenerateMemberSets, &ctx);
    let s = app.state();
    assert_eq!(s.model.member_sets.len(), 4, "{}", s.status);
    for pieces in &split {
        let id = s.model.member_set_of(pieces[0]).expect("in a set");
        assert_eq!(&s.model.member_sets[id].frames, pieces);
    }
    // Generating again finds nothing new; undo removes the sets in one step.
    run(&mut app, Cmd::GenerateMemberSets, &ctx);
    assert_eq!(app.state().model.member_sets.len(), 4);
    app.state_mut().undo();
    assert!(app.state().model.member_sets.is_empty());
    // From the selection, and dissolved again.
    app.state_mut().selection.frames = split[0].iter().copied().collect();
    run(&mut app, Cmd::MemberSetFromSelection, &ctx);
    assert_eq!(app.state().model.member_sets.len(), 1);
    assert_eq!(app.state().model.member_sets.values().next().unwrap().name, "MS1");
    run(&mut app, Cmd::DissolveMemberSets, &ctx);
    assert!(app.state().model.member_sets.is_empty());
    // Frames that are not one member are refused with a message.
    app.state_mut().selection.frames = [split[0][0], split[1][1]].into();
    run(&mut app, Cmd::MemberSetFromSelection, &ctx);
    assert!(app.state().model.member_sets.is_empty());
    assert!(app.state().status.starts_with("Member set:"), "{}", app.state().status);
}

#[test]
fn steel_design_reports_one_ratio_per_set() {
    let (mut m, split) = building();
    let all: BTreeSet<FrameId> = m.frames.ids().collect();
    groups::member_set::generate_member_sets(&mut m, &all);
    let mut s = State::new(m);
    analyse(&mut s);
    steel_run(&mut s);
    let run = design_ui::valid_run(&s, DesignKind::Steel).unwrap();
    for pieces in &split {
        let rows: Vec<_> = pieces.iter().map(|&f| run.row(f).unwrap()).collect();
        assert!(rows[0].ratio.is_some());
        assert_eq!(rows[0].ratio, rows[1].ratio, "one ratio for the whole set");
        assert_eq!(rows[0].station, rows[1].station);
        assert!(rows[0].notes[0].contains("designed as member set"), "{:?}", rows[0].notes);
    }
    // Same colour for both frames of a set.
    let colors = design_ui::display::current_colors(&s).unwrap();
    assert_eq!(colors.frames[&split[0][0]], colors.frames[&split[0][1]]);
    // The calculation record names the set.
    let (trace, detailed) = design_ui::sheet::record(&s, split[0][1]).unwrap();
    assert!(detailed && trace.title.contains("member set MS"), "{}", trace.title);
    assert_eq!(trace.sections[0].heading, "Member set");
}

#[test]
fn member_set_table_lists_and_edits_sets() {
    let (mut m, split) = building();
    let id = groups::member_set::create_member_set(&mut m, &split[0].iter().copied().collect(), Some("B1")).unwrap();
    let ctx = Ctx::new(&m);
    let rows = schema::build_rows(&ctx, TableId::MemberSets);
    assert_eq!(rows.len(), 1);
    let names: Vec<&str> = split[0].iter().map(|&f| m.frames.name_of(f)).collect();
    assert_eq!(rows[0].cells[0], "B1");
    assert_eq!(rows[0].cells[1], names.join(", "));
    assert_eq!(rows[0].cells[2], "6");
    assert_eq!(rows[0].cells[3], "BEAM");
    assert_eq!(rows[0].cells[4], "OK");
    // Frames may be listed from either end of the member.
    let mut obj = schema::get(&m, RowKey::MemberSet(id)).unwrap();
    schema::set_cell(&ctx, TableId::MemberSets, Some(RowKey::MemberSet(id)), &mut obj, 1, &format!("{} {}", names[1], names[0]), None).unwrap();
    assert!(schema::validate(&ctx, &obj).is_ok());
    let Obj::MemberSet(set) = &obj else { panic!() };
    assert_eq!(set.frames, [split[0][1], split[0][0]]);
    // Frames that are not one member are rejected.
    let other = m.frames.name_of(split[1][1]).to_string();
    schema::set_cell(&ctx, TableId::MemberSets, Some(RowKey::MemberSet(id)), &mut obj, 1, &format!("{}, {other}", names[0]), None).unwrap();
    assert!(schema::validate(&ctx, &obj).unwrap_err().contains("do not share a joint"));
    assert!(schema::set_cell(&ctx, TableId::MemberSets, None, &mut obj, 1, "nosuchframe", None).is_err());
    // "Add row" builds a set from the selected frames; deleting removes it.
    let sel = keystone_app::state::Selection { frames: split[1].iter().copied().collect(), ..Default::default() };
    let new = schema::rows_to_add(&ctx, TableId::MemberSets, &sel.to_edit(), None, None, None).unwrap();
    assert!(matches!(&new[0], Obj::MemberSet(s) if s.frames == split[1] && s.name == "MS1"));
    schema::delete_rows(&mut m, &[RowKey::MemberSet(id)]);
    assert!(m.member_sets.is_empty());
}

#[test]
fn navigator_design_nodes_select_their_frames() {
    let (mut m, split) = building();
    groups::member_set::create_member_set(&mut m, &split[0].iter().copied().collect(), Some("B1")).unwrap();
    let steel = m.sections.find("BEAM").map(|_| m.frames.len()).unwrap();
    // A general section is outside the AISC 360-16 scope (angles are covered).
    let general = m.sections.insert(FrameSection::new(
        "GEN",
        m.materials.find("STEEL").unwrap(),
        SectionShape::General(SectionProperties { area: 2.0e-3, i33: 2.0e-6, i22: 2.0e-6, torsion: 1.0e-8, ..Default::default() }),
    ));
    let brace = m.add_frame_between([0.0, 0.0, 0.0], [6.0, 0.0, 3.5], general);
    let mut s = State::new(m);
    assert_eq!(navigator::design_frames(&s, Class::SteelDesign).len(), steel + 1);
    assert!(navigator::design_frames(&s, Class::ConcreteDesign).is_empty());
    assert_eq!(navigator::design_frames(&s, Class::MemberSets), split[0].iter().copied().collect());
    let set = s.model.member_sets.first_id().unwrap();
    assert_eq!(navigator::objects(&s.model, Entry::Item(Item::MemberSet(set))).frames, split[0].iter().copied().collect());
    assert!(navigator::design_frames(&s, Class::DesignOverwrites).is_empty());
    s.design.settings.steel.overrides.insert(split[1][0], Default::default());
    assert_eq!(navigator::design_frames(&s, Class::DesignOverwrites), [split[1][0]].into());
    // Frames the code does not cover come from the design run.
    assert!(navigator::design_frames(&s, Class::DesignUnsupported).is_empty());
    analyse(&mut s);
    steel_run(&mut s);
    assert_eq!(navigator::design_frames(&s, Class::DesignUnsupported), [brace].into());
    assert!(Class::SteelDesign.is_design_node() && !Class::MemberSets.is_design_node());
    let _ = Node::Class(Class::MemberSets);
}

// ---------------------------------------------------------------------------------------------
// The workbench, headless (logic) and with a GPU (screenshots)
// ---------------------------------------------------------------------------------------------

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
    h.run_steps(2);
}

/// Steps the app until `done` holds.
fn wait(h: &mut Harness<'_, KeystoneApp>, what: &str, done: impl Fn(&KeystoneApp) -> bool) {
    let t0 = Instant::now();
    while !done(h.state()) {
        assert!(t0.elapsed() < Duration::from_secs(180), "{what} did not finish");
        std::thread::sleep(Duration::from_millis(20));
        h.step();
    }
    h.run_steps(3);
}

fn view_3d(s: &mut State) {
    s.camera.set_view(-58.0, 26.0);
    s.fit_requested = true;
}

/// Generates the sets, shows the Design branch and the member sets table,
/// runs the steel design and opens the check sheet of a set.
fn sets_flow(h: &mut Harness<'_, KeystoneApp>, split: &[Vec<FrameId>], shots: bool) {
    view_3d(h.state_mut().state_mut());
    h.state_mut().state_mut().display_mode = DisplayMode::Extruded;
    execute(h, Cmd::GenerateMemberSets);
    assert_eq!(h.state().state().model.member_sets.len(), 4);
    {
        let nav = h.state_mut().navigator_mut();
        for c in [Category::Structure, Category::Properties, Category::Loading, Category::Functions] {
            nav.set_expanded(Node::Category(c), false);
        }
        nav.set_expanded(Node::Category(Category::Design), true);
        nav.set_expanded(Node::Class(Class::MemberSets), true);
    }
    execute(h, Cmd::MemberSets);
    h.run_steps(3);
    assert_eq!(h.state().table_editor().table(), TableId::MemberSets);
    assert_eq!(h.state().table_editor().total_rows(), 4);
    h.get_by_label("Member sets (4)");
    // A click on a design node selects its frames.
    h.get_by_label("Steel design (32)").click();
    h.run_steps(2);
    assert_eq!(h.state().state().selection.frames.len(), 32);
    // A click on a set selects the set's frames.
    h.get_by_label("Member set MS1").click();
    h.run_steps(2);
    let set = h.state().state().model.member_sets.find("MS1").unwrap();
    let frames: BTreeSet<FrameId> = h.state().state().model.member_sets[set].frames.iter().copied().collect();
    assert_eq!(h.state().state().selection.frames, frames);
    if shots {
        shot(h, "member_sets_01_navigator_and_table");
    }
    // Steel design: one ratio per set; the check sheet of a set.
    execute(h, Cmd::SteelStart);
    wait(h, "steel design", |a| design_ui::valid_run(a.state(), DesignKind::Steel).is_some() && a.state().design.busy_with().is_none());
    {
        let s = h.state_mut().state_mut();
        s.selection.frames = split[0].iter().copied().collect();
        design_ui::sheet::open(s, split[0][1]);
    }
    h.run_steps(4);
    h.get_by_label("Copy as text");
    if shots {
        shot(h, "member_sets_02_design_and_check_sheet");
    }
}

/// The building with its beams on an auto-select list, starting from the
/// heaviest section, and member sets for the split roof beams.
fn optimisable() -> Model {
    let (mut m, _) = building();
    let steel = m.materials.find("STEEL").unwrap();
    let ids: Vec<SectionId> = (0..6)
        .map(|k| {
            let s = 0.7 + 0.15 * k as f64;
            let [d, b, tf, tw] = [0.40, 0.18, 0.0135, 0.0086].map(|v| v * s);
            let shape = SectionShape::ISection { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, root_radius: 0.0 };
            m.sections.insert(FrameSection::new(format!("IPE{:.0}", d * 1000.0), steel, shape))
        })
        .collect();
    let list = m.section_lists.insert(SectionList { name: "BEAMS".into(), sections: ids.clone() });
    let beam = m.sections.find("BEAM").unwrap();
    let all: Vec<FrameId> = m.frames.ids().filter(|&f| m.frames[f].section == beam).collect();
    for f in all {
        m.frames[f].section = *ids.last().unwrap();
        m.frames[f].auto_select = Some(list);
    }
    let all: BTreeSet<FrameId> = m.frames.ids().collect();
    groups::member_set::generate_member_sets(&mut m, &all);
    m
}

/// Verify analysis vs design sections, then "Re-analyse and repeat until
/// sections match" from the verify window.
fn verify_flow(h: &mut Harness<'_, KeystoneApp>, shots: bool) {
    view_3d(h.state_mut().state_mut());
    analyse(h.state_mut().state_mut());
    execute(h, Cmd::VerifySections);
    wait(h, "section comparison", |a| a.verified_sections().is_some());
    let (differ, members) = h.state().verified_sections().unwrap();
    assert!(differ > 0 && members >= differ, "{differ} of {members}");
    h.get_by_label("Re-analyse and repeat until sections match");
    if shots {
        shot(h, "member_sets_03_verify_sections");
    }
    let undo_before = h.state().state().history().descriptions.len();
    h.get_by_label("Re-analyse and repeat until sections match").click();
    h.run_steps(2);
    wait(h, "optimisation", |a| !a.optimisation_running());
    wait(h, "steel design", |a| a.state().design.busy_with().is_none());
    wait(h, "section comparison", |a| a.verified_sections().is_some());
    assert_eq!(h.state().verified_sections(), Some((0, members)), "analysis and design sections match");
    let s = h.state().state();
    assert_eq!(s.history().descriptions.len(), undo_before + 1, "one undo step");
    assert!(s.results.is_some(), "the final analysis is kept");
    assert!(design_ui::valid_run(s, DesignKind::Steel).is_some(), "the steel design ran again");
    for set in s.model.member_sets.values() {
        let secs: BTreeSet<SectionId> = set.frames.iter().map(|&f| s.model.frames[f].section).collect();
        assert_eq!(secs.len(), 1, "one section per member set");
    }
    if shots {
        shot(h, "member_sets_04_repeat_until_match");
    }
    // Undo returns to the sections analysed before, without results.
    h.state_mut().state_mut().undo();
    assert!(h.state().state().results.is_none());
}

#[test]
fn workbench_member_sets_without_gpu() {
    let (m, split) = building();
    let mut h = harness(m, false);
    sets_flow(&mut h, &split, false);
}

#[test]
fn workbench_verify_and_repeat_without_gpu() {
    let mut h = harness(optimisable(), false);
    verify_flow(&mut h, false);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_member_sets_navigator_table_and_check_sheet() {
    let (m, split) = building();
    let mut h = harness(m, true);
    sets_flow(&mut h, &split, true);
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_verify_sections_and_repeat_until_they_match() {
    let mut h = harness(optimisable(), true);
    verify_flow(&mut h, true);
}
