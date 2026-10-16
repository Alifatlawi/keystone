//! AISC 360-16 calculation traces: the trace of the governing point matches
//! the member check numbers, every formula only refers to its own inputs,
//! pass/fail agrees with the check status, and traces survive a JSON round
//! trip.

use keystone_core::{
    FrameLoadKind, LoadDirection, Material, Model, ResultSource, SectionShape, templates,
};
use keystone_design::common::trace::{
    CheckTrace, Comparison, TraceSection, TraceStep, TraceUnit, TraceValue, substitute, symbolic,
};
use keystone_design::*;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Simply supported 8 m span carrying a factored 25 kN/m uniform load, using
/// the 450 mm test beam (same model as the end-to-end tests).
fn simple_beam() -> (Model, ResultSource) {
    let mut m = templates::continuous_beam(&[8.0]);
    let beam = m.sections.find("BEAM").unwrap();
    m.sections[beam].shape = SectionShape::ISection {
        depth: 0.45,
        flange_width: 0.2,
        flange_thickness: 0.016,
        web_thickness: 0.0095,
        root_radius: 0.0,
    };
    let dead = m.patterns.find("DEAD").unwrap();
    m.patterns[dead].self_weight = 0.0;
    m.frame_loads.clear();
    let frame = m.frames.first_id().unwrap();
    m.add_frame_load(
        dead,
        frame,
        FrameLoadKind::uniform(LoadDirection::Gravity, 25.0e3),
    );
    m.options.output_stations = 17;
    let case = m.cases.find("DEAD").unwrap();
    (m, ResultSource::Case(case))
}

/// The value of the step `symbol` in the first section whose heading starts
/// with `heading` (the last such step if it is recorded more than once).
fn value(trace: &CheckTrace, heading: &str, symbol: &str) -> f64 {
    let section = trace
        .sections
        .iter()
        .find(|s| s.heading.starts_with(heading))
        .unwrap_or_else(|| panic!("no section '{heading}' in\n{}", render(trace)));
    section_value(section, symbol)
}

fn section_value(section: &TraceSection, symbol: &str) -> f64 {
    section
        .steps
        .iter()
        .rev()
        .find_map(|s| match s {
            TraceStep::Value {
                symbol: sy, value, ..
            } if sy == symbol => Some(*value),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no value '{symbol}' in section '{}'", section.heading))
}

fn notes(trace: &CheckTrace) -> Vec<&str> {
    trace
        .steps()
        .filter_map(|s| match s {
            TraceStep::Note(n) => Some(n.as_str()),
            _ => None,
        })
        .collect()
}

/// Placeholders `{name}` of an expression; panics on an unclosed brace.
fn placeholders(expression: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = expression;
    while let Some(start) = rest.find('{') {
        let len = rest[start..]
            .find('}')
            .unwrap_or_else(|| panic!("unclosed placeholder in '{expression}'"));
        out.push(&rest[start + 1..start + len]);
        rest = &rest[start + len + 1..];
    }
    assert!(!rest.contains('}'), "stray '}}' in '{expression}'");
    out
}

/// Every Value step only references its own inputs, uses all of them, and
/// holds finite numbers; every Check is consistent.
fn assert_well_formed(trace: &CheckTrace) {
    for section in &trace.sections {
        assert_well_formed_section(section);
    }
}

fn assert_well_formed_section(section: &TraceSection) {
    for step in &section.steps {
        match step {
            TraceStep::Value {
                symbol,
                expression,
                inputs,
                value,
                ..
            } => {
                assert!(
                    value.is_finite(),
                    "{symbol} = {value} in '{}'",
                    section.heading
                );
                let names = placeholders(expression);
                for name in &names {
                    assert!(
                        inputs.iter().any(|i| i.symbol == *name),
                        "'{symbol} = {expression}' refers to {{{name}}} which is not an input \
                         (section '{}')",
                        section.heading
                    );
                }
                for input in inputs {
                    assert!(input.value.is_finite(), "{symbol}: input {}", input.symbol);
                    assert!(
                        names.contains(&input.symbol.as_str()),
                        "'{symbol} = {expression}' does not use its input {} (section '{}')",
                        input.symbol,
                        section.heading
                    );
                }
                let filled = substitute(expression, inputs, |v| format!("{}", v.value));
                assert!(!filled.contains('{'), "unfilled placeholder in '{filled}'");
            }
            TraceStep::Check {
                value,
                limit,
                comparison,
                passed,
                ..
            } => {
                assert!(value.is_finite());
                assert_eq!(*passed, comparison.holds(*value, *limit));
            }
            TraceStep::Note(n) => assert!(!n.is_empty()),
        }
    }
}

/// Plain-text rendering with display units (kN, kN·m, MPa, mm).
fn render(trace: &CheckTrace) -> String {
    let unit_of = |u: TraceUnit| -> (f64, &'static str) {
        match u {
            TraceUnit::Dimensionless => (1.0, ""),
            TraceUnit::Length => (1e3, " mm"),
            TraceUnit::Area => (1e6, " mm²"),
            TraceUnit::SectionModulus => (1e9, " mm³"),
            TraceUnit::Inertia => (1e12, " mm⁴"),
            TraceUnit::Warping => (1e18, " mm⁶"),
            TraceUnit::Force => (1e-3, " kN"),
            TraceUnit::Moment => (1e-3, " kN·m"),
            TraceUnit::Stress => (1e-6, " MPa"),
            TraceUnit::ForcePerLength => (1.0, " kN/m"),
            TraceUnit::AreaPerLength => (1e6, " mm²/m"),
        }
    };
    let number = |v: f64| {
        let a = v.abs();
        if a != 0.0 && !(1e-3..1e6).contains(&a) {
            format!("{v:.4e}")
        } else {
            let s = format!("{v:.4}");
            let s = s.trim_end_matches('0').trim_end_matches('.');
            s.to_string()
        }
    };
    let show = |v: f64, u: TraceUnit| {
        let (f, suffix) = unit_of(u);
        format!("{}{suffix}", number(v * f))
    };
    let mut out = format!("{}\n", trace.title);
    for section in &trace.sections {
        out += &format!("\n== {} ==\n", section.heading);
        for step in &section.steps {
            match step {
                TraceStep::Value {
                    clause,
                    title,
                    symbol,
                    expression,
                    inputs,
                    value,
                    unit,
                } => {
                    let clause = if clause.is_empty() {
                        String::new()
                    } else {
                        format!("[{clause}] ")
                    };
                    let result = show(*value, *unit);
                    if inputs.is_empty() {
                        let lhs = if expression.is_empty() || expression == &number(*value) {
                            format!("{symbol} = {result}")
                        } else {
                            format!("{symbol} = {expression} = {result}")
                        };
                        out += &format!("  {clause}{title}: {lhs}\n");
                    } else {
                        let sym = symbolic(expression);
                        let sub = substitute(expression, inputs, |v: &TraceValue| {
                            let (f, _) = unit_of(v.unit);
                            number(v.value * f)
                        });
                        let single = placeholders(expression).len() == 1
                            && expression.starts_with('{')
                            && expression.ends_with('}');
                        out += &if single {
                            format!("  {clause}{title}: {symbol} = {sym} = {result}\n")
                        } else if sym == *symbol {
                            format!("  {clause}{title}\n      {symbol} = {sub} = {result}\n")
                        } else {
                            format!(
                                "  {clause}{title}\n      {symbol} = {sym}\n      {symbol} = {sub} = {result}\n"
                            )
                        };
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
                    out += &format!(
                        "  [{clause}] CHECK {title}: {symbol} = {} {} {} → {}\n",
                        number(*value),
                        comparison.symbol(),
                        number(*limit),
                        if *passed { "OK" } else { "NOT OK" }
                    );
                }
                TraceStep::Note(n) => out += &format!("  Note: {n}\n"),
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// JSON round trip. The trace types only derive Serialize, so the test rebuilds
// a CheckTrace from the parsed JSON and compares it with the original.
// ---------------------------------------------------------------------------

fn unit_from(v: &serde_json::Value) -> TraceUnit {
    match v.as_str().unwrap() {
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
        other => panic!("unknown unit {other}"),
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
                        if let Some(v) = step.get("Value") {
                            TraceStep::Value {
                                clause: s(&v["clause"]),
                                title: s(&v["title"]),
                                symbol: s(&v["symbol"]),
                                expression: s(&v["expression"]),
                                inputs: v["inputs"]
                                    .as_array()
                                    .unwrap()
                                    .iter()
                                    .map(|i| TraceValue {
                                        symbol: s(&i["symbol"]),
                                        value: f(&i["value"]),
                                        unit: unit_from(&i["unit"]),
                                    })
                                    .collect(),
                                value: f(&v["value"]),
                                unit: unit_from(&v["unit"]),
                            }
                        } else if let Some(c) = step.get("Check") {
                            TraceStep::Check {
                                clause: s(&c["clause"]),
                                title: s(&c["title"]),
                                symbol: s(&c["symbol"]),
                                value: f(&c["value"]),
                                limit: f(&c["limit"]),
                                comparison: match c["comparison"].as_str().unwrap() {
                                    "LessOrEqual" => Comparison::LessOrEqual,
                                    "Less" => Comparison::Less,
                                    "GreaterOrEqual" => Comparison::GreaterOrEqual,
                                    "Greater" => Comparison::Greater,
                                    other => panic!("unknown comparison {other}"),
                                },
                                passed: c["passed"].as_bool().unwrap(),
                            }
                        } else {
                            TraceStep::Note(s(&step["Note"]))
                        }
                    })
                    .collect(),
            })
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// Member traces against the member checks
// ---------------------------------------------------------------------------

#[test]
fn beam_trace_matches_member_check() {
    let (m, source) = simple_beam();
    let results = keystone_solver::analyze(&m).unwrap();
    let c = &check_model(&m, &results, &[source], &SteelDesignSettings::default())[0];
    let t = c.trace.as_ref().expect("checked member has a trace");
    println!("{}", render(t));
    assert_well_formed(t);

    let g = c.governing.as_ref().unwrap();
    let cap = c.capacity.as_ref().unwrap();
    let headings: Vec<&str> = t.sections.iter().map(|s| s.heading.as_str()).collect();
    assert_eq!(
        headings,
        [
            "Material and section properties",
            "Local buckling classification (B4.1)",
            "Required strengths at the point",
            "Axial tension strength (D2)",
            "Flexure about axis 3 (F)",
            "Flexure about axis 2 (F)",
            "Shear along axis 2 (G)",
            "Shear along axis 3 (G)",
            "Combined axial force and flexure (H1.1)",
            "Governing ratio",
        ]
    );
    assert!(
        t.title.contains("AISC 360-16 LRFD") && t.title.contains("x = 4.000 m"),
        "{}",
        t.title
    );

    // Exact equality: the trace runs the same code as the check.
    assert_eq!(value(t, "Material", "Z33"), cap.flexure_33.mp / 345.0e6);
    assert_eq!(value(t, "Required", "Mr33"), g.forces[5]);
    assert_eq!(value(t, "Flexure about axis 3", "Lb"), cap.flexure_33.lb);
    assert_eq!(value(t, "Flexure about axis 3", "Cb"), cap.flexure_33.cb);
    assert_eq!(
        value(t, "Flexure about axis 3", "Lp"),
        cap.flexure_33.lp.unwrap()
    );
    assert_eq!(
        value(t, "Flexure about axis 3", "Lr"),
        cap.flexure_33.lr.unwrap()
    );
    assert_eq!(
        value(t, "Flexure about axis 3", "Mn"),
        cap.flexure_33.nominal
    );
    assert_eq!(
        value(t, "Flexure about axis 3", "Mc"),
        cap.flexure_33.available
    );
    assert_eq!(
        value(t, "Flexure about axis 2", "Mc"),
        cap.flexure_22.available
    );
    assert_eq!(value(t, "Axial tension", "Pc"), cap.tension.available);
    assert_eq!(value(t, "Shear along axis 2", "Vc"), cap.shear_2.available);
    assert_eq!(value(t, "Shear along axis 3", "Vc"), cap.shear_3.available);
    assert_eq!(value(t, "Shear along axis 2", "Vr2/Vc2"), g.shear_2);
    assert_eq!(value(t, "Combined", "Mr33/Mc33"), g.interaction.flexure_33);
    assert_eq!(value(t, "Combined", "ratio(H1)"), g.interaction.ratio);
    assert_eq!(value(t, "Governing", "ratio"), c.ratio);
    // Hand values from end_to_end.rs.
    assert!((value(t, "Flexure about axis 3", "Cb") - 12.5 / 11.0).abs() < 1e-6);
    assert!((value(t, "Governing", "ratio") - 0.838_155).abs() < 1e-5);

    // Branch notes.
    let notes = notes(t);
    assert!(
        notes
            .iter()
            .any(|n| n.contains("Lb exceeds Lr") && n.contains("F2-3")),
        "{notes:?}"
    );
    assert!(
        notes.iter().any(|n| n.contains("F2-3 LTB (elastic)")),
        "{notes:?}"
    );
    assert!(notes.iter().any(|n| n.contains("H1-1b")), "{notes:?}");
    assert!(
        notes
            .iter()
            .any(|n| n.starts_with("Flange, bending about axis 3") && n.contains("compact"))
    );
    assert!(t.all_passed());
    assert_eq!(c.status, CheckStatus::Pass);

    // The same point on demand.
    let frame = m.frames.first_id().unwrap();
    let on_demand = trace_frame_at(
        &m,
        frame,
        &results,
        g.source,
        g.side,
        g.station_index,
        &SteelDesignParams::default(),
    );
    assert_eq!(on_demand.as_ref(), Some(t));
    // Another station: at the support the moment vanishes and shear governs.
    let support = trace_frame_at(
        &m,
        frame,
        &results,
        source,
        EnvelopeSide::Max,
        0,
        &SteelDesignParams::default(),
    )
    .unwrap();
    assert_well_formed(&support);
    assert!(support.title.contains("x = 0.000 m"));
    assert_eq!(value(&support, "Combined", "ratio(H1)"), 0.0);
    assert!((value(&support, "Governing", "ratio") - c.max_shear_2).abs() < 1e-12);
    assert!(
        trace_frame_at(
            &m,
            frame,
            &results,
            source,
            EnvelopeSide::Max,
            999,
            &SteelDesignParams::default()
        )
        .is_none()
    );
}

#[test]
fn asd_overstressed_trace_fails_its_check() {
    let (m, source) = simple_beam();
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let asd = SteelDesignParams {
        method: DesignMethod::Asd,
        ..Default::default()
    };
    let c = check_frame(&m, frame, &results, &[source], &asd);
    assert_eq!(c.status, CheckStatus::Overstressed);
    let t = c.trace.as_ref().unwrap();
    assert_well_formed(t);
    assert!(!t.all_passed());
    assert!(t.title.contains("ASD"));
    // Mc = Mn/Ωb with the substituted form using Ω.
    let mc = t.sections[4]
        .steps
        .iter()
        .find_map(|s| match s {
            TraceStep::Value {
                symbol, expression, ..
            } if symbol == "Mc" => Some(expression.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(symbolic(&mc), "Mn/Ωb");
    assert_eq!(value(t, "Governing", "ratio"), c.ratio);
    assert!((c.ratio - 1.259_746).abs() < 1e-5);
}

#[test]
fn beam_column_trace_shows_compression_branch_and_h1_1a() {
    let (mut m, source) = simple_beam();
    let dead = m.patterns.find("DEAD").unwrap();
    let frame = m.frames.first_id().unwrap();
    let j = m.frames[frame].joint_j;
    m.add_joint_load(dead, j, [-200.0e3, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let results = keystone_solver::analyze(&m).unwrap();
    let c = check_frame(
        &m,
        frame,
        &results,
        &[source],
        &SteelDesignParams::default(),
    );
    let t = c.trace.as_ref().unwrap();
    assert_well_formed(t);
    let cap = c.capacity.as_ref().unwrap();
    let comp = &cap.compression;
    let sec = "Axial compression";
    assert_eq!(value(t, sec, "Lc33"), comp.lc33);
    assert_eq!(value(t, sec, "Lc22/r22"), comp.slenderness_22);
    assert_eq!(value(t, sec, "Fe22"), comp.fe_22);
    assert_eq!(value(t, sec, "Fe,t"), comp.fe_torsional.unwrap());
    assert_eq!(value(t, sec, "Fe"), comp.fe);
    assert_eq!(value(t, sec, "Fcr"), comp.fcr);
    assert_eq!(value(t, sec, "Ae"), comp.ae);
    assert_eq!(value(t, sec, "Pn"), comp.nominal);
    assert_eq!(value(t, sec, "Pc"), comp.available);
    assert_eq!(
        value(t, "Combined", "Pr/Pc"),
        c.governing.as_ref().unwrap().interaction.axial
    );
    assert_eq!(value(t, "Governing", "ratio"), c.ratio);
    let notes = notes(t);
    // Fy/Fe = 5.43 → elastic branch; the slender web is fully effective at Fcr.
    assert!(
        notes
            .iter()
            .any(|n| n.contains("exceeds 2.25") && n.contains("E3-3")),
        "{notes:?}"
    );
    assert!(notes.iter().any(|n| n.contains("E7")), "{notes:?}");
    assert!(
        notes.iter().any(|n| n.contains("full width is effective")),
        "{notes:?}"
    );
    assert!(notes.iter().any(|n| n.contains("H1-1a")), "{notes:?}");
    assert_eq!(c.status, CheckStatus::Overstressed);
    assert!(!t.all_passed());
}

#[test]
fn braced_beam_trace_uses_the_segment_at_the_point() {
    let (m, source) = simple_beam();
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let params = SteelDesignParams {
        unbraced_length_ratio_ltb: 0.5,
        ..Default::default()
    };
    let c = check_frame(&m, frame, &results, &[source], &params);
    let t = c.trace.as_ref().unwrap();
    assert_well_formed(t);
    let cap = c.capacity.as_ref().unwrap();
    assert_eq!(value(t, "Flexure about axis 3", "Lb"), 4.0);
    assert_eq!(value(t, "Flexure about axis 3", "Cb"), cap.flexure_33.cb);
    assert!((cap.flexure_33.cb - 200.0 / 154.0).abs() < 1e-6);
    // Segment [0, 4] of M = 12 500·x·(8 − x): Mmax = M(4), MA = M(1), MB = M(2), MC = M(3).
    for (symbol, expected) in [
        ("Mmax", 200_000.0),
        ("MA", 87_500.0),
        ("MB", 150_000.0),
        ("MC", 187_500.0),
    ] {
        let v = value(t, "Flexure about axis 3", symbol);
        assert!((v - expected).abs() < 1e-6 * expected, "{symbol} = {v}");
    }
    assert_eq!(
        value(t, "Flexure about axis 3", "Mn"),
        cap.flexure_33.nominal
    );
    assert!(
        notes(t).iter().any(|n| n.contains("brace")),
        "{:?}",
        notes(t)
    );
    assert_eq!(value(t, "Governing", "ratio"), c.ratio);
}

#[test]
fn envelope_trace_names_the_side() {
    let (mut m, source) = simple_beam();
    let c1 = m.add_combo("D", keystone_core::ComboType::LinearAdd, &[(source, 1.0)]);
    let c2 = m.add_combo(
        "-0.5D",
        keystone_core::ComboType::LinearAdd,
        &[(source, -0.5)],
    );
    let env = m.add_combo(
        "ENV",
        keystone_core::ComboType::Envelope,
        &[
            (ResultSource::Combo(c1), 1.0),
            (ResultSource::Combo(c2), 1.0),
        ],
    );
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let params = SteelDesignParams::default();
    let c = check_frame(&m, frame, &results, &[ResultSource::Combo(env)], &params);
    let t = c.trace.as_ref().unwrap();
    assert_well_formed(t);
    assert!(t.title.contains("ENV ("), "{}", t.title);
    assert_eq!(value(t, "Governing", "ratio"), c.ratio);
    for side in [EnvelopeSide::Max, EnvelopeSide::Min] {
        let t = trace_frame_at(
            &m,
            frame,
            &results,
            ResultSource::Combo(env),
            side,
            8,
            &params,
        )
        .unwrap();
        assert_well_formed(&t);
    }
}

#[test]
fn all_passed_agrees_with_status_over_many_members() {
    let (base, source) = simple_beam();
    let shapes = [
        SectionShape::ISection {
            depth: 0.45,
            flange_width: 0.2,
            flange_thickness: 0.016,
            web_thickness: 0.0095,
            root_radius: 0.0,
        },
        SectionShape::ISection {
            depth: 0.3,
            flange_width: 0.15,
            flange_thickness: 0.01,
            web_thickness: 0.007,
            root_radius: 0.0,
        },
        SectionShape::ISection {
            depth: 0.6,
            flange_width: 0.25,
            flange_thickness: 0.02,
            web_thickness: 0.006,
            root_radius: 0.0,
        },
        SectionShape::ISection {
            depth: 0.6,
            flange_width: 0.25,
            flange_thickness: 0.02,
            web_thickness: 0.004,
            root_radius: 0.0,
        },
        SectionShape::Channel {
            depth: 0.3,
            flange_width: 0.09,
            flange_thickness: 0.016,
            web_thickness: 0.01,
            root_radius: 0.0,
        },
        SectionShape::Tube {
            depth: 0.25,
            width: 0.15,
            flange_thickness: 0.01,
            web_thickness: 0.01,
            corner_radius: 0.0,
        },
        SectionShape::Tube {
            depth: 0.2,
            width: 0.2,
            flange_thickness: 0.005,
            web_thickness: 0.005,
            corner_radius: 0.0,
        },
        SectionShape::Pipe {
            diameter: 0.219,
            thickness: 0.008,
        },
        SectionShape::Pipe {
            diameter: 0.5,
            thickness: 0.006,
        },
        SectionShape::Rectangle {
            depth: 0.3,
            width: 0.05,
        },
        SectionShape::Circle { diameter: 0.15 },
    ];
    let mut statuses = (0, 0);
    for shape in shapes {
        for (method, axial) in [
            (DesignMethod::Lrfd, 0.0),
            (DesignMethod::Asd, 0.0),
            (DesignMethod::Lrfd, -150.0e3),
            (DesignMethod::Lrfd, 300.0e3),
        ] {
            let mut m = base.clone();
            let beam = m.sections.find("BEAM").unwrap();
            m.sections[beam].shape = shape.clone();
            let frame = m.frames.first_id().unwrap();
            if axial != 0.0 {
                let dead = m.patterns.find("DEAD").unwrap();
                let j = m.frames[frame].joint_j;
                m.add_joint_load(dead, j, [axial, 0.0, 0.0, 0.0, 0.0, 0.0]);
            }
            let results = keystone_solver::analyze(&m).unwrap();
            for params in [
                SteelDesignParams {
                    method,
                    ..Default::default()
                },
                SteelDesignParams {
                    method,
                    unbraced_length_ratio_ltb: 0.25,
                    cb: Some(1.2),
                    ..Default::default()
                },
            ] {
                let c = check_frame(&m, frame, &results, &[source], &params);
                let Some(t) = c.trace.as_ref() else {
                    assert!(
                        matches!(c.status, CheckStatus::NotSupported(_)),
                        "{:?}",
                        c.status
                    );
                    continue;
                };
                assert_well_formed(t);
                assert_eq!(value(t, "Governing", "ratio"), c.ratio, "{shape:?}");
                match c.status {
                    CheckStatus::Pass => {
                        statuses.0 += 1;
                        assert!(t.all_passed(), "{shape:?}\n{}", render(t));
                    }
                    CheckStatus::Overstressed => {
                        statuses.1 += 1;
                        assert!(!t.all_passed(), "{shape:?}\n{}", render(t));
                    }
                    ref s => panic!("{s:?}"),
                }
                let g = c.governing.as_ref().unwrap();
                let again = trace_frame_at(
                    &m,
                    frame,
                    &results,
                    g.source,
                    g.side,
                    g.station_index,
                    &params,
                );
                assert_eq!(again.as_ref(), Some(t));
            }
        }
    }
    assert!(
        statuses.0 > 10 && statuses.1 > 10,
        "both outcomes exercised: {statuses:?}"
    );
}

#[test]
fn trace_round_trips_through_json() {
    let (mut m, source) = simple_beam();
    let dead = m.patterns.find("DEAD").unwrap();
    let frame = m.frames.first_id().unwrap();
    let j = m.frames[frame].joint_j;
    m.add_joint_load(dead, j, [-200.0e3, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let results = keystone_solver::analyze(&m).unwrap();
    let c = check_frame(
        &m,
        frame,
        &results,
        &[source],
        &SteelDesignParams::default(),
    );
    let t = c.trace.as_ref().unwrap();
    let json = serde_json::to_string(t).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    let back = trace_from_json(&parsed);
    assert_traces_equal(&back, t);
    // Rebuilding loses nothing: it serialises to the parsed JSON again.
    assert_eq!(serde_json::to_value(&back).unwrap(), parsed);
    // The whole member check serialises with its trace.
    let check_json = serde_json::to_value(&c).unwrap();
    assert_traces_equal(&trace_from_json(&check_json["trace"]), t);
}

/// Equal text and structure; numbers equal to within a few ulps (serde_json's
/// default float parser is not always correctly rounded).
fn assert_traces_equal(a: &CheckTrace, b: &CheckTrace) {
    let close =
        |x: f64, y: f64| x == y || (x - y).abs() <= 4.0 * f64::EPSILON * x.abs().max(y.abs());
    assert_eq!(a.title, b.title);
    assert_eq!(a.sections.len(), b.sections.len());
    for (sa, sb) in a.sections.iter().zip(&b.sections) {
        assert_eq!(sa.heading, sb.heading);
        assert_eq!(sa.steps.len(), sb.steps.len());
        for (x, y) in sa.steps.iter().zip(&sb.steps) {
            match (x, y) {
                (
                    TraceStep::Value {
                        clause,
                        title,
                        symbol,
                        expression,
                        inputs,
                        value,
                        unit,
                    },
                    TraceStep::Value {
                        clause: c2,
                        title: t2,
                        symbol: s2,
                        expression: e2,
                        inputs: i2,
                        value: v2,
                        unit: u2,
                    },
                ) => {
                    assert_eq!(
                        (clause, title, symbol, expression, unit),
                        (c2, t2, s2, e2, u2)
                    );
                    assert!(close(*value, *v2), "{symbol}: {value} vs {v2}");
                    assert_eq!(inputs.len(), i2.len());
                    for (p, q) in inputs.iter().zip(i2) {
                        assert_eq!((&p.symbol, p.unit), (&q.symbol, q.unit));
                        assert!(
                            close(p.value, q.value),
                            "{}: {} vs {}",
                            p.symbol,
                            p.value,
                            q.value
                        );
                    }
                }
                (
                    TraceStep::Check {
                        clause,
                        title,
                        symbol,
                        value,
                        limit,
                        comparison,
                        passed,
                    },
                    TraceStep::Check {
                        clause: c2,
                        title: t2,
                        symbol: s2,
                        value: v2,
                        limit: l2,
                        comparison: k2,
                        passed: p2,
                    },
                ) => {
                    assert_eq!(
                        (clause, title, symbol, comparison, passed),
                        (c2, t2, s2, k2, p2)
                    );
                    assert!(close(*value, *v2) && close(*limit, *l2));
                }
                (TraceStep::Note(p), TraceStep::Note(q)) => assert_eq!(p, q),
                _ => panic!("step kinds differ: {x:?} vs {y:?}"),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Strength functions: traced and untraced variants agree, for every branch
// ---------------------------------------------------------------------------

#[test]
fn traced_strength_functions_equal_untraced_ones() {
    let steel = Material::steel("S345", 345.0e6, 450.0e6);
    let i = |d: f64, bf: f64, tf: f64, tw: f64| SectionShape::ISection {
        depth: d,
        flange_width: bf,
        flange_thickness: tf,
        web_thickness: tw,
        root_radius: 0.0,
    };
    let shapes = [
        i(0.45, 0.2, 0.016, 0.0095), // compact beam
        i(0.3, 0.3, 0.02, 0.012),    // column
        i(0.6, 0.25, 0.02, 0.006),   // noncompact web (F4), slender in compression
        i(0.6, 0.25, 0.02, 0.004),   // slender web (F5)
        i(0.4, 0.3, 0.012, 0.008),   // noncompact flange (F3-1)
        i(0.4, 0.4, 0.008, 0.008),   // slender flange (F3-2)
        i(0.9, 0.3, 0.012, 0.008),   // noncompact flange with noncompact web
        i(1.2, 0.4, 0.008, 0.006),   // slender flange and web
        SectionShape::Channel {
            depth: 0.2,
            flange_width: 0.075,
            flange_thickness: 0.011,
            web_thickness: 0.008,
            root_radius: 0.0,
        },
        SectionShape::Tube {
            depth: 0.25,
            width: 0.15,
            flange_thickness: 0.01,
            web_thickness: 0.01,
            corner_radius: 0.0,
        },
        SectionShape::Tube {
            depth: 0.15,
            width: 0.25,
            flange_thickness: 0.01,
            web_thickness: 0.01,
            corner_radius: 0.0,
        },
        SectionShape::Tube {
            depth: 0.2,
            width: 0.2,
            flange_thickness: 0.006,
            web_thickness: 0.006,
            corner_radius: 0.0,
        },
        SectionShape::Tube {
            depth: 0.2,
            width: 0.2,
            flange_thickness: 0.005,
            web_thickness: 0.005,
            corner_radius: 0.0,
        },
        SectionShape::Tube {
            depth: 0.4,
            width: 0.2,
            flange_thickness: 0.006,
            web_thickness: 0.006,
            corner_radius: 0.0,
        },
        // Rounded corners (ro = 2t): compact and slender.
        SectionShape::Tube {
            depth: 0.25,
            width: 0.15,
            flange_thickness: 0.01,
            web_thickness: 0.01,
            corner_radius: 0.02,
        },
        SectionShape::Tube {
            depth: 0.2,
            width: 0.2,
            flange_thickness: 0.005,
            web_thickness: 0.005,
            corner_radius: 0.01,
        },
        SectionShape::Pipe {
            diameter: 0.219,
            thickness: 0.008,
        },
        SectionShape::Pipe {
            diameter: 0.5,
            thickness: 0.006,
        },
        SectionShape::Pipe {
            diameter: 0.6,
            thickness: 0.004,
        },
        SectionShape::Rectangle {
            depth: 0.3,
            width: 0.05,
        },
        SectionShape::Rectangle {
            depth: 0.04,
            width: 0.2,
        },
        SectionShape::Circle { diameter: 0.15 },
        // Angles, tees and double angles (compact, slender, unequal legs).
        SectionShape::Angle { depth: 0.1, width: 0.1, flange_thickness: 0.01, web_thickness: 0.01, root_radius: 0.0 },
        SectionShape::Angle { depth: 0.15, width: 0.09, flange_thickness: 0.008, web_thickness: 0.008, root_radius: 0.0 },
        SectionShape::Angle { depth: 0.1, width: 0.15, flange_thickness: 0.006, web_thickness: 0.006, root_radius: 0.0 },
        SectionShape::Tee { depth: 0.2, flange_width: 0.2, flange_thickness: 0.016, web_thickness: 0.008, root_radius: 0.0 },
        SectionShape::Tee { depth: 0.3, flange_width: 0.3, flange_thickness: 0.008, web_thickness: 0.006, root_radius: 0.0 },
        SectionShape::DoubleAngle { depth: 0.1, width: 0.1, flange_thickness: 0.01, web_thickness: 0.01, separation: 0.01, root_radius: 0.0 },
        SectionShape::DoubleAngle { depth: 0.15, width: 0.1, flange_thickness: 0.006, web_thickness: 0.006, separation: 0.0, root_radius: 0.0 },
    ];
    let mut flexure_equations = std::collections::BTreeSet::new();
    for shape in &shapes {
        let s = SteelSection::new(shape, &steel).unwrap();
        let mut sec = TraceSection::default();
        s.trace_properties(&mut sec);
        assert_well_formed_section(&sec);

        let mut sec = TraceSection::default();
        let class = s.classify_traced(&mut sec);
        assert_eq!(class, s.classify());
        assert_well_formed_section(&sec);

        for method in DesignMethod::ALL {
            let mut sec = TraceSection::default();
            let t = tension_traced(&s, 0.85, method, &mut sec);
            assert_eq!(t, tension(&s, 0.85, method));
            assert_eq!(section_value(&sec, "Pc"), t.available);
            assert_well_formed_section(&sec);

            for l in [0.0, 1.0, 3.0, 10.0, 25.0] {
                let mut sec = TraceSection::default();
                let traced = compression_traced(&s, &class, l, l, l, method, &mut sec);
                assert_eq!(
                    traced,
                    compression(&s, &class, l, l, l, method),
                    "{shape:?} L = {l}"
                );
                if let Ok(c) = traced {
                    assert_eq!(section_value(&sec, "Pc"), c.available);
                    assert_eq!(section_value(&sec, "Fcr"), c.fcr);
                    assert_eq!(section_value(&sec, "Ae"), c.ae);
                }
                assert_well_formed_section(&sec);
            }
            for axis in [BendingAxis::Axis33, BendingAxis::Axis22] {
                for lb in [0.3, 1.5, 3.0, 6.0, 12.0, 30.0] {
                    for cb in [1.0, 1.4] {
                        let mut sec = TraceSection::default();
                        let traced = flexure_traced(&s, &class, axis, lb, cb, method, &mut sec);
                        assert_eq!(
                            traced,
                            flexure(&s, &class, axis, lb, cb, method),
                            "{shape:?}"
                        );
                        if let Ok(f) = traced {
                            assert_eq!(section_value(&sec, "Mn"), f.nominal);
                            assert_eq!(section_value(&sec, "Mc"), f.available);
                            flexure_equations.insert(f.equation);
                        }
                        assert_well_formed_section(&sec);
                    }
                }
                let mut sec = TraceSection::default();
                let v = shear_traced(&s, axis, 5.0, method, &mut sec);
                assert_eq!(v, shear(&s, axis, 5.0, method));
                assert_eq!(section_value(&sec, "Vn"), v.nominal);
                assert_eq!(section_value(&sec, "Vc"), v.available);
                assert_well_formed_section(&sec);
            }
        }
    }
    // The section list reaches the main flexural limit states.
    for eq in [
        "F2-1 yielding",
        "F2-2 LTB (inelastic)",
        "F2-3 LTB (elastic)",
        "F3-1 flange local buckling",
        "F3-2 flange local buckling",
        "F4-1 compression flange yielding",
        "F5-1 compression flange yielding",
        "F6-1 yielding",
        "F7-1 yielding",
        "F7-2 flange local buckling",
        "F7-3 flange local buckling",
        "F8-1 yielding",
        "F11-1 yielding",
        // Unknown moment sense: the weaker side (stem in compression) governs.
        "F9-13 LTB (stem in compression)",
        "F9-16 stem local buckling",
        "F10-1 yielding",
        "F10-2 LTB (inelastic)",
    ] {
        assert!(
            flexure_equations.contains(eq),
            "{eq} not reached: {flexure_equations:?}"
        );
    }
}

#[test]
fn traced_interaction_and_cb_equal_untraced_ones() {
    for (pr, pc, m3, mc3, m2, mc2) in [
        (190.0, 1000.0, 200.0, 500.0, 40.0, 200.0),
        (-210.0, 1000.0, -200.0, 500.0, 40.0, 200.0),
        (0.0, 1000.0, 0.0, 500.0, 0.0, 200.0),
    ] {
        let mut sec = TraceSection::default();
        let r = h1_interaction_traced(pr, pc, m3, mc3, m2, mc2, &mut sec);
        assert_eq!(r, h1_interaction(pr, pc, m3, mc3, m2, mc2));
        assert_eq!(section_value(&sec, "ratio(H1)"), r.ratio);
        assert_well_formed_section(&sec);
    }
    let xs: Vec<f64> = (0..=16).map(|k| 0.5 * k as f64).collect();
    let ms: Vec<f64> = xs.iter().map(|x| x * (8.0 - x)).collect();
    for (a, b) in [(0.0, 8.0), (0.0, 4.0), (2.0, 2.0)] {
        let mut sec = TraceSection::default();
        let cb = cb_for_segment_traced(&xs, &ms, a, b, &mut sec);
        assert_eq!(cb, cb_for_segment(&xs, &ms, a, b));
        assert_eq!(section_value(&sec, "Cb"), cb);
        assert_well_formed_section(&sec);
    }
}
