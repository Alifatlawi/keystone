//! Anonymised performance summaries, benchmark records and the human table.
//!
//! [`profile_summary`] and [`derived_ms`] live in `keystone_session::profile`,
//! so the desktop app's Tools > Performance report… gives the same summary
//! for a user's model as the suite records for its benchmark models.

use crate::measure::Timings;
use crate::models::Spec;
use crate::run::SolverInfo;
use keystone_core::Model;
pub use keystone_session::profile::{derived_ms, profile_summary};
use serde_json::{Map, Value, json};

/// One benchmark result line: the model's name and target plus its profile
/// summary, with the equation solver and its factor size added to `analysis`.
pub fn bench_record(spec: &Spec, model: &Model, timings: &Timings, solver: &SolverInfo) -> Value {
    let mut out = Map::new();
    out.insert("name".into(), json!(spec.name));
    out.insert("description".into(), json!(spec.describe()));
    out.insert("target_equations".into(), json!(spec.target_equations));
    if let Value::Object(summary) = profile_summary(model, timings) {
        for (k, v) in summary {
            if !matches!(
                k.as_str(),
                "report" | "version" | "program_version" | "platform"
            ) {
                out.insert(k, v);
            }
        }
    }
    if let Some(Value::Object(a)) = out.get_mut("analysis") {
        a.insert("solver".into(), json!(solver.solver));
        a.insert("factor_entries".into(), json!(solver.factor_entries));
        let mb = solver.factor_entries.map(|p| (p as f64 * 8.0 / (1024.0 * 1024.0) * 10.0).round() / 10.0);
        a.insert("factor_mb".into(), json!(mb));
    }
    out.insert(
        "build".into(),
        json!(if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }),
    );
    Value::Object(out)
}

fn fmt_ms(v: Option<f64>) -> String {
    match v {
        None => "-".into(),
        Some(ms) if ms < 1.0 => format!("{ms:.2}ms"),
        Some(ms) if ms < 1000.0 => format!("{ms:.0}ms"),
        Some(ms) if ms < 100_000.0 => format!("{:.2}s", ms / 1e3),
        Some(ms) => format!("{:.0}s", ms / 1e3),
    }
}

fn fmt_count(v: Option<f64>) -> String {
    match v {
        None => "-".into(),
        Some(x) if x >= 1e6 => format!("{:.1}M", x / 1e6),
        Some(x) => format!("{x:.0}"),
    }
}

/// A table column: heading and how to format a record's cell.
type Column = (&'static str, fn(&Value) -> String);

/// Renders benchmark records (as produced by [`bench_record`]) as a text table.
pub fn table(records: &[Value]) -> String {
    let columns: [Column; 18] = [
        ("model", |r| r["name"].as_str().unwrap_or("?").to_string()),
        ("eq", |r| fmt_count(r["analysis"]["equations"].as_f64())),
        ("profile", |r| fmt_count(r["analysis"]["profile"].as_f64())),
        ("sky MB", |r| {
            r["analysis"]["skyline_mb"]
                .as_f64()
                .map_or("-".into(), |v| format!("{v:.0}"))
        }),
        ("solver", |r| r["analysis"]["solver"].as_str().unwrap_or("-").to_string()),
        ("fact MB", |r| {
            r["analysis"]["factor_mb"]
                .as_f64()
                .map_or("-".into(), |v| format!("{v:.0}"))
        }),
        ("build", |r| fmt_ms(r["stages_ms"]["build"].as_f64())),
        ("check", |r| fmt_ms(r["stages_ms"]["validate"].as_f64())),
        ("prepare", |r| fmt_ms(r["stages_ms"]["prepare"].as_f64())),
        ("asm+fact", |r| {
            let d = &r["derived_ms"];
            match d["assemble_factor"].as_f64() {
                Some(v) => fmt_ms(Some(v)),
                None => d["assemble_factor_solves"]
                    .as_f64()
                    .map_or("-".into(), |v| format!("({})", fmt_ms(Some(v)))),
            }
        }),
        ("solves", |r| {
            fmt_ms(r["derived_ms"]["solves_recovery_combos"].as_f64())
        }),
        ("static", |r| fmt_ms(r["stages_ms"]["static_all"].as_f64())),
        ("modal", |r| fmt_ms(r["stages_ms"]["modal"].as_f64())),
        ("eigen", |r| fmt_ms(r["derived_ms"]["eigen"].as_f64())),
        ("design", |r| fmt_ms(r["stages_ms"]["design"].as_f64())),
        ("save", |r| fmt_ms(r["stages_ms"]["save"].as_f64())),
        ("load", |r| fmt_ms(r["stages_ms"]["load"].as_f64())),
        ("peak MB", |r| {
            r["peak_rss_mb"]
                .as_f64()
                .map_or("n/a".into(), |v| format!("{v:.0}"))
        }),
    ];
    let cells: Vec<Vec<String>> = records
        .iter()
        .map(|r| columns.iter().map(|(_, f)| f(r)).collect())
        .collect();
    let widths: Vec<usize> = columns
        .iter()
        .enumerate()
        .map(|(c, (h, _))| {
            cells
                .iter()
                .map(|row| row[c].len())
                .chain([h.len()])
                .max()
                .unwrap_or(0)
        })
        .collect();
    let line = |row: Vec<String>| {
        row.iter()
            .enumerate()
            .map(|(c, s)| {
                if c == 0 {
                    format!("{s:<w$}", w = widths[c])
                } else {
                    format!("{s:>w$}", w = widths[c])
                }
            })
            .collect::<Vec<_>>()
            .join("  ")
    };
    let mut out = line(columns.iter().map(|(h, _)| h.to_string()).collect());
    out.push('\n');
    out.push_str(&"-".repeat(out.len() - 1));
    for row in cells {
        out.push('\n');
        out.push_str(&line(row));
    }
    out.push('\n');
    out
}
