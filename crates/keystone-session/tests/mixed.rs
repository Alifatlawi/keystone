//! The mixed steel–concrete demo building (`keystone_session::demo`): the
//! builder on a small version of the building, and the finished model in
//! `verification/mixed.ksm` (review without fails, every member designed
//! without failures, storey drift and deflections within their limits).
//!
//! `verification/mixed.ksm` is the builder's output with the default options;
//! after a change that alters it, write it again with
//! `cargo run --release -p keystone-session --example mixed_building -- verification/mixed.ksm`
//! and bless the verification results (see `verification/README.md`).
//! `cargo test --release -p keystone-session --test mixed -- --ignored`
//! checks that the file is up to date.

use keystone_core::templates::{MixedBuilding, mixed_groups};
use keystone_core::{LoadCaseKind, PatternType, ResultSource};
use keystone_design::CheckStatus;
use keystone_session::Session;
use keystone_session::demo::{MixedBuildOptions, build_mixed_building};
use keystone_session::design::{DesignKind, RowSummary};
use keystone_session::review::Status;
use std::path::PathBuf;

fn verification_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/mixed.ksm")
}

#[test]
fn builder_finishes_a_small_mixed_building() {
    let building = MixedBuilding {
        bays_x: 2,
        bays_y: 1,
        podium_heights: vec![4.5],
        steel_storeys: 2,
        mesh_size: 3.0,
        ..Default::default()
    };
    let opts = MixedBuildOptions { building, ..Default::default() };
    let (s, r) = build_mixed_building(&opts).unwrap();
    let text = r.lines().join("\n");
    assert!(r.converged, "{text}");
    // Loads, combinations and design settings are in the model.
    let m = &s.model;
    assert!(m.seismic.is_some() && m.wind.is_some());
    assert_eq!(m.patterns.values().filter(|p| p.kind == PatternType::Quake).count(), 4);
    assert!(m.combos.values().any(|c| c.name == "LRFD ENVELOPE"));
    assert!(m.combos.find("1.4D").is_none(), "the template's combinations are replaced");
    // The combination wizard's settings are saved: the wizard reopens with
    // them, and regenerating from them gives the same combinations (the
    // service combination is not a generated one and stays).
    let cs = m.combination_settings.as_ref().expect("combination settings saved");
    assert_eq!(cs.code, keystone_core::loads::combination_settings::CombinationCode::Asce7);
    assert!(cs.asce7.lrfd && !cs.asce7.asd && cs.asce7.overstrength == Some(2.0) && cs.asce7.sds == 0.8);
    assert_eq!(cs.generated.len(), m.combos.len() - 1);
    let rsx = m.cases.find("RSX").unwrap();
    assert!(cs.actions.iter().any(|a| a.case == rsx && !a.include), "response spectrum cases left out");
    let mut again = m.clone();
    keystone_loads::combinations::regenerate(&mut again).unwrap();
    let combos = |m: &keystone_core::Model| {
        let mut v: Vec<_> = m
            .combos
            .values()
            .map(|c| {
                let items: Vec<(String, f64)> = c
                    .items
                    .iter()
                    .map(|i| match i.source {
                        ResultSource::Case(id) => (m.cases.name_of(id).to_string(), i.factor),
                        ResultSource::Combo(id) => (format!("combo {}", m.combos.name_of(id)), i.factor),
                    })
                    .collect();
                (c.name.clone(), c.kind, items)
            })
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    };
    assert_eq!(combos(&again), combos(m));
    assert!(again.combos.find("D+L+Lr (service)").is_some());
    assert_eq!(s.design.settings.steel_combos.as_ref().unwrap().len(), r.combinations);
    assert!(s.design.settings.service.drift.as_ref().is_some_and(|d| d.seismic && d.cd == 5.0));
    // The modal case and the response spectrum cases stay.
    assert!(m.cases.values().any(|c| matches!(c.kind, LoadCaseKind::ResponseSpectrum { .. })));
    // Designed without failures, drift and deflections within the limits, no review fails.
    assert_eq!((r.steel.failing, r.steel.not_checked), (0, 0), "{text}");
    assert_eq!((r.concrete.failing, r.concrete.not_checked), (0, 0), "{text}");
    assert!(r.steel_max.as_ref().is_some_and(|m| m.0 <= opts.target_ratio + 1e-9), "{text}");
    assert!(r.drift_utilisation > 0.0 && r.drift_utilisation <= 1.0, "{text}");
    assert_eq!(r.deflections_over, 0, "{text}");
    assert!(r.review_fails.is_empty(), "{text}");
    // The base shear is Cs·W in both directions.
    for &(_, cs, w, v) in &r.seismic {
        assert!((cs * w - v).abs() < 1e-6 * v, "{text}");
    }
}

#[test]
fn verification_model_passes_review_design_and_drift() {
    let mut s = Session::open(verification_file()).unwrap();
    let m = &s.model;
    assert_eq!(m.storeys.len(), 7);
    assert_eq!(m.groups.find(mixed_groups::BRACES).map(|g| m.groups[g].objects.frames.len()), Some(80));
    s.analyze().unwrap();
    for kind in DesignKind::ALL {
        let run = s.run_design(kind).unwrap();
        let sum = RowSummary::of(&run.rows);
        assert_eq!((sum.failing, sum.not_checked), (0, 0), "{} design", kind.noun());
        assert!(run.rows.iter().all(|r| r.status == CheckStatus::Pass));
        if kind == DesignKind::Steel {
            // Optimised sections: realistic utilisations.
            let max = sum.max.unwrap().0;
            assert!((0.7..=0.95).contains(&max), "largest steel ratio {max}");
        }
    }
    let settings = s.design.settings.service.clone();
    let drift = settings.drift.expect("drift inputs saved with the model");
    let d = s.check_drift(&drift).unwrap();
    assert!(d.storeys.iter().all(|x| x.ratio <= 1.0), "storey drift over the limit");
    assert_eq!(d.limit_ratio, 0.020);
    let rows = s.check_deflections(&settings.deflection.expect("deflection inputs saved")).unwrap();
    assert!(rows.iter().filter(|r| r.source.is_some()).count() > 300);
    assert!(rows.iter().all(|r| r.status != CheckStatus::Overstressed));
    let review = s.model_review();
    // Known: the response spectrum cases of the demonstration building are not
    // scaled to the static base shear (Vt below V; ASCE 7-22 12.9.1.4.1), which
    // the compliance record warns about.
    let worst: Vec<_> =
        review.items.iter().filter(|i| i.status <= Status::Warn && i.id != "compliance.scaling").map(|i| format!("{}: {}", i.id, i.message)).collect();
    assert_eq!(review.item("compliance.scaling").map(|i| i.status), Some(Status::Warn));
    assert_eq!(review.item("compliance.theta").map(|i| i.status), Some(Status::Pass));
    assert!(worst.is_empty(), "{worst:#?}");
    for id in ["modal.participation.MODAL.UX", "modal.participation.MODAL.UY", "modal.mass", "service.drift", "service.deflection", "hand.seismic.X", "hand.seismic.Y"] {
        assert_eq!(review.item(id).map(|i| i.status), Some(Status::Pass), "{id}");
    }
}

/// Slow in a debug build (minutes): run with `--release`.
#[test]
#[ignore = "builds the full demo building; run with --release -- --ignored"]
fn verification_model_is_the_builder_output() {
    let (s, _) = build_mixed_building(&MixedBuildOptions::default()).unwrap();
    let built = s.to_document_string().unwrap();
    let saved = std::fs::read_to_string(verification_file()).unwrap();
    assert!(built == saved, "verification/mixed.ksm is out of date: write it again with the mixed_building example");
}
