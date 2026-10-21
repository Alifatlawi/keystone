//! Runs the `keystone` binary on the verification portal frame and on small temporary models.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn keystone(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_keystone"))
        .args(args)
        .output()
        .expect("run keystone")
}

fn portal() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verification/portal.ksm")
}

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("keystone_cli_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn check_passes_on_the_portal() {
    let o = keystone(&["check", portal().to_str().unwrap()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(text(&o).contains("0 error(s)"));
}

#[test]
fn check_reports_by_severity_and_fails_on_errors() {
    let dir = temp_dir("check");
    // A frame whose two ends are one joint is a model error; a loose joint is a warning.
    let mut m = keystone_core::templates::continuous_beam(&[6.0, 6.0]);
    let sec = m.sections.first_id().unwrap();
    let a = m.add_joint([100.0, 0.0, 0.0]);
    m.add_frame(a, a, sec);
    m.add_joint([200.0, 0.0, 50.0]);
    let path = dir.join("bad.ksm");
    keystone_io::save_model(&path, &m).unwrap();
    let o = keystone(&["check", path.to_str().unwrap()]);
    assert!(!o.status.success(), "errors must give a non-zero exit code");
    let out = text(&o);
    assert!(out.contains("Error ("), "{out}");
    assert!(out.contains("Warning ("), "{out}");
    assert!(out.find("Error (").unwrap() < out.find("Warning (").unwrap());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn design_writes_summary_tables_and_json() {
    let dir = temp_dir("design");
    let out_dir = dir.join("out");
    let o = keystone(&[
        "design",
        portal().to_str().unwrap(),
        "--out",
        out_dir.to_str().unwrap(),
        "--json",
        "--units",
        "kN,m,C",
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let out = text(&o);
    assert!(out.contains("Steel design (AISC 360-16"), "{out}");
    assert!(
        out.contains("member(s) checked")
            && out.contains("failing")
            && out.contains("largest ratio"),
        "{out}"
    );
    let csv = std::fs::read_to_string(out_dir.join("steel_design.csv")).unwrap();
    let header = csv.lines().next().unwrap();
    for h in [
        "Frame",
        "Section",
        "Code",
        "Ratio",
        "Governing check",
        "Combination",
        "Station (m)",
    ] {
        assert!(header.contains(h), "{header}");
    }
    assert_eq!(csv.lines().count(), 29, "one row per frame plus the header");
    assert!(out_dir.join("member_deflections.csv").exists());
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out_dir.join("design.json")).unwrap())
            .unwrap();
    assert_eq!(json["summary"]["steel"]["checked"], 28);
    assert!(json["summary"]["steel"]["max_ratio"].as_f64().unwrap() > 0.0);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn design_uses_saved_serviceability_inputs() {
    let dir = temp_dir("saved");
    let doc = keystone_io::load_document(portal()).unwrap();
    let mut settings = doc.design.clone();
    let mut inputs = settings.service.deflection_or_default(&doc.model);
    inputs.live_divisor = 20000.0;
    inputs.total_divisor = 20000.0;
    settings.service.deflection = Some(inputs);
    let path = dir.join("strict.ksm");
    keystone_io::save_document(&path, &doc.model, &settings).unwrap();
    let o = keystone(&[
        "design",
        path.to_str().unwrap(),
        "--out",
        dir.join("o").to_str().unwrap(),
    ]);
    assert!(o.status.success());
    let out = text(&o);
    assert!(out.contains("Deflections (saved inputs)"), "{out}");
    assert!(
        out.contains("12 over the limit"),
        "the strict limit should be exceeded: {out}"
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn review_prints_the_checklist_and_writes_markdown() {
    let dir = temp_dir("review");
    let md = dir.join("review.md");
    let o = keystone(&["review", portal().to_str().unwrap(), "--markdown", md.to_str().unwrap()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let out = text(&o);
    for s in ["Equilibrium per load case", "[PASS] Case DEAD", "Mass and modal", "Model hygiene", "Summary: 0 fail"] {
        assert!(out.contains(s), "{s} in {out}");
    }
    let doc = std::fs::read_to_string(&md).unwrap();
    assert!(
        doc.starts_with("# Model review: ") && doc.contains("# Design criteria and assumptions: "),
        "{doc}"
    );
    // JSON: the items with SI values.
    let o = keystone(&["review", portal().to_str().unwrap(), "--json"]);
    assert!(o.status.success());
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).expect("review JSON");
    assert_eq!(v["summary"]["fail"], 0);
    assert!(v["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["id"] == "equilibrium.case.DEAD" && i["status"] == "pass"));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn review_fails_on_a_mechanism() {
    let dir = temp_dir("review_fail");
    // A space frame on vertical rollers only: a sway mechanism.
    let mut m = keystone_core::templates::space_frame(1, 6.0, 1, 6.0, 1, 3.5);
    let ids: Vec<_> = m
        .joints
        .iter()
        .filter(|(_, j)| j.is_supported())
        .map(|(id, _)| id)
        .collect();
    for j in ids {
        m.joints[j].restraint = keystone_core::restraint::ROLLER_Z;
    }
    let path = dir.join("rollers.ksm");
    keystone_io::save_model(&path, &m).unwrap();
    let o = keystone(&["review", path.to_str().unwrap()]);
    assert!(!o.status.success());
    let out = text(&o);
    assert!(out.contains("[FAIL] Mechanism") && out.contains("objects: joint"), "{out}");
    assert!(String::from_utf8_lossy(&o.stderr).contains("failing item"));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn new_mixed_writes_the_template_and_complete_is_mixed_only() {
    let dir = temp_dir("new_mixed");
    let path = dir.join("mixed.ksm");
    let o = keystone(&["new", "mixed", path.to_str().unwrap()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let o = keystone(&["check", path.to_str().unwrap()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(text(&o).contains("0 error(s)"), "{}", text(&o));
    let m = keystone_io::load_model(&path).unwrap();
    assert_eq!(m.title, "Mixed steel-concrete building");
    let o = keystone(&["new", "portal", dir.join("p.ksm").to_str().unwrap(), "--complete"]);
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("mixed template only"));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn report_writes_a_pdf_and_a_word_file_of_the_portal() {
    let dir = temp_dir("report");
    let pdf = dir.join("portal.pdf");
    let o = keystone(&["report", portal().to_str().unwrap(), "-o", pdf.to_str().unwrap()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let out = text(&o);
    assert!(out.contains("wrote") && out.contains("pages"), "{out}");
    let bytes = std::fs::read(&pdf).unwrap();
    assert!(bytes.starts_with(b"%PDF-1.7") && bytes.ends_with(b"%%EOF\n"));
    let pages = String::from_utf8_lossy(&bytes).matches("/Type /Page ").count();
    assert!(out.contains(&format!("{pages} pages")), "{out}: {pages} page objects");
    let docx = dir.join("portal.docx");
    let o = keystone(&["report", portal().to_str().unwrap(), "--out", docx.to_str().unwrap(), "--no-design"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(std::fs::read(&docx).unwrap().starts_with(b"PK\x03\x04"));
    std::fs::remove_dir_all(dir).ok();
}
