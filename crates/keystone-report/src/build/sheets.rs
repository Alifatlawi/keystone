//! The "Check sheets" chapter: the calculation record of members of the
//! valid steel and concrete design runs, printed as the app's check sheet
//! prints it: a header (member, section, standard, status, ratio,
//! combination, station, governing check), then per section of the record
//! each step with its title and clause, the formula, the formula with the
//! values substituted in display units, and the result or the comparison
//! with its limit.
//!
//! Which members: those of the chapter's group (every member, at most
//! [`GROUP_LIMIT`]); without a group the failing members and the
//! [`GOVERNING`] members with the largest ratios (at most [`DEFAULT_LIMIT`]),
//! so the chapter stays readable for large models.

use super::Ctx;
use crate::doc::{Chapter, RowStyle, Table};
use keystone_core::units::LengthUnit;
use keystone_core::{ChapterSettings, Quantity, UnitSystem};
use keystone_design::CheckStatus;
use keystone_design::common::member_rows::MemberRow;
use keystone_design::common::trace::{CheckTrace, TraceStep, TraceUnit, TraceValue, substitute, symbolic};
use keystone_session::DesignKind;

/// Members with the largest ratios printed without a group.
pub(crate) const GOVERNING: usize = 3;
/// Most members printed without a group.
pub(crate) const DEFAULT_LIMIT: usize = 20;
/// Most members printed for a group.
pub(crate) const GROUP_LIMIT: usize = 200;

/// Display factor (SI per display unit) and label of a traced quantity.
fn unit_of(unit: TraceUnit, u: &UnitSystem) -> (f64, String) {
    let q = |q: Quantity| (q.si_per_unit(u), super::pretty_unit(&q.label(u)));
    match unit {
        TraceUnit::Dimensionless => (1.0, String::new()),
        TraceUnit::Length => q(Quantity::Length),
        TraceUnit::Area => q(Quantity::SectionArea),
        TraceUnit::SectionModulus => q(Quantity::SectionModulus),
        TraceUnit::Inertia => q(Quantity::Inertia),
        TraceUnit::Warping => q(Quantity::WarpingConstant),
        TraceUnit::Force => q(Quantity::Force),
        TraceUnit::Moment => q(Quantity::Moment),
        TraceUnit::Stress => q(Quantity::Stress),
        TraceUnit::ForcePerLength => q(Quantity::ForcePerLength),
        TraceUnit::AreaPerLength => {
            // cm²/m and in²/ft; mm²/mm with millimetre lengths (as the app).
            let sp = match u.length {
                LengthUnit::Mm | LengthUnit::Cm => u.length,
                _ => u.section_property_unit(),
            };
            (sp.to_si().powi(2) / u.length.to_si(), format!("{}²/{}", sp.label(), u.length.label()))
        }
    }
}

/// Four significant digits, never in exponent notation within 0.001…10⁷.
fn fmt_value(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return if v.is_nan() { "n/a".into() } else if v.is_infinite() { if v > 0.0 { "∞".into() } else { "-∞".into() } } else { "0".into() };
    }
    let a = v.abs();
    if (1e-3..1e7).contains(&a) {
        let decimals = (3 - a.log10().floor() as i32).clamp(0, 6) as usize;
        format!("{v:.decimals$}")
    } else {
        keystone_core::units::fmt_sig(v, 4)
    }
}

/// A traced value in display units with its unit.
pub(crate) fn fmt_quantity(v: f64, unit: TraceUnit, u: &UnitSystem) -> String {
    let (f, label) = unit_of(unit, u);
    let d = v / f;
    let force_like = matches!(unit, TraceUnit::Force | TraceUnit::Moment | TraceUnit::Stress | TraceUnit::ForcePerLength);
    let d = if force_like && d.abs() < keystone_io::tables::results::FORCE_NOISE_ABS { 0.0 } else { d };
    let n = fmt_value(d);
    if label.is_empty() { n } else { format!("{n} {label}") }
}

/// The expression with the values substituted; a value with a unit (or a
/// negative one) followed by a power is bracketed: `(540 mm)²`.
fn substitute_display(expression: &str, inputs: &[TraceValue], u: &UnitSystem) -> String {
    let marked = substitute(expression, inputs, |i| format!("\u{1}{}\u{2}", fmt_quantity(i.value, i.unit, u)));
    let mut out = String::with_capacity(marked.len());
    let mut rest = marked.as_str();
    while let Some(a) = rest.find('\u{1}') {
        out.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        let b = after.find('\u{2}').unwrap_or(after.len());
        let value = &after[..b];
        rest = after.get(b + 1..).unwrap_or("");
        let power = rest.starts_with(['²', '³', '^', '⁴']);
        if power && (value.contains(' ') || value.starts_with('-')) {
            out.push_str(&format!("({value})"));
        } else {
            out.push_str(value);
        }
    }
    out.push_str(rest);
    out.replace(" · ", "·").replace('·', " · ")
}

/// The calculation record as a table: Quantity, Clause, Calculation, Result.
pub(crate) fn trace_table(trace: &CheckTrace, caption: &str, u: &UnitSystem) -> Table {
    let mut t = Table::new(caption, vec!["Quantity".into(), "Clause".into(), "Calculation".into(), "Result".into()]);
    for sec in &trace.sections {
        t.styled_row(vec![sec.heading.clone(), String::new(), String::new(), String::new()], RowStyle::Bold);
        for step in &sec.steps {
            match step {
                TraceStep::Value { clause, title, symbol, expression, inputs, value, unit } => {
                    let result = fmt_quantity(*value, *unit, u);
                    let trivial = expression.trim().is_empty() || (inputs.len() == 1 && expression.trim() == format!("{{{}}}", inputs[0].symbol));
                    let calc = if trivial {
                        format!("{symbol} = {result}")
                    } else if inputs.is_empty() {
                        format!("{symbol} = {}", symbolic(expression))
                    } else {
                        format!("{symbol} = {} = {}", symbolic(expression), substitute_display(expression, inputs, u))
                    };
                    t.row(vec![title.clone(), clause.clone(), calc, result]);
                }
                TraceStep::Check { clause, title, symbol, value, limit, comparison, passed } => {
                    let calc = format!("{symbol} = {} {} {}", fmt_value(*value), comparison.symbol().replace("<=", "≤").replace(">=", "≥"), fmt_value(*limit));
                    t.styled_row(vec![title.clone(), clause.clone(), calc, if *passed { "OK".into() } else { "NOT OK".into() }], if *passed { RowStyle::Normal } else { RowStyle::Warning });
                }
                TraceStep::Note(n) => {
                    t.row(vec![n.clone(), String::new(), String::new(), String::new()]);
                }
            }
        }
    }
    t
}

/// The members printed for a run: the group's, else failing and governing ones.
fn members<'a>(rows: &'a [MemberRow], group: Option<&super::GroupFilter>) -> (Vec<&'a MemberRow>, usize) {
    if let Some(g) = group {
        let all: Vec<&MemberRow> = rows.iter().filter(|r| g.frame_ids.contains(&r.frame)).collect();
        let n = all.len();
        return (all.into_iter().take(GROUP_LIMIT).collect(), n);
    }
    let mut by_ratio: Vec<&MemberRow> = rows.iter().filter(|r| r.ratio.is_some()).collect();
    by_ratio.sort_by(|a, b| b.ratio.partial_cmp(&a.ratio).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<&MemberRow> = rows.iter().filter(|r| r.status == CheckStatus::Overstressed).collect();
    for r in by_ratio.into_iter().take(GOVERNING) {
        if !out.iter().any(|o| o.frame == r.frame) {
            out.push(r);
        }
    }
    let n = out.len();
    out.sort_by(|a, b| b.ratio.partial_cmp(&a.ratio).unwrap_or(std::cmp::Ordering::Equal));
    (out.into_iter().take(DEFAULT_LIMIT).collect(), n)
}

pub(crate) fn chapter(ctx: &Ctx, ch: &ChapterSettings, c: &mut Chapter) -> bool {
    let kinds: Vec<DesignKind> = DesignKind::ALL.into_iter().filter(|&k| keystone_session::design::member_count(ctx.model, k) > 0).collect();
    if kinds.is_empty() {
        return false;
    }
    let Some(results) = ctx.results else {
        c.note("No analysis results: run the analysis and the design before printing check sheets.");
        return true;
    };
    let filter = ctx.group_filter(ch, c);
    if filter.is_none() {
        c.note(format!(
            "The failing members and the {GOVERNING} members with the largest ratios of each design (at most {DEFAULT_LIMIT}); choose a group in the report window to print the check sheets of its members."
        ));
    }
    let u = ctx.units;
    for kind in kinds {
        let what = if kind == DesignKind::Steel { "Steel" } else { "Concrete" };
        let Some(run) = ctx.session.valid_run(kind) else {
            c.note(format!("No {} design results for the current analysis: run the {} design to print its check sheets.", kind.noun(), kind.noun()));
            continue;
        };
        let (chosen, total) = members(&run.rows, filter.as_ref());
        if chosen.len() < total {
            c.note(format!("{what}: {} of {total} members printed.", chosen.len()));
        }
        for row in chosen {
            let ratio = row.ratio.map_or(String::new(), |r| format!(", ratio {}", keystone_core::units::fmt_fixed(r, 3)));
            c.heading(format!("{} {} ({}){ratio}", ctx.naming.object("Frame"), row.frame_name, row.section_name));
            let mut kv = vec![("Design".to_string(), format!("{what}, {}", run.standard)), ("Status".to_string(), match &row.status {
                CheckStatus::NotSupported(why) => format!("Not supported: {why}"),
                s => s.label().to_string(),
            })];
            if let Some(src) = row.source {
                kv.push(("Combination".into(), run.source_name(ctx.model, src).to_string()));
            }
            if let Some(x) = row.station {
                kv.push(("Station".into(), format!("{} {}", ctx.fmt(Quantity::Length, x), ctx.unit(Quantity::Length))));
            }
            if !row.governing.is_empty() {
                kv.push(("Governing check".into(), row.governing.clone()));
            }
            c.key_values(kv);
            match run.trace(ctx.model, results, row.frame) {
                Some(trace) => {
                    let caption = match trace.edition {
                        Some(e) => format!("Calculation record, {e} (clauses of this edition)"),
                        None => "Calculation record".to_string(),
                    };
                    c.table(trace_table(&trace, &caption, &u));
                }
                None => {
                    c.note("No calculation record for this member (outside the scope of the design or no results).");
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_design::common::trace::Comparison;

    #[test]
    fn trace_rows_have_formula_substitution_and_result() {
        let mut t = CheckTrace::new("x");
        let s = t.section("Flexure");
        s.value("F2-1", "Plastic moment", "Mn", "{Fy}·{Zx}", &[("Fy", 345e6, TraceUnit::Stress), ("Zx", 1.23e-3, TraceUnit::SectionModulus)], 424.35e3, TraceUnit::Moment);
        s.check("H1-1b", "Interaction", "ratio", 1.12, Comparison::LessOrEqual, 1.0);
        s.note("Lb = L");
        let table = trace_table(&t, "Record", &UnitSystem::KN_M_C);
        assert_eq!(table.rows[0][0], "Flexure");
        assert_eq!(table.style(0), RowStyle::Bold);
        assert_eq!(table.rows[1][1], "F2-1");
        // 345 MPa · 1230 cm³ = 424.4 kN·m (hand: 345e6 × 1.23e-3 = 424 350 N·m).
        assert!(table.rows[1][2].starts_with("Mn = Fy·Zx = 345.0 MPa · 1230 cm³"), "{}", table.rows[1][2]);
        assert!(table.rows[1][3].starts_with("424.4 kN"), "{}", table.rows[1][3]);
        assert_eq!(table.rows[2][2], "ratio = 1.120 ≤ 1.000");
        assert_eq!(table.rows[2][3], "NOT OK");
        assert_eq!(table.style(2), RowStyle::Warning);
        assert_eq!(table.rows[3][0], "Lb = L");
    }
}
