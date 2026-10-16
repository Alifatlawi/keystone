//! The anonymised performance report of a session (roadmap item U6).

use keystone_session::Session;
use keystone_session::design::DesignKind;
use std::path::PathBuf;

fn verification_model(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification").join(name)
}

#[test]
fn performance_report_of_the_last_analysis_and_design() {
    let mut s = Session::open(verification_model("portal.ksm")).unwrap();
    let before = s.performance_report();
    assert_eq!(before["report"], "keystone-performance-report");
    assert_eq!(before["model"]["joints"], s.model.joints.len());
    assert!(before["analysis"]["equations"].is_null(), "no analysis yet");
    assert!(before["stages_ms"].as_object().unwrap().is_empty());

    let results = s.analyze().unwrap();
    s.run_design(DesignKind::Steel).unwrap();
    let v = s.performance_report();
    assert_eq!(v["analysis"]["equations"], results.stats.equations);
    assert_eq!(v["analysis"]["profile"], results.stats.profile);
    assert_eq!(v["analysis"]["warnings"], results.warnings.len());
    // The equation solver and the size of its factor.
    assert_eq!(v["analysis"]["solver"], results.stats.solver);
    assert_eq!(v["analysis"]["factor_entries"], results.stats.factor_entries);
    assert!(v["analysis"]["factor_mb"].as_f64().is_some());
    assert!(before["analysis"]["solver"].is_null());
    assert!(v["stages_ms"]["analysis"].as_f64().is_some());
    assert!(v["stages_ms"]["design_steel"].as_f64().is_some());
    assert!(v["stages_ms"].get("design_concrete").is_none(), "no concrete run");
    assert_eq!(v["design_members"], s.design.run_of(DesignKind::Steel).unwrap().rows.len());
    assert!(v["file_mb"].as_f64().is_some());
    if cfg!(unix) {
        assert!(v["peak_rss_mb"].as_f64().unwrap() > 0.0);
    }

    // Anonymous: no names, titles or paths.
    let text = serde_json::to_string(&v).unwrap();
    let m = &s.model;
    let mut names: Vec<String> = vec![m.title.clone(), "portal".into(), "verification".into()];
    names.extend(m.sections.values().map(|x| x.name.clone()));
    names.extend(m.materials.values().map(|x| x.name.clone()));
    names.extend(m.patterns.values().map(|x| x.name.clone()));
    names.extend(m.cases.values().map(|x| x.name.clone()));
    names.extend(m.combos.values().map(|x| x.name.clone()));
    for name in names.iter().filter(|n| !n.is_empty()) {
        assert!(!text.contains(name.as_str()), "the report contains '{name}'");
    }

    // An edit discards the results, and the report forgets them.
    let j = s.model.joints.first_id().unwrap();
    s.edit("Moved", |m| m.joints[j].position[0] += 1.0);
    assert!(s.performance_report()["analysis"]["equations"].is_null());
}
