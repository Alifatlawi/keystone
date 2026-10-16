//! `keystone-bench`: runs the benchmark models and reports time per stage and
//! peak memory. Each model runs in its own child process so its peak memory
//! is its own. See `bench/README.md`.

use clap::Parser;
use keystone_bench::{RunOptions, bench_record, machine, models, run_spec, select, table};
use keystone_core::EquationSolver;
use serde_json::{Map, Value, json};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};

#[derive(Parser)]
#[command(
    name = "keystone-bench",
    about = "Keystone benchmark suite: time per stage and peak memory"
)]
struct Cli {
    /// Only the 1k and 10k models (the CI set).
    #[arg(long)]
    quick: bool,
    /// Include the 500k-equation tall building.
    #[arg(long)]
    large: bool,
    /// Run the models whose name contains NAME (repeatable).
    #[arg(long, value_name = "NAME")]
    filter: Vec<String>,
    /// Print one JSON line per model instead of the table.
    #[arg(long)]
    json: bool,
    /// Append the results to the history file with commit, date and machine.
    #[arg(long)]
    record: bool,
    /// History file for --record [default: bench/history.jsonl in the repository].
    #[arg(long, value_name = "FILE")]
    history: Option<PathBuf>,
    /// List the models and exit.
    #[arg(long)]
    list: bool,
    /// Run every model in this process (peak memory then accumulates across models).
    #[arg(long)]
    in_process: bool,
    /// Directory for the .ksm files written by the save stage.
    #[arg(long, value_name = "DIR")]
    out_dir: Option<PathBuf>,
    /// Keep the .ksm files written by the save stage.
    #[arg(long)]
    keep_files: bool,
    /// Separate factorisation from the solves with a one-case analysis for
    /// every model (default: only up to 30k equations).
    #[arg(long, conflicts_with = "no_split")]
    split: bool,
    /// Never run the one-case analysis.
    #[arg(long)]
    no_split: bool,
    /// Equation solver: auto (default), skyline or sparse.
    #[arg(long, value_name = "SOLVER", default_value = "auto", value_parser = parse_solver)]
    solver: EquationSolver,
    /// Internal: run one model and print its record.
    #[arg(long, hide = true, value_name = "NAME")]
    child: Option<String>,
}

fn parse_solver(s: &str) -> Result<EquationSolver, String> {
    match s {
        "auto" => Ok(EquationSolver::Auto),
        "skyline" => Ok(EquationSolver::Skyline),
        "sparse" => Ok(EquationSolver::Sparse),
        _ => Err(format!("'{s}': expected auto, skyline or sparse")),
    }
}

fn solver_arg(s: EquationSolver) -> &'static str {
    match s {
        EquationSolver::Auto => "auto",
        EquationSolver::Skyline => "skyline",
        EquationSolver::Sparse => "sparse",
    }
}

fn repo_dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn run_options(cli: &Cli) -> RunOptions {
    let split = if cli.split {
        Some(true)
    } else if cli.no_split {
        Some(false)
    } else {
        None
    };
    RunOptions {
        out_dir: cli.out_dir.clone(),
        keep_file: cli.keep_files,
        split,
        solver: cli.solver,
    }
}

fn run_here(name: &str, cli: &Cli) -> Result<Value, String> {
    let spec = models::spec(name).ok_or_else(|| format!("unknown model '{name}'"))?;
    let (model, timings, solver) = run_spec(spec, &run_options(cli))?;
    Ok(bench_record(spec, &model, &timings, &solver))
}

fn run_child(name: &str, cli: &Cli) -> Result<Value, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(exe);
    cmd.args(["--child", name]);
    if let Some(dir) = &cli.out_dir {
        cmd.arg("--out-dir").arg(dir);
    }
    if cli.keep_files {
        cmd.arg("--keep-files");
    }
    if cli.split {
        cmd.arg("--split");
    }
    if cli.no_split {
        cmd.arg("--no-split");
    }
    cmd.args(["--solver", solver_arg(cli.solver)]);
    let out = cmd
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("{name}: benchmark process failed ({})", out.status));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text
        .lines()
        .rev()
        .find(|l| l.starts_with('{'))
        .ok_or("no result from the benchmark process")?;
    serde_json::from_str(line).map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Some(name) = &cli.child {
        return match run_here(name, &cli) {
            Ok(record) => {
                println!("{record}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::FAILURE
            }
        };
    }
    let specs = select(cli.quick, cli.large, &cli.filter);
    if cli.list {
        for s in models::SPECS {
            let tag = if s.quick {
                "quick"
            } else if s.large {
                "--large"
            } else {
                ""
            };
            println!(
                "{:<11} {:>8} eq  {:<8} {}",
                s.name,
                models::nominal_equations(s),
                tag,
                s.describe()
            );
        }
        return ExitCode::SUCCESS;
    }
    if specs.is_empty() {
        eprintln!("no model matches; see --list");
        return ExitCode::FAILURE;
    }
    if cli.record && cfg!(debug_assertions) {
        eprintln!(
            "--record needs a release build: cargo run --release -p keystone-bench -- --record"
        );
        return ExitCode::FAILURE;
    }
    if cfg!(debug_assertions) {
        eprintln!("note: debug build; timings are not representative (use --release)");
    }

    let meta = cli.record.then(|| {
        let (commit, dirty) = machine::commit(&repo_dir());
        json!({ "date": machine::utc_now(), "commit": commit, "dirty": dirty, "machine": machine::machine() })
    });
    let mut records = Vec::new();
    let mut failed = false;
    for spec in specs {
        eprintln!(
            "{} ({}, {} equations) ...",
            spec.name,
            spec.describe(),
            models::nominal_equations(spec)
        );
        let result = if cli.in_process {
            run_here(spec.name, &cli)
        } else {
            run_child(spec.name, &cli)
        };
        match result {
            Ok(mut record) => {
                if let (Some(Value::Object(meta)), Value::Object(r)) = (&meta, &mut record) {
                    let mut merged: Map<String, Value> = meta.clone();
                    merged.append(r);
                    record = Value::Object(merged);
                }
                if cli.json {
                    println!("{record}");
                }
                records.push(record);
            }
            Err(e) => {
                eprintln!("error: {e}");
                failed = true;
            }
        }
    }
    if !cli.json {
        print!("{}", table(&records));
    }
    if cli.record && !records.is_empty() {
        let path = cli
            .history
            .clone()
            .unwrap_or_else(|| repo_dir().join("bench/history.jsonl"));
        let write = || -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)?;
            for r in &records {
                writeln!(f, "{r}")?;
            }
            Ok(())
        };
        match write() {
            Ok(()) => eprintln!("recorded {} results in {}", records.len(), path.display()),
            Err(e) => {
                eprintln!("error: cannot write {}: {e}", path.display());
                failed = true;
            }
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
