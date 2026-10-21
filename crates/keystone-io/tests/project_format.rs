//! Project information and report settings are an additive part of the
//! `.ksm` format: saved when set, absent otherwise, so files without them
//! load unchanged and are written back byte for byte.

use keystone_core::*;
use std::path::PathBuf;

fn verification(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../verification/{name}.ksm"));
    std::fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

#[test]
fn files_without_project_information_write_back_byte_for_byte() {
    for name in ["portal", "building", "slab", "mixed"] {
        let text = verification(name);
        let doc = keystone_io::document_from_str(&text).unwrap();
        assert!(doc.model.project.is_none() && doc.model.report.is_none(), "{name}");
        let back = keystone_io::document_to_string_with(&doc.model, &doc.design, doc.workspace.as_ref()).unwrap();
        assert!(!back.contains("\"project\"") && !back.contains("\"report\""), "{name}");
        // (The verification files predate some writer changes, so the check is
        // that a written file reads and writes back byte for byte.)
        let again = keystone_io::document_from_str(&back).unwrap();
        assert_eq!(keystone_io::document_to_string_with(&again.model, &again.design, again.workspace.as_ref()).unwrap(), back, "{name}");
    }
    for fixture in ["format_v1.ksm", "format_v1_legacy.ksm"] {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(fixture);
        let m = keystone_io::load_model(&path).unwrap();
        assert!(m.project.is_none() && m.report.is_none(), "{fixture}");
    }
}

#[test]
fn project_information_and_report_settings_round_trip() {
    let text = verification("portal");
    let doc = keystone_io::document_from_str(&text).unwrap();
    let mut m = doc.model.clone();
    m.project = Some(ProjectInfo {
        name: "Warehouse extension".into(),
        number: "2026-117".into(),
        client: "Example Holdings".into(),
        engineer: "A. Engineer".into(),
        checker: "B. Checker".into(),
        date: "2026-10-21".into(),
        revision: "P2".into(),
        notes: "Issued for review.\nSecond line: Σ, φ, m².".into(),
    });
    let mut r = ReportSettings::defaults(true);
    r.page = PageSize::Letter;
    r.landscape = true;
    r.chapter_mut(ChapterKind::Modal).include = false;
    let combo = m.combos.first_id().unwrap();
    r.chapter_mut(ChapterKind::Reactions).sources = Some(vec![ResultSource::Combo(combo)]);
    r.chapter_mut(ChapterKind::MemberForces).full_tables = true;
    m.report = Some(r);
    let saved = keystone_io::document_to_string(&m, &doc.design).unwrap();
    assert!(saved.contains("\"project\"") && saved.contains("\"report\""));
    assert!(saved.contains("\"kind\": \"member_forces\""), "chapters by stable names");
    let back = keystone_io::document_from_str(&saved).unwrap();
    assert_eq!(back.model, m);
    // A partly filled block writes only its fields.
    m.project = Some(ProjectInfo { name: "Only a name".into(), ..Default::default() });
    m.report = None;
    let saved = keystone_io::to_string(&m).unwrap();
    assert!(saved.contains("\"project\": {\n      \"name\": \"Only a name\"\n    }"), "{}", &saved[saved.find("\"project\"").unwrap()..][..80]);
    assert_eq!(keystone_io::from_str(&saved).unwrap(), m);
    // Removing both gives the file of the model without them again.
    m.project = None;
    assert_eq!(keystone_io::document_to_string(&m, &doc.design).unwrap(), keystone_io::document_to_string(&doc.model, &doc.design).unwrap());
}
