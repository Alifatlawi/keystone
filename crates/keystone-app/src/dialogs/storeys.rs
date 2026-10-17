//! Define › Storeys (floors)… window: the floor table (name, height,
//! elevation, similar to, diaphragm; height and elevation drive each
//! other), applied as one undo step that moves the model with its levels;
//! inserting and deleting storeys (each one undo step, with a choice of
//! what happens to the objects); copying a storey to others; and
//! generating the storeys from a typical floor stack, the grid, the
//! diaphragms, the joint elevations or a list of elevations.

use super::floor_stack::FloorStackInput;
use super::*;
use keystone_core::edit::{InnerJoints, InsertMode};
use keystone_core::model::storeys::{self, StoreySource, stack};

/// Where the Generate button takes the levels from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SourcePick {
    #[default]
    GridZ,
    Diaphragms,
    JointElevations,
    Elevations,
}

impl SourcePick {
    const ALL: [SourcePick; 4] = [Self::GridZ, Self::Diaphragms, Self::JointElevations, Self::Elevations];

    fn label(self) -> &'static str {
        match self {
            Self::GridZ => "Z grid lines",
            Self::Diaphragms => "Diaphragm levels",
            Self::JointElevations => "Joint elevations",
            Self::Elevations => "Elevations",
        }
    }
}

/// An insertion or deletion waiting for confirmation.
#[derive(Debug, Clone, PartialEq)]
pub enum Pending {
    /// Insert storeys above floor level `level` (0 = the base).
    Insert {
        level: usize,
        /// Heights (display units, [`stack::parse_heights`]).
        heights: String,
        /// Names, separated by commas.
        names: String,
        keep_heights: bool,
        /// Storey (index from the bottom) copied into the new ones.
        copy_from: Option<usize>,
    },
    /// Delete storey `k` (index from the bottom).
    Delete { k: usize, keep_objects: bool },
}

pub struct StoreysDialog {
    pub open: bool,
    /// The storeys being edited, bottom up.
    pub draft: Vec<Storey>,
    /// Elevation of the base (bottom of the lowest storey) in the draft.
    pub draft_base: f64,
    loaded: bool,
    /// Applying moves the model with the levels (else only the levels change).
    pub move_model: bool,
    /// Where joints inside a storey whose height changes go.
    pub inner: InnerJoints,
    pub pending: Option<Pending>,
    /// Copy storey: source and targets (indices from the bottom).
    pub copy_from: usize,
    pub copy_to: std::collections::BTreeSet<usize>,
    pub source: SourcePick,
    /// Elevations typed for [`SourcePick::Elevations`] (display units).
    pub elevations: String,
    /// Base elevation for generating (`None`: the lowest supported joint).
    pub base: Option<f64>,
    /// The typical floor stack generator.
    pub stack: FloorStackInput,
    /// Notes of the last generation.
    notes: Vec<String>,
    error: Option<String>,
    /// Open the copy section on the next frame (Edit › Copy storey to storeys…).
    copy_requested: bool,
    /// A close waiting for an answer about unapplied edits.
    unsaved: widgets::Unsaved<()>,
}

impl Default for StoreysDialog {
    fn default() -> Self {
        Self {
            open: false,
            draft: Vec::new(),
            draft_base: 0.0,
            loaded: false,
            move_model: true,
            inner: InnerJoints::Proportional,
            pending: None,
            copy_from: 0,
            copy_to: Default::default(),
            source: SourcePick::GridZ,
            elevations: String::new(),
            base: None,
            stack: FloorStackInput::uniform(4, 3.5),
            notes: Vec::new(),
            error: None,
            copy_requested: false,
            unsaved: widgets::Unsaved::default(),
        }
    }
}

fn model_rows(model: &Model) -> (Vec<Storey>, f64) {
    let rows: Vec<Storey> = model.storeys_bottom_up().into_iter().map(|(_, s)| s.clone()).collect();
    (rows, model.storey_base().unwrap_or(0.0))
}

impl StoreysDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.loaded = false;
        self.pending = None;
        self.notes.clear();
        self.error = None;
    }

    /// Opens the window at its "Copy a storey" section.
    pub fn open_copy(&mut self) {
        self.open();
        self.copy_requested = true;
    }

    /// True when the draft differs from the model's storeys.
    pub fn dirty(&self, model: &Model) -> bool {
        let (rows, base) = model_rows(model);
        rows != self.draft || (!rows.is_empty() && base != self.draft_base)
    }

    /// Fills the draft from `source` (not applied yet).
    pub fn generate(&mut self, state: &State) {
        let u = state.units();
        let source = match self.source {
            SourcePick::GridZ => StoreySource::GridZ,
            SourcePick::Diaphragms => StoreySource::Diaphragms,
            SourcePick::JointElevations => StoreySource::JointElevations,
            SourcePick::Elevations => match widgets::parse_list(&self.elevations, Quantity::Length, &u) {
                Ok(v) => StoreySource::Elevations(v),
                Err(e) => {
                    self.error = Some(e);
                    return;
                }
            },
        };
        match storeys::generate(&state.model, &source, self.base) {
            Ok(g) => {
                self.draft = g.storeys;
                self.draft_base = g.base;
                self.notes = g.notes;
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Fills the draft from the typical floor stack (not applied yet).
    pub fn use_stack(&mut self, state: &State) {
        let u = state.units();
        match self.stack.stack(&u) {
            Ok(s) => {
                let names = self.stack.level_names(&u);
                self.draft = s.storeys(&names);
                self.draft_base = s.base();
                self.notes = vec![format!("{} storeys from the floor stack; Apply to use them.", self.draft.len())];
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Applies the draft (one undo step); false when refused.
    pub fn apply(&mut self, state: &mut State) -> bool {
        let r = state.session.apply_floor_table(self.draft.clone(), self.draft_base, self.inner, self.move_model);
        let ok = r.is_ok();
        state.apply(r);
        if ok {
            self.loaded = false;
            self.error = None;
        }
        ok
    }

    fn close(&mut self) {
        self.open = false;
        self.loaded = false;
        self.unsaved.clear();
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if !self.loaded {
            (self.draft, self.draft_base) = model_rows(&state.model);
            self.loaded = true;
        }
        let mut open = true;
        let mut footer = None;
        let mut answer = None;
        crate::util::dialog(ctx, "Storeys (floors)").open(&mut open).default_width(640.0).show(ctx, |ui| {
            answer = self.unsaved.prompt(ui, "Storeys").map(|a| a.0);
            widgets::window_body(ui, |ui| {
            ui.label(
                RichText::new(
                    "The floors of the building, top first. A storey is named after the floor at its top. Changing a height moves every floor above it, \
                     and with \"Move the model\" the joints, the Z grid lines and everything else on those floors move too (one undo step). \
                     Storeys also give the storey results, the seismic and wind levels, the drift check and the plan views by floor.",
                )
                .weak(),
            );
            ui.separator();
            self.table_ui(ui, state);
            if let Some(p) = self.pending.clone() {
                ui.separator();
                self.pending_ui(ui, state, p);
            }
            ui.separator();
            egui::ScrollArea::vertical().id_salt("storeys_more").max_height(320.0).show(ui, |ui| {
                egui::CollapsingHeader::new("Generate storeys").id_salt("storeys_generate").default_open(state.model.storeys.is_empty()).show(ui, |ui| {
                    self.generate_ui(ui, state);
                });
                if !state.model.storeys.is_empty() {
                    let open = std::mem::take(&mut self.copy_requested).then_some(true);
                    egui::CollapsingHeader::new("Copy a storey to other storeys").id_salt("storeys_copy").open(open).show(ui, |ui| {
                        self.copy_ui(ui, state);
                    });
                }
            });
            });
            footer = widgets::edit_footer(ui, self.dirty(&state.model), None);
        });
        match (answer, footer) {
            (Some(widgets::Answer::Apply), _) | (_, Some(widgets::Footer::Ok)) => {
                if !self.dirty(&state.model) || self.apply(state) {
                    self.close();
                }
            }
            (Some(widgets::Answer::Discard), _) | (_, Some(widgets::Footer::Cancel)) => self.close(),
            (_, Some(widgets::Footer::Apply)) => {
                self.apply(state);
            }
            _ if !open && self.unsaved.request(widgets::Pending::Close, self.dirty(&state.model)).is_some() => self.close(),
            _ => {}
        }
    }

    fn table_ui(&mut self, ui: &mut Ui, state: &mut State) {
        let u = state.units();
        let len = u.label(Quantity::Length);
        let dirty = self.dirty(&state.model);
        let structural = !dirty && !state.model.storeys.is_empty();
        let mut action: Option<Pending> = None;
        // Names of the storeys that can be masters (not similar to another).
        let masters: Vec<String> = self.draft.iter().filter(|s| s.similar_to.is_none()).map(|s| s.name.clone()).collect();
        let mut renamed: Option<(String, String)> = None;
        egui::ScrollArea::vertical().id_salt("storeys_table").max_height(340.0).show(ui, |ui| {
        egui::Grid::new("storeys_grid").num_columns(7).striped(true).show(ui, |ui| {
            ui.strong("Storey");
            ui.strong(format!("Height ({len})"));
            ui.strong(format!("Elevation ({len})"));
            ui.strong("Similar to");
            ui.strong("Diaphragm");
            ui.label("");
            ui.label("");
            ui.end_row();
            let n = self.draft.len();
            for k in (0..n).rev() {
                let below = if k == 0 { self.draft_base } else { self.draft[k - 1].elevation };
                let old_name = self.draft[k].name.clone();
                if ui.add_sized([110.0, 18.0], egui::TextEdit::singleline(&mut self.draft[k].name)).changed() {
                    renamed = Some((old_name, self.draft[k].name.clone()));
                }
                // Height: the floors above move with it.
                let mut h = self.draft[k].elevation - below;
                if widgets::quantity(ui, &mut h, Quantity::Length, &u).on_hover_text("Changing the height moves every floor above").changed() {
                    let d = h - (self.draft[k].elevation - below);
                    for s in self.draft[k..].iter_mut() {
                        s.elevation += d;
                    }
                }
                // Elevation: only this floor moves (the storeys below and above change height).
                widgets::quantity(ui, &mut self.draft[k].elevation, Quantity::Length, &u).on_hover_text("Moves only this floor: the storey below and the one above change height");
                let mut sim = self.draft[k].similar_to.clone();
                let others_follow = self.draft.iter().any(|s| s.similar_to.as_deref() == Some(self.draft[k].name.as_str()));
                if others_follow {
                    ui.label(RichText::new("Master").strong()).on_hover_text("Other storeys are similar to this one");
                } else {
                    egui::ComboBox::from_id_salt(("storey_similar", k)).width(90.0).selected_text(sim.as_deref().unwrap_or("None")).show_ui(ui, |ui| {
                        ui.selectable_value(&mut sim, None, "None");
                        for m in masters.iter().filter(|m| **m != self.draft[k].name) {
                            ui.selectable_value(&mut sim, Some(m.clone()), m);
                        }
                    });
                    self.draft[k].similar_to = sim;
                }
                let mut d = self.draft[k].diaphragm;
                egui::ComboBox::from_id_salt(("storey_diaphragm", k))
                    .width(80.0)
                    .selected_text(d.and_then(|d| state.model.diaphragms.get(d)).map_or("None", |x| x.name.as_str()))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut d, None, "None");
                        for (id, x) in state.model.diaphragms.iter() {
                            ui.selectable_value(&mut d, Some(id), &x.name);
                        }
                    });
                self.draft[k].diaphragm = d;
                let tip_off = "Apply or reset the table first";
                if ui
                    .add_enabled(structural, egui::Button::new("Insert above").small())
                    .on_hover_text(format!("Insert storeys above {}", self.draft[k].name))
                    .on_disabled_hover_text(tip_off)
                    .clicked()
                {
                    action = Some(self.insert_pending(k + 1));
                }
                if ui.add_enabled(structural, egui::Button::new("Delete").small()).on_hover_text(format!("Delete storey {}", self.draft[k].name)).on_disabled_hover_text(tip_off).clicked() {
                    action = Some(Pending::Delete { k, keep_objects: false });
                }
                ui.end_row();
            }
            if n > 0 {
                ui.label(RichText::new("Base").strong()).on_hover_text("The bottom of the lowest storey");
                ui.label("—");
                let old = self.draft_base;
                if widgets::quantity(ui, &mut self.draft_base, Quantity::Length, &u).on_hover_text("Moves the whole building up or down").changed() {
                    let d = self.draft_base - old;
                    for s in self.draft.iter_mut() {
                        s.elevation += d;
                    }
                }
                ui.label("");
                ui.label("");
                if ui.add_enabled(structural, egui::Button::new("Insert above").small()).on_hover_text("Insert storeys on the base").on_disabled_hover_text("Apply or reset the table first").clicked() {
                    action = Some(self.insert_pending(0));
                }
                ui.label("");
                ui.end_row();
            }
        });
        });
        if let Some((old, new)) = renamed {
            for s in self.draft.iter_mut() {
                if s.similar_to.as_deref() == Some(old.as_str()) {
                    s.similar_to = Some(new.clone());
                }
            }
        }
        if self.draft.is_empty() {
            ui.label(RichText::new("No storeys yet: generate them below (from a typical floor stack, the Z grid lines, …).").weak());
        }
        if let Some(a) = action {
            self.pending = Some(a);
        }
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.move_model, "Move the model with the floor levels")
                .on_hover_text("Off: only the storeys and the Z grid lines on their levels change; joints stay where they are");
            ui.add_enabled_ui(self.move_model, |ui| {
                ui.label("Joints inside a storey:");
                egui::ComboBox::from_id_salt("storeys_inner").selected_text(self.inner.label()).show_ui(ui, |ui| {
                    for i in InnerJoints::ALL {
                        ui.selectable_value(&mut self.inner, i, i.label());
                    }
                });
            });
        });
        ui.horizontal(|ui| {
            if ui.add_enabled(dirty, egui::Button::new("Reset")).on_hover_text("Back to the model's storeys").clicked() {
                self.loaded = false;
                self.error = None;
            }
            if !self.draft.is_empty() && ui.button("Default names").on_hover_text("Base, B1…, Ground, Level 1…, Roof (Apply to keep)").clicked() {
                let levels: Vec<f64> = std::iter::once(self.draft_base).chain(self.draft.iter().map(|s| s.elevation)).collect();
                let names = stack::default_names_for_levels(&levels, 1e-6);
                let old: Vec<String> = self.draft.iter().map(|s| s.name.clone()).collect();
                for (k, s) in self.draft.iter_mut().enumerate() {
                    s.name = names[k + 1].clone();
                }
                for s in self.draft.iter_mut() {
                    if let Some(m) = &s.similar_to {
                        if let Some(i) = old.iter().position(|o| o == m) {
                            s.similar_to = Some(names[i + 1].clone());
                        }
                    }
                }
            }
            if !state.model.storeys.is_empty()
                && ui
                    .add_enabled(!dirty, egui::Button::new("Name the Z grid lines"))
                    .on_hover_text("Label the Z grid line of every floor level with its storey's name; the labels then move with the levels and follow renamed storeys")
                    .on_disabled_hover_text("Apply or reset the table first")
                    .clicked()
            {
                let r = state.session.label_level_lines();
                if matches!(r, Ok(None)) {
                    state.status = "The Z grid lines carry the storey names already".into();
                }
                state.apply(r);
            }
            if !state.model.storeys.is_empty() && ui.button("Delete all").on_hover_text("Remove the storeys (the objects stay)").clicked() {
                let r = state.session.set_storeys(Vec::new());
                state.apply(r);
                self.loaded = false;
            }
        });
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
    }

    /// A first unused storey name.
    fn free_name(&self, taken: &[String]) -> String {
        (1..).map(|n| format!("Storey {n}")).find(|c| self.draft.iter().all(|s| &s.name != c) && !taken.contains(c)).unwrap()
    }

    fn insert_pending(&self, level: usize) -> Pending {
        // Height of the storey below (or above, on the base) as the default.
        let k = level.saturating_sub(1).min(self.draft.len().saturating_sub(1));
        let below = if k == 0 { self.draft_base } else { self.draft[k - 1].elevation };
        let h = self.draft.get(k).map_or(3.0, |s| s.elevation - below);
        Pending::Insert {
            level,
            heights: fmt_num(h),
            names: self.free_name(&[]),
            keep_heights: true,
            copy_from: (!self.draft.is_empty()).then_some(k),
        }
    }

    fn level_name(&self, level: usize) -> String {
        if level == 0 { "the base".into() } else { self.draft.get(level - 1).map_or(String::new(), |s| s.name.clone()) }
    }

    fn pending_ui(&mut self, ui: &mut Ui, state: &mut State, p: Pending) {
        let u = state.units();
        let len = u.label(Quantity::Length);
        let f = |v: f64| fmt_num(u.to_display(Quantity::Length, v));
        let mut p = p;
        let mut done = false;
        let mut cancel = false;
        match &mut p {
            Pending::Insert { level, heights, names, keep_heights, copy_from } => {
                let at = if *level == 0 { self.draft_base } else { self.draft[*level - 1].elevation };
                ui.strong(format!("Insert storeys above {} (Z = {} {len})", self.level_name(*level), f(at)));
                egui::Grid::new("storey_insert").num_columns(2).show(ui, |ui| {
                    ui.label(format!("Heights ({len})"));
                    ui.add(egui::TextEdit::singleline(heights).desired_width(160.0)).on_hover_text("One height per new storey, from the bottom up; 2x3.2 is two storeys of 3.2");
                    ui.end_row();
                    ui.label("Names");
                    ui.add(egui::TextEdit::singleline(names).desired_width(220.0)).on_hover_text("Separated by commas, from the bottom up");
                    ui.end_row();
                });
                let top = *level == self.draft.len();
                ui.radio_value(keep_heights, true, "Move the floors above up (keep the storey heights)");
                ui.add_enabled_ui(!top, |ui| {
                    ui.radio_value(keep_heights, false, "Split the storey above at this height (keep the elevations; nothing moves)");
                });
                if top {
                    *keep_heights = true;
                }
                ui.add_enabled_ui(*keep_heights, |ui| {
                    ui.horizontal(|ui| {
                        let mut copy = copy_from.is_some();
                        ui.checkbox(&mut copy, "Copy the frames and areas of storey");
                        if copy && copy_from.is_none() {
                            *copy_from = Some(level.saturating_sub(1));
                        }
                        if !copy {
                            *copy_from = None;
                        }
                        if let Some(c) = copy_from {
                            egui::ComboBox::from_id_salt("storey_insert_copy").selected_text(self.draft.get(*c).map_or("", |s| s.name.as_str())).show_ui(ui, |ui| {
                                for (i, s) in self.draft.iter().enumerate() {
                                    ui.selectable_value(c, i, &s.name);
                                }
                            });
                            ui.label("into the new storeys");
                        }
                    });
                });
                ui.horizontal(|ui| {
                    if ui.button("Insert").clicked() {
                        let parsed = stack::parse_heights(heights).map(|v| v.into_iter().map(|h| u.from_display(Quantity::Length, h)).collect::<Vec<f64>>());
                        let mut list: Vec<String> = names.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                        match parsed {
                            Ok(hs) if !hs.is_empty() => {
                                while list.len() < hs.len() {
                                    let n = self.free_name(&list);
                                    list.push(n);
                                }
                                list.truncate(hs.len());
                                let mode = if *keep_heights { InsertMode::KeepHeights } else { InsertMode::KeepElevations };
                                let copy = if *keep_heights { *copy_from } else { None };
                                let r = state.session.insert_floors(*level, &hs, &list, mode, copy);
                                match r {
                                    Ok(c) => {
                                        state.apply(Ok(c));
                                        state.fit_requested = true;
                                        done = true;
                                    }
                                    Err(e) => self.error = Some(e.to_string()),
                                }
                            }
                            Ok(_) => self.error = Some("Enter the height of the new storey".into()),
                            Err(e) => self.error = Some(e),
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            }
            Pending::Delete { k, keep_objects } => {
                let Some(s) = self.draft.get(*k).cloned() else {
                    self.pending = None;
                    return;
                };
                ui.strong(format!("Delete storey {} (Z = {} .. {} {len})", s.name, f(s.elevation - s.height), f(s.elevation)));
                ui.radio_value(keep_objects, false, format!("With its objects: its floor and the columns below go, and everything above moves down {} {len}", f(s.height)));
                let above = self.draft.get(*k + 1).map_or("nothing".to_string(), |a| a.name.clone());
                ui.radio_value(keep_objects, true, format!("Keep the objects: only the level goes ({above} then reaches down to the floor below)"));
                ui.horizontal(|ui| {
                    if ui.button("Delete storey").clicked() {
                        match state.session.delete_floor(*k, *keep_objects) {
                            Ok(c) => {
                                state.apply(Ok(c));
                                done = true;
                            }
                            Err(e) => self.error = Some(e.to_string()),
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            }
        }
        if done || cancel {
            self.pending = None;
            self.loaded = false;
            if cancel {
                self.error = None;
            }
        } else {
            self.pending = Some(p);
        }
    }

    fn generate_ui(&mut self, ui: &mut Ui, state: &mut State) {
        let u = state.units();
        let len = u.label(Quantity::Length);
        ui.label(RichText::new("Fills the table above; Apply makes them the model's storeys.").weak().small());
        ui.strong("From the model");
        ui.horizontal(|ui| {
            ui.label("Generate from");
            egui::ComboBox::from_id_salt("storey_source").selected_text(self.source.label()).show_ui(ui, |ui| {
                for s in SourcePick::ALL {
                    ui.selectable_value(&mut self.source, s, s.label());
                }
            });
            if self.source == SourcePick::Elevations {
                ui.add(egui::TextEdit::singleline(&mut self.elevations).desired_width(160.0).hint_text(format!("e.g. 3.5, 7, 10.5 ({len})")));
            }
        });
        ui.horizontal(|ui| {
            let mut given = self.base.is_some();
            if ui.checkbox(&mut given, "Base elevation").on_hover_text("Off: the lowest supported joint").changed() {
                self.base = given.then(|| keystone_core::model::storeys::levels::lowest_support(&state.model).unwrap_or(0.0));
            }
            if let Some(b) = &mut self.base {
                widgets::quantity(ui, b, Quantity::Length, &u);
            } else {
                ui.label(RichText::new("lowest supported joint").weak());
            }
            if ui.button("Generate").on_hover_text("Replace the table above (Apply keeps it)").clicked() {
                self.generate(state);
            }
        });
        for n in &self.notes {
            ui.label(RichText::new(n).weak().small());
        }
        ui.separator();
        ui.strong("From a typical floor stack");
        let _ = self.stack.ui(ui, &u, "storeys_stack");
        if ui.button("Use these storeys").on_hover_text("Replace the table above with the floor stack").clicked() {
            self.use_stack(state);
        }
    }

    fn copy_ui(&mut self, ui: &mut Ui, state: &mut State) {
        let rows = model_rows(&state.model).0;
        if rows.is_empty() {
            return;
        }
        self.copy_from = self.copy_from.min(rows.len() - 1);
        self.copy_to.retain(|&k| k < rows.len());
        ui.label(RichText::new("Copies the frames and areas of a storey (its floor and the columns below) with their loads, stretched to each target storey's height. Members that exist already are not copied twice.").weak().small());
        ui.horizontal(|ui| {
            ui.label("Copy");
            egui::ComboBox::from_id_salt("copy_storey_from").selected_text(&rows[self.copy_from].name).show_ui(ui, |ui| {
                for (i, s) in rows.iter().enumerate() {
                    ui.selectable_value(&mut self.copy_from, i, &s.name);
                }
            });
            ui.label("to");
            if ui.small_button("Similar").on_hover_text("The storeys similar to it").clicked() {
                self.copy_to = storeys::similar_group(&rows, self.copy_from).into_iter().collect();
            }
            if ui.small_button("All above").clicked() {
                self.copy_to = (self.copy_from + 1..rows.len()).collect();
            }
            if ui.small_button("None").clicked() {
                self.copy_to.clear();
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (i, s) in rows.iter().enumerate().rev() {
                if i == self.copy_from {
                    continue;
                }
                let mut on = self.copy_to.contains(&i);
                if ui.checkbox(&mut on, &s.name).changed() {
                    if on {
                        self.copy_to.insert(i);
                    } else {
                        self.copy_to.remove(&i);
                    }
                }
            }
        });
        if ui.add_enabled(!self.copy_to.is_empty(), egui::Button::new("Copy storey")).clicked() {
            let to: Vec<usize> = self.copy_to.iter().copied().collect();
            let r = state.session.copy_floor(self.copy_from, &to);
            state.apply(r);
        }
    }
}
