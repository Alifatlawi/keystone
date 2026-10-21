use clap::{Parser, Subcommand, ValueEnum};
use keystone_core::check::{self, CheckOptions, Severity};
use keystone_core::{Model, UnitSystem, templates};
use keystone_design::CheckStatus;
use keystone_design::common::member_rows::MemberRow;
use keystone_io::tables::results as tables;
use keystone_session::Session;
use keystone_session::design::{DesignError, DesignKind, RowSummary};
use std::path::PathBuf;
use std::process::ExitCode;

mod tables_cmd;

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
        /// Design from the envelope of the design combinations per station (faster with many
        /// combinations, slightly conservative) instead of checking each combination.
        #[arg(long)]
        envelope: bool,
    },
    /// Review a model as a checking engineer would (analysing it first): equilibrium per load
    /// case, load sanity, mass and modes, stability, hand-check estimates, model hygiene, drift and
    /// deflection. Exits with an error when an item fails.
    Review {
        model: PathBuf,
        /// Print the review as JSON (SI values) instead of text.
        #[arg(long)]
        json: bool,
        /// Also write the review and the design criteria and assumptions as Markdown to this file.
        #[arg(long)]
        markdown: Option<PathBuf>,
    },
    /// Write the structural analysis report as PDF (or Word when the output ends in .docx) with the
    /// report settings and project information saved in the model. The model is analysed first and
    /// the steel and concrete design run when it has members of that material.
    Report {
        model: PathBuf,
        /// Output file, .pdf or .docx (default: <model>.pdf).
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Leave out the analysis results and the design.
        #[arg(long)]
        no_analysis: bool,
        /// Leave out the steel and concrete design.
        #[arg(long)]
        no_design: bool,
    },
    /// List, export and import the model's tables (Excel workbooks and CSV files) and save
    /// named table sets.
    Tables {
        #[command(subcommand)]
        command: tables_cmd::TablesCommand,
    },
    /// Create a model from a template.
    New {
        #[arg(value_enum)]
        template: Template,
        output: PathBuf,
        /// Mixed building only: also generate the seismic and wind loads and the LRFD
        /// combinations, optimise the steel sections, design the members and run the drift
        /// and deflection checks (the finished demo model; takes a few seconds).
        #[arg(long)]
        complete: bool,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Template {
    Beam,
    Portal,
    Truss,
    Building,
    Slab,
    /// Concrete podium under a braced steel frame (the demo building).
    Mixed,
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
        Command::New { template, output, complete } => {
            if complete {
                if !matches!(template, Template::Mixed) {
                    return Err("--complete is available for the mixed template only".into());
                }
                let opts = keystone_session::demo::MixedBuildOptions::default();
                let (mut session, report) = keystone_session::demo::build_mixed_building(&opts).map_err(|e| e.to_string())?;
                for line in report.lines() {
                    println!("{line}");
                }
                session.save_as(&output).map_err(|e| e.to_string())?;
                println!("wrote {}", output.display());
                return Ok(());
            }
            let model = match template {
                Template::Beam => templates::continuous_beam(&[6.0, 8.0, 6.0]),
                Template::Portal => templates::portal_frame_2d(3, 6.0, 4, 3.5),
                Template::Truss => templates::pratt_truss_2d(8, 3.0, 3.0),
                Template::Slab => templates::slab_building(3, 6.0, 2, 5.0, 3, 3.5, 4),
                Template::Building => templates::space_frame(3, 6.0, 3, 6.0, 5, 3.5),
                Template::Mixed => templates::mixed_building(&templates::MixedBuilding::default()),
            };
            let model = keystone_session::with_code_combinations(model);
            keystone_io::save_model(&output, &model).map_err(|e| e.to_string())?;
            println!("wrote {}", output.display());
            Ok(())
        }
        Command::Check { model } => {
            let m = open(&model)?.model;
            let issues = check::check(&m, &CheckOptions::default());
            for sev in Severity::ALL {
                let group: Vec<_> = issues.iter().filter(|i| i.severity == sev).collect();
                if group.is_empty() {
                    continue;
                }
                println!("{} ({}):", sev.label(), group.len());
                for i in group {
                    println!("  [{}] {}", i.kind.label(), i.message);
                    let m = i.to_message();
                    if let Some(c) = &m.cause {
                        println!("      likely cause: {c}");
                    }
                    if let Some(h) = &m.help {
                        println!("      what to do: {h}");
                    }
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
            envelope,
        } => design(&model, out, units, json, envelope),
        Command::Review {
            model,
            json,
            markdown,
        } => review(&model, json, markdown),
        Command::Report { model, out, no_analysis, no_design } => report(&model, out, no_analysis, no_design),
        Command::Tables { command } => tables_cmd::run(command),
        Command::Run {
            model,
            out,
            units,
            json,
        } => {
            let mut session = open(&model)?;
            let u = match units {
                Some(s) => {
                    UnitSystem::parse(&s).ok_or_else(|| format!("unrecognised units '{s}'"))?
                }
                None => session.model.display_units,
            };
            let results = session.analyze().map_err(|e| analysis_failed(&session.model, &e))?;
            let m = &session.model;
            if !results.mesh.is_empty() {
                println!("{}", results.mesh.summary.message());
            }
            for w in &results.warnings {
                for line in w.lines() {
                    println!("{line}");
                }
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
            print_summary(m, &results, &u);
            let dir = out.unwrap_or_else(|| {
                let stem = model
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("model");
                model.with_file_name(format!("{stem}_results"))
            });
            let files = tables::export_csv(&dir, m, &results, &u).map_err(|e| e.to_string())?;
            if json {
                let path = dir.join("results.json");
                let text = serde_json::to_string_pretty(&*results).map_err(|e| e.to_string())?;
                std::fs::write(&path, text).map_err(|e| e.to_string())?;
                println!("wrote {}", path.display());
            }
            println!("wrote {} tables to {}", files.len(), dir.display());
            Ok(())
        }
    }
}

fn review(path: &PathBuf, json: bool, markdown: Option<PathBuf>) -> Result<(), String> {
    let mut session = open(path)?;
    let review = session.analyze_and_review();
    if json {
        let text = serde_json::to_string_pretty(&review.to_json(&session.model))
            .map_err(|e| e.to_string())?;
        println!("{text}");
    } else {
        print!("{}", review.to_text(&session.model));
    }
    if let Some(file) = markdown {
        let text = format!(
            "{}\n{}",
            review.to_markdown(&session.model),
            session.design_basis().to_markdown()
        );
        std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        if !json {
            println!("wrote {}", file.display());
        }
    }
    let [fails, ..] = review.counts();
    if fails > 0 {
        return Err(format!("the review found {fails} failing item(s)"));
    }
    Ok(())
}

/// `keystone report`: analysis, design (when the model has the members),
/// then the report with the model's report settings.
fn report(path: &PathBuf, out: Option<PathBuf>, no_analysis: bool, no_design: bool) -> Result<(), String> {
    let mut session = open(path)?;
    if !no_analysis {
        session.analyze().map_err(|e| analysis_failed(&session.model, &e))?;
        if !no_design {
            for kind in [DesignKind::Steel, DesignKind::Concrete] {
                if keystone_session::design::member_count(&session.model, kind) > 0 {
                    if let Err(e) = session.run_design(kind) {
                        println!("{} not included: {e}", kind.title());
                    }
                }
            }
        }
    }
    let out = out.unwrap_or_else(|| path.with_extension("pdf"));
    let settings = session.model.report_settings();
    let report = keystone_report::build_report(&session, &settings, &keystone_report::BuildOptions::default());
    let word = out.extension().is_some_and(|e| e.eq_ignore_ascii_case("docx"));
    let (bytes, pages) = if word {
        (keystone_report::write_docx(&report), String::new())
    } else {
        let l = keystone_report::layout(&report);
        (keystone_report::pdf_from_layout(&l, &report), format!(", {} pages", l.pages.len()))
    };
    std::fs::write(&out, bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("wrote {} ({} chapters{pages})", out.display(), report.chapters.len());
    Ok(())
}

/// An analysis error as text for `error: …`: what is wrong, then indented
/// lines with the likely cause and what to do.
fn analysis_failed(model: &Model, e: &keystone_solver::AnalysisError) -> String {
    let m = e.message(model);
    let mut lines = m.lines();
    lines[0] = m.text.clone();
    lines.join("\n")
}

/// A session on a model file (with its saved design settings).
fn open(path: &PathBuf) -> Result<Session, String> {
    Session::open(path).map_err(|e| format!("{}: {e}", path.display()))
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
    // (`model` is the run's basis: an envelope run names its envelope combinations.)
    let s = RowSummary::of(rows);
    let max = s.max.map(|(v, k)| {
        let r = &rows[k];
        (
            v,
            r.frame_name.clone(),
            r.source
                .map(|s| model.source_name(s).to_string())
                .unwrap_or_default(),
        )
    });
    Summary {
        checked: s.checked,
        failing: s.failing,
        unsupported: s.not_checked,
        max,
    }
}

fn design(
    path: &PathBuf,
    out: Option<PathBuf>,
    units: Option<String>,
    json: bool,
    envelope: bool,
) -> Result<(), String> {
    let mut session = open(path)?;
    if envelope {
        session.design.settings.mode = keystone_design::DesignMode::Envelope;
    }
    let u = match units {
        Some(s) => UnitSystem::parse(&s).ok_or_else(|| format!("unrecognised units '{s}'"))?,
        None => session.model.display_units,
    };
    let results = session.analyze().map_err(|e| analysis_failed(&session.model, &e))?;
    for w in &results.warnings {
        for line in w.lines() {
            println!("{line}");
        }
    }
    let dir = out.unwrap_or_else(|| {
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
        path.with_file_name(format!("{stem}_design"))
    });
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // Steel, then concrete, with the settings saved in the model file.
    let outcomes = DesignKind::ALL.map(|k| (k, session.run_design(k).map(|_| ())));
    let m = &session.model;
    let mut tables: Vec<tables::Table> = Vec::new();
    let mut summaries = serde_json::Map::new();
    let mut report = |label: &str, code: &str, rows: &[MemberRow], table: tables::Table, names: &Model| {
        let s = summarise(rows, names);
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
    for (kind, outcome) in outcomes {
        let (label, title) = match kind {
            DesignKind::Steel => ("Steel", "Steel design"),
            DesignKind::Concrete => ("Concrete", "Concrete design"),
        };
        match outcome {
            Ok(()) => {
                let run = session.design.run_of(kind).expect("the design just run");
                let names = run.basis(m, &results).0;
                let t = keystone_io::tables::design::member_design(
                    title,
                    &run.rows,
                    &run.code,
                    names,
                    &u,
                );
                let code = match &run.envelope {
                    Some(e) => format!("{}, envelope of {} combinations", run.code, e.combined.len()),
                    None => run.code.clone(),
                };
                report(label, &code, &run.rows, t, names);
            }
            Err(DesignError::NoSources) => {
                println!("\n{label} design skipped: no design combinations or static cases")
            }
            Err(_) => {}
        }
    }
    service_checks(&mut session, &u, &mut tables, &mut summaries);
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
    session: &mut Session,
    u: &UnitSystem,
    tables: &mut Vec<tables::Table>,
    summaries: &mut serde_json::Map<String, serde_json::Value>,
) {
    use keystone_io::tables::design::{member_deflections, storey_drifts};
    let saved = |b: bool| if b { "saved inputs" } else { "default inputs" };
    let service = &session.design.settings.service;
    let (deflection_saved, drift_saved) = (service.deflection.is_some(), service.drift.is_some());
    let inputs = service.deflection_or_default(&session.model);
    if let Ok(checks) = session.check_deflections(&inputs) {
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
            saved(deflection_saved),
            checks.len()
        );
        summaries.insert(
            "deflection".into(),
            serde_json::json!({"members": checks.len(), "failing": over, "max_ratio": worst}),
        );
        tables.push(member_deflections(checks, u));
    }
    let inputs = session
        .design
        .settings
        .service
        .drift_or_default(&session.model);
    if let Ok(check) = session.check_drift(&inputs) {
        let t = storey_drifts(check, u);
        if !t.rows.is_empty() {
            let worst = check
                .governing
                .and_then(|k| check.storeys.get(k))
                .map_or(0.0, |s| s.ratio);
            let over = check.storeys.iter().filter(|s| s.ratio > 1.0).count();
            println!(
                "\nStorey drift ({}): {} storey result(s), {over} over the limit, largest utilisation {worst:.3}",
                saved(drift_saved),
                check.storeys.len()
            );
            summaries.insert("drift".into(), serde_json::json!({"results": check.storeys.len(), "failing": over, "max_utilisation": worst}));
            tables.push(t);
        }
    }
}
