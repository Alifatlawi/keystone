//! Material grade data in `.ksm` files: a library material round-trips with
//! its grade, and files without grades read and write exactly as before.

use keystone_core::{Material, MaterialGrade, ThicknessRange, templates};
use keystone_io::{document_from_str, document_to_string, from_str, to_string};
use std::path::PathBuf;

#[test]
fn grade_data_round_trip() {
    let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
    let mut s355 = Material::steel("S355", 355.0e6, 490.0e6);
    s355.e = 210.0e9;
    s355.grade = Some(MaterialGrade {
        library_id: "en10025-2-s355".into(),
        standard: "EN 10025-2:2004".into(),
        grade: "S355".into(),
        source: "EN 1993-1-1:2005+AC:2009 Table 3.1".into(),
        thickness: vec![
            ThicknessRange { t_max: 0.040, fy: 355.0e6, fu: 490.0e6 },
            ThicknessRange { t_max: 0.080, fy: 335.0e6, fu: 470.0e6 },
        ],
        thickness_source: "EN 1993-1-1:2005+AC:2009, Table 3.1".into(),
        ..Default::default()
    });
    let mut c30 = Material::concrete("C30/37", 30.0e6);
    c30.e = 33.0e9;
    c30.grade = Some(MaterialGrade {
        library_id: "en1992-c30-37".into(),
        standard: "EN 1992-1-1:2004".into(),
        grade: "C30/37".into(),
        fc_cube: Some(37.0e6),
        fctm: Some(2.9e6),
        eps_cu: Some(0.0035),
        ..Default::default()
    });
    m.materials.insert(s355);
    m.materials.insert(c30);
    let text = to_string(&m).unwrap();
    assert!(text.contains("\"library_id\": \"en1992-c30-37\""));
    assert!(!text.contains("\"ductility_class\""), "empty grade fields are left out");
    let back = from_str(&text).unwrap();
    assert_eq!(back, m);
    let s = &back.materials[back.materials.find("S355").unwrap()];
    assert_eq!(s.strengths_for_thickness(0.05), Some((335.0e6, 470.0e6)));
}

#[test]
fn files_without_grades_are_unchanged() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification");
    for name in ["portal.ksm", "building.ksm", "slab.ksm"] {
        let text = std::fs::read_to_string(dir.join(name)).unwrap();
        let doc = document_from_str(&text).unwrap();
        assert!(doc.model.materials.iter().all(|(_, m)| m.grade.is_none()), "{name}");
        let again = document_to_string(&doc.model, &doc.design).unwrap();
        assert!(!again.contains("\"grade\""), "{name}: no grade key is written");
        assert_eq!(document_from_str(&again).unwrap(), doc, "{name}");
        // The materials are written exactly as the file has them (other parts
        // of these files carry keys older versions did not write).
        let materials = |t: &str| serde_json::from_str::<serde_json::Value>(t).unwrap()["model"]["materials"].clone();
        assert_eq!(materials(&again), materials(&text), "{name}: materials written exactly as before");
    }
}
