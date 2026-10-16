//! The `--quick` models have the sizes they claim, and the performance
//! summary carries no names or coordinates. Only generation and the analysis
//! set-up run here (no factorisation), so the test stays fast.

use keystone_bench::{SPECS, Timings, generate, nominal_equations, profile_summary, select};

/// Equations the analysis sets up for `model` (no load cases, so nothing is factorised).
fn analysed_equations(model: &keystone_core::Model) -> usize {
    let mut bare = model.clone();
    bare.cases.retain(|_, _| false);
    bare.combos.retain(|_, _| false);
    keystone_solver::analyze(&bare)
        .expect("analysis set-up")
        .stats
        .equations
}

#[test]
fn quick_models_have_the_target_size() {
    let quick = select(true, false, &[]);
    assert_eq!(quick.len(), 3);
    for spec in quick {
        let model = generate(spec);
        let equations = analysed_equations(&model);
        assert_eq!(
            equations,
            nominal_equations(spec),
            "{}: nominal count",
            spec.name
        );
        let deviation = (equations as f64 / spec.target_equations as f64 - 1.0).abs();
        assert!(
            deviation <= 0.10,
            "{}: {equations} equations, target {}",
            spec.name,
            spec.target_equations
        );
        assert!(model.combos.len() >= 3, "{}: combinations", spec.name);
    }
}

#[test]
fn every_model_is_near_its_target() {
    for spec in SPECS {
        let n = nominal_equations(spec) as f64;
        assert!(
            (n / spec.target_equations as f64 - 1.0).abs() <= 0.10,
            "{}: {n}",
            spec.name
        );
    }
}

#[test]
fn generation_is_deterministic() {
    let spec = &SPECS[0];
    assert_eq!(generate(spec), generate(spec));
}

#[test]
fn profile_summary_is_anonymous() {
    let model = generate(&SPECS[0]);
    let mut timings = Timings::default();
    timings.time("build", || ());
    timings.equations = Some(960);
    let text = profile_summary(&model, &timings).to_string();
    let mut names: Vec<String> = vec![model.title.clone()];
    names.extend(model.sections.values().map(|s| s.name.clone()));
    names.extend(model.materials.values().map(|m| m.name.clone()));
    names.extend(model.patterns.values().map(|p| p.name.clone()));
    names.extend(model.cases.values().map(|c| c.name.clone()));
    names.extend(model.combos.values().map(|c| c.name.clone()));
    for name in names {
        assert!(
            !text.contains(&format!("\"{name}\"")),
            "summary contains the name '{name}'"
        );
    }
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["model"]["joints"], model.joints.len());
    assert_eq!(v["analysis"]["equations"], 960);
}
