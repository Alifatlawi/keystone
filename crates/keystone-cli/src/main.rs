use clap::{Parser, Subcommand, ValueEnum};
use keystone_core::check::{self, CheckOptions, Severity};
use keystone_core::{Model, UnitSystem, templates};
use keystone_design::common::member_rows::{MemberRow, concrete_rows, steel_code_label, steel_rows};
use keystone_design::common::serviceability::settings::{run_deflection_check, run_drift_check};
use keystone_design::{CheckStatus, DesignSettings};
use keystone_io::tables::results as tables;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "keystone",
    version,
    about = "Keystone structural analysis (command line)"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Analyse a model and write result tables.
    Run {
        model: PathBuf,
        /// Output directory for CSV tables (default: <model>_results).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Display units, e.g. "kN,m,C" or "kip,in,F" (default: the model's units).
        #[arg(long)]
        units: Option<String>,
        /// Also write the full results as JSON (SI units).
        #[arg(long)]
        json: bool,
    },
    /// Check a model for problems (definitions, geometry, connectivity, loads) without analysing it.
    Check { model: PathBuf },
    /// Analyse a model if needed, then run the steel and concrete design with the settings saved in
    /// the model file, plus the saved deflection and storey drift checks.
    Design {
        model: PathBuf,
        /// Output directory for CSV tables (default: <model>_design).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Display units, e.g. "kN,m,C" or "kip,in,F" (default: the model's units).
        #[arg(long)]
        units: Option<String>,
        /// Also write the summary and tables as design.json.
        #[arg(long)]
        json: bool,
    },
    /// Create a model from a template.
    New {
        #[arg(value_enum)]
        template: Template,
        output: PathBuf,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Template {
    Beam,
    Portal,
    Truss,
    Building,
    Slab,
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<(), String> {
    match cli.command {
        Command::New { template, output } => {
            let model = match template {
                Template::Beam => templates::continuous_beam(&[6.0, 8.0, 6.0]),
                Template::Portal => templates::portal_frame_2d(3, 6.0, 4, 3.5),
                Template::Truss => templates::pratt_truss_2d(8, 3.0, 3.0),
                Template::Slab => templates::slab_building(3, 6.0, 2, 5.0, 3, 3.5, 4),
                Template::Building => templates::space_frame(3, 6.0, 3, 6.0, 5, 3.5),
            };
            keystone_io::save_model(&output, &model).map_err(|e| e.to_string())?;
            println!("wrote {}", output.display());
            Ok(())
        }
        Command::Check { model } => {
            let m = load(&model)?;
            let issues = check::check(&m, &CheckOptions::default());
            for sev in Severity::ALL {
                let group: Vec<_> = issues.iter().filter(|i| i.severity == sev).collect();
                if group.is_empty() {
                    continue;
                }
                println!("{} ({}):", sev.label(), group.len());
                for i in group {
                    println!("  [{}] {}", i.kind.label(), i.message);
                }
            }
            let (errors, warnings, infos) = check::summary(&issues);
            println!(
                "{}: {} joints, {} frames: {errors} error(s), {warnings} warning(s), {infos} note(s)",
                model.display(),
                m.joints.len(),
                m.frames.len()
            );
            if errors > 0 {
                return Err("model has errors".into());
            }
            Ok(())
        }
        Command::Design {
            model,
            out,
            units,
            json,
        } => design(&model, out, units, json),
        Command::Run {
            model,
            out,
            units,
            json,
        } => {
            let m = load(&model)?;
            let u = match units {
                Some(s) => {
                    UnitSystem::parse(&s).ok_or_else(|| format!("unrecognised units '{s}'"))?
                }
                None => m.display_units,
            };
            let results = keystone_solver::analyze(&m).map_err(|e| e.to_string())?;
            for w in &results.warnings {
                println!("warning: {w}");
            }
            let s = &results.stats;
            println!(
                "analysed {} joints, {} frames, {} equations in {:.1} ms{}",
                s.joints,
                s.frames,
                s.equations,
                s.elapsed_ms,
                s.pdelta_iterations
                    .map(|n| format!(" (P-Delta: {n} iterations)"))
                    .unwrap_or_default()
            );
            print_summary(&m, &results, &u);
            let dir = out.unwrap_or_else(|| {
                let stem = model
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("model");
                model.with_file_name(format!("{stem}_results"))
            });
            let files = tables::export_csv(&dir, &m, &results, &u).map_err(|e| e.to_string())?;
            if json {
                let path = dir.join("results.json");
                let text = serde_json::to_string_pretty(&results).map_err(|e| e.to_string())?;
                std::fs::write(&path, text).map_err(|e| e.to_string())?;
                println!("wrote {}", path.display());
            }
            println!("wrote {} tables to {}", files.len(), dir.display());
            Ok(())
        }
    }
}

fn load(path: &PathBuf) -> Result<Model, String> {
    keystone_io::load_model(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn print_summary(m: &Model, r: &keystone_solver::AnalysisResults, u: &UnitSystem) {
    let sources = tables::static_sources(m, r);
    let base = tables::base_reactions(r, &sources, u);
    print_table(&base);
    let periods = tables::modal_periods(m, r);
    if !periods.rows.is_empty() {
        let mut short = periods.clone();
        short.rows.truncate(12);
        print_table(&short);
    }
}

fn print_table(t: &tables::Table) {
    let widths: Vec<usize> = (0..t.headers.len())
        .map(|c| {
            t.rows
                .iter()
                .map(|r| r[c].len())
                .chain([t.headers[c].len()])
                .max()
                .unwrap_or(0)
        })
        .collect();
    println!("\n{}", t.name);
    let line = |cells: &[String]| {
        cells
            .iter()
            .zip(&widths)
            .map(|(c, w)| format!("{c:>w$}"))
            .collect::<Vec<_>>()
            .join("  ")
    };
    println!("{}", line(&t.headers));
    for r in &t.rows {
        println!("{}", line(r));
    }
}

/// Counts and extremes of a set of design rows.
struct Summary {
    checked: usize,
    failing: usize,
    unsupported: usize,
    max: Option<(f64, String, String)>,
}

fn summarise(rows: &[MemberRow], model: &Model) -> Summary {
    let mut max: Option<(f64, String, String)> = None;
    for r in rows {
        if let Some(v) = r.color_ratio {
            if max.as_ref().is_none_or(|m| v > m.0) {
                max = Some((
                    v,
                    r.frame_name.clone(),
                    r.source
                        .map(|s| model.source_name(s).to_string())
                        .unwrap_or_default(),
                ));
            }
        }
    }
    let checked = rows.iter().filter(|r| r.is_checked()).count();
    let failing = rows
        .iter()
        .filter(|r| r.status == CheckStatus::Overstressed)
        .count();
    Summary {
        checked,
        failing,
        unsupported: rows.len() - checked,
        max,
    }
}

fn design(
    path: &PathBuf,
    out: Option<PathBuf>,
    units: Option<String>,
    json: bool,
) -> Result<(), String> {
    let doc = keystone_io::load_document(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (m, settings) = (doc.model, doc.design);
    let u = match units {
        Some(s) => UnitSystem::parse(&s).ok_or_else(|| format!("unrecognised units '{s}'"))?,
        None => m.display_units,
    };
    let results = keystone_solver::analyze(&m).map_err(|e| e.to_string())?;
    for w in &results.warnings {
        println!("warning: {w}");
    }
    let dir = out.unwrap_or_else(|| {
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
        path.with_file_name(format!("{stem}_design"))
    });
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut tables: Vec<tables::Table> = Vec::new();
    let mut summaries = serde_json::Map::new();
    let mut report = |label: &str, code: &str, rows: &[MemberRow], table: tables::Table| {
        let s = summarise(rows, &m);
        println!(
            "\n{label} design ({code}): {} member(s) checked, {} failing, {} not supported or without results",
            s.checked, s.failing, s.unsupported
        );
        match &s.max {
            Some((v, f, c)) => println!("  largest ratio {v:.3} ({f}, {c})"),
            None => println!("  no ratios"),
        }
        for r in rows
            .iter()
            .filter(|r| r.status == CheckStatus::Overstressed)
        {
            println!(
                "  FAIL {} ({}): ratio {}",
                r.frame_name,
                r.section_name,
                r.color_ratio.map_or("n/a".into(), |v| format!("{v:.3}"))
            );
        }
        summaries.insert(
            label.to_lowercase(),
            serde_json::json!({
                "code": code, "checked": s.checked, "failing": s.failing, "not_supported": s.unsupported,
                "max_ratio": s.max.as_ref().map(|x| x.0), "max_ratio_frame": s.max.as_ref().map(|x| x.1.clone()),
            }),
        );
        tables.push(table);
    };
    let designed = |kind: keystone_core::MaterialKind| {
        m.frames
            .values()
            .filter(|f| {
                m.sections
                    .get(f.section)
                    .and_then(|s| m.materials.get(s.material))
                    .is_some_and(|mat| mat.kind == kind)
            })
            .count()
    };
    if designed(keystone_core::MaterialKind::Steel) > 0 {
        let sources = settings.steel_sources(&m);
        if sources.is_empty() {
            println!("\nSteel design skipped: no design combinations or static cases");
        } else {
            let checks =
                keystone_design::check_steel_model(&m, &results, &sources, &settings.steel);
            let rows = steel_rows(&checks);
            let code = steel_code_label(&settings);
            let t = keystone_io::tables::design::member_design("Steel design", &rows, &code, &m, &u);
            report("Steel", &code, &rows, t);
        }
    }
    if designed(keystone_core::MaterialKind::Concrete) > 0 {
        let sources = settings.concrete_sources(&m);
        if sources.is_empty() {
            println!("\nConcrete design skipped: no design combinations or static cases");
        } else {
            let designs = keystone_design::design_concrete_model(
                &m,
                &results,
                &sources,
                settings.concrete_code,
                &settings.concrete,
            );
            let rows = concrete_rows(&designs, &settings);
            let code = settings.concrete_code.label();
            let t =
                keystone_io::tables::design::member_design("Concrete design", &rows, code, &m, &u);
            report("Concrete", code, &rows, t);
        }
    }
    service_checks(&m, &results, &settings, &u, &mut tables, &mut summaries);
    let mut written = 0;
    for t in tables.iter().filter(|t| !t.rows.is_empty()) {
        let file = dir.join(format!("{}.csv", t.name.to_lowercase().replace(' ', "_")));
        std::fs::write(&file, t.to_csv()).map_err(|e| e.to_string())?;
        written += 1;
    }
    if json {
        let tabs: Vec<_> = tables
            .iter()
            .map(|t| serde_json::json!({"name": t.name, "headers": t.headers, "rows": t.rows}))
            .collect();
        let doc = serde_json::json!({"model": path.display().to_string(), "summary": summaries, "tables": tabs});
        let file = dir.join("design.json");
        std::fs::write(
            &file,
            serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        println!("\nwrote {}", file.display());
    }
    println!("wrote {written} tables to {}", dir.display());
    Ok(())
}

fn service_checks(
    m: &Model,
    results: &keystone_solver::AnalysisResults,
    settings: &DesignSettings,
    u: &UnitSystem,
    tables: &mut Vec<tables::Table>,
    summaries: &mut serde_json::Map<String, serde_json::Value>,
) {
    use keystone_io::tables::design::{member_deflections, storey_drifts};
    let saved = |b: bool| if b { "saved inputs" } else { "default inputs" };
    let inputs = settings.service.deflection_or_default(m);
    if let Ok(checks) = run_deflection_check(m, results, &inputs) {
        let over = checks
            .iter()
            .filter(|c| c.status == CheckStatus::Overstressed)
            .count();
        let worst = checks
            .iter()
            .filter(|c| c.source.is_some())
            .map(|c| c.ratio)
            .fold(0.0, f64::max);
        println!(
            "\nDeflections ({}): {} member(s), {over} over the limit, largest ratio {worst:.3}",
            saved(settings.service.deflection.is_some()),
            checks.len()
        );
        summaries.insert(
            "deflection".into(),
            serde_json::json!({"members": checks.len(), "failing": over, "max_ratio": worst}),
        );
        tables.push(member_deflections(&checks, u));
    }
    let inputs = settings.service.drift_or_default(m);
    if let Ok(check) = run_drift_check(m, results, &inputs) {
        let t = storey_drifts(&check, u);
        if !t.rows.is_empty() {
            let worst = check
                .governing
                .and_then(|k| check.storeys.get(k))
                .map_or(0.0, |s| s.ratio);
            let over = check.storeys.iter().filter(|s| s.ratio > 1.0).count();
            println!(
                "\nStorey drift ({}): {} storey result(s), {over} over the limit, largest utilisation {worst:.3}",
                saved(settings.service.drift.is_some()),
                check.storeys.len()
            );
            summaries.insert("drift".into(), serde_json::json!({"results": check.storeys.len(), "failing": over, "max_utilisation": worst}));
            tables.push(t);
        }
    }
}
