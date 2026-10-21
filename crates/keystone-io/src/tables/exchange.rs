//! Table export and import: any input or result table, or a named table set
//! with its filter, to an Excel workbook or CSV files in the units of the
//! screen (named in every header); and an Excel workbook or CSV file back
//! into the model as a planned list of changes that is previewed first and
//! applied as one step.
//!
//! * Rows of named model objects carry their stable ID ([`ID_HEADER`]), so a
//!   row renamed in the spreadsheet updates its object instead of adding a
//!   new one (see [`super::input::paste`]).
//! * Cells left as exported change nothing; values are only set from cells
//!   that differ, so the six digits of the export never round the model.
//! * Sheets are matched to tables by name ([`TableId::from_key`]); tables are
//!   imported in dependency order (materials before sections before frames,
//!   joints before frames, patterns before loads) on a copy of the model, so
//!   a frame may use a joint added on another sheet of the same workbook.
//! * Rows missing from a sheet are kept: an import never deletes.

use super::input::paste::{self, ID_HEADER, Op, PasteReport};
use super::input::*;
use super::results::{self as rt, Style, Table, TableFmt};
use super::xlsx;
use keystone_core::*;
use keystone_solver::{AnalysisResults, post};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// A built table, ready to write.
#[derive(Debug, Clone, PartialEq)]
pub struct Exported {
    pub table: TableId,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// Columns of numbers (written as numbers to spreadsheets).
    pub numeric: Vec<bool>,
}

impl Exported {
    /// CSV text with a byte-order mark, so spreadsheets read the unit
    /// symbols (m², °C) right.
    pub fn to_csv(&self) -> String {
        let t = Table { name: "", headers: self.headers.clone(), rows: self.rows.clone() };
        format!("\u{feff}{}", t.to_csv())
    }

    /// Tab-separated text with the header line (for the clipboard).
    pub fn to_tsv(&self) -> String {
        super::input::parse::to_tsv(&self.headers, self.rows.iter().map(Vec::as_slice))
    }
}

/// The built-in table sets: (key, name). They hold the tables the model or
/// its results have.
pub const BUILTIN_SETS: [(&str, &str); 3] = [("input", "All input tables"), ("results", "All result tables"), ("all", "All tables")];

/// The result tables that have content for these results (the design table
/// needs a design run and is left to the caller).
pub fn available_results(m: &Model, r: &AnalysisResults) -> Vec<ResultTable> {
    let has_static = !rt::static_sources(m, r).is_empty();
    let any = |f: &dyn Fn(CaseId) -> bool| m.cases.ids().any(f);
    ResultTable::ALL
        .into_iter()
        .filter(|t| match t {
            ResultTable::JointDisplacements | ResultTable::JointReactions | ResultTable::BaseReactions => has_static,
            ResultTable::FrameForces => has_static && !m.frames.is_empty(),
            ResultTable::AreaForces => has_static && !m.areas.is_empty(),
            ResultTable::ModalPeriods | ResultTable::ModalParticipation => any(&|c| r.modal(c).is_some()),
            ResultTable::SpectrumModes => any(&|c| r.spectrum(c).is_some()),
            ResultTable::JointTimeHistories => any(&|c| r.time_history(c).is_some()),
            ResultTable::SectionCuts => has_static && !m.section_cuts.is_empty(),
            ResultTable::StoreyResults | ResultTable::StoreyProperties => has_static && !m.storeys.is_empty(),
            ResultTable::ResultLines => has_static && !m.result_lines.is_empty(),
            ResultTable::Design => false,
        })
        .collect()
}

/// The tables of a built-in set (`input`, `results`, `all`) for this model
/// and results.
pub fn builtin_set(key: &str, m: &Model, r: Option<&AnalysisResults>) -> Option<Vec<TableId>> {
    let input = || TableId::INPUT.into_iter().filter(|t| t.is_shown(m)).collect::<Vec<_>>();
    let results = || r.map(|r| available_results(m, r).into_iter().map(TableId::Result).collect::<Vec<_>>()).unwrap_or_default();
    match key {
        "input" => Some(input()),
        "results" => Some(results()),
        "all" => Some(input().into_iter().chain(results()).collect()),
        _ => None,
    }
}

/// The tables of a saved set, and the keys of the set this version does not know.
pub fn set_tables(set: &TableSet) -> (Vec<TableId>, Vec<String>) {
    let mut tables = Vec::new();
    let mut unknown = Vec::new();
    for k in &set.tables {
        match TableId::from_key(k) {
            Some(t) if !tables.contains(&t) => tables.push(t),
            Some(_) => {}
            None => unknown.push(k.clone()),
        }
    }
    (tables, unknown)
}

/// Rows kept by a filter's text (any cell containing it, ignoring case).
fn text_matches(filter: &TableFilter, cells: &[String]) -> bool {
    let needle = filter.text.trim().to_lowercase();
    needle.is_empty() || cells.iter().any(|c| c.to_lowercase().contains(&needle))
}

/// An input table with its ID column (when its rows have IDs), filtered.
pub fn input_table(m: &Model, t: TableId, filter: &TableFilter) -> Exported {
    let ctx = Ctx::new(m);
    let cols = columns(t);
    let ids = t.has_ids();
    let objects = filter.group.filter(|g| m.groups.contains(*g)).map(|g| m.group_objects(g));
    let rows = build_rows(&ctx, t);
    // Tables whose rows are not about objects are not filtered by group.
    let about_objects = rows.iter().any(|r| r.obj.is_some() || matches!(r.key, RowKey::MemberSet(_) | RowKey::LoadArea(_)));
    let in_group = |r: &Row| match (&objects, r.obj, r.key) {
        (None, ..) => true,
        (Some(_), None, _) if !about_objects => true,
        (Some(set), Some(ObjRef::Joint(j)), _) => set.joints.contains(&j),
        (Some(set), Some(ObjRef::Frame(f)), _) => set.frames.contains(&f),
        (Some(set), Some(ObjRef::Area(a)), _) => set.areas.contains(&a),
        (Some(set), Some(ObjRef::Opening(o)), _) => set.openings.contains(&o),
        (Some(set), None, RowKey::MemberSet(s)) => set.member_sets.contains(&s),
        (Some(set), None, RowKey::LoadArea(l)) => set.load_areas.contains(&l),
        (Some(_), None, _) => false,
    };
    let mut headers: Vec<String> = ids.then(|| ID_HEADER.to_string()).into_iter().collect();
    headers.extend(cols.iter().map(|c| c.header(&ctx.units)));
    let mut numeric: Vec<bool> = ids.then_some(true).into_iter().collect();
    numeric.extend(cols.iter().map(|c| matches!(c.kind, ColKind::Num | ColKind::LoadValue) || (c.kind == ColKind::Fixed && c.q.is_some())));
    let rows = rows
        .into_iter()
        .filter(|r| in_group(r) && text_matches(filter, &r.cells))
        .map(|r| {
            let mut cells: Vec<String> = ids.then(|| r.key.stable_id().map_or(String::new(), |id| id.to_string())).into_iter().collect();
            cells.extend(r.cells);
            cells
        })
        .collect();
    Exported { table: t, headers, rows, numeric }
}

/// Headers of result columns that name things rather than measure them.
const NAME_HEADERS: [&str; 9] = ["Joint", "Frame", "Area", "Case", "Output case", "Step", "Storey", "Cut", "Line"];

/// A result table in the units of the screen with six significant digits,
/// filtered; `None` when the results have none (and for the design table,
/// which needs a design run).
pub fn result_table(m: &Model, r: &AnalysisResults, t: ResultTable, filter: &TableFilter) -> Option<Exported> {
    if !available_results(m, r).contains(&t) {
        return None;
    }
    let fmt = TableFmt { units: m.display_units, style: Style::Exchange };
    let sources: Vec<(ResultSource, String)> =
        rt::static_sources(m, r).into_iter().filter(|(s, _)| filter.sources.is_empty() || filter.sources.contains(s)).collect();
    let storeys = || {
        let rigidity = keystone_solver::storey_centres_of_rigidity(m).ok();
        post::storey_results(m, r, rigidity.as_deref())
    };
    let table = match t {
        ResultTable::JointDisplacements => rt::joint_displacements(m, r, &sources, fmt),
        ResultTable::JointReactions => rt::joint_reactions(m, r, &sources, fmt),
        ResultTable::BaseReactions => rt::base_reactions(r, &sources, fmt),
        ResultTable::FrameForces => rt::frame_forces(m, r, &sources, fmt),
        ResultTable::AreaForces => rt::area_forces(m, r, &sources, fmt),
        ResultTable::ModalPeriods => rt::modal_periods_in(m, r, Style::Exchange),
        ResultTable::ModalParticipation => rt::modal_participation_in(m, r, Style::Exchange),
        ResultTable::SpectrumModes => rt::spectrum_modes_in(m, r, Style::Exchange),
        ResultTable::JointTimeHistories => rt::joint_time_histories(m, r, None, fmt),
        ResultTable::SectionCuts => rt::section_cut_forces(m, &post::section_cut_results(m, r), fmt),
        ResultTable::ResultLines => rt::result_line_values(m, &post::result_line_results(m, r), fmt),
        ResultTable::StoreyResults => rt::storey_forces(m, &storeys(), fmt),
        ResultTable::StoreyProperties => rt::storey_properties(m, &storeys(), fmt),
        ResultTable::Design => return None,
    };
    Some(filter_results(m, TableId::Result(t), table, filter))
}

/// A result table built elsewhere (the desktop's design table) with the
/// filter applied and its number columns found.
pub fn filter_results(m: &Model, t: TableId, table: Table, filter: &TableFilter) -> Exported {
    let Table { headers, rows, .. } = table;
    // The output case column keeps the chosen cases and combinations.
    let case_col = headers.iter().position(|h| h == "Output case");
    let names: HashSet<String> = filter
        .sources
        .iter()
        .map(|s| match *s {
            ResultSource::Case(c) => m.cases.name_of(c).to_string(),
            ResultSource::Combo(c) => m.combos.name_of(c).to_string(),
        })
        .collect();
    // The object column keeps the group's objects.
    let objects = filter.group.filter(|g| m.groups.contains(*g)).map(|g| m.group_objects(g));
    let obj_col = headers.iter().position(|h| matches!(h.as_str(), "Joint" | "Frame" | "Area"));
    let in_group = |cells: &[String]| -> bool {
        let (Some(set), Some(k)) = (&objects, obj_col) else { return true };
        let name = cells.get(k).map(String::as_str).unwrap_or("");
        match headers[k].as_str() {
            "Joint" => m.joints.find(name).is_some_and(|j| set.joints.contains(&j)),
            "Frame" => m.frames.find(name).is_some_and(|f| set.frames.contains(&f)),
            _ => m.areas.find(name).is_some_and(|a| set.areas.contains(&a)),
        }
    };
    let rows: Vec<Vec<String>> = rows
        .into_iter()
        .filter(|cells| {
            let case_ok = names.is_empty() || case_col.is_none_or(|k| cells.get(k).is_some_and(|c| names.contains(c)));
            case_ok && in_group(cells) && text_matches(filter, cells)
        })
        .collect();
    let numeric = (0..headers.len())
        .map(|k| {
            !NAME_HEADERS.contains(&headers[k].as_str())
                && rows.iter().filter_map(|r| r.get(k)).find(|c| !c.is_empty()).is_some_and(|c| c.parse::<f64>().is_ok())
        })
        .collect();
    Exported { table: t, headers, rows, numeric }
}

/// Builds the tables (input tables always; result tables when there are
/// results). Returns the tables and a note per table left out.
pub fn export_tables(m: &Model, r: Option<&AnalysisResults>, tables: &[TableId], filter: &TableFilter) -> (Vec<Exported>, Vec<String>) {
    let mut out = Vec::new();
    let mut notes = Vec::new();
    for &t in tables {
        match t {
            TableId::Result(rt) => match r {
                None => notes.push(format!("{}: the model has no results (run the analysis first)", t.title())),
                Some(r) => match result_table(m, r, rt, filter) {
                    Some(e) => out.push(e),
                    None if rt == ResultTable::Design => notes.push(format!("{}: run the design and export it from the desktop, or use `keystone design`", t.title())),
                    None => notes.push(format!("{}: the results have no such values", t.title())),
                },
            },
            t => out.push(input_table(m, t, filter)),
        }
    }
    (out, notes)
}

/// Units of the export, for the About sheet ("kN, m, °C").
fn units_line(u: &UnitSystem) -> String {
    format!("{}, {}, {}", u.label(Quantity::Force), u.label(Quantity::Length), u.temperature.label())
}

/// Name of the first sheet of an exported workbook: notes on how to edit
/// and import it (skipped on import).
pub const ABOUT_SHEET: &str = "About";

/// The tables as an .xlsx workbook: an About sheet, then one sheet per table.
pub fn workbook(m: &Model, tables: &[Exported]) -> Vec<u8> {
    let about_headers = vec!["Keystone table export".to_string(), String::new()];
    let line = |a: &str, b: &str| vec![a.to_string(), b.to_string()];
    let about_rows = vec![
        line("Model", &m.title),
        line("Units", &units_line(&m.display_units)),
        line("Written by", &format!("Keystone {}", env!("CARGO_PKG_VERSION"))),
        line("", ""),
        line("Units", "Every number is in the unit named in its column header."),
        line("Editing", "Change cells or add rows, then import the workbook into the model (Tables › Import from Excel, or keystone tables import). Every change is listed before it is applied, and it is applied as one step that can be undone."),
        line("ID column", "Keep it: it identifies each object, so a renamed row updates its object instead of adding a new one. Leave it empty on rows you add."),
        line("Read only", "Result tables and computed columns are not imported. Rows deleted here are not deleted in the model."),
    ];
    let mut sheets = vec![xlsx::Sheet { name: ABOUT_SHEET, headers: &about_headers, rows: &about_rows, numeric: &[] }];
    sheets.extend(tables.iter().map(|t| xlsx::Sheet { name: t.table.sheet_name(), headers: &t.headers, rows: &t.rows, numeric: &t.numeric }));
    xlsx::write(&sheets)
}

/// File name of a table's CSV file ("frame_forces.csv").
pub fn csv_file_name(t: TableId) -> String {
    format!("{}.csv", t.key().replace('-', "_"))
}

/// Writes each table as `<dir>/<key>.csv`; returns the files written.
pub fn write_csv_files(dir: &Path, tables: &[Exported]) -> std::io::Result<Vec<PathBuf>> {
    std::fs::create_dir_all(dir)?;
    let mut written = Vec::new();
    for t in tables {
        let file = dir.join(csv_file_name(t.table));
        std::fs::write(&file, t.to_csv())?;
        written.push(file);
    }
    Ok(written)
}

// ---- import -------------------------------------------------------------------

/// Reads a workbook (.xlsx: every sheet) or a CSV file (one sheet named
/// after the file, so "frames.csv" goes to the frames table).
pub fn read_file(path: &Path) -> Result<Vec<xlsx::SheetRows>, String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    match ext.as_str() {
        "xlsx" | "xlsm" => xlsx::read(&bytes),
        "csv" | "txt" | "tsv" => {
            let text = String::from_utf8(bytes).map_err(|_| format!("{} is not UTF-8 text (save it as CSV UTF-8)", path.display()))?;
            let rows = if ext == "tsv" { parse::parse_tsv(&text) } else { parse::parse_csv(&text, parse::csv_separator(&text)) };
            let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
            Ok(vec![(name, rows)])
        }
        "xls" => Err("old .xls workbooks cannot be read: save the workbook as .xlsx".into()),
        _ => Err(format!("{}: use an .xlsx workbook or a .csv file", path.display())),
    }
}

/// Order in which tables are imported: what others refer to comes first.
pub const IMPORT_ORDER: [TableId; 21] = [
    TableId::Materials,
    TableId::FrameSections,
    TableId::ShellSections,
    TableId::Storeys,
    TableId::Joints,
    TableId::Frames,
    TableId::Areas,
    TableId::Openings,
    TableId::MemberSets,
    TableId::Groups,
    TableId::SectionCuts,
    TableId::Patterns,
    TableId::JointLoads,
    TableId::FrameLoads,
    TableId::AreaLoads,
    TableId::FreeLoads,
    TableId::LoadAreas,
    TableId::Cases,
    TableId::Combos,
    TableId::AreaEdges,
    TableId::GeneratedLoads,
];

/// How a row changes the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Updated,
    /// Updated, and renamed from this name.
    Renamed(String),
}

/// One changed cell: (column header, before, after).
pub type CellChange = (String, String, String);

/// One row's change, for the preview.
#[derive(Debug, Clone, PartialEq)]
pub struct RowChange {
    /// The object as named after the import ("J12"; loads: "DEAD/B3").
    pub object: String,
    pub kind: ChangeKind,
    /// Changed cells (added rows: their non-empty cells).
    pub cells: Vec<CellChange>,
}

impl RowChange {
    /// One line: "J12: X 3 → 3.5, Z 0 → 0.2" / "B9 added: …" / "J1 renamed to J1A: …".
    pub fn line(&self) -> String {
        let cells: Vec<String> = self
            .cells
            .iter()
            .map(|(h, a, b)| match self.kind {
                ChangeKind::Added => format!("{h} {b}"),
                _ => format!("{h} {} → {}", if a.is_empty() { "–" } else { a }, if b.is_empty() { "–" } else { b }),
            })
            .collect();
        let head = match &self.kind {
            ChangeKind::Added => format!("{} added", self.object),
            ChangeKind::Updated => self.object.clone(),
            ChangeKind::Renamed(old) => format!("{old} renamed to {}", self.object),
        };
        if cells.is_empty() { head } else { format!("{head}: {}", cells.join(", ")) }
    }
}

/// The planned import of one sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct TableImport {
    pub table: TableId,
    pub sheet: String,
    pub ops: Vec<Op>,
    pub report: PasteReport,
    pub changes: Vec<RowChange>,
}

/// The planned import of a workbook: what each sheet changes, and the sheets
/// left out with the reason.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImportPlan {
    pub tables: Vec<TableImport>,
    pub ignored: Vec<(String, String)>,
}

impl ImportPlan {
    /// Number of rows added or changed.
    pub fn change_count(&self) -> usize {
        self.tables.iter().map(|t| t.ops.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.change_count() == 0
    }

    /// Edits only tables whose rows the analysis does not use (storeys,
    /// section cuts, groups): the results stay valid.
    pub fn keeps_results(&self) -> bool {
        self.tables.iter().filter(|t| !t.ops.is_empty()).all(|t| t.table.keeps_results())
    }

    /// The tables changed ("Joints, Frames").
    pub fn changed_tables(&self) -> Vec<TableId> {
        self.tables.iter().filter(|t| !t.ops.is_empty()).map(|t| t.table).collect()
    }

    /// One line per table plus the sheets left out.
    pub fn summary_lines(&self) -> Vec<String> {
        let mut lines: Vec<String> = self
            .tables
            .iter()
            .map(|t| {
                let r = &t.report;
                let mut s = format!("{}: {} updated, {} added", t.table.title(), r.updated, r.added);
                if r.renamed > 0 {
                    s.push_str(&format!(" ({} renamed)", r.renamed));
                }
                s.push_str(&format!(", {} unchanged", r.unchanged));
                if !r.skipped.is_empty() {
                    s.push_str(&format!(", {} skipped", r.skipped.len()));
                }
                s
            })
            .collect();
        lines.extend(self.ignored.iter().map(|(sheet, why)| format!("Sheet '{sheet}' not imported: {why}")));
        lines
    }

    /// Every skipped row and note, prefixed by its table.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        for t in &self.tables {
            out.extend(t.report.skipped.iter().map(|s| format!("{}, {s}", t.table.title())));
            out.extend(t.report.notes.iter().map(|s| format!("{}, {s}", t.table.title())));
            if !t.report.ignored_columns.is_empty() {
                out.push(format!("{}: columns not used: {}", t.table.title(), t.report.ignored_columns.join(", ")));
            }
        }
        out
    }

    /// The description of the undo step ("Imported tables: Joints, Frames").
    pub fn description(&self) -> String {
        let names: Vec<&str> = self.changed_tables().iter().map(|t| t.title()).collect();
        format!("Imported tables: {}", names.join(", "))
    }
}

/// Why a table is not imported, if it is not.
fn not_importable(t: TableId) -> Option<&'static str> {
    if t.is_result() {
        Some("result tables are read only")
    } else if columns(t).iter().all(|c| !c.editable()) {
        Some("the table is read only (it is changed in its own window)")
    } else {
        None
    }
}

/// The cells of a row by key, in a model.
fn row_cells(m: &Model, key: RowKey) -> Option<Vec<String>> {
    get(m, key).map(|o| cells(&Ctx::new(m), &o))
}

/// Plans importing the sheets into the model: each sheet to the table its
/// name names (or every sheet to `only`, as for a CSV file with another
/// name), in [`IMPORT_ORDER`], on a copy of the model. Nothing is changed;
/// [`apply_import`] applies the plan.
pub fn plan_import(model: &Model, sheets: &[xlsx::SheetRows], only: Option<TableId>) -> ImportPlan {
    let mut plan = ImportPlan::default();
    let mut matched: Vec<(TableId, &xlsx::SheetRows)> = Vec::new();
    for s in sheets {
        if only.is_none() && s.0.trim().eq_ignore_ascii_case(ABOUT_SHEET) {
            continue;
        }
        let Some(t) = only.or_else(|| TableId::from_key(&s.0)) else {
            plan.ignored.push((s.0.clone(), "no table has this name".into()));
            continue;
        };
        if let Some(why) = not_importable(t) {
            plan.ignored.push((s.0.clone(), why.into()));
            continue;
        }
        if matched.iter().any(|(u, _)| *u == t) {
            plan.ignored.push((s.0.clone(), format!("another sheet already goes to {}", t.title())));
            continue;
        }
        matched.push((t, s));
    }
    let mut scratch = model.clone();
    for t in IMPORT_ORDER {
        let Some((_, sheet)) = matched.iter().find(|(u, _)| *u == t) else { continue };
        let planned = paste::plan_rows_since(&Ctx::new(&scratch), t, &sheet.1, model);
        let planned = match planned {
            Ok(p) => p,
            Err(e) => {
                plan.ignored.push((sheet.0.clone(), e.replace("the clipboard holds", "the sheet holds")));
                continue;
            }
        };
        let before = scratch.clone();
        let mut keys = Vec::new();
        let ops = planned.ops.clone();
        edit_model(&mut scratch, t, |m| keys = paste::apply(m, ops));
        let headers: Vec<String> = columns(t).iter().map(|c| c.header(&scratch.display_units)).collect();
        let changes = keys
            .iter()
            .map(|&(key, added)| {
                let after = row_cells(&scratch, key).unwrap_or_default();
                let name = get(&scratch, key).map(|o| obj_name(&scratch, &o)).unwrap_or_default();
                if added {
                    let cells = headers.iter().zip(&after).skip(1).filter(|(_, v)| !v.is_empty()).map(|(h, v)| (h.clone(), String::new(), v.clone())).collect();
                    return RowChange { object: name, kind: ChangeKind::Added, cells };
                }
                let old = row_cells(&before, key).unwrap_or_default();
                let old_name = get(&before, key).map(|o| obj_name(&before, &o)).unwrap_or_default();
                let cells = headers
                    .iter()
                    .zip(old.iter().zip(&after))
                    .enumerate()
                    .filter(|(k, (_, (a, b)))| a != b && !(*k == 0 && columns(t)[0].kind == ColKind::Name))
                    .map(|(_, (h, (a, b)))| (h.clone(), a.clone(), b.clone()))
                    .collect();
                let kind = if old_name != name && t.has_ids() { ChangeKind::Renamed(old_name) } else { ChangeKind::Updated };
                RowChange { object: name, kind, cells }
            })
            .collect();
        plan.tables.push(TableImport { table: t, sheet: sheet.0.clone(), ops: planned.ops, report: planned.report, changes });
    }
    plan
}

/// Applies a plan made by [`plan_import`] for this same model (the caller
/// wraps it in one undoable edit).
pub fn apply_import(m: &mut Model, plan: &ImportPlan) {
    for t in &plan.tables {
        if t.ops.is_empty() {
            continue;
        }
        let ops = t.ops.clone();
        edit_model(m, t.table, |m| {
            paste::apply(m, ops);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Model {
        let mut m = templates::slab_building(1, 6.0, 1, 5.0, 1, 3.5, 2);
        let g = m.groups.insert(keystone_core::groups::Group::new("G1", [200, 0, 0]));
        let f = m.frames.first_id().unwrap();
        m.groups.get_mut(g).unwrap().objects.frames.insert(f);
        m
    }

    #[test]
    fn input_tables_carry_ids_units_and_filters() {
        let m = model();
        let e = input_table(&m, TableId::Joints, &TableFilter::default());
        assert_eq!(e.headers[0], ID_HEADER);
        assert_eq!(e.headers[2], "X (m)");
        assert_eq!(e.rows.len(), m.joints.len());
        let first = m.joints.first_id().unwrap();
        assert_eq!(e.rows[0][0], first.0.to_string());
        assert!(e.numeric[0] && !e.numeric[1] && e.numeric[2]);
        // The group keeps its frame only; loads are filtered by their object.
        let g = m.groups.find("G1");
        let f = TableFilter { group: g, ..Default::default() };
        assert_eq!(input_table(&m, TableId::Frames, &f).rows.len(), 1);
        assert_eq!(input_table(&m, TableId::Joints, &f).rows.len(), 0);
        // Tables not about objects are not filtered by group.
        assert_eq!(input_table(&m, TableId::Materials, &f).rows.len(), m.materials.len());
        let text = TableFilter { text: m.joints[first].name.to_uppercase(), ..Default::default() };
        assert!(!input_table(&m, TableId::Joints, &text).rows.is_empty());
        // Load tables have no IDs.
        assert_ne!(input_table(&m, TableId::FrameLoads, &TableFilter::default()).headers[0], ID_HEADER);
    }

    #[test]
    fn result_tables_filter_cases_and_objects() {
        let m = model();
        let r = keystone_solver::analyze(&m).unwrap();
        let all = result_table(&m, &r, ResultTable::FrameForces, &TableFilter::default()).unwrap();
        let src = rt::static_sources(&m, &r)[0].clone();
        let one = TableFilter { sources: vec![src.0], ..Default::default() };
        let some = result_table(&m, &r, ResultTable::FrameForces, &one).unwrap();
        assert!(!some.rows.is_empty() && some.rows.len() < all.rows.len());
        assert!(some.rows.iter().all(|row| row[2] == src.1));
        let g = TableFilter { group: m.groups.find("G1"), ..Default::default() };
        let frame = m.frames.values().next().unwrap().name.clone();
        let grouped = result_table(&m, &r, ResultTable::FrameForces, &g).unwrap();
        assert!(!grouped.rows.is_empty() && grouped.rows.iter().all(|row| row[0] == frame));
        // Names are text, values numbers; displacements in the screen's unit.
        assert!(!all.numeric[0] && all.numeric[1] && !all.numeric[2] && all.numeric[4]);
        let d = result_table(&m, &r, ResultTable::JointDisplacements, &TableFilter::default()).unwrap();
        assert_eq!(d.headers[3], format!("U1 ({})", m.display_units.label(Quantity::Displacement)));
        assert!(result_table(&m, &r, ResultTable::Design, &TableFilter::default()).is_none());
    }

    /// The built-in sets and a saved set resolve to tables; unknown keys are reported.
    #[test]
    fn sets_resolve_to_tables() {
        let m = model();
        let r = keystone_solver::analyze(&m).unwrap();
        let input = builtin_set("input", &m, None).unwrap();
        assert!(input.contains(&TableId::Joints) && !input.contains(&TableId::Openings));
        assert!(builtin_set("results", &m, None).unwrap().is_empty());
        let all = builtin_set("all", &m, Some(&r)).unwrap();
        assert!(all.contains(&TableId::Result(ResultTable::FrameForces)));
        let set = TableSet { name: "S".into(), tables: vec!["frames".into(), "Frame forces".into(), "nope".into(), "frames".into()], filter: TableFilter::default() };
        let (t, unknown) = set_tables(&set);
        assert_eq!(t, vec![TableId::Frames, TableId::Result(ResultTable::FrameForces)]);
        assert_eq!(unknown, vec!["nope".to_string()]);
        let (tables, notes) = export_tables(&m, None, &t, &TableFilter::default());
        assert_eq!(tables.len(), 1);
        assert!(notes[0].contains("no results"));
    }

    fn sheets_of(m: &Model, tables: &[TableId]) -> Vec<xlsx::SheetRows> {
        let (e, _) = export_tables(m, None, tables, &TableFilter::default());
        xlsx::read(&workbook(m, &e)).unwrap()
    }

    /// Exported and read back unchanged, a workbook changes nothing.
    #[test]
    fn untouched_workbook_changes_nothing() {
        let mut m = model();
        // Values with more digits than the tables show stay as they are.
        let j = m.joints.first_id().unwrap();
        m.joints.get_mut(j).unwrap().position[0] = 1.0 / 3.0;
        let tables = builtin_set("input", &m, None).unwrap();
        let sheets = sheets_of(&m, &tables);
        assert_eq!(sheets[0].0, ABOUT_SHEET);
        let plan = plan_import(&m, &sheets, None);
        assert!(plan.is_empty(), "{:#?}", plan.summary_lines());
        assert!(plan.problems().is_empty(), "{:#?}", plan.problems());
        // Read-only tables are named as such.
        assert!(plan.ignored.iter().all(|(_, why)| why.contains("read only")), "{:?}", plan.ignored);
        let before = m.clone();
        apply_import(&mut m, &plan);
        assert_eq!(m, before);
    }

    /// Edits on several sheets: a renamed joint (by ID), a moved joint, a new
    /// joint and a new frame using it, a new material and a section using it.
    #[test]
    fn workbook_edits_import_as_one_planned_change() {
        let m = model();
        let mut sheets = sheets_of(&m, &[TableId::Joints, TableId::Frames, TableId::Materials, TableId::FrameSections]);
        let col = |s: &xlsx::SheetRows, h: &str| s.1[0].iter().position(|x| x.starts_with(h)).unwrap();
        // Joints: rename row 1, move row 2, add J-NEW.
        let joints = sheets.iter_mut().find(|s| s.0 == "Joints").unwrap();
        let (name, x) = (col(joints, "Name"), col(joints, "X"));
        let old_name = joints.1[1][name].clone();
        joints.1[1][name] = "J-RENAMED".into();
        joints.1[2][x] = "1.25".into();
        let mut new_joint = vec![String::new(); joints.1[0].len()];
        new_joint[name] = "J-NEW".into();
        new_joint[x] = "20".into();
        joints.1.push(new_joint);
        let first_joint = joints.1[3][name].clone();
        // Materials: a new steel; sections: a new one with it; frames: a new frame J-NEW to a joint.
        let mats = sheets.iter_mut().find(|s| s.0 == "Materials").unwrap();
        let mut steel = mats.1[1].clone();
        steel[0] = String::new();
        steel[1] = "MY-STEEL".into();
        mats.1.push(steel);
        let secs = sheets.iter_mut().find(|s| s.0 == "Frame sections").unwrap();
        let mat_col = col(secs, "Material");
        let mut sec = secs.1[1].clone();
        sec[0] = String::new();
        sec[1] = "MY-SECTION".into();
        sec[mat_col] = "MY-STEEL".into();
        secs.1.push(sec);
        let frames = sheets.iter_mut().find(|s| s.0 == "Frames").unwrap();
        let (fi, fj, fs) = (col(frames, "Joint I"), col(frames, "Joint J"), col(frames, "Section"));
        let mut fr = frames.1[1].clone();
        fr[0] = String::new();
        fr[1] = "B-NEW".into();
        fr[fi] = "J-NEW".into();
        fr[fj] = first_joint.clone();
        fr[fs] = "MY-SECTION".into();
        frames.1.push(fr);

        let plan = plan_import(&m, &sheets, None);
        assert!(plan.problems().is_empty(), "{:#?}", plan.problems());
        // Materials come before sections, joints before frames.
        let order: Vec<TableId> = plan.tables.iter().map(|t| t.table).collect();
        assert_eq!(order, vec![TableId::Materials, TableId::FrameSections, TableId::Joints, TableId::Frames]);
        assert_eq!(plan.change_count(), 1 + 1 + 3 + 1);
        let joints = &plan.tables[2];
        assert_eq!((joints.report.updated, joints.report.added, joints.report.renamed), (2, 1, 1));
        let lines: Vec<String> = joints.changes.iter().map(RowChange::line).collect();
        assert!(lines.iter().any(|l| l.starts_with(&format!("{old_name} renamed to J-RENAMED"))), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("X (m)") && l.contains("→ 1.25")), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("J-NEW added")), "{lines:?}");
        assert!(!plan.keeps_results());
        assert_eq!(plan.description(), "Imported tables: Materials, Frame sections, Joints, Frames");

        let mut after = m.clone();
        apply_import(&mut after, &plan);
        assert!(after.joints.find(&old_name).is_none());
        assert!(after.joints.find("J-RENAMED").is_some());
        let b = &after.frames[after.frames.find("B-NEW").unwrap()];
        assert_eq!(after.joints[b.joint_i].name, "J-NEW");
        assert_eq!(after.sections[b.section].name, "MY-SECTION");
        assert_eq!(after.materials.name_of(after.sections[b.section].material), "MY-STEEL");
        assert_eq!(after.frames.len(), m.frames.len() + 1);
    }

    #[test]
    fn csv_files_import_to_their_table() {
        let m = model();
        let dir = std::env::temp_dir().join(format!("keystone-exchange-{}", std::process::id()));
        let (e, _) = export_tables(&m, None, &[TableId::Joints], &TableFilter::default());
        let files = write_csv_files(&dir, &e).unwrap();
        assert!(files[0].ends_with("joints.csv"));
        let text = std::fs::read_to_string(&files[0]).unwrap();
        assert!(text.starts_with('\u{feff}'));
        let edited = text.replacen(",3.5,", ",3.75,", 1);
        assert_ne!(edited, text, "{text}");
        std::fs::write(&files[0], edited).unwrap();
        let sheets = read_file(&files[0]).unwrap();
        let plan = plan_import(&m, &sheets, None);
        assert_eq!(plan.change_count(), 1, "{:#?}", plan);
        // Any other file name needs the table named.
        let other = dir.join("my data.csv");
        std::fs::copy(&files[0], &other).unwrap();
        let sheets = read_file(&other).unwrap();
        assert_eq!(plan_import(&m, &sheets, None).ignored.len(), 1);
        assert_eq!(plan_import(&m, &sheets, Some(TableId::Joints)).change_count(), 1);
        assert!(read_file(&dir.join("x.xls")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    /// Every number column of every table names its unit in the header,
    /// except identifiers, counts and ratios (named as such) and load values,
    /// whose unit is in the row's Unit column.
    #[test]
    fn every_number_column_names_its_unit() {
        const UNITLESS: [&str; 26] = [
            "ID", "Mode", "Rigid factor", "Poisson", "Membrane factor", "Bending factor", "Self-weight factor", "Rel. start", "Rel. end",
            "Value start", "Value end", "Value", "Value 1", "Value 2", "Normal X", "Normal Y", "Normal Z", "Drift ratio X", "Drift ratio Y",
            "Drift ratio X at CM", "Drift ratio Y at CM", "Max/avg X", "Max/avg Y", "Column lines", "Difference (%)", "Ratio",
        ];
        const MASS_RATIOS: [&str; 12] = ["UX", "UY", "UZ", "SumUX", "SumUY", "SumUZ", "RX", "RY", "RZ", "SumRX", "SumRY", "SumRZ"];
        let m = keystone_core::templates::mixed_building(&keystone_core::templates::MixedBuilding::default());
        let r = keystone_solver::analyze(&m).unwrap();
        let tables = builtin_set("all", &m, Some(&r)).unwrap();
        assert!(tables.contains(&TableId::Result(ResultTable::StoreyResults)));
        let (e, notes) = export_tables(&m, Some(&r), &tables, &TableFilter::default());
        assert!(notes.is_empty(), "{notes:?}");
        for t in &e {
            for (h, numeric) in t.headers.iter().zip(&t.numeric) {
                let ratio = t.table == TableId::Result(ResultTable::ModalParticipation) && MASS_RATIOS.contains(&h.as_str());
                assert!(!numeric || h.contains(" (") || UNITLESS.contains(&h.as_str()) || ratio, "{:?}: '{h}' has no unit", t.table);
            }
        }
    }
}
