//! Verification runner: analyses and designs every model in `verification/`
//! and compares key results with `verification/expected/<model>.json`
//! (see `verification/README.md`).
//!
//! Numbers are compared with a relative tolerance of 1e-9; the components of
//! a vector (base reactions, periods) are compared relative to the largest
//! component of that vector, so a component that should be zero passes when
//! it is round-off. Counts and texts must match exactly.
//!
//! `KEYSTONE_BLESS_VERIFICATION=1 cargo test -p keystone-session --test verification`
//! rewrites the expected files from the current program; review the diff and
//! explain every change in the commit message.

use keystone_session::Session;
use keystone_session::design::{DesignError, DesignKind, RowSummary};
use keystone_solver::{AnalysisResults, CaseResult, StaticResult};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// Relative tolerance of analysis and design values.
const RELATIVE: f64 = 1e-9;
/// Number of periods kept per modal case.
const PERIODS: usize = 6;

fn verification_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification")
}

/// Largest translation (vector length) of any joint.
fn max_displacement(results: &[&StaticResult]) -> f64 {
    results
        .iter()
        .flat_map(|r| r.displacements.values())
        .map(|d| (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt())
        .fold(0.0, f64::max)
}

fn envelope(max: &StaticResult, min: &StaticResult) -> Value {
    json!({
        "max_displacement": max_displacement(&[max, min]),
        "base_reaction_max": max.base_reaction,
        "base_reaction_min": min.base_reaction,
    })
}

fn analysis_values(s: &Session, r: &AnalysisResults) -> Value {
    let m = &s.model;
    let mut cases = Map::new();
    for (id, result) in &r.cases {
        let name = m.cases[*id].name.clone();
        let v = match result {
            CaseResult::Static(x) => json!({
                "kind": "static",
                "max_displacement": max_displacement(&[x]),
                "base_reaction": x.base_reaction,
            }),
            CaseResult::Modal(x) => json!({
                "kind": "modal",
                "modes": x.modes.len(),
                "periods": x.modes.iter().take(PERIODS).map(|m| m.period).collect::<Vec<_>>(),
            }),
            CaseResult::Spectrum(x) => {
                let mut v = envelope(&x.max, &x.min);
                v["kind"] = json!("response_spectrum");
                v
            }
            CaseResult::TimeHistory(x) => {
                let mut v = envelope(&x.max, &x.min);
                v["kind"] = json!("time_history");
                v
            }
        };
        cases.insert(name, v);
    }
    let combos: Map<String, Value> = r.combos.iter().map(|(id, c)| (m.combos[*id].name.clone(), envelope(&c.max, &c.min))).collect();
    json!({
        "equations": r.stats.equations,
        "frame_elements": r.stats.frame_elements,
        "warnings": r.warnings.len(),
        "cases": cases,
        "combinations": combos,
    })
}

fn design_values(s: &mut Session) -> Value {
    let mut out = Map::new();
    for kind in DesignKind::ALL {
        let v = match s.run_design(kind) {
            Ok(run) => {
                let sum = RowSummary::of(&run.rows);
                json!({
                    "code": run.code,
                    "checked": sum.checked,
                    "failing": sum.failing,
                    "not_checked": sum.not_checked,
                    "max_ratio": sum.max.map(|m| m.0),
                })
            }
            Err(e @ (DesignError::NoMembers | DesignError::NoSources)) => json!({ "skipped": e.to_string() }),
            Err(e) => panic!("{} design failed: {e}", kind.noun()),
        };
        out.insert(kind.noun().into(), v);
    }
    Value::Object(out)
}

/// The key results of one verification model.
fn run_model(path: &Path) -> Value {
    let mut s = Session::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let results = s.analyze().unwrap_or_else(|e| panic!("{}: analysis failed: {e}", path.display()));
    let analysis = analysis_values(&s, &results);
    let design = design_values(&mut s);
    json!({
        "model": path.file_name().unwrap().to_string_lossy(),
        "title": s.model.title,
        "tolerance": { "relative": RELATIVE, "vectors": "components relative to the largest component of the vector" },
        "analysis": analysis,
        "design": design,
    })
}

fn close(a: f64, e: f64, scale: f64) -> bool {
    (a - e).abs() <= RELATIVE * scale.max(e.abs()) || a == e
}

/// Compares `actual` with `expected`, collecting the differences.
fn compare(path: &str, actual: &Value, expected: &Value, scale: f64, diffs: &mut Vec<String>) {
    match (actual, expected) {
        (Value::Object(a), Value::Object(e)) => {
            for (k, ev) in e {
                if k == "tolerance" {
                    continue;
                }
                match a.get(k) {
                    Some(av) => compare(&format!("{path}.{k}"), av, ev, 0.0, diffs),
                    None => diffs.push(format!("{path}.{k}: missing (expected {ev})")),
                }
            }
            for k in a.keys().filter(|k| !e.contains_key(*k)) {
                diffs.push(format!("{path}.{k}: not in the expected results"));
            }
        }
        (Value::Array(a), Value::Array(e)) => {
            if a.len() != e.len() {
                diffs.push(format!("{path}: {} values, expected {}", a.len(), e.len()));
                return;
            }
            let scale = e.iter().filter_map(Value::as_f64).fold(0.0, |m: f64, x| m.max(x.abs()));
            for (k, (av, ev)) in a.iter().zip(e).enumerate() {
                compare(&format!("{path}[{k}]"), av, ev, scale, diffs);
            }
        }
        (Value::Number(a), Value::Number(e)) if e.is_f64() || a.is_f64() => {
            let (a, e) = (a.as_f64().unwrap(), e.as_f64().unwrap());
            if !close(a, e, scale) {
                diffs.push(format!("{path}: {a:e}, expected {e:e} (relative difference {:.1e})", (a - e).abs() / e.abs().max(scale)));
            }
        }
        _ if actual == expected => {}
        _ => diffs.push(format!("{path}: {actual}, expected {expected}")),
    }
}

#[test]
fn verification_models_match_expected_results() {
    let dir = verification_dir();
    let bless = std::env::var_os("KEYSTONE_BLESS_VERIFICATION").is_some();
    let mut models: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == keystone_io::EXTENSION))
        .collect();
    models.sort();
    assert!(models.len() >= 3, "verification models not found in {}", dir.display());
    let mut failures = Vec::new();
    for model in &models {
        let stem = model.file_stem().unwrap().to_string_lossy();
        let expected_file = dir.join("expected").join(format!("{stem}.json"));
        let actual = run_model(model);
        if bless {
            std::fs::create_dir_all(expected_file.parent().unwrap()).unwrap();
            std::fs::write(&expected_file, serde_json::to_string_pretty(&actual).unwrap() + "\n").unwrap();
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&expected_file) else {
            failures.push(format!("{stem}: no expected results ({}); see verification/README.md", expected_file.display()));
            continue;
        };
        let expected: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", expected_file.display()));
        let mut diffs = Vec::new();
        compare(&stem, &actual, &expected, 0.0, &mut diffs);
        failures.extend(diffs);
    }
    assert!(failures.is_empty(), "verification results differ:\n{}", failures.join("\n"));
}

#[test]
fn verification_comparison_tolerances() {
    let mut d = Vec::new();
    // Relative 1e-9 on scalars.
    compare("x", &json!(1.0 + 5e-10), &json!(1.0), 0.0, &mut d);
    assert!(d.is_empty());
    compare("x", &json!(1.0 + 5e-9), &json!(1.0), 0.0, &mut d);
    assert_eq!(d.len(), 1);
    // A vector component that should be zero passes as round-off of the largest one.
    d.clear();
    compare("r", &json!([3e-12, 0.0, 1000.0]), &json!([-2e-13, 0.0, 1000.0]), 0.0, &mut d);
    assert!(d.is_empty(), "{d:?}");
    compare("r", &json!([1e-3, 0.0, 1000.0]), &json!([0.0, 0.0, 1000.0]), 0.0, &mut d);
    assert_eq!(d.len(), 1);
    // Counts and texts exactly; missing and extra keys are differences.
    d.clear();
    compare("m", &json!({"n": 3, "code": "AISC", "extra": 1}), &json!({"n": 4, "code": "AISC", "gone": 2}), 0.0, &mut d);
    assert_eq!(d.len(), 3, "{d:?}");
}
