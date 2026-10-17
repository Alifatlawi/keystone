//! Define › Pattern live loads…: the loads of a live load pattern arranged
//! span by span (alternate spans, adjacent spans, checkerboard of panels),
//! one generated pattern and case per arrangement, enveloped with the fully
//! loaded case in the combinations. A generator: Generate / Regenerate and
//! Remove generated, each one undo step.

use super::*;
use keystone_loads::pattern_live::Plan;

#[derive(Default)]
pub struct PatternLiveDialog {
    pub open: bool,
    /// The definition being edited.
    draft: Option<LivePatternSet>,
    preview: Option<(LivePatternSet, u64, Result<Plan, String>)>,
}

/// Live patterns that can be arranged: live or imposed, not generated.
fn sources(model: &Model) -> Vec<PatternId> {
    model
        .patterns
        .iter()
        .filter(|(p, pat)| model.pattern_owner(*p).is_none() && matches!(pat.category(), ActionCategory::Live | ActionCategory::Imposed(_)))
        .map(|(p, _)| p)
        .collect()
}

/// The saved definition of `source`, or a new one with the defaults of the project.
fn definition(state: &State, source: PatternId) -> LivePatternSet {
    if let Some(s) = state.model.live_patterns.iter().find(|s| s.source == source) {
        return s.inputs();
    }
    let rule = match state.design.settings.concrete_code {
        keystone_design::ConcreteCode::Aci318_19 => PatternRule::Aci318,
        keystone_design::ConcreteCode::En1992_1_1 => PatternRule::En1992,
    };
    LivePatternSet { rule, ..LivePatternSet::new(source) }
}

impl PatternLiveDialog {
    pub fn open(&mut self, state: &State) {
        self.open = true;
        self.preview = None;
        self.draft = state
            .model
            .live_patterns
            .first()
            .map(|s| s.source)
            .or_else(|| sources(&state.model).first().copied())
            .map(|p| definition(state, p));
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let mut open = true;
        let mut generate = None;
        let mut remove = None;
        crate::util::dialog(ctx, "Pattern live loads").open(&mut open).default_width(720.0).show(ctx, |ui| {
            ui.label(
                RichText::new(
                    "Arranges a live load pattern's loads span by span: alternate spans, any two adjacent spans and a checkerboard of panels \
                     (EN 1992-1-1 5.1.3, ACI 318-19 6.4). Spans lie between the columns and supports of each floor. Each arrangement becomes a \
                     generated pattern and case; their envelope with the fully loaded case replaces that case in the combinations.",
                )
                .small()
                .weak(),
            );
            ui.separator();
            let srcs = sources(&state.model);
            if srcs.is_empty() {
                ui.label(RichText::new("The model has no live load pattern (type Live, or category Live or Imposed).").weak());
                return;
            }
            let model = &state.model;
            let current = self.draft.as_ref().map(|d| d.source);
            ui.horizontal(|ui| {
                ui.label("Live load pattern");
                let name = |p: PatternId| {
                    let done = model.live_patterns.iter().any(|s| s.source == p);
                    format!("{}{}", model.patterns[p].name, if done { " (generated)" } else { "" })
                };
                egui::ComboBox::from_id_salt("pattern_live_source").selected_text(current.map(name).unwrap_or_default()).show_ui(ui, |ui| {
                    for &p in &srcs {
                        if ui.selectable_label(current == Some(p), name(p)).clicked() {
                            self.draft = Some(definition(state, p));
                        }
                    }
                });
            });
            let Some(d) = self.draft.as_mut() else { return };
            if !srcs.contains(&d.source) {
                self.draft = None;
                return;
            }
            egui::Grid::new("pattern_live_options").num_columns(2).show(ui, |ui| {
                ui.label("Arrangements");
                ui.vertical(|ui| {
                    for r in PatternRule::ALL {
                        ui.radio_value(&mut d.rule, r, r.label());
                    }
                });
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut d.checkerboard, "Checkerboard of panels (floors with spans both ways)");
                ui.end_row();
                ui.label("Floors");
                egui::ComboBox::from_id_salt("pattern_live_floors").selected_text(d.floors.label()).width(330.0).show_ui(ui, |ui| {
                    for f in FloorArrangement::ALL {
                        ui.selectable_value(&mut d.floors, f, f.label());
                    }
                });
                ui.end_row();
                ui.label("Factor on the arrangements").on_hover_text(
                    "1.0 normally. ACI 318-19 6.4.3.3 allows 75 % of the factored live load in the arrangements of two-way slabs (the fully loaded case stays at 100 %)",
                );
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut d.factor).speed(0.01).range(0.05..=1.0).max_decimals(3));
                    if ui.small_button("0.75 (ACI 6.4.3.3)").clicked() {
                        d.factor = 0.75;
                    }
                    if ui.small_button("1.0").clicked() {
                        d.factor = 1.0;
                    }
                });
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut d.combinations, "Use the envelope in the combinations in place of the live load case");
                ui.end_row();
            });
            // Preview.
            let def = d.clone();
            let fresh = self.preview.as_ref().is_some_and(|p| p.0 == def && p.1 == state.model_rev);
            if !fresh {
                let out = state.preview_pattern_live_loads(&def).map_err(|e| e.0);
                self.preview = Some((def.clone(), state.model_rev, out));
            }
            ui.separator();
            let ok = match self.preview.as_ref().map(|p| &p.2) {
                Some(Ok(plan)) => {
                    ui.label(RichText::new(format!("{} arrangement(s)", plan.arrangements.len())).strong());
                    egui::ScrollArea::vertical().id_salt("pattern_live_preview").max_height(280.0).show(ui, |ui| {
                        for line in plan.trace_lines() {
                            ui.label(RichText::new(line).small());
                        }
                    });
                    !plan.arrangements.is_empty()
                }
                Some(Err(e)) => {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                    false
                }
                None => false,
            };
            ui.separator();
            let exists = state.model.live_patterns.iter().any(|s| s.source == def.source);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(ok, egui::Button::new(if exists { "Regenerate" } else { "Generate" }))
                    .on_hover_text("Write one live pattern and case per arrangement and their envelope, replacing what was generated before: one undo step")
                    .clicked()
                {
                    generate = Some(def.clone());
                }
                if exists && ui.button("Remove generated").on_hover_text("Delete the arrangements and the envelope; the combinations get the live load case back").clicked() {
                    remove = Some(def.source);
                }
            });
        });
        if let Some(def) = generate {
            match state.generate_pattern_live_loads(&def) {
                Ok(g) => {
                    let notes = g.applied.notes.join(" ");
                    state.apply(Ok(g.changed));
                    if !notes.is_empty() {
                        state.status = format!("{} {notes}", state.status);
                    }
                }
                Err(e) => state.apply(Err(e)),
            }
        }
        if let Some(p) = remove {
            let r = state.remove_pattern_live_loads(p);
            state.apply(Ok(r));
        }
        self.open = open;
    }
}
