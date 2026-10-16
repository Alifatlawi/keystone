//! Define › Load patterns window: name, type, action category (EN 1990
//! imposed category, snow site, …) with its combination factors ψ shown
//! read-only, and the self-weight multiplier with a check of the total.

use super::*;
use keystone_core::loads::combination_settings::CombinationCode;
use keystone_loads::combinations as cg;

/// The categories offered for a pattern of `kind` under `code`, the first being the default.
pub(crate) fn pattern_categories(code: CombinationCode, kind: PatternType) -> Vec<ActionCategory> {
    let mut v: Vec<ActionCategory> = Vec::new();
    for c in ActionCategory::for_type(kind) {
        let c = cg::convert_category(code, c);
        if !v.contains(&c) {
            v.push(c);
        }
    }
    v
}

fn category_ui(ui: &mut Ui, k: usize, code: CombinationCode, p: &mut LoadPattern) {
    if p.notional.is_some() {
        ui.label("Notional (follows its gravity case)");
        return;
    }
    let options = pattern_categories(code, p.kind);
    let current = cg::convert_category(code, p.category());
    let mut chosen = current;
    egui::ComboBox::from_id_salt(("pat_cat", k)).selected_text(super::combo_wizard::category_label(code, current)).width(210.0).show_ui(ui, |ui| {
        for c in &options {
            ui.selectable_value(&mut chosen, *c, super::combo_wizard::category_label(code, *c));
        }
    });
    if chosen != current {
        // The default of the type is stored as "no choice", so untouched files stay the same.
        p.action = (chosen != options[0]).then_some(chosen);
    }
}

/// A line on how often the member self weight enters (the sum of the multipliers).
fn self_weight_hint(ui: &mut Ui, draft: &[(Option<PatternId>, LoadPattern)]) {
    let with: Vec<&LoadPattern> = draft.iter().map(|(_, p)| p).filter(|p| p.self_weight != 0.0).collect();
    let total: f64 = with.iter().map(|p| p.self_weight).sum();
    let names = with.iter().map(|p| format!("{} (×{})", p.name, fmt_num(p.self_weight))).collect::<Vec<_>>().join(", ");
    if with.is_empty() {
        ui.colored_label(ui.visuals().warn_fg_color, "No pattern includes the self weight of the members: set the multiplier to 1 in the dead load pattern.");
    } else if (total - 1.0).abs() > 1e-9 {
        ui.colored_label(ui.visuals().warn_fg_color, format!("The self weight is counted {} times in total: {names}. Usually it is 1 in one permanent pattern.", fmt_num(total)));
    } else {
        ui.label(RichText::new(format!("Self weight of the members: {names}.")).small().weak());
    }
}

#[derive(Default)]
pub struct PatternsDialog {
    pub open: bool,
    draft: Vec<(Option<PatternId>, LoadPattern)>,
    loaded: bool,
    auto_case: bool,
    /// A close waiting for an answer about unapplied edits.
    unsaved: widgets::Unsaved<()>,
}

impl PatternsDialog {
    /// The working copy differs from the model's patterns.
    fn dirty(&self, state: &State) -> bool {
        self.loaded && !self.draft.iter().map(|(id, p)| (*id, p)).eq(state.model.patterns.iter().map(|(id, p)| (Some(id), p)))
    }

    fn close(&mut self) {
        self.open = false;
        self.loaded = false;
        self.unsaved.clear();
    }

    /// Why the working copy cannot be applied.
    fn error(&self) -> Option<&'static str> {
        let names: std::collections::BTreeSet<&str> = self.draft.iter().map(|(_, p)| p.name.as_str()).collect();
        (names.len() != self.draft.len() || self.draft.iter().any(|(_, p)| p.name.trim().is_empty())).then_some("Pattern names must be unique and non-empty")
    }

    /// Applies the working copy (one undo step); false when it cannot be.
    fn apply(&mut self, state: &mut State) -> bool {
        if let Some(e) = self.error() {
            state.status = e.into();
            return false;
        }
        if !self.dirty(state) {
            return true;
        }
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
                        let (id, _) = m.add_pattern_with_case(&p.name, p.kind, p.self_weight);
                        m.patterns[id] = p;
                    }
                    None => {
                        m.patterns.insert(p);
                    }
                }
            }
        });
        self.loaded = false;
        true
    }

    /// "… has changes that are not applied" after the title-bar close.
    fn prompt(&mut self, ui: &mut Ui, state: &mut State) {
        match self.unsaved.prompt(ui, "Load patterns") {
            Some((widgets::Answer::Apply, _)) => {
                if self.apply(state) {
                    self.close();
                }
            }
            Some((widgets::Answer::Discard, _)) => self.close(),
            _ => {}
        }
    }

    /// OK, Apply, Cancel or the title-bar close.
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
        let mut footer = None;
        let code = state.model.combination_settings.as_ref().map_or(CombinationCode::En1990, |s| s.code);
        let params = state.model.combination_settings.as_ref().map(|s| s.en1990.params.clone()).unwrap_or_default();
        crate::util::dialog(ctx, "Load patterns").open(&mut open).default_width(720.0).show(ctx, |ui| {
            self.prompt(ui, state);
            widgets::window_body(ui, |ui| {
                let mut remove = None;
                ui.horizontal(|ui| {
                    ui.label("Action categories for");
                    ui.label(RichText::new(code.label()).strong());
                    ui.label(RichText::new("(the standard of the combination wizard; \u{3c8} by EN 1990 Table A1.1, read-only here)").small().weak());
                });
                egui::Grid::new("patterns").num_columns(9).striped(true).show(ui, |ui| {
                    ui.strong("Name");
                    ui.strong("Type");
                    ui.strong("Action category");
                    ui.strong("\u{3c8}0");
                    ui.strong("\u{3c8}1");
                    ui.strong("\u{3c8}2");
                    ui.strong("Self-weight ×").on_hover_text("Multiplier on the self weight of the members, acting downwards. Usually 1 in exactly one permanent pattern.");
                    ui.label("");
                    ui.label("");
                    ui.end_row();
                    for (k, (id, p)) in self.draft.iter_mut().enumerate() {
                        ui.add_sized([110.0, 20.0], egui::TextEdit::singleline(&mut p.name));
                        let before = p.kind;
                        egui::ComboBox::from_id_salt(("pat_type", k)).selected_text(p.kind.label()).show_ui(ui, |ui| {
                            for t in PatternType::ALL {
                                ui.selectable_value(&mut p.kind, t, t.label());
                            }
                        });
                        if before != p.kind {
                            p.action = None;
                        }
                        category_ui(ui, k, code, p);
                        let cat = cg::convert_category(code, p.category());
                        let variable = !cat.is_permanent() && !matches!(cat, ActionCategory::Seismic | ActionCategory::Accidental) && p.notional.is_none();
                        if variable {
                            let psi = params.psi(cat);
                            for v in [psi.psi0, psi.psi1, psi.psi2] {
                                ui.label(fmt_num(v));
                            }
                        } else {
                            for _ in 0..3 {
                                ui.label(RichText::new("—").weak());
                            }
                        }
                        ui.add(egui::DragValue::new(&mut p.self_weight).speed(0.05));
                        if ui.small_button("x").clicked() {
                            remove = Some(k);
                        }
                        if id.is_some_and(|id| state.model.seismic.as_ref().is_some_and(|s| s.is_generated_pattern(id))) {
                            ui.label(RichText::new("generated").small().weak()).on_hover_text("Seismic loads: regenerate them in Define › Seismic loads…");
                        } else if id.is_some_and(|id| state.model.wind.as_ref().is_some_and(|w| w.is_generated_pattern(id))) {
                            ui.label(RichText::new("generated").small().weak()).on_hover_text("Wind loads: regenerate them in Define › Wind loads…");
                        } else if id.is_some_and(|id| state.model.snow.as_ref().is_some_and(|w| w.is_generated_pattern(id))) {
                            ui.label(RichText::new("generated").small().weak()).on_hover_text("Snow loads: regenerate them in Define › Snow loads…");
                        } else {
                            ui.label("");
                        }
                        ui.end_row();
                    }
                });
                self_weight_hint(ui, &self.draft);
                if let Some(k) = remove {
                    self.draft.remove(k);
                }
                ui.horizontal(|ui| {
                    if ui.button("Add pattern").clicked() {
                        let n = self.draft.len() + 1;
                        self.draft.push((None, LoadPattern { name: format!("PAT{n}"), kind: PatternType::Other, self_weight: 0.0, notional: None, action: None }));
                    }
                    ui.checkbox(&mut self.auto_case, "Create a load case for new patterns");
                });
            });
            footer = widgets::edit_footer(ui, self.dirty(state), self.error());
        });
        self.finish(footer, open, state);
    }
}
