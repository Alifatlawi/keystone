//! Section Designer sections are an additive part of the `.ksm` format:
//! a new `Designed` shape, saved with its parts, bars and computed
//! properties when present; files without one are unchanged.

use keystone_core::properties::designer::{DesignPart, DesignedSection, Placement, RebarPoint};
use keystone_core::*;

const FIXTURE: &str = include_str!("fixtures/format_v1.ksm");

#[test]
fn files_without_designed_sections_are_unchanged() {
    let m = keystone_io::from_str(FIXTURE).unwrap();
    assert!(m.sections.values().all(|s| !matches!(s.shape, SectionShape::Designed(_))));
    let text = keystone_io::to_string(&m).unwrap();
    assert!(!text.contains("\"Designed\""));
    assert_eq!(keystone_io::to_string(&keystone_io::from_str(&text).unwrap()).unwrap(), text);
}

#[test]
fn designed_sections_round_trip() {
    let mut m = templates::portal_frame_2d(1, 8.0, 1, 4.0);
    let steel = m.materials.first_id().unwrap();
    let concrete = m.materials.insert(Material::concrete("C30", 30e6));
    // Two channels and a plate in steel, a concrete infill and an opening;
    // bars counted in the properties.
    let c = SectionShape::Channel { depth: 0.2, flange_width: 0.075, flange_thickness: 0.0115, web_thickness: 0.0085, root_radius: 0.012 };
    let mut d = DesignedSection {
        parts: vec![
            DesignPart::shape(c.clone(), Placement { offset: [0.0, -0.08], rotation: 0.0, mirror: true }),
            DesignPart::shape(c, Placement { offset: [0.0, 0.08], rotation: 15.0, mirror: false }),
            DesignPart { name: "Cover".into(), ..DesignPart::rectangle([0.105, 0.0], 0.01, 0.3) },
            DesignPart { material: Some(concrete), ..DesignPart::rectangle([0.0, 0.0], 0.15, 0.1) },
            DesignPart { opening: true, ..DesignPart::rectangle([0.0, 0.0], 0.04, 0.04) },
        ],
        rebars: vec![RebarPoint { position: [0.05, 0.03], diameter: 0.016 }],
        rebar_material: None,
        rebar_in_properties: true,
        ..Default::default()
    };
    m.compute_designed(steel, &mut d, true).unwrap();
    assert!(d.computed.i23 != 0.0, "the rotated channel makes it unsymmetric");
    let id = m.sections.insert(FrameSection::new("SD1", steel, SectionShape::Designed(Box::new(d))));
    let f = m.frames.ids().next().unwrap();
    m.frames[f].section = id;
    let text = keystone_io::to_string(&m).unwrap();
    assert!(text.contains("\"Designed\"") && text.contains("\"rebars\"") && text.contains("\"opening\""));
    let back = keystone_io::from_str(&text).unwrap();
    assert_eq!(back, m, "every number reads back exactly");
    assert_eq!(keystone_io::to_string(&back).unwrap(), text);
    // And it analyses.
    keystone_solver::analyze(&back).expect("a model with a designed section analyses");
}
