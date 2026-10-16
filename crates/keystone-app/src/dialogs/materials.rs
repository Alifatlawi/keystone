//! Define › Materials window: the model's materials, added from the material
//! library (by region, type, standard and grade) or defined by the user. A
//! library material shows its standard and source and which of its values
//! were changed from the library's. Strengths and moduli are entered in MPa
//! (ksi and psi with US units), weights in kN/m³ (pcf) and masses in kg/m³
//! (lb/ft³), whatever the model's force unit. Edits that are not applied are
//! never dropped silently: switching material or closing asks first.

use super::material_library::{self, MaterialLibraryWindow, us_units};
use super::*;
use keystone_library::materials::{self, GradeEntry, MaterialLibrary, PSI, StarterSet};

/// What to do once unapplied edits are resolved.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pending {
    Select(Option<MaterialId>),
    Close,
}

#[derive(Default)]
pub struct MaterialsDialog {
    pub open: bool,
    pub(crate) selected: Option<MaterialId>,
    pub(crate) draft: Option<Material>,
    /// The "Add materials from library" window.
    pub library: MaterialLibraryWindow,
    /// A switch or close waiting for Apply / Discard of unapplied edits.
    pending: Option<Pending>,
}

/// A new user-defined material of the given type. Concrete, steel and rebar
/// start from the values of the region's usual grade (with SI units the
/// Eurocode C30/37, S355 and B500B: Ecm, 25 kN/m³, E 210 GPa; with US units
/// 4000 psi, A992 and A615 Grade 60), without the grade data: the user
/// edits them freely.
fn custom(kind: MaterialKind, state: &State) -> Material {
    let names = &state.model.materials;
    let set = if us_units(&state.units()) { StarterSet::UsCustomary } else { StarterSet::Eurocode };
    let [conc, steel, rebar] = set.ids().map(|id| MaterialLibrary::built_in().get(id).map(|e| e.to_material(false)));
    let typical = |m: Option<Material>, base: &str, fallback: Material| {
        let mut m = m.unwrap_or(fallback);
        m.grade = None;
        m.name = names.unique_name(base);
        m
    };
    match kind {
        MaterialKind::Steel => typical(steel, "STEEL", Material::steel("", 345.0e6, 450.0e6)),
        MaterialKind::Concrete => typical(conc, "CONC", Material::concrete("", 28.0e6)),
        MaterialKind::Rebar => typical(rebar, "REBAR", Material { kind, ..Material::steel("", 420.0e6, 620.0e6) }),
        MaterialKind::Aluminum => Material::aluminum(names.unique_name("ALUM")),
        MaterialKind::Other => Material { kind, fy: 0.0, fu: 0.0, ..Material::steel(names.unique_name("MAT"), 0.0, 0.0) },
    }
}

/// Strength labels in the notation of the material's code: EN and BS grades
/// fck / fyk, fu; others (ACI, AISC, user materials) f'c / Fy, Fu.
fn strength_labels(d: &Material) -> (&'static str, &'static str, &'static str) {
    let en = d.grade.as_ref().is_some_and(|g| g.standard.starts_with("EN ") || g.standard.starts_with("BS "));
    match (en, d.kind) {
        (true, MaterialKind::Rebar) => ("fck (cylinder)", "fyk", "ftk = k·fyk"),
        (true, _) => ("fck (cylinder)", "fy", "fu"),
        (false, _) if d.grade.is_some() => ("f'c (cylinder)", "Fy", "Fu"),
        (false, _) => ("f'c / fck (cylinder)", "Fy", "Fu"),
    }
}

/// Unit of a material value in this window: (factor to SI, label).
fn stress_unit(kind: MaterialKind, u: &UnitSystem, modulus: bool) -> (f64, &'static str) {
    match (us_units(u), kind == MaterialKind::Concrete && !modulus) {
        (false, _) => (1.0e6, "MPa"),
        (true, true) => (PSI, "psi"),
        (true, false) => (1.0e3 * PSI, "ksi"),
    }
}

fn weight_unit(u: &UnitSystem) -> (f64, &'static str) {
    if us_units(u) { (157.087_464_6, "pcf") } else { (1.0e3, "kN/m³") }
}

fn mass_unit(u: &UnitSystem) -> (f64, &'static str) {
    if us_units(u) { (16.018_463_37, "lb/ft³") } else { (1.0, "kg/m³") }
}

/// Label, then a value entered in `unit` (factor to SI, suffix); one grid row.
fn value_row(ui: &mut Ui, label: &str, v: &mut f64, (factor, suffix): (f64, &str)) {
    ui.label(label);
    let mut d = *v / factor;
    let speed = (d.abs() * 0.01).max(1e-3);
    if widgets::formula_value(ui, &mut d, &format!(" {suffix}"), speed).changed() {
        *v = d * factor;
    }
    ui.end_row();
}

impl MaterialsDialog {
    /// The draft differs from the selected material in the model.
    fn dirty(&self, state: &State) -> bool {
        match (self.selected.and_then(|id| state.model.materials.get(id)), &self.draft) {
            (Some(m), Some(d)) => m != d,
            _ => false,
        }
    }

    /// Switches to `target` now, or asks first when there are unapplied edits.
    fn request(&mut self, target: Pending, state: &State) {
        if self.dirty(state) {
            self.pending = Some(target);
        } else {
            self.perform(target, state);
        }
    }

    fn perform(&mut self, target: Pending, state: &State) {
        self.pending = None;
        match target {
            Pending::Select(id) => {
                self.selected = id;
                self.draft = id.and_then(|id| state.model.materials.get(id)).cloned();
            }
            Pending::Close => {
                self.open = false;
                // Reopening shows the model's values.
                self.draft = self.selected.and_then(|id| state.model.materials.get(id)).cloned();
            }
        }
    }

    /// Commits the draft; false when its name clashes or it is invalid.
    fn apply(&mut self, state: &mut State) -> bool {
        let (Some(id), Some(d)) = (self.selected, &self.draft) else { return true };
        if let Err(e) = d.validate() {
            state.status = e;
            return false;
        }
        let mat = d.clone();
        if state.model.materials.find(&mat.name).is_some_and(|other| other != id) {
            state.status = format!("A material named '{}' already exists", mat.name);
            return false;
        }
        if state.model.materials.get(id) != Some(&mat) {
            let what = format!("Edited material {}", mat.name);
            state.edit(&what, |m| m.materials[id] = mat);
        }
        true
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if let Some(id) = self.library.show(ctx, state) {
            self.open = true;
            self.request(Pending::Select(Some(id)), state);
        }
        if !self.open {
            return;
        }
        if self.selected.is_none_or(|id| !state.model.materials.contains(id)) {
            self.selected = state.model.materials.first_id();
            self.draft = self.selected.map(|id| state.model.materials[id].clone());
            self.pending = None;
        }
        let u = state.units();
        let mut open = true;
        crate::util::dialog(ctx, "Materials").open(&mut open).default_size([680.0, 460.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(190.0);
                    self.list(ui, state);
                });
                ui.separator();
                ui.vertical(|ui| {
                    self.pending_prompt(ui, state);
                    self.editor(ui, state, &u);
                });
            });
        });
        if !open {
            self.request(Pending::Close, state);
        }
    }

    /// "Apply / Discard / Keep editing" when a switch or close waits.
    fn pending_prompt(&mut self, ui: &mut Ui, state: &mut State) {
        let Some(target) = self.pending else { return };
        let name = self.draft.as_ref().map(|d| d.name.clone()).unwrap_or_default();
        let mut choice = None;
        egui::Frame::group(ui.style()).fill(ui.visuals().faint_bg_color).show(ui, |ui| {
            ui.colored_label(ui.visuals().warn_fg_color, format!("'{name}' has changes that are not applied."));
            ui.horizontal(|ui| {
                if ui.button("Apply changes").clicked() {
                    choice = Some(0);
                }
                if ui.button("Discard changes").clicked() {
                    choice = Some(1);
                }
                if ui.button("Keep editing").clicked() {
                    choice = Some(2);
                }
            });
        });
        match choice {
            Some(0) => {
                if self.apply(state) {
                    self.perform(target, state);
                } else {
                    self.pending = None;
                }
            }
            Some(1) => self.perform(target, state),
            Some(2) => self.pending = None,
            _ => {}
        }
    }

    fn list(&mut self, ui: &mut Ui, state: &mut State) {
        let mut select = None;
        egui::ScrollArea::vertical().id_salt("mat_list").max_height(260.0).show(ui, |ui| {
            for (id, m) in state.model.materials.iter() {
                let text = format!("{}  ·  {}", m.name, m.kind.label());
                if ui.selectable_label(self.selected == Some(id), text).clicked() && self.selected != Some(id) {
                    select = Some(id);
                }
            }
        });
        if let Some(id) = select {
            self.request(Pending::Select(Some(id)), state);
        }
        ui.separator();
        if ui.button("Add from library…").on_hover_text("Concrete classes, reinforcing and structural steel grades by standard").clicked() {
            self.library.open(state);
        }
        let mut add: Option<Material> = None;
        ui.menu_button("Add custom", |ui| {
            for k in MaterialKind::ALL {
                if ui.button(k.label()).clicked() {
                    add = Some(custom(k, state));
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text("A material with typical values that you enter yourself");
        if let Some(id) = self.selected {
            if ui.button("Copy").clicked() {
                let mut m = state.model.materials[id].clone();
                m.name = materials::fresh_name(&state.model, &m.name);
                add = Some(m);
            }
        }
        if let Some(m) = add {
            let mut new_id = None;
            let what = format!("Added material {}", m.name);
            state.edit(&what, |model| new_id = Some(model.materials.insert(m)));
            self.request(Pending::Select(new_id), state);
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
                    self.pending = None;
                }
            }
        }
    }

    fn editor(&mut self, ui: &mut Ui, state: &mut State, u: &UnitSystem) {
        let dirty = self.dirty(state);
        let Some(d) = &mut self.draft else {
            ui.label("Select a material.");
            return;
        };
        grade_banner(ui, d, u);
        egui::Grid::new("mat_edit").num_columns(2).show(ui, |ui| {
            let label = ui.label("Name");
            ui.text_edit_singleline(&mut d.name).labelled_by(label.id);
            ui.end_row();
            // Type a grade name (S355, C30/37, A992 …) to take its library values.
            if let Some(e) = name_match(d) {
                ui.label("");
                if ui
                    .button(format!("Use library grade {} ({})", e.material.name, e.standard_edition()))
                    .on_hover_text("Take the grade's values and code data from the material library")
                    .clicked()
                {
                    let name = d.name.clone();
                    *d = e.to_material(false);
                    d.name = name;
                }
                ui.end_row();
            }
            ui.label("Type");
            egui::ComboBox::from_id_salt("mat_kind").selected_text(d.kind.label()).show_ui(ui, |ui| {
                for k in MaterialKind::ALL {
                    ui.selectable_value(&mut d.kind, k, k.label());
                }
            });
            ui.end_row();
            value_row(ui, "Modulus of elasticity E", &mut d.e, stress_unit(d.kind, u, true));
            ui.label("Poisson's ratio ν");
            ui.add(egui::DragValue::new(&mut d.nu).range(-0.99..=0.499).speed(0.005));
            ui.end_row();
            ui.label("Shear modulus G");
            let (f, s) = stress_unit(d.kind, u, true);
            ui.label(format!("{} {s}", fmt_num(d.shear_modulus() / f)));
            ui.end_row();
            widgets::quantity_row(ui, "Thermal coefficient α", &mut d.alpha, Quantity::ThermalCoefficient, u);
            value_row(ui, "Weight per volume γ", &mut d.unit_weight, weight_unit(u));
            value_row(ui, "Mass per volume ρ", &mut d.unit_mass, mass_unit(u));
            let (fc, fy, fu) = strength_labels(d);
            match d.kind {
                MaterialKind::Concrete => {
                    value_row(ui, fc, &mut d.fc, stress_unit(d.kind, u, false));
                }
                _ => {
                    value_row(ui, fy, &mut d.fy, stress_unit(d.kind, u, false));
                    value_row(ui, fu, &mut d.fu, stress_unit(d.kind, u, false));
                }
            }
        });
        code_data(ui, d, u);
        let invalid = d.validate().err();
        if let Some(e) = &invalid {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        ui.horizontal(|ui| {
            if ui.add_enabled(invalid.is_none() && dirty, egui::Button::new("Apply")).clicked() {
                self.apply(state);
            }
            if ui.add_enabled(dirty, egui::Button::new("Revert")).on_hover_text("Back to the values in the model").clicked() {
                self.draft = self.selected.and_then(|id| state.model.materials.get(id)).cloned();
                self.pending = None;
            }
            if dirty {
                ui.weak("Changes not applied yet");
            }
        });
    }
}

/// The library grade whose name the user typed (case and spaces ignored) for
/// a material that has no grade data yet; the first in table order when
/// several grades share the name.
fn name_match(d: &Material) -> Option<&'static GradeEntry> {
    if d.grade.is_some() {
        return None;
    }
    let key = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    let typed = key(&d.name);
    if typed.len() < 2 {
        return None;
    }
    MaterialLibrary::built_in().entries.iter().find(|e| key(&e.material.name) == typed || key(&e.grade) == typed)
}

/// Where the material comes from: its library grade and source, the values
/// changed from the library's (with a button to restore them), or a note
/// that the user defined it.
fn grade_banner(ui: &mut Ui, d: &mut Material, u: &UnitSystem) {
    let Some(g) = &d.grade else {
        ui.weak("User-defined material (not from the library).");
        ui.add_space(4.0);
        return;
    };
    let lib = MaterialLibrary::built_in();
    let entry = lib.entry_of(d);
    let mut restore = false;
    let mut detach = false;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_width(380.0);
        ui.label(RichText::new(format!("{}  ·  {}", g.grade, g.standard)).strong());
        if !g.source.is_empty() {
            ui.weak(format!("Source: {}", g.source));
        }
        match entry {
            Some(e) => {
                let changed = materials::changes(d, e);
                if changed.is_empty() {
                    ui.weak(format!("Library values ({})", e.status.label()));
                } else {
                    let list: Vec<String> = changed
                        .iter()
                        .map(|c| format!("{} = {} (library {})", c.field, value_text(c.field, c.current, d.kind, u), value_text(c.field, c.library, d.kind, u)))
                        .collect();
                    ui.colored_label(ui.visuals().warn_fg_color, format!("Changed from the library: {}", list.join("; ")));
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!changed.is_empty(), egui::Button::new("Restore library values").small()).clicked() {
                        restore = true;
                    }
                    if ui.small_button("Remove grade data").on_hover_text("Keep the values as a user-defined material").clicked() {
                        detach = true;
                    }
                });
            }
            None => {
                ui.weak("This grade is not in this version's library.");
                if ui.small_button("Remove grade data").clicked() {
                    detach = true;
                }
            }
        }
    });
    if restore {
        if let Some(e) = entry {
            materials::reset_to_library(d, e);
        }
    }
    if detach {
        d.grade = None;
    }
    ui.add_space(4.0);
}

/// A changed value in the units of the library window.
fn value_text(field: &str, v: f64, kind: MaterialKind, u: &UnitSystem) -> String {
    match field {
        "E" => material_library::modulus(v, u),
        "fy" | "fu" | "f'c" => material_library::strength(v, kind, u),
        "ν" => fmt_num(v),
        "α" => format!("{} /K", fmt_num(v)),
        "γ" => {
            let (f, s) = weight_unit(u);
            format!("{} {s}", fmt_num(v / f))
        }
        _ => {
            let (f, s) = mass_unit(u);
            format!("{} {s}", fmt_num(v / f))
        }
    }
}

/// The grade's code data beyond the editable values (read-only).
fn code_data(ui: &mut Ui, d: &Material, u: &UnitSystem) {
    let Some(g) = &d.grade else { return };
    let mut rows: Vec<(&str, String)> = Vec::new();
    if let Some(v) = g.fc_cube {
        rows.push(("fck,cube / fcu (cube)", material_library::strength(v, d.kind, u)));
    }
    if let Some(v) = g.fctm {
        rows.push(("fctm", material_library::strength(v, d.kind, u)));
    }
    if let Some(v) = g.eps_cu {
        rows.push(("εcu (design)", material_library::permille(v)));
    }
    if let Some(v) = g.fy_max {
        rows.push(("fy max.", material_library::strength(v, d.kind, u)));
    }
    if let Some(v) = g.k {
        rows.push(("k = (ft/fy)k", format!("≥ {}", fmt_num(v))));
    }
    if let Some(v) = g.eps_uk {
        rows.push(("εuk", format!("≥ {}", material_library::permille(v))));
    }
    if !g.ductility_class.is_empty() {
        rows.push(("Ductility class", g.ductility_class.clone()));
    }
    if rows.is_empty() && g.thickness.is_empty() {
        return;
    }
    egui::CollapsingHeader::new("Code data").id_salt("mat_code_data").default_open(true).show(ui, |ui| {
        egui::Grid::new("mat_code_rows").num_columns(2).show(ui, |ui| {
            for (k, v) in rows {
                ui.label(k);
                ui.label(v);
                ui.end_row();
            }
        });
        if !g.thickness.is_empty() {
            ui.label(format!("Strength by element thickness ({}); the EN 1993-1-1 check uses the range of the thickest plate", g.thickness_source));
            egui::Grid::new("mat_code_thickness").num_columns(3).striped(true).show(ui, |ui| {
                ui.strong("t ≤");
                ui.strong("fy");
                ui.strong("fu");
                ui.end_row();
                for r in &g.thickness {
                    ui.label(material_library::thickness(r.t_max, u));
                    ui.label(material_library::strength(r.fy, d.kind, u));
                    ui.label(material_library::strength(r.fu, d.kind, u));
                    ui.end_row();
                }
            });
        }
    });
}
