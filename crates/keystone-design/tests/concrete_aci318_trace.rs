//! Calculation traces of the ACI 318-19 design: the sheet shows the same
//! numbers as the design result, every placeholder is resolved, the
//! pass/fail state agrees with the status and the trace survives JSON.
//!
//! Models as in `aci318_end_to_end.rs`: f'c = 28 MPa, fy = fyt = 420 MPa,
//! bar centres 60 mm from the faces.

use keystone_core::{
    AnalysisOptions, FrameLoadKind, FrameSection, LoadDirection, Model, PatternType, ResultSource,
    SectionShape, restraint, templates,
};
use keystone_design::concrete::aci318::*;
use keystone_design::common::trace::{
    CheckTrace, Comparison, TraceSection, TraceStep, TraceUnit, TraceValue, substitute, symbolic,
};
use keystone_design::{CheckStatus, EnvelopeSide};
use std::f64::consts::PI;

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= rel * expected.abs().max(1e-12),
        "{what}: got {actual}, expected {expected} (rel. tol {rel})"
    );
}

/// Simply supported 8 m beam, 300 × 600 mm, factored `w` (no self-weight).
fn concrete_beam(w: f64) -> (Model, ResultSource) {
    let mut m = templates::continuous_beam(&[8.0]);
    let conc = m.materials.find("CONC").unwrap();
    let beam = m.sections.find("BEAM").unwrap();
    m.sections[beam].material = conc;
    m.sections[beam].shape = SectionShape::Rectangle {
        depth: 0.6,
        width: 0.3,
    };
    let dead = m.patterns.find("DEAD").unwrap();
    m.patterns[dead].self_weight = 0.0;
    m.frame_loads.clear();
    let frame = m.frames.first_id().unwrap();
    m.add_frame_load(
        dead,
        frame,
        FrameLoadKind::uniform(LoadDirection::Gravity, w),
    );
    m.options.output_stations = 17;
    let case = m.cases.find("DEAD").unwrap();
    (m, ResultSource::Case(case))
}

/// Pinned–pinned 6 m column, 400 × 400 mm, single curvature.
fn pinned_column(p: f64, m_bottom: f64, m_top: f64) -> (Model, ResultSource) {
    let mut m = Model::new("column");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let conc = m
        .materials
        .insert(keystone_core::Material::concrete("C28", 28.0e6));
    let sec = m.sections.insert(FrameSection::new(
        "C400",
        conc,
        SectionShape::Rectangle {
            depth: 0.4,
            width: 0.4,
        },
    ));
    let base = m.add_joint([0.0, 0.0, 0.0]);
    let top = m.add_joint([0.0, 0.0, 6.0]);
    m.joints[base].restraint = restraint::PINNED;
    m.joints[top].restraint = [true, true, false, false, false, false];
    m.add_frame(base, top, sec);
    let (pat, case) = m.add_pattern_with_case("ULT", PatternType::Dead, 0.0);
    m.add_joint_load(pat, top, [0.0, 0.0, -p, 0.0, -m_top, 0.0]);
    m.add_joint_load(pat, base, [0.0, 0.0, 0.0, 0.0, m_bottom, 0.0]);
    (m, ResultSource::Case(case))
}

fn check_params() -> ConcreteDesignParams {
    ConcreteDesignParams {
        column_mode: ColumnMode::Check,
        column_layout: Some(ColumnLayout::Rectangular {
            bars_along_3: 3,
            bars_along_2: 3,
        }),
        bar_diameter: 0.025,
        // Bar centres 60 mm from the faces (axis distances given).
        nominal_cover: None,
        ..Default::default()
    }
}

fn find_section<'a>(t: &'a CheckTrace, heading: &str) -> &'a TraceSection {
    t.sections
        .iter()
        .find(|s| s.heading.starts_with(heading))
        .unwrap_or_else(|| panic!("no section '{heading}' in {:#?}", headings(t)))
}

fn headings(t: &CheckTrace) -> Vec<&str> {
    t.sections.iter().map(|s| s.heading.as_str()).collect()
}

/// Last value recorded under `symbol` in the section.
fn value(t: &CheckTrace, heading: &str, symbol: &str) -> f64 {
    find_section(t, heading)
        .steps
        .iter()
        .rev()
        .find_map(|s| match s {
            TraceStep::Value {
                symbol: sy, value, ..
            } if sy == symbol => Some(*value),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no value '{symbol}' in section '{heading}'"))
}

fn check_step(t: &CheckTrace, heading: &str, symbol: &str) -> (f64, f64, bool) {
    find_section(t, heading)
        .steps
        .iter()
        .find_map(|s| match s {
            TraceStep::Check {
                symbol: sy,
                value,
                limit,
                passed,
                ..
            } if sy == symbol => Some((*value, *limit, *passed)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no check '{symbol}' in section '{heading}'"))
}

/// Every `{symbol}` of every expression names one of the step's inputs,
/// every input is used, and nothing is left between braces after substitution.
fn assert_no_dangling(t: &CheckTrace) {
    assert!(!t.title.is_empty());
    for sec in &t.sections {
        assert!(!sec.steps.is_empty(), "empty section '{}'", sec.heading);
        for step in &sec.steps {
            let TraceStep::Value {
                symbol,
                expression,
                inputs,
                clause,
                title,
                ..
            } = step
            else {
                continue;
            };
            assert!(!title.is_empty(), "{symbol}: no title");
            assert!(
                clause.is_empty()
                    || clause.starts_with("ACI 318-19")
                    || clause.starts_with("Keystone"),
                "{clause}"
            );
            let mut rest = expression.as_str();
            while let Some(start) = rest.find('{') {
                let len = rest[start..]
                    .find('}')
                    .unwrap_or_else(|| panic!("unclosed brace in '{expression}'"));
                let name = &rest[start + 1..start + len];
                assert!(
                    inputs.iter().any(|i| i.symbol == name),
                    "{}: placeholder {{{name}}} of '{expression}' has no input ({symbol})",
                    sec.heading
                );
                rest = &rest[start + len + 1..];
            }
            assert!(!rest.contains('}'), "stray brace in '{expression}'");
            for i in inputs {
                assert!(
                    expression.contains(&format!("{{{}}}", i.symbol)),
                    "{}: input {} unused in '{expression}'",
                    sec.heading,
                    i.symbol
                );
                assert!(
                    i.value.is_finite(),
                    "{symbol}: input {} = {}",
                    i.symbol,
                    i.value
                );
            }
            let filled = substitute(expression, inputs, |v| format!("{}", v.value));
            assert!(!filled.contains('{') && !filled.contains('}'), "{filled}");
        }
    }
}

// ---- rendering (display units) for the printed example sheets ----------------

fn display(v: f64, unit: TraceUnit) -> String {
    let (x, u) = match unit {
        TraceUnit::Dimensionless => (v, ""),
        TraceUnit::Length => (v * 1e3, " mm"),
        TraceUnit::Area => (v * 1e6, " mm²"),
        TraceUnit::SectionModulus => (v * 1e9, " mm³"),
        TraceUnit::Inertia => (v * 1e12, " mm⁴"),
        TraceUnit::Warping => (v * 1e18, " mm⁶"),
        TraceUnit::Force => (v / 1e3, " kN"),
        TraceUnit::Moment => (v / 1e3, " kN·m"),
        TraceUnit::Stress => (v / 1e6, " MPa"),
        TraceUnit::ForcePerLength => (v / 1e3, " kN/m"),
        TraceUnit::AreaPerLength => (v * 1e3, " mm²/mm"),
    };
    let s = if x != 0.0 && (x.abs() >= 1e6 || x.abs() < 1e-3) {
        format!("{x:.4e}")
    } else {
        format!("{x:.4}")
    };
    format!("{s}{u}")
}

fn render(t: &CheckTrace) -> String {
    let mut out = format!("{}\n", t.title);
    for sec in &t.sections {
        out.push_str(&format!("\n## {}\n", sec.heading));
        for step in &sec.steps {
            match step {
                TraceStep::Value {
                    clause,
                    symbol,
                    expression,
                    inputs,
                    value,
                    unit,
                    ..
                } => {
                    let sym = symbolic(expression);
                    let val = display(*value, *unit);
                    if sym == *symbol {
                        out.push_str(&format!("  {symbol} = {val}   [{clause}]\n"));
                    } else {
                        let sub = substitute(expression, inputs, |v| display(v.value, v.unit));
                        out.push_str(&format!(
                            "  {symbol} = {sym}\n      = {sub}\n      = {val}   [{clause}]\n"
                        ));
                    }
                }
                TraceStep::Check {
                    clause,
                    title,
                    symbol,
                    value,
                    limit,
                    comparison,
                    passed,
                } => {
                    out.push_str(&format!(
                        "  CHECK {title}: {symbol} = {value:.6} {} {limit:.6} → {}   [{clause}]\n",
                        comparison.symbol(),
                        if *passed { "OK" } else { "NOT OK" }
                    ));
                }
                TraceStep::Note(n) => out.push_str(&format!("  note: {n}\n")),
            }
        }
    }
    out
}

// ---- JSON round trip (the trace types serialise; rebuild from the value) -------

fn unit_of(s: &str) -> TraceUnit {
    match s {
        "Dimensionless" => TraceUnit::Dimensionless,
        "Length" => TraceUnit::Length,
        "Area" => TraceUnit::Area,
        "SectionModulus" => TraceUnit::SectionModulus,
        "Inertia" => TraceUnit::Inertia,
        "Warping" => TraceUnit::Warping,
        "Force" => TraceUnit::Force,
        "Moment" => TraceUnit::Moment,
        "Stress" => TraceUnit::Stress,
        "ForcePerLength" => TraceUnit::ForcePerLength,
        "AreaPerLength" => TraceUnit::AreaPerLength,
        other => panic!("unit {other}"),
    }
}

fn comparison_of(s: &str) -> Comparison {
    match s {
        "LessOrEqual" => Comparison::LessOrEqual,
        "Less" => Comparison::Less,
        "GreaterOrEqual" => Comparison::GreaterOrEqual,
        "Greater" => Comparison::Greater,
        other => panic!("comparison {other}"),
    }
}

fn trace_from_json(v: &serde_json::Value) -> CheckTrace {
    let s = |v: &serde_json::Value| v.as_str().unwrap().to_string();
    let f = |v: &serde_json::Value| v.as_f64().unwrap();
    CheckTrace {
        title: s(&v["title"]),
        edition: v.get("edition").and_then(|e| e.as_str()).map(|e| e.parse().unwrap()),
        sections: v["sections"]
            .as_array()
            .unwrap()
            .iter()
            .map(|sec| TraceSection {
                heading: s(&sec["heading"]),
                steps: sec["steps"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|step| {
                        if let Some(n) = step.get("Note") {
                            TraceStep::Note(s(n))
                        } else if let Some(x) = step.get("Value") {
                            TraceStep::Value {
                                clause: s(&x["clause"]),
                                title: s(&x["title"]),
                                symbol: s(&x["symbol"]),
                                expression: s(&x["expression"]),
                                inputs: x["inputs"]
                                    .as_array()
                                    .unwrap()
                                    .iter()
                                    .map(|i| TraceValue {
                                        symbol: s(&i["symbol"]),
                                        value: f(&i["value"]),
                                        unit: unit_of(i["unit"].as_str().unwrap()),
                                    })
                                    .collect(),
                                value: f(&x["value"]),
                                unit: unit_of(x["unit"].as_str().unwrap()),
                            }
                        } else {
                            let x = &step["Check"];
                            TraceStep::Check {
                                clause: s(&x["clause"]),
                                title: s(&x["title"]),
                                symbol: s(&x["symbol"]),
                                value: f(&x["value"]),
                                limit: f(&x["limit"]),
                                comparison: comparison_of(x["comparison"].as_str().unwrap()),
                                passed: x["passed"].as_bool().unwrap(),
                            }
                        }
                    })
                    .collect(),
            })
            .collect(),
    }
}

fn assert_round_trip(d: &ConcreteDesign) {
    let json = serde_json::to_string(d).unwrap();
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let back = trace_from_json(&v["trace"]);
    let orig = d.trace.as_ref().unwrap();
    // serde_json parses decimals to within one ulp: compare numbers to 1e-15.
    let same = |a: f64, b: f64| (a - b).abs() <= 1e-15 * a.abs().max(b.abs());
    let num = |s: &TraceStep| -> Vec<f64> {
        match s {
            TraceStep::Value { inputs, value, .. } => {
                inputs.iter().map(|i| i.value).chain([*value]).collect()
            }
            TraceStep::Check { value, limit, .. } => vec![*value, *limit],
            TraceStep::Note(_) => Vec::new(),
        }
    };
    let strip = |s: &TraceStep| -> TraceStep {
        let mut s = s.clone();
        match &mut s {
            TraceStep::Value { inputs, value, .. } => {
                *value = 0.0;
                inputs.iter_mut().for_each(|i| i.value = 0.0);
            }
            TraceStep::Check { value, limit, .. } => (*value, *limit) = (0.0, 0.0),
            TraceStep::Note(_) => {}
        }
        s
    };
    assert_eq!(back.title, orig.title);
    assert_eq!(headings(&back), headings(orig));
    assert_eq!(back.steps().count(), orig.steps().count());
    for (a, b) in back.steps().zip(orig.steps()) {
        assert_eq!(strip(a), strip(b));
        let (na, nb) = (num(a), num(b));
        assert!(
            na.iter().zip(&nb).all(|(x, y)| same(*x, *y)),
            "{a:?} vs {b:?}"
        );
    }
    assert_eq!(back.all_passed(), orig.all_passed());
}

// ---- tests --------------------------------------------------------------------

#[test]
fn beam_trace_matches_the_design() {
    let (m, source) = concrete_beam(40.0e3);
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let params = ConcreteDesignParams::default();
    let d = design_frame(&m, frame, &results, &[source], &params);
    assert_eq!(d.status, CheckStatus::Pass);
    let beam = d.beam.as_ref().unwrap();
    let t = d.trace.as_ref().expect("governing trace");
    assert!(
        t.title.contains("governing: bottom flexure (+M3)"),
        "{}",
        t.title
    );
    assert!(t.title.contains("x = 4.000 m"), "{}", t.title);
    assert_eq!(t.all_passed(), d.status == CheckStatus::Pass);
    assert_no_dangling(t);
    println!("{}", render(t));

    // Midspan (hand values in aci318_end_to_end.rs): Mu = 320 kN·m,
    // a = 101.8167 mm, As = 1730.884 mm², c = a/0.85, εt = 0.003(d − c)/c.
    let mid = &beam.stations[8];
    let pos = &mid.positive.as_ref().unwrap().value;
    let fl = "Flexure, +M3";
    assert_eq!(value(t, "Materials", "β1"), 0.85);
    assert_eq!(value(t, "Section", "d,bot"), beam.d_bottom);
    assert_eq!(value(t, "Demands", "Mu+"), pos.mu);
    assert_eq!(value(t, "Demands", "Mu−"), 0.0);
    assert_eq!(value(t, fl, "Mu"), pos.mu);
    assert_close(value(t, fl, "a"), 0.101_816_7, 1e-6, "a");
    assert_eq!(value(t, fl, "As"), pos.as_strength);
    assert_close(value(t, fl, "As"), 1730.884e-6, 1e-5, "As");
    assert_eq!(value(t, fl, "As,min"), pos.as_min);
    assert_eq!(value(t, fl, "c"), pos.c);
    assert_eq!(value(t, fl, "εt"), pos.eps_t.unwrap());
    assert_eq!(value(t, fl, "φ"), pos.phi);
    assert_eq!(value(t, fl, "As,req"), mid.as_bottom);
    let (eps, lim, ok) = check_step(t, fl, "εt");
    assert!(ok && eps > lim);
    assert!(check_step(t, fl, "As,req").2);
    // The quadratic is shown with the inputs it used.
    let step = find_section(t, fl)
        .steps
        .iter()
        .find(|s| matches!(s, TraceStep::Value { symbol, .. } if symbol == "a"))
        .unwrap();
    let TraceStep::Value { expression, .. } = step else {
        unreachable!()
    };
    assert_eq!(symbolic(expression), "d − √(d² − 2·Mu/(φ·0.85·f'c·b))");

    // Support: Vu = 160 kN, Vc = 145.728 kN, Av/s = 0.298084 mm²/mm, s,max = 270 mm.
    let support = &beam.stations[0];
    let sh = &support.shear.as_ref().unwrap().value;
    let ts = trace_frame_at(&m, frame, &results, source, EnvelopeSide::Max, 0, &params).unwrap();
    assert_no_dangling(&ts);
    assert!(ts.all_passed());
    assert_eq!(value(&ts, "Demands", "Vu"), sh.vu);
    assert_eq!(value(&ts, "Shear V2", "Vc"), sh.vc);
    assert_close(value(&ts, "Shear V2", "Vc"), 145.728e3, 1e-5, "Vc");
    assert_eq!(value(&ts, "Shear V2", "φVc"), 0.75 * sh.vc);
    assert_eq!(value(&ts, "Shear V2", "Vs"), sh.vs);
    assert_eq!(value(&ts, "Shear V2", "Av/s"), sh.av_s_strength);
    assert_eq!(value(&ts, "Shear V2", "Av,min/s"), sh.av_s_min);
    assert_eq!(value(&ts, "Shear V2", "Av/s,req"), support.av_s);
    assert_close(support.av_s, 0.298_083_6e-3, 1e-5, "Av/s");
    assert_eq!(value(&ts, "Shear V2", "s,max"), sh.s_max);
    let (vu, limit, ok) = check_step(&ts, "Shear V2", "Vu");
    assert!(ok && vu == sh.vu && limit == sh.phi_vn_max);
    let tors = &support.torsion.as_ref().unwrap().value;
    assert_eq!(value(&ts, "Torsion", "φTth"), tors.phi_tth);

    // Out-of-range station and a wrong source give no trace.
    assert!(trace_frame_at(&m, frame, &results, source, EnvelopeSide::Max, 99, &params).is_none());
    assert_round_trip(&d);
}

#[test]
fn envelope_min_side_traces_the_top_steel() {
    let (m, source) = concrete_beam(40.0e3);
    let mut m2 = m.clone();
    let c1 = m2.add_combo("D", keystone_core::ComboType::LinearAdd, &[(source, 1.0)]);
    let c2 = m2.add_combo(
        "-0.5D",
        keystone_core::ComboType::LinearAdd,
        &[(source, -0.5)],
    );
    let env = m2.add_combo(
        "ENV",
        keystone_core::ComboType::Envelope,
        &[
            (ResultSource::Combo(c1), 1.0),
            (ResultSource::Combo(c2), 1.0),
        ],
    );
    let results = keystone_solver::analyze(&m2).unwrap();
    let frame = m2.frames.first_id().unwrap();
    let params = ConcreteDesignParams::default();
    let src = ResultSource::Combo(env);
    let d = design_frame(&m2, frame, &results, &[src], &params);
    let mid = &d.beam.as_ref().unwrap().stations[8];
    let t = trace_frame_at(&m2, frame, &results, src, EnvelopeSide::Min, 8, &params).unwrap();
    assert!(t.title.contains("ENV (min)"), "{}", t.title);
    assert_no_dangling(&t);
    assert_eq!(
        value(&t, "Demands", "Mu−"),
        mid.negative.as_ref().unwrap().value.mu
    );
    assert_eq!(value(&t, "Flexure, −M3", "As,req"), mid.as_top);
    assert_close(mid.as_top, 820.52e-6, 1e-4, "As top");
    let t = trace_frame_at(&m2, frame, &results, src, EnvelopeSide::Max, 8, &params).unwrap();
    assert_eq!(value(&t, "Flexure, +M3", "As,req"), mid.as_bottom);
}

#[test]
fn overloaded_beam_trace_fails_like_the_status() {
    // 400 kN/m: Mu = 3200 kN·m at midspan, Vu = 1600 kN at the supports.
    let (m, source) = concrete_beam(400.0e3);
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let params = ConcreteDesignParams::default();
    let d = design_frame(&m, frame, &results, &[source], &params);
    assert_eq!(d.status, CheckStatus::Overstressed);
    let t = d.trace.as_ref().unwrap();
    assert!(!t.all_passed());
    assert_no_dangling(t);
    assert_round_trip(&d);
    // Every station: the trace fails exactly where the design reports a failure.
    let beam = d.beam.as_ref().unwrap();
    for (k, st) in beam.stations.iter().enumerate() {
        let t = trace_frame_at(&m, frame, &results, source, EnvelopeSide::Max, k, &params).unwrap();
        assert_no_dangling(&t);
        let failed = st
            .positive
            .as_ref()
            .is_some_and(|g| g.value.failure.is_some())
            || st
                .negative
                .as_ref()
                .is_some_and(|g| g.value.failure.is_some())
            || st.shear.as_ref().is_some_and(|g| g.value.failure.is_some())
            || st
                .torsion
                .as_ref()
                .is_some_and(|g| g.value.failure.is_some());
        assert_eq!(t.all_passed(), !failed, "station {k}");
        if let Some(g) = &st.positive {
            assert_eq!(value(&t, "Flexure, +M3", "As,req"), g.value.as_required);
            if g.value.doubly {
                assert_eq!(value(&t, "Flexure, +M3", "A's"), g.value.as_compression);
                assert_eq!(value(&t, "Flexure, +M3", "f's"), g.value.fs_compression);
            }
        }
    }
    // x = 0.5 m: Mu = 750 kN·m > φMn,tc = 497 kN·m is doubly reinforced
    // (A's ≈ 1480 mm², As ≈ 4280 mm² < 4 %·b·d) and passes.
    let st = &beam.stations[1];
    let g = st.positive.as_ref().unwrap();
    assert!(g.value.doubly && g.value.failure.is_none(), "{:?}", g.value);
}

#[test]
fn slender_column_trace_matches_the_design() {
    let (m, source) = pinned_column(1000.0e3, 100.0e3, 50.0e3);
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let params = check_params();
    let d = design_frame(&m, frame, &results, &[source], &params);
    assert_eq!(d.status, CheckStatus::Pass);
    let col = d.column.as_ref().unwrap();
    let t = d.trace.as_ref().unwrap();
    assert!(
        t.title.contains("governing: P-M2-M3 interaction"),
        "{}",
        t.title
    );
    assert!(t.all_passed());
    assert_no_dangling(t);
    println!("{}", render(t));

    assert_eq!(value(t, "Section and reinforcement", "Ast"), col.as_total);
    assert_eq!(value(t, "Section and reinforcement", "ρ"), col.rho);
    assert_eq!(value(t, "Axial strength", "Po"), col.po);
    assert_eq!(value(t, "Axial strength", "φPn,max"), col.phi_pn_max);
    assert_eq!(value(t, "Axial strength", "φPnt"), col.phi_pnt);

    // About local 3: kℓu/r = 51.96, Cm = 0.8, Pc = 3636.41 kN, δ = 1.263149, Mc = 126.315 kN·m.
    let m3 = col.slenderness.iter().find(|s| s.axis == "M3").unwrap();
    let s3 = "Slenderness, bending about local 3";
    assert_eq!(value(t, s3, "kℓu/r"), m3.klu_r);
    assert_close(value(t, s3, "kℓu/r"), 51.96, 1e-3, "kℓu/r");
    assert_eq!(value(t, s3, "λlim"), m3.limit);
    assert_eq!(value(t, s3, "M1/M2"), m3.m1_m2);
    assert_eq!(value(t, s3, "Cm"), m3.cm);
    assert_close(
        value(t, s3, "Ieff") * 4700.0 * 28f64.sqrt() * 1e6,
        m3.ei,
        1e-12,
        "EI",
    );
    assert_eq!(value(t, s3, "Pc"), m3.pc);
    assert_close(value(t, s3, "Pc"), 3_636.41e3, 1e-5, "Pc");
    assert_eq!(value(t, s3, "δ"), m3.delta.unwrap());
    assert_eq!(value(t, s3, "Mc"), m3.mc);
    assert!(check_step(t, s3, "Pu").2);
    // About local 2: M2,min governs with Cm = 1.
    let m2 = col.slenderness.iter().find(|s| s.axis == "M2").unwrap();
    let s2 = "Slenderness, bending about local 2";
    assert_eq!(value(t, s2, "M2,min"), m2.m2_min);
    assert_eq!(value(t, s2, "Cm"), 1.0);
    assert_eq!(value(t, s2, "Mc"), m2.mc);

    // Design actions and the radial ratio.
    let g = d.governing.as_ref().unwrap();
    assert_eq!(value(t, "Design actions", "Pu"), g.design[0]);
    assert_eq!(value(t, "Design actions", "Mu2"), g.design[1]);
    assert_eq!(value(t, "Design actions", "Mu3"), g.design[2]);
    let ax = "Axial force and biaxial bending";
    let cap = col.capacity.unwrap();
    let p = cap.point.unwrap();
    assert_eq!(value(t, ax, "ratio"), col.ratio);
    assert_eq!(value(t, ax, "φ"), col.phi);
    assert_eq!(value(t, ax, "εt"), p.eps_t);
    assert_eq!(value(t, ax, "C,P"), cap.capacity[0]);
    assert_eq!(value(t, ax, "C,M3"), cap.capacity[2]);
    let (r, limit, ok) = check_step(t, ax, "ratio");
    assert!(ok && r == d.ratio.unwrap() && limit == 1.0);
    // The component form of the ratio reproduces it.
    assert_close(g.design[0] / cap.capacity[0], col.ratio, 1e-6, "Pu/C,P");

    // Shear with the axial force about both axes.
    let v2 = &col.shear_2.as_ref().unwrap().value;
    assert_close(v2.nu, 1000.0e3, 1e-9, "Nu");
    assert_close(
        value(t, "Shear V2", "Nu/6Ag"),
        1000.0e3 / (6.0 * 0.16),
        1e-12,
        "Nu/6Ag",
    );
    assert_eq!(value(t, "Shear V2", "Vc"), v2.vc);
    assert!(find_section(t, "Shear V3").steps.len() > 5);
    assert!(find_section(t, "Torsion threshold").steps.len() > 2);

    // The same station traced on its own gives the same sheet.
    let fr = results
        .envelope(source)
        .unwrap()
        .0
        .frames
        .get(&frame)
        .unwrap();
    let k = fr.stations.iter().position(|&x| x == g.station).unwrap();
    let again = trace_frame_at(&m, frame, &results, source, EnvelopeSide::Max, k, &params).unwrap();
    assert_eq!(value(&again, ax, "ratio"), col.ratio);
    assert_eq!(again.sections, t.sections);
    assert_round_trip(&d);
}

#[test]
fn column_design_mode_trace_and_overload() {
    let (m, source) = pinned_column(2200.0e3, 150.0e3, 150.0e3);
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let params = ConcreteDesignParams {
        unsupported_ratio_33: 0.3,
        unsupported_ratio_22: 0.3,
        ..Default::default()
    };
    let d = design_frame(&m, frame, &results, &[source], &params);
    assert_eq!(d.status, CheckStatus::Pass);
    let col = d.column.as_ref().unwrap();
    let t = d.trace.as_ref().unwrap();
    assert!(t.all_passed());
    assert_no_dangling(t);
    assert_eq!(value(t, "Section and reinforcement", "ρ"), col.rho);
    assert_eq!(value(t, "Section and reinforcement", "Ab"), col.bar_area);
    let ax = "Axial force and biaxial bending";
    assert_eq!(value(t, ax, "ratio"), col.ratio);
    assert!(col.ratio > 0.995);
    // Short column: no magnification, the note says so.
    let s3 = find_section(t, "Slenderness, bending about local 3");
    assert!(
        s3.steps
            .iter()
            .any(|s| matches!(s, TraceStep::Note(n) if n.contains("neglected")))
    );
    // trace_frame_at designs for this source alone: the same single source here.
    let g = d.governing.as_ref().unwrap();
    let fr = results
        .envelope(source)
        .unwrap()
        .0
        .frames
        .get(&frame)
        .unwrap();
    let k = fr.stations.iter().position(|&x| x == g.station).unwrap();
    let again = trace_frame_at(&m, frame, &results, source, EnvelopeSide::Max, k, &params).unwrap();
    assert_eq!(value(&again, ax, "ratio"), col.ratio);

    // Overloaded: 8 % is not enough; the trace fails like the status.
    let (m, source) = pinned_column(6000.0e3, 150.0e3, 150.0e3);
    let results = keystone_solver::analyze(&m).unwrap();
    let d = design_frame(&m, frame, &results, &[source], &params);
    assert_eq!(d.status, CheckStatus::Overstressed);
    let t = d.trace.as_ref().unwrap();
    assert!(!t.all_passed());
    assert_no_dangling(t);
    let (r, _, ok) = check_step(t, ax, "ratio");
    assert!(!ok && r == d.ratio.unwrap());
    assert_round_trip(&d);
}

#[test]
fn unstable_column_trace_fails() {
    // Pu = 3000 kN > 0.75·Pc = 2727 kN about both axes.
    let (m, source) = pinned_column(3000.0e3, 100.0e3, 50.0e3);
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let d = design_frame(&m, frame, &results, &[source], &check_params());
    assert_eq!(d.status, CheckStatus::Overstressed);
    assert!(d.governing.as_ref().unwrap().item.contains("0.75·Pc"));
    let t = d.trace.as_ref().unwrap();
    assert!(!t.all_passed());
    assert_no_dangling(t);
    let (pu, lim, ok) = check_step(t, "Slenderness, bending about local 3", "Pu");
    assert!(!ok && pu >= lim);
}

#[test]
fn unsupported_frames_have_no_trace() {
    let (mut m, source) = concrete_beam(40.0e3);
    let beam = m.sections.find("BEAM").unwrap();
    m.sections[beam].shape = SectionShape::Tee {
        depth: 0.6,
        flange_width: 1.0,
        flange_thickness: 0.15,
        web_thickness: 0.3,
        root_radius: 0.0,
    };
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let params = ConcreteDesignParams::default();
    let d = design_frame(&m, frame, &results, &[source], &params);
    assert!(matches!(d.status, CheckStatus::NotSupported(_)));
    assert!(d.trace.is_none());
    assert!(trace_frame_at(&m, frame, &results, source, EnvelopeSide::Max, 0, &params).is_none());
}

#[test]
fn sway_and_circular_columns_are_traced() {
    let (mut m, source) = pinned_column(1000.0e3, 100.0e3, 50.0e3);
    let sec = m.sections.find("C400").unwrap();
    m.sections[sec].shape = SectionShape::Circle { diameter: 0.45 };
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    for sway in [false, true] {
        let params = ConcreteDesignParams {
            sway,
            ..Default::default()
        };
        let d = design_frame(&m, frame, &results, &[source], &params);
        let t = d.trace.as_ref().unwrap();
        assert_no_dangling(t);
        assert_eq!(t.all_passed(), d.status == CheckStatus::Pass);
        let col = d.column.as_ref().unwrap();
        assert_eq!(
            value(t, "Axial force and biaxial bending", "ratio"),
            col.ratio
        );
        assert_eq!(
            value(t, "Section and reinforcement", "Ag"),
            PI * 0.45 * 0.45 / 4.0
        );
        assert_eq!(value(t, "Shear V2", "d"), 0.8 * 0.45);
        if sway {
            let s = find_section(t, "Slenderness (sway storey)");
            assert!(
                s.steps
                    .iter()
                    .any(|s| matches!(s, TraceStep::Note(n) if n.contains("exceeds 22")))
            );
        } else {
            assert_eq!(
                value(t, "Slenderness, bending about local 3", "δ"),
                col.slenderness[0].delta.unwrap()
            );
        }
    }
}
