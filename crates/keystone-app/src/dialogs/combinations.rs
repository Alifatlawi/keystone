//! Define › Load combinations window. Code combinations come from the
//! combination wizard ("Combination wizard…", "Regenerate").

use super::*;

#[derive(Default)]
pub struct CombosDialog {
    pub open: bool,
    pub(crate) selected: Option<ComboId>,
    pub(crate) draft: Option<Combination>,
    /// Set by the "Combination wizard…" button; `Dialogs::show` opens the wizard.
    pub(crate) open_wizard: bool,
    /// A switch or close waiting for an answer about unapplied edits.
    unsaved: widgets::Unsaved<ComboId>,
}

impl CombosDialog {
    /// The working copy differs from the item in the model.
    fn dirty(&self, state: &State) -> bool {
        match (self.selected.and_then(|id| state.model.combos.get(id)), &self.draft) {
            (Some(s), Some(d)) => s != d,
            _ => false,
        }
    }

    /// Switches to `target` now, or asks first when there are unapplied edits.
    pub(crate) fn request(&mut self, target: widgets::Pending<ComboId>, state: &State) {
        if let Some(t) = self.unsaved.request(target, self.dirty(state)) {
            self.perform(t, state);
        }
    }

    fn perform(&mut self, target: widgets::Pending<ComboId>, state: &State) {
        self.unsaved.clear();
        match target {
            widgets::Pending::Select(id) => {
                self.selected = id;
                self.draft = id.and_then(|id| state.model.combos.get(id)).cloned();
            }
            widgets::Pending::Close => {
                self.open = false;
                // Reopening shows the model's values.
                self.draft = self.selected.and_then(|id| state.model.combos.get(id)).cloned();
            }
        }
    }

    /// Applies the working copy (one undo step); false when it cannot be.
    fn apply(&mut self, state: &mut State) -> bool {
        let (Some(id), Some(d)) = (self.selected, &self.draft) else { return true };
        let item = d.clone();
        if state.model.combos.find(&item.name).is_some_and(|o| o != id) {
            state.status = format!("A combination named '{}' already exists", item.name);
            return false;
        }
        if state.model.combos.get(id) != Some(&item) {
            state.edit("Edited combination", |m| m.combos[id] = item);
        }
        true
    }

    /// "… has changes that are not applied": the answer, inside the window.
    fn prompt(&mut self, ui: &mut Ui, state: &mut State) {
        let name = self.draft.as_ref().map(|d| d.name.clone()).unwrap_or_default();
        match self.unsaved.prompt(ui, &name) {
            Some((widgets::Answer::Apply, target)) => {
                if self.apply(state) {
                    self.perform(target, state);
                }
            }
            Some((widgets::Answer::Discard, target)) => self.perform(target, state),
            _ => {}
        }
    }

    /// OK, Apply, Cancel or the title-bar close.
    fn finish(&mut self, footer: Option<widgets::Footer>, open: bool, state: &mut State) {
        match footer {
            Some(widgets::Footer::Ok) => {
                if self.apply(state) {
                    self.perform(widgets::Pending::Close, state);
                }
            }
            Some(widgets::Footer::Apply) => {
                self.apply(state);
            }
            Some(widgets::Footer::Cancel) => self.perform(widgets::Pending::Close, state),
            None if !open => self.request(widgets::Pending::Close, state),
            None => {}
        }
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_none_or(|id| !state.model.combos.contains(id)) {
            self.selected = state.model.combos.first_id();
            self.draft = self.selected.map(|id| state.model.combos[id].clone());
            self.unsaved.clear();
        }
        let mut open = true;
        let mut footer = None;
        crate::util::dialog(ctx, "Load combinations").open(&mut open).default_size([600.0, 380.0]).show(ctx, |ui| {
            self.prompt(ui, state);
            widgets::window_body(ui, |ui| {
                let mut select = None;
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(170.0);
                        egui::ScrollArea::vertical().id_salt("combo_list").max_height(260.0).show(ui, |ui| {
                            for (id, c) in state.model.combos.iter() {
                                if ui.selectable_label(self.selected == Some(id), &c.name).clicked() && self.selected != Some(id) {
                                    select = Some(Some(id));
                                }
                            }
                        });
                        ui.separator();
                        if ui.button("Add combination").clicked() {
                            let c = Combination { name: state.model.combos.unique_name("COMB"), kind: ComboType::LinearAdd, items: Vec::new() };
                            let mut new_id = None;
                            state.edit("Added combination", |m| new_id = Some(m.combos.insert(c)));
                            select = Some(new_id);
                        }
                        if ui
                            .button("Combination wizard…")
                            .on_hover_text("Generates the EN 1990 or ASCE 7-22 combinations from the action categories of the load cases")
                            .clicked()
                        {
                            self.open_wizard = true;
                        }
                        if state.model.combination_settings.is_some()
                            && ui
                                .button("Regenerate")
                                .on_hover_text("Replaces the combinations the wizard made with those its saved settings give for the current load cases")
                                .clicked()
                        {
                            let mut applied = None;
                            state.edit("Regenerated combinations", |m| applied = keystone_loads::combinations::regenerate(m));
                            if let Some(a) = applied {
                                state.status = format!("Regenerated: {} combination(s) replaced by {}", a.removed, a.added);
                            }
                        }
                        if let Some(id) = self.selected {
                            if ui.button("Delete").clicked() {
                                state.edit("Deleted combination", |m| m.delete_combo(id));
                                self.selected = None;
                                self.draft = None;
                                self.unsaved.clear();
                            }
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        let Some(d) = &mut self.draft else {
                            ui.label("Select a combination.");
                            return;
                        };
                        let model = &state.model;
                        ui.horizontal(|ui| {
                            ui.label("Name");
                            ui.text_edit_singleline(&mut d.name);
                        });
                        ui.horizontal(|ui| {
                            ui.label("Type");
                            egui::ComboBox::from_id_salt("combo_type").selected_text(d.kind.label()).show_ui(ui, |ui| {
                                for t in ComboType::ALL {
                                    ui.selectable_value(&mut d.kind, t, t.label());
                                }
                            });
                        });
                        let sources: Vec<(ResultSource, String)> = model
                            .cases
                            .iter()
                            .filter(|(_, c)| c.is_combinable())
                            .map(|(id, c)| (ResultSource::Case(id), c.name.clone()))
                            .chain(
                                model
                                    .combos
                                    .iter()
                                    .filter(|(id, _)| Some(*id) != self.selected)
                                    .map(|(id, c)| (ResultSource::Combo(id), format!("{} (combo)", c.name))),
                            )
                            .collect();
                        let mut remove = None;
                        egui::Grid::new("combo_items").num_columns(3).show(ui, |ui| {
                            for (k, it) in d.items.iter_mut().enumerate() {
                                let label = sources.iter().find(|s| s.0 == it.source).map(|s| s.1.clone()).unwrap_or_else(|| "?".into());
                                egui::ComboBox::from_id_salt(("combo_src", k)).selected_text(label).width(170.0).show_ui(ui, |ui| {
                                    for (s, n) in &sources {
                                        ui.selectable_value(&mut it.source, *s, n);
                                    }
                                });
                                ui.add(egui::DragValue::new(&mut it.factor).speed(0.05));
                                if ui.small_button("x").clicked() {
                                    remove = Some(k);
                                }
                                ui.end_row();
                            }
                        });
                        if let Some(k) = remove {
                            d.items.remove(k);
                        }
                        if ui.button("Add item").clicked() {
                            if let Some((s, _)) = sources.first() {
                                d.items.push(ComboItem { source: *s, factor: 1.0 });
                            }
                        }
                    });
                });
                if let Some(id) = select {
                    self.request(widgets::Pending::Select(id), state);
                }
            });
            footer = widgets::edit_footer(ui, self.dirty(state), None);
        });
        self.finish(footer, open, state);
    }
}
