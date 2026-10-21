//! `keystone tables`: list, export and import the model's tables, and save
//! named table sets (keystone_io::tables::exchange does the work).

use clap::Subcommand;
use keystone_core::{ResultSource, TableFilter, TableSet, UnitSystem};
use keystone_io::tables::exchange::{self, BUILTIN_SETS, ChangeKind};
use keystone_io::tables::input::TableId;
use keystone_session::Session;
use std::path::{Path, PathBuf};

#[derive(Subcommand)]
pub enum TablesCommand {
    /// List the model's tables (with the keys the other commands take), their
    /// rows, and the table sets.
    List { model: PathBuf },
    /// Write tables to an Excel workbook (one sheet per table) or to CSV files,
    /// in the model's display units (named in every header). Input tables carry
    /// an ID column so the workbook can be edited and imported back. Result
    /// tables analyse the model first.
    Export {
        model: PathBuf,
        /// Output: a .xlsx file, or a folder for CSV files (default: <model>_tables.xlsx).
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Tables by key or title, separated by commas (see `keystone tables list`).
        #[arg(long, value_delimiter = ',')]
        tables: Vec<String>,
        /// A table set: one saved in the model, or input, results or all (default: input).
        #[arg(long)]
        set: Option<String>,
        /// Only rows about objects of this group.
        #[arg(long)]
        group: Option<String>,
        /// Result tables: only these load cases and combinations (comma separated).
        #[arg(long, value_delimiter = ',')]
        cases: Vec<String>,
        /// Only rows with a cell containing this text.
        #[arg(long)]
        filter: Option<String>,
        /// Display units for the export, e.g. "kN,m,C" (default: the model's units).
        #[arg(long)]
        units: Option<String>,
    },
    /// Read an edited workbook (.xlsx) or CSV file into the model: lists every
    /// change, then applies them all as one step and saves the model (unless
    /// --dry-run). Sheets go to the table their name names; rows with an ID
    /// update that object, rows without one are matched by name or added.
    Import {
        model: PathBuf,
        /// The .xlsx workbook or .csv file.
        file: PathBuf,
        /// The table for every sheet (for a CSV file named otherwise).
        #[arg(long)]
        table: Option<String>,
        /// Only list the changes; do not change the model file.
        #[arg(long)]
        dry_run: bool,
        /// Save the changed model here instead of over the model file.
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Save a named table set in the model (replacing one of the same name),
    /// or delete it with --delete.
    Set {
        model: PathBuf,
        name: String,
        /// Tables by key or title, separated by commas.
        #[arg(long, value_delimiter = ',')]
        tables: Vec<String>,
        #[arg(long)]
        group: Option<String>,
        #[arg(long, value_delimiter = ',')]
        cases: Vec<String>,
        #[arg(long)]
        filter: Option<String>,
        #[arg(long)]
        delete: bool,
    },
}

fn open(path: &Path) -> Result<Session, String> {
    Session::open(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn table_of(text: &str) -> Result<TableId, String> {
    TableId::from_key(text).ok_or_else(|| format!("no table is called '{text}' (see `keystone tables list`)"))
}

/// The filter from the command line's names.
fn filter_of(s: &Session, group: Option<&str>, cases: &[String], text: Option<&str>) -> Result<TableFilter, String> {
    let m = &s.model;
    let group = group.map(|g| m.groups.find(g.trim()).ok_or_else(|| format!("there is no group '{g}'"))).transpose()?;
    let sources = cases
        .iter()
        .map(|c| {
            let c = c.trim();
            m.cases.find(c).map(ResultSource::Case).or_else(|| m.combos.find(c).map(ResultSource::Combo)).ok_or_else(|| format!("there is no load case or combination '{c}'"))
        })
        .collect::<Result<_, _>>()?;
    Ok(TableFilter { group, sources, text: text.unwrap_or("").trim().to_string() })
}

pub fn run(cmd: TablesCommand) -> Result<(), String> {
    match cmd {
        TablesCommand::List { model } => list(&model),
        TablesCommand::Export { model, out, tables, set, group, cases, filter, units } => {
            export(&model, out, &tables, set.as_deref(), group.as_deref(), &cases, filter.as_deref(), units.as_deref())
        }
        TablesCommand::Import { model, file, table, dry_run, out } => import(&model, &file, table.as_deref(), dry_run, out),
        TablesCommand::Set { model, name, tables, group, cases, filter, delete } => save_set(&model, &name, &tables, group.as_deref(), &cases, filter.as_deref(), delete),
    }
}

fn list(path: &Path) -> Result<(), String> {
    let s = open(path)?;
    let m = &s.model;
    println!("{:<24} {:<28} {:>7}", "Key", "Table", "Rows");
    for t in TableId::INPUT.into_iter().filter(|t| t.is_shown(m)) {
        let rows = exchange::input_table(m, t, &TableFilter::default()).rows.len();
        let note = if t.has_ids() { "" } else { "  (no IDs: matched by name)" };
        println!("{:<24} {:<28} {:>7}{note}", t.key(), t.title(), rows);
    }
    println!("\nResult tables (after analysis):");
    for r in keystone_io::tables::input::ResultTable::ALL {
        println!("{:<24} {}", r.key(), TableId::Result(r).sheet_name());
    }
    println!("\nTable sets:");
    for (key, name) in BUILTIN_SETS {
        println!("  {key:<22} {name} (built in)");
    }
    for set in &m.table_sets {
        let (_, unknown) = exchange::set_tables(set);
        let extra = if unknown.is_empty() { String::new() } else { format!(" (unknown: {})", unknown.join(", ")) };
        println!("  {:<22} {}{extra}", set.name, set.tables.join(", "));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn export(
    path: &Path,
    out: Option<PathBuf>,
    tables: &[String],
    set: Option<&str>,
    group: Option<&str>,
    cases: &[String],
    text: Option<&str>,
    units: Option<&str>,
) -> Result<(), String> {
    let mut s = open(path)?;
    if let Some(u) = units {
        s.model.display_units = UnitSystem::parse(u).ok_or_else(|| format!("unrecognised units '{u}'"))?;
    }
    let mut filter = filter_of(&s, group, cases, text)?;
    // The tables: named ones, a saved set (with its filter), or a built-in set.
    let saved = set.and_then(|n| s.model.table_sets.iter().find(|t| t.name.eq_ignore_ascii_case(n.trim())).cloned());
    let (mut list, builtin) = if !tables.is_empty() {
        (tables.iter().map(|t| table_of(t)).collect::<Result<Vec<_>, _>>()?, None)
    } else if let Some(saved) = &saved {
        let (t, unknown) = exchange::set_tables(saved);
        for k in unknown {
            println!("table '{k}' of set {} is not known to this version: left out", saved.name);
        }
        if filter.is_empty() {
            filter = saved.filter.clone();
        }
        (t, None)
    } else {
        let key = set.unwrap_or("input").trim().to_ascii_lowercase();
        if !BUILTIN_SETS.iter().any(|(k, _)| *k == key) {
            return Err(format!("there is no table set '{}' (see `keystone tables list`)", set.unwrap_or("")));
        }
        (Vec::new(), Some(key))
    };
    let wants_results = builtin.as_deref().is_some_and(|k| k != "input") || list.iter().any(|t| t.is_result());
    let results = if wants_results { Some(s.analyze().map_err(|e| e.message(&s.model).text)?) } else { None };
    if let Some(key) = &builtin {
        list = exchange::builtin_set(key, &s.model, results.as_deref()).unwrap_or_default();
    }
    let (built, notes) = exchange::export_tables(&s.model, results.as_deref(), &list, &filter);
    for n in &notes {
        println!("{n}");
    }
    if built.is_empty() {
        return Err("no tables to write".into());
    }
    let out = out.unwrap_or_else(|| {
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
        path.with_file_name(format!("{stem}_tables.xlsx"))
    });
    let xlsx = out.extension().is_some_and(|e| e.eq_ignore_ascii_case("xlsx"));
    if xlsx {
        std::fs::write(&out, exchange::workbook(&s.model, &built)).map_err(|e| format!("{}: {e}", out.display()))?;
        let rows: usize = built.iter().map(|t| t.rows.len()).sum();
        println!("wrote {} tables ({rows} rows) to {}", built.len(), out.display());
    } else {
        let files = exchange::write_csv_files(&out, &built).map_err(|e| format!("{}: {e}", out.display()))?;
        println!("wrote {} CSV tables to {}", files.len(), out.display());
    }
    Ok(())
}

fn import(path: &Path, file: &Path, table: Option<&str>, dry_run: bool, out: Option<PathBuf>) -> Result<(), String> {
    let mut s = open(path)?;
    let only = table.map(table_of).transpose()?;
    let sheets = exchange::read_file(file)?;
    let plan = exchange::plan_import(&s.model, &sheets, only);
    for line in plan.summary_lines() {
        println!("{line}");
    }
    for t in &plan.tables {
        for c in &t.changes {
            let mark = match c.kind {
                ChangeKind::Added => "+",
                ChangeKind::Updated => "~",
                ChangeKind::Renamed(_) => "~",
            };
            println!("  {mark} {}: {}", t.table.title(), c.line());
        }
    }
    let problems = plan.problems();
    if !problems.is_empty() {
        println!("Not applied as written:");
        for p in &problems {
            println!("  {p}");
        }
    }
    if plan.is_empty() {
        println!("nothing to change");
        return Ok(());
    }
    if dry_run {
        println!("{} change(s) found; the model was not changed (--dry-run)", plan.change_count());
        return Ok(());
    }
    let description = plan.description();
    s.edit(&description, |m| exchange::apply_import(m, &plan));
    let target = out.unwrap_or_else(|| path.to_path_buf());
    s.save_as(&target).map_err(|e| format!("{}: {e}", target.display()))?;
    println!("applied {} change(s) and wrote {}", plan.change_count(), target.display());
    Ok(())
}

fn save_set(path: &Path, name: &str, tables: &[String], group: Option<&str>, cases: &[String], text: Option<&str>, delete: bool) -> Result<(), String> {
    let mut s = open(path)?;
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("the set needs a name".into());
    }
    if BUILTIN_SETS.iter().any(|(k, n)| k.eq_ignore_ascii_case(&name) || n.eq_ignore_ascii_case(&name)) {
        return Err(format!("'{name}' is a built-in set"));
    }
    let existing = s.model.table_sets.iter().position(|t| t.name.eq_ignore_ascii_case(&name));
    if delete {
        let k = existing.ok_or_else(|| format!("there is no table set '{name}'"))?;
        s.edit_keeping_results(&format!("Deleted table set {name}"), |m| {
            m.table_sets.remove(k);
        });
        s.save_as(path).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("deleted table set {name}");
        return Ok(());
    }
    if tables.is_empty() {
        return Err("name the tables with --tables".into());
    }
    let keys: Vec<String> = tables.iter().map(|t| table_of(t).map(|t| t.key().to_string())).collect::<Result<_, _>>()?;
    let filter = filter_of(&s, group, cases, text)?;
    let set = TableSet { name: name.clone(), tables: keys, filter };
    s.edit_keeping_results(&format!("Saved table set {name}"), |m| match existing {
        Some(k) => m.table_sets[k] = set,
        None => m.table_sets.push(set),
    });
    s.save_as(path).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("saved table set {name}");
    Ok(())
}
