//! The model file format must not change when the in-memory containers do.
//!
//! `fixtures/format_v1.ksm` was written by the implementation that stored
//! arenas in `BTreeMap`s and loads in `Vec`s. Reading it and writing it back
//! must reproduce it byte for byte, and building the same model from scratch
//! must serialise to the same text.

use keystone_core::templates::slab_building;
use keystone_core::*;
use std::collections::BTreeSet;

const FIXTURE: &str = include_str!("fixtures/format_v1.ksm");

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
    m
}

#[test]
fn file_format_is_unchanged() {
    let written = keystone_io::to_string(&fixture_model()).unwrap();
    assert_eq!(written, FIXTURE, "a freshly built model no longer serialises to the reference file");
    let read = keystone_io::from_str(FIXTURE).unwrap();
    assert_eq!(read, fixture_model());
    assert_eq!(keystone_io::to_string(&read).unwrap(), FIXTURE, "reading and writing changed the reference file");
}
