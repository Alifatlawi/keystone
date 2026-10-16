//! The model file format must stay stable.
//!
//! `fixtures/format_v1.ksm` is the reference for the current format: building
//! the fixture model must serialise to it byte for byte, and reading and
//! writing it must reproduce it. After an intentional format change (e.g. a new
//! option with a serde default) re-record it with
//! `KEYSTONE_BLESS=1 cargo test -p keystone-io --test file_format` and review the diff.
//!
//! The fixture also carries a `design` section (design settings with
//! per-member overwrites and chosen combinations); files without one load
//! with default settings.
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
    // The fixed combinations of the templates before T-E (see legacy_test_combinations).
    keystone_core::templates::legacy_test_combinations(&mut m);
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
    // A member set over two frames (beams and columns meeting at a joint are
    // not checked for continuity when stored).
    let set_frames: Vec<FrameId> = m.frames.ids().take(2).collect();
    m.member_sets.insert(MemberSet { name: "MS1".into(), frames: set_frames });
    m
}

/// Design settings touching every part: codes, defaults, overwrites per code and combinations.
fn fixture_design(m: &Model) -> keystone_design::DesignSettings {
    use keystone_design::concrete::aci318::{ColumnLayout, ConcreteDesignParams};
    use keystone_design::steel::en1993::Ec3Params;
    use keystone_design::{DesignSettings, SteelCodeChoice, SteelDesignParams};
    let mut d = DesignSettings::default();
    d.set_steel_choice(SteelCodeChoice::AiscAsd);
    let frames: Vec<FrameId> = m.frames.ids().collect();
    d.steel.overrides.insert(frames[0], SteelDesignParams { k33: 1.2, unbraced_length_ratio_ltb: 0.5, cb: Some(1.14), ..d.steel.defaults });
    d.steel.ec3.defaults.gamma_m1 = 1.1;
    d.steel.ec3.overrides.insert(frames[1], Ec3Params { c1: Some(1.35), ..Default::default() });
    d.concrete.overrides.insert(
        frames[0],
        ConcreteDesignParams { column_layout: Some(ColumnLayout::Rectangular { bars_along_3: 3, bars_along_2: 4 }), ..Default::default() },
    );
    d.steel_combos = Some(m.combos.ids().take(1).map(ResultSource::Combo).collect());
    d.service.deflection = Some(keystone_design::common::serviceability::settings::DeflectionInputs {
        live_divisor: 480.0,
        sources: m
            .combos
            .ids()
            .take(1)
            .map(|c| {
                (
                    ResultSource::Combo(c),
                    Some(keystone_design::common::serviceability::DeflectionKind::Total),
                )
            })
            .collect(),
        ..Default::default()
    });
    d.service.drift = Some(keystone_design::common::serviceability::settings::DriftInputs {
        seismic: true,
        sources: m
            .combos
            .ids()
            .take(1)
            .map(|c| (ResultSource::Combo(c), true))
            .collect(),
        ..Default::default()
    });
    d
}

#[test]
fn file_format_is_unchanged() {
    let model = fixture_model();
    let written = keystone_io::document_to_string(&model, &fixture_design(&model)).unwrap();
    if std::env::var_os("KEYSTONE_BLESS").is_some() {
        std::fs::write(FIXTURE_PATH, &written).unwrap();
    }
    let fixture = std::fs::read_to_string(FIXTURE_PATH).unwrap();
    assert_eq!(written, fixture, "a freshly built model no longer serialises to the reference file");
    let read = keystone_io::document_from_str(&fixture).unwrap();
    assert_eq!(read.model, model);
    assert_eq!(read.design, fixture_design(&model));
    assert_eq!(keystone_io::document_to_string(&read.model, &read.design).unwrap(), fixture, "reading and writing changed the reference file");
}

#[test]
fn legacy_files_still_load() {
    let doc = keystone_io::document_from_str(LEGACY).expect("a file from the previous format version must load");
    assert!(doc.design.is_default(), "files without a design section get default design settings");
    let model = doc.model;
    assert!(model.options.auto_mesh_frames, "new options take their defaults");
    assert!(model.member_sets.is_empty(), "no member sets in old files");
    assert!(!model.frames.is_empty() && !model.areas.is_empty());
    // Old files store beams already split at slab mesh lines; they still analyse.
    keystone_solver::analyze(&model).expect("legacy model analyses");
    // Reading and writing a legacy file only adds the new defaulted options.
    let rewritten = keystone_io::from_str(&keystone_io::to_string(&model).unwrap()).unwrap();
    assert_eq!(rewritten, model);
}

#[test]
fn polygon_areas_and_openings_round_trip() {
    // A polygon area (meshed) with an opening, and an opening across two
    // areas: written as an `openings` arena, read back identical; files
    // without openings (the reference file) do not mention them.
    let mut m = slab_building(1, 6.0, 1, 5.0, 1, 3.0, 2);
    let ss = m.shell_sections.ids().next().unwrap();
    let tol = m.merge_tolerance();
    let l: Vec<JointId> = [[10.0, 0.0], [16.0, 0.0], [16.0, 3.0], [13.0, 3.0], [13.0, 6.0], [10.0, 6.0]]
        .iter()
        .map(|p| m.joint_at_or_add([p[0], p[1], 3.0], tol))
        .collect();
    let a = m.add_area(l, ss);
    m.areas[a].mesh = Some(AreaMesh::new(MeshMethod::Auto { size: 0.5 }));
    let o: Vec<JointId> = [[11.0, 1.0], [12.0, 1.0], [12.0, 2.0], [11.0, 2.0]].iter().map(|p| m.joint_at_or_add([p[0], p[1], 3.0], tol)).collect();
    m.add_opening(o);
    let text = keystone_io::to_string(&m).unwrap();
    assert!(text.contains("\"openings\""));
    let back = keystone_io::from_str(&text).unwrap();
    assert_eq!(back, m);
    assert_eq!(back.area_openings(a).len(), 1);
    assert_eq!(keystone_io::to_string(&back).unwrap(), text);
    assert!(!std::fs::read_to_string(FIXTURE_PATH).unwrap().contains("openings"));
}

#[test]
fn tube_corner_radius_round_trips() {
    // Square corners write no `corner_radius` (files stay as before) and old
    // files without it read as square; a rounded tube keeps its radius.
    let mut m = Model::new("tubes");
    let steel = m.materials.insert(Material::steel("S355", 355.0e6, 490.0e6));
    let tube = |r: f64| SectionShape::Tube {
        depth: 0.2,
        width: 0.1,
        flange_thickness: 0.008,
        web_thickness: 0.008,
        corner_radius: r,
    };
    let square = m.sections.insert(FrameSection::new("SQ", steel, tube(0.0)));
    let round = m.sections.insert(FrameSection::new("RD", steel, tube(0.016)));
    let text = keystone_io::to_string(&m).unwrap();
    assert_eq!(text.matches("corner_radius").count(), 1, "{text}");
    let back = keystone_io::from_str(&text).unwrap();
    assert_eq!(back, m);
    assert_eq!(back.sections[square].shape, tube(0.0));
    assert_eq!(back.sections[round].shape, tube(0.016));
    assert!(back.sections[round].properties().area < back.sections[square].properties().area);
    // Removing the field from the file gives square corners again.
    let old = text.replace(",\n              \"corner_radius\": 0.016", "");
    assert_ne!(old, text);
    let back = keystone_io::from_str(&old).unwrap();
    assert_eq!(back.sections[round].shape, tube(0.0));
    // The reference file has no corner radius, so it is written as before.
    assert!(!std::fs::read_to_string(FIXTURE_PATH).unwrap().contains("corner_radius"));
}

#[test]
fn numbers_round_trip_to_the_last_bit() {
    // Every f64 reads back exactly as written (serde_json's float_roundtrip
    // parser; the default fast parser may be one bit off), so saving and
    // opening a model never changes it.
    let mut m = Model::new("bits");
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut value = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let v = f64::from_bits(x >> 2 | 0x3000_0000_0000_0000);
        if x % 2 == 0 { v } else { -v * 1.0e3 }
    };
    let mut joints = Vec::new();
    for _ in 0..2_000 {
        let p = [value(), value(), value()];
        joints.push(m.add_joint(p));
    }
    for j in [0.1 + 0.2, 1.0 / 3.0, 2.0f64.sqrt(), 1.0e-300, 123_456.789_012_345_67] {
        m.add_joint([j, -j, j * 7.0]);
    }
    let text = keystone_io::to_string(&m).unwrap();
    let back = keystone_io::from_str(&text).unwrap();
    for (a, b) in m.joints.values().zip(back.joints.values()) {
        assert_eq!(a.position.map(f64::to_bits), b.position.map(f64::to_bits), "{:?}", a.position);
    }
    assert_eq!(back, m);
}

#[test]
fn load_dialog_types_round_trip() {
    // T-F load types and options (point moments, temperature gradients,
    // absolute distances, projected length and area, linear and hydrostatic
    // area loads, joint loads in local axes) are written only when used: the
    // reference file has none of them, and a model with them reads back
    // identical.
    let fixture = std::fs::read_to_string(FIXTURE_PATH).unwrap();
    for key in ["absolute", "projected", "PointMoment", "TemperatureGradient", "Hydrostatic", "\"local\""] {
        assert!(!fixture.contains(key), "the reference file mentions {key}");
    }
    let mut m = slab_building(1, 6.0, 1, 5.0, 1, 3.0, 2);
    let dead = m.patterns.find("DEAD").unwrap();
    let beam = m.frames.ids().next().unwrap();
    let area = m.areas.ids().next().unwrap();
    let joint = m.joints.ids().last().unwrap();
    m.frame_loads.push(FrameLoad { absolute: true, ..FrameLoad::new(dead, beam, FrameLoadKind::PointMoment { direction: LoadDirection::Local3, at: 1.5, value: 2.0e3 }) });
    m.frame_loads.push(FrameLoad { projected: true, ..FrameLoad::new(dead, beam, FrameLoadKind::uniform(LoadDirection::Gravity, 1.0e3)) });
    m.add_frame_load(dead, beam, FrameLoadKind::TemperatureGradient { direction: LoadDirection::Local2, delta: 15.0 });
    m.area_loads.push(AreaLoad { projected: true, ..AreaLoad::new(dead, area, AreaLoadKind::Hydrostatic { direction: LoadDirection::Local3, level: 3.0, unit_weight: 9.81e3 }) });
    m.add_area_load(dead, area, AreaLoadKind::Linear { direction: LoadDirection::Gravity, points: [[0.0; 3], [6.0, 0.0, 0.0], [0.0, 5.0, 0.0]], values: [1.0, 2.0, 3.0] });
    m.joint_loads.push(JointLoad { local: true, ..JointLoad::new(dead, joint, [1.0, 2.0, 3.0, 0.0, 0.0, 0.0]) });
    let text = keystone_io::to_string(&m).unwrap();
    let read = keystone_io::from_str(&text).unwrap();
    assert_eq!(read, m);
    assert_eq!(keystone_io::to_string(&read).unwrap(), text);
}

#[test]
fn free_and_strain_loads_round_trip() {
    // Free loads and frame strain loads are written only when used: the
    // reference file reads back and writes out without them (no new keys),
    // and a model with every kind of them reads back identical.
    let fixture = std::fs::read_to_string(FIXTURE_PATH).unwrap();
    for key in ["free_loads", "Strain"] {
        assert!(!fixture.contains(key), "the reference file mentions {key}");
    }
    let old = keystone_io::from_str(&fixture).unwrap();
    assert!(old.free_loads.is_empty());
    assert!(!keystone_io::to_string(&old).unwrap().contains("free_loads"));
    let mut m = slab_building(1, 6.0, 1, 5.0, 1, 3.0, 2);
    let dead = m.patterns.find("DEAD").unwrap();
    let beam = m.frames.ids().next().unwrap();
    let area = m.areas.ids().next().unwrap();
    for (strain, value) in [(FrameStrain::Axial, 2.0e-4), (FrameStrain::Elongation, 0.003), (FrameStrain::Curvature2, 1.0e-3), (FrameStrain::Curvature3, -2.0e-3)] {
        m.add_frame_load(dead, beam, FrameLoadKind::Strain { strain, value });
    }
    m.free_loads.push(FreeLoad::new(dead, FreePlane::XY, FreeShape::Point { at: [1.3, 0.7] }, [5.0e3, 0.0], LoadDirection::Gravity));
    let mut line = FreeLoad::new(dead, FreePlane::XZ, FreeShape::Line { from: [0.0, 1.0], to: [6.0, 2.0] }, [1.0e3, 2.0e3], LoadDirection::GlobalY);
    line.projected = true;
    line.range = Some([-1.0, 1.0]);
    m.free_loads.push(line);
    let mut rect = FreeLoad::new(dead, FreePlane::XY, FreeShape::Rectangle { from: [1.0, 1.0], to: [3.0, 2.0] }, [1.0e3, 3.0e3], LoadDirection::Gravity);
    rect.variation = FreeVariation::Linear { from: [1.0, 1.0], to: [3.0, 1.0] };
    rect.areas = vec![area];
    rect.comment = "drift".into();
    m.free_loads.push(rect);
    let circle = FreeLoad { variation: FreeVariation::Radial, ..FreeLoad::new(dead, FreePlane::YZ, FreeShape::Circle { centre: [2.0, 1.5], radius: 0.4 }, [4.0e3, 0.0], LoadDirection::Local3) };
    m.free_loads.push(circle);
    m.free_loads.push(FreeLoad::new(dead, FreePlane::XY, FreeShape::Polygon { points: vec![[0.0, 0.0], [2.0, 0.0], [1.0, 1.5]] }, [2.0e3, 2.0e3], LoadDirection::Gravity));
    let text = keystone_io::to_string(&m).unwrap();
    let read = keystone_io::from_str(&text).unwrap();
    assert_eq!(read, m);
    assert_eq!(keystone_io::to_string(&read).unwrap(), text);
}
