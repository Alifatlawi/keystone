//! EN 1993-1-1 calculation traces: completeness, consistency with the check
//! results, and that every recorded formula reproduces its recorded value.

use keystone_core::{
    ComboType, FrameLoadKind, FrameSection, LoadDirection, Material, Model, PatternType,
    ResultSource, SectionShape, templates,
};
use keystone_design::steel::en1993::{self, Ec3MemberCheck, Ec3Params, LtbMethod};
use keystone_design::common::trace::{CheckTrace, TraceStep, substitute, symbolic};
use keystone_design::*;
use serde::Deserialize;

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= rel * expected.abs(),
        "{what}: got {actual}, expected {expected} (rel. tol {rel})"
    );
}

// ---- a small evaluator for the substituted expressions -----------------------

struct Parser<'a> {
    s: &'a [char],
    i: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_whitespace() {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<char> {
        self.ws();
        self.s.get(self.i).copied()
    }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn word(&mut self, w: &str) -> bool {
        self.ws();
        let cs: Vec<char> = w.chars().collect();
        if self.s[self.i..].starts_with(&cs) {
            self.i += cs.len();
            true
        } else {
            false
        }
    }
    fn expr(&mut self) -> f64 {
        let mut v = self.term();
        loop {
            if self.eat('+') {
                v += self.term();
            } else if self.eat('−') || self.eat('-') {
                v -= self.term();
            } else {
                return v;
            }
        }
    }
    fn term(&mut self) -> f64 {
        let mut v = self.unary();
        loop {
            if self.eat('·') || self.eat('*') {
                v *= self.unary();
            } else if self.eat('/') {
                v /= self.unary();
            } else {
                return v;
            }
        }
    }
    fn unary(&mut self) -> f64 {
        if self.eat('−') || self.eat('-') {
            -self.unary()
        } else {
            let b = self.postfix();
            if self.eat('^') {
                b.powf(self.unary())
            } else {
                b
            }
        }
    }
    fn postfix(&mut self) -> f64 {
        let mut v = self.primary();
        while self.eat('²') {
            v *= v;
        }
        v
    }
    fn args(&mut self) -> Vec<f64> {
        assert!(self.eat('('), "expected ( at {}", self.i);
        let mut out = vec![self.expr()];
        while self.eat(',') {
            out.push(self.expr());
        }
        assert!(self.eat(')'), "expected ) at {}", self.i);
        out
    }
    fn primary(&mut self) -> f64 {
        if self.eat('(') {
            let v = self.expr();
            assert!(self.eat(')'), "expected ) at {}", self.i);
            return v;
        }
        if self.eat('[') {
            let v = self.expr();
            assert!(self.eat(']'), "expected ] at {}", self.i);
            return v;
        }
        if self.eat('π') {
            return std::f64::consts::PI;
        }
        if self.eat('√') {
            return self.postfix().sqrt();
        }
        if self.word("min") {
            return self.args().into_iter().fold(f64::INFINITY, f64::min);
        }
        if self.word("max") {
            return self.args().into_iter().fold(f64::NEG_INFINITY, f64::max);
        }
        self.ws();
        let start = self.i;
        while self.i < self.s.len() {
            let c = self.s[self.i];
            let exp_sign =
                (c == '-' || c == '+') && self.i > start && matches!(self.s[self.i - 1], 'e' | 'E');
            if c.is_ascii_digit() || c == '.' || c == 'e' || c == 'E' || exp_sign {
                self.i += 1;
            } else {
                break;
            }
        }
        let text: String = self.s[start..self.i].iter().collect();
        text.parse()
            .unwrap_or_else(|_| panic!("bad number '{text}' at {start}"))
    }
}

fn evaluate(text: &str) -> f64 {
    let chars: Vec<char> = text.chars().collect();
    let mut p = Parser { s: &chars, i: 0 };
    let v = p.expr();
    assert_eq!(p.peek(), None, "trailing input in '{text}' at {}", p.i);
    v
}

/// Structural checks of a trace: every placeholder has an input, every
/// formula reproduces its value, all numbers are finite, and the checks
/// carry clause references.
fn validate(t: &CheckTrace) {
    validate_min(t, 8);
}

/// [`validate`] with at least `min` sections.
fn validate_min(t: &CheckTrace, min: usize) {
    assert!(!t.title.is_empty());
    assert!(t.sections.len() >= min, "{} sections", t.sections.len());
    for sec in &t.sections {
        assert!(!sec.heading.is_empty());
        for step in &sec.steps {
            match step {
                TraceStep::Value {
                    clause: _,
                    title,
                    symbol,
                    expression,
                    inputs,
                    value,
                    ..
                } => {
                    assert!(value.is_finite(), "{title}: {value}");
                    assert!(!symbol.is_empty() && !title.is_empty());
                    for i in inputs {
                        assert!(
                            i.value.is_finite(),
                            "{title}: input {} = {}",
                            i.symbol,
                            i.value
                        );
                    }
                    // Every {placeholder} has an input.
                    let mut rest = expression.as_str();
                    while let Some(a) = rest.find('{') {
                        let b = rest[a..].find('}').expect("unclosed placeholder") + a;
                        let name = &rest[a + 1..b];
                        assert!(
                            inputs.iter().any(|i| i.symbol == name),
                            "{title}: dangling placeholder {{{name}}} in '{expression}'"
                        );
                        rest = &rest[b + 1..];
                    }
                    assert!(
                        !rest.contains('}'),
                        "{title}: stray brace in '{expression}'"
                    );
                    let sym = symbolic(expression);
                    assert!(!sym.contains('{') && !sym.contains('}'));
                    if expression.is_empty() {
                        continue;
                    }
                    let text = substitute(expression, inputs, |v| format!("({:e})", v.value));
                    let got = evaluate(&text);
                    assert!(
                        (got - value).abs() <= 1e-9 * value.abs() + 1e-9,
                        "{title} ({symbol}): '{expression}' = '{text}' evaluates to {got}, \
                         recorded {value}"
                    );
                }
                TraceStep::Check {
                    clause,
                    title,
                    value,
                    limit,
                    passed,
                    ..
                } => {
                    assert!(
                        clause.starts_with("EN 1993-1-1"),
                        "{title}: clause '{clause}'"
                    );
                    assert!(value.is_finite());
                    assert_eq!(*limit, 1.0);
                    assert_eq!(*passed, *value <= 1.0);
                }
                TraceStep::Note(n) => assert!(!n.is_empty()),
            }
        }
    }
}

fn value_of(t: &CheckTrace, symbol: &str) -> f64 {
    t.steps()
        .find_map(|s| match s {
            TraceStep::Value {
                symbol: s, value, ..
            } if s == symbol => Some(*value),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no value '{symbol}' in the trace"))
}

fn check_of(t: &CheckTrace, symbol: &str) -> f64 {
    t.steps()
        .filter_map(|s| match s {
            TraceStep::Check {
                symbol: s, value, ..
            } if s == symbol => Some(*value),
            _ => None,
        })
        .last()
        .unwrap_or_else(|| panic!("no check '{symbol}' in the trace"))
}

fn has_note(t: &CheckTrace, text: &str) -> bool {
    t.steps()
        .any(|s| matches!(s, TraceStep::Note(n) if n.contains(text)))
}

/// The governing trace agrees with the member result.
fn assert_governing(c: &Ec3MemberCheck) -> &CheckTrace {
    let t = c.trace.as_ref().expect("trace of the governing point");
    validate(t);
    assert_close(
        check_of(t, "u"),
        c.ratio,
        1e-12,
        "governing ratio in the trace",
    );
    assert_eq!(
        t.all_passed(),
        c.status == CheckStatus::Pass,
        "all_passed vs status"
    );
    t
}

// ---- models -----------------------------------------------------------------------

fn eurocode_steel(fy_mpa: f64, fu_mpa: f64) -> Material {
    let mut m = Material::steel("S", fy_mpa * 1e6, fu_mpa * 1e6);
    m.e = 210.0e9;
    m
}

fn simple_beam() -> (Model, ResultSource) {
    let mut m = templates::continuous_beam(&[8.0]);
    let steel = m.materials.find("STEEL").unwrap();
    m.materials[steel] = Material {
        name: "S355".into(),
        ..eurocode_steel(355.0, 490.0)
    };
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

#[test]
fn beam_trace_matches_the_hand_calculation() {
    let (m, source) = simple_beam();
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let c = en1993::check_frame(&m, frame, &results, &[source], &Ec3Params::default());
    let t = assert_governing(&c);
    let member = c.member.as_ref().unwrap();
    // Same numbers as the result structures (and the hand calculation of
    // ec3_end_to_end.rs).
    assert_close(value_of(t, "C1"), 1.123_903, 1e-6, "C1");
    assert_eq!(value_of(t, "C1"), member.ltb.c1);
    assert_eq!(value_of(t, "Mcr"), member.ltb.mcr);
    assert_eq!(value_of(t, "λ̄LT"), member.ltb.lambda_lt);
    assert_close(value_of(t, "λ̄LT"), 1.525_196, 1e-5, "λ̄LT");
    assert_close(value_of(t, "ΦLT"), 1.888_394, 1e-5, "ΦLT");
    assert_eq!(value_of(t, "χLT"), member.ltb.chi_lt);
    assert_eq!(value_of(t, "Mb,Rd"), member.ltb.mb_rd);
    assert_close(check_of(t, "My,Ed/Mb,Rd"), 0.937_586, 1e-5, "LTB ratio");
    assert_eq!(check_of(t, "u6.3"), member.ratio);
    let sd = c.section.as_ref().unwrap();
    assert_eq!(check_of(t, "u6.2"), sd.check.ratio);
    assert_close(check_of(t, "u6.2"), 0.312_335, 1e-5, "section ratio");
    assert_eq!(value_of(t, "Mc,y,Rd"), sd.resistance.mc_y_rd);
    assert_eq!(value_of(t, "Vpl,z,Rd"), sd.resistance.vpl_2_rd);
    assert_close(value_of(t, "ε"), (235.0f64 / 355.0).sqrt(), 1e-12, "ε");
    assert_close(
        value_of(t, "My,Ed").abs(),
        200_000.0,
        1e-6,
        "My,Ed at midspan",
    );
    // NDPs shown explicitly, classification, branch notes.
    for s in [
        "γM0", "γM1", "γM2", "λ̄LT,0", "η", "c/t", "limit 1", "limit 3", "Npl,Rd",
    ] {
        value_of(t, s);
    }
    assert!(has_note(t, "web: c/t"));
    assert!(has_note(t, "Section class at this point: Class 1"));
    assert!(has_note(
        t,
        "Table 6.4: rolled I/H section with h/b = 2.25 (> 2): curve b"
    ));
    assert!(has_note(t, "6.3.3 is not required"));
    assert!(has_note(
        t,
        "no reduction of the bending resistance about y-y"
    ));
    let headings: Vec<&str> = t.sections.iter().map(|s| s.heading.as_str()).collect();
    assert_eq!(
        headings[0],
        "Design basis and nationally determined parameters"
    );
    assert_eq!(
        headings.last(),
        Some(&"Member summary (all stations and result sources)")
    );

    // On-demand trace at the support: largest shear.
    let t0 = en1993::trace_frame_at(
        &m,
        frame,
        &results,
        source,
        EnvelopeSide::Max,
        0,
        &Ec3Params::default(),
    )
    .unwrap();
    validate(&t0);
    assert_close(
        check_of(&t0, "Vz,Ed/Vpl,z,Rd"),
        c.max_shear_2,
        1e-12,
        "support shear",
    );
    assert_close(
        check_of(&t0, "Vz,Ed/Vpl,z,Rd"),
        0.118_337,
        1e-5,
        "support shear",
    );
    // Same member check (one LT segment) wherever the trace is taken.
    assert_eq!(check_of(&t0, "u6.3"), member.ratio);
    assert!(
        en1993::trace_frame_at(
            &m,
            frame,
            &results,
            source,
            EnvelopeSide::Max,
            999,
            &Ec3Params::default()
        )
        .is_none()
    );

    // Rolled-section method: f, χLT,mod.
    let rolled = Ec3Params {
        ltb_method: LtbMethod::RolledSections,
        ..Default::default()
    };
    let c = en1993::check_frame(&m, frame, &results, &[source], &rolled);
    let t = assert_governing(&c);
    assert_close(value_of(t, "kc"), 0.943_269, 1e-5, "kc");
    assert_eq!(value_of(t, "f"), 1.0);
    assert_close(value_of(t, "χLT"), 0.379_718, 1e-5, "χLT rolled");
    assert_close(check_of(t, "u"), 0.822_543, 1e-5, "rolled ratio");
    value_of(t, "β");
}

#[test]
fn trace_round_trips_through_json() {
    #[derive(Deserialize, Debug, PartialEq)]
    struct V {
        symbol: String,
        value: f64,
        unit: String,
    }
    #[derive(Deserialize, Debug, PartialEq)]
    enum S {
        Value {
            clause: String,
            title: String,
            symbol: String,
            expression: String,
            inputs: Vec<V>,
            value: f64,
            unit: String,
        },
        Check {
            clause: String,
            title: String,
            symbol: String,
            value: f64,
            limit: f64,
            comparison: String,
            passed: bool,
        },
        Note(String),
    }
    #[derive(Deserialize, Debug, PartialEq)]
    struct Sec {
        heading: String,
        steps: Vec<S>,
    }
    #[derive(Deserialize, Debug, PartialEq)]
    struct T {
        title: String,
        sections: Vec<Sec>,
    }
    let mirror = |t: &CheckTrace| T {
        title: t.title.clone(),
        sections: t
            .sections
            .iter()
            .map(|s| Sec {
                heading: s.heading.clone(),
                steps: s
                    .steps
                    .iter()
                    .map(|st| match st {
                        TraceStep::Value {
                            clause,
                            title,
                            symbol,
                            expression,
                            inputs,
                            value,
                            unit,
                        } => S::Value {
                            clause: clause.clone(),
                            title: title.clone(),
                            symbol: symbol.clone(),
                            expression: expression.clone(),
                            inputs: inputs
                                .iter()
                                .map(|i| V {
                                    symbol: i.symbol.clone(),
                                    value: i.value,
                                    unit: format!("{:?}", i.unit),
                                })
                                .collect(),
                            value: *value,
                            unit: format!("{unit:?}"),
                        },
                        TraceStep::Check {
                            clause,
                            title,
                            symbol,
                            value,
                            limit,
                            comparison,
                            passed,
                        } => S::Check {
                            clause: clause.clone(),
                            title: title.clone(),
                            symbol: symbol.clone(),
                            value: *value,
                            limit: *limit,
                            comparison: format!("{comparison:?}"),
                            passed: *passed,
                        },
                        TraceStep::Note(n) => S::Note(n.clone()),
                    })
                    .collect(),
            })
            .collect(),
    };
    let (m, source) = simple_beam();
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let c = en1993::check_frame(&m, frame, &results, &[source], &Ec3Params::default());
    let t = c.trace.as_ref().unwrap();
    let json = serde_json::to_string(t).unwrap();
    let back: T = serde_json::from_str(&json).unwrap();
    // serde_json's default float parser may differ from the shortest
    // representation in the last bit, so numbers are compared to 1e-15.
    let feq = |a: f64, b: f64| (a - b).abs() <= 1e-15 * a.abs().max(b.abs());
    let orig = mirror(t);
    assert_eq!(back.title, orig.title);
    assert_eq!(back.sections.len(), orig.sections.len());
    for (x, y) in back.sections.iter().zip(&orig.sections) {
        assert_eq!(x.heading, y.heading);
        assert_eq!(x.steps.len(), y.steps.len());
        for (a, b) in x.steps.iter().zip(&y.steps) {
            match (a, b) {
                (
                    S::Value {
                        clause,
                        title,
                        symbol,
                        expression,
                        inputs,
                        value,
                        unit,
                    },
                    S::Value {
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
                    assert!(feq(*value, *v2), "{title}");
                    assert_eq!(inputs.len(), i2.len());
                    for (p, q) in inputs.iter().zip(i2) {
                        assert_eq!((&p.symbol, &p.unit), (&q.symbol, &q.unit));
                        assert!(feq(p.value, q.value), "{title}: {}", p.symbol);
                    }
                }
                (
                    S::Check {
                        clause,
                        title,
                        symbol,
                        value,
                        limit,
                        comparison,
                        passed,
                    },
                    S::Check {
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
                    assert!(feq(*value, *v2) && feq(*limit, *l2), "{title}");
                }
                (S::Note(a), S::Note(b)) => assert_eq!(a, b),
                _ => panic!("step kind changed: {a:?} vs {b:?}"),
            }
        }
    }
    // The trace is part of the serialised member check.
    let v = serde_json::to_value(&c).unwrap();
    assert_eq!(
        v["trace"]["sections"].as_array().unwrap().len(),
        t.sections.len()
    );
}

#[test]
fn column_and_beam_column_traces() {
    // 4 m pinned column, 300 × 150 × 10 × 9 S235 (see ec3_end_to_end.rs).
    let mut m = Model::new("column");
    let steel = m.materials.insert(eurocode_steel(235.0, 360.0));
    let sec = m.sections.insert(FrameSection::new(
        "COL",
        steel,
        SectionShape::ISection {
            depth: 0.30,
            flange_width: 0.15,
            flange_thickness: 0.010,
            web_thickness: 0.009,
            root_radius: 0.0,
        },
    ));
    let base = m.add_joint([0.0, 0.0, 0.0]);
    let top = m.add_joint([0.0, 0.0, 4.0]);
    m.joints[base].restraint = [true, true, true, false, false, true];
    m.joints[top].restraint = [true, true, false, false, false, false];
    let frame = m.add_frame(base, top, sec);
    let (pattern, case) = m.add_pattern_with_case("AXIAL", PatternType::Dead, 0.0);
    m.add_joint_load(pattern, top, [0.0, 0.0, -500.0e3, 0.0, 0.0, 0.0]);
    let results = keystone_solver::analyze(&m).unwrap();
    let source = ResultSource::Case(case);
    let c = en1993::check_frame(&m, frame, &results, &[source], &Ec3Params::default());
    let t = assert_governing(&c);
    let b = &c.member.as_ref().unwrap().buckling;
    assert_eq!(value_of(t, "χz"), b.chi_z);
    assert_close(value_of(t, "χz"), 0.411_655, 1e-5, "χz");
    assert_close(value_of(t, "λ̄z"), 1.332_254, 1e-5, "λ̄z");
    assert_close(value_of(t, "χT"), 0.706_388, 1e-5, "χT");
    assert_eq!(value_of(t, "Nb,Rd"), b.nb_rd);
    assert_close(check_of(t, "NEd/Nb,Rd"), 0.936_332, 1e-5, "buckling ratio");
    assert_close(
        check_of(t, "NEd/Nc,Rd"),
        0.385_446,
        1e-5,
        "compression ratio",
    );
    assert!(has_note(
        t,
        "Table 6.2: rolled I/H section with h/b = 2.00 (> 1.2)"
    ));

    // Overstressed: the trace fails too.
    m.joint_loads.clear();
    m.add_joint_load(pattern, top, [0.0, 0.0, -550.0e3, 0.0, 0.0, 0.0]);
    let results = keystone_solver::analyze(&m).unwrap();
    let c = en1993::check_frame(&m, frame, &results, &[source], &Ec3Params::default());
    assert_eq!(c.status, CheckStatus::Overstressed);
    let t = assert_governing(&c);
    assert!(!t.all_passed());
    assert_close(check_of(t, "u"), 1.029_966, 1e-5, "overstressed ratio");

    // Beam-column through Annex B.
    let mut m = templates::continuous_beam(&[4.0]);
    let steel = m.materials.find("STEEL").unwrap();
    m.materials[steel] = eurocode_steel(235.0, 360.0);
    let beam = m.sections.find("BEAM").unwrap();
    m.sections[beam].shape = SectionShape::ISection {
        depth: 0.30,
        flange_width: 0.15,
        flange_thickness: 0.010,
        web_thickness: 0.009,
        root_radius: 0.0,
    };
    let dead = m.patterns.find("DEAD").unwrap();
    m.patterns[dead].self_weight = 0.0;
    m.frame_loads.clear();
    let frame = m.frames.first_id().unwrap();
    m.add_frame_load(
        dead,
        frame,
        FrameLoadKind::uniform(LoadDirection::Gravity, 10.0e3),
    );
    let j = m.frames[frame].joint_j;
    m.add_joint_load(dead, j, [-300.0e3, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.options.output_stations = 17;
    let source = ResultSource::Case(m.cases.find("DEAD").unwrap());
    let results = keystone_solver::analyze(&m).unwrap();
    let c = en1993::check_frame(&m, frame, &results, &[source], &Ec3Params::default());
    let t = assert_governing(&c);
    let bc = c.member.as_ref().unwrap().interaction.as_ref().unwrap();
    for (sym, v) in [
        ("Cmy", bc.cmy),
        ("CmLT", bc.cmlt),
        ("Cmz", bc.cmz),
        ("kyy", bc.kyy),
        ("kyz", bc.kyz),
        ("kzy", bc.kzy),
        ("kzz", bc.kzz),
    ] {
        assert_eq!(value_of(t, sym), v, "{sym}");
    }
    assert_close(value_of(t, "Cmy"), 0.95, 1e-9, "Cmy");
    assert_close(value_of(t, "kzy"), 0.919_743, 1e-5, "kzy");
    assert_close(value_of(t, "ny"), 0.239_822, 1e-5, "ny");
    assert_close(value_of(t, "nz"), 0.561_799, 1e-5, "nz");
    assert_eq!(check_of(t, "(6.61)"), bc.eq_6_61);
    assert_eq!(check_of(t, "(6.62)"), bc.eq_6_62);
    assert_close(check_of(t, "(6.62)"), 0.742_158, 1e-5, "(6.62)");
    assert!(has_note(t, "Table B.2 applies"));
    assert!(has_note(t, "uniform-load expressions used"));
    // The midspan cross-section check reduces the y-y plastic moment (6.36).
    assert!(has_note(t, "the y-y plastic moment is reduced (6.36)"));
    assert_close(check_of(t, "u6.2"), 0.231_267, 1e-5, "section ratio");
}

/// A 3D member from (0,0,0) to (L,0,0) pinned at both ends (torsion held at
/// joint i), with gravity, lateral (global Y) and axial loads, and an envelope
/// combination of two load cases.
fn general_member(
    shape: SectionShape,
    fy: f64,
    length: f64,
    wz: f64,
    wy: f64,
    axial: f64,
) -> (Model, Vec<ResultSource>) {
    let mut m = Model::new("member");
    let steel = m.materials.insert(eurocode_steel(fy, 490.0));
    let sec = m.sections.insert(FrameSection::new("S", steel, shape));
    let i = m.add_joint([0.0, 0.0, 0.0]);
    let j = m.add_joint([length, 0.0, 0.0]);
    m.joints[i].restraint = [true, true, true, true, false, false];
    m.joints[j].restraint = [false, true, true, false, false, false];
    let f = m.add_frame(i, j, sec);
    let (p1, c1) = m.add_pattern_with_case("A", PatternType::Dead, 0.0);
    let (p2, c2) = m.add_pattern_with_case("B", PatternType::Live, 0.0);
    m.add_frame_load(p1, f, FrameLoadKind::uniform(LoadDirection::Gravity, wz));
    m.add_frame_load(p1, f, FrameLoadKind::uniform(LoadDirection::GlobalY, wy));
    m.add_joint_load(p1, j, [-axial, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.add_frame_load(
        p2,
        f,
        FrameLoadKind::uniform(LoadDirection::Gravity, 0.5 * wz),
    );
    m.add_joint_load(p2, j, [0.5 * axial, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.options.output_stations = 9;
    let env = m.add_combo(
        "ENV",
        ComboType::Envelope,
        &[(ResultSource::Case(c1), 1.0), (ResultSource::Case(c2), 1.0)],
    );
    (
        m,
        vec![
            ResultSource::Case(c1),
            ResultSource::Case(c2),
            ResultSource::Combo(env),
        ],
    )
}

/// Governing trace plus a trace at every station, side and source.
fn sweep(m: &Model, sources: &[ResultSource], params: &Ec3Params) -> Ec3MemberCheck {
    let results = keystone_solver::analyze(m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let c = en1993::check_frame(m, frame, &results, sources, params);
    assert!(
        matches!(c.status, CheckStatus::Pass | CheckStatus::Overstressed),
        "{:?}",
        c.status
    );
    assert_governing(&c);
    let mut seen = 0;
    for &src in sources {
        for side in [EnvelopeSide::Max, EnvelopeSide::Min] {
            for k in 0..m.options.output_stations {
                let t = en1993::trace_frame_at(m, frame, &results, src, side, k, params)
                    .unwrap_or_else(|| panic!("trace at station {k}"));
                validate(&t);
                assert!(check_of(&t, "u") <= c.ratio * (1.0 + 1e-12));
                assert!(check_of(&t, "u6.2") <= c.max_section_ratio * (1.0 + 1e-12));
                seen += 1;
            }
        }
    }
    assert!(seen > 0);
    c
}

#[test]
fn traces_are_consistent_for_every_shape_and_branch() {
    let i_shape = |tf: f64| SectionShape::ISection {
        depth: 0.30,
        flange_width: 0.30,
        flange_thickness: tf,
        web_thickness: 0.011,
        root_radius: 0.0,
    };
    let ltb_half = Ec3Params {
        unbraced_length_ratio_ltb: 0.5,
        ..Default::default()
    };
    let rolled = Ec3Params {
        ltb_method: LtbMethod::RolledSections,
        unbraced_length_ratio_ltb: 0.5,
        ..Default::default()
    };
    let hot = Ec3Params {
        hollow_process: en1993::HollowSectionProcess::HotFinished,
        ..Default::default()
    };
    let cases: Vec<(&str, SectionShape, f64, Ec3Params, f64, f64, f64)> = vec![
        // Class 1 H section, biaxial + compression, two LT segments.
        (
            "I class 1",
            i_shape(0.019),
            355.0,
            ltb_half,
            20.0e3,
            4.0e3,
            400.0e3,
        ),
        (
            "I rolled",
            i_shape(0.019),
            355.0,
            rolled,
            20.0e3,
            4.0e3,
            400.0e3,
        ),
        // Class 3 and class 4 flanges (c/t = 10.4 and 14.5 with ε = 0.814).
        (
            "I class 3",
            i_shape(0.014),
            355.0,
            Ec3Params::default(),
            15.0e3,
            2.0e3,
            300.0e3,
        ),
        (
            "I class 4",
            i_shape(0.010),
            355.0,
            Ec3Params::default(),
            10.0e3,
            1.0e3,
            200.0e3,
        ),
        // Tension with high shear on a short span (6.2.8 and 6.2.10).
        (
            "I high shear",
            i_shape(0.019),
            355.0,
            Ec3Params::default(),
            1.6e6,
            0.0,
            -500.0e3,
        ),
        (
            "RHS",
            SectionShape::Tube {
                depth: 0.25,
                width: 0.15,
                flange_thickness: 0.008,
                web_thickness: 0.008,
                corner_radius: 0.0,
            },
            355.0,
            Ec3Params::default(),
            10.0e3,
            3.0e3,
            300.0e3,
        ),
        (
            "RHS hot unequal",
            SectionShape::Tube {
                depth: 0.25,
                width: 0.15,
                flange_thickness: 0.010,
                web_thickness: 0.008,
                corner_radius: 0.0,
            },
            355.0,
            hot,
            10.0e3,
            3.0e3,
            300.0e3,
        ),
        (
            "CHS",
            SectionShape::Pipe {
                diameter: 0.2191,
                thickness: 0.008,
            },
            355.0,
            Ec3Params::default(),
            8.0e3,
            3.0e3,
            300.0e3,
        ),
        (
            "channel",
            SectionShape::Channel {
                depth: 0.2,
                flange_width: 0.075,
                flange_thickness: 0.0115,
                web_thickness: 0.0085,
                root_radius: 0.0,
            },
            275.0,
            Ec3Params::default(),
            4.0e3,
            0.5e3,
            80.0e3,
        ),
        (
            "bar",
            SectionShape::Rectangle {
                depth: 0.12,
                width: 0.06,
            },
            275.0,
            Ec3Params::default(),
            3.0e3,
            0.5e3,
            100.0e3,
        ),
        // Rounded corners (cold-formed, ro = 2t): same flat widths, smaller
        // gross properties, outside radius shown with the dimensions.
        (
            "RHS rounded",
            SectionShape::Tube {
                depth: 0.25,
                width: 0.15,
                flange_thickness: 0.008,
                web_thickness: 0.008,
                corner_radius: 0.016,
            },
            355.0,
            Ec3Params::default(),
            10.0e3,
            3.0e3,
            300.0e3,
        ),
        (
            "RHS class 4 rounded",
            SectionShape::Tube {
                depth: 0.25,
                width: 0.2,
                flange_thickness: 0.005,
                web_thickness: 0.005,
                corner_radius: 0.01,
            },
            355.0,
            Ec3Params::default(),
            2.0e3,
            0.5e3,
            200.0e3,
        ),
        (
            "rod",
            SectionShape::Circle { diameter: 0.08 },
            275.0,
            Ec3Params::default(),
            1.0e3,
            0.5e3,
            100.0e3,
        ),
    ];
    for (name, shape, fy, params, wz, wy, axial) in cases {
        let length = if name == "I high shear" { 1.0 } else { 5.0 };
        let (m, sources) = general_member(shape, fy, length, wz, wy, axial);
        let c = sweep(&m, &sources, &params);
        let t = c.trace.as_ref().unwrap();
        match name {
            "I class 3" => assert!(has_note(t, "elastic verification"), "{name}"),
            "I class 4" => {
                value_of(t, "Aeff");
                value_of(t, "λ̄p");
            }
            "I high shear" => {
                let results = keystone_solver::analyze(&m).unwrap();
                let frame = m.frames.first_id().unwrap();
                let t0 = en1993::trace_frame_at(
                    &m,
                    frame,
                    &results,
                    sources[0],
                    EnvelopeSide::Max,
                    0,
                    &params,
                )
                .unwrap();
                assert!(value_of(&t0, "ρz") > 0.0, "{name}");
                value_of(&t0, "AN");
                value_of(&t0, "Nt,Rd");
            }
            "RHS" | "RHS hot unequal" => assert!(has_note(t, "Table B.1 applies"), "{name}"),
            "RHS rounded" => assert_close(value_of(t, "ro"), 0.016, 1e-12, name),
            "RHS class 4 rounded" => {
                assert_close(value_of(t, "ro"), 0.01, 1e-12, name);
                value_of(t, "Aeff");
            }
            "channel" => {
                value_of(t, "Ncr,TF");
            }
            "I rolled" => {
                value_of(t, "f");
                value_of(t, "χLT,mod");
            }
            _ => {}
        }
    }
}

#[test]
fn unsupported_members_have_no_trace() {
    let (mut m, source) = simple_beam();
    let steel = m.materials.find("S355").unwrap();
    // A slender angle, class 4 in bending (effective moduli of angles are not
    // implemented): refused, with no trace.
    let angle = m.sections.insert(FrameSection::new(
        "L200x5",
        steel,
        SectionShape::Angle {
            depth: 0.2,
            width: 0.2,
            flange_thickness: 0.005,
            web_thickness: 0.005,
            root_radius: 0.0,
        },
    ));
    let frame = m.frames.first_id().unwrap();
    m.frames[frame].section = angle;
    let results = keystone_solver::analyze(&simple_beam().0).unwrap();
    let c = en1993::check_frame(&m, frame, &results, &[source], &Ec3Params::default());
    assert!(matches!(c.status, CheckStatus::NotSupported(_)));
    assert!(c.trace.is_none());
    assert!(
        en1993::trace_frame_at(
            &m,
            frame,
            &results,
            source,
            EnvelopeSide::Max,
            0,
            &Ec3Params::default()
        )
        .is_none()
    );
}

/// Traces of single angles, tees and double angles: every formula reproduces
/// its value, the checks carry EN 1993-1-1 clauses and the trace ratios equal
/// the check results; the on-demand trace works at any station.
#[test]
fn angle_tee_and_double_angle_traces_are_consistent() {
    let shapes = [
        ("angle", SectionShape::Angle { depth: 0.1, width: 0.1, flange_thickness: 0.01, web_thickness: 0.01, root_radius: 0.012 }, 275.0, false, 0.0),
        ("angle BB.1.2", SectionShape::Angle { depth: 0.1, width: 0.1, flange_thickness: 0.01, web_thickness: 0.01, root_radius: 0.012 }, 275.0, true, 0.0),
        ("unequal angle", SectionShape::Angle { depth: 0.15, width: 0.09, flange_thickness: 0.01, web_thickness: 0.01, root_radius: 0.012 }, 275.0, false, 0.0),
        ("class 4 angle", SectionShape::Angle { depth: 0.15, width: 0.15, flange_thickness: 0.01, web_thickness: 0.01, root_radius: 0.016 }, 355.0, false, 0.0),
        ("tee", SectionShape::Tee { depth: 0.2, flange_width: 0.2, flange_thickness: 0.016, web_thickness: 0.01, root_radius: 0.0127 }, 275.0, false, 0.0),
        ("double angle", SectionShape::DoubleAngle { depth: 0.12, width: 0.12, flange_thickness: 0.012, web_thickness: 0.012, separation: 0.01, root_radius: 0.013 }, 355.0, false, 1.0),
    ];
    for (name, shape, fy, bb, spacing) in shapes {
        let mut m = Model::new(name);
        let mut mat = Material::steel("S", fy * 1e6, 470.0e6);
        mat.e = 210.0e9;
        let st = m.materials.insert(mat);
        let sec = m.sections.insert(FrameSection::new("S", st, shape));
        let a = m.add_joint([0.0, 0.0, 0.0]);
        let b = m.add_joint([3.0, 0.0, 0.0]);
        m.joints[a].restraint = [true, true, true, true, false, false];
        m.joints[b].restraint = [false, true, true, false, false, false];
        let frame = m.add_frame(a, b, sec);
        let (pattern, case) = m.add_pattern_with_case("LOADS", PatternType::Dead, 0.0);
        m.add_joint_load(pattern, b, [-60.0e3, 0.0, 0.0, 0.0, 0.0, 0.0]);
        m.add_frame_load(pattern, frame, FrameLoadKind::uniform(LoadDirection::Gravity, 1.0e3));
        m.options.output_stations = 9;
        let results = keystone_solver::analyze(&m).unwrap();
        let source = ResultSource::Case(case);
        let params = Ec3Params { angle_web_member: bb, connector_spacing: spacing, ..Default::default() };
        let c = en1993::check_frame(&m, frame, &results, &[source], &params);
        assert!(matches!(c.status, CheckStatus::Pass | CheckStatus::Overstressed), "{name}: {:?}", c.status);
        let t = c.trace.as_ref().unwrap_or_else(|| panic!("{name}: no trace"));
        validate_min(t, 5);
        assert!(t.title.contains("EN 1993-1-1"), "{name}");
        // The trace ratios are those of the check.
        let g = c.governing.as_ref().unwrap();
        if g.check.starts_with("6.2") {
            assert_close(check_of(t, "ratio(6.2)"), c.ratio, 1e-9, name);
        } else {
            assert_close(check_of(t, "ratio(6.3)"), c.ratio, 1e-9, name);
        }
        for k in 0..9 {
            let t = en1993::trace_frame_at(&m, frame, &results, source, EnvelopeSide::Max, k, &params).unwrap();
            validate_min(&t, 5);
        }
        if name == "class 4 angle" {
            value_of(t, "Aeff");
        }
        if name.contains("BB.1.2") {
            value_of(t, "λ̄eff,v");
        }
    }
}
