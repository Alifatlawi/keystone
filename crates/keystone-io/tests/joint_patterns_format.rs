//! Joint patterns, loads by joint pattern, shell strain loads, loads on a
//! list of frames and the new free load options are an additive part of the
//! `.ksm` format: saved when present, absent (and old files unchanged)
//! otherwise.

use keystone_core::*;
use std::collections::BTreeSet;

const FIXTURE: &str = include_str!("fixtures/format_v1.ksm");
const LEGACY: &str = include_str!("fixtures/format_v1_legacy.ksm");

#[test]
fn old_files_are_unchanged() {
    for fixture in [FIXTURE, LEGACY] {
        let m = keystone_io::from_str(fixture).unwrap();
        assert!(m.joint_patterns.is_empty());
        assert!(m.frame_loads.iter().all(|l| l.list.is_none() && l.joint_pattern.is_none()));
        let text = keystone_io::to_string(&m).unwrap();
        for key in ["\"joint_patterns\"", "\"joint_pattern\"", "\"list\"", "\"rotation\"", "\"moment\""] {
            assert!(!text.contains(key), "{key}");
        }
        assert_eq!(keystone_io::to_string(&keystone_io::from_str(&text).unwrap()).unwrap(), text);
    }
}

#[test]
fn joint_patterns_strains_and_lists_round_trip() {
    let mut m = templates::slab_building(1, 6.0, 1, 5.0, 1, 3.5, 1);
    let p = m.patterns.first_id().unwrap();
    let water = m.add_joint_pattern("Water", Some(PatternFormula::hydrostatic(9810.0, 3.0)));
    let j = m.joints.first_id().unwrap();
    m.joint_patterns[water].values.insert(j, 12.5);
    m.joint_patterns[water].comment = "tank".into();
    let a = m.areas.first_id().unwrap();
    m.area_loads.push(AreaLoad { joint_pattern: Some(water), ..AreaLoad::new(p, a, AreaLoadKind::Uniform { direction: LoadDirection::Local3, value: 1.0 }) });
    m.area_loads.push(AreaLoad::new(p, a, AreaLoadKind::Strain { strain: ShellStrain::K12, value: 1e-4 }));
    m.area_loads.push(AreaLoad::new(p, a, AreaLoadKind::TemperatureGradient { delta: 15.0 }));
    let frames: BTreeSet<FrameId> = m.frames.ids().take(3).collect();
    let load = FrameLoad::new(p, FrameId(0), FrameLoadKind::uniform(LoadDirection::Gravity, 2.0e3));
    m.assign_frame_loads_listed(&frames, p, &[load], AssignMode::Add);
    let f = *frames.first().unwrap();
    m.frame_loads.push(FrameLoad { joint_pattern: Some(water), ..FrameLoad::new(p, f, FrameLoadKind::Temperature { delta: 0.001 }) });

    // Free loads: a rotated rectangle, a moment, a load on a floor load area.
    let corners = m.areas[a].joints.clone();
    let la = m.add_load_area(corners, Distribution::TwoWay, Vec::new());
    let mut rect = FreeLoad::new(p, FreePlane::XY, FreeShape::Rectangle { from: [1.0, 1.0], to: [2.0, 3.0] }, [2.0e3, 0.0], LoadDirection::Gravity);
    rect.rotation = 30.0;
    rect.load_areas = vec![la];
    let mut moment = FreeLoad::new(p, FreePlane::XY, FreeShape::Point { at: [1.0, 1.0] }, [5.0e3, 0.0], LoadDirection::GlobalX);
    moment.moment = true;
    m.free_loads.push(rect);
    m.free_loads.push(moment);

    let text = keystone_io::to_string(&m).unwrap();
    for key in ["\"joint_patterns\"", "\"joint_pattern\"", "\"list\"", "\"TemperatureGradient\"", "\"K12\"", "\"rotation\"", "\"moment\""] {
        assert!(text.contains(key), "{key}");
    }
    let back = keystone_io::from_str(&text).unwrap();
    assert_eq!(back, m);
    assert_eq!(keystone_io::to_string(&back).unwrap(), text);
    assert_eq!(back.frame_load_entries().iter().filter(|e| e.list.is_some()).map(|e| e.members.len()).collect::<Vec<_>>(), vec![3]);
    let n = back.free_loads.len();
    assert_eq!(back.free_loads[n - 2].load_areas, vec![la]);
    assert!(back.free_loads[n - 1].is_moment());
}
