//! Tapered sections are an additive part of the `.ksm` format: saved when
//! present, absent (and the file unchanged) otherwise.

use keystone_core::*;

const FIXTURE: &str = include_str!("fixtures/format_v1.ksm");

#[test]
fn files_without_tapers_are_unchanged() {
    let m = keystone_io::from_str(FIXTURE).unwrap();
    assert!(m.sections.values().all(|s| s.taper.is_none()));
    let text = keystone_io::to_string(&m).unwrap();
    assert!(!text.contains("\"taper\""));
    assert_eq!(keystone_io::to_string(&keystone_io::from_str(&text).unwrap()).unwrap(), text);
}

#[test]
fn tapered_sections_round_trip() {
    let mut m = templates::portal_frame_2d(1, 12.0, 1, 5.0);
    let mat = m.materials.first_id().unwrap();
    let deep = SectionShape::ISection { depth: 0.9, flange_width: 0.2, flange_thickness: 0.016, web_thickness: 0.01, root_radius: 0.0 };
    let ipe = SectionShape::ISection { depth: 0.45, flange_width: 0.19, flange_thickness: 0.0146, web_thickness: 0.0094, root_radius: 0.021 };
    // A haunch 1.5 m long at each end, prismatic between; then a step for
    // good measure on a second section with SAP2000's property rule.
    let haunch = Taper {
        segments: vec![
            TaperSegment { length: 1.5, absolute: true, ..TaperSegment::to(ipe.clone()) },
            TaperSegment::to(ipe.clone()),
            TaperSegment { length: 1.5, absolute: true, ..TaperSegment::to(deep.clone()) },
        ],
    };
    let rafter = m.sections.insert(FrameSection::tapered("Rafter", mat, deep.clone(), haunch));
    let sap = Taper {
        segments: vec![
            TaperSegment {
                variation: TaperVariation::Properties { i33: InertiaVariation::Parabolic, i22: InertiaVariation::Linear },
                ..TaperSegment::to(SectionShape::Rectangle { depth: 0.4, width: 0.3 })
            },
            TaperSegment { start: Some(SectionShape::Rectangle { depth: 0.3, width: 0.3 }), length: 0.5, ..TaperSegment::to(SectionShape::Rectangle { depth: 0.3, width: 0.3 }) },
        ],
    };
    m.sections.insert(FrameSection::tapered("Column", mat, ipe, sap));
    let beams: Vec<FrameId> = m.frames.iter().filter(|(_, f)| m.joints[f.joint_i].position[2] == m.joints[f.joint_j].position[2]).map(|(id, _)| id).collect();
    for f in beams {
        m.frames[f].section = rafter;
    }
    let text = keystone_io::to_string(&m).unwrap();
    assert!(text.contains("\"taper\"") && text.contains("\"Parabolic\"") && text.contains("\"absolute\""));
    let back = keystone_io::from_str(&text).unwrap();
    assert_eq!(back, m);
    assert_eq!(keystone_io::to_string(&back).unwrap(), text);
}
