//! Define › Load combinations window.

use super::*;

#[derive(Default)]
pub struct CombosDialog {
    pub open: bool,
    pub(crate) selected: Option<ComboId>,
    pub(crate) draft: Option<Combination>,
}

/// Basic strength combinations for the dead/live patterns present in the model.
fn generate_combos(model: &mut Model, eurocode: bool) {
    let case_of = |m: &Model, kinds: &[PatternType]| -> Vec<CaseId> {
        m.cases
            .iter()
            .filter(|(_, c)| match &c.kind {
                LoadCaseKind::LinearStatic { loads, .. } => {
                    loads.len() == 1 && m.patterns.get(loads[0].pattern).is_some_and(|p| kinds.contains(&p.kind))
                }
                _ => false,
            })
            .map(|(id, _)| id)
            .collect()
    };
    let dead = case_of(model, &[PatternType::Dead, PatternType::SuperDead]);
    let live = case_of(model, &[PatternType::Live, PatternType::RoofLive, PatternType::Snow]);
    if dead.is_empty() {
        return;
    }
    let items = |cases: &[CaseId], f: f64| cases.iter().map(|&c| (ResultSource::Case(c), f)).collect::<Vec<_>>();
    let (a, b, (gd, gl)) = if eurocode { ("EC 1.35G", "EC 1.35G+1.5Q", (1.35, 1.5)) } else { ("1.4D", "1.2D+1.6L", (1.2, 1.6)) };
    let first = if eurocode { 1.35 } else { 1.4 };
    let n1 = model.combos.unique_name(a);
    let c1 = model.add_combo(&n1, ComboType::LinearAdd, &items(&dead, first));
    let mut env = vec![(ResultSource::Combo(c1), 1.0)];
    if !live.is_empty() {
        let mut it = items(&dead, gd);
        it.extend(items(&live, gl));
        let n2 = model.combos.unique_name(b);
        env.push((ResultSource::Combo(model.add_combo(&n2, ComboType::LinearAdd, &it)), 1.0));
    }
    let name = model.combos.unique_name(if eurocode { "EC ENVELOPE" } else { "ENVELOPE" });
    model.add_combo(&name, ComboType::Envelope, &env);
}

impl CombosDialog {
    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_none_or(|id| !state.model.combos.contains(id)) {
            self.selected = state.model.combos.first_id();
            self.draft = self.selected.map(|id| state.model.combos[id].clone());
        }
        let mut open = true;
        crate::util::dialog(ctx, "Load combinations").open(&mut open).default_size([600.0, 380.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(170.0);
                    egui::ScrollArea::vertical().id_salt("combo_list").max_height(260.0).show(ui, |ui| {
                        for (id, c) in state.model.combos.iter() {
                            if ui.selectable_label(self.selected == Some(id), &c.name).clicked() {
                                self.selected = Some(id);
                                self.draft = Some(c.clone());
                            }
                        }
                    });
                    ui.separator();
                    if ui.button("Add combination").clicked() {
                        let c = Combination { name: state.model.combos.unique_name("COMB"), kind: ComboType::LinearAdd, items: Vec::new() };
                        let draft = c.clone();
                        let mut new_id = None;
                        state.edit("Added combination", |m| new_id = Some(m.combos.insert(c)));
                        self.selected = new_id;
                        self.draft = Some(draft);
                    }
                    if ui.button("Add basic US combos").on_hover_text("1.4D, 1.2D+1.6L and their envelope").clicked() {
                        state.edit("Added combinations", |m| generate_combos(m, false));
                    }
                    if ui.button("Add basic Eurocode combos").on_hover_text("1.35G, 1.35G+1.5Q and their envelope").clicked() {
                        state.edit("Added combinations", |m| generate_combos(m, true));
                    }
                    if let Some(id) = self.selected {
                        if ui.button("Delete").clicked() {
                            state.edit("Deleted combination", |m| m.delete_combo(id));
                            self.selected = None;
                            self.draft = None;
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
                    if ui.button("Apply").clicked() {
                        if let Some(id) = self.selected {
                            let c = d.clone();
                            if state.model.combos.find(&c.name).is_some_and(|o| o != id) {
                                state.status = format!("A combination named '{}' already exists", c.name);
                            } else {
                                state.edit("Edited combination", |m| m.combos[id] = c);
                            }
                        }
                    }
                });
            });
        });
        self.open = open;
    }
}
