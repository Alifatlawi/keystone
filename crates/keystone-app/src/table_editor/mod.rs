//! The docked table editor: one tab per input table (joints, frames, areas,
//! properties, loads, cases, combinations) and per result table, under the
//! model windows.
//!
//! * Cells are edited in display units (double-click, or right-click for
//!   choices); Enter or leaving the cell applies the change as one undoable
//!   edit; invalid text is shown with an error tooltip and not applied.
//! * Rows of the joint, frame and area tables *are* the model selection:
//!   selecting rows selects the objects in the model windows and the other way
//!   round (the first selected row scrolls into view).
//! * Rows can be filtered by text or to the selection, sorted by any column,
//!   copied as tab-separated text and pasted back from a spreadsheet.
//! * Rows are built once per model/results revision and drawn virtualised, so
//!   tables with tens of thousands of rows stay responsive.

pub mod parse;
pub mod paste;
mod results;
pub mod schema;

use crate::state::{Selection, State};
use eframe::egui::{
    self, Align, Event, Key, Layout, Modifiers, Rect, RichText, Role, Sense, Ui, WidgetInfo,
};
use egui_extras::{Column, TableBuilder};
use keystone_core::{ResultSource, UnitSystem};
use schema::*;
use std::collections::{BTreeSet, HashMap};

const ROW_HEIGHT: f32 = 20.0;
const HEADER_HEIGHT: f32 = 22.0;
/// Seconds between two clicks on a cell that start editing it.
const DOUBLE_CLICK: f64 = 0.4;

/// What the cache was built from.
#[derive(Debug, Clone, PartialEq)]
struct CacheKey {
    table: TableId,
    /// Changes when the whole model is replaced (new / open).
    generation: u64,
    model_rev: u64,
    results_rev: u64,
    has_results: bool,
    units: UnitSystem,
    source: Option<ResultSource>,
    /// Changes when design results arrive or are cleared.
    design_rev: u64,
}

struct Cache {
    key: CacheKey,
    headers: Vec<String>,
    kinds: Vec<ColKind>,
    /// Right-aligned (numeric) columns.
    numeric: Vec<bool>,
    rows: Vec<Row>,
    index: HashMap<RowKey, usize>,
    /// Some row is about a joint, frame or area.
    has_obj: bool,
    /// Lower-case text of each row, built for the first text filter.
    haystack: Option<Vec<String>>,
}

struct Editing {
    key: RowKey,
    col: usize,
    text: String,
    error: Option<String>,
    /// Focus the text field (and select its text) on the next frame.
    focus: bool,
    select_all: bool,
}

struct Message {
    text: String,
    detail: String,
    error: bool,
}

/// How a cell edit ended.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Finish {
    Enter,
    Tab,
    Lost,
    Escape,
}

/// Something the user did while the table was drawn, handled afterwards.
enum Action {
    Click(usize, Modifiers),
    Edit(RowKey, usize),
    Set(RowKey, usize, String),
    Finish(Finish),
    Sort(usize),
    Copy,
    Delete,
}

pub struct TableEditor {
    pub open: bool,
    /// Only the tab strip is shown.
    pub collapsed: bool,
    table: TableId,
    /// Last table shown in each category.
    remembered: HashMap<Category, TableId>,
    pub filter: String,
    pub selection_only: bool,
    /// Result tables list every output case instead of the one shown.
    pub all_cases: bool,
    sort: Option<(usize, bool)>,
    cache: Option<Cache>,
    view: Vec<usize>,
    view_dirty: bool,
    filter_seen: String,
    /// Selected rows of tables whose rows are not joints, frames or areas.
    local_sel: BTreeSet<RowKey>,
    anchor: Option<RowKey>,
    editing: Option<Editing>,
    /// The model selection as last seen (changes elsewhere scroll the table).
    seen_selection: Selection,
    scroll_to: Option<usize>,
    scroll_to_key: Option<RowKey>,
    /// Last click on a cell (row, column, time), for double-clicks.
    last_click: Option<(RowKey, usize, f64)>,
    message: Option<Message>,
    /// The user last pressed inside the editor (copy and paste go to the table).
    active: bool,
    rect: Rect,
}

impl Default for TableEditor {
    fn default() -> Self {
        Self {
            open: false,
            collapsed: false,
            table: TableId::Joints,
            remembered: HashMap::new(),
            filter: String::new(),
            selection_only: false,
            all_cases: false,
            sort: None,
            cache: None,
            view: Vec::new(),
            view_dirty: true,
            filter_seen: String::new(),
            local_sel: BTreeSet::new(),
            anchor: None,
            editing: None,
            seen_selection: Selection::default(),
            scroll_to: None,
            scroll_to_key: None,
            last_click: None,
            message: None,
            active: false,
            rect: Rect::NOTHING,
        }
    }
}

fn shortcut_key() -> &'static str {
    if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    }
}

impl TableEditor {
    /// The table shown.
    pub fn table(&self) -> TableId {
        self.table
    }

    pub fn set_table(&mut self, t: TableId) {
        if t != self.table {
            self.remembered.insert(self.table.category(), self.table);
            self.table = t;
            self.sort = None;
            self.local_sel.clear();
            self.anchor = None;
            self.editing = None;
            self.view_dirty = true;
            self.scroll_to_key = None;
            self.message = None;
        }
        self.collapsed = false;
    }

    /// Screen rectangle of the docked panel in the last frame.
    pub fn rect(&self) -> Rect {
        self.rect
    }

    /// Keys of the rows shown (after filtering and sorting), top to bottom.
    pub fn shown_keys(&self) -> Vec<RowKey> {
        self.cache
            .as_ref()
            .map(|c| self.view.iter().map(|&i| c.rows[i].key).collect())
            .unwrap_or_default()
    }

    /// Number of rows of the table before filtering.
    pub fn total_rows(&self) -> usize {
        self.cache.as_ref().map_or(0, |c| c.rows.len())
    }

    /// Cells of a row as shown.
    pub fn cells(&self, key: RowKey) -> Option<&[String]> {
        let c = self.cache.as_ref()?;
        c.index.get(&key).map(|&i| c.rows[i].cells.as_slice())
    }

    /// Column headers as shown.
    pub fn headers(&self) -> &[String] {
        self.cache.as_ref().map_or(&[], |c| c.headers.as_slice())
    }

    /// The last message of the editor (paste summary, errors).
    pub fn message(&self) -> Option<&str> {
        self.message.as_ref().map(|m| m.text.as_str())
    }

    /// The cell being edited (row, column), if any.
    pub fn editing_cell(&self) -> Option<(RowKey, usize)> {
        self.editing.as_ref().map(|e| (e.key, e.col))
    }

    /// The error of the cell being edited, if its text was rejected.
    pub fn edit_error(&self) -> Option<&str> {
        self.editing.as_ref().and_then(|e| e.error.as_deref())
    }

    /// True if the row is highlighted as selected.
    pub fn is_row_selected(&self, state: &State, key: RowKey) -> bool {
        let Some(c) = &self.cache else { return false };
        c.index
            .get(&key)
            .is_some_and(|&i| self.row_selected(c, &c.rows[i], &state.selection))
    }

    fn syncs_objects(&self, c: &Cache) -> bool {
        self.table.rows_are_objects() || (self.table.is_result() && c.has_obj)
    }

    fn row_selected(&self, c: &Cache, row: &Row, sel: &Selection) -> bool {
        if self.syncs_objects(c) {
            row.obj.is_some_and(|o| o.is_selected(sel))
        } else {
            self.local_sel.contains(&row.key)
        }
    }

    fn set_message(&mut self, text: impl Into<String>, detail: impl Into<String>, error: bool) {
        self.message = Some(Message {
            text: text.into(),
            detail: detail.into(),
            error,
        });
    }

    // ---- per-frame bookkeeping ---------------------------------------------------

    fn cache_key(&self, state: &State) -> CacheKey {
        let source = match self.table {
            TableId::Result(r) if r.per_source() && !self.all_cases => {
                crate::layout::commands::first_source(state)
            }
            _ => None,
        };
        CacheKey {
            table: self.table,
            generation: state.generation,
            model_rev: state.model_rev,
            results_rev: state.results_rev,
            has_results: state.results.is_some(),
            units: state.units(),
            source,
            design_rev: state.design.rev,
        }
    }

    fn rebuild(&mut self, state: &State, key: CacheKey) {
        let units = key.units;
        let (headers, kinds, rows): (Vec<String>, Vec<ColKind>, Vec<Row>) = match self.table {
            TableId::Result(ResultTable::Design) => {
                let (h, rows) = results::design(state, &units);
                let kinds = vec![ColKind::Fixed; h.len()];
                (h, kinds, rows)
            }
            TableId::Result(rt) => match &state.results {
                Some(r) => {
                    let (h, rows) = results::build(&state.model, r, &units, rt, key.source);
                    let kinds = vec![ColKind::Fixed; h.len()];
                    (h, kinds, rows)
                }
                None => (Vec::new(), Vec::new(), Vec::new()),
            },
            t => {
                let ctx = Ctx::new(&state.model);
                let cols = columns(t);
                (
                    cols.iter().map(|c| c.header(&units)).collect(),
                    cols.iter().map(|c| c.kind).collect(),
                    build_rows(&ctx, t),
                )
            }
        };
        let numeric = match self.table {
            TableId::Result(_) => {
                // Values (not names, cases or mode numbers) are right-aligned.
                let names = [
                    "Joint",
                    "Frame",
                    "Area",
                    "Mode",
                    "Case",
                    "Output case",
                    "Step",
                ];
                (0..headers.len())
                    .map(|k| {
                        !names.contains(&headers[k].as_str())
                            && rows.first().is_some_and(|r| {
                                r.cells.get(k).is_some_and(|c| c.parse::<f64>().is_ok())
                            })
                    })
                    .collect()
            }
            _ => kinds
                .iter()
                .map(|k| matches!(k, ColKind::Num | ColKind::LoadValue))
                .collect(),
        };
        let index = rows
            .iter()
            .enumerate()
            .map(|(i, r)| (r.key, i))
            .collect::<HashMap<_, _>>();
        let has_obj = rows.iter().any(|r| r.obj.is_some());
        // Load rows are numbered by position, which changes with the model.
        let model_changed = self
            .cache
            .as_ref()
            .is_none_or(|c| c.key.model_rev != key.model_rev || c.key.table != key.table);
        if self
            .cache
            .as_ref()
            .is_some_and(|c| c.key.generation != key.generation)
        {
            // A different model: ids of the old one mean nothing.
            self.local_sel.clear();
            self.anchor = None;
            self.editing = None;
            self.message = None;
        }
        if model_changed && (self.table.is_load() || self.table.is_result()) {
            self.local_sel.clear();
        }
        self.local_sel.retain(|k| index.contains_key(k));
        if self
            .editing
            .as_ref()
            .is_some_and(|e| !index.contains_key(&e.key))
        {
            self.editing = None;
        }
        self.cache = Some(Cache {
            key,
            headers,
            kinds,
            numeric,
            rows,
            index,
            has_obj,
            haystack: None,
        });
        self.view_dirty = true;
    }

    fn compute_view(&mut self, sel: &Selection) {
        let Some(c) = self.cache.as_mut() else {
            self.view.clear();
            return;
        };
        let needle = self.filter.trim().to_lowercase();
        if !needle.is_empty() && c.haystack.is_none() {
            c.haystack = Some(
                c.rows
                    .iter()
                    .map(|r| r.cells.join("\t").to_lowercase())
                    .collect(),
            );
        }
        let syncs = self.table.rows_are_objects() || (self.table.is_result() && c.has_obj);
        let local = &self.local_sel;
        let mut view: Vec<usize> = (0..c.rows.len())
            .filter(|&i| {
                let r = &c.rows[i];
                let in_sel = || match r.obj {
                    Some(o) => o.is_selected(sel),
                    None => !syncs && local.contains(&r.key),
                };
                (!self.selection_only || in_sel())
                    && (needle.is_empty()
                        || c.haystack.as_ref().is_some_and(|h| h[i].contains(&needle)))
            })
            .collect();
        if let Some((col, ascending)) = self.sort {
            let keys: Vec<(Option<f64>, String)> = c
                .rows
                .iter()
                .map(|r| {
                    let s = r.cells.get(col).map(String::as_str).unwrap_or("");
                    (s.parse::<f64>().ok(), s.to_lowercase())
                })
                .collect();
            view.sort_by(|&a, &b| {
                let (ka, kb) = (&keys[a], &keys[b]);
                let o = match (ka.0, kb.0) {
                    (Some(x), Some(y)) => x.total_cmp(&y),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => natural_cmp(&ka.1, &kb.1),
                };
                if ascending { o } else { o.reverse() }
            });
        }
        self.view = view;
        self.view_dirty = false;
    }

    /// Handles copy/paste, rebuilds the rows when the model changed and follows
    /// selection changes made elsewhere.
    fn sync(&mut self, ctx: &egui::Context, state: &mut State) {
        if self.active && !ctx.egui_wants_keyboard_input() {
            let events = ctx.input(|i| i.events.clone());
            for e in events {
                match e {
                    Event::Copy => self.copy(ctx, state),
                    Event::Paste(text) => self.paste(state, &text),
                    _ => {}
                }
            }
            if self.editing.is_none() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F2))
            {
                self.edit_anchor();
            }
        }
        let key = self.cache_key(state);
        if self.cache.as_ref().is_none_or(|c| c.key != key) {
            self.rebuild(state, key);
        }
        if self.filter != self.filter_seen {
            self.filter_seen = self.filter.clone();
            self.view_dirty = true;
        }
        let mut external = false;
        if state.selection != self.seen_selection {
            self.seen_selection = state.selection.clone();
            external = true;
            if self.selection_only {
                self.view_dirty = true;
            }
        }
        if self.view_dirty {
            self.compute_view(&state.selection);
        }
        let Some(c) = &self.cache else { return };
        if let Some(k) = self.scroll_to_key.take() {
            self.scroll_to = self.view.iter().position(|&i| c.rows[i].key == k);
        } else if external && !state.selection.is_empty() {
            // Scroll to the first row about a selected object.
            self.scroll_to = self.view.iter().position(|&i| {
                c.rows[i]
                    .obj
                    .is_some_and(|o| o.is_selected(&state.selection))
            });
        }
    }

    // ---- actions --------------------------------------------------------------------

    fn click(&mut self, state: &mut State, pos: usize, mods: Modifiers) {
        let Some(c) = &self.cache else { return };
        let Some(&i) = self.view.get(pos) else { return };
        let row = &c.rows[i];
        let range: Vec<usize> = match self
            .anchor
            .and_then(|a| self.view.iter().position(|&v| c.rows[v].key == a))
        {
            Some(a) if mods.shift => (a.min(pos)..=a.max(pos)).map(|p| self.view[p]).collect(),
            _ => vec![i],
        };
        if self.syncs_objects(c) {
            let sel = &mut state.selection;
            if mods.shift {
                if !mods.command {
                    sel.clear();
                }
                for r in &range {
                    if let Some(o) = c.rows[*r].obj {
                        o.set_selected(sel, true);
                    }
                }
            } else if let Some(o) = row.obj {
                if mods.command {
                    let on = !o.is_selected(sel);
                    o.set_selected(sel, on);
                } else {
                    sel.clear();
                    o.set_selected(sel, true);
                }
            }
            self.seen_selection = state.selection.clone();
        } else {
            let keys: Vec<RowKey> = range.iter().map(|&r| c.rows[r].key).collect();
            if mods.shift {
                if !mods.command {
                    self.local_sel.clear();
                }
                self.local_sel.extend(keys);
            } else if mods.command {
                if !self.local_sel.remove(&row.key) {
                    self.local_sel.insert(row.key);
                }
            } else {
                self.local_sel = BTreeSet::from([row.key]);
            }
        }
        if !mods.shift {
            self.anchor = Some(row.key);
        }
        if self.selection_only {
            self.view_dirty = true;
        }
    }

    fn start_edit(&mut self, key: RowKey, col: usize) {
        let Some(c) = &self.cache else { return };
        if self.table.is_result()
            || !c
                .kinds
                .get(col)
                .is_some_and(|k| !matches!(k, ColKind::Fixed | ColKind::Bool))
        {
            return;
        }
        let Some(&i) = c.index.get(&key) else { return };
        let text = c.rows[i].cells[col].clone();
        self.editing = Some(Editing {
            key,
            col,
            text,
            error: None,
            focus: true,
            select_all: true,
        });
    }

    /// Starts editing the first editable cell of the anchor row (F2).
    fn edit_anchor(&mut self) {
        let Some(key) = self.anchor else { return };
        if let Some(col) = self.cache.as_ref().and_then(|c| {
            c.kinds
                .iter()
                .position(|k| !matches!(k, ColKind::Fixed | ColKind::Bool | ColKind::Name))
        }) {
            self.start_edit(key, col);
        }
    }

    /// Applies text to one cell as one undoable edit. Returns false if nothing changed.
    fn commit(
        &mut self,
        state: &mut State,
        key: RowKey,
        col: usize,
        text: &str,
    ) -> Result<bool, String> {
        let t = self.table;
        let (new, desc) = {
            let ctx = Ctx::new(&state.model);
            let obj = get(&state.model, key).ok_or("the row no longer exists")?;
            let mut new = obj.clone();
            set_cell(&ctx, t, Some(key), &mut new, col, text, None)?;
            validate(&ctx, &new)?;
            if new == obj {
                return Ok(false);
            }
            (
                new,
                format!(
                    "Edited {} {} {}",
                    t.title(),
                    obj_name(&state.model, &obj),
                    columns(t)[col].title
                ),
            )
        };
        state.edit(&desc, |m| put(m, key, new));
        Ok(true)
    }

    fn finish_edit(&mut self, state: &mut State, how: Finish) {
        let Some(ed) = self.editing.take() else {
            return;
        };
        if how == Finish::Escape {
            return;
        }
        match self.commit(state, ed.key, ed.col, &ed.text) {
            Ok(_) => {
                if how == Finish::Tab {
                    let next = self.cache.as_ref().and_then(|c| {
                        (ed.col + 1..c.kinds.len())
                            .find(|&k| !matches!(c.kinds[k], ColKind::Fixed | ColKind::Bool))
                    });
                    if let Some(col) = next {
                        self.start_edit(ed.key, col);
                    }
                }
            }
            Err(e) if how == Finish::Lost => {
                state.status = format!("Not applied: {e}");
                self.set_message(format!("Not applied: {e}"), "", true);
            }
            Err(e) => {
                state.status = format!("Not applied: {e}");
                self.editing = Some(Editing {
                    error: Some(e),
                    focus: true,
                    select_all: false,
                    ..ed
                });
            }
        }
    }

    fn set_cell_now(&mut self, state: &mut State, key: RowKey, col: usize, text: &str) {
        if let Err(e) = self.commit(state, key, col, text) {
            state.status = format!("Not applied: {e}");
            self.set_message(format!("Not applied: {e}"), "", true);
        }
    }

    /// True if some row may be selected (cheap; no scan of the rows).
    fn any_selected(&self, state: &State) -> bool {
        let sel = &state.selection;
        match self.table {
            TableId::Joints => !sel.joints.is_empty(),
            TableId::Frames => !sel.frames.is_empty(),
            TableId::Areas => !sel.areas.is_empty(),
            TableId::Result(_) if self.cache.as_ref().is_some_and(|c| c.has_obj) => !sel.is_empty(),
            _ => !self.local_sel.is_empty(),
        }
    }

    /// Keys of the selected rows in view order.
    fn selected_keys(&self, state: &State) -> Vec<RowKey> {
        let Some(c) = &self.cache else {
            return Vec::new();
        };
        self.view
            .iter()
            .map(|&i| &c.rows[i])
            .filter(|r| self.row_selected(c, r, &state.selection))
            .map(|r| r.key)
            .collect()
    }

    /// The selected rows (or every shown row if none is selected) as
    /// tab-separated text with a header line.
    pub fn copy_text(&self, state: &State) -> (String, usize) {
        let Some(c) = &self.cache else {
            return (String::new(), 0);
        };
        let selected: Vec<&Row> = self
            .view
            .iter()
            .map(|&i| &c.rows[i])
            .filter(|r| self.row_selected(c, r, &state.selection))
            .collect();
        let rows: Vec<&Row> = if selected.is_empty() {
            self.view.iter().map(|&i| &c.rows[i]).collect()
        } else {
            selected
        };
        (
            parse::to_tsv(&c.headers, rows.iter().map(|r| r.cells.as_slice())),
            rows.len(),
        )
    }

    fn copy(&mut self, ctx: &egui::Context, state: &State) {
        let (text, n) = self.copy_text(state);
        ctx.copy_text(text);
        self.set_message(
            format!(
                "Copied {n} row(s) of {} as tab-separated text",
                self.table.title()
            ),
            "",
            false,
        );
    }

    /// Pastes tab-separated rows into the table shown (one undoable edit).
    pub fn paste(&mut self, state: &mut State, text: &str) {
        let t = self.table;
        let plan = paste::plan_paste(&Ctx::new(&state.model), t, text);
        let plan = match plan {
            Ok(p) => p,
            Err(e) => {
                state.status = format!("Nothing pasted: {e}");
                self.set_message(format!("Nothing pasted: {e}"), "", true);
                return;
            }
        };
        let summary = plan.report.summary(t.title());
        if plan.ops.is_empty() {
            state.status = summary.clone();
        } else {
            let mut keys = Vec::new();
            let ops = plan.ops;
            state.edit(&summary, |m| keys = paste::apply(m, ops));
            // Select the pasted rows and show the first added one.
            self.scroll_to_key = keys.iter().find(|k| k.1).or(keys.first()).map(|k| k.0);
            let keys: Vec<RowKey> = keys.into_iter().map(|k| k.0).collect();
            if t.rows_are_objects() {
                state.selection.clear();
                for k in &keys {
                    if let Some(o) = get(&state.model, *k).and_then(|o| obj_ref(*k, &o)) {
                        o.set_selected(&mut state.selection, true);
                    }
                }
                self.seen_selection = state.selection.clone();
            } else {
                self.local_sel = keys.iter().copied().collect();
            }
        }
        let error = !plan.report.skipped.is_empty();
        self.set_message(summary, plan.report.details(), error);
    }

    fn add_row(&mut self, state: &mut State) {
        let t = self.table;
        let objs = rows_to_add(
            &Ctx::new(&state.model),
            t,
            &state.selection,
            state.display.loads,
            state.active_section,
            state.active_shell_section,
        );
        match objs {
            Err(e) => {
                state.status = format!("No row added: {e}");
                self.set_message(format!("No row added: {e}"), "", true);
            }
            Ok(objs) => {
                let n = objs.len();
                let mut keys = Vec::new();
                state.edit(&format!("Added {n} row(s) to {}", t.title()), |m| {
                    keys = objs.into_iter().map(|o| insert(m, o)).collect()
                });
                if t.rows_are_objects() {
                    state.selection.clear();
                    for k in &keys {
                        if let Some(o) = get(&state.model, *k).and_then(|o| obj_ref(*k, &o)) {
                            o.set_selected(&mut state.selection, true);
                        }
                    }
                    self.seen_selection = state.selection.clone();
                } else {
                    self.local_sel = keys.iter().copied().collect();
                }
                self.anchor = keys.first().copied();
                self.scroll_to_key = keys.first().copied();
                self.set_message(
                    format!("Added {n} row(s); double-click a cell to edit it"),
                    "",
                    false,
                );
            }
        }
    }

    fn delete_selected(&mut self, state: &mut State) {
        let keys = self.selected_keys(state);
        if keys.is_empty() {
            self.set_message("Select the rows to delete first", "", true);
            return;
        }
        let mut blocked = Vec::new();
        let keys: Vec<RowKey> = keys
            .into_iter()
            .filter(|&k| match delete_blocker(&state.model, k) {
                Some(why) => {
                    let name = get(&state.model, k)
                        .map(|o| obj_name(&state.model, &o))
                        .unwrap_or_default();
                    blocked.push(format!("'{name}' {why}"));
                    false
                }
                None => true,
            })
            .collect();
        let t = self.table;
        if !keys.is_empty() {
            let n = keys.len();
            state.edit(&format!("Deleted {n} row(s) from {}", t.title()), |m| {
                delete_rows(m, &keys)
            });
            self.local_sel.clear();
        }
        if blocked.is_empty() {
            self.message = None;
        } else {
            self.set_message(
                format!("{} row(s) not deleted: {}", blocked.len(), blocked[0]),
                blocked.join("\n"),
                true,
            );
        }
    }

    // ---- drawing ----------------------------------------------------------------------

    /// Escape while a cell is edited cancels the edit only (call before the
    /// workbench shortcuts, which would otherwise clear the selection).
    pub fn take_escape(&mut self, ctx: &egui::Context) {
        if self.open
            && self.editing.is_some()
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.editing = None;
        }
    }

    /// Draws the docked panel (when open). Call before the central panel.
    pub fn show(&mut self, ui: &mut Ui, state: &mut State) {
        if !self.open {
            return;
        }
        let ctx = ui.ctx().clone();
        self.sync(&ctx, state);
        let panel = if self.collapsed {
            egui::Panel::bottom("table_editor_bar")
                .resizable(false)
                .exact_size(30.0)
        } else {
            egui::Panel::bottom("table_editor")
                .resizable(true)
                .default_size(270.0)
                .size_range(150.0..=1200.0)
        };
        let r = panel.show(ui, |ui| self.contents(ui, state));
        self.rect = r.response.rect;
        let press = ctx.input(|i| {
            if i.pointer.any_pressed() {
                i.pointer.interact_pos()
            } else {
                None
            }
        });
        if let Some(p) = press {
            self.active = self.rect.contains(p);
        }
    }

    fn contents(&mut self, ui: &mut Ui, state: &mut State) {
        self.tab_bar(ui, state);
        if self.collapsed {
            return;
        }
        self.tool_bar(ui, state);
        if self.table.is_result() && state.results.is_none() {
            ui.add_space(12.0);
            ui.vertical_centered(|ui| {
                ui.weak("No analysis results: run the analysis to fill the result tables.")
            });
            return;
        }
        self.table_ui(ui, state);
    }

    fn tab_bar(&mut self, ui: &mut Ui, state: &State) {
        let available = results::available_in(state);
        ui.horizontal(|ui| {
            // Right end first (close, collapse, last message); the tabs scroll in the rest.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let close = ui
                    .small_button("×")
                    .on_hover_text("Close the table editor (View > Table editor)");
                close.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Close table editor"));
                if close.clicked() {
                    self.open = false;
                }
                let (label, tip) = if self.collapsed {
                    ("Expand", "Show the table rows")
                } else {
                    ("Collapse", "Show only the tabs")
                };
                if ui.small_button(label).on_hover_text(tip).clicked() {
                    self.collapsed = !self.collapsed;
                }
                if let Some(m) = &self.message {
                    let color = if m.error {
                        ui.visuals().warn_fg_color
                    } else {
                        ui.visuals().weak_text_color()
                    };
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    let width = ui
                        .painter()
                        .layout_no_wrap(m.text.clone(), font, color)
                        .size()
                        .x;
                    let width = width.min(ui.available_width() * 0.4) + 4.0;
                    let r = ui.add_sized(
                        [width, 18.0],
                        egui::Label::new(RichText::new(&m.text).color(color)).truncate(),
                    );
                    if !m.detail.is_empty() {
                        r.on_hover_text(&m.detail);
                    }
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    egui::ScrollArea::horizontal()
                        .id_salt("table_editor_tabs")
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| self.tabs(ui, &available));
                        });
                });
            });
        });
    }

    fn tabs(&mut self, ui: &mut Ui, available: &[ResultTable]) {
        ui.spacing_mut().item_spacing.x = 2.0;
        let current = self.table.category();
        for cat in Category::ALL {
            if cat == Category::Results && available.is_empty() && current != Category::Results {
                continue;
            }
            let selected = cat == current;
            let r = ui.selectable_label(selected, RichText::new(cat.title()).strong());
            r.widget_info(|| {
                WidgetInfo::selected(
                    Role::Button,
                    true,
                    selected,
                    format!("{} tables", cat.title()),
                )
            });
            if r.clicked() {
                let t = self.remembered.get(&cat).copied().filter(|t| {
                    !t.is_result() || available.iter().any(|a| TableId::Result(*a) == *t)
                });
                let t = t
                    .or_else(|| cat.tables().first().copied())
                    .or_else(|| available.first().map(|a| TableId::Result(*a)));
                if let Some(t) = t {
                    self.set_table(t);
                }
            }
        }
        ui.separator();
        let tabs: Vec<TableId> = match self.table.category() {
            Category::Results => {
                let mut v: Vec<TableId> = available.iter().map(|a| TableId::Result(*a)).collect();
                if !v.contains(&self.table) {
                    v.insert(0, self.table);
                }
                v
            }
            c => c.tables().to_vec(),
        };
        for t in tabs {
            let selected = t == self.table;
            let r = ui.selectable_label(selected, t.title());
            r.widget_info(|| {
                WidgetInfo::selected(Role::Button, true, selected, format!("{} table", t.title()))
            });
            if r.clicked() {
                self.set_table(t);
            }
        }
    }

    fn tool_bar(&mut self, ui: &mut Ui, state: &mut State) {
        let t = self.table;
        let mut add = false;
        let mut delete = false;
        let mut copy = false;
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Filter rows").desired_width(150.0))
                .on_hover_text("Show only rows containing this text in any column");
            if ui
                .checkbox(&mut self.selection_only, "Selection only")
                .on_hover_text("Show only rows of the joints, frames and areas selected in the model windows")
                .changed()
            {
                self.view_dirty = true;
            }
            if let TableId::Result(r) = t {
                if r.per_source() {
                    let shown = crate::layout::commands::first_source(state).map(|s| state.model.source_name(s).to_string()).unwrap_or_default();
                    ui.checkbox(&mut self.all_cases, "All output cases").on_hover_text(format!(
                        "List every load case and combination instead of the one shown in the model windows ({shown})"
                    ));
                }
            }
            ui.separator();
            let has_rows = self.cache.as_ref().is_some_and(|c| !c.rows.is_empty());
            let any_selected = self.any_selected(state);
            if t.can_add() {
                let tip = match t {
                    TableId::Frames => "Add a frame between the two selected joints",
                    TableId::Areas => "Add an area on the 3 or 4 selected joints",
                    TableId::JointLoads => "Add a load row for each selected joint",
                    TableId::FrameLoads => "Add a load row for each selected frame",
                    TableId::AreaLoads => "Add a load row for each selected area",
                    _ => "Add a row with default values",
                };
                add = ui.button("Add row").on_hover_text(tip).clicked();
            }
            if t.can_delete() {
                delete = ui
                    .add_enabled(any_selected, egui::Button::new("Delete rows"))
                    .on_hover_text("Delete the selected rows; joints take their frames, areas and loads along")
                    .on_disabled_hover_text("Select rows to delete")
                    .clicked();
            }
            let k = shortcut_key();
            copy = ui
                .add_enabled(has_rows, egui::Button::new("Copy rows"))
                .on_hover_text(format!("Copy the selected rows (all shown rows if none is selected) as tab-separated text with a header ({k}+C)"))
                .clicked();
            if !t.is_result() {
                ui.weak(format!("{k}+V pastes")).on_hover_text(
                    "Paste tab-separated rows (e.g. from a spreadsheet) while the table is active. A header line maps columns by name \
                     (units in the header are converted); without one, columns are taken in table order. Rows whose name exists \
                     update that object; other names add rows; empty cells keep their value. The paste is one undoable step.",
                );
            }
            ui.separator();
            let total = self.total_rows();
            let shown = self.view.len();
            ui.label(if shown == total { format!("{total} rows") } else { format!("{shown} of {total} rows") });
        });
        if add {
            self.add_row(state);
        }
        if delete {
            self.delete_selected(state);
        }
        if copy {
            self.copy(ui.ctx(), state);
        }
    }

    fn table_ui(&mut self, ui: &mut Ui, state: &mut State) {
        let Some(c) = &self.cache else { return };
        let t = self.table;
        let mut actions: Vec<Action> = Vec::new();
        let syncs = self.syncs_objects(c);
        let edit_id = ui.make_persistent_id("table_editor_cell");
        let weak = ui.visuals().weak_text_color();
        let error_stroke = egui::Stroke::new(1.5, ui.visuals().error_fg_color);
        let ncols = c.headers.len();
        if ncols == 0 {
            return;
        }
        // Wide tables scroll sideways instead of widening the panel.
        egui::ScrollArea::horizontal()
            .id_salt(("table_editor_columns", t))
            .show(ui, |ui| {
                let mut tb = TableBuilder::new(ui)
                    .id_salt(("table_editor", t))
                    .striped(true)
                    .resizable(true)
                    .sense(Sense::click())
                    .auto_shrink(false)
                    .min_scrolled_height(0.0)
                    .cell_layout(Layout::left_to_right(Align::Center));
                for (k, h) in c.headers.iter().enumerate() {
                    let base: f32 = match (c.kinds[k], h.as_str()) {
                        (ColKind::Bool, _) => 36.0,
                        (ColKind::Text, "Joints" | "Items") | (ColKind::Fixed, "Details") => 200.0,
                        (ColKind::Name | ColKind::Text, _) => 64.0,
                        (ColKind::Num | ColKind::LoadValue, _) => 74.0,
                        (ColKind::Choice, _) => 112.0,
                        (ColKind::Fixed, _) => 80.0,
                    };
                    let w = base.max(h.chars().count() as f32 * 7.0 + 18.0).min(260.0);
                    tb = tb.column(if k + 1 == ncols {
                        Column::remainder().at_least(w)
                    } else {
                        Column::initial(w).at_least(28.0).clip(true)
                    });
                }
                if let Some(r) = self.scroll_to.take() {
                    tb = tb.scroll_to_row(r, Some(Align::Center));
                }
                let sort = self.sort;
                let editing = &mut self.editing;
                let view = &self.view;
                let local_sel = &self.local_sel;
                let last_click = &mut self.last_click;
                let sel = &state.selection;
                let model = &state.model;
                tb.header(HEADER_HEIGHT, |mut header| {
                    for (k, h) in c.headers.iter().enumerate() {
                        header.col(|ui| {
                            let mut text = RichText::new(h).strong();
                            if c.kinds[k] == ColKind::Fixed && !t.is_result() {
                                text = text.color(weak);
                            }
                            let r = ui.add(egui::Button::new(text).frame(false)).on_hover_text(
                                "Sort by this column (again: reverse, third time: unsorted)",
                            );
                            if let Some((_, asc)) = sort.filter(|s| s.0 == k) {
                                let x = r.rect.right() + 6.0;
                                let y = r.rect.center().y;
                                let pts = if asc {
                                    vec![
                                        egui::pos2(x - 4.0, y + 2.0),
                                        egui::pos2(x + 4.0, y + 2.0),
                                        egui::pos2(x, y - 3.0),
                                    ]
                                } else {
                                    vec![
                                        egui::pos2(x - 4.0, y - 2.0),
                                        egui::pos2(x + 4.0, y - 2.0),
                                        egui::pos2(x, y + 3.0),
                                    ]
                                };
                                ui.painter().add(egui::Shape::convex_polygon(
                                    pts,
                                    ui.visuals().text_color(),
                                    egui::Stroke::NONE,
                                ));
                            }
                            if r.clicked() {
                                actions.push(Action::Sort(k));
                            }
                        });
                    }
                })
                .body(|body| {
                    body.rows(ROW_HEIGHT, view.len(), |mut row| {
                        let pos = row.index();
                        let r = &c.rows[view[pos]];
                        let selected = if syncs {
                            r.obj.is_some_and(|o| o.is_selected(sel))
                        } else {
                            local_sel.contains(&r.key)
                        };
                        row.set_selected(selected);
                        for (k, cell) in r.cells.iter().enumerate() {
                            let kind = c.kinds[k];
                            let is_editing = editing
                                .as_ref()
                                .is_some_and(|e| e.key == r.key && e.col == k);
                            let (_, resp) = row.col(|ui| {
                                if is_editing {
                                    let ed = editing.as_mut().unwrap();
                                    let te = ui.add(
                                        egui::TextEdit::singleline(&mut ed.text)
                                            .id(edit_id)
                                            .desired_width(f32::INFINITY)
                                            .margin(egui::vec2(2.0, 0.0)),
                                    );
                                    if ed.focus {
                                        te.request_focus();
                                        ed.focus = false;
                                    } else if ed.select_all && te.has_focus() {
                                        // Typing replaces the old value.
                                        if let Some(mut st) =
                                            egui::TextEdit::load_state(ui.ctx(), edit_id)
                                        {
                                            let n = ed.text.chars().count();
                                            st.cursor.set_char_range(Some(
                                                egui::text::CCursorRange::two(
                                                    egui::text::CCursor::new(0),
                                                    egui::text::CCursor::new(n),
                                                ),
                                            ));
                                            egui::TextEdit::store_state(ui.ctx(), edit_id, st);
                                        }
                                        ed.select_all = false;
                                    }
                                    if let Some(err) = &ed.error {
                                        ui.painter().rect_stroke(
                                            te.rect.expand(1.0),
                                            2.0,
                                            error_stroke,
                                            egui::StrokeKind::Outside,
                                        );
                                        te.show_tooltip_text(
                                            RichText::new(err).color(ui.visuals().error_fg_color),
                                        );
                                    }
                                    if te.lost_focus() {
                                        let how = ui.input(|i| {
                                            if i.key_pressed(Key::Escape) {
                                                Finish::Escape
                                            } else if i.key_pressed(Key::Enter) {
                                                Finish::Enter
                                            } else if i.key_pressed(Key::Tab) {
                                                Finish::Tab
                                            } else {
                                                Finish::Lost
                                            }
                                        });
                                        actions.push(Action::Finish(how));
                                    }
                                } else if kind == ColKind::Bool {
                                    let mut on = cell == "Yes";
                                    let cb = ui.checkbox(&mut on, "");
                                    let title = columns(t).get(k).map_or("", |c| c.title);
                                    cb.widget_info(|| {
                                        WidgetInfo::selected(
                                            Role::CheckBox,
                                            true,
                                            on,
                                            format!("{title} of {}", r.cells[0]),
                                        )
                                    });
                                    if cb.changed() {
                                        actions.push(Action::Set(r.key, k, parse::fmt_bool(on)));
                                    }
                                } else {
                                    let mut text = RichText::new(cell);
                                    if kind == ColKind::Fixed && !t.is_result() {
                                        text = text.color(weak);
                                    }
                                    let label = egui::Label::new(text).selectable(false).truncate();
                                    if c.numeric[k] {
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| ui.add(label),
                                        );
                                    } else {
                                        ui.add(label);
                                    }
                                }
                            });
                            if is_editing {
                                continue;
                            }
                            if resp.clicked() {
                                let (mods, now) = resp.ctx.input(|i| (i.modifiers, i.time));
                                actions.push(Action::Click(pos, mods));
                                // A second click on the same cell edits it (counted here
                                // as well, since an extra pass can make it a "triple").
                                let again = last_click.is_some_and(|(key, col, at)| {
                                    key == r.key && col == k && now - at < DOUBLE_CLICK
                                });
                                let double =
                                    again || resp.double_clicked() || resp.triple_clicked();
                                *last_click = (!double).then_some((r.key, k, now));
                                if double
                                    && !matches!(kind, ColKind::Fixed | ColKind::Bool)
                                    && !t.is_result()
                                {
                                    actions.push(Action::Edit(r.key, k));
                                }
                            }
                            if resp.secondary_clicked() && !selected {
                                actions.push(Action::Click(pos, Modifiers::NONE));
                            }
                            resp.context_menu(|ui| {
                                let editable = !t.is_result()
                                    && !matches!(kind, ColKind::Fixed | ColKind::Bool);
                                if editable && ui.button("Edit cell").clicked() {
                                    actions.push(Action::Edit(r.key, k));
                                }
                                if kind == ColKind::Choice && !t.is_result() {
                                    let options = choices(model, t, k);
                                    let title = columns(t)[k].title;
                                    ui.menu_button(format!("Set {title}"), |ui| {
                                        egui::ScrollArea::vertical().max_height(300.0).show(
                                            ui,
                                            |ui| {
                                                for o in options {
                                                    if ui.selectable_label(o == *cell, &o).clicked()
                                                    {
                                                        actions.push(Action::Set(r.key, k, o));
                                                    }
                                                }
                                            },
                                        );
                                    });
                                }
                                ui.separator();
                                if ui.button("Copy rows").clicked() {
                                    actions.push(Action::Copy);
                                }
                                if t.can_delete() && ui.button("Delete rows").clicked() {
                                    actions.push(Action::Delete);
                                }
                            });
                        }
                    });
                });
            });
        for a in actions {
            match a {
                Action::Click(pos, mods) => self.click(state, pos, mods),
                Action::Edit(key, col) => self.start_edit(key, col),
                Action::Set(key, col, text) => self.set_cell_now(state, key, col, &text),
                Action::Finish(how) => self.finish_edit(state, how),
                Action::Sort(k) => {
                    self.sort = match self.sort {
                        Some((c, true)) if c == k => Some((k, false)),
                        Some((c, false)) if c == k => None,
                        _ => Some((k, true)),
                    };
                    self.view_dirty = true;
                }
                Action::Copy => self.copy(&ui.ctx().clone(), state),
                Action::Delete => self.delete_selected(state),
            }
        }
        if self.view_dirty {
            self.compute_view(&state.selection);
        }
    }
}

/// Compares strings so that "J2" sorts before "J10".
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(p), Some(q)) if p.is_ascii_digit() && q.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(d) = x.peek().copied().filter(char::is_ascii_digit) {
                    na.push(d);
                    x.next();
                }
                let mut nb = String::new();
                while let Some(d) = y.peek().copied().filter(char::is_ascii_digit) {
                    nb.push(d);
                    y.next();
                }
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let o = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
            }
            (Some(p), Some(q)) => {
                if p != q {
                    return p.cmp(&q);
                }
                x.next();
                y.next();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::templates;

    #[test]
    fn natural_order() {
        let mut v = vec!["J10", "J2", "B1", "J1", "10", "9"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, vec!["9", "10", "B1", "J1", "J2", "J10"]);
    }

    /// 50 000 joints: building, filtering and sorting stay fast enough for a
    /// frame-by-frame UI (the rows are built once per model revision).
    #[test]
    fn large_table_rows_and_view() {
        let mut m = keystone_core::Model::new("big");
        for k in 0..50_000 {
            m.joints.insert(keystone_core::Joint::new(
                (k + 1).to_string(),
                [k as f64, (k % 7) as f64, 0.0],
            ));
        }
        let state = State::new(m);
        let mut ed = TableEditor {
            open: true,
            ..Default::default()
        };
        let t0 = std::time::Instant::now();
        let key = ed.cache_key(&state);
        ed.rebuild(&state, key);
        ed.compute_view(&state.selection);
        eprintln!("build: {:?}", t0.elapsed());
        assert_eq!(ed.view.len(), 50_000);
        ed.filter = "4999".into();
        ed.compute_view(&state.selection);
        assert!(
            ed.view.len() >= 11 && ed.view.len() < 100,
            "{}",
            ed.view.len()
        );
        ed.filter.clear();
        ed.sort = Some((2, false));
        ed.compute_view(&state.selection);
        eprintln!("filter + sort: {:?}", t0.elapsed());
        let first = ed.cache.as_ref().unwrap().rows[ed.view[0]].cells[2].clone();
        assert_eq!(first, "6");
        // Generous bound: debug builds of the whole pipeline.
        assert!(t0.elapsed().as_secs_f64() < 5.0);
    }

    #[test]
    fn selection_only_and_object_sync() {
        let m = templates::portal_frame_2d(2, 6.0, 2, 3.5);
        let mut state = State::new(m);
        let mut ed = TableEditor {
            open: true,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        ed.sync(&ctx, &mut state);
        let n = ed.view.len();
        assert_eq!(n, state.model.joints.len());
        // Clicking a row selects the joint.
        ed.click(&mut state, 1, Modifiers::NONE);
        let j = match ed.shown_keys()[1] {
            RowKey::Joint(j) => j,
            k => panic!("{k:?}"),
        };
        assert_eq!(state.selection.joints, BTreeSet::from([j]));
        // Shift-click extends to a range, Ctrl/Cmd-click toggles.
        ed.click(&mut state, 3, Modifiers::SHIFT);
        assert_eq!(state.selection.joints.len(), 3);
        ed.click(&mut state, 2, Modifiers::COMMAND);
        assert_eq!(state.selection.joints.len(), 2);
        // A selection made elsewhere scrolls to its first row.
        let last = state.model.joints.ids().last().unwrap();
        state.selection.clear();
        state.selection.joints.insert(last);
        ed.sync(&ctx, &mut state);
        assert_eq!(ed.scroll_to, Some(n - 1));
        ed.selection_only = true;
        ed.view_dirty = true;
        ed.sync(&ctx, &mut state);
        assert_eq!(ed.shown_keys(), vec![RowKey::Joint(last)]);
    }

    #[test]
    fn commit_is_one_undoable_edit() {
        let m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
        let mut state = State::new(m);
        let mut ed = TableEditor {
            open: true,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        ed.sync(&ctx, &mut state);
        let key = ed.shown_keys()[0];
        let RowKey::Joint(j) = key else { panic!() };
        let before = state.model.joints[j].position;
        assert_eq!(ed.commit(&mut state, key, 1, "1.25"), Ok(true));
        assert_eq!(state.model.joints[j].position[0], 1.25);
        assert!(state.status.starts_with("Edited Joints"));
        assert!(ed.commit(&mut state, key, 1, "x").is_err());
        assert_eq!(state.model.joints[j].position[0], 1.25);
        state.undo();
        assert_eq!(state.model.joints[j].position, before);
    }
}
