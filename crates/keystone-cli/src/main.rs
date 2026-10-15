use clap::{Parser, Subcommand, ValueEnum};
use keystone_core::{Model, Severity, UnitSystem, templates};
use keystone_io::tables;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "keystone", version, about = "Keystone structural analysis (command line)")]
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
    /// Check a model for errors without analysing it.
    Check { model: PathBuf },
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
            let issues = m.validate();
            for i in &issues {
                let tag = if i.severity == Severity::Error { "error" } else { "warning" };
                println!("{tag}: {}", i.message);
            }
            if issues.iter().any(|i| i.severity == Severity::Error) {
                return Err("model has errors".into());
            }
            println!("{}: {} joints, {} frames — OK", model.display(), m.joints.len(), m.frames.len());
            Ok(())
        }
        Command::Run { model, out, units, json } => {
            let m = load(&model)?;
            let u = match units {
                Some(s) => UnitSystem::parse(&s).ok_or_else(|| format!("unrecognised units '{s}'"))?,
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
                s.pdelta_iterations.map(|n| format!(" (P-Delta: {n} iterations)")).unwrap_or_default()
            );
            print_summary(&m, &results, &u);
            let dir = out.unwrap_or_else(|| {
                let stem = model.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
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
        .map(|c| t.rows.iter().map(|r| r[c].len()).chain([t.headers[c].len()]).max().unwrap_or(0))
        .collect();
    println!("\n{}", t.name);
    let line = |cells: &[String]| {
        cells.iter().zip(&widths).map(|(c, w)| format!("{c:>w$}")).collect::<Vec<_>>().join("  ")
    };
    println!("{}", line(&t.headers));
    for r in &t.rows {
        println!("{}", line(r));
    }
}
