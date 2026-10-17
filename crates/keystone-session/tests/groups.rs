//! Groups and rule-based selections through the session: rule counts on the
//! verification models, and/or combinations, wildcards, the group commands
//! with undo, selections that are not undo steps, and groups following
//! deleted objects.

use keystone_core::groups::*;
use keystone_core::*;
use keystone_session::design::DesignKind;
use keystone_session::{SelectMode, Session};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn verification(name: &str) -> Session {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification").join(name);
    Session::open(path).expect("verification model")
}

fn count(s: &Session, kinds: &[ObjectKind], conditions: Vec<RuleCondition>) -> (usize, usize, usize) {
    let o = s.evaluate_rule(&SelectionRule::new("", kinds, conditions));
    (o.joints.len(), o.frames.len(), o.areas.len())
}

const ALL: &[ObjectKind] = &[ObjectKind::Joint, ObjectKind::Frame, ObjectKind::Area];
const FRAMES: &[ObjectKind] = &[ObjectKind::Frame];

fn and(c: Condition) -> RuleCondition {
    RuleCondition::and(c)
}

fn or(c: Condition) -> RuleCondition {
    RuleCondition::or(c)
}

#[test]
fn rule_counts_on_the_building_model() {
    // 3 x 3 bays of 6 m, 5 storeys of 3.5 m: 16 columns and 24 beams per storey.
    let s = verification("building.ksm");
    let m = &s.model;
    let col = m.sections.find("COL").unwrap();
    let beam = m.sections.find("BEAM").unwrap();
    assert_eq!(count(&s, ALL, vec![]), (96, 200, 0), "all of type");
    assert_eq!(count(&s, FRAMES, vec![and(Condition::Section(col))]).1, 80);
    assert_eq!(count(&s, FRAMES, vec![and(Condition::Orientation(Orientation::Vertical))]).1, 80);
    assert_eq!(count(&s, FRAMES, vec![and(Condition::Orientation(Orientation::Horizontal))]).1, 120);
    assert_eq!(count(&s, ALL, vec![and(Condition::Storeys { from: 2, to: 2 })]), (16, 40, 0));
    assert_eq!(count(&s, ALL, vec![and(Condition::Storeys { from: 0, to: 0 })]), (16, 0, 0));
    assert_eq!(count(&s, &[ObjectKind::Joint], vec![and(Condition::Support(SupportKind::Fixed))]).0 + count(&s, &[ObjectKind::Joint], vec![and(Condition::Support(SupportKind::Pinned))]).0, 16);
    assert_eq!(count(&s, &[ObjectKind::Joint], vec![and(Condition::Support(SupportKind::Any))]).0, 16);
    // AND: beams of storey 3.
    assert_eq!(count(&s, FRAMES, vec![and(Condition::Section(beam)), and(Condition::Storeys { from: 3, to: 3 })]).1, 24);
    // OR: every column, or anything at most 3.5 m up (the 24 first-floor beams).
    assert_eq!(count(&s, FRAMES, vec![and(Condition::Section(col)), or(Condition::Elevation { min: None, max: Some(3.5) })]).1, 104);
    // (columns and storey 1) or (beams and storey 5).
    let r = vec![
        and(Condition::Section(col)),
        and(Condition::Storeys { from: 1, to: 1 }),
        or(Condition::Section(beam)),
        and(Condition::Storeys { from: 5, to: 5 }),
    ];
    assert_eq!(count(&s, FRAMES, r).1, 16 + 24);
    // NOT: frames that are not columns.
    assert_eq!(count(&s, FRAMES, vec![and(Condition::Section(col)).negated()]).1, 120);
    // Wildcards on the numeric names.
    assert_eq!(count(&s, FRAMES, vec![and(Condition::Label("1?".into()))]).1, 10);
    assert_eq!(count(&s, FRAMES, vec![and(Condition::Label("1??, 2?".into()))]).1, 110);
    // Box: one column line X = 0, Y = 0 (5 columns and 6 joints).
    let line = Condition::InBox { min: [-0.01, -0.01, -1.0], max: [0.01, 0.01, 100.0], touching: false };
    assert_eq!(count(&s, ALL, vec![and(line)]), (6, 5, 0));
    // Plane Y = 6: one frame line (4 x 6 joints, 4 x 5 columns, 3 x 5 beams).
    let plane = Condition::InPlane { point: [0.0, 6.0, 0.0], normal: [0.0, 1.0, 0.0], tolerance: 0.0 };
    assert_eq!(count(&s, ALL, vec![and(plane)]), (24, 20 + 15, 0));
}

#[test]
fn rule_counts_on_the_slab_and_portal_models() {
    let s = verification("slab.ksm");
    let slab = s.model.shell_sections.find("SLAB").unwrap();
    let areas = s.model.areas.len();
    assert_eq!(areas, 288);
    assert_eq!(count(&s, &[ObjectKind::Area], vec![and(Condition::ShellSection(slab))]).2, areas);
    assert_eq!(count(&s, &[ObjectKind::Area], vec![and(Condition::Orientation(Orientation::Horizontal))]).2, areas);
    assert_eq!(count(&s, &[ObjectKind::Area], vec![and(Condition::Storeys { from: 1, to: 1 })]).2, areas / 3);
    let loaded = count(&s, &[ObjectKind::Area], vec![and(Condition::HasLoad(None))]).2;
    let expected: BTreeSet<AreaId> = s.model.area_loads.iter().map(|l| l.area).collect();
    assert_eq!(loaded, expected.len());

    let s = verification("portal.ksm");
    assert_eq!(count(&s, ALL, vec![]), (20, 28, 0));
    let wind = s.model.patterns.find("WIND").unwrap();
    let wind_joints: BTreeSet<JointId> = s.model.joint_loads.iter().filter(|l| l.pattern == wind).map(|l| l.joint).collect();
    let wind_frames: BTreeSet<FrameId> = s.model.frame_loads.iter().filter(|l| l.pattern == wind).map(|l| l.frame).collect();
    let r = count(&s, ALL, vec![and(Condition::HasLoad(Some(wind)))]);
    assert_eq!((r.0, r.1), (wind_joints.len(), wind_frames.len()));
}

#[test]
fn design_conditions_follow_the_design_runs() {
    let mut s = verification("portal.ksm");
    let ratio = Condition::DesignRatio { min: Some(0.0), max: None };
    assert_eq!(count(&s, FRAMES, vec![and(ratio.clone())]).1, 0, "no design yet");
    s.analyze().expect("analysis");
    s.run_design(DesignKind::Steel).expect("design");
    assert_eq!(count(&s, FRAMES, vec![and(ratio)]).1, 28);
    assert_eq!(count(&s, FRAMES, vec![and(Condition::DesignStatus(DesignStatus::Passed))]).1, 28);
    assert_eq!(count(&s, FRAMES, vec![and(Condition::DesignStatus(DesignStatus::Overstressed))]).1, 0);
    let run = s.valid_run(DesignKind::Steel).unwrap();
    let high = run.rows.iter().filter(|r| r.color_ratio.is_some_and(|v| v >= 0.2)).count();
    assert!(high > 0 && high < 28);
    assert_eq!(count(&s, FRAMES, vec![and(Condition::DesignRatio { min: Some(0.2), max: None })]).1, high);
    // An edit invalidates the design: the conditions match nothing again.
    let j = s.model.joints.first_id().unwrap();
    s.edit("Moved joint", |m| m.joints[j].position[0] += 0.01);
    assert_eq!(count(&s, FRAMES, vec![and(Condition::DesignStatus(DesignStatus::Passed))]).1, 0);
}

#[test]
fn group_commands_are_undo_steps_and_selections_are_not() {
    let mut s = Session::new(templates::portal_frame_2d(2, 6.0, 2, 3.5));
    let frames: Vec<FrameId> = s.model.frames.ids().collect();
    s.selection.frames = frames[..3].iter().copied().collect();
    let objects = s.selection.objects();
    let name = s.next_group_name();
    assert_eq!(name, "G1");
    let c = s.create_group(&name, &objects).unwrap().unwrap();
    assert!(c.description.starts_with("Created group G1"), "{}", c.description);
    let g = s.model.groups.find("G1").unwrap();
    assert_eq!(s.model.groups[g].objects.frames.len(), 3);
    // Names are unique and non-empty.
    assert!(s.create_group("G1", &objects).is_err());
    assert!(s.create_group("  ", &objects).is_err());
    assert!(s.rename_group(g, "COLUMNS").unwrap().is_some());
    assert!(s.set_group_color(g, [1, 2, 3]).unwrap().is_some());
    // Adding what is there already is refused; new objects are added.
    assert!(s.add_selection_to_group(g).is_err());
    s.selection.clear();
    s.selection.frames.insert(frames[5]);
    s.add_selection_to_group(g).unwrap();
    assert_eq!(s.model.groups[g].objects.frames.len(), 4);
    s.remove_from_group(g, &ObjectSet { frames: [frames[0]].into(), ..Default::default() }).unwrap();
    assert_eq!(s.model.groups[g].objects.frames.len(), 3);
    let steps = s.history().descriptions.len();

    // Selecting by group changes no history.
    s.selection.clear();
    assert_eq!(s.select_group(g, SelectMode::Replace), 3);
    assert_eq!(s.select_objects(&ObjectSet { joints: s.model.joints.ids().take(2).collect(), ..Default::default() }, SelectMode::Add), 5);
    assert_eq!(s.select_group(g, SelectMode::Remove), 2);
    let col = s.model.sections.find("COL").unwrap();
    s.select_by_rule(&SelectionRule::one(FRAMES, Condition::Section(col)), SelectMode::Replace);
    assert_eq!(s.selection.frames.len(), 6);
    assert_eq!(s.history().descriptions.len(), steps);

    // Undo walks back through the group edits one by one.
    s.undo();
    assert_eq!(s.model.groups[g].objects.frames.len(), 4);
    s.undo();
    assert_eq!((s.model.groups[g].objects.frames.len(), s.model.groups[g].color), (3, [1, 2, 3]));
    s.undo();
    assert_eq!((s.model.groups[g].name.as_str(), s.model.groups[g].color), ("COLUMNS", GROUP_COLORS[0]));
    s.undo();
    assert_eq!(s.model.groups[g].name, "G1");
    s.undo();
    assert!(s.model.groups.is_empty());
    s.redo();
    assert_eq!(s.model.groups.len(), 1);

    // Deleting groups keeps their objects.
    let g = s.model.groups.first_id().unwrap();
    s.delete_groups(&[g]).unwrap();
    assert!(s.model.groups.is_empty());
    assert_eq!(s.model.frames.len(), frames.len());
}

#[test]
fn group_edits_keep_the_analysis_results() {
    let mut s = Session::new(templates::with_legacy_test_combinations(templates::portal_frame_2d(2, 6.0, 2, 3.5)));
    s.analyze().unwrap();
    let frames: Vec<FrameId> = s.model.frames.ids().collect();
    let c = s.create_group("G1", &ObjectSet { frames: [frames[0]].into(), ..Default::default() }).unwrap().unwrap();
    assert!(!c.results_cleared);
    let g = s.model.groups.find("G1").unwrap();
    s.add_to_group(g, &ObjectSet { frames: [frames[1]].into(), ..Default::default() }).unwrap();
    s.set_group_color(g, [9, 9, 9]).unwrap();
    let mut rule = SelectionRule::one(FRAMES, Condition::InGroup(g));
    rule.name = "IN G1".into();
    s.save_selection_rule(None, &rule).unwrap();
    assert!(s.results.is_some());
    // Undo and redo between states that differ only in groups keep them too.
    s.undo();
    s.undo();
    s.redo();
    assert!(s.results.is_some());
    // A model change still clears them.
    s.edit("Moved", |m| {
        let j = m.joints.ids().last().unwrap();
        m.joints[j].position[0] += 0.5;
    });
    assert!(s.results.is_none());
}

#[test]
fn deleting_objects_removes_them_from_groups() {
    let mut s = verification("building.ksm");
    let col = s.model.sections.find("COL").unwrap();
    let cols = s.evaluate_rule(&SelectionRule::one(FRAMES, Condition::Section(col)));
    s.create_group("COLS", &cols).unwrap();
    let g = s.model.groups.find("COLS").unwrap();
    // Delete the first-storey columns through the selection.
    s.select_by_rule(&SelectionRule::new("", FRAMES, vec![and(Condition::Section(col)), and(Condition::Storeys { from: 1, to: 1 })]), SelectMode::Replace);
    assert_eq!(s.selection.frames.len(), 16);
    s.delete_selection().unwrap();
    assert_eq!(s.model.groups[g].objects.frames.len(), 64);
    assert!(s.model.groups[g].objects.all_exist(&s.model));
    // A rule on the group follows.
    assert_eq!(count(&s, FRAMES, vec![and(Condition::InGroup(g))]).1, 64);
    s.undo();
    assert_eq!(s.model.groups[g].objects.frames.len(), 80);
}

#[test]
fn saved_selections_are_undoable_and_evaluated_live() {
    let mut s = verification("building.ksm");
    let beam = s.model.sections.find("BEAM").unwrap();
    let rule = SelectionRule::new("Roof beams", FRAMES, vec![and(Condition::Section(beam)), and(Condition::Storeys { from: 5, to: 5 })]);
    s.save_selection_rule(None, &rule).unwrap();
    let id = s.model.selection_rules.find("Roof beams").unwrap();
    assert_eq!(s.saved_selection_objects(id).frames.len(), 24);
    assert!(s.save_selection_rule(None, &rule).is_err(), "names are unique");
    // Changing the model changes what the rule picks.
    let some: BTreeSet<FrameId> = s.saved_selection_objects(id).frames.into_iter().take(4).collect();
    s.edit("Deleted beams", |m| m.delete_frames(&some));
    assert_eq!(s.saved_selection_objects(id).frames.len(), 20);
    // Replacing and deleting are undo steps.
    let mut changed = rule.clone();
    changed.conditions.pop();
    s.save_selection_rule(Some(id), &changed).unwrap();
    assert_eq!(s.saved_selection_objects(id).frames.len(), 120 - 4);
    s.undo();
    assert_eq!(s.saved_selection_objects(id).frames.len(), 20);
    s.delete_selection_rules(&[id]).unwrap();
    assert!(s.model.selection_rules.is_empty());
    s.undo();
    assert_eq!(s.model.selection_rules.len(), 1);
}

#[test]
fn locked_groups_refuse_edits_of_their_objects() {
    let mut s = Session::new(templates::with_legacy_test_combinations(templates::portal_frame_2d(2, 6.0, 2, 3.5)));
    let col = s.model.sections.find("COL").unwrap();
    let cols = s.evaluate_rule(&SelectionRule::one(FRAMES, Condition::Section(col)));
    s.create_group("COLS", &cols).unwrap();
    let g = s.model.groups.find("COLS").unwrap();
    s.analyze().unwrap();
    let c = s.set_group_locked(g, true).unwrap().unwrap();
    assert_eq!(c.description, "Locked group COLS");
    assert!(s.results.is_some(), "locking keeps the results");
    let steps = s.history().descriptions.len();

    // Deleting a locked column through the selection is refused, with the group named.
    let first = *cols.frames.iter().next().unwrap();
    s.selection.frames = [first].into();
    assert!(s.delete_selection().is_none());
    assert!(s.model.frames.contains(first));
    let v = s.take_lock_refusal().expect("refused");
    assert_eq!(v.group, g);
    assert!(v.message.contains("group COLS is locked"), "{}", v.message);
    assert!(s.take_lock_refusal().is_none(), "read once");
    // A named command refused this way changes nothing either.
    let beam = s.model.sections.find("BEAM").unwrap();
    assert!(s.assign_frame_section(&cols.frames, beam).is_none());
    assert!(s.take_lock_refusal().is_some());
    // Moving a column's joint would move the column.
    let top = s.model.frames[first].joint_j;
    assert!(s.edit("Move", |m| m.joints[top].position[0] += 1.0).is_none());
    assert!(s.take_lock_refusal().is_some());
    assert_eq!(s.history().descriptions.len(), steps, "no undo step");
    assert!(s.results.is_some(), "a refused edit keeps the results");

    // Other objects and the column's joints' supports stay editable.
    let beams: BTreeSet<FrameId> = s.model.frames.ids().filter(|f| !cols.frames.contains(f)).collect();
    assert!(s.assign_frame_section(&beams, col).is_some());
    assert!(s.assign_restraint(&BTreeSet::from([top]), [true; 6], "fixed").is_some());
    assert!(s.take_lock_refusal().is_none());

    // Unlocked again, the edit goes through.
    s.set_group_locked(g, false).unwrap();
    s.selection.frames = [first].into();
    assert!(s.delete_selection().is_some());
    assert!(!s.model.frames.contains(first));
}

#[test]
fn drawn_objects_join_the_current_group_in_the_same_step() {
    let mut s = Session::new(templates::portal_frame_2d(1, 6.0, 1, 3.0));
    s.create_group("NEW", &ObjectSet::default()).unwrap();
    let g = s.model.groups.find("NEW").unwrap();
    assert!(s.set_current_group(Some(GroupId(999))).is_err());
    s.set_current_group(Some(g)).unwrap();
    assert_eq!(s.current_group(), Some(g));
    let mark = s.object_mark();
    let section = s.model.sections.first_id().unwrap();
    s.edit("Drew frame", |m| {
        let a = m.joints.insert(Joint::new("N1", [0.0, 3.0, 0.0]));
        let b = m.joints.insert(Joint::new("N2", [6.0, 3.0, 0.0]));
        m.frames.insert(Frame::new("F9", a, b, section));
    })
    .unwrap();
    let steps = s.history().descriptions.len();
    let c = s.join_current_group(&mark).unwrap();
    assert_eq!(c.description, "Drew frame (to group NEW)");
    assert_eq!(s.history().descriptions.len(), steps, "joined in the drawing's step");
    assert_eq!(s.model.groups[g].objects.summary(), "2 joints, 1 frame");
    // Undo removes the frame and its membership together.
    s.undo();
    assert!(s.model.groups[g].objects.is_empty());
    // Without new objects or a current group nothing happens.
    let now = s.object_mark();
    assert!(s.join_current_group(&now).is_none());
    s.delete_groups(&[g]).unwrap();
    assert_eq!(s.current_group(), None, "a deleted group is no longer current");
}

#[test]
fn locked_flag_round_trips_through_the_model_file() {
    let mut s = Session::new(templates::portal_frame_2d(1, 6.0, 1, 3.0));
    let frames: BTreeSet<FrameId> = s.model.frames.ids().take(1).collect();
    s.create_group("L", &ObjectSet { frames, ..Default::default() }).unwrap();
    s.create_group("U", &ObjectSet::default()).unwrap();
    let g = s.model.groups.find("L").unwrap();
    s.set_group_locked(g, true).unwrap();
    let text = s.to_document_string().unwrap();
    assert_eq!(text.matches("\"locked\"").count(), 1, "only the locked group writes the flag");
    let back = Session::from_document_str(&text).unwrap();
    let lg = back.model.groups.find("L").unwrap();
    assert!(back.model.groups[lg].locked);
    assert!(!back.model.groups[back.model.groups.find("U").unwrap()].locked);
}
