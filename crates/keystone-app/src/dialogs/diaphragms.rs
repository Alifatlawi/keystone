//! Define › Diaphragms window.

use super::*;

#[derive(Default)]
pub struct DiaphragmsDialog {
    pub open: bool,
    draft: Vec<(Option<DiaphragmId>, Diaphragm)>,
    loaded: bool,
}

impl DiaphragmsDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.loaded = false;
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if !self.loaded {
            self.draft = state.model.diaphragms.iter().map(|(id, d)| (Some(id), d.clone())).collect();
            self.loaded = true;
        }
        let mut open = true;
        crate::util::dialog(ctx, "Diaphragms").open(&mut open).default_width(360.0).show(ctx, |ui| {
            ui.label(RichText::new("Rigid in-plane (XY) constraints. Assign joints in the inspector.").weak());
            let mut remove = None;
            egui::Grid::new("diaphragms").num_columns(3).striped(true).show(ui, |ui| {
                ui.strong("Name");
                ui.strong("Joints");
                ui.label("");
                ui.end_row();
                for (k, (id, d)) in self.draft.iter_mut().enumerate() {
                    ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(140.0));
                    let n = id.map(|id| state.model.joints.values().filter(|j| j.diaphragm == Some(id)).count()).unwrap_or(0);
                    ui.label(n.to_string());
                    if ui.small_button("x").on_hover_text("Delete (its joints are released)").clicked() {
                        remove = Some(k);
                    }
                    ui.end_row();
                }
            });
            if let Some(k) = remove {
                self.draft.remove(k);
            }
            if ui.button("Add diaphragm").clicked() {
                let name = (1..).map(|n| format!("D{n}")).find(|c| self.draft.iter().all(|(_, d)| &d.name != c)).unwrap();
                self.draft.push((None, Diaphragm { name }));
            }
            let names: std::collections::BTreeSet<&str> = self.draft.iter().map(|(_, d)| d.name.as_str()).collect();
            if names.len() != self.draft.len() || self.draft.iter().any(|(_, d)| d.name.trim().is_empty()) {
                ui.colored_label(ui.visuals().error_fg_color, "Diaphragm names must be unique and non-empty");
            } else if ui.button("Apply").clicked() {
                let draft = self.draft.clone();
                state.edit("Edited diaphragms", |m| {
                    let keep: Vec<DiaphragmId> = draft.iter().filter_map(|(id, _)| *id).collect();
                    let removed: Vec<DiaphragmId> = m.diaphragms.ids().filter(|id| !keep.contains(id)).collect();
                    for id in removed {
                        m.delete_diaphragm(id);
                    }
                    for (id, d) in draft {
                        match id {
                            Some(id) => m.diaphragms[id] = d,
                            None => {
                                m.diaphragms.insert(d);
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
