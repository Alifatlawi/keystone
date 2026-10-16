//! Calculation traces: the step-by-step record of a design check.
//!
//! A check engine fills a [`CheckTrace`] as it computes: each [`TraceStep`]
//! names the clause, gives the formula with `{symbol}` placeholders, records the
//! input values it used and the result. The app's check sheet and the report
//! generator render the same trace, so what the engineer reads is exactly what
//! was computed. Values are stored in SI; rendering converts to display units.

use crate::common::edition::{ClauseRef, CodeEdition};
use serde::Serialize;

/// Physical kind of a traced value (for unit conversion when rendering).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TraceUnit {
    Dimensionless,
    Length,
    Area,
    SectionModulus,
    Inertia,
    /// Warping constant, m⁶.
    Warping,
    Force,
    Moment,
    Stress,
    ForcePerLength,
    /// Area per length, e.g. stirrups As/s in m²/m.
    AreaPerLength,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TraceValue {
    pub symbol: String,
    pub value: f64,
    pub unit: TraceUnit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Comparison {
    LessOrEqual,
    Less,
    GreaterOrEqual,
    Greater,
}

impl Comparison {
    pub fn holds(self, value: f64, limit: f64) -> bool {
        match self {
            Self::LessOrEqual => value <= limit,
            Self::Less => value < limit,
            Self::GreaterOrEqual => value >= limit,
            Self::Greater => value > limit,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::LessOrEqual => "<=",
            Self::Less => "<",
            Self::GreaterOrEqual => ">=",
            Self::Greater => ">",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum TraceStep {
    /// A computed quantity: `symbol = expression = substituted = value`.
    Value {
        clause: String,
        title: String,
        symbol: String,
        /// Formula with `{symbol}` placeholders for every input, e.g. "{Fy}·{Zx}".
        expression: String,
        inputs: Vec<TraceValue>,
        value: f64,
        unit: TraceUnit,
    },
    /// A pass/fail comparison, e.g. a utilisation ratio against 1.0.
    Check { clause: String, title: String, symbol: String, value: f64, limit: f64, comparison: Comparison, passed: bool },
    /// Free text: assumptions, selected branch of a formula, warnings.
    Note(String),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TraceSection {
    pub heading: String,
    pub steps: Vec<TraceStep>,
}

impl TraceSection {
    /// Records a computed value and returns it, so engines can write
    /// `let mn = sec.value("F2-1", "Plastic moment", "Mn", "{Fy}·{Zx}", &[..], fy * zx, TraceUnit::Moment);`
    #[allow(clippy::too_many_arguments)]
    pub fn value(
        &mut self,
        clause: &str,
        title: &str,
        symbol: &str,
        expression: &str,
        inputs: &[(&str, f64, TraceUnit)],
        value: f64,
        unit: TraceUnit,
    ) -> f64 {
        self.steps.push(TraceStep::Value {
            clause: clause.into(),
            title: title.into(),
            symbol: symbol.into(),
            expression: expression.into(),
            inputs: inputs.iter().map(|&(s, v, u)| TraceValue { symbol: s.into(), value: v, unit: u }).collect(),
            value,
            unit,
        });
        value
    }

    /// Records a comparison and returns whether it passed.
    pub fn check(&mut self, clause: &str, title: &str, symbol: &str, value: f64, comparison: Comparison, limit: f64) -> bool {
        let passed = comparison.holds(value, limit);
        self.steps.push(TraceStep::Check {
            clause: clause.into(),
            title: title.into(),
            symbol: symbol.into(),
            value,
            limit,
            comparison,
            passed,
        });
        passed
    }

    pub fn note(&mut self, text: impl Into<String>) {
        self.steps.push(TraceStep::Note(text.into()));
    }
}

/// The full calculation record of one member check at its governing point.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CheckTrace {
    /// E.g. "AISC 360-16 LRFD — frame 12 (W-BEAM), combination 1.2D+1.6L, x = 4.0 m".
    pub title: String,
    pub sections: Vec<TraceSection>,
    /// The code edition the clause tags of the steps belong to
    /// ([`CheckTrace::clause_refs`]); `None` for records that are not tied to
    /// a design code (e.g. serviceability checks).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edition: Option<CodeEdition>,
}

impl CheckTrace {
    pub fn new(title: impl Into<String>) -> Self {
        Self { title: title.into(), sections: Vec::new(), edition: None }
    }

    /// A trace whose clauses belong to `edition`.
    pub fn for_edition(edition: CodeEdition, title: impl Into<String>) -> Self {
        Self { edition: Some(edition), ..Self::new(title) }
    }

    /// The clause tag of a step qualified by the trace's edition ("AISC 360-16 F2-1").
    pub fn clause_ref<'a>(&self, clause: &'a str) -> Option<ClauseRef<'a>> {
        Some(ClauseRef { edition: self.edition?, clause })
    }

    /// Every non-empty clause tag of the steps, qualified by the trace's
    /// edition (nothing when the trace has no edition).
    pub fn clause_refs(&self) -> impl Iterator<Item = ClauseRef<'_>> {
        let edition = self.edition;
        self.steps().filter_map(move |s| {
            let clause = match s {
                TraceStep::Value { clause, .. } | TraceStep::Check { clause, .. } => clause.as_str(),
                TraceStep::Note(_) => return None,
            };
            (!clause.trim().is_empty()).then_some(ClauseRef { edition: edition?, clause })
        })
    }

    /// Starts a new section and returns it for appending steps.
    pub fn section(&mut self, heading: impl Into<String>) -> &mut TraceSection {
        self.sections.push(TraceSection { heading: heading.into(), steps: Vec::new() });
        self.sections.last_mut().unwrap()
    }

    pub fn steps(&self) -> impl Iterator<Item = &TraceStep> {
        self.sections.iter().flat_map(|s| s.steps.iter())
    }

    /// True when every recorded check passed.
    pub fn all_passed(&self) -> bool {
        self.steps().all(|s| !matches!(s, TraceStep::Check { passed: false, .. }))
    }
}

/// Fills `{symbol}` placeholders in an expression. `format` turns an input into
/// display text; unknown placeholders are left as their symbol.
pub fn substitute(expression: &str, inputs: &[TraceValue], format: impl Fn(&TraceValue) -> String) -> String {
    let mut out = String::with_capacity(expression.len() + 16);
    let mut rest = expression;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let Some(len) = rest[start..].find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let name = &rest[start + 1..start + len];
        match inputs.iter().find(|i| i.symbol == name) {
            Some(input) => out.push_str(&format(input)),
            None => out.push_str(name),
        }
        rest = &rest[start + len + 1..];
    }
    out.push_str(rest);
    out
}

/// The symbolic form of an expression: placeholders replaced by their symbols.
pub fn symbolic(expression: &str) -> String {
    substitute(expression, &[], |_| String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_values_checks_and_substitution() {
        let mut t = CheckTrace::new("test");
        let s = t.section("Flexure");
        let mn = s.value("F2-1", "Plastic moment", "Mn", "{Fy}·{Zx}", &[("Fy", 345e6, TraceUnit::Stress), ("Zx", 2e-3, TraceUnit::SectionModulus)], 690e3, TraceUnit::Moment);
        assert_eq!(mn, 690e3);
        assert!(s.check("H1-1b", "Interaction", "ratio", 0.8, Comparison::LessOrEqual, 1.0));
        assert!(t.all_passed());
        let TraceStep::Value { expression, inputs, .. } = &t.sections[0].steps[0] else { panic!() };
        assert_eq!(symbolic(expression), "Fy·Zx");
        assert_eq!(substitute(expression, inputs, |v| format!("{}", v.value)), "345000000·0.002");
        t.section("Shear").check("G2-1", "Shear", "ratio", 1.2, Comparison::LessOrEqual, 1.0);
        assert!(!t.all_passed());
    }

    #[test]
    fn substitution_tolerates_bad_braces() {
        assert_eq!(substitute("{a} + {b", &[], |_| "x".into()), "a + {b");
    }
}
