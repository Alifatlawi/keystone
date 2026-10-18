//! Calculation trace of a generated load: every value with its formula, the
//! values substituted into it and the clause it comes from, like the design
//! check sheets. The dialog shows it and the calculation package prints it.
//! Values are stored in SI (forces in N, lengths in m, masses in kg, periods
//! in s, accelerations in g, pressures in Pa, velocities in m/s); rendering
//! converts them. Shared by the seismic and wind generators.

use serde::Serialize;

/// Physical kind of a traced value (for unit conversion when rendering).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TraceUnit {
    Dimensionless,
    Length,
    Force,
    Moment,
    Mass,
    /// Seconds.
    Time,
    /// Acceleration in units of g.
    Acceleration,
    /// Force per area (Pa).
    Pressure,
    /// Velocity (m/s).
    Velocity,
    /// Area (m²).
    Area,
    /// Force per length (N/m).
    LineLoad,
    /// Weight per volume (N/m³).
    UnitWeight,
    /// Angle in degrees.
    Angle,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TraceValue {
    pub symbol: String,
    pub value: f64,
    pub unit: TraceUnit,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum TraceStep {
    /// A computed quantity: `symbol = expression = substituted = value`.
    Value {
        clause: String,
        title: String,
        symbol: String,
        /// Formula with `{symbol}` placeholders for every input, e.g. "{SDS}/({R}/{Ie})".
        expression: String,
        inputs: Vec<TraceValue>,
        value: f64,
        unit: TraceUnit,
    },
    /// Free text: inputs taken as given, the governing branch, warnings.
    Note(String),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TraceSection {
    pub heading: String,
    pub steps: Vec<TraceStep>,
}

impl TraceSection {
    pub fn new(heading: impl Into<String>) -> Self {
        Self { heading: heading.into(), steps: Vec::new() }
    }

    /// Records a computed value and returns it.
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

    /// Records an input taken as given (no formula).
    pub fn input(&mut self, clause: &str, title: &str, symbol: &str, value: f64, unit: TraceUnit) -> f64 {
        self.value(clause, title, symbol, "", &[], value, unit)
    }

    pub fn note(&mut self, text: impl Into<String>) {
        self.steps.push(TraceStep::Note(text.into()));
    }

    /// The value recorded last under `symbol`.
    pub fn find(&self, symbol: &str) -> Option<f64> {
        self.steps.iter().rev().find_map(|s| match s {
            TraceStep::Value { symbol: sym, value, .. } if sym == symbol => Some(*value),
            _ => None,
        })
    }
}

/// Plain number formatting used by [`render_lines`]: four significant digits.
pub fn fmt_sig(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return format!("{v}");
    }
    let digits = (4 - 1 - v.abs().log10().floor() as i32).clamp(0, 6) as usize;
    let s = format!("{v:.digits$}");
    if s.contains('.') {
        let t = s.trim_end_matches('0').trim_end_matches('.');
        t.to_string()
    } else {
        s
    }
}

/// One step as text: `title: symbol = expression = substituted = value  [clause]`.
/// `fmt` formats a value with its unit (the caller converts to display units).
pub fn render_step(step: &TraceStep, fmt: &dyn Fn(f64, TraceUnit) -> String) -> String {
    match step {
        TraceStep::Note(t) => t.clone(),
        TraceStep::Value { clause, title, symbol, expression, inputs, value, unit } => {
            let mut line = format!("{title}: {symbol} = ");
            if !expression.is_empty() {
                let mut shown = expression.replace(['{', '}'], "");
                let mut substituted = expression.clone();
                for i in inputs {
                    substituted = substituted.replace(&format!("{{{}}}", i.symbol), &fmt(i.value, i.unit));
                }
                if shown == substituted {
                    shown.clear();
                }
                if !shown.is_empty() {
                    line.push_str(&shown);
                    line.push_str(" = ");
                }
                line.push_str(&substituted);
                line.push_str(" = ");
            }
            line.push_str(&fmt(*value, *unit));
            if !clause.is_empty() {
                line.push_str(&format!("  [{clause}]"));
            }
            line
        }
    }
}

/// Every section as text lines (heading lines start with "## ").
pub fn render_lines(sections: &[TraceSection], fmt: &dyn Fn(f64, TraceUnit) -> String) -> Vec<String> {
    let mut out = Vec::new();
    for s in sections {
        out.push(format!("## {}", s.heading));
        out.extend(s.steps.iter().map(|st| render_step(st, fmt)));
    }
    out
}

/// SI formatting with unit symbols (kN, m, t, s, g, kN/m², m/s) for logs and tests.
pub fn fmt_si(v: f64, unit: TraceUnit) -> String {
    match unit {
        TraceUnit::Dimensionless => fmt_sig(v),
        TraceUnit::Length => format!("{} m", fmt_sig(v)),
        TraceUnit::Force => format!("{} kN", fmt_sig(v / 1e3)),
        TraceUnit::Moment => format!("{} kN·m", fmt_sig(v / 1e3)),
        TraceUnit::Mass => format!("{} t", fmt_sig(v / 1e3)),
        TraceUnit::Time => format!("{} s", fmt_sig(v)),
        TraceUnit::Acceleration => format!("{} g", fmt_sig(v)),
        TraceUnit::Pressure => format!("{} kN/m²", fmt_sig(v / 1e3)),
        TraceUnit::Velocity => format!("{} m/s", fmt_sig(v)),
        TraceUnit::Area => format!("{} m²", fmt_sig(v)),
        TraceUnit::LineLoad => format!("{} kN/m", fmt_sig(v / 1e3)),
        TraceUnit::UnitWeight => format!("{} kN/m³", fmt_sig(v / 1e3)),
        TraceUnit::Angle => format!("{}°", fmt_sig(v)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_formula_substitution_and_clause() {
        let mut s = TraceSection::new("Base shear");
        let cs = s.value("12.8-2", "Seismic response coefficient", "Cs", "{SDS}/({R}/{Ie})", &[
            ("SDS", 1.1, TraceUnit::Acceleration),
            ("R", 8.0, TraceUnit::Dimensionless),
            ("Ie", 1.0, TraceUnit::Dimensionless),
        ], 0.1375, TraceUnit::Dimensionless);
        assert_eq!(cs, 0.1375);
        s.note("12.8-3 governs");
        assert_eq!(s.find("Cs"), Some(0.1375));
        let lines = render_lines(&[s], &fmt_si);
        assert_eq!(lines[0], "## Base shear");
        assert_eq!(lines[1], "Seismic response coefficient: Cs = SDS/(R/Ie) = 1.1 g/(8/1) = 0.1375  [12.8-2]");
        assert_eq!(lines[2], "12.8-3 governs");
        assert_eq!(fmt_sig(2090.4), "2090");
        assert_eq!(fmt_sig(0.048484), "0.04848");
    }
}
