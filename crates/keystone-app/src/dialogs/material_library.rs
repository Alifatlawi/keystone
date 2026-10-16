//! Define › Materials › Add from library…: pick concrete classes, reinforcing
//! steel and structural steel grades by region, type and standard, preview
//! their code values and source, and add one or several in one undoable step.

use super::*;
use egui_extras::{Column, TableBuilder};
use keystone_core::units::LengthUnit;
use keystone_library::materials::{GradeEntry, GradeKind, MaterialLibrary, Query, Status};
use std::collections::BTreeSet;

/// Whether grade values are shown in US customary units (ksi, psi, in) or SI
/// (MPa, mm): follows the model's length unit, like the section library.
pub(crate) fn us_units(u: &UnitSystem) -> bool {
    matches!(u.length, LengthUnit::In | LengthUnit::Ft)
}

/// A strength: MPa, or psi for concrete and ksi for steel in US units.
pub(crate) fn strength(v: f64, kind: MaterialKind, u: &UnitSystem) -> String {
    let psi = keystone_library::materials::PSI;
    if !us_units(u) {
        format!("{} MPa", fmt_num(v / 1.0e6))
    } else if kind == MaterialKind::Concrete {
        format!("{} psi", fmt_num((v / psi).round()))
    } else {
        format!("{} ksi", fmt_num(v / psi / 1.0e3))
    }
}

/// A modulus: MPa, or ksi in US units.
pub(crate) fn modulus(v: f64, u: &UnitSystem) -> String {
    if us_units(u) {
        format!("{} ksi", fmt_num((v / keystone_library::materials::PSI / 1.0e3).round()))
    } else {
        format!("{} MPa", fmt_num((v / 1.0e6).round()))
    }
}

/// A thickness: mm, or in with US units.
pub(crate) fn thickness(v: f64, u: &UnitSystem) -> String {
    if us_units(u) { format!("{} in", fmt_num(v / 0.0254)) } else { format!("{} mm", fmt_num(v * 1.0e3)) }
}

/// A thermal coefficient, e.g. "12e-6 /K".
pub(crate) fn alpha(v: f64) -> String {
    format!("{}e-6 /K", fmt_num((v * 1.0e6 * 1.0e4).round() / 1.0e4))
}

/// A strain as per mille.
pub(crate) fn permille(v: f64) -> String {
    format!("{} ‰", fmt_num(v * 1.0e3))
}

/// The main strength of a grade for the list: f'c/fck of concrete, fy of steel.
fn main_strength(e: &GradeEntry, u: &UnitSystem) -> String {
    let m = &e.material;
    match e.kind {
        GradeKind::Concrete if m.fc > 0.0 => strength(m.fc, m.kind, u),
        GradeKind::Concrete => {
            let cube = m.grade.as_ref().and_then(|g| g.fc_cube).unwrap_or(0.0);
            format!("{} (cube)", strength(cube, m.kind, u))
        }
        _ => strength(m.fy, m.kind, u),
    }
}

/// Type filter of the window: the library's grade types plus types that are
/// not in the library yet (shown, disabled).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TypeFilter {
    All,
    Grade(GradeKind),
}

pub struct MaterialLibraryWindow {
    pub open: bool,
    query: Query,
    type_filter: TypeFilter,
    results: Vec<usize>,
    stale: bool,
    checked: BTreeSet<usize>,
    focus: Option<usize>,
    /// Structural steel: use the product standard's thickness ranges instead
    /// of EN 1993-1-1 Table 3.1.
    product_ranges: bool,
}

impl Default for MaterialLibraryWindow {
    fn default() -> Self {
        Self {
            open: false,
            query: Query::default(),
            type_filter: TypeFilter::Grade(GradeKind::Concrete),
            results: Vec::new(),
            stale: true,
            checked: BTreeSet::new(),
            focus: None,
            product_ranges: false,
        }
    }
}

impl MaterialLibraryWindow {
    /// Opens the window; the region follows the model's units the first time
    /// (US units: USA, otherwise Eurocode).
    pub fn open(&mut self, state: &State) {
        if !self.open && self.query.region.is_none() && self.query.text.is_empty() {
            let region = if us_units(&state.units()) { "USA" } else { "Eurocode" };
            self.query.region = Some(region.into());
        }
        self.open = true;
        self.stale = true;
    }

    fn lib() -> &'static MaterialLibrary {
        MaterialLibrary::built_in()
    }

    fn refresh(&mut self) {
        self.query.kind = match self.type_filter {
            TypeFilter::All => None,
            TypeFilter::Grade(k) => Some(k),
        };
        let lib = Self::lib();
        if let Some(s) = &self.query.standard {
            if !lib.standards(self.query.region.as_deref(), self.query.kind).contains(&s.as_str()) {
                self.query.standard = None;
            }
        }
        self.results = lib.search(&self.query);
        if self.focus.is_none_or(|f| !self.results.contains(&f)) {
            self.focus = self.results.first().copied();
        }
        self.stale = false;
    }

    /// Shows the window. Returns the id of the last material added, so the
    /// Materials window can select it.
    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) -> Option<MaterialId> {
        if !self.open {
            return None;
        }
        if self.stale {
            self.refresh();
        }
        let u = state.units();
        let mut open = true;
        let mut add = false;
        crate::util::dialog(ctx, "Add materials from library").open(&mut open).default_width(860.0).show(ctx, |ui| {
            self.filters(ui);
            ui.separator();
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(470.0);
                    self.list(ui, &u);
                });
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.set_min_width(330.0);
                    match self.focus {
                        Some(i) => preview(ui, &Self::lib().entries[i], &u, self.product_ranges),
                        None => {
                            ui.label("No grade matches the filters.");
                        }
                    }
                });
            });
            ui.separator();
            let steel_with_ranges = self
                .checked
                .iter()
                .chain(self.focus.iter())
                .any(|&i| !Self::lib().entries[i].product_thickness.is_empty());
            if steel_with_ranges {
                ui.horizontal(|ui| {
                    ui.label("Steel fy by thickness from");
                    ui.radio_value(&mut self.product_ranges, false, "EN 1993-1-1 Table 3.1")
                        .on_hover_text("The design code's two ranges (t ≤ 40 mm, 40 < t ≤ 80 mm)");
                    ui.radio_value(&mut self.product_ranges, true, "product standard (EN 10025-2)")
                        .on_hover_text("ReH and Rm by thickness from the product standard, where the National Annex chooses them (EN 1993-1-1 3.2.1)");
                });
            }
            ui.horizontal(|ui| {
                let n = self.checked.len();
                let label = if n == 1 { "Add 1 material".to_string() } else { format!("Add {n} materials") };
                if ui.add_enabled(n > 0, egui::Button::new(label)).clicked() {
                    add = true;
                }
                ui.weak("Double-click a row to tick it.");
            });
            ui.weak(
                "Values are those of the cited standard; check them against the edition you design to. \
                 Lightweight concrete and aluminium are not in the library yet: define them in the Materials window.",
            );
        });
        let added = if add { self.add_checked(state) } else { None };
        self.open = open;
        added
    }

    fn filters(&mut self, ui: &mut Ui) {
        let lib = Self::lib();
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label("Region");
            let cur = self.query.region.clone().unwrap_or_else(|| "All regions".into());
            egui::ComboBox::from_id_salt("matlib_region").selected_text(cur).width(130.0).show_ui(ui, |ui| {
                changed |= ui.selectable_value(&mut self.query.region, None, "All regions").changed();
                for r in lib.regions() {
                    changed |= ui.selectable_value(&mut self.query.region, Some(r.to_string()), r).changed();
                }
            });
            ui.label("Type");
            let cur = match self.type_filter {
                TypeFilter::All => "All types",
                TypeFilter::Grade(k) => k.label(),
            };
            egui::ComboBox::from_id_salt("matlib_type").selected_text(cur).width(140.0).show_ui(ui, |ui| {
                changed |= ui.selectable_value(&mut self.type_filter, TypeFilter::All, "All types").changed();
                for k in GradeKind::ALL {
                    changed |= ui.selectable_value(&mut self.type_filter, TypeFilter::Grade(k), k.label()).changed();
                }
                ui.add_enabled(false, egui::Button::selectable(false, "Aluminium (later)"));
                ui.add_enabled(false, egui::Button::selectable(false, "Other (define your own)"));
            });
            ui.label("Standard");
            let cur = self.query.standard.clone().unwrap_or_else(|| "All".into());
            egui::ComboBox::from_id_salt("matlib_standard").selected_text(cur).width(120.0).show_ui(ui, |ui| {
                changed |= ui.selectable_value(&mut self.query.standard, None, "All").changed();
                let kind = match self.type_filter {
                    TypeFilter::All => None,
                    TypeFilter::Grade(k) => Some(k),
                };
                for s in lib.standards(self.query.region.as_deref(), kind) {
                    changed |= ui.selectable_value(&mut self.query.standard, Some(s.to_string()), s).changed();
                }
            });
            let label = ui.label("Search");
            changed |= ui
                .add(egui::TextEdit::singleline(&mut self.query.text).hint_text("e.g. C30, S355, 60").desired_width(120.0))
                .labelled_by(label.id)
                .changed();
        });
        if changed {
            self.stale = true;
        }
    }

    fn list(&mut self, ui: &mut Ui, u: &UnitSystem) {
        let lib = Self::lib();
        ui.horizontal(|ui| {
            let n = self.results.len();
            ui.label(format!("{n} grade{} shown, {} selected", if n == 1 { "" } else { "s" }, self.checked.len()));
            if ui.small_button("Select shown").clicked() {
                self.checked.extend(self.results.iter().copied());
            }
            if ui.small_button("Clear").clicked() {
                self.checked.clear();
            }
        });
        let mut clicked = None;
        let mut toggled = None;
        TableBuilder::new(ui)
            .id_salt("matlib_list")
            .striped(true)
            .auto_shrink(false)
            .max_scroll_height(330.0)
            .sense(egui::Sense::click())
            .column(Column::exact(22.0))
            .column(Column::initial(130.0).at_least(80.0).clip(true))
            .column(Column::initial(100.0).clip(true))
            .column(Column::initial(90.0))
            .column(Column::initial(90.0))
            .column(Column::remainder().clip(true))
            .header(20.0, |mut h| {
                for t in ["", "Name", "Standard", "Strength", "E", "Product"] {
                    h.col(|ui| {
                        ui.add(egui::Label::new(RichText::new(t).strong()).truncate().selectable(false));
                    });
                }
            })
            .body(|body| {
                body.rows(18.0, self.results.len(), |mut row| {
                    let i = self.results[row.index()];
                    let e = &lib.entries[i];
                    row.set_selected(self.focus == Some(i));
                    row.col(|ui| {
                        let mut on = self.checked.contains(&i);
                        if ui.checkbox(&mut on, "").changed() {
                            toggled = Some((i, on));
                        }
                    });
                    row.col(|ui| {
                        let mut text = RichText::new(&e.material.name);
                        if e.status == Status::ToConfirm {
                            text = text.italics();
                        }
                        ui.add(egui::Label::new(text).truncate().selectable(false));
                    });
                    row.col(|ui| {
                        ui.add(egui::Label::new(&e.standard).truncate().selectable(false));
                    });
                    row.col(|ui| {
                        ui.add(egui::Label::new(main_strength(e, u)).truncate().selectable(false));
                    });
                    row.col(|ui| {
                        ui.add(egui::Label::new(modulus(e.material.e, u)).truncate().selectable(false));
                    });
                    row.col(|ui| {
                        let what = if e.product.is_empty() { e.kind.label() } else { &e.product };
                        ui.add(egui::Label::new(what).truncate().selectable(false));
                    });
                    if row.response().clicked() {
                        clicked = Some(i);
                    }
                    if row.response().double_clicked() {
                        toggled = Some((i, !self.checked.contains(&i)));
                    }
                });
            });
        if let Some(i) = clicked {
            self.focus = Some(i);
        }
        if let Some((i, on)) = toggled {
            self.focus = Some(i);
            if on {
                self.checked.insert(i);
            } else {
                self.checked.remove(&i);
            }
        }
    }

    /// Adds the ticked grades in one undoable step; a grade whose name is
    /// already in the model is skipped. Returns the last material added.
    fn add_checked(&mut self, state: &mut State) -> Option<MaterialId> {
        let lib = Self::lib();
        let mats: Vec<Material> =
            self.checked.iter().map(|&i| lib.entries[i].to_material(self.product_ranges)).collect();
        let (new, existing): (Vec<_>, Vec<_>) =
            mats.into_iter().partition(|m| state.model.materials.find(&m.name).is_none());
        let n = new.len();
        let mut last = None;
        if n > 0 {
            let what = if n == 1 { format!("Added material {} from library", new[0].name) } else { format!("Added {n} materials from library") };
            state.edit(&what, |m| {
                for mat in new {
                    last = Some(m.materials.insert(mat));
                }
            });
        }
        state.status = match (n, existing.len()) {
            (_, 0) => format!("Added {n} material{} from the library", if n == 1 { "" } else { "s" }),
            (0, k) => format!("Nothing added: {k} material{} already in the model", if k == 1 { " is" } else { "s are" }),
            (_, k) => format!("Added {n} materials; {k} already in the model were skipped"),
        };
        self.checked.clear();
        last
    }
}

/// All values of one grade, with its source.
fn preview(ui: &mut Ui, e: &GradeEntry, u: &UnitSystem, product_ranges: bool) {
    let m = &e.material;
    let g = m.grade.as_ref().expect("library grade");
    ui.heading(&m.name);
    ui.label(format!("{} {} · {}", e.standard_edition(), e.grade, e.kind.label()));
    ui.weak(format!("Source: {}", e.source));
    let status = RichText::new(e.status.label());
    match e.status {
        Status::Verified | Status::Secondary | Status::Derived => ui.weak(status),
        Status::AsParent | Status::ToConfirm => ui.colored_label(ui.visuals().warn_fg_color, status),
    };
    ui.add_space(4.0);
    egui::Grid::new("matlib_preview").num_columns(2).striped(true).show(ui, |ui| {
        let mut row = |label: &str, value: String| {
            ui.label(label);
            ui.label(value);
            ui.end_row();
        };
        match e.kind {
            GradeKind::Concrete => {
                if m.fc > 0.0 {
                    row("fck / f'c (cylinder)", strength(m.fc, m.kind, u));
                }
                if let Some(v) = g.fc_cube {
                    row("fck,cube / fcu (cube)", strength(v, m.kind, u));
                }
                if let Some(v) = e.concrete.fcm {
                    row("fcm", strength(v, m.kind, u));
                }
                if let Some(v) = g.fctm {
                    row("fctm", strength(v, m.kind, u));
                }
                if let (Some(a), Some(b)) = (e.concrete.fctk005, e.concrete.fctk095) {
                    row("fctk,0.05 / fctk,0.95", format!("{} / {}", strength(a, m.kind, u), strength(b, m.kind, u)));
                }
            }
            _ => {
                row("fy", strength(m.fy, m.kind, u));
                if let Some(v) = g.fy_max {
                    row("fy max.", strength(v, m.kind, u));
                }
                row("fu", strength(m.fu, m.kind, u));
                if let Some(k) = g.k {
                    row("k = (ft/fy)k", format!("≥ {}", fmt_num(k)));
                }
                if let Some(v) = g.eps_uk {
                    row("εuk", format!("≥ {}", permille(v)));
                }
                if !g.ductility_class.is_empty() {
                    row("Ductility class", g.ductility_class.clone());
                }
            }
        }
        row(if e.kind == GradeKind::Concrete { "E (Ecm / Ec)" } else { "E" }, modulus(m.e, u));
        row("G = E / 2(1 + ν)", modulus(m.shear_modulus(), u));
        row("ν", fmt_num(m.nu));
        row("α", alpha(m.alpha));
        row("Weight per volume", if us_units(u) {
            format!("{} pcf", fmt_num(m.unit_weight / 157.087_464_6))
        } else {
            format!("{} kN/m³", fmt_num(m.unit_weight / 1.0e3))
        });
        row("Mass per volume", if us_units(u) {
            format!("{} lb/ft³", fmt_num(m.unit_mass / 16.018_463_37))
        } else {
            format!("{} kg/m³", fmt_num(m.unit_mass))
        });
        let c = &e.concrete;
        if let (Some(a), Some(b)) = (c.eps_c1, c.eps_cu1) {
            row("εc1 / εcu1", format!("{} / {}", permille(a), permille(b)));
        }
        if let (Some(a), Some(b), Some(n)) = (c.eps_c2, c.eps_cu2, c.n) {
            row("εc2 / εcu2 / n", format!("{} / {} / {}", permille(a), permille(b), fmt_num(n)));
        }
        if let (Some(a), Some(b)) = (c.eps_c3, c.eps_cu3) {
            row("εc3 / εcu3", format!("{} / {}", permille(a), permille(b)));
        }
        if c.eps_cu2.is_none() {
            if let Some(v) = g.eps_cu {
                row("εcu (design)", permille(v));
            }
        }
    });
    let (ranges, src) = if product_ranges && !e.product_thickness.is_empty() {
        (&e.product_thickness, &e.product_thickness_source)
    } else {
        (&e.design_thickness, &e.design_thickness_source)
    };
    if !ranges.is_empty() {
        ui.add_space(4.0);
        ui.label(RichText::new("Strength by element thickness").strong());
        ui.weak(src.as_str());
        egui::Grid::new("matlib_thickness").num_columns(3).striped(true).show(ui, |ui| {
            ui.strong("t ≤");
            ui.strong("fy");
            ui.strong("fu");
            ui.end_row();
            for r in ranges {
                ui.label(thickness(r.t_max, u));
                ui.label(strength(r.fy, m.kind, u));
                ui.label(strength(r.fu, m.kind, u));
                ui.end_row();
            }
        });
    }
    if !e.notes.is_empty() {
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(&e.notes).small()).wrap());
    }
}
