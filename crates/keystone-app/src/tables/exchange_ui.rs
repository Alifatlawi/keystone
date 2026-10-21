//! Table sets and the spreadsheet exchange of the table editor (RFEM keeps
//! table sets in its table manager and exports tables to Excel; SAP2000 has
//! a choose-tables form and an Excel round trip of its model tables):
//!
//! * export the table shown, or a table set (built in or saved in the model,
//!   with its group, load case and text filter) to an Excel workbook or CSV
//!   files, numbers in the screen's units named in every header and named
//!   objects with their stable ID;
//! * import an edited workbook or CSV file: every change is listed first
//!   (added, changed with before → after, renamed, rows not applied and
//!   why), then applied as one undoable step.

use super::*;
use keystone_core::{TableFilter, TableSet};
use keystone_io::tables::exchange::{self, BUILTIN_SETS, ChangeKind, Exported, ImportPlan};
use keystone_io::tables::results::Table;
use keystone_io::tables::xlsx::SheetRows;
use std::path::{Path, PathBuf};

/// The set shown in the table sets window.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Chosen {
    #[default]
    New,
    Builtin(&'static str),
    Saved(String),
}

/// A planned import waiting for the user's OK.
pub struct ImportPreview {
    pub path: PathBuf,
    sheets: Vec<SheetRows>,
    only: Option<TableId>,
    pub plan: ImportPlan,
    /// (generation, model revision) the plan was made for.
    revs: (u64, u64),
    /// Shown above the list (the model changed and the list was made again).
    note: Option<String>,
}

#[derive(Default)]
pub struct TableExchange {
    /// The table sets window is open.
    pub sets_open: bool,
    chosen: Chosen,
    /// The set being edited: name, tables in order, filter.
    pub name: String,
    pub tables: Vec<TableId>,
    pub filter: TableFilter,
    pub import: Option<ImportPreview>,
    /// The last outcome in the table sets window (text, is an error).
    message: Option<(String, bool)>,
}

/// The table rows the user sees as an [`Exported`] table (input tables with
/// their ID column).
fn shown_table(editor: &TableEditor) -> Option<Exported> {
    let c = editor.cache.as_ref()?;
    let t = editor.table;
    let ids = t.has_ids();
    let mut headers: Vec<String> = ids.then(|| paste::ID_HEADER.to_string()).into_iter().collect();
    headers.extend(c.headers.iter().cloned());
    let mut numeric: Vec<bool> = ids.then_some(true).into_iter().collect();
    numeric.extend(c.numeric.iter().copied());
    let rows = editor
        .view
        .iter()
        .map(|&i| {
            let r = &c.rows[i];
            let mut cells: Vec<String> = ids.then(|| r.key.stable_id().map_or(String::new(), |id| id.to_string())).into_iter().collect();
            cells.extend(r.cells.iter().cloned());
            cells
        })
        .collect();
    Some(Exported { table: t, headers, rows, numeric })
}

/// Writes tables to `path`: an .xlsx workbook, or CSV files in the folder
/// `path`. Returns the status line.
fn write_tables(state: &State, tables: &[Exported], path: &Path) -> Result<String, String> {
    if tables.is_empty() {
        return Err("no tables to export".into());
    }
    let xlsx = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("xlsx"));
    if xlsx {
        std::fs::write(path, exchange::workbook(&state.model, tables)).map_err(|e| format!("{}: {e}", path.display()))?;
        let rows: usize = tables.iter().map(|t| t.rows.len()).sum();
        Ok(format!("Exported {} table(s), {rows} rows, to {}", tables.len(), path.display()))
    } else {
        let files = exchange::write_csv_files(path, tables).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(format!("Exported {} CSV table(s) to {}", files.len(), path.display()))
    }
}

/// Exports the table shown in the editor (as shown: filtered and sorted).
pub fn export_shown(editor: &TableEditor, state: &State, path: &Path) -> Result<String, String> {
    let t = shown_table(editor).ok_or("the table has no rows")?;
    write_tables(state, &[t], path)
}

/// Builds the tables of a set for the desktop: input and result tables from
/// keystone-io, the design table from the design runs. Returns the tables and
/// a note per table left out.
pub fn build_tables(state: &State, tables: &[TableId], filter: &TableFilter) -> (Vec<Exported>, Vec<String>) {
    let results = state.results.as_deref();
    let (mut out, mut notes) = exchange::export_tables(&state.model, results, tables, filter);
    if tables.contains(&TableId::Result(ResultTable::Design)) && results.is_some() && crate::design::table::available(state) {
        notes.retain(|n| !n.starts_with(ResultTable::Design.title()));
        let (headers, rows) = crate::design::table::build(state, &state.model.display_units);
        let table = Table { name: "Design", headers, rows: rows.into_iter().map(|r| r.1).collect() };
        let e = exchange::filter_results(&state.model, TableId::Result(ResultTable::Design), table, filter);
        // In the set's order.
        let at = tables.iter().take_while(|t| **t != TableId::Result(ResultTable::Design)).filter(|t| out.iter().any(|o| o.table == **t)).count();
        out.insert(at.min(out.len()), e);
    }
    (out, notes)
}

impl TableExchange {
    /// Opens the table sets window (File › Export tables).
    pub fn open_sets(&mut self, state: &State) {
        self.sets_open = true;
        if self.chosen == Chosen::New && self.tables.is_empty() {
            self.choose(state, Chosen::Builtin("input"));
        }
    }

    fn choose(&mut self, state: &State, c: Chosen) {
        match &c {
            Chosen::Builtin(key) => {
                self.name.clear();
                self.tables = exchange::builtin_set(key, &state.model, state.results.as_deref()).unwrap_or_default();
                if *key != "input" && crate::design::table::available(state) {
                    self.tables.push(TableId::Result(ResultTable::Design));
                }
                self.filter = TableFilter::default();
            }
            Chosen::Saved(name) => {
                if let Some(s) = state.model.table_sets.iter().find(|s| &s.name == name) {
                    self.name = s.name.clone();
                    self.tables = exchange::set_tables(s).0;
                    self.filter = s.filter.clone();
                }
            }
            Chosen::New => {
                self.name.clear();
                self.tables.clear();
                self.filter = TableFilter::default();
            }
        }
        self.chosen = c;
        self.message = None;
    }

    /// Exports the set being edited to `path` (.xlsx, or a folder for CSV).
    pub fn export_set(&mut self, state: &mut State, path: &Path) -> Result<String, String> {
        let (tables, notes) = build_tables(state, &self.tables, &self.filter);
        let mut status = write_tables(state, &tables, path)?;
        if !notes.is_empty() {
            status.push_str(&format!(" ({} left out: {})", notes.len(), notes.join("; ")));
        }
        state.status = status.clone();
        Ok(status)
    }

    /// Saves the set being edited in the model (replacing one of the same name).
    pub fn save_set(&mut self, state: &mut State) -> Result<(), String> {
        let name = self.name.trim().to_string();
        if name.is_empty() {
            return Err("give the set a name".into());
        }
        if BUILTIN_SETS.iter().any(|(k, n)| k.eq_ignore_ascii_case(&name) || n.eq_ignore_ascii_case(&name)) {
            return Err(format!("'{name}' is the name of a built-in set"));
        }
        if self.tables.is_empty() {
            return Err("choose the tables of the set".into());
        }
        let set = TableSet { name: name.clone(), tables: self.tables.iter().map(|t| t.key().to_string()).collect(), filter: self.filter.clone() };
        // Replace the set chosen (it may have been renamed), else one of the same name.
        let old = match &self.chosen {
            Chosen::Saved(n) => Some(n.clone()),
            _ => None,
        };
        let changed = state.session.edit_keeping_results(&format!("Saved table set {name}"), |m| {
            let at = old.as_ref().and_then(|o| m.table_sets.iter().position(|s| &s.name == o)).or_else(|| m.table_sets.iter().position(|s| s.name.eq_ignore_ascii_case(&name)));
            match at {
                Some(k) => m.table_sets[k] = set,
                None => m.table_sets.push(set),
            }
        });
        if let Some(c) = changed {
            state.after_change(c);
        }
        self.chosen = Chosen::Saved(name.clone());
        self.message = Some((format!("Saved table set {name}"), false));
        Ok(())
    }

    fn delete_set(&mut self, state: &mut State) {
        let Chosen::Saved(name) = self.chosen.clone() else { return };
        if let Some(c) = state.session.edit_keeping_results(&format!("Deleted table set {name}"), |m| m.table_sets.retain(|s| s.name != name)) {
            state.after_change(c);
        }
        self.choose(state, Chosen::Builtin("input"));
        self.message = Some((format!("Deleted table set {name}"), false));
    }

    // ---- import ---------------------------------------------------------------

    /// Reads a workbook or CSV file and plans its import (shown for review).
    /// A single sheet whose name names no table (a CSV file called
    /// otherwise) goes to `fallback`, the input table shown.
    pub fn open_import(&mut self, state: &State, path: &Path, fallback: Option<TableId>) -> Result<(), String> {
        let sheets = exchange::read_file(path)?;
        let only = match (&sheets[..], fallback) {
            ([one], Some(t)) if TableId::from_key(&one.0).is_none() && !t.is_result() => Some(t),
            _ => None,
        };
        let plan = exchange::plan_import(&state.model, &sheets, only);
        self.import = Some(ImportPreview { path: path.to_path_buf(), sheets, only, plan, revs: (state.generation, state.model_rev), note: None });
        Ok(())
    }

    /// Asks for a file and plans its import (File › Import tables; from the
    /// table editor, a CSV file of another name goes to the table shown).
    pub fn pick_and_import(&mut self, state: &mut State, fallback: Option<TableId>) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Import tables")
            .add_filter("Excel workbook", &["xlsx"])
            .add_filter("CSV table", &["csv"])
            .pick_file()
        else {
            return;
        };
        if let Err(e) = self.open_import(state, &path, fallback) {
            state.status = format!("Nothing imported: {e}");
        }
    }

    /// Applies the planned import as one undoable step. When the model changed
    /// since the plan was made, plans again and asks again instead.
    pub fn apply_import(&mut self, state: &mut State) -> Result<String, String> {
        let Some(p) = self.import.as_mut() else { return Err("nothing to import".into()) };
        if p.revs != (state.generation, state.model_rev) {
            p.plan = exchange::plan_import(&state.model, &p.sheets, p.only);
            p.revs = (state.generation, state.model_rev);
            p.note = Some("The model changed since the list was made: it was made again. Check it and apply again.".into());
            return Err("the model changed; check the updated list".into());
        }
        if p.plan.is_empty() {
            return Err("the file changes nothing".into());
        }
        let plan = &p.plan;
        let description = plan.description();
        let apply = |m: &mut keystone_core::Model| exchange::apply_import(m, plan);
        let changed = if plan.keeps_results() { state.session.edit_keeping_results(&description, apply) } else { state.session.edit(&description, apply) };
        if let Some(c) = changed {
            state.after_change(c);
        }
        let status = format!("{} ({} change(s); Undo reverts them all)", description, plan.change_count());
        state.status = status.clone();
        self.import = None;
        Ok(status)
    }

    // ---- windows --------------------------------------------------------------

    /// Draws the table sets and import windows (when open).
    pub fn show(&mut self, ctx: &egui::Context, state: &mut State) {
        if self.sets_open {
            self.sets_window(ctx, state);
        }
        if self.import.is_some() {
            self.import_window(ctx, state);
        }
    }

    fn sets_window(&mut self, ctx: &egui::Context, state: &mut State) {
        let mut open = true;
        let mut choose = None;
        let mut action: Option<&'static str> = None;
        crate::util::dialog(ctx, "Table sets and export").open(&mut open).default_size([720.0, 520.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                // The sets.
                ui.vertical(|ui| {
                    ui.set_width(190.0);
                    ui.strong("Table sets");
                    for (key, name) in BUILTIN_SETS {
                        if ui.selectable_label(self.chosen == Chosen::Builtin(key), name).clicked() {
                            choose = Some(Chosen::Builtin(key));
                        }
                    }
                    if !state.model.table_sets.is_empty() {
                        ui.separator();
                    }
                    for s in &state.model.table_sets {
                        if ui.selectable_label(self.chosen == Chosen::Saved(s.name.clone()), &s.name).clicked() {
                            choose = Some(Chosen::Saved(s.name.clone()));
                        }
                    }
                    ui.separator();
                    if ui.button("New set").on_hover_text("Start a set with no tables").clicked() {
                        choose = Some(Chosen::New);
                    }
                });
                ui.separator();
                ui.vertical(|ui| self.set_editor(ui, state, &mut action));
            });
        });
        if let Some(c) = choose {
            self.choose(state, c);
        }
        match action {
            Some("save") => {
                if let Err(e) = self.save_set(state) {
                    self.message = Some((e, true));
                }
            }
            Some("delete") => self.delete_set(state),
            Some(kind @ ("xlsx" | "csv")) => {
                let stem = state.path.as_ref().and_then(|p| p.file_stem()).and_then(|s| s.to_str()).unwrap_or("model").to_string();
                let set = if self.name.trim().is_empty() { "tables".to_string() } else { self.name.trim().replace(' ', "_") };
                let path = if kind == "xlsx" {
                    rfd::FileDialog::new().add_filter("Excel workbook", &["xlsx"]).set_file_name(format!("{stem}_{set}.xlsx")).save_file()
                } else {
                    rfd::FileDialog::new().set_title("Choose a folder for the CSV tables").pick_folder()
                };
                if let Some(path) = path {
                    let r = self.export_set(state, &path);
                    self.message = Some(match r {
                        Ok(s) => (s, false),
                        Err(e) => (format!("Not exported: {e}"), true),
                    });
                }
            }
            _ => {}
        }
        if !open {
            self.sets_open = false;
        }
    }

    fn set_editor(&mut self, ui: &mut Ui, state: &State, action: &mut Option<&'static str>) {
        let builtin = matches!(self.chosen, Chosen::Builtin(_));
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut self.name).hint_text("name to save the set").desired_width(220.0));
        });
        if builtin {
            ui.weak("A built-in set: it holds the tables the model and its results have. Change it and give it a name to save your own.");
        }
        let m = &state.model;
        egui::ScrollArea::vertical().id_salt("table_set_tables").max_height(250.0).show(ui, |ui| {
            let toggle = |ui: &mut Ui, t: TableId, tables: &mut Vec<TableId>| {
                let mut on = tables.contains(&t);
                let mut text = RichText::new(t.title());
                let empty = match t {
                    TableId::Result(r) => state.results.as_deref().is_none_or(|res| r != ResultTable::Design && !exchange::available_results(m, res).contains(&r)),
                    t => !t.is_shown(m),
                };
                if empty {
                    text = text.weak();
                }
                if ui.checkbox(&mut on, text).on_hover_text(format!("Key: {}", t.key())).changed() {
                    if on {
                        // Keep the tables in the order of the editor's tabs.
                        tables.push(t);
                        let order: Vec<TableId> = TableId::all().collect();
                        tables.sort_by_key(|x| order.iter().position(|o| o == x));
                    } else {
                        tables.retain(|x| *x != t);
                    }
                }
            };
            egui::Grid::new("table_set_grid").num_columns(4).spacing([16.0, 2.0]).show(ui, |ui| {
                let cats: Vec<(&str, Vec<TableId>)> = Category::ALL
                    .iter()
                    .map(|c| {
                        let list = match c {
                            Category::Results => ResultTable::ALL.into_iter().map(TableId::Result).collect(),
                            c => c.tables().to_vec(),
                        };
                        (c.title(), list)
                    })
                    .collect();
                let rows = cats.iter().map(|c| c.1.len()).max().unwrap_or(0);
                for (title, _) in &cats {
                    ui.strong(*title);
                }
                ui.end_row();
                for k in 0..rows {
                    for (_, list) in &cats {
                        match list.get(k) {
                            Some(t) => toggle(ui, *t, &mut self.tables),
                            None => {
                                ui.label("");
                            }
                        }
                    }
                    ui.end_row();
                }
            });
        });
        ui.separator();
        ui.strong("Filter");
        ui.horizontal(|ui| {
            ui.label("Objects");
            let current = self.filter.group.and_then(|g| m.groups.get(g)).map_or("All objects".to_string(), |g| format!("Group {}", g.name));
            egui::ComboBox::from_id_salt("table_set_group").selected_text(current).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.filter.group, None, "All objects");
                for (id, g) in m.groups.iter() {
                    ui.selectable_value(&mut self.filter.group, Some(id), format!("Group {}", g.name));
                }
            });
            ui.label("Text");
            ui.add(egui::TextEdit::singleline(&mut self.filter.text).hint_text("rows containing").desired_width(140.0));
        });
        let sources: Vec<(ResultSource, String)> =
            m.cases.iter().map(|(id, c)| (ResultSource::Case(id), c.name.clone())).chain(m.combos.iter().map(|(id, c)| (ResultSource::Combo(id), c.name.clone()))).collect();
        let label = if self.filter.sources.is_empty() { "all".to_string() } else { format!("{} chosen", self.filter.sources.len()) };
        egui::CollapsingHeader::new(format!("Load cases and combinations of the result tables ({label})")).id_salt("table_set_sources").show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("table_set_sources_list").max_height(110.0).show(ui, |ui| {
                for (s, name) in sources {
                    let mut on = self.filter.sources.contains(&s);
                    if ui.checkbox(&mut on, name).changed() {
                        if on {
                            self.filter.sources.push(s);
                        } else {
                            self.filter.sources.retain(|x| *x != s);
                        }
                    }
                }
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            let has = !self.tables.is_empty();
            if ui.add_enabled(has, egui::Button::new("Export to Excel…")).on_hover_text("One sheet per table, numbers in the units of the headers, objects with their ID").clicked() {
                *action = Some("xlsx");
            }
            if ui.add_enabled(has, egui::Button::new("Export to CSV…")).on_hover_text("One CSV file per table in a folder").clicked() {
                *action = Some("csv");
            }
            ui.separator();
            if ui.add_enabled(has && !self.name.trim().is_empty(), egui::Button::new("Save set")).on_hover_text("Save the set with the model").clicked() {
                *action = Some("save");
            }
            if matches!(self.chosen, Chosen::Saved(_)) && ui.button("Delete set").clicked() {
                *action = Some("delete");
            }
        });
        if let Some((text, error)) = &self.message {
            let color = if *error { ui.visuals().warn_fg_color } else { ui.visuals().weak_text_color() };
            ui.label(RichText::new(text).color(color));
        }
    }

    fn import_window(&mut self, ctx: &egui::Context, state: &mut State) {
        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        let Some(p) = &self.import else { return };
        let title = format!("Import tables: {}", p.path.file_name().and_then(|s| s.to_str()).unwrap_or(""));
        crate::util::dialog(ctx, title).id(egui::Id::unique("table_import_preview")).open(&mut open).default_size([760.0, 520.0]).show(ctx, |ui| {
            if let Some(n) = &p.note {
                ui.label(RichText::new(n).color(ui.visuals().warn_fg_color));
            }
            for line in p.plan.summary_lines() {
                ui.label(line);
            }
            let problems = p.plan.problems();
            ui.separator();
            egui::ScrollArea::vertical().id_salt("table_import_changes").max_height(ui.available_height() - 60.0).auto_shrink([false, true]).show(ui, |ui| {
                for t in &p.plan.tables {
                    if t.changes.is_empty() {
                        continue;
                    }
                    egui::CollapsingHeader::new(format!("{} ({} change(s))", t.table.title(), t.changes.len())).id_salt(("import", t.table.key())).default_open(true).show(ui, |ui| {
                        for c in t.changes.iter().take(2000) {
                            let mark = match c.kind {
                                ChangeKind::Added => "+",
                                ChangeKind::Updated | ChangeKind::Renamed(_) => "~",
                            };
                            ui.label(format!("{mark} {}", c.line()));
                        }
                        if t.changes.len() > 2000 {
                            ui.weak(format!("… and {} more", t.changes.len() - 2000));
                        }
                    });
                }
                if !problems.is_empty() {
                    egui::CollapsingHeader::new(RichText::new(format!("Not applied as written ({})", problems.len())).color(ui.visuals().warn_fg_color))
                        .id_salt("import_problems")
                        .default_open(true)
                        .show(ui, |ui| {
                            for line in problems.iter().take(500) {
                                ui.label(line);
                            }
                        });
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                let n = p.plan.change_count();
                let text = if n == 0 { "Nothing to change".to_string() } else { format!("Apply {n} change(s)") };
                apply = ui.add_enabled(n > 0, egui::Button::new(text)).on_hover_text("Apply every change listed as one step (Undo reverts them all)").clicked();
                cancel = ui.button("Cancel").clicked();
                if !p.plan.keeps_results() && state.results.is_some() && n > 0 {
                    ui.weak("The analysis results will be cleared.");
                }
            });
        });
        if apply {
            if let Err(e) = self.apply_import(state) {
                state.status = format!("Not imported: {e}");
            }
        }
        if cancel || !open {
            self.import = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> State {
        State::new(keystone_core::templates::portal_frame_2d(2, 6.0, 1, 3.5))
    }

    #[test]
    fn import_is_previewed_then_applied_as_one_undo_step() {
        let mut state = state();
        let dir = std::env::temp_dir().join(format!("keystone-app-exchange-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let book = dir.join("t.xlsx");
        let mut x = TableExchange { tables: vec![TableId::Joints, TableId::Materials], ..Default::default() };
        x.export_set(&mut state, &book).unwrap();
        // Edit: move the first joint, rename the first material.
        let mut sheets = keystone_io::tables::xlsx::read(&std::fs::read(&book).unwrap()).unwrap();
        let joints = sheets.iter_mut().find(|s| s.0 == "Joints").unwrap();
        let xcol = joints.1[0].iter().position(|h| h.starts_with("X (")).unwrap();
        joints.1[1][xcol] = "0.75".into();
        let mats = sheets.iter_mut().find(|s| s.0 == "Materials").unwrap();
        mats.1[1][1] = "MAT-X".into();
        let owned: Vec<(String, Vec<String>, Vec<Vec<String>>)> = sheets.iter().map(|(n, r)| (n.clone(), r[0].clone(), r[1..].to_vec())).collect();
        let out: Vec<keystone_io::tables::xlsx::Sheet> = owned.iter().map(|(n, h, r)| keystone_io::tables::xlsx::Sheet { name: n, headers: h, rows: r, numeric: &[] }).collect();
        std::fs::write(&book, keystone_io::tables::xlsx::write(&out)).unwrap();

        let before = state.model.clone();
        x.open_import(&state, &book, None).unwrap();
        assert_eq!(x.import.as_ref().unwrap().plan.change_count(), 2);
        assert_eq!(state.model, before, "planning changes nothing");
        // A change made meanwhile: the list is made again first.
        state.edit("other", |m| m.title = "changed".into());
        assert!(x.apply_import(&mut state).is_err());
        assert!(x.import.as_ref().unwrap().note.is_some());
        let position = state.session.history().current;
        x.apply_import(&mut state).unwrap();
        assert!(x.import.is_none());
        assert!(state.model.materials.find("MAT-X").is_some());
        assert_eq!(state.session.history().current, position + 1);
        state.undo();
        assert!(state.model.materials.find("MAT-X").is_none());
        assert_eq!(state.model.joints, before.joints);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sets_are_saved_with_the_model_and_exported() {
        let mut state = state();
        let mut x = TableExchange::default();
        x.open_sets(&state);
        assert!(x.tables.contains(&TableId::Joints));
        x.name = "All input tables".into();
        assert!(x.save_set(&mut state).is_err(), "built-in names are taken");
        x.name = "Mine".into();
        x.tables = vec![TableId::Frames, TableId::Result(ResultTable::FrameForces)];
        x.save_set(&mut state).unwrap();
        assert_eq!(state.model.table_sets.len(), 1);
        assert_eq!(state.model.table_sets[0].tables, vec!["frames".to_string(), "frame-forces".to_string()]);
        // Without results the result table is left out and named.
        let dir = std::env::temp_dir().join(format!("keystone-app-sets-{}", std::process::id()));
        let msg = x.export_set(&mut state, &dir).unwrap();
        assert!(msg.contains("1 CSV table") && msg.contains("left out"), "{msg}");
        state.session.analyze().unwrap();
        let msg = x.export_set(&mut state, &dir.join("s.xlsx")).unwrap();
        assert!(msg.contains("2 table(s)"), "{msg}");
        x.delete_set(&mut state);
        assert!(state.model.table_sets.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
