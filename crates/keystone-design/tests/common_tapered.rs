//! Tapered (non-prismatic) members are analysed but not designed: every
//! code check refuses them with the reason, instead of checking the start
//! section as if it ran the whole length.

use keystone_core::*;
use keystone_design::concrete::aci318::{self, ConcreteDesignParams};
use keystone_design::steel::en1993::{self, Ec3Params};
use keystone_design::*;

fn tapered_beam(concrete: bool) -> (Model, FrameId, ResultSource) {
    let mut m = templates::continuous_beam(&[8.0]);
    let mat = if concrete {
        m.materials.insert(Material::concrete("C30", 30.0e6))
    } else {
        m.materials.find("STEEL").unwrap()
    };
    let (start, end) = if concrete {
        (SectionShape::Rectangle { depth: 0.8, width: 0.3 }, SectionShape::Rectangle { depth: 0.5, width: 0.3 })
    } else {
        (
            SectionShape::ISection { depth: 0.6, flange_width: 0.2, flange_thickness: 0.016, web_thickness: 0.0095, root_radius: 0.0 },
            SectionShape::ISection { depth: 0.4, flange_width: 0.2, flange_thickness: 0.016, web_thickness: 0.0095, root_radius: 0.0 },
        )
    };
    let s = m.sections.insert(FrameSection::tapered("Haunch", mat, start, Taper::linear(end)));
    let frame = m.frames.first_id().unwrap();
    m.frames[frame].section = s;
    let case = m.cases.find("DEAD").unwrap();
    (m, frame, ResultSource::Case(case))
}

fn refused(status: &CheckStatus) -> &str {
    match status {
        CheckStatus::NotSupported(why) => why,
        other => panic!("expected the check to refuse a tapered member, got {other:?}"),
    }
}

#[test]
fn steel_checks_refuse_tapered_members() {
    let (m, frame, source) = tapered_beam(false);
    let results = keystone_solver::analyze(&m).unwrap();
    let aisc = check_frame(&m, frame, &results, &[source], &SteelDesignParams::default());
    let why = refused(&aisc.status);
    assert!(why.contains("Haunch") && why.contains("tapered") && why.contains("Design Guide 25"), "{why}");
    let ec3 = en1993::check_frame(&m, frame, &results, &[source], &Ec3Params::default());
    let why = refused(&ec3.status);
    assert!(why.contains("6.3.4") && why.contains("EN 1993-1-1 check"), "{why}");
    // The steel weight counts the mean area of the member.
    let s = &m.sections[m.frames[frame].section];
    let w = m.materials[s.material].unit_weight * 0.5 * (s.shape.properties().area + s.end_shape().properties().area) * 8.0;
    assert!((total_steel_weight(&m) - w).abs() < 1e-9 * w);
}

#[test]
fn concrete_design_refuses_tapered_members() {
    let (m, frame, source) = tapered_beam(true);
    let results = keystone_solver::analyze(&m).unwrap();
    let d = aci318::design_frame(&m, frame, &results, &[source], &ConcreteDesignParams::default());
    let why = refused(&d.status);
    assert!(why.contains("concrete design") && why.contains("tapered"), "{why}");
}
