//! Draw › Dimension › Edit dimensions… and the Tools › Measure window.

use super::*;
use crate::dimensions::{Along, Dimension, MeasureKind};
use crate::drawing::Picking;

/// The list of dimensions: type, points, value; linear dimensions change
/// their measuring direction and offset; delete. OK / Cancel / Apply.
#[derive(Default)]
pub struct DimensionsDialog {
    pub open: bool,
    draft: Vec<Dimension>,
    loaded: bool,
    unsaved: widgets::Unsaved<()>,
}

impl DimensionsDialog {
    pub fn open(&mut self, _state: &State) {
        self.open = true;
        self.loaded = false;
    }

    fn dirty(&self, state: &State) -> bool {
        self.loaded && self.draft.as_slice() != state.dimensions.items()
    }

    fn close(&mut self) {
        self.open = false;
        self.loaded = false;
        self.unsaved.clear();
    }

    fn error(&self) -> Option<&'static str> {
        self.draft
            .iter()
            .any(|d| matches!(d, Dimension::Linear { offset, .. } if !offset.is_finite()))
            .then_some("A dimension line offset is not a number")
    }

    pub(crate) fn apply(&mut self, state: &mut State) -> bool {
        if let Some(e) = self.error() {
            state.status = e.into();
            return false;
        }
        if self.dirty(state) {
            state.dimensions.set(self.draft.clone());
            state.status = format!("{} dimension(s)", self.draft.len());
        }
        true
    }

    fn prompt(&mut self, ui: &mut Ui, state: &mut State) {
        match self.unsaved.prompt(ui, "Dimensions") {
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
            self.draft = state.dimensions.items().to_vec();
            self.loaded = true;
        }
        let mut open = true;
        let mut footer = None;
        crate::util::dialog(ctx, "Dimensions").open(&mut open).default_width(620.0).show(ctx, |ui| {
            self.prompt(ui, state);
            widgets::window_body(ui, |ui| {
                ui.label(RichText::new("Dimensions on joints follow them when the model changes. Draw new ones with Draw › Dimension.").weak());
                ui.checkbox(&mut state.dimensions.show, "Show dimensions in the model windows");
                if self.draft.is_empty() {
                    ui.weak("No dimensions yet.");
                    return;
                }
                let units = state.units();
                let model = &state.model;
                let mut remove = None;
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    egui::Grid::new("dimension_list").num_columns(6).striped(true).show(ui, |ui| {
                        for h in ["", "Type", "Points", "Value", "Measures", "Line offset"] {
                            ui.strong(h);
                        }
                        ui.label("");
                        ui.end_row();
                        for (k, d) in self.draft.iter_mut().enumerate() {
                            ui.label((k + 1).to_string());
                            ui.label(d.kind_label());
                            let pts: Vec<String> = d.points().iter().map(|p| p.label(model, &units)).collect();
                            ui.label(pts.join(" – "));
                            let value = d.value_text(model, &units);
                            if d.is_valid(model) {
                                ui.label(value);
                            } else {
                                ui.colored_label(ui.visuals().warn_fg_color, "joint deleted");
                            }
                            match d {
                                Dimension::Linear { along, offset, .. } => {
                                    egui::ComboBox::from_id_salt(("dim_along", k)).selected_text(along.label()).show_ui(ui, |ui| {
                                        for a in Along::ALL {
                                            ui.selectable_value(along, a, a.label());
                                        }
                                    });
                                    widgets::quantity(ui, offset, Quantity::Length, &units);
                                }
                                _ => {
                                    ui.label("");
                                    ui.label("");
                                }
                            }
                            if ui.small_button("x").on_hover_text("Delete this dimension").clicked() {
                                remove = Some(k);
                            }
                            ui.end_row();
                        }
                    });
                });
                if let Some(k) = remove {
                    self.draft.remove(k);
                }
                ui.horizontal(|ui| {
                    if ui.button("Delete all").clicked() {
                        self.draft.clear();
                    }
                    let gone = self.draft.iter().filter(|d| !d.is_valid(model)).count();
                    if gone > 0 && ui.button(format!("Delete {gone} with deleted joints")).clicked() {
                        self.draft.retain(|d| d.is_valid(model));
                    }
                });
            });
            footer = widgets::edit_footer(ui, self.dirty(state), self.error());
        });
        self.finish(footer, open, state);
    }
}

/// The Measure window: shown while measuring and with the last result;
/// switches between distance, angle and area; Copy puts the result on the
/// clipboard; closing it ends the tool.
pub(crate) fn measure_window(ctx: &Context, state: &mut State) {
    let measuring = match &state.aids.picking {
        Some(Picking::Measure(k, _)) => Some(*k),
        _ => None,
    };
    if measuring.is_none() && state.aids.measured.is_none() {
        return;
    }
    let units = state.units();
    let mut open = true;
    let mut closed = false;
    // Beside the model, not over it: the points are clicked in the view.
    crate::util::dialog_placed(ctx, "Measure").open(&mut open).default_width(300.0).show(ctx, |ui| {
        ui.horizontal(|ui| {
            for k in MeasureKind::ALL {
                let label = match k {
                    MeasureKind::Distance => "Distance",
                    MeasureKind::Angle => "Angle",
                    MeasureKind::Area => "Area",
                };
                if ui.selectable_label(measuring == Some(k), label).clicked() {
                    crate::dimensions::start_measure(state, k);
                }
            }
        });
        ui.separator();
        if let Some(prompt) = crate::dimensions::prompt(state) {
            ui.weak(prompt);
        }
        if let Some(m) = &state.aids.measured {
            let lines = m.lines(&units);
            for (k, l) in lines.iter().enumerate() {
                if k == 0 {
                    ui.strong(l);
                } else {
                    ui.monospace(l);
                }
            }
            if ui.button("Copy").on_hover_text("Copy the result as text").clicked() {
                ui.ctx().copy_text(lines.join("\n"));
            }
        } else {
            ui.weak("Pick points in a model window (snaps apply). Right-click or Esc ends.");
        }
        if widgets::close_footer(ui) {
            closed = true;
        }
    });
    if !open || closed {
        if measuring.is_some() {
            state.aids.picking = None;
        }
        state.aids.measured = None;
    }
}
