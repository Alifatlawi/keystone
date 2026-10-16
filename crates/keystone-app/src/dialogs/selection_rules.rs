//! Select › Rule-based selection…: build a rule (object kinds and conditions
//! joined by and/or), see live how many objects it matches, use it as a
//! selection or a visibility, and save it with the model as a named
//! selection (which the navigator and the table editor's filter offer).

use super::*;
use super::groups::{hide, select, show_only};
use keystone_core::groups::{
    Condition, ConditionKind, DesignStatus, Join, ObjectKind, ObjectSet, Orientation, RuleCondition, SelectionRule, SupportKind,
};
use keystone_session::SelectMode;

pub struct RulesDialog {
    pub open: bool,
    /// The rule being edited.
    pub rule: SelectionRule,
    /// The saved selection the rule was loaded from.
    pub saved: Option<SelectionRuleId>,
    /// Key (model and results revisions, design runs), rule and its matches.
    cache: Option<((u64, u64, u64), SelectionRule, ObjectSet)>,
}

impl Default for RulesDialog {
    fn default() -> Self {
        Self { open: false, rule: SelectionRule::new("", &[ObjectKind::Frame], Vec::new()), saved: None, cache: None }
    }
}

impl RulesDialog {
    /// Opens the window with a new rule (frames, one condition).
    pub fn open_new(&mut self, state: &State) {
        self.open = true;
        if self.rule.conditions.is_empty() && self.saved.is_none() {
            self.rule = SelectionRule::new(
                state.session.next_selection_rule_name(),
                &[ObjectKind::Frame],
                vec![RuleCondition::and(ConditionKind::Section.default_condition(&state.model))],
            );
        }
    }

    /// Opens the window at saved selection `id`.
    pub fn load(&mut self, state: &State, id: SelectionRuleId) {
        if let Some(r) = state.model.selection_rules.get(id) {
            self.rule = r.clone();
            self.saved = Some(id);
            self.open = true;
        }
    }

    /// The objects the rule matches now (cached).
    pub fn matches(&mut self, state: &State) -> ObjectSet {
        let key = (state.model_rev, state.results_rev, state.design.rev);
        if let Some((k, r, set)) = &self.cache {
            if *k == key && *r == self.rule {
                return set.clone();
            }
        }
        let set = state.session.evaluate_rule(&self.rule);
        self.cache = Some((key, self.rule.clone(), set.clone()));
        set
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let mut open = true;
        crate::util::dialog(ctx, "Rule-based selection").open(&mut open).default_width(560.0).show(ctx, |ui| self.ui(ui, state));
        self.open = open;
    }

    fn ui(&mut self, ui: &mut Ui, state: &mut State) {
        if self.saved.is_some_and(|id| !state.model.selection_rules.contains(id)) {
            self.saved = None;
        }
        // ---- saved selections ----
        ui.horizontal(|ui| {
            ui.label("Saved");
            let current = self.saved.map(|id| state.model.selection_rules.name_of(id).to_string()).unwrap_or_else(|| "(not saved)".into());
            let mut load = None;
            egui::ComboBox::from_id_salt("saved_rules").selected_text(current).width(180.0).show_ui(ui, |ui| {
                for (id, r) in state.model.selection_rules.iter() {
                    if ui.selectable_label(self.saved == Some(id), &r.name).clicked() {
                        load = Some(id);
                    }
                }
            });
            if let Some(id) = load {
                self.load(state, id);
            }
            if ui.button("New rule").clicked() {
                self.saved = None;
                self.rule.conditions.clear();
                self.open_new(state);
            }
            if let Some(id) = self.saved {
                if ui.button("Delete saved").on_hover_text("Delete this saved selection (can be undone)").clicked() {
                    let r = state.session.delete_selection_rules(&[id]);
                    state.apply(r);
                    self.saved = None;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut self.rule.name).desired_width(200.0));
        });
        ui.horizontal(|ui| {
            ui.label("Objects");
            for k in ObjectKind::ALL {
                let mut on = self.rule.looks_at(k);
                if ui.checkbox(&mut on, k.label()).changed() {
                    if on {
                        self.rule.kinds.push(k);
                        self.rule.kinds.sort();
                    } else {
                        self.rule.kinds.retain(|&x| x != k);
                    }
                }
            }
        });
        ui.separator();

        // ---- conditions ----
        let u = state.units();
        let m = &state.session.model;
        let mut remove = None;
        egui::ScrollArea::vertical().max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
            for (k, c) in self.rule.conditions.iter_mut().enumerate() {
                ui.push_id(k, |ui| {
                    ui.horizontal(|ui| {
                        if k == 0 {
                            ui.add_sized([52.0, 18.0], egui::Label::new("where"));
                        } else {
                            egui::ComboBox::from_id_salt("join").selected_text(c.join.label()).width(44.0).show_ui(ui, |ui| {
                                ui.selectable_value(&mut c.join, Join::And, "and");
                                ui.selectable_value(&mut c.join, Join::Or, "or");
                            });
                        }
                        ui.checkbox(&mut c.negate, "not");
                        let kind = c.test.kind();
                        egui::ComboBox::from_id_salt("kind").selected_text(kind.label()).width(110.0).show_ui(ui, |ui| {
                            for k in ConditionKind::ALL {
                                if ui.selectable_label(k == kind, k.label()).clicked() && k != kind {
                                    c.test = k.default_condition(m);
                                }
                            }
                        });
                        if ui.small_button("x").on_hover_text("Remove this condition").clicked() {
                            remove = Some(k);
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(60.0);
                        condition_editor(ui, &mut c.test, m, &u);
                    });
                });
            }
        });
        if let Some(k) = remove {
            self.rule.conditions.remove(k);
        }
        if ui.button("Add condition").clicked() {
            let test = ConditionKind::Label.default_condition(m);
            self.rule.conditions.push(RuleCondition::and(test));
        }
        ui.label(RichText::new("\"and\" binds tighter than \"or\": a and b or c means (a and b) or c. A condition that does not apply to an object kind is false for it.").weak().size(11.0));
        ui.separator();

        // ---- statistics ----
        ui.label(RichText::new(self.rule.describe(m)).italics());
        for w in self.rule.missing_references(m) {
            ui.colored_label(ui.visuals().warn_fg_color, w);
        }
        for c in &self.rule.conditions {
            let kind = c.test.kind();
            if !self.rule.kinds.iter().any(|&k| kind.applies_to(k)) {
                ui.colored_label(ui.visuals().warn_fg_color, format!("{} applies to none of the chosen object kinds", kind.label()));
            }
        }
        let objects = self.matches(state);
        ui.label(RichText::new(format!("Matches: {}", objects.summary())).strong());
        let what = if self.rule.name.trim().is_empty() { "rule".to_string() } else { format!("rule {}", self.rule.name.trim()) };
        ui.horizontal_wrapped(|ui| {
            let any = !objects.is_empty();
            if ui.add_enabled(any, egui::Button::new("Select")).clicked() {
                select(state, &objects, SelectMode::Replace, &what);
            }
            if ui.add_enabled(any, egui::Button::new("Add to selection")).clicked() {
                select(state, &objects, SelectMode::Add, &what);
            }
            if ui.add_enabled(any, egui::Button::new("Deselect")).clicked() {
                select(state, &objects, SelectMode::Remove, &what);
            }
            ui.separator();
            if ui.add_enabled(any, egui::Button::new("Show only")).on_hover_text("Visibility: hide everything else in the active window").clicked() {
                show_only(state, &objects, &format!("the objects of the {what}"));
            }
            if ui.add_enabled(any, egui::Button::new("Hide")).on_hover_text("Hide the matching objects in the active window").clicked() {
                hide(state, &objects, &format!("the objects of the {what}"));
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Save as named selection").on_hover_text("Save the rule with the model under its name (a new saved selection)").clicked() {
                if state.model.selection_rules.find(self.rule.name.trim()).is_some() || self.rule.name.trim().is_empty() {
                    self.rule.name = state.session.next_selection_rule_name();
                }
                let r = state.session.save_selection_rule(None, &self.rule);
                let ok = matches!(r, Ok(Some(_)));
                state.apply(r);
                if ok {
                    self.saved = state.model.selection_rules.find(self.rule.name.trim());
                }
            }
            if let Some(id) = self.saved {
                let changed = state.model.selection_rules.get(id) != Some(&self.rule);
                if ui.add_enabled(changed, egui::Button::new("Update saved")).on_hover_text("Replace the saved selection with this rule").clicked() {
                    let r = state.session.save_selection_rule(Some(id), &self.rule);
                    state.apply(r);
                }
            }
        });
    }
}

/// An open-ended range of an SI quantity: a tick and a value per end.
fn range_editor(ui: &mut Ui, min: &mut Option<f64>, max: &mut Option<f64>, q: Option<Quantity>, u: &UnitSystem) {
    for (label, end) in [("from", min), ("to", max)] {
        let mut on = end.is_some();
        if ui.checkbox(&mut on, label).changed() {
            *end = on.then_some(end.unwrap_or(0.0));
        }
        if let Some(v) = end {
            match q {
                Some(q) => {
                    widgets::quantity(ui, v, q, u);
                }
                None => {
                    ui.add(egui::DragValue::new(v).speed(0.01).max_decimals(4));
                }
            }
        }
    }
}

fn point_editor(ui: &mut Ui, p: &mut [f64; 3], u: &UnitSystem) {
    for v in p.iter_mut() {
        widgets::quantity(ui, v, Quantity::Length, u);
    }
}

/// Editor of a condition's values.
fn condition_editor(ui: &mut Ui, c: &mut Condition, m: &Model, u: &UnitSystem) {
    match c {
        Condition::Section(id) => {
            let mut sel = Some(*id);
            if widgets::pick(ui, "rule_section", &mut sel, &m.sections) {
                *id = sel.unwrap_or(*id);
            }
        }
        Condition::ShellSection(id) => {
            let mut sel = Some(*id);
            if widgets::pick(ui, "rule_shell", &mut sel, &m.shell_sections) {
                *id = sel.unwrap_or(*id);
            }
        }
        Condition::Material(id) => {
            let mut sel = Some(*id);
            if widgets::pick(ui, "rule_material", &mut sel, &m.materials) {
                *id = sel.unwrap_or(*id);
            }
        }
        Condition::InGroup(id) => {
            if m.groups.is_empty() {
                ui.label(RichText::new("No groups (Define > Groups…)").weak());
            }
            let mut sel = Some(*id);
            if widgets::pick(ui, "rule_group", &mut sel, &m.groups) {
                *id = sel.unwrap_or(*id);
            }
        }
        Condition::Orientation(o) => {
            egui::ComboBox::from_id_salt("rule_orientation").selected_text(o.label()).show_ui(ui, |ui| {
                for x in Orientation::ALL {
                    ui.selectable_value(o, x, x.label());
                }
            });
        }
        Condition::Support(s) => {
            egui::ComboBox::from_id_salt("rule_support").selected_text(s.label()).show_ui(ui, |ui| {
                for x in SupportKind::ALL {
                    ui.selectable_value(s, x, x.label());
                }
            });
        }
        Condition::DesignStatus(s) => {
            egui::ComboBox::from_id_salt("rule_status").selected_text(s.label()).show_ui(ui, |ui| {
                for x in DesignStatus::ALL {
                    ui.selectable_value(s, x, x.label());
                }
            });
            ui.label(RichText::new("(needs current design results)").weak());
        }
        Condition::HasLoad(p) => {
            let text = p.map(|p| m.patterns.name_of(p).to_string()).unwrap_or_else(|| "any pattern".into());
            egui::ComboBox::from_id_salt("rule_pattern").selected_text(text).show_ui(ui, |ui| {
                ui.selectable_value(p, None, "any pattern");
                for (id, x) in m.patterns.iter() {
                    ui.selectable_value(p, Some(id), &x.name);
                }
            });
        }
        Condition::Length { min, max } | Condition::Elevation { min, max } => range_editor(ui, min, max, Some(Quantity::Length), u),
        Condition::DesignRatio { min, max } => {
            range_editor(ui, min, max, None, u);
            ui.label(RichText::new("(needs current design results)").weak());
        }
        Condition::Storeys { from, to } => {
            let top = m.grid.z.len().saturating_sub(1);
            ui.label("from");
            ui.add(egui::DragValue::new(from).range(0..=top));
            ui.label("to");
            ui.add(egui::DragValue::new(to).range(0..=top));
            if *to < *from {
                *to = *from;
            }
            ui.label(RichText::new("(storey 0: base level; k: floor k with the storey below)").weak());
        }
        Condition::InBox { min, max, touching } => {
            ui.label("min");
            point_editor(ui, min, u);
            ui.label("max");
            point_editor(ui, max, u);
            ui.checkbox(touching, "touching");
        }
        Condition::InPlane { point, normal, tolerance } => {
            ui.label("point");
            point_editor(ui, point, u);
            ui.label("normal");
            for v in normal.iter_mut() {
                ui.add(egui::DragValue::new(v).speed(0.01).max_decimals(4));
            }
            ui.label("tolerance");
            widgets::quantity(ui, tolerance, Quantity::Length, u);
        }
        Condition::Label(p) => {
            ui.add(egui::TextEdit::singleline(p).hint_text("e.g. B1*, C?").desired_width(160.0));
        }
    }
}
