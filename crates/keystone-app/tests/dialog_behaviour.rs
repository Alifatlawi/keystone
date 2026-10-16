//! Dialog behaviour (T-K), driven through the real UI without a GPU: windows
//! that edit model data work on a copy. Cancel leaves the model unchanged,
//! Apply is one undo step and keeps the window open, OK applies and closes,
//! and closing a window with unapplied edits asks first (Apply changes /
//! Discard changes / Keep editing). Labels follow the project's axis naming
//! and switch as soon as Project standards is applied.

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_core::{AxisNaming, Model, ReleaseType, Releases, SupportPreset};

fn harness() -> Harness<'static, KeystoneApp> {
    let b = Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_accessibility_check(false);
    let mut h = b.build_eframe(|_cc| KeystoneApp::new(None));
    h.run_steps(4);
    h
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

fn model(h: &Harness<'_, KeystoneApp>) -> Model {
    h.state().state().model.clone()
}

/// Undo steps so far (the history position).
fn steps(h: &Harness<'_, KeystoneApp>) -> usize {
    h.state().state().history().current
}

/// Types `text` into the text field showing `value`.
fn type_into(h: &mut Harness<'_, KeystoneApp>, value: &str, text: &str) {
    h.get_all(By::new().role(Role::TextInput).value(value)).next().expect("the field").focus();
    h.run_steps(1);
    h.get_all(By::new().role(Role::TextInput).value(value)).next().expect("the field").type_text(text);
    h.run_steps(4);
}

fn window_open(h: &Harness<'_, KeystoneApp>) -> bool {
    h.query_by_label("Cancel").is_some()
}

fn prompt_shown(h: &Harness<'_, KeystoneApp>) -> bool {
    h.query_by_label_contains("has changes that are not applied.").is_some()
}

/// Edit → Cancel → unchanged; edit → Apply → one undo step; edit → close
/// button → prompt; Discard → closed and unchanged. `value` is the text of a
/// field of the window (its working copy) and `changed` tells whether the
/// model took the edit.
fn cancel_apply_close(h: &mut Harness<'_, KeystoneApp>, cmd: Cmd, value: &str, changed: impl Fn(&Model) -> bool) {
    let before = model(h);
    let n = steps(h);
    run(h, cmd);
    assert!(window_open(h), "{cmd:?} opens with OK / Cancel / Apply");
    type_into(h, value, "X");
    assert!(h.query_by_label("Changes not applied yet").is_some(), "{cmd:?}: the edit is pending");
    assert!(!changed(&model(h)), "{cmd:?}: edits stay in the window until applied");
    click(h, "Cancel");
    assert!(!window_open(h), "{cmd:?}: Cancel closes");
    assert_eq!(model(h), before, "{cmd:?}: Cancel leaves the model unchanged");
    assert_eq!(steps(h), n);

    run(h, cmd);
    type_into(h, value, "X");
    click(h, "Apply");
    assert!(changed(&model(h)), "{cmd:?}: Apply applies");
    assert_eq!(steps(h), n + 1, "{cmd:?}: one undo step");
    assert!(window_open(h), "{cmd:?}: Apply keeps the window open");
    assert!(h.query_by_label("Changes not applied yet").is_none());

    // Close with unapplied edits: asked first; Keep editing, then Discard.
    let applied = model(h);
    let field = h.get_all_by_role(Role::TextInput).find(|n| n.value().is_some_and(|v| v.contains('X'))).and_then(|n| n.value()).expect("the applied field");
    type_into(h, &field, "Y");
    click(h, "Close window");
    assert!(prompt_shown(h), "{cmd:?}: closing with edits asks first");
    assert!(window_open(h));
    click(h, "Keep editing");
    assert!(!prompt_shown(h));
    assert!(window_open(h), "{cmd:?}: Keep editing keeps the window");
    click(h, "Close window");
    click(h, "Discard changes");
    assert!(!window_open(h), "{cmd:?}: Discard closes");
    assert_eq!(model(h), applied, "{cmd:?}: Discard drops the edits");
    assert_eq!(steps(h), n + 1);
}

#[test]
fn materials_window_works_on_a_copy() {
    let mut h = harness();
    let name = model(&h).materials.values().next().unwrap().name.clone();
    cancel_apply_close(&mut h, Cmd::Materials, &name, |m| m.materials.values().all(|x| x.name != name));
}

#[test]
fn frame_sections_window_works_on_a_copy() {
    let mut h = harness();
    let name = model(&h).sections.values().next().unwrap().name.clone();
    cancel_apply_close(&mut h, Cmd::FrameSections, &name, |m| m.sections.values().all(|x| x.name != name));
}

#[test]
fn load_patterns_window_works_on_a_copy() {
    let mut h = harness();
    let name = model(&h).patterns.values().next().unwrap().name.clone();
    cancel_apply_close(&mut h, Cmd::LoadPatterns, &name, |m| m.patterns.values().all(|x| x.name != name));
}

#[test]
fn supports_window_works_on_a_copy() {
    let mut h = harness();
    {
        let s = h.state_mut().state_mut();
        let r = s.session.add_support_type(SupportPreset::Fixed.support_type());
        s.apply(r);
    }
    let name = model(&h).support_types.values().next().unwrap().name.clone();
    cancel_apply_close(&mut h, Cmd::Supports, &name, |m| m.support_types.values().all(|x| x.name != name));
}

/// Assign to selected joints saves the edited type and assigns it as one undo step.
#[test]
fn supports_assign_with_edits_is_one_undo_step() {
    let mut h = harness();
    {
        let s = h.state_mut().state_mut();
        let r = s.session.add_support_type(SupportPreset::Pinned.support_type());
        s.apply(r);
        let j = s.model.joints.ids().next().unwrap();
        s.selection.joints.insert(j);
    }
    let name = model(&h).support_types.values().next().unwrap().name.clone();
    run(&mut h, Cmd::Supports);
    type_into(&mut h, &name, "X");
    let n = steps(&h);
    h.get_by_label_contains("Assign to selected joints").click();
    h.run_steps(4);
    assert_eq!(steps(&h), n + 1, "{:?}", h.state().state().history().descriptions);
    let m = model(&h);
    let (id, t) = m.support_types.iter().next().unwrap();
    assert!(t.name.ends_with('X'));
    let j = m.joints.ids().next().unwrap();
    assert_eq!(m.support_type_of(j), Some(id));
}

/// Grid systems: a moved line is not applied on close without an answer;
/// "Apply changes" applies it (one undo step) and closes.
#[test]
fn grid_window_asks_before_dropping_edits() {
    let mut h = harness();
    run(&mut h, Cmd::Grid);
    let n = steps(&h);
    let x0 = model(&h).grid.x.clone();
    {
        let (w, _) = h.state_mut().grid_window();
        let last = w.drafts[0].rows[0].len() - 1;
        w.drafts[0].set_spacing(0, last, 9.0);
    }
    h.run_steps(4);
    click(&mut h, "Close window");
    assert!(prompt_shown(&h), "closing with a moved grid line asks first");
    assert_eq!(model(&h).grid.x, x0);
    click(&mut h, "Apply changes");
    assert!(!h.state_mut().grid_window().0.open, "applied and closed");
    assert_ne!(model(&h).grid.x, x0);
    assert_eq!(steps(&h), n + 1);

    // Cancel drops edits.
    run(&mut h, Cmd::Grid);
    {
        let (w, _) = h.state_mut().grid_window();
        w.drafts[0].set_spacing(0, 1, 2.0);
    }
    h.run_steps(4);
    let x1 = model(&h).grid.x.clone();
    click(&mut h, "Cancel");
    assert_eq!(model(&h).grid.x, x1);
    assert_eq!(steps(&h), n + 1);
}

/// Picks `option` in the open window's combo box showing `current`.
fn choose(h: &mut Harness<'_, KeystoneApp>, current: &str, option: &str) {
    h.get_all(By::new().value(current)).next().expect("the combo box").click();
    h.run_steps(4);
    let n = h.get_all_by_label(option).count();
    h.get_all_by_label(option).nth(n - 1).unwrap().click();
    h.run_steps(4);
}

/// The release type window names the member forces in the project's naming,
/// and switches as soon as Project standards is applied.
#[test]
fn labels_follow_the_axis_naming_live() {
    let mut h = harness();
    {
        let s = h.state_mut().state_mut();
        let r = s.session.add_release_type(ReleaseType { name: "Hinge 1".into(), releases: Releases::PINNED });
        s.apply(r.map(|(c, _)| c));
    }
    // Project standards with SAP naming (OK: applied and closed).
    run(&mut h, Cmd::ProjectStandards);
    let sap = AxisNaming::Sap.label();
    let en = AxisNaming::Eurocode.label();
    let shown = if h.query_all(By::new().value(sap)).next().is_some() { sap } else { en };
    if shown != sap {
        choose(&mut h, en, sap);
    }
    click(&mut h, "OK");
    assert!(!window_open(&h));
    assert_eq!(model(&h).standards.as_ref().unwrap().axis_naming, AxisNaming::Sap);

    run(&mut h, Cmd::Releases);
    assert!(h.query_by_label("M3 (major-axis moment)").is_some());
    assert!(h.query_by_label("P (axial)").is_some());
    click(&mut h, "Cancel");

    // Switch to EN with Apply (one undo step); the open releases window follows.
    run(&mut h, Cmd::Releases);
    let n = steps(&h);
    run(&mut h, Cmd::ProjectStandards);
    choose(&mut h, sap, en);
    assert!(h.query_by_label("M3 (major-axis moment)").is_some(), "not before Apply");
    // Project standards' Apply (the releases window's has nothing to apply).
    h.get_all(By::new().label("Apply").predicate(|n| !n.is_disabled())).next().expect("Apply").click();
    h.run_steps(4);
    assert_eq!(steps(&h), n + 1);
    assert_eq!(model(&h).standards.as_ref().unwrap().axis_naming, AxisNaming::Eurocode);
    assert!(h.query_by_label("My (major-axis moment)").is_some(), "EN names at once");
    assert!(h.query_by_label("N (axial)").is_some());
    assert!(h.query_by_label("M3 (major-axis moment)").is_none());
}

/// Project standards: Cancel leaves the standards as they were; closing with
/// a changed choice asks first.
#[test]
fn project_standards_cancel_and_close_prompt() {
    let mut h = harness();
    let (sap, en) = (AxisNaming::Sap.label(), AxisNaming::Eurocode.label());
    let before = model(&h).standards.clone();
    let n = steps(&h);
    run(&mut h, Cmd::ProjectStandards);
    let shown = if h.query_all(By::new().value(sap)).next().is_some() { sap } else { en };
    let other = if shown == sap { en } else { sap };
    choose(&mut h, shown, other);
    assert!(h.query_by_label("Changes not applied yet").is_some());
    click(&mut h, "Cancel");
    assert!(!window_open(&h));
    assert_eq!(model(&h).standards, before, "Cancel leaves the standards unchanged");
    assert_eq!(steps(&h), n);

    run(&mut h, Cmd::ProjectStandards);
    choose(&mut h, shown, other);
    click(&mut h, "Close window");
    assert!(prompt_shown(&h), "closing with a changed choice asks first");
    click(&mut h, "Discard changes");
    assert!(!window_open(&h));
    assert_eq!(model(&h).standards, before);
}
