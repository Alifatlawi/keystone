//! Define › Shell sections window.

use super::*;

#[derive(Default)]
pub struct ShellSectionsDialog {
    pub open: bool,
    pub(crate) selected: Option<ShellSectionId>,
    pub(crate) draft: Option<ShellSection>,
    /// A switch or close waiting for an answer about unapplied edits.
    unsaved: widgets::Unsaved<ShellSectionId>,
}

impl ShellSectionsDialog {
    /// The working copy differs from the section in the model.
    fn dirty(&self, state: &State) -> bool {
        match (self.selected.and_then(|id| state.model.shell_sections.get(id)), &self.draft) {
            (Some(s), Some(d)) => s != d,
            _ => false,
        }
    }

    /// Switches to `target` now, or asks first when there are unapplied edits.
    pub(crate) fn request(&mut self, target: widgets::Pending<ShellSectionId>, state: &State) {
        if let Some(t) = self.unsaved.request(target, self.dirty(state)) {
            self.perform(t, state);
        }
    }

    fn perform(&mut self, target: widgets::Pending<ShellSectionId>, state: &State) {
        self.unsaved.clear();
        match target {
            widgets::Pending::Select(id) => {
                self.selected = id;
                self.draft = id.and_then(|id| state.model.shell_sections.get(id)).cloned();
            }
            widgets::Pending::Close => {
                self.open = false;
                self.draft = self.selected.and_then(|id| state.model.shell_sections.get(id)).cloned();
            }
        }
    }

    fn error(d: &ShellSection) -> Option<&'static str> {
        if d.thickness <= 0.0 {
            Some("Thickness must be positive")
        } else if d.name.trim().is_empty() {
            Some("Name must not be empty")
        } else if d.ribs.is_some_and(|r| r.validate(d.thickness).is_err()) {
            Some("Check the rib dimensions")
        } else {
            None
        }
    }

    /// Applies the working copy (one undo step); false when it cannot be.
    fn apply(&mut self, state: &mut State) -> bool {
        let (Some(id), Some(d)) = (self.selected, &self.draft) else { return true };
        if let Some(e) = Self::error(d) {
            state.status = e.into();
            return false;
        }
        let sec = d.clone();
        if state.model.shell_sections.find(&sec.name).is_some_and(|o| o != id) {
            state.status = format!("A shell section named '{}' already exists", sec.name);
            return false;
        }
        if state.model.shell_sections.get(id) != Some(&sec) {
            state.edit("Edited shell section", |m| m.shell_sections[id] = sec);
        }
        true
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_none_or(|id| !state.model.shell_sections.contains(id)) {
            self.selected = state.model.shell_sections.first_id();
            self.draft = self.selected.map(|id| state.model.shell_sections[id].clone());
            self.unsaved.clear();
        }
        let u = state.units();
        let mut open = true;
        let mut footer = None;
        crate::util::dialog(ctx, "Shell sections").open(&mut open).default_size([560.0, 340.0]).show(ctx, |ui| {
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
            widgets::window_body(ui, |ui| {
                let mut select = None;
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(160.0);
                        egui::ScrollArea::vertical().id_salt("shell_list").max_height(240.0).show(ui, |ui| {
                            for (id, s) in state.model.shell_sections.iter() {
                                let n = state.model.areas.values().filter(|a| a.section == id).count();
                                if ui.selectable_label(self.selected == Some(id), format!("{}  ({n})", s.name)).clicked() && self.selected != Some(id) {
                                    select = Some(Some(id));
                                }
                            }
                        });
                        ui.separator();
                        if ui.button("Add section").clicked() {
                            let mat = state
                                .model
                                .materials
                                .iter()
                                .find(|(_, m)| m.kind == MaterialKind::Concrete)
                                .map(|(id, _)| id)
                                .or_else(|| state.model.materials.first_id());
                            if let Some(mat) = mat {
                                let s = ShellSection::new(state.model.shell_sections.unique_name("SLAB"), mat, ShellKind::Shell, 0.2);
                                let mut new_id = None;
                                state.edit("Added shell section", |m| new_id = Some(m.shell_sections.insert(s)));
                                select = Some(new_id);
                                if state.active_shell_section.is_none() {
                                    state.active_shell_section = new_id;
                                }
                            } else {
                                state.status = "Define a material first".into();
                            }
                        }
                        if let Some(id) = self.selected {
                            if ui.button("Copy").clicked() {
                                let mut s = state.model.shell_sections[id].clone();
                                s.name = state.model.shell_sections.unique_name(&s.name);
                                let mut new_id = None;
                                state.edit("Copied shell section", |m| new_id = Some(m.shell_sections.insert(s)));
                                select = Some(new_id);
                            }
                            if ui.button("Delete").clicked() {
                                if state.model.shell_section_in_use(id) {
                                    state.status = "Shell section is assigned to areas and cannot be deleted".into();
                                } else {
                                    state.edit("Deleted shell section", |m| {
                                        m.shell_sections.remove(id);
                                    });
                                    self.selected = None;
                                    self.draft = None;
                                    self.unsaved.clear();
                                }
                            }
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        let Some(d) = &mut self.draft else {
                            ui.label("No shell sections. Add one to draw areas.");
                            return;
                        };
                        egui::Grid::new("shell_edit").num_columns(2).show(ui, |ui| {
                            ui.label("Name");
                            ui.text_edit_singleline(&mut d.name);
                            ui.end_row();
                            ui.label("Material");
                            let mut mat = Some(d.material);
                            widgets::pick(ui, "shell_mat", &mut mat, &state.model.materials);
                            if let Some(m) = mat {
                                d.material = m;
                            }
                            ui.end_row();
                            ui.label("Type");
                            egui::ComboBox::from_id_salt("shell_kind").selected_text(d.kind.label()).show_ui(ui, |ui| {
                                for k in ShellKind::ALL {
                                    ui.selectable_value(&mut d.kind, k, k.label());
                                }
                            });
                            ui.end_row();
                            shell_ribs::type_row(ui, d);
                            ui.label(if d.ribs.is_some() { "Topping thickness" } else { "Thickness" });
                            ui.horizontal(|ui| {
                                widgets::quantity(ui, &mut d.thickness, Quantity::SectionDimension, &u);
                                // Common thicknesses in the working units (mm or whole inches).
                                egui::ComboBox::from_id_salt("shell_thickness_preset").selected_text("Common").width(70.0).show_ui(ui, |ui| {
                                    for t in keystone_core::properties::presets::thickness_presets(u.is_metric()) {
                                        if ui.selectable_label((d.thickness - t).abs() < 1e-9, u.format_with_unit(Quantity::SectionDimension, t)).clicked() {
                                            d.thickness = t;
                                        }
                                    }
                                });
                            });
                            ui.end_row();
                            shell_ribs::rib_rows(ui, d, &u);
                            ui.label("Membrane stiffness ×");
                            ui.add_enabled(d.kind.membrane(), egui::DragValue::new(&mut d.membrane_modifier).range(0.0..=100.0).speed(0.01));
                            ui.end_row();
                            ui.label("Bending stiffness ×");
                            ui.add_enabled(d.kind.plate(), egui::DragValue::new(&mut d.bending_modifier).range(0.0..=100.0).speed(0.01));
                            ui.end_row();
                            ui.label("Cracked stiffness");
                            let mut preset = None;
                            egui::ComboBox::from_id_salt("shell_cracked_preset").selected_text(cracked_label(d)).width(260.0).show_ui(ui, |ui| {
                                if ui.selectable_label(d.membrane_modifier == 1.0 && d.bending_modifier == 1.0, "Uncracked (1.0)").clicked() {
                                    d.membrane_modifier = 1.0;
                                    d.bending_modifier = 1.0;
                                }
                                for p in StiffnessPreset::for_areas() {
                                    if ui.selectable_label(false, p.label()).on_hover_text(p.note()).clicked() {
                                        preset = Some(p);
                                    }
                                }
                            });
                            if let Some((mem, bend)) = preset.and_then(StiffnessPreset::shell_section_factors) {
                                d.membrane_modifier = mem;
                                d.bending_modifier = bend;
                            }
                            ui.end_row();
                        });
                        if let Some(p) = matching_preset(d) {
                            ui.label(RichText::new(p.note()).small().weak());
                        }
                        let note = match d.kind {
                            ShellKind::Shell => "Membrane and plate bending behaviour.",
                            ShellKind::Membrane => "In-plane behaviour only (walls, diaphragm slabs).",
                            ShellKind::Plate => "Out-of-plane bending only.",
                        };
                        ui.label(RichText::new(note).weak());
                        if let Some(mat) = state.model.materials.get(d.material) {
                            let w = d.weight_per_area(mat);
                            ui.label(format!("Self-weight: {}", u.format_with_unit(Quantity::Pressure, w)));
                        }
                        shell_ribs::summary(ui, d, state.model.materials.get(d.material), &u);
                    });
                });
                if let Some(id) = select {
                    self.request(widgets::Pending::Select(id), state);
                }
            });
            let error = self.draft.as_ref().and_then(Self::error);
            footer = widgets::edit_footer(ui, self.dirty(state), error);
        });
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
}

/// The cracked-stiffness preset whose factors the section has, if any.
fn matching_preset(d: &ShellSection) -> Option<StiffnessPreset> {
    StiffnessPreset::for_areas().find(|p| p.shell_section_factors() == Some((d.membrane_modifier, d.bending_modifier)))
}

/// What the cracked-stiffness box shows: the preset, "Uncracked" or "User factors".
fn cracked_label(d: &ShellSection) -> String {
    match matching_preset(d) {
        Some(p) => p.label().to_string(),
        None if d.membrane_modifier == 1.0 && d.bending_modifier == 1.0 => "Uncracked (1.0)".into(),
        None => "User factors".into(),
    }
}
