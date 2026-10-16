//! Anonymised performance summaries, benchmark records and the human table.

use crate::measure::{Timings, mb};
use crate::models::Spec;
use crate::run::frames_of;
use keystone_core::{LoadCaseKind, MaterialKind, Model};
use serde_json::{Map, Value, json};

fn round(x: f64, digits: i32) -> f64 {
    let s = 10f64.powi(digits);
    (x * s).round() / s
}

/// Differences between the analysis runs that isolate the stages in between
/// (see [`crate::run`]); a stage is left out when one of its runs is missing.
pub fn derived_ms(t: &Timings) -> Map<String, Value> {
    let mut out = Map::new();
    let mut put = |key: &str, a: &str, b: &str| {
        if let (Some(a), Some(b)) = (t.ms(a), t.ms(b)) {
            out.insert(key.into(), json!(round((a - b).max(0.0), 2)));
        }
    };
    // DOF map, element properties and frame splitting (prepare less the model check).
    put("dofmap_elements", "prepare", "validate");
    // Stiffness assembly, ordering, factorisation and one solve with recovery.
    put("assemble_factor", "static_1", "prepare");
    // The remaining static solves, recovery and the combinations.
    put("solves_recovery_combos", "static_all", "static_1");
    // Mass assembly and the eigen solution (modal less a one-case static run).
    put("eigen", "modal", "static_1");
    // Without the one-case run: assembly, factorisation and every static solve.
    if t.ms("static_1").is_none() {
        put("assemble_factor_solves", "static_all", "prepare");
        put("eigen_and_factor", "modal", "prepare");
    }
    out
}

/// Anonymised performance profile of a model: counts and timings only, never
/// names, coordinates, section sizes or loads, so a user can send it without
/// sharing the model. This is the basis of the "performance report" export
/// (roadmap item U6); `bench/README.md` describes how the app can produce it.
pub fn profile_summary(model: &Model, timings: &Timings) -> Value {
    let cases = |f: fn(&LoadCaseKind) -> bool| model.cases.values().filter(|c| f(&c.kind)).count();
    let counts = json!({
        "joints": model.joints.len(),
        "restrained_joints": model.joints.values().filter(|j| j.restraint.iter().any(|&r| r)).count(),
        "frames": model.frames.len(),
        "frames_steel": frames_of(model, MaterialKind::Steel),
        "frames_concrete": frames_of(model, MaterialKind::Concrete),
        "areas": model.areas.len(),
        "diaphragms": model.diaphragms.len(),
        "materials": model.materials.len(),
        "frame_sections": model.sections.len(),
        "shell_sections": model.shell_sections.len(),
        "load_patterns": model.patterns.len(),
        "load_cases": {
            "static": cases(|k| matches!(k, LoadCaseKind::LinearStatic { .. })),
            "modal": cases(|k| matches!(k, LoadCaseKind::Modal { .. })),
            "response_spectrum": cases(|k| matches!(k, LoadCaseKind::ResponseSpectrum { .. })),
            "time_history": cases(|k| matches!(k, LoadCaseKind::LinearTimeHistory { .. })),
        },
        "combinations": model.combos.len(),
        "joint_loads": model.joint_loads.len(),
        "frame_loads": model.frame_loads.len(),
        "area_loads": model.area_loads.len(),
        "active_dofs": model.options.active_dofs.iter().filter(|&&d| d).count(),
        "p_delta": model.options.p_delta.is_some(),
        "auto_mesh_frames": model.options.auto_mesh_frames,
    });
    let skyline_mb = timings.profile.map(|p| round(mb(p as u64 * 8), 1));
    let column_height = match (timings.profile, timings.equations) {
        (Some(p), Some(n)) if n > 0 => Some(round(p as f64 / n as f64, 1)),
        _ => None,
    };
    let stages: Map<String, Value> = timings
        .stages
        .iter()
        .map(|s| (s.name.to_string(), json!(round(s.ms, 2))))
        .collect();
    let memory: Map<String, Value> = timings
        .stages
        .iter()
        .filter_map(|s| Some((s.name.to_string(), json!(round(mb(s.peak_rss_after?), 1)))))
        .collect();
    json!({
        "report": "keystone-performance-report",
        "version": 1,
        "program_version": env!("CARGO_PKG_VERSION"),
        "platform": {
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "cores": crate::machine::cores(),
        },
        "model": counts,
        "analysis": {
            "equations": timings.equations,
            "profile": timings.profile,
            "skyline_mb": skyline_mb,
            "solver": timings.solver,
            "factor_entries": timings.factor_entries,
            "factor_mb": timings.factor_entries.map(|p| round(mb(p as u64 * 8), 1)),
            "mean_column_height": column_height,
            "frame_elements": timings.frame_elements,
            "modes": timings.modes,
        },
        "design_members": timings.design_members,
        "stages_ms": stages,
        "derived_ms": derived_ms(timings),
        "peak_rss_after_mb": if memory.is_empty() { Value::Null } else { Value::Object(memory) },
        "peak_rss_mb": timings.peak_rss().map(|b| round(mb(b), 1)),
        "file_mb": timings.file_bytes.map(|b| round(mb(b), 2)),
    })
}

/// One benchmark result line: the model's name and target plus its profile summary.
pub fn bench_record(spec: &Spec, model: &Model, timings: &Timings) -> Value {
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
