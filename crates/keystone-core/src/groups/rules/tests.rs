use super::*;
use crate::templates;

/// Portal frame: 3 bays of 6 m, 4 storeys of 3.5 m (16 columns, 12 beams,
/// 20 joints of which 4 are supported).
fn portal() -> Model {
    templates::portal_frame_2d(3, 6.0, 4, 3.5)
}

fn frames(kinds: &[ObjectKind], conditions: Vec<RuleCondition>, m: &Model) -> ObjectSet {
    SelectionRule::new("", kinds, conditions).evaluate(m, &RuleContext::default())
}

const F: &[ObjectKind] = &[ObjectKind::Frame];
const J: &[ObjectKind] = &[ObjectKind::Joint];

#[test]
fn wildcards() {
    assert!(label_matches("B*", "b12"));
    assert!(label_matches("*", ""));
    assert!(label_matches("1?", "12"));
    assert!(!label_matches("1?", "1"));
    assert!(!label_matches("1?", "123"));
    assert!(label_matches("*2*3", "1x2yy3"));
    assert!(!label_matches("*2*3", "1x2yy4"));
    assert!(label_matches("C1, B*", "B7"));
    assert!(label_matches("C1 B*", "c1"));
    assert!(!label_matches("", "anything"));
    assert!(label_matches("a*b*c", "aXbYbZc"));
    assert!(!label_matches("a*b*c", "aXcYb"));
}

#[test]
fn all_of_type_and_properties() {
    let m = portal();
    let all = SelectionRule::all_of(&[ObjectKind::Joint, ObjectKind::Frame]).evaluate(&m, &RuleContext::default());
    assert_eq!((all.joints.len(), all.frames.len()), (20, 28));
    let col = m.sections.find("COL").unwrap();
    let beam = m.sections.find("BEAM").unwrap();
    assert_eq!(frames(F, vec![RuleCondition::and(Condition::Section(col))], &m).frames.len(), 16);
    assert_eq!(frames(F, vec![RuleCondition::and(Condition::Section(beam))], &m).frames.len(), 12);
    // Orientation agrees with the sections of the template.
    let vertical = frames(F, vec![RuleCondition::and(Condition::Orientation(Orientation::Vertical))], &m);
    assert_eq!(vertical, frames(F, vec![RuleCondition::and(Condition::Section(col))], &m));
    assert!(frames(F, vec![RuleCondition::and(Condition::Orientation(Orientation::Inclined))], &m).is_empty());
    // A section condition never matches joints, even negated.
    let r = frames(&[ObjectKind::Joint, ObjectKind::Frame], vec![RuleCondition::and(Condition::Section(col)).negated()], &m);
    assert_eq!((r.joints.len(), r.frames.len()), (0, 12));
    // Supports.
    assert_eq!(frames(J, vec![RuleCondition::and(Condition::Support(SupportKind::Any))], &m).joints.len(), 4);
    assert_eq!(frames(J, vec![RuleCondition::and(Condition::Support(SupportKind::None))], &m).joints.len(), 16);
}

#[test]
fn and_binds_tighter_than_or() {
    let m = portal();
    let col = m.sections.find("COL").unwrap();
    let beam = m.sections.find("BEAM").unwrap();
    let low = Condition::Elevation { min: None, max: Some(3.5) };
    // Columns of storey 1 (4) or all beams (12).
    let r = frames(
        F,
        vec![RuleCondition::and(Condition::Section(col)), RuleCondition::and(low.clone()), RuleCondition::or(Condition::Section(beam))],
        &m,
    );
    assert_eq!(r.frames.len(), 16);
    // Columns and (storey 1 or beams): just the 4 columns of storey 1.
    let r = frames(F, vec![RuleCondition::and(low.clone()), RuleCondition::and(Condition::Section(col))], &m);
    assert_eq!(r.frames.len(), 4);
    // Not low: everything above the first floor level (16 - 4 columns + 12 - 3 beams? no:
    // beams at Z = 3.5 are within "Z <= 3.5" as well).
    let r = frames(F, vec![RuleCondition::and(low).negated()], &m);
    assert_eq!(r.frames.len(), 28 - 4 - 3);
}

#[test]
fn geometry_conditions() {
    let m = portal();
    // Lengths: columns 3.5 m, beams 6 m.
    assert_eq!(frames(F, vec![RuleCondition::and(Condition::Length { min: Some(5.0), max: None })], &m).frames.len(), 12);
    assert_eq!(frames(F, vec![RuleCondition::and(Condition::Length { min: None, max: Some(3.5) })], &m).frames.len(), 16);
    // Storey 2: the beams at Z = 7 and the columns from 3.5 to 7; its joints at Z = 7.
    let s2 = SelectionRule::one(&[ObjectKind::Joint, ObjectKind::Frame], Condition::Storeys { from: 2, to: 2 }).evaluate(&m, &RuleContext::default());
    assert_eq!((s2.joints.len(), s2.frames.len()), (4, 4 + 3));
    let s12 = frames(F, vec![RuleCondition::and(Condition::Storeys { from: 1, to: 2 })], &m);
    assert_eq!(s12.frames.len(), 14);
    // Base storey: joints at Z = 0, no frames.
    let base = SelectionRule::one(&[ObjectKind::Joint, ObjectKind::Frame], Condition::Storeys { from: 0, to: 0 }).evaluate(&m, &RuleContext::default());
    assert_eq!((base.joints.len(), base.frames.len()), (4, 0));
    // Box around the first bay, all storeys: 2 columns per storey and the beams of that bay.
    let bay = Condition::InBox { min: [-0.1, -1.0, -0.1], max: [6.1, 1.0, 14.1], touching: false };
    assert_eq!(frames(F, vec![RuleCondition::and(bay)], &m).frames.len(), 8 + 4);
    // Touching: also the beams of the second bay that start on the line X = 6.
    let touch = Condition::InBox { min: [-0.1, -1.0, -0.1], max: [6.1, 1.0, 14.1], touching: true };
    assert_eq!(frames(F, vec![RuleCondition::and(touch)], &m).frames.len(), 8 + 4 + 4);
    // Plane X = 6: the column line (4 columns, 5 joints).
    let plane = Condition::InPlane { point: [6.0, 0.0, 0.0], normal: [1.0, 0.0, 0.0], tolerance: 0.0 };
    let r = SelectionRule::one(&[ObjectKind::Joint, ObjectKind::Frame], plane).evaluate(&m, &RuleContext::default());
    assert_eq!((r.joints.len(), r.frames.len()), (5, 4));
    // The whole frame lies in Y = 0.
    let plane = Condition::InPlane { point: [0.0; 3], normal: [0.0, 2.0, 0.0], tolerance: 0.0 };
    assert_eq!(frames(F, vec![RuleCondition::and(plane)], &m).frames.len(), 28);
}

#[test]
fn labels_groups_and_loads() {
    let mut m = portal();
    // Names are numbers: 1..9 are nine frames, 1? another ten.
    assert_eq!(frames(F, vec![RuleCondition::and(Condition::Label("?".into()))], &m).frames.len(), 9);
    assert_eq!(frames(F, vec![RuleCondition::and(Condition::Label("1?, 2?".into()))], &m).frames.len(), 19);
    let some: Vec<FrameId> = m.frames.ids().take(5).collect();
    let g = m.add_group("G", &ObjectSet { frames: some.iter().copied().collect(), ..Default::default() });
    let in_g = frames(F, vec![RuleCondition::and(Condition::InGroup(g))], &m);
    assert_eq!(in_g.frames, some.iter().copied().collect());
    assert_eq!(frames(F, vec![RuleCondition::and(Condition::InGroup(g)).negated()], &m).frames.len(), 23);
    // A deleted group matches nothing.
    assert!(frames(F, vec![RuleCondition::and(Condition::InGroup(GroupId(99)))], &m).is_empty());
    // Loads: the template loads every beam with DEAD and LIVE.
    let dead = m.patterns.find("DEAD").unwrap();
    let wind = m.patterns.find("WIND");
    let loaded = frames(F, vec![RuleCondition::and(Condition::HasLoad(Some(dead)))], &m);
    let any = frames(F, vec![RuleCondition::and(Condition::HasLoad(None))], &m);
    let with_loads: BTreeSet<FrameId> = m.frame_loads.iter().filter(|l| l.pattern == dead).map(|l| l.frame).collect();
    assert_eq!(loaded.frames, with_loads);
    assert!(any.frames.is_superset(&loaded.frames));
    if let Some(w) = wind {
        let jw: BTreeSet<JointId> = m.joint_loads.iter().filter(|l| l.pattern == w).map(|l| l.joint).collect();
        assert_eq!(frames(J, vec![RuleCondition::and(Condition::HasLoad(Some(w)))], &m).joints, jw);
    }
}

#[test]
fn design_conditions_use_the_context() {
    let m = portal();
    let ids: Vec<FrameId> = m.frames.ids().collect();
    let over = Condition::DesignStatus(DesignStatus::Overstressed);
    // Without design results the design conditions match nothing.
    assert!(frames(F, vec![RuleCondition::and(over.clone())], &m).is_empty());
    let mut design = BTreeMap::new();
    for (k, &f) in ids.iter().enumerate() {
        let ratio = k as f64 / 10.0;
        let status = if ratio > 1.0 { DesignStatus::Overstressed } else { DesignStatus::Passed };
        design.insert(f, DesignInfo { status, ratio: Some(ratio) });
    }
    let ctx = RuleContext { design: Some(&design) };
    let r = SelectionRule::one(F, over).evaluate(&m, &ctx);
    assert_eq!(r.frames.len(), ids.len() - 11);
    let r = SelectionRule::one(F, Condition::DesignRatio { min: Some(0.5), max: Some(0.9) }).evaluate(&m, &ctx);
    assert_eq!(r.frames.len(), 5);
}

#[test]
fn describe_reads_like_the_rule() {
    let m = portal();
    let col = m.sections.find("COL").unwrap();
    let r = SelectionRule::new(
        "R",
        F,
        vec![
            RuleCondition::and(Condition::Section(col)),
            RuleCondition::and(Condition::Length { min: Some(3.0), max: None }),
            RuleCondition::or(Condition::Label("B*".into())).negated(),
        ],
    );
    assert_eq!(r.describe(&m), "Frames where section = COL and length >= 3 m or not label like \"B*\"");
    assert_eq!(SelectionRule::all_of(J).describe(&m), "All joints");
    // Round trip through JSON.
    let json = serde_json::to_string(&r).unwrap();
    assert_eq!(serde_json::from_str::<SelectionRule>(&json).unwrap(), r);
    assert!(json.contains("\"join\":\"or\"") && json.contains("\"negate\":true"), "{json}");
}

#[test]
fn areas_by_orientation_and_shell_section() {
    let m = templates::slab_building(2, 6.0, 1, 5.0, 2, 3.0, 2);
    let n = m.areas.len();
    assert!(n > 0);
    let slab = m.shell_sections.first_id().unwrap();
    let a = &[ObjectKind::Area];
    let r = SelectionRule::one(a, Condition::ShellSection(slab)).evaluate(&m, &RuleContext::default());
    assert_eq!(r.areas.len(), n);
    let r = SelectionRule::one(a, Condition::Orientation(Orientation::Horizontal)).evaluate(&m, &RuleContext::default());
    assert_eq!(r.areas.len(), n, "slabs are horizontal");
    let mat = m.shell_sections[slab].material;
    let r = SelectionRule::one(a, Condition::Material(mat)).evaluate(&m, &RuleContext::default());
    assert_eq!(r.areas.len(), n);
}
