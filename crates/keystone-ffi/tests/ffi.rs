//! The exported API, called the way Swift calls it.

use keystone_ffi::{EngineError, load_model, model_from_template, template, template_names};

fn portal_text() -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../verification/portal.ksm");
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn portal_file_analysis_matches_the_engine() {
    let text = portal_text();
    let m = load_model(text.clone()).unwrap();
    let s = m.summary();
    assert!(s.joints > 0 && s.frames > 0 && s.load_cases > 0);

    assert!(matches!(m.results_json(), Err(EngineError::NotAnalysed)));
    let a = m.run_analysis().unwrap();
    assert!(a.equations > 0);
    assert!(a.max_displacement > 0.0 && a.max_displacement.is_finite());
    assert!(!a.max_displacement_joint.is_empty());
    assert!(!a.base_reactions.is_empty());
    assert!(a.total_ms >= 0.0);

    // The JSON is the engine's own results, identical to a direct call (what
    // `keystone run --json` writes), apart from the timing.
    let mut via_ffi: serde_json::Value = serde_json::from_str(&m.results_json().unwrap()).unwrap();
    let model = keystone_io::from_str(&text).unwrap();
    let direct = keystone_solver::analyze(&model).unwrap();
    // Both sides go through the same text round trip (serde_json's default
    // float parsing is not always the exact inverse of its printing).
    let mut direct: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&direct).unwrap()).unwrap();
    via_ffi["stats"]["elapsed_ms"] = 0.0.into();
    direct["stats"]["elapsed_ms"] = 0.0.into();
    assert_eq!(via_ffi, direct);
}

#[test]
fn design_runs_analysis_when_needed() {
    let m = load_model(portal_text()).unwrap();
    let d = m.run_design().unwrap();
    assert!(d.analysis_ms > 0.0);
    assert!(d.steel_code.is_some() || d.concrete_code.is_some());
    assert!(d.members_checked + d.not_checked > 0);
    assert!(d.failing <= d.members_checked);
    // A second design reuses the results.
    assert_eq!(m.run_design().unwrap().analysis_ms, 0.0);
}

#[test]
fn templates_build_and_analyse() {
    for name in template_names() {
        assert!(template(&name).is_some(), "{name}");
    }
    let m = model_from_template("building".into()).unwrap();
    assert_eq!(
        m.summary().frames as usize,
        template("building").unwrap().frames.len()
    );
    let a = m.run_analysis().unwrap();
    assert!(a.max_displacement > 0.0);
    assert!(matches!(
        model_from_template("tower".into()),
        Err(EngineError::UnknownTemplate(_))
    ));
}

#[test]
fn bad_text_is_an_error() {
    assert!(matches!(
        load_model("{}".into()),
        Err(EngineError::InvalidModel(_))
    ));
}
