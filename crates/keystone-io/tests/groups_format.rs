//! Groups and saved rule-based selections are an additive part of the `.ksm`
//! format: saved with the model when present, absent (and the file
//! unchanged) otherwise.

use keystone_core::groups::*;
use keystone_core::templates::slab_building;
use keystone_core::*;
use std::collections::BTreeSet;

const FIXTURE: &str = include_str!("fixtures/format_v1.ksm");

#[test]
fn files_without_groups_are_unchanged() {
    let m = keystone_io::from_str(FIXTURE).unwrap();
    assert!(m.groups.is_empty() && m.selection_rules.is_empty());
    let text = keystone_io::to_string(&m).unwrap();
    assert!(!text.contains("\"groups\"") && !text.contains("\"selection_rules\""));
}

#[test]
fn groups_and_rules_round_trip() {
    let mut m = slab_building(2, 6.0, 1, 5.0, 2, 3.0, 2);
    let frames: Vec<FrameId> = m.frames.ids().take(4).collect();
    let set = m.member_sets.insert(MemberSet { name: "MS1".into(), frames: frames[..2].to_vec() });
    let objects = ObjectSet {
        joints: m.joints.ids().take(3).collect(),
        frames: frames[2..].iter().copied().collect(),
        areas: m.areas.ids().take(2).collect(),
        load_areas: BTreeSet::new(),
        member_sets: BTreeSet::from([set]),
        openings: BTreeSet::new(),
    };
    let g = m.add_group("CORE WALL", &objects);
    m.groups[g].color = [12, 34, 56];
    let empty = m.add_group("EMPTY", &ObjectSet::default());
    let col = m.sections.find("COL").unwrap();
    let dead = m.patterns.find("DEAD").unwrap();
    m.selection_rules.insert(SelectionRule::new(
        "Heavy columns",
        &[ObjectKind::Frame, ObjectKind::Joint],
        vec![
            RuleCondition::and(Condition::Section(col)),
            RuleCondition::and(Condition::Storeys { from: 1, to: 2 }),
            RuleCondition::or(Condition::InGroup(g)).negated(),
            RuleCondition::and(Condition::InBox { min: [0.0; 3], max: [6.0, 5.0, 3.0], touching: true }),
            RuleCondition::or(Condition::HasLoad(Some(dead))),
            RuleCondition::or(Condition::Support(SupportKind::Pinned)),
            RuleCondition::or(Condition::DesignRatio { min: Some(0.9), max: None }),
            RuleCondition::or(Condition::Label("C1*, B?".into())),
            RuleCondition::or(Condition::InPlane { point: [0.0; 3], normal: [0.0, 1.0, 0.0], tolerance: 0.01 }),
            RuleCondition::or(Condition::Orientation(Orientation::Inclined)),
        ],
    ));
    let text = keystone_io::to_string(&m).unwrap();
    assert!(text.contains("\"CORE WALL\"") && text.contains("\"selection_rules\""));
    let back = keystone_io::from_str(&text).unwrap();
    assert_eq!(back, m);
    assert_eq!(back.groups[g].objects, objects);
    assert!(back.groups[empty].objects.is_empty());
    // Writing again gives the same text.
    assert_eq!(keystone_io::to_string(&back).unwrap(), text);
}
