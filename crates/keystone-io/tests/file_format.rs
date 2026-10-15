//! The model file format must stay stable.
//!
//! `fixtures/format_v1.ksm` is the reference for the current format: building
//! the fixture model must serialise to it byte for byte, and reading and
//! writing it must reproduce it. After an intentional format change (e.g. a new
//! option with a serde default) re-record it with
//! `KEYSTONE_BLESS=1 cargo test -p keystone-io --test file_format` and review the diff.
//!
//! `fixtures/format_v1_legacy.ksm` was written before analysis-time frame
//! meshing (beams were split by area division, no `auto_mesh_frames` option).
//! Files like it must keep loading, with new options taking their defaults.

use keystone_core::templates::slab_building;
use keystone_core::*;
use std::collections::BTreeSet;

const FIXTURE_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/format_v1.ksm");
const LEGACY: &str = include_str!("fixtures/format_v1_legacy.ksm");

/// A small model touching every container: arenas with gaps left by
/// deletions, and every kind of load list.
fn fixture_model() -> Model {
    let mut m = slab_building(1, 6.0, 1, 5.0, 1, 3.0, 2);
    let dead = m.patterns.find("DEAD").unwrap();
    let live = m.patterns.find("LIVE").unwrap();
    // Leave holes in the joint, frame and area id sequences.
    let first_area = m.areas.first_id().unwrap();
    m.delete_areas(&BTreeSet::from([first_area]));
    let last_frame = m.frames.ids().last().unwrap();
    m.delete_frames(&BTreeSet::from([last_frame]));
    let free = m.add_joint([10.0, 10.0, 10.0]);
    let free2 = m.add_joint([11.0, 10.0, 10.0]);
    m.delete_joints(&BTreeSet::from([free]));
    let base = m.joints.first_id().unwrap();
    let top = m.joints.ids().last().unwrap();
    m.add_joint_load(dead, top, [1.0, 0.0, -2.5, 0.0, 0.0, 0.125]);
    m.add_joint_load(live, free2, [0.0, 3.0, 0.0, 0.0, 0.0, 0.0]);
    m.joint_displacements.push(JointDisplacement {
        pattern: dead,
        joint: base,
        values: [0.0, 0.0, -0.01, 0.0, 0.0, 0.0],
    });
    let beam = m.frames.ids().nth(1).unwrap();
    m.add_frame_load(live, beam, FrameLoadKind::uniform(LoadDirection::Gravity, 4.0e3));
    m.add_frame_load(dead, beam, FrameLoadKind::Point { direction: LoadDirection::Local2, at: 0.25, value: -1.5e3 });
    m.add_frame_load(dead, beam, FrameLoadKind::Temperature { delta: 12.0 });
    m.time_functions.insert(TimeFunction {
        name: "PULSE".into(),
        kind: TimeFunctionKind::Table { dt: 0.01, values: vec![0.0, 0.5, 1.0, 0.25, 0.0] },
    });
    let sections: Vec<SectionId> = m.sections.ids().collect();
    let list = m.section_lists.insert(SectionList { name: "BEAMS".into(), sections });
    m.frames[beam].auto_select = Some(list);
    m
}

#[test]
fn file_format_is_unchanged() {
    let written = keystone_io::to_string(&fixture_model()).unwrap();
    if std::env::var_os("KEYSTONE_BLESS").is_some() {
        std::fs::write(FIXTURE_PATH, &written).unwrap();
    }
    let fixture = std::fs::read_to_string(FIXTURE_PATH).unwrap();
    assert_eq!(written, fixture, "a freshly built model no longer serialises to the reference file");
    let read = keystone_io::from_str(&fixture).unwrap();
    assert_eq!(read, fixture_model());
    assert_eq!(keystone_io::to_string(&read).unwrap(), fixture, "reading and writing changed the reference file");
}

#[test]
fn legacy_files_still_load() {
    let model = keystone_io::from_str(LEGACY).expect("a file from the previous format version must load");
    assert!(model.options.auto_mesh_frames, "new options take their defaults");
    assert!(!model.frames.is_empty() && !model.areas.is_empty());
    // Old files store beams already split at slab mesh lines; they still analyse.
    keystone_solver::analyze(&model).expect("legacy model analyses");
    // Reading and writing a legacy file only adds the new defaulted options.
    let rewritten = keystone_io::from_str(&keystone_io::to_string(&model).unwrap()).unwrap();
    assert_eq!(rewritten, model);
}
