//! Table editor state: cached rows, selection sync, cell editing, copy and paste.

use super::*;

pub(crate) const ROW_HEIGHT: f32 = 20.0;
pub(crate) const HEADER_HEIGHT: f32 = 22.0;
/// Seconds between two clicks on a cell that start editing it.
pub(crate) const DOUBLE_CLICK: f64 = 0.4;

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

pub(crate) struct Cache {
    key: CacheKey,
    pub(crate) headers: Vec<String>,
    pub(crate) kinds: Vec<ColKind>,
    /// Right-aligned (numeric) columns.
    pub(crate) numeric: Vec<bool>,
    pub(crate) rows: Vec<Row>,
    index: HashMap<RowKey, usize>,
    /// Some row is about a joint, frame or area.
    has_obj: bool,
    /// Lower-case text of each row, built for the first text filter.
    haystack: Option<Vec<String>>,
}

/// Rows of a group or saved selection only (the table editor's object filter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectFilter {
    Group(GroupId),
    Saved(SelectionRuleId),
}

impl ObjectFilter {
    /// Menu text, or `None` when the group or saved selection is gone.
    pub fn label(self, m: &Model) -> Option<String> {
        match self {
            Self::Group(id) => m.groups.get(id).map(|g| format!("Group {}", g.name)),
            Self::Saved(id) => m.selection_rules.get(id).map(|r| format!("Selection {}", r.name)),
        }
    }
}

/// The object filter's objects with the filter and the model, results and
/// design revisions they were evaluated for.
type FilterObjects = ((Option<ObjectFilter>, u64, u64, u64), keystone_core::groups::ObjectSet);

pub(crate) struct Editing {
    pub(crate) key: RowKey,
    pub(crate) col: usize,
    pub(crate) text: String,
    pub(crate) error: Option<String>,
    /// Focus the text field (and select its text) on the next frame.
    pub(crate) focus: bool,
    pub(crate) select_all: bool,
}

pub(crate) struct Message {
    pub(crate) text: String,
    pub(crate) detail: String,
    pub(crate) error: bool,
}

/// How a cell edit ended.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Finish {
    Enter,
    Tab,
    Lost,
    Escape,
}

/// Something the user did while the table was drawn, handled afterwards.
pub(crate) enum Action {
    Click(usize, Modifiers),
    Edit(RowKey, usize),
    Set(RowKey, usize, String),
    Finish(Finish),
    Sort(usize),
    Copy,
    Delete,
    /// Turn the loads of a generator into ordinary loads.
    Disconnect(keystone_core::LoadOwner),
}

pub struct TableEditor {
    pub open: bool,
    /// Only the tab strip is shown.
    pub collapsed: bool,
    pub(crate) table: TableId,
    /// Last table shown in each category.
    pub(crate) remembered: HashMap<Category, TableId>,
    pub filter: String,
    pub selection_only: bool,
    /// Only rows about objects of a group or a saved (rule-based) selection.
    pub object_filter: Option<ObjectFilter>,
    /// The filter's objects, with what they were evaluated for.
    filter_objects: Option<FilterObjects>,
    /// Result tables list every output case instead of the one shown.
    pub all_cases: bool,
    pub(crate) sort: Option<(usize, bool)>,
    pub(crate) cache: Option<Cache>,
    pub(crate) view: Vec<usize>,
    pub(crate) view_dirty: bool,
    filter_seen: String,
    /// Selected rows of tables whose rows are not joints, frames or areas.
    pub(crate) local_sel: BTreeSet<RowKey>,
    anchor: Option<RowKey>,
    pub(crate) editing: Option<Editing>,
    /// The model selection as last seen (changes elsewhere scroll the table).
    seen_selection: Selection,
    pub(crate) scroll_to: Option<usize>,
    scroll_to_key: Option<RowKey>,
    /// Last click on a cell (row, column, time), for double-clicks.
    pub(crate) last_click: Option<(RowKey, usize, f64)>,
    pub(crate) message: Option<Message>,
    /// The user last pressed inside the editor (copy and paste go to the table).
    pub(crate) active: bool,
    pub(crate) rect: Rect,
    /// Table sets, export to Excel/CSV and the import preview.
    pub(crate) exchange: super::exchange_ui::TableExchange,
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
            object_filter: None,
            filter_objects: None,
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
            exchange: Default::default(),
        }
    }
}

pub(crate) fn shortcut_key() -> &'static str {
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

    pub(crate) fn syncs_objects(&self, c: &Cache) -> bool {
        self.table.rows_are_objects() || (self.table.is_result() && c.has_obj)
    }

    fn row_selected(&self, c: &Cache, row: &Row, sel: &Selection) -> bool {
        if self.syncs_objects(c) {
            row.obj.is_some_and(|o| o.is_selected(sel))
        } else {
            self.local_sel.contains(&row.key)
        }
    }

    pub(crate) fn set_message(&mut self, text: impl Into<String>, detail: impl Into<String>, error: bool) {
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
            TableId::Result(ResultTable::BaseReactions) => {
                let (h, rows) = results::base_reactions(state, &units, key.source);
                let kinds = vec![ColKind::Fixed; h.len()];
                (h, kinds, rows)
            }
            TableId::Result(rt @ (ResultTable::SectionCuts | ResultTable::StoreyResults | ResultTable::StoreyProperties | ResultTable::ResultLines)) => {
                let (h, rows) = results::post(state, &units, rt);
                let kinds = vec![ColKind::Fixed; h.len()];
                (h, kinds, rows)
            }
            TableId::Result(rt) => match &state.results {
                Some(r) => {
                    let (h, rows) = results::build_with(&state.model, r, &units, rt, key.source, state.display.reactions_local);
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

    pub(crate) fn compute_view(&mut self, sel: &Selection) {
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
        let filter = self.object_filter.and(self.filter_objects.as_ref()).map(|f| &f.1);
        let has_obj = c.has_obj;
        let mut view: Vec<usize> = (0..c.rows.len())
            .filter(|&i| {
                let r = &c.rows[i];
                let in_sel = || match r.obj {
                    Some(o) => o.is_selected(sel),
                    None => !syncs && local.contains(&r.key),
                };
                let in_filter = || match (filter, r.obj) {
                    (None, _) => true,
                    (Some(set), Some(ObjRef::Joint(j))) => set.joints.contains(&j),
                    (Some(set), Some(ObjRef::Frame(f))) => set.frames.contains(&f),
                    (Some(set), Some(ObjRef::Area(a))) => set.areas.contains(&a),
                    (Some(set), Some(ObjRef::Opening(o))) => set.openings.contains(&o),
                    // Tables not about objects are not filtered.
                    (Some(_), None) => !has_obj,
                };
                (!self.selection_only || in_sel())
                    && in_filter()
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
    pub(crate) fn sync(&mut self, ctx: &egui::Context, state: &mut State) {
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
        if self.object_filter.is_some_and(|f| f.label(&state.model).is_none()) {
            self.object_filter = None;
        }
        let fkey = (self.object_filter, state.model_rev, state.results_rev, state.design.rev);
        if self.filter_objects.as_ref().is_none_or(|f| f.0 != fkey) {
            let mut set = match self.object_filter {
                None => Default::default(),
                Some(ObjectFilter::Group(id)) => state.model.group_objects(id),
                Some(ObjectFilter::Saved(id)) => state.session.saved_selection_objects(id),
            };
            set.frames = set.frames_with_sets(&state.model);
            self.filter_objects = Some((fkey, set));
            self.view_dirty = true;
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

    pub(crate) fn click(&mut self, state: &mut State, pos: usize, mods: Modifiers) {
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

    pub(crate) fn start_edit(&mut self, key: RowKey, col: usize) {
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
        state.edit_table(t, &desc, |m| put(m, key, new));
        Ok(true)
    }

    pub(crate) fn finish_edit(&mut self, state: &mut State, how: Finish) {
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

    pub(crate) fn set_cell_now(&mut self, state: &mut State, key: RowKey, col: usize, text: &str) {
        if let Err(e) = self.commit(state, key, col, text) {
            state.status = format!("Not applied: {e}");
            self.set_message(format!("Not applied: {e}"), "", true);
        }
    }

    /// True if some row may be selected (cheap; no scan of the rows).
    pub(crate) fn any_selected(&self, state: &State) -> bool {
        let sel = &state.selection;
        match self.table {
            TableId::Joints => !sel.joints.is_empty(),
            TableId::Frames => !sel.frames.is_empty(),
            TableId::Areas => !sel.areas.is_empty(),
            TableId::Openings => !sel.openings.is_empty(),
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
        // Named objects carry their ID, so rows renamed in a spreadsheet
        // and pasted back update their objects.
        if self.table.has_ids() {
            let headers: Vec<String> = std::iter::once(paste::ID_HEADER.to_string()).chain(c.headers.iter().cloned()).collect();
            let rows: Vec<Vec<String>> = rows
                .iter()
                .map(|r| std::iter::once(r.key.stable_id().map_or(String::new(), |id| id.to_string())).chain(r.cells.iter().cloned()).collect())
                .collect();
            return (parse::to_tsv(&headers, rows.iter().map(Vec::as_slice)), rows.len());
        }
        (
            parse::to_tsv(&c.headers, rows.iter().map(|r| r.cells.as_slice())),
            rows.len(),
        )
    }

    pub(crate) fn copy(&mut self, ctx: &egui::Context, state: &State) {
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
            state.edit_table(t, &summary, |m| keys = paste::apply(m, ops));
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

    pub(crate) fn add_row(&mut self, state: &mut State) {
        let t = self.table;
        let objs = rows_to_add(
            &Ctx::new(&state.model),
            t,
            &state.selection.to_edit(),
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
                state.edit_table(t, &format!("Added {n} row(s) to {}", t.title()), |m| {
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

    pub(crate) fn delete_selected(&mut self, state: &mut State) {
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
            state.edit_table(t, &format!("Deleted {n} row(s) from {}", t.title()), |m| {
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

    #[test]
    fn floor_load_area_edits_redistribute_and_disconnect_is_one_step() {
        use keystone_core::*;
        let mut m = templates::space_frame(1, 6.0, 1, 5.0, 1, 3.5);
        m.frame_loads.retain(|_| false);
        let p = m.add_pattern("FLOOR", PatternType::Live, 0.0);
        let js: Vec<JointId> = [[0.0, 0.0], [6.0, 0.0], [6.0, 5.0], [0.0, 5.0]].iter().map(|q| m.joint_at([q[0], q[1], 3.5], 1e-9).unwrap()).collect();
        let la = m.add_load_area(js, Distribution::TwoWay, vec![LoadAreaLoad::uniform(p, 3e3, LoadDirection::Gravity)]);
        keystone_loads::area_to_frame::update(&mut m);
        let total = |m: &Model| -> f64 {
            m.frame_loads
                .iter()
                .map(|l| match l.relative_kind(m.frame_length(l.frame)) {
                    FrameLoadKind::Distributed { start, end, value_start, value_end, .. } => 0.5 * (value_start + value_end) * (end - start) * m.frame_length(l.frame),
                    _ => 0.0,
                })
                .sum()
        };
        assert!((total(&m) - 90e3).abs() < 1e-6);
        let mut state = State::new(m);
        let mut ed = TableEditor { open: true, ..Default::default() };
        ed.set_table(TableId::LoadAreas);
        let ctx = egui::Context::default();
        ed.sync(&ctx, &mut state);
        let key = RowKey::LoadArea(la);
        assert_eq!(ed.commit(&mut state, key, 4, "FLOOR 5"), Ok(true));
        assert!((total(&state.model) - 150e3).abs() < 1e-6, "redistributed in the same step: {}", total(&state.model));
        state.undo();
        assert!((total(&state.model) - 90e3).abs() < 1e-6);
        // Disconnecting: the loads stay as ordinary loads, the area goes; one undo step.
        state.disconnect_generated(&[LoadOwner::LoadArea(la)]);
        assert!(state.model.load_areas.is_empty());
        assert!(state.model.frame_loads.iter().all(|l| l.generated.is_none()));
        assert!((total(&state.model) - 90e3).abs() < 1e-6);
        assert!(state.status.starts_with("Disconnected"), "{}", state.status);
        state.undo();
        assert_eq!(state.model.load_areas.len(), 1);
        assert!(state.model.frame_loads.iter().all(|l| l.generated.is_some()));
    }
}
