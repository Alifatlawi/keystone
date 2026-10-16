//! Design runs with many combinations (roadmap U5): progress, cancel, and
//! the envelope mode against enumeration on the verification models.

use keystone_core::{ComboType, MaterialKind, Model, ResultSource, SectionShape};
use keystone_design::{ConcreteCode, DesignMode, DesignProgress, DesignSettings, SteelCodeChoice};
use keystone_session::Session;
use keystone_session::design::{DesignKind, DesignPoll, DesignStart, run_design, run_design_with_progress};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn verification_model(name: &str) -> Model {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification").join(name);
    keystone_io::load_document(path).expect("verification model").model
}

/// Adds design combinations of the model's dead, live and lateral cases
/// (spectrum or wind cases, both signs and 100 %/30 % pairs): about 20–40
/// combinations with axial forces and moments of both signs.
fn many_combinations(m: &mut Model) -> usize {
    let find = |m: &Model, n: &str| m.cases.find(n).map(ResultSource::Case);
    let (Some(d), Some(l)) = (find(m, "DEAD"), find(m, "LIVE")) else { panic!("DEAD and LIVE cases") };
    let lateral: Vec<ResultSource> = ["RSX", "RSY", "WIND"].iter().filter_map(|n| find(m, n)).collect();
    let mut sets: Vec<Vec<(ResultSource, f64)>> = Vec::new();
    for (fd, fl) in [(1.4, 0.0), (1.2, 1.6), (1.2, 1.0), (1.2, 0.5), (0.9, 0.0)] {
        sets.push(vec![(d, fd), (l, fl)]);
        for sign in [1.0, -1.0] {
            match lateral.as_slice() {
                [x] => sets.push(vec![(d, fd), (l, fl), (*x, sign)]),
                [x, y, ..] => {
                    sets.push(vec![(d, fd), (l, fl), (*x, sign), (*y, 0.3 * sign)]);
                    sets.push(vec![(d, fd), (l, fl), (*x, 0.3 * sign), (*y, sign)]);
                }
                [] => {}
            }
        }
    }
    let n = sets.len();
    for (k, items) in sets.into_iter().enumerate() {
        let items: Vec<_> = items.into_iter().filter(|(_, f)| *f != 0.0).collect();
        m.add_combo(&format!("U{}", k + 1), ComboType::LinearAdd, &items);
    }
    n
}

/// The model with every frame section made a reinforced concrete rectangle
/// (columns 0.5 × 0.5 m, other members 0.6 × 0.35 m).
fn concrete_variant(mut m: Model) -> Model {
    let conc = m.materials.iter().find(|(_, x)| x.kind == MaterialKind::Concrete).map(|(id, _)| id).expect("a concrete material");
    let ids: Vec<_> = m.sections.ids().collect();
    for id in ids {
        let s = &mut m.sections[id];
        s.material = conc;
        s.shape = if s.name.contains("COL") { SectionShape::Rectangle { depth: 0.5, width: 0.5 } } else { SectionShape::Rectangle { depth: 0.6, width: 0.35 } };
    }
    m
}

struct Compared {
    members: usize,
    values: usize,
    max_increase: f64,
    mean_increase: f64,
    enum_ms: f64,
    env_ms: f64,
    /// Values below the enumeration value, and the largest shortfall (negative).
    below: usize,
    worst: f64,
}

/// Designs `kind` both ways and checks that no envelope value is below the
/// enumeration value of the same member.
fn compare(label: &str, model: &Model, settings: &DesignSettings, kind: DesignKind) -> Compared {
    let mut s = Session::with_design(model.clone(), settings.clone());
    let results = s.analyze().expect("analysis");
    let mut env_settings = settings.clone();
    env_settings.mode = DesignMode::Envelope;
    let a = run_design(kind, &s.model, &results, 1, settings);
    let b = run_design(kind, &s.model, &results, 1, &env_settings);
    assert!(b.envelope.is_some() && a.envelope.is_none());
    assert_eq!(a.rows.len(), b.rows.len());
    let (mut values, mut max_inc, mut sum_inc) = (0usize, 0.0f64, 0.0f64);
    let (mut below, mut worst) = (0usize, 0.0f64);
    for (x, y) in a.rows.iter().zip(&b.rows) {
        assert_eq!(x.frame, y.frame);
        assert_eq!(x.is_checked(), y.is_checked(), "{label}: frame {} checked in one mode only", x.frame_name);
        let pairs = [(x.ratio, y.ratio), (x.color_ratio, y.color_ratio), (x.as_top, y.as_top), (x.as_bottom, y.as_bottom), (x.av_s, y.av_s), (x.rho, y.rho)];
        for (k, (e, v)) in pairs.into_iter().enumerate() {
            let (Some(e), Some(v)) = (e, v) else { continue };
            // A column whose reinforcement was designed has a ratio of about 1 in
            // both modes (to the tolerance of the design iteration): its steel
            // ratio is what is compared.
            if k < 2 && x.rho.is_some() && e.min(v) > 0.99 {
                continue;
            }
            if v < e * (1.0 - 1e-9) - 1e-12 {
                if below < 5 {
                    eprintln!("  {label}: frame {} envelope {v} below enumeration {e} (governing {} / {})", x.frame_name, x.governing, y.governing);
                }
                below += 1;
                worst = worst.min(v / e - 1.0);
            }
            // Statistics of the governing (colour) ratio of each member.
            if k == 1 && e > 1e-9 {
                let inc = v / e - 1.0;
                values += 1;
                sum_inc += inc;
                max_inc = max_inc.max(inc);
            }
        }
        if x.status == keystone_design::CheckStatus::Overstressed {
            assert_eq!(y.status, keystone_design::CheckStatus::Overstressed, "{label}: frame {} fails only in enumeration", x.frame_name);
        }
    }
    // The envelope run names its own combinations and keeps them with the run.
    if let Some(src) = b.rows.iter().find_map(|r| r.source) {
        assert!(b.source_name(&s.model, src).starts_with("Envelope"));
    }
    Compared {
        members: a.rows.len(),
        values,
        max_increase: max_inc,
        mean_increase: if values > 0 { sum_inc / values as f64 } else { 0.0 },
        enum_ms: a.elapsed_ms,
        env_ms: b.elapsed_ms,
        below,
        worst,
    }
}

#[test]
fn design_envelope_is_never_below_enumeration() {
    let (mut total, mut below) = (0, 0);
    for name in ["portal.ksm", "building.ksm", "slab.ksm"] {
        let mut steel = verification_model(name);
        many_combinations(&mut steel);
        let concrete = concrete_variant(steel.clone());
        let mut ec = DesignSettings::default();
        ec.set_steel_choice(SteelCodeChoice::En1993);
        ec.set_concrete_code(ConcreteCode::En1992_1_1);
        let mut runs = vec![
            ("AISC 360-16", &steel, DesignSettings::default(), DesignKind::Steel),
            ("EN 1993-1-1", &steel, ec.clone(), DesignKind::Steel),
            ("ACI 318-19", &concrete, DesignSettings::default(), DesignKind::Concrete),
        ];
        // EN 1992-1-1 column design is slow without optimisation: one model
        // unless KEYSTONE_ENVELOPE_ALL is set.
        if name == "portal.ksm" || std::env::var("KEYSTONE_ENVELOPE_ALL").is_ok() {
            runs.push(("EN 1992-1-1", &concrete, ec.clone(), DesignKind::Concrete));
        }
        for (code, model, settings, kind) in runs {
            let label = format!("{name} {code}");
            let c = compare(&label, model, &settings, kind);
            eprintln!(
                "{label}: {} combinations, {} members; governing ratio envelope/enumeration: mean +{:.2} %, max +{:.2} % ({} ratios); design {:.1} ms enumeration, {:.1} ms envelope",
                model.combos.len(),
                c.members,
                100.0 * c.mean_increase,
                100.0 * c.max_increase,
                c.values,
                c.enum_ms,
                c.env_ms
            );
            assert!(c.values > 0, "{label}: nothing compared");
            if c.below > 0 {
                eprintln!("  {label}: {} value(s) below enumeration, worst {:.2} %", c.below, 100.0 * c.worst);
            }
            total += c.values;
            below += c.below;
        }
    }
    assert!(total > 500, "{total} member ratios compared");
    assert_eq!(below, 0, "envelope values below enumeration (see above)");
}

#[test]
fn design_progress_counts_every_member_and_matches_a_plain_run() {
    let mut s = Session::new(verification_model("building.ksm"));
    let results = s.analyze().unwrap();
    let settings = DesignSettings::default();
    let progress = Arc::new(DesignProgress::new(0));
    let run = run_design_with_progress(DesignKind::Steel, &s.model, &results, 1, &settings, progress.clone()).expect("not cancelled");
    let members = keystone_session::design::member_count(&s.model, DesignKind::Steel);
    assert_eq!(progress.total(), members);
    assert_eq!(progress.done(), members);
    assert_eq!(progress.fraction(), 1.0);
    let plain = run_design(DesignKind::Steel, &s.model, &results, 1, &settings);
    let json = |r: &keystone_session::DesignRun| match &r.output {
        keystone_session::RunOutput::Steel(c) => serde_json::to_string(c).unwrap(),
        keystone_session::RunOutput::Concrete(c) => serde_json::to_string(c).unwrap(),
    };
    assert_eq!(json(&run), json(&plain), "progress reporting changes no result");
    // A cancelled run stops before designing everything and returns nothing.
    let cancelled = Arc::new(DesignProgress::new(0));
    cancelled.cancel();
    assert!(run_design_with_progress(DesignKind::Steel, &s.model, &results, 1, &settings, cancelled.clone()).is_err());
    assert!(cancelled.done() < members);
}

#[test]
fn cancelling_a_design_keeps_the_previous_results() {
    let mut s = Session::new(verification_model("building.ksm"));
    s.analyze().unwrap();
    let before = s.run_design(DesignKind::Steel).unwrap().rows.clone();
    let rev = s.design.rev;
    match s.start_design(DesignKind::Steel, || {}) {
        DesignStart::Started { members } => assert_eq!(members, before.len()),
        other => panic!("{other:?}"),
    }
    let p = s.design_progress().expect("a running design");
    assert_eq!((p.kind, p.total), (DesignKind::Steel, before.len()));
    assert_eq!(s.cancel_design(), Some(DesignKind::Steel));
    assert!(s.design_progress().is_some_and(|p| p.cancelling));
    let t0 = Instant::now();
    loop {
        assert!(t0.elapsed() < Duration::from_secs(60), "the design did not stop");
        match s.poll_design() {
            DesignPoll::Cancelled { kind } => {
                assert_eq!(kind, DesignKind::Steel);
                break;
            }
            DesignPoll::Running => std::thread::sleep(Duration::from_millis(2)),
            other => panic!("unexpected {other:?}"),
        }
    }
    assert!(s.design_progress().is_none());
    assert_eq!(s.design.rev, rev, "the previous run was not replaced");
    let kept = s.valid_run(DesignKind::Steel).expect("the previous run");
    assert_eq!(kept.rows, before);
    // A design waiting for an analysis is cancelled before it starts.
    let mut w = Session::new(verification_model("portal.ksm"));
    assert_eq!(w.start_design(DesignKind::Steel, || {}), DesignStart::WaitingForAnalysis);
    assert_eq!(w.cancel_design(), Some(DesignKind::Steel));
    while w.is_analysing() {
        let _ = w.poll_analysis();
        std::thread::sleep(Duration::from_millis(2));
    }
    let _ = w.poll_analysis();
    assert_eq!(w.design_to_start(), None);
}
