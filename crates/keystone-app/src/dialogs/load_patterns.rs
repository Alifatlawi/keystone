//! Define › Load patterns window.

use super::*;

#[derive(Default)]
pub struct PatternsDialog {
    pub open: bool,
    draft: Vec<(Option<PatternId>, LoadPattern)>,
    loaded: bool,
    auto_case: bool,
}

impl PatternsDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.loaded = false;
        self.auto_case = true;
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if !self.loaded {
            self.draft = state.model.patterns.iter().map(|(id, p)| (Some(id), p.clone())).collect();
            self.loaded = true;
        }
        let mut open = true;
        crate::util::dialog(ctx, "Load patterns").open(&mut open).default_width(480.0).show(ctx, |ui| {
            let mut remove = None;
            egui::Grid::new("patterns").num_columns(4).striped(true).show(ui, |ui| {
                ui.strong("Name");
                ui.strong("Type");
                ui.strong("Self-weight ×");
                ui.label("");
                ui.end_row();
                for (k, (id, p)) in self.draft.iter_mut().enumerate() {
                    ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(110.0));
                    egui::ComboBox::from_id_salt(("pat_type", k)).selected_text(p.kind.label()).show_ui(ui, |ui| {
                        for t in PatternType::ALL {
                            ui.selectable_value(&mut p.kind, t, t.label());
                        }
                    });
                    ui.add(egui::DragValue::new(&mut p.self_weight).speed(0.05));
                    if ui.small_button("x").clicked() {
                        remove = Some(k);
                    }
                    if id.is_some_and(|id| state.model.seismic.as_ref().is_some_and(|s| s.is_generated_pattern(id))) {
                        ui.label(RichText::new("generated").small().weak()).on_hover_text("Seismic loads: regenerate them in Define › Seismic loads…");
                    }
                    if id.is_some_and(|id| state.model.wind.as_ref().is_some_and(|w| w.is_generated_pattern(id))) {
                        ui.label(RichText::new("generated").small().weak()).on_hover_text("Wind loads: regenerate them in Define › Wind loads…");
                    }
                    ui.end_row();
                }
            });
            if let Some(k) = remove {
                self.draft.remove(k);
            }
            ui.horizontal(|ui| {
                if ui.button("Add pattern").clicked() {
                    let n = self.draft.len() + 1;
                    self.draft.push((None, LoadPattern { name: format!("PAT{n}"), kind: PatternType::Other, self_weight: 0.0, notional: None }));
                }
                ui.checkbox(&mut self.auto_case, "Create a load case for new patterns");
            });
            let names: std::collections::BTreeSet<&str> = self.draft.iter().map(|(_, p)| p.name.as_str()).collect();
            if names.len() != self.draft.len() || self.draft.iter().any(|(_, p)| p.name.trim().is_empty()) {
                ui.colored_label(ui.visuals().error_fg_color, "Pattern names must be unique and non-empty");
            } else if ui.button("Apply").clicked() {
                let draft = self.draft.clone();
                let auto_case = self.auto_case;
                state.edit("Edited load patterns", |m| {
                    let keep: Vec<PatternId> = draft.iter().filter_map(|(id, _)| *id).collect();
                    let removed: Vec<PatternId> = m.patterns.ids().filter(|id| !keep.contains(id)).collect();
                    for id in removed {
                        m.delete_pattern(id);
                    }
                    for (id, p) in draft {
                        match id {
                            Some(id) => m.patterns[id] = p,
                            None if auto_case => {
                                m.add_pattern_with_case(&p.name, p.kind, p.self_weight);
                            }
                            None => {
                                m.patterns.insert(p);
                            }
                        }
                    }
                });
                self.loaded = false;
            }
        });
        self.open = open;
    }
}
