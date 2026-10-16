//! Combination wizard (Define > Combination wizard…): assigns an action category to
//! each load case, generates the EN 1990 or ASCE 7 combinations from the code rules in
//! `keystone_loads::combinations`, previews them and adds them to the model.

use crate::state::State;
use eframe::egui::{self, Context, RichText, Ui};
use egui_extras::{Column, TableBuilder};
use keystone_loads::combinations::{self as cg, Action, ActionCategory, Asce7Options, En1990Options, Generated, ImposedCategory, SnowSite, UlsMethod};
use keystone_core::*;
use keystone_loads::notional;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Code {
    En1990,
    Asce7,
}

struct Row {
    case: CaseId,
    name: String,
    category: ActionCategory,
    both_signs: bool,
    include: bool,
}

pub struct ComboWizard {
    pub open: bool,
    code: Code,
    rows: Vec<Row>,
    en: En1990Options,
    asce: Asce7Options,
    envelope: bool,
    generated: Generated,
    /// SDS, ρ and Ω0 of the model's ASCE 7 seismic loads, taken over when the
    /// wizard opens (Define › Seismic loads…).
    seismic: Option<(f64, f64, f64)>,
    seismic_read: bool,
}

impl Default for ComboWizard {
    fn default() -> Self {
        Self {
            open: false,
            code: Code::En1990,
            rows: Vec::new(),
            en: En1990Options::default(),
            asce: Asce7Options::default(),
            envelope: true,
            generated: Generated::default(),
            seismic: None,
            seismic_read: false,
        }
    }
}

/// The category suggested by the pattern a static case applies (or by its type).
fn default_category(model: &Model, case: &LoadCase) -> ActionCategory {
    match &case.kind {
        LoadCaseKind::LinearStatic { loads, .. } => {
            let pattern = loads.iter().find(|l| l.factor != 0.0).and_then(|l| model.patterns.get(l.pattern));
            // A notional pattern is linked to the case of its gravity pattern.
            if let Some(n) = pattern.and_then(|p| p.notional) {
                if let Some(gravity) = notional::case_of_pattern(model, n.gravity) {
                    return ActionCategory::Notional { gravity: ResultSource::Case(gravity), direction: n.direction };
                }
            }
            let kind = pattern.map(|p| p.kind);
            match kind {
                Some(PatternType::Dead | PatternType::SuperDead) => ActionCategory::Permanent,
                Some(PatternType::Live) => ActionCategory::Live,
                Some(PatternType::RoofLive) => ActionCategory::RoofLive,
                Some(PatternType::Snow) => ActionCategory::Snow(SnowSite::Low),
                Some(PatternType::Wind) => ActionCategory::Wind,
                Some(PatternType::Quake) => ActionCategory::Seismic,
                Some(PatternType::Temperature) => ActionCategory::Temperature,
                Some(PatternType::Other | PatternType::Notional) | None => ActionCategory::Other,
            }
        }
        LoadCaseKind::ResponseSpectrum { .. } | LoadCaseKind::LinearTimeHistory { .. } => ActionCategory::Seismic,
        LoadCaseKind::Modal { .. } => ActionCategory::Other,
    }
}

/// The category names offered for a code.
fn categories(code: Code) -> Vec<ActionCategory> {
    match code {
        Code::En1990 => ActionCategory::all().into_iter().filter(|c| !matches!(c, ActionCategory::Live | ActionCategory::RoofLive)).collect(),
        Code::Asce7 => vec![
            ActionCategory::Permanent,
            ActionCategory::Live,
            ActionCategory::RoofLive,
            ActionCategory::Snow(SnowSite::Low),
            ActionCategory::Wind,
            ActionCategory::Seismic,
            ActionCategory::Other,
            ActionCategory::Temperature,
            ActionCategory::Prestress,
            ActionCategory::Accidental,
        ],
    }
}

fn category_label(code: Code, c: ActionCategory) -> String {
    match (code, c) {
        (Code::Asce7, ActionCategory::Snow(_)) => "Snow (S)".into(),
        (Code::Asce7, ActionCategory::Permanent) => "Dead (D)".into(),
        (Code::Asce7, ActionCategory::Other) => "Rain / other (R)".into(),
        _ => c.label(),
    }
}

/// Converts a category to the nearest one of `code` (live/roof-live versus imposed A..H).
fn convert(code: Code, c: ActionCategory) -> ActionCategory {
    match (code, c) {
        (Code::En1990, ActionCategory::Live) => ActionCategory::Imposed(ImposedCategory::B),
        (Code::En1990, ActionCategory::RoofLive) => ActionCategory::Imposed(ImposedCategory::H),
        (Code::Asce7, ActionCategory::Imposed(ImposedCategory::H)) => ActionCategory::RoofLive,
        (Code::Asce7, ActionCategory::Imposed(_)) => ActionCategory::Live,
        _ => c,
    }
}

fn fmt_num(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0');
    if s.ends_with('.') { format!("{s}0") } else { s.to_string() }
}

impl ComboWizard {
    pub fn open(&mut self) {
        self.open = true;
        self.seismic_read = false;
    }

    /// Keeps one row per combinable case, preserving earlier assignments by case name.
    fn sync_rows(&mut self, model: &Model) {
        let wanted: Vec<CaseId> = model.cases.iter().filter(|(_, c)| c.is_combinable()).map(|(id, _)| id).collect();
        if self.rows.len() == wanted.len() && self.rows.iter().zip(&wanted).all(|(r, &id)| r.case == id && r.name == model.cases.name_of(id)) {
            return;
        }
        let old = std::mem::take(&mut self.rows);
        for id in wanted {
            let case = &model.cases[id];
            let row = match old.iter().find(|r| r.name == case.name) {
                Some(r) => Row { case: id, name: case.name.clone(), category: r.category, both_signs: r.both_signs, include: r.include },
                None => {
                    let category = convert(self.code, default_category(model, case));
                    Row { case: id, name: case.name.clone(), category, both_signs: category.default_both_signs(), include: true }
                }
            };
            self.rows.push(row);
        }
    }

    fn actions(&self) -> Vec<Action> {
        self.rows
            .iter()
            .filter(|r| r.include)
            .map(|r| Action { name: r.name.clone(), source: ResultSource::Case(r.case), category: r.category, both_signs: r.both_signs })
            .collect()
    }

    fn regenerate(&mut self) {
        let actions = self.actions();
        self.generated = match self.code {
            Code::En1990 => cg::generate_en1990(&actions, &self.en),
            Code::Asce7 => cg::generate_asce7(&actions, &self.asce),
        };
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        self.sync_rows(&state.model);
        if !self.seismic_read {
            // E = ρ·QE ± 0.2·SDS·D: take SDS and ρ from the generated seismic loads.
            self.seismic = keystone_loads::seismic::combination_hint(&state.model);
            if let Some((sds, rho, _)) = self.seismic {
                self.asce.sds = sds;
                self.asce.rho = rho;
            }
            self.seismic_read = true;
        }
        let mut open = true;
        crate::util::dialog(ctx, "Combination wizard").open(&mut open).default_size([1060.0, 560.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(440.0);
                    self.settings_ui(ui);
                });
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    self.regenerate();
                    self.preview_ui(ui, &state.model);
                });
            });
            ui.separator();
            self.buttons_ui(ui, state);
        });
        self.open = open && self.open;
    }

    fn settings_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Code").strong());
            let before = self.code;
            ui.radio_value(&mut self.code, Code::En1990, "EN 1990");
            ui.radio_value(&mut self.code, Code::Asce7, "ASCE 7-22");
            if before != self.code {
                for r in &mut self.rows {
                    r.category = convert(self.code, r.category);
                    if self.code == Code::Asce7 && matches!(r.category, ActionCategory::Snow(_)) {
                        r.category = ActionCategory::Snow(SnowSite::Low);
                    }
                }
            }
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Actions").strong());
        let code = self.code;
        egui::ScrollArea::vertical().id_salt("wizard_actions").max_height(190.0).show(ui, |ui| {
            egui::Grid::new("wizard_rows").num_columns(4).striped(true).show(ui, |ui| {
                ui.label("Case");
                ui.label("Category");
                ui.label("+/-").on_hover_text("Generate the action with both signs");
                ui.label("Use");
                ui.end_row();
                for (k, r) in self.rows.iter_mut().enumerate() {
                    ui.label(&r.name);
                    let before = r.category;
                    egui::ComboBox::from_id_salt(("wizard_cat", k)).selected_text(category_label(code, r.category)).width(190.0).show_ui(ui, |ui| {
                        for c in categories(code) {
                            ui.selectable_value(&mut r.category, c, category_label(code, c));
                        }
                    });
                    if before != r.category {
                        r.both_signs = r.category.default_both_signs();
                    }
                    ui.checkbox(&mut r.both_signs, "");
                    ui.checkbox(&mut r.include, "");
                    ui.end_row();
                }
            });
        });
        ui.add_space(6.0);
        egui::ScrollArea::vertical().id_salt("wizard_options").max_height(300.0).show(ui, |ui| match self.code {
            Code::En1990 => self.en_options_ui(ui),
            Code::Asce7 => self.asce_options_ui(ui),
        });
    }

    fn en_options_ui(&mut self, ui: &mut Ui) {
        let o = &mut self.en;
        ui.label(RichText::new("Design situations").strong());
        ui.horizontal(|ui| {
            ui.checkbox(&mut o.persistent, "ULS persistent / transient");
            ui.radio_value(&mut o.uls_method, UlsMethod::Eq610, "6.10");
            ui.radio_value(&mut o.uls_method, UlsMethod::Eq610ab, "6.10a / 6.10b");
        });
        ui.checkbox(&mut o.seismic, "Seismic (6.12b: G + E + \u{3a3}\u{3c8}2 Q)");
        ui.checkbox(&mut o.accidental, "Accidental (6.11b)");
        ui.horizontal(|ui| {
            ui.label("SLS");
            ui.checkbox(&mut o.sls_characteristic, "characteristic");
            ui.checkbox(&mut o.sls_frequent, "frequent");
            ui.checkbox(&mut o.sls_quasi_permanent, "quasi-permanent");
        });
        ui.checkbox(&mut o.favourable_permanent, "Favourable permanent action (\u{3b3}G,inf) with wind leading");
        ui.checkbox(&mut o.accidental_frequent_leading, "Accidental: frequent value \u{3c8}1 for the leading action");
        ui.checkbox(&mut o.all_subsets, "Every subset of accompanying actions (more combinations)");
        ui.add_space(4.0);
        egui::CollapsingHeader::new(RichText::new("Partial factors (NDP)").strong()).default_open(true).show(ui, |ui| {
            egui::Grid::new("en_gamma").num_columns(4).show(ui, |ui| {
                let p = &mut o.params;
                ui.label("\u{3b3}G,sup");
                ui.add(egui::DragValue::new(&mut p.gamma_g_sup).speed(0.01));
                ui.label("\u{3b3}G,inf");
                ui.add(egui::DragValue::new(&mut p.gamma_g_inf).speed(0.01));
                ui.end_row();
                ui.label("\u{3b3}Q");
                ui.add(egui::DragValue::new(&mut p.gamma_q).speed(0.01));
                ui.label("\u{3be} (6.10b)");
                ui.add(egui::DragValue::new(&mut p.xi).speed(0.01));
                ui.end_row();
                ui.label("\u{3b3}P");
                ui.add(egui::DragValue::new(&mut p.gamma_p).speed(0.01));
                ui.end_row();
            });
        });
        egui::CollapsingHeader::new(RichText::new("Combination factors \u{3c8} (Table A1.1)").strong()).default_open(false).show(ui, |ui| {
            egui::Grid::new("en_psi").num_columns(4).striped(true).show(ui, |ui| {
                ui.label("");
                ui.label("\u{3c8}0");
                ui.label("\u{3c8}1");
                ui.label("\u{3c8}2");
                ui.end_row();
                for (label, p) in o.params.psi_rows_mut() {
                    ui.label(label);
                    ui.add(egui::DragValue::new(&mut p.psi0).speed(0.01).range(0.0..=1.5));
                    ui.add(egui::DragValue::new(&mut p.psi1).speed(0.01).range(0.0..=1.5));
                    ui.add(egui::DragValue::new(&mut p.psi2).speed(0.01).range(0.0..=1.5));
                    ui.end_row();
                }
            });
            if ui.button("Restore recommended values").clicked() {
                o.params = cg::En1990Params::default();
            }
        });
        ui.horizontal(|ui| {
            ui.label("Largest number of combinations");
            ui.add(egui::DragValue::new(&mut o.max_combos).range(10..=5000));
        });
    }

    fn asce_options_ui(&mut self, ui: &mut Ui) {
        let o = &mut self.asce;
        ui.label(RichText::new("Combination sets").strong());
        ui.checkbox(&mut o.lrfd, "Strength design, LRFD (2.3, combinations 1-7)");
        ui.checkbox(&mut o.asd, "Allowable stress design, ASD (2.4)");
        ui.add_space(4.0);
        egui::Grid::new("asce_params").num_columns(2).show(ui, |ui| {
            ui.label("SDS (vertical seismic 0.2 SDS D)");
            ui.add(egui::DragValue::new(&mut o.sds).speed(0.01).range(0.0..=3.0));
            ui.end_row();
            ui.label("Redundancy factor \u{3c1}");
            ui.add(egui::DragValue::new(&mut o.rho).speed(0.01).range(1.0..=1.5));
            ui.end_row();
            ui.label("Factor on L in combinations 3, 4, 5");
            ui.add(egui::DragValue::new(&mut o.live_factor).speed(0.05).range(0.0..=1.0));
            ui.end_row();
            ui.label("Largest number of combinations");
            ui.add(egui::DragValue::new(&mut o.max_combos).range(10..=5000));
            ui.end_row();
        });
        if let Some((_, _, omega0)) = self.seismic {
            let mut on = o.overstrength.is_some();
            ui.checkbox(&mut on, format!("Seismic combinations with overstrength, Ω0 = {omega0} (12.4.3)"))
                .on_hover_text("Adds the LRFD Ω0 and ASD Ω0 groups with Ω0·QE in place of ρ·QE, for the elements the code requires them for.");
            o.overstrength = on.then_some(omega0);
        }
        ui.checkbox(&mut o.notional_in_all, "Notional loads in every combination")
            .on_hover_text("AISC 360-16 C2.2b(4): needed when Δ2nd/Δ1st > 1.7, and with the τb = 1 option of C2.3(c). Otherwise they enter the gravity-only combinations.");
        ui.label("Wind and seismic actions are generated with both signs; \u{201c}Lr or S or R\u{201d} are alternatives. Notional cases take the factor of their gravity case, in ±X and ±Y.");
    }

    fn preview_ui(&mut self, ui: &mut Ui, model: &Model) {
        let g = &self.generated;
        let groups: Vec<String> = ["ULS", "SLS", "LRFD", "ASD", "LRFD Ω0", "ASD Ω0"]
            .iter()
            .filter(|n| g.count_in(n) > 0)
            .map(|n| format!("{} {n}", g.count_in(n)))
            .collect();
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Preview: {} combination(s)", g.combos.len())).strong());
            if !groups.is_empty() {
                ui.label(format!("({})", groups.join(", ")));
            }
        });
        for w in &g.warnings {
            ui.label(RichText::new(w).color(ui.visuals().warn_fg_color));
        }
        TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .auto_shrink(false)
            .max_scroll_height(380.0)
            .column(Column::exact(34.0))
            .column(Column::initial(330.0).at_least(120.0))
            .column(Column::remainder().at_least(120.0))
            .header(20.0, |mut h| {
                h.col(|ui| {
                    ui.strong("#");
                });
                h.col(|ui| {
                    ui.strong("Name");
                });
                h.col(|ui| {
                    ui.strong("Case factors");
                });
            })
            .body(|body| {
                body.rows(18.0, g.combos.len(), |mut row| {
                    let index = row.index();
                    let c = &g.combos[index].combo;
                    row.col(|ui| {
                        ui.label((index + 1).to_string());
                    });
                    row.col(|ui| {
                        ui.monospace(&c.name);
                    });
                    row.col(|ui| {
                        let text: Vec<String> = c
                            .items
                            .iter()
                            .map(|i| match i.source {
                                ResultSource::Case(id) => format!("{} {}", model.cases.name_of(id), fmt_num(i.factor)),
                                ResultSource::Combo(id) => format!("{} {}", model.combos.name_of(id), fmt_num(i.factor)),
                            })
                            .collect();
                        ui.label(text.join(", "));
                    });
                });
            });
    }

    fn buttons_ui(&mut self, ui: &mut Ui, state: &mut State) {
        let existing = state.model.combos.values().filter(|c| cg::is_generated_name(&c.name)).count();
        let n = self.generated.combos.len();
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.envelope, "Add envelope combinations (ULS, SLS / LRFD, ASD)");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    self.open = false;
                }
                let add = ui.add_enabled(n > 0, egui::Button::new("Add to model")).on_hover_text("Adds the previewed combinations as one undoable step");
                let replace = ui
                    .add_enabled(n > 0 && existing > 0, egui::Button::new("Replace generated"))
                    .on_hover_text(format!("Removes the {existing} combination(s) made by the wizard earlier, then adds the previewed ones"));
                if add.clicked() || replace.clicked() {
                    let generated = self.generated.clone();
                    let envelope = self.envelope;
                    let replacing = replace.clicked();
                    let mut removed = 0;
                    let mut added = 0;
                    state.edit(if replacing { "Replaced generated combinations" } else { "Generated combinations" }, |m| {
                        if replacing {
                            removed = cg::remove_generated(m);
                        }
                        added = cg::add_to_model(m, &generated, envelope).len();
                    });
                    state.status = if replacing {
                        format!("Replaced {removed} generated combination(s) with {added}")
                    } else {
                        format!("Added {added} combination(s)")
                    };
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::wind::{Asce7Wind, En1991Wind, WindCode, WindLoads};

    /// Generated wind cases enter both generators as wind actions (both
    /// signs, alternatives of one another).
    #[test]
    fn generated_wind_cases_are_wind_actions() {
        let mut m = templates::space_frame(1, 6.0, 1, 6.0, 2, 3.5);
        m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
        let (_, applied) = keystone_loads::wind::generate(&mut m, &WindLoads::new(WindCode::Asce7_22(Asce7Wind::default()))).unwrap();
        for code in [Code::Asce7, Code::En1990] {
            let mut w = ComboWizard { code, ..Default::default() };
            w.sync_rows(&m);
            for r in w.rows.iter().filter(|r| applied.cases.contains(&r.case)) {
                assert_eq!(r.category, ActionCategory::Wind, "{}", r.name);
                assert!(r.both_signs);
            }
            w.regenerate();
            let uses = |case: CaseId, sign: f64| {
                w.generated.combos.iter().any(|g| g.combo.items.iter().any(|i| i.source == ResultSource::Case(case) && i.factor * sign > 0.0))
            };
            for &c in &applied.cases {
                assert!(uses(c, 1.0) && uses(c, -1.0), "{code:?}: {}", m.cases[c].name);
            }
            // Never two wind cases in one combination.
            for g in &w.generated.combos {
                let n = g.combo.items.iter().filter(|i| matches!(i.source, ResultSource::Case(c) if applied.cases.contains(&c))).count();
                assert!(n <= 1, "{}", g.combo.name);
            }
        }
        // EN wind loads too.
        let (_, en) = keystone_loads::wind::generate(&mut m, &WindLoads::new(WindCode::En1991_1_4(En1991Wind::default()))).unwrap();
        let mut w = ComboWizard::default();
        w.sync_rows(&m);
        assert!(w.rows.iter().filter(|r| en.cases.contains(&r.case)).all(|r| r.category == ActionCategory::Wind));
    }
}
