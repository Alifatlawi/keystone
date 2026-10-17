//! Define › Coordinate systems… (RFEM 6 user-defined coordinate systems,
//! SAP2000 coordinate systems): named origins with three angles that loads
//! can be entered in. The grid systems are coordinate systems too; they are
//! listed here and edited in Define › Grid systems….
//!
//! Also the "Coordinate system" choice of the load windows
//! ([`system_combo`]) and the rename/delete rules both windows share: a
//! rename follows in the loads, a system that loads use cannot be deleted.

use super::*;

/// The renames of further grid systems (`(loaded name, new name)` per
/// system kept in the grid window) and the check that no system loads use
/// is deleted and no new name clashes with a coordinate system.
pub(crate) fn grid_renames(rows: &[(Option<String>, String)], model: &Model) -> Result<Vec<(String, String)>, String> {
    let kept: Vec<&str> = rows.iter().filter_map(|(old, _)| old.as_deref()).collect();
    for d in &model.grid.systems {
        let n = model.load_system_users(&d.name);
        if n > 0 && !kept.contains(&d.name.as_str()) {
            return Err(format!("Grid system {} is the coordinate system of {n} load(s); give those loads another coordinate system before deleting it", d.name));
        }
    }
    for (_, new) in rows {
        if new.eq_ignore_ascii_case(GLOBAL_GRID) {
            return Err(format!("The name {new} is reserved for the global grid"));
        }
        if model.grid.coordinate_systems.iter().any(|c| c.name.eq_ignore_ascii_case(new)) {
            return Err(format!("{new} is already the name of a coordinate system (Define › Coordinate systems…)"));
        }
    }
    Ok(rows.iter().filter_map(|(old, new)| old.as_ref().filter(|o| *o != new).map(|o| (o.clone(), new.clone()))).collect())
}

/// Renames systems in the loads (in two steps, so swapped names work).
pub(crate) fn apply_renames(m: &mut Model, renames: &[(String, String)]) {
    let temp = |k: usize| format!("\u{1}rename {k}");
    for (k, (from, _)) in renames.iter().enumerate() {
        m.rename_load_system(from, &temp(k));
    }
    for (k, (_, to)) in renames.iter().enumerate() {
        m.rename_load_system(&temp(k), to);
    }
}

/// The "Coordinate system" choice of a load window: Global, the further grid
/// systems and the coordinate systems. `None` is global.
pub(crate) fn system_combo(ui: &mut Ui, salt: &str, value: &mut Option<String>, model: &Model) -> egui::Response {
    let names = model.grid.load_system_names();
    let current = system_label(value.as_deref()).to_string();
    let r = egui::ComboBox::from_id_salt(salt)
        .selected_text(&current)
        .show_ui(ui, |ui| {
            for name in names {
                let selected = current == name;
                if ui.selectable_label(selected, &name).clicked() {
                    *value = (name != GLOBAL_GRID).then_some(name);
                }
            }
        })
        .response;
    r.on_hover_text("X, Y and Z of the load are the axes of this system (Define › Coordinate systems…, or a grid system); gravity stays global −Z and local directions stay the object's")
}

/// Define › Coordinate systems… window: a working copy of the named
/// coordinate systems (the loaded name of each, to follow renames).
#[derive(Default)]
pub struct CoordSystemsDialog {
    pub open: bool,
    loaded: bool,
    draft: Vec<(Option<String>, CoordSystem)>,
    unsaved: widgets::Unsaved<()>,
}

impl CoordSystemsDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.loaded = false;
    }

    fn dirty(&self, state: &State) -> bool {
        self.loaded && !self.draft.iter().map(|(_, c)| c).eq(state.model.grid.coordinate_systems.iter())
    }

    fn close(&mut self) {
        self.open = false;
        self.loaded = false;
        self.unsaved.clear();
    }

    /// Why the working copy cannot be applied.
    fn error(&self, model: &Model) -> Option<String> {
        if let Some(e) = self.draft.iter().find_map(|(_, c)| c.validate().err()) {
            return Some(e);
        }
        let mut g = model.grid.clone();
        g.coordinate_systems = self.draft.iter().map(|(_, c)| c.clone()).collect();
        if let Err(e) = g.check_system_names() {
            return Some(e);
        }
        let kept: Vec<&str> = self.draft.iter().filter_map(|(old, _)| old.as_deref()).collect();
        model.grid.coordinate_systems.iter().find(|c| !kept.contains(&c.name.as_str()) && model.load_system_users(&c.name) > 0).map(|c| {
            format!("{} is the coordinate system of {} load(s): give them another system before deleting it", c.name, model.load_system_users(&c.name))
        })
    }

    /// Applies the working copy (one undo step); false when it cannot be.
    fn apply(&mut self, state: &mut State) -> bool {
        if let Some(e) = self.error(&state.model) {
            state.status = e;
            return false;
        }
        if !self.dirty(state) {
            return true;
        }
        let renames: Vec<(String, String)> = self.draft.iter().filter_map(|(old, c)| old.as_ref().filter(|o| **o != c.name).map(|o| (o.clone(), c.name.trim().to_string()))).collect();
        let systems: Vec<CoordSystem> = self.draft.iter().map(|(_, c)| CoordSystem { name: c.name.trim().to_string(), ..c.clone() }).collect();
        state.edit("Edited the coordinate systems", |m| {
            apply_renames(m, &renames);
            m.grid.coordinate_systems = systems;
        });
        // The status bar's system may be gone.
        if state.aids.csys >= state.model.grid.csys_names().len() {
            state.aids.csys = 0;
        }
        self.loaded = false;
        true
    }

    fn finish(&mut self, footer: Option<widgets::Footer>, open: bool, state: &mut State) {
        match footer {
            Some(widgets::Footer::Ok) => {
                if self.apply(state) {
                    self.close();
                }
            }
            Some(widgets::Footer::Apply) => {
                self.apply(state);
            }
            Some(widgets::Footer::Cancel) => self.close(),
            None if !open && self.unsaved.request(widgets::Pending::Close, self.dirty(state)).is_some() => self.close(),
            None => {}
        }
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if !self.loaded {
            self.draft = state.model.grid.coordinate_systems.iter().map(|c| (Some(c.name.clone()), c.clone())).collect();
            self.loaded = true;
        }
        let units = state.units();
        let error = self.error(&state.model);
        let mut open = true;
        let mut footer = None;
        crate::util::dialog(ctx, "Coordinate systems").open(&mut open).default_width(720.0).show(ctx, |ui| {
            match self.unsaved.prompt(ui, "Coordinate systems") {
                Some((widgets::Answer::Apply, _)) => {
                    if self.apply(state) {
                        self.close();
                    }
                }
                Some((widgets::Answer::Discard, _)) => self.close(),
                _ => {}
            }
            widgets::window_body(ui, |ui| {
                ui.label(
                    RichText::new("Loads can be entered in these systems: their X, Y, Z are the system's axes. The origin is in global coordinates; the system turns about Z, then about its turned Y', then about its turned X'' (right-hand rule).")
                        .weak(),
                );
                let len = units.label(Quantity::Length);
                let mut remove = None;
                egui::Grid::new("coord_systems").num_columns(10).striped(true).spacing([6.0, 4.0]).show(ui, |ui| {
                    for h in ["Name".to_string(), format!("X₀ [{len}]"), format!("Y₀ [{len}]"), format!("Z₀ [{len}]"), "About Z [°]".into(), "About Y' [°]".into(), "About X'' [°]".into(), "Comment".into(), "Loads".into(), String::new()] {
                        ui.strong(h);
                    }
                    ui.end_row();
                    for (k, (old, c)) in self.draft.iter_mut().enumerate() {
                        ui.add_sized([90.0, 20.0], egui::TextEdit::singleline(&mut c.name));
                        for v in c.origin.iter_mut() {
                            widgets::quantity(ui, v, Quantity::Length, &units);
                        }
                        for a in c.angles.iter_mut() {
                            widgets::formula_value(ui, a, "", 1.0);
                        }
                        ui.add_sized([110.0, 20.0], egui::TextEdit::singleline(&mut c.comment));
                        let users = old.as_deref().map_or(0, |n| state.model.load_system_users(n));
                        ui.label(users.to_string());
                        let del = ui.add_enabled(users == 0, egui::Button::new("x").small());
                        if del.on_hover_text("Delete").on_disabled_hover_text("Loads are entered in this system: give them another system first").clicked() {
                            remove = Some(k);
                        }
                        ui.end_row();
                    }
                });
                if let Some(k) = remove {
                    self.draft.remove(k);
                }
                ui.horizontal(|ui| {
                    if ui.button("Add coordinate system").clicked() {
                        let taken = state.model.grid.load_system_names();
                        let name = (1..).map(|n| format!("UCS{n}")).find(|c| !taken.contains(c) && self.draft.iter().all(|(_, d)| &d.name != c)).unwrap();
                        self.draft.push((None, CoordSystem::new(name, [0.0; 3], [0.0; 3])));
                    }
                    if let Some((_, last)) = self.draft.last().cloned() {
                        if ui.button("Copy last").clicked() {
                            let name = (2..).map(|n| format!("{} {n}", last.name)).find(|c| self.draft.iter().all(|(_, d)| &d.name != c)).unwrap();
                            self.draft.push((None, CoordSystem { name, ..last }));
                        }
                    }
                });
                if !state.model.grid.systems.is_empty() {
                    ui.separator();
                    ui.label(RichText::new("Grid systems are coordinate systems too (edit them in Define › Grid systems…):").weak());
                    for d in &state.model.grid.systems {
                        ui.label(
                            RichText::new(format!(
                                "{}: origin ({}, {}, {}), turned {}° about Z; {} load(s)",
                                d.name,
                                units.format(Quantity::Length, d.origin[0]),
                                units.format(Quantity::Length, d.origin[1]),
                                units.format(Quantity::Length, d.origin[2]),
                                fmt_num(d.rotation),
                                state.model.load_system_users(&d.name)
                            ))
                            .small(),
                        );
                    }
                }
            });
            footer = widgets::edit_footer(ui, self.dirty(state), error.as_deref());
        });
        self.finish(footer, open, state);
    }
}
