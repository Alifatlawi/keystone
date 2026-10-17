//! Define › Joint patterns… (also Assign › Joint › Joint patterns…): named
//! values per joint that loads "by joint pattern" multiply (area pressures,
//! frame and area temperatures, gradients and strains).
//!
//! The left list holds the patterns; on the right, the selected pattern's
//! name, comment and formula `A·x + B·y + C·z + D` with its restriction
//! (zero negative / zero positive values), which gives the value at every
//! joint without its own value (and at the points the analysis adds when
//! it meshes). A helper fills the formula for a fluid: γ·(level − z) below
//! the level. The lower part assigns values to the selected joints from a
//! formula (replace, add to the current value, or clear their own values)
//! and shows the values at the selection; it acts on applied patterns, as
//! one undo step each. Values are SI (Pa for pressures, °C for
//! temperatures): a load multiplies them by its own value.

use super::*;
use std::collections::BTreeSet;

pub struct JointPatternsDialog {
    pub open: bool,
    draft: Vec<(Option<JointPatternId>, JointPattern)>,
    loaded: bool,
    current: usize,
    /// The formula to assign to the selected joints.
    assign: PatternFormula,
    mode: PatternAssign,
    /// Fluid helper: unit weight (N/m³) and the level of the surface (m).
    gamma: f64,
    level: f64,
    unsaved: widgets::Unsaved<()>,
}

impl Default for JointPatternsDialog {
    fn default() -> Self {
        Self {
            open: false,
            draft: Vec::new(),
            loaded: false,
            current: 0,
            assign: PatternFormula::default(),
            mode: PatternAssign::Replace,
            gamma: 9.81e3,
            level: 0.0,
            unsaved: widgets::Unsaved::default(),
        }
    }
}

/// The value cell of a formula constant (A, B, C per metre; D plain).
fn constant(ui: &mut Ui, label: &str, v: &mut f64) {
    ui.label(label);
    widgets::formula_value(ui, v, "", 0.1);
}

fn formula_editor(ui: &mut Ui, f: &mut PatternFormula, salt: &str) {
    ui.horizontal(|ui| {
        constant(ui, "A", &mut f.a);
        constant(ui, "B", &mut f.b);
        constant(ui, "C", &mut f.c);
        constant(ui, "D", &mut f.d);
    });
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt(salt).selected_text(f.restriction.label()).show_ui(ui, |ui| {
            for r in PatternRestriction::ALL {
                ui.selectable_value(&mut f.restriction, r, r.label());
            }
        });
        ui.label(RichText::new(format!("value = {}", f.describe())).small().weak());
    });
}

impl JointPatternsDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.loaded = false;
    }

    fn dirty(&self, state: &State) -> bool {
        self.loaded && !self.draft.iter().map(|(id, p)| (*id, p)).eq(state.model.joint_patterns.iter().map(|(id, p)| (Some(id), p)))
    }

    fn close(&mut self) {
        self.open = false;
        self.loaded = false;
        self.unsaved.clear();
    }

    fn error(&self) -> Option<String> {
        let names: BTreeSet<&str> = self.draft.iter().map(|(_, p)| p.name.trim()).collect();
        if names.len() != self.draft.len() || self.draft.iter().any(|(_, p)| p.name.trim().is_empty()) {
            return Some("Joint pattern names must be unique and non-empty".into());
        }
        self.draft.iter().find_map(|(_, p)| p.problem())
    }

    /// Applies the working copy (one undo step); false when it cannot be.
    fn apply(&mut self, state: &mut State) -> bool {
        if let Some(e) = self.error() {
            state.status = e;
            return false;
        }
        if !self.dirty(state) {
            return true;
        }
        let draft = self.draft.clone();
        state.edit("Edited joint patterns", |m| {
            let keep: Vec<JointPatternId> = draft.iter().filter_map(|(id, _)| *id).collect();
            let removed: Vec<JointPatternId> = m.joint_patterns.ids().filter(|id| !keep.contains(id)).collect();
            for id in removed {
                m.delete_joint_pattern(id);
            }
            for (id, p) in draft {
                match id {
                    Some(id) => m.joint_patterns[id] = p,
                    None => {
                        m.joint_patterns.insert(p);
                    }
                }
            }
        });
        self.loaded = false;
        true
    }

    fn prompt(&mut self, ui: &mut Ui, state: &mut State) {
        match self.unsaved.prompt(ui, "Joint patterns") {
            Some((widgets::Answer::Apply, _)) => {
                if self.apply(state) {
                    self.close();
                }
            }
            Some((widgets::Answer::Discard, _)) => self.close(),
            _ => {}
        }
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
            self.draft = state.model.joint_patterns.iter().map(|(id, p)| (Some(id), p.clone())).collect();
            self.loaded = true;
            self.current = self.current.min(self.draft.len().saturating_sub(1));
        }
        let units = state.units();
        let mut open = true;
        let mut footer = None;
        let mut assign_now: Option<(JointPatternId, PatternFormula, PatternAssign)> = None;
        crate::util::dialog(ctx, "Joint patterns").open(&mut open).default_width(560.0).show(ctx, |ui| {
            self.prompt(ui, state);
            widgets::window_body(ui, |ui| {
                ui.label(
                    RichText::new("A value at every joint that loads \"by joint pattern\" multiply (pressures, temperatures, strains). Joints without their own value take the formula.")
                        .weak(),
                );
                ui.horizontal_top(|ui| {
                    // The list.
                    ui.vertical(|ui| {
                        ui.set_width(150.0);
                        let mut remove = None;
                        for (k, (id, p)) in self.draft.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.selectable_value(&mut self.current, k, &p.name);
                                let users = id.map_or(0, |id| state.model.joint_pattern_users(id));
                                let tip = if users > 0 { format!("Delete it and the {users} load(s) that use it") } else { "Delete".to_string() };
                                if ui.small_button("x").on_hover_text(tip).clicked() {
                                    remove = Some(k);
                                }
                            });
                        }
                        if let Some(k) = remove {
                            self.draft.remove(k);
                            self.current = self.current.min(self.draft.len().saturating_sub(1));
                        }
                        if ui.button("Add pattern").clicked() {
                            let name = (1..).map(|n| format!("JP{n}")).find(|c| self.draft.iter().all(|(_, p)| &p.name != c)).unwrap();
                            self.draft.push((None, JointPattern::new(name, Some(PatternFormula::default()))));
                            self.current = self.draft.len() - 1;
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        let Some((id, p)) = self.draft.get_mut(self.current) else {
                            ui.label("No joint patterns. Add one.");
                            return;
                        };
                        egui::Grid::new("joint_pattern_fields").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                            ui.label("Name");
                            ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(160.0));
                            ui.end_row();
                            ui.label("Comment");
                            ui.add(egui::TextEdit::singleline(&mut p.comment).desired_width(220.0).hint_text("e.g. water in tank T1"));
                            ui.end_row();
                        });
                        let mut has_formula = p.formula.is_some();
                        if ui.checkbox(&mut has_formula, "Formula for joints without their own value").changed() {
                            p.formula = has_formula.then(PatternFormula::default);
                        }
                        if let Some(f) = &mut p.formula {
                            ui.label(RichText::new("value = A·x + B·y + C·z + D (x, y, z in m; values SI: Pa for pressures, °C for temperatures)").small());
                            formula_editor(ui, f, "jp_restriction");
                            ui.horizontal(|ui| {
                                ui.label("Fluid: γ");
                                widgets::quantity(ui, &mut self.gamma, Quantity::UnitWeight, &units);
                                ui.label("below Z =");
                                widgets::quantity(ui, &mut self.level, Quantity::Length, &units);
                                if ui.button("Set").on_hover_text("value = γ·(level − z), zero above the level (hydrostatic pressure)").clicked() {
                                    *f = PatternFormula::hydrostatic(self.gamma, self.level);
                                }
                            });
                        } else {
                            ui.label(RichText::new("Joints without their own value have 0.").small().weak());
                        }
                        ui.label(format!("{} joint(s) have their own value.", p.values.len()));
                        // Assign to the selection (applied patterns only).
                        ui.separator();
                        ui.strong("Selected joints");
                        let joints = &state.selection.joints;
                        match id {
                            Some(id) if state.model.joint_patterns.get(*id) == Some(p) => {
                                ui.label(RichText::new("Value at each selected joint from this formula:").small());
                                formula_editor(ui, &mut self.assign, "jp_assign_restriction");
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut self.mode, PatternAssign::Replace, "replace");
                                    ui.radio_value(&mut self.mode, PatternAssign::Add, "add to the current value");
                                    ui.radio_value(&mut self.mode, PatternAssign::Delete, "clear (follow the pattern formula)");
                                });
                                ui.horizontal(|ui| {
                                    if ui.add_enabled(!joints.is_empty(), egui::Button::new(format!("Assign to {} joint(s)", joints.len()))).clicked() {
                                        assign_now = Some((*id, self.assign, self.mode));
                                    }
                                    if ui.button("Use the pattern formula").on_hover_text("Copy the pattern's formula here").clicked() {
                                        if let Some(f) = p.formula {
                                            self.assign = f;
                                        }
                                    }
                                });
                                let shown: Vec<String> = joints
                                    .iter()
                                    .take(6)
                                    .filter_map(|&j| state.model.joints.get(j).map(|x| format!("{}: {}", x.name, fmt_num(state.model.joint_pattern_value(*id, j)))))
                                    .collect();
                                if !shown.is_empty() {
                                    let more = if joints.len() > 6 { format!(" … ({} more)", joints.len() - 6) } else { String::new() };
                                    ui.label(RichText::new(format!("{}{more}", shown.join(", "))).small());
                                }
                            }
                            _ => {
                                ui.label(RichText::new("Apply the changes first to assign values to joints.").small().weak());
                            }
                        }
                    });
                });
            });
            let error = self.error();
            footer = widgets::edit_footer(ui, self.dirty(state), error.as_deref());
        });
        if let Some((id, f, mode)) = assign_now {
            let joints = state.selection.joints.clone();
            let n = joints.len();
            state.edit("Assigned joint pattern values", |m| m.assign_joint_pattern(id, &joints, f, mode));
            state.status = format!("Joint pattern {}: {} joint(s) updated.", state.model.joint_patterns.name_of(id), n);
            self.loaded = false;
        }
        self.finish(footer, open, state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn define_and_assign_through_the_window_state() {
        let m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
        let mut state = State::new(m);
        let mut d = JointPatternsDialog::default();
        d.open();
        d.loaded = true;
        d.draft = vec![(None, JointPattern::new("Water", Some(PatternFormula::hydrostatic(9810.0, 2.0))))];
        assert!(d.dirty(&state) && d.error().is_none());
        assert!(d.apply(&mut state));
        let id = state.model.joint_patterns.first_id().unwrap();
        // Assign 5 to a selected joint (the edit path the button takes).
        let j = state.model.joints.first_id().unwrap();
        let joints = BTreeSet::from([j]);
        state.edit("Assigned joint pattern values", |m| m.assign_joint_pattern(id, &joints, PatternFormula { d: 5.0, ..Default::default() }, PatternAssign::Replace));
        assert_eq!(state.model.joint_pattern_value(id, j), 5.0);
        // Duplicate names are refused.
        d.loaded = true;
        d.draft = vec![(Some(id), state.model.joint_patterns[id].clone()), (None, JointPattern::new("Water", None))];
        assert!(d.error().is_some());
        assert!(!d.apply(&mut state));
    }
}
