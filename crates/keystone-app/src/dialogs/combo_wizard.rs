//! Combination wizard (Define > Combination wizard…): shows how each load case
//! enters (action category from its pattern, signs, action group, seismic
//! direction), generates the EN 1990 or ASCE 7 combinations from the code rules
//! in `keystone_loads::combinations`, previews them and adds them to the model.
//!
//! The settings are saved with the model (`Model::combination_settings`) when
//! combinations are added or replaced, so the wizard reopens as it was left and
//! "Replace generated" reproduces the same combinations.

use crate::state::State;
use eframe::egui::{self, Context, RichText, Ui};
use egui_extras::{Column, TableBuilder};
use keystone_core::loads::combination_settings::{CombinationCode, PlanDirection};
use keystone_core::*;
use keystone_loads::combinations::{
    self as cg, ActionGroup, ActionRelation, CaseAction, CombinationSettings, Generated, SeismicDirections, SnowSite, UlsMethod,
};

#[derive(Default)]
pub struct ComboWizard {
    pub open: bool,
    settings: CombinationSettings,
    rows: Vec<CaseAction>,
    generated: Generated,
    /// SDS, ρ and Ω0 of the model's ASCE 7 seismic loads, taken over when the
    /// wizard opens (Define › Seismic loads…).
    seismic: Option<(f64, f64, f64)>,
    /// Why the SDS of Ev differs from the definition's SDS (ASCE 7-22 12.8.1.3).
    ev_note: Option<String>,
    loaded: bool,
}

/// The category names offered for a code.
fn categories(code: CombinationCode) -> Vec<ActionCategory> {
    match code {
        CombinationCode::En1990 => ActionCategory::all().into_iter().filter(|c| !matches!(c, ActionCategory::Live | ActionCategory::RoofLive)).collect(),
        CombinationCode::Asce7 => vec![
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

pub(crate) fn category_label(code: CombinationCode, c: ActionCategory) -> String {
    match (code, c) {
        (CombinationCode::Asce7, ActionCategory::Snow(_)) => "Snow (S)".into(),
        (CombinationCode::Asce7, ActionCategory::Permanent) => "Dead (D)".into(),
        (CombinationCode::Asce7, ActionCategory::Other) => "Rain / other (R)".into(),
        _ => c.label(),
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
        self.loaded = false;
    }

    /// Takes the saved settings (or new ones) and the per-case entries from the model.
    fn load(&mut self, model: &Model) {
        // Without saved settings: the combination standard of the project
        // standards (Define › Project standards…), else EN 1990.
        self.settings = model.combination_settings.clone().unwrap_or_else(|| {
            match model.standards.as_ref().and_then(|s| s.combination) {
                Some(code) => cg::standard_template_settings(model, code),
                None => Default::default(),
            }
        });
        self.rows = cg::case_actions(model, &self.settings);
        // E = ρ·QE ± 0.2·SDS·D: take SDS, ρ and Ω0 from the generated seismic loads.
        self.seismic = keystone_loads::seismic::combination_hint(model);
        self.ev_note = keystone_loads::seismic::vertical_sds_note(model);
        if let Some((sds, rho, _)) = self.seismic {
            self.settings.asce7.sds = sds;
            self.settings.asce7.rho = rho;
        }
        self.loaded = true;
    }

    /// Keeps one row per combinable case, preserving the rows of cases still there.
    fn sync_rows(&mut self, model: &Model) {
        let wanted: Vec<CaseId> = model.cases.iter().filter(|(_, c)| c.is_combinable()).map(|(id, _)| id).collect();
        if self.rows.len() == wanted.len() && self.rows.iter().zip(&wanted).all(|(r, &id)| r.case == id) {
            return;
        }
        let old = std::mem::take(&mut self.rows);
        let mut draft = self.settings.clone();
        draft.actions = old;
        self.rows = cg::case_actions(model, &draft);
    }

    fn regenerate(&mut self, model: &Model) {
        self.generated = cg::generate_for(model, &self.settings, &self.rows);
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if !self.loaded {
            self.load(&state.model);
        }
        self.sync_rows(&state.model);
        let mut open = true;
        crate::util::dialog(ctx, "Combination wizard").open(&mut open).default_size([1100.0, 600.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(500.0);
                    self.settings_ui(ui, &state.model);
                });
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    self.regenerate(&state.model);
                    self.preview_ui(ui, &state.model);
                });
            });
            ui.separator();
            self.buttons_ui(ui, state);
        });
        self.open = open && self.open;
    }

    fn settings_ui(&mut self, ui: &mut Ui, model: &Model) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Code").strong());
            let before = self.settings.code;
            ui.radio_value(&mut self.settings.code, CombinationCode::En1990, "EN 1990");
            ui.radio_value(&mut self.settings.code, CombinationCode::Asce7, "ASCE 7-22");
            if before != self.settings.code {
                for r in &mut self.rows {
                    r.category = cg::convert_category(self.settings.code, r.category);
                }
            }
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Actions").strong());
        ui.label(
            RichText::new("A case that applies one pattern takes the pattern's category (Define › Load patterns); a change here is saved on the pattern.")
                .small()
                .weak(),
        );
        let code = self.settings.code;
        egui::ScrollArea::vertical().id_salt("wizard_actions").max_height(200.0).show(ui, |ui| {
            egui::Grid::new("wizard_rows").num_columns(6).striped(true).show(ui, |ui| {
                ui.label("Case");
                ui.label("Category");
                ui.label("+/-").on_hover_text("Generate the action with both signs");
                ui.label("Use");
                ui.label("Group").on_hover_text("Cases with the same group name form one action: acting together or as alternatives (set below)");
                ui.label("Dir").on_hover_text("Horizontal direction of a seismic case, for the directional combination");
                ui.end_row();
                for (k, r) in self.rows.iter_mut().enumerate() {
                    ui.label(model.cases.name_of(r.case));
                    if matches!(r.category, ActionCategory::Notional { .. }) {
                        ui.label(category_label(code, r.category)).on_hover_text("Notional loads follow their gravity case");
                    } else {
                        let before = r.category;
                        egui::ComboBox::from_id_salt(("wizard_cat", k)).selected_text(category_label(code, r.category)).width(190.0).show_ui(ui, |ui| {
                            for c in categories(code) {
                                ui.selectable_value(&mut r.category, c, category_label(code, c));
                            }
                        });
                        if before != r.category {
                            r.both_signs = r.category.default_both_signs();
                            if r.category != ActionCategory::Seismic {
                                r.direction = None;
                            }
                        }
                    }
                    ui.checkbox(&mut r.both_signs, "");
                    ui.checkbox(&mut r.include, "");
                    let mut group = r.group.clone().unwrap_or_default();
                    if ui.add(egui::TextEdit::singleline(&mut group).desired_width(64.0).id_salt(("wizard_group", k))).changed() {
                        let g = group.trim().to_string();
                        r.group = (!g.is_empty()).then_some(g);
                    }
                    if r.category == ActionCategory::Seismic {
                        let text = r.direction.map_or("—", |d| d.label());
                        egui::ComboBox::from_id_salt(("wizard_dir", k)).selected_text(text).width(44.0).show_ui(ui, |ui| {
                            ui.selectable_value(&mut r.direction, None, "—");
                            ui.selectable_value(&mut r.direction, Some(PlanDirection::X), "X");
                            ui.selectable_value(&mut r.direction, Some(PlanDirection::Y), "Y");
                        });
                    } else {
                        ui.label("");
                    }
                    ui.end_row();
                }
            });
        });
        self.groups_ui(ui);
        ui.add_space(6.0);
        egui::ScrollArea::vertical().id_salt("wizard_options").max_height(300.0).show(ui, |ui| match self.settings.code {
            CombinationCode::En1990 => self.en_options_ui(ui),
            CombinationCode::Asce7 => self.asce_options_ui(ui),
        });
    }

    /// The action groups in use, each with its relation.
    fn groups_ui(&mut self, ui: &mut Ui) {
        let mut used: Vec<String> = Vec::new();
        for r in &self.rows {
            if let Some(g) = &r.group {
                if !used.contains(g) {
                    used.push(g.clone());
                }
            }
        }
        for name in &used {
            if self.settings.group(name).is_none() {
                // Wind or seismic directions are alternatives; parts of a load act together.
                let alternative = self.rows.iter().find(|r| r.group.as_ref() == Some(name)).is_some_and(|r| r.category.is_alternative_kind())
                    || keystone_loads::combinations::default_relation(name) == ActionRelation::Alternatives;
                let relation = if alternative { ActionRelation::Alternatives } else { ActionRelation::Together };
                self.settings.groups.push(ActionGroup { name: name.clone(), relation });
            }
        }
        if used.is_empty() {
            return;
        }
        ui.add_space(4.0);
        ui.label(RichText::new("Action groups").strong());
        egui::Grid::new("wizard_groups").num_columns(3).show(ui, |ui| {
            for g in self.settings.groups.iter_mut().filter(|g| used.contains(&g.name)) {
                let n = self.rows.iter().filter(|r| r.group.as_ref() == Some(&g.name)).count();
                ui.label(format!("{} ({n} case{})", g.name, if n == 1 { "" } else { "s" }));
                for rel in ActionRelation::ALL {
                    ui.radio_value(&mut g.relation, rel, rel.label());
                }
                ui.end_row();
            }
        });
    }

    fn seismic_directions_ui(ui: &mut Ui, value: &mut SeismicDirections, rows: &[CaseAction], choices: &[SeismicDirections]) {
        let has = |d| rows.iter().any(|r| r.include && r.category == ActionCategory::Seismic && r.direction == Some(d));
        let both = has(PlanDirection::X) && has(PlanDirection::Y);
        ui.horizontal(|ui| {
            ui.label("Seismic X and Y cases");
            ui.add_enabled_ui(both, |ui| {
                egui::ComboBox::from_id_salt("wizard_seismic_dirs").selected_text(value.label()).width(230.0).show_ui(ui, |ui| {
                    for &d in choices {
                        ui.selectable_value(value, d, d.label());
                    }
                });
            });
        })
        .response
        .on_hover_text("EN 1998-1 4.3.3.5.1: SRSS of the directions, or EEdx + 0.30 EEdy and 0.30 EEdx + EEdy. ASCE 7-22 12.5.1.2: orthogonal directional combination, 100 % + 30 % (required by 12.5.3 / 12.5.4 for the structures listed there).");
    }

    fn en_options_ui(&mut self, ui: &mut Ui) {
        let o = &mut self.settings.en1990;
        ui.label(RichText::new("Design situations").strong());
        ui.horizontal(|ui| {
            ui.checkbox(&mut o.persistent, "ULS persistent / transient");
            ui.radio_value(&mut o.uls_method, UlsMethod::Eq610, "6.10");
            ui.radio_value(&mut o.uls_method, UlsMethod::Eq610ab, "6.10a / 6.10b");
        });
        ui.checkbox(&mut o.seismic, "Seismic (6.12b: G + E + \u{3a3}\u{3c8}2 Q)");
        Self::seismic_directions_ui(ui, &mut o.seismic_directions, &self.rows, &SeismicDirections::ALL);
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
        let o = &mut self.settings.asce7;
        ui.label(RichText::new("Combination sets").strong());
        ui.checkbox(&mut o.lrfd, "Strength design, LRFD (2.3.1, 2.3.6: combinations 1-7)");
        ui.label(RichText::new("Snow S is the strength-level load of ASCE 7-22: 1.0S, 0.3S, 0.15S (LRFD), 0.7S, 0.1S (ASD).").small().weak());
        ui.checkbox(&mut o.asd, "Allowable stress design, ASD (2.4.1, 2.4.5: combinations 1-10)");
        ui.add_space(4.0);
        egui::Grid::new("asce_params").num_columns(2).show(ui, |ui| {
            ui.label("SDS (vertical seismic 0.2 SDS D)");
            let r = ui.add(egui::DragValue::new(&mut o.sds).speed(0.01).range(0.0..=3.0));
            if let Some(n) = &self.ev_note {
                r.on_hover_text(n.as_str());
            }
            ui.end_row();
            ui.label("Redundancy factor \u{3c1}");
            ui.add(egui::DragValue::new(&mut o.rho).speed(0.01).range(1.0..=1.5));
            ui.end_row();
            ui.label("Factor on L in combinations 3, 4, 6");
            ui.add(egui::DragValue::new(&mut o.live_factor).speed(0.05).range(0.0..=1.0));
            ui.end_row();
            ui.label("Largest number of combinations");
            ui.add(egui::DragValue::new(&mut o.max_combos).range(10..=5000));
            ui.end_row();
        });
        Self::seismic_directions_ui(ui, &mut o.seismic_directions, &self.rows, &[SeismicDirections::Alternatives, SeismicDirections::Percent30]);
        if let Some((_, _, omega0)) = self.seismic {
            let mut on = o.overstrength.is_some();
            ui.checkbox(&mut on, format!("Seismic combinations with overstrength, Ω0 = {omega0} (12.4.3)"))
                .on_hover_text("Adds the LRFD Ω0 and ASD Ω0 groups with Ω0·QE in place of ρ·QE, for the elements the code requires them for.");
            o.overstrength = on.then_some(omega0);
        }
        ui.checkbox(&mut o.notional_in_all, "Notional loads in every combination")
            .on_hover_text("AISC 360-16 C2.2b(4): needed when Δ2nd/Δ1st > 1.7, and with the τb = 1 option of C2.3(c). Otherwise they enter the gravity-only combinations.");
        ui.label("Wind and static seismic actions are generated with both signs; \u{201c}Lr or S or R\u{201d} are alternatives. Notional cases take the factor of their gravity case, in ±X and ±Y.");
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
        if !g.aux.is_empty() {
            ui.label(RichText::new(format!("plus {} SRSS combination(s) of the seismic directions", g.aux.len())).small());
        }
        for w in &g.warnings {
            ui.label(RichText::new(w).color(ui.visuals().warn_fg_color));
        }
        let name_of = |s: ResultSource| -> String {
            match s {
                ResultSource::Case(id) => model.cases.name_of(id).to_string(),
                ResultSource::Combo(id) => g.aux_of(id).map_or_else(|| model.combos.name_of(id).to_string(), |c| c.name.clone()),
            }
        };
        TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .auto_shrink(false)
            .max_scroll_height(400.0)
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
                        let text: Vec<String> = c.items.iter().map(|i| format!("{} {}", name_of(i.source), fmt_num(i.factor))).collect();
                        ui.label(text.join(", "));
                    });
                });
            });
    }

    fn buttons_ui(&mut self, ui: &mut Ui, state: &mut State) {
        let existing = cg::generated_ids(&state.model).len();
        let n = self.generated.combos.len();
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.settings.envelope, "Add envelope combinations (ULS, SLS / LRFD, ASD)");
            ui.label(RichText::new("The settings are saved with the model when combinations are added or replaced.").small().weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    self.open = false;
                }
                let add = ui.add_enabled(n > 0, egui::Button::new("Add to model")).on_hover_text("Adds the previewed combinations as one undoable step");
                let replace = ui
                    .add_enabled(n > 0 && existing > 0, egui::Button::new("Replace generated"))
                    .on_hover_text(format!("Removes the {existing} combination(s) made by the wizard earlier, then adds the previewed ones"));
                if add.clicked() || replace.clicked() {
                    let settings = self.settings.clone();
                    let rows = self.rows.clone();
                    let replacing = replace.clicked();
                    let mut applied = cg::Applied::default();
                    state.edit(if replacing { "Replaced generated combinations" } else { "Generated combinations" }, |m| {
                        applied = cg::apply(m, settings, rows, replacing);
                    });
                    state.status = if replacing {
                        format!("Replaced {} generated combination(s) with {}", applied.removed, applied.added)
                    } else {
                        format!("Added {} combination(s)", applied.added)
                    };
                    // Pick up what was saved (pattern categories, groups in use).
                    self.load(&state.model);
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::wind::{Asce7Wind, En1991Wind, WindCode, WindLoads};

    fn wizard(code: CombinationCode, m: &Model) -> ComboWizard {
        let mut w = ComboWizard::default();
        w.load(m);
        if w.settings.code != code {
            w.settings.code = code;
            for r in &mut w.rows {
                r.category = cg::convert_category(code, r.category);
            }
        }
        w
    }

    /// Generated wind cases enter both generators as wind actions (both
    /// signs, alternatives of one another).
    #[test]
    fn generated_wind_cases_are_wind_actions() {
        let mut m = templates::space_frame(1, 6.0, 1, 6.0, 2, 3.5);
        m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
        let (_, applied) = keystone_loads::wind::generate(&mut m, &WindLoads::new(WindCode::Asce7_22(Asce7Wind::default()))).unwrap();
        for code in [CombinationCode::Asce7, CombinationCode::En1990] {
            let mut w = wizard(code, &m);
            for r in w.rows.iter().filter(|r| applied.cases.contains(&r.case)) {
                assert_eq!(r.category, ActionCategory::Wind, "{}", m.cases[r.case].name);
                assert!(r.both_signs);
            }
            w.regenerate(&m);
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
        let w = wizard(CombinationCode::En1990, &m);
        assert!(w.rows.iter().filter(|r| en.cases.contains(&r.case)).all(|r| r.category == ActionCategory::Wind));
    }

    /// Reopening the wizard shows what was saved: the imposed category chosen
    /// for a live case (stored on its pattern), the options and the groups;
    /// replacing then reproduces exactly the same combinations.
    #[test]
    fn reopening_keeps_settings_and_regenerates_the_same() {
        let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
        m.combination_settings = None;
        let mut w = wizard(CombinationCode::En1990, &m);
        let live = m.cases.find("LIVE").unwrap();
        let r = w.rows.iter_mut().find(|r| r.case == live).unwrap();
        assert_eq!(r.category, ActionCategory::Imposed(ImposedCategory::B), "the default of a Live pattern");
        r.category = ActionCategory::Imposed(ImposedCategory::E);
        w.settings.en1990.uls_method = UlsMethod::Eq610ab;
        w.settings.en1990.sls_frequent = false;
        let rows = w.rows.clone();
        let applied = cg::apply(&mut m, w.settings.clone(), rows, false);
        assert!(applied.added > 0);
        let first: Vec<Combination> = cg::generated_ids(&m).into_iter().map(|id| m.combos[id].clone()).collect();
        assert!(first.iter().any(|c| c.name.contains("Q(E)")), "category E used");
        // The pattern carries the category now.
        let lp = m.patterns.find("LIVE").unwrap();
        assert_eq!(m.patterns[lp].action, Some(ActionCategory::Imposed(ImposedCategory::E)));
        // A fresh wizard (as after reopening the file) shows the same settings.
        let text = keystone_io::to_string(&m).unwrap();
        let mut m2 = keystone_io::from_str(&text).unwrap();
        let w2 = wizard(CombinationCode::En1990, &m2);
        assert_eq!(w2.settings.en1990.uls_method, UlsMethod::Eq610ab);
        assert!(!w2.settings.en1990.sls_frequent);
        assert_eq!(w2.rows.iter().find(|r| r.case == live).unwrap().category, ActionCategory::Imposed(ImposedCategory::E));
        // Replace reproduces the same set (ψ of category E, not B).
        cg::apply(&mut m2, w2.settings.clone(), w2.rows.clone(), true);
        let second: Vec<Combination> = cg::generated_ids(&m2).into_iter().map(|id| m2.combos[id].clone()).collect();
        assert_eq!(first.len(), second.len());
        for (a, b) in first.iter().zip(&second) {
            assert_eq!(a.name, b.name);
            assert_eq!(a.kind, b.kind);
            assert_eq!(a.items.len(), b.items.len());
        }
        // And so does regenerate.
        let n = cg::regenerate(&mut m2).unwrap();
        assert_eq!(n.added, first.len());
    }
}
