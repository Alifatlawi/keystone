//! Define › Materials window.

use super::*;

#[derive(Default)]
pub struct MaterialsDialog {
    pub open: bool,
    pub(crate) selected: Option<MaterialId>,
    pub(crate) draft: Option<Material>,
}

impl MaterialsDialog {
    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_none_or(|id| !state.model.materials.contains(id)) {
            self.selected = state.model.materials.first_id();
            self.draft = self.selected.map(|id| state.model.materials[id].clone());
        }
        let u = state.units();
        let mut open = true;
        crate::util::dialog(ctx, "Materials").open(&mut open).default_size([560.0, 380.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(160.0);
                    for (id, m) in state.model.materials.iter() {
                        if ui.selectable_label(self.selected == Some(id), &m.name).clicked() {
                            self.selected = Some(id);
                            self.draft = Some(m.clone());
                        }
                    }
                    ui.separator();
                    let mut add: Option<Material> = None;
                    if ui.button("Add steel").clicked() {
                        add = Some(Material::steel(state.model.materials.unique_name("STEEL"), 345.0e6, 450.0e6));
                    }
                    if ui.button("Add concrete").clicked() {
                        add = Some(Material::concrete(state.model.materials.unique_name("CONC"), 28.0e6));
                    }
                    if ui.button("Add aluminum").clicked() {
                        add = Some(Material::aluminum(state.model.materials.unique_name("ALUM")));
                    }
                    if let Some(m) = add {
                        let mut new_id = None;
                        let draft = m.clone();
                        state.edit("Added material", |model| new_id = Some(model.materials.insert(m)));
                        self.selected = new_id;
                        self.draft = Some(draft);
                    }
                    if let Some(id) = self.selected {
                        if ui.button("Delete").clicked() {
                            if state.model.material_in_use(id) {
                                state.status = "Material is used by a section and cannot be deleted".into();
                            } else {
                                state.edit("Deleted material", |m| {
                                    m.materials.remove(id);
                                });
                                self.selected = None;
                                self.draft = None;
                            }
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    let Some(d) = &mut self.draft else {
                        ui.label("Select a material.");
                        return;
                    };
                    egui::Grid::new("mat_edit").num_columns(2).show(ui, |ui| {
                        ui.label("Name");
                        ui.text_edit_singleline(&mut d.name);
                        ui.end_row();
                        ui.label("Type");
                        egui::ComboBox::from_id_salt("mat_kind").selected_text(d.kind.label()).show_ui(ui, |ui| {
                            for k in MaterialKind::ALL {
                                ui.selectable_value(&mut d.kind, k, k.label());
                            }
                        });
                        ui.end_row();
                        widgets::quantity_row(ui, "Modulus of elasticity E", &mut d.e, Quantity::Stress, &u);
                        ui.label("Poisson's ratio ν");
                        ui.add(egui::DragValue::new(&mut d.nu).range(-0.99..=0.499).speed(0.005));
                        ui.end_row();
                        ui.label("Shear modulus G");
                        ui.label(format!("{} {}", fmt_num(u.to_display(Quantity::Stress, d.shear_modulus())), u.label(Quantity::Stress)));
                        ui.end_row();
                        widgets::quantity_row(ui, "Thermal coefficient α", &mut d.alpha, Quantity::ThermalCoefficient, &u);
                        widgets::quantity_row(ui, "Weight per volume", &mut d.unit_weight, Quantity::UnitWeight, &u);
                        widgets::quantity_row(ui, "Mass per volume", &mut d.unit_mass, Quantity::MassDensity, &u);
                        match d.kind {
                            MaterialKind::Concrete => {
                                widgets::quantity_row(ui, "f'c", &mut d.fc, Quantity::Stress, &u);
                            }
                            _ => {
                                widgets::quantity_row(ui, "Fy", &mut d.fy, Quantity::Stress, &u);
                                widgets::quantity_row(ui, "Fu", &mut d.fu, Quantity::Stress, &u);
                            }
                        }
                    });
                    if let Err(e) = d.validate() {
                        ui.colored_label(ui.visuals().error_fg_color, e);
                    } else if ui.button("Apply").clicked() {
                        if let Some(id) = self.selected {
                            let mat = d.clone();
                            let clash = state.model.materials.find(&mat.name).is_some_and(|other| other != id);
                            if clash {
                                state.status = format!("A material named '{}' already exists", mat.name);
                            } else {
                                state.edit("Edited material", |m| m.materials[id] = mat);
                            }
                        }
                    }
                });
            });
        });
        self.open = open;
    }
}
