//! EN 1993-1-1 3.2.1 / Table 3.1: a library steel grade with thickness
//! ranges gives the check the fy and fu of the section's thickest element.

use keystone_core::{
    FrameLoadKind, LoadDirection, Material, MaterialGrade, Model, ResultSource, SectionShape, ThicknessRange,
    templates,
};
use keystone_design::steel::en1993::{self, Ec3MemberCheck, Ec3Params};

/// S355 with the two ranges of EN 1993-1-1 Table 3.1 (t ≤ 40: 355/490, 40 < t ≤ 80: 335/470).
fn s355_grade() -> Material {
    let mut m = Material::steel("S355", 355.0e6, 490.0e6);
    m.e = 210.0e9;
    m.grade = Some(MaterialGrade {
        library_id: "en10025-2-s355".into(),
        standard: "EN 10025-2:2004".into(),
        grade: "S355".into(),
        thickness: vec![
            ThicknessRange { t_max: 0.040, fy: 355.0e6, fu: 490.0e6 },
            ThicknessRange { t_max: 0.080, fy: 335.0e6, fu: 470.0e6 },
        ],
        thickness_source: "EN 1993-1-1:2005, Table 3.1".into(),
        ..Default::default()
    });
    m
}

/// A 6 m simply supported beam, 25 kN/m, with the given material and flange thickness.
fn check(material: Material, tf: f64) -> Ec3MemberCheck {
    let mut m: Model = templates::continuous_beam(&[6.0]);
    let steel = m.materials.find("STEEL").unwrap();
    m.materials[steel] = material;
    let beam = m.sections.find("BEAM").unwrap();
    m.sections[beam].shape =
        SectionShape::ISection { depth: 0.50, flange_width: 0.30, flange_thickness: tf, web_thickness: 0.020, root_radius: 0.0 };
    let dead = m.patterns.find("DEAD").unwrap();
    m.patterns[dead].self_weight = 0.0;
    m.frame_loads.clear();
    let frame = m.frames.first_id().unwrap();
    m.add_frame_load(dead, frame, FrameLoadKind::uniform(LoadDirection::Gravity, 25.0e3));
    let case = m.cases.find("DEAD").unwrap();
    let results = keystone_solver::analyze(&m).unwrap();
    en1993::check_frame(&m, frame, &results, &[ResultSource::Case(case)], &Ec3Params::default())
}

fn plain(fy: f64, fu: f64) -> Material {
    let mut m = Material::steel("S355", fy * 1e6, fu * 1e6);
    m.e = 210.0e9;
    m
}

#[test]
fn thick_flanges_use_the_reduced_yield_strength() {
    // tf = 50 mm: fy = 335 MPa, exactly as a plain material with fy = 335 MPa.
    let graded = check(s355_grade(), 0.050);
    let reduced = check(plain(335.0, 470.0), 0.050);
    assert!(graded.ratio > 0.0);
    assert_eq!(graded.ratio, reduced.ratio, "fy 335 MPa for t = 50 mm");
    assert!(
        graded.notes.iter().any(|n| n.contains("fy = 335 MPa") && n.contains("t = 50.0 mm")),
        "{:?}",
        graded.notes
    );
    // Without grade data the material's fy is used as before.
    let ungraded = check(plain(355.0, 490.0), 0.050);
    assert!(ungraded.ratio < graded.ratio);
}

#[test]
fn thin_elements_and_user_values_keep_the_material_strengths() {
    // tf = 25 mm, tw = 20 mm: the first range, the same as the material; no note.
    let graded = check(s355_grade(), 0.025);
    assert_eq!(graded.ratio, check(plain(355.0, 490.0), 0.025).ratio);
    assert!(!graded.notes.iter().any(|n| n.contains("thickest element")));
    // A user who changed fy keeps it, with a note.
    let mut edited = s355_grade();
    edited.fy = 300.0e6;
    let c = check(edited, 0.050);
    assert_eq!(c.ratio, check(plain(300.0, 490.0), 0.050).ratio);
    assert!(c.notes.iter().any(|n| n.contains("differ from S355")), "{:?}", c.notes);
    // Above the last range: material values with a warning note.
    let c = check(s355_grade(), 0.090);
    assert_eq!(c.ratio, check(plain(355.0, 490.0), 0.090).ratio);
    assert!(c.notes.iter().any(|n| n.contains("above the ranges")), "{:?}", c.notes);
}
