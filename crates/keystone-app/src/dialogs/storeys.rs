//! Define › Storeys… window: generate the building's storeys from the grid,
//! the diaphragms, the joint elevations or a list of elevations, edit them
//! and apply them as one undo step (the analysis results are kept).

use super::*;
use keystone_core::model::storeys::{self, StoreySource};

/// Where the Generate button takes the levels from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SourcePick {
    #[default]
    GridZ,
    Diaphragms,
    JointElevations,
    Elevations,
}

impl SourcePick {
    const ALL: [SourcePick; 4] = [Self::GridZ, Self::Diaphragms, Self::JointElevations, Self::Elevations];

    fn label(self) -> &'static str {
        match self {
            Self::GridZ => "Z grid lines",
            Self::Diaphragms => "Diaphragm levels",
            Self::JointElevations => "Joint elevations",
            Self::Elevations => "Elevations",
        }
    }
}

#[derive(Default)]
pub struct StoreysDialog {
    pub open: bool,
    /// The storeys being edited, bottom up.
    pub draft: Vec<Storey>,
    loaded: bool,
    pub source: SourcePick,
    /// Elevations typed for [`SourcePick::Elevations`] (display units).
    pub elevations: String,
    /// Base elevation for generating (`None`: the lowest supported joint).
    pub base: Option<f64>,
    /// Notes of the last generation.
    notes: Vec<String>,
    error: Option<String>,
}

impl StoreysDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.loaded = false;
        self.notes.clear();
        self.error = None;
    }

    /// Fills the draft from `source` (not applied yet).
    pub fn generate(&mut self, state: &State) {
        let u = state.units();
        let source = match self.source {
            SourcePick::GridZ => StoreySource::GridZ,
            SourcePick::Diaphragms => StoreySource::Diaphragms,
            SourcePick::JointElevations => StoreySource::JointElevations,
            SourcePick::Elevations => match widgets::parse_list(&self.elevations, Quantity::Length, &u) {
                Ok(v) => StoreySource::Elevations(v),
                Err(e) => {
                    self.error = Some(e);
                    return;
                }
            },
        };
        match storeys::generate(&state.model, &source, self.base) {
            Ok(g) => {
                self.draft = g.storeys;
                self.notes = g.notes;
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if !self.loaded {
            self.draft = state.model.storeys_bottom_up().into_iter().map(|(_, s)| s.clone()).collect();
            self.loaded = true;
        }
        let u = state.units();
        let len = u.label(Quantity::Length);
        let mut open = true;
        crate::util::dialog(ctx, "Storeys").open(&mut open).default_width(560.0).show(ctx, |ui| {
            ui.label(
                RichText::new(
                    "Storeys organise the building: storey results (shears, drifts, centres of mass and rigidity), the levels of the seismic and wind generators (automatic level source), the drift check and View › Show only storey. They do not change the analysis.",
                )
                .weak(),
            );
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Generate from");
                egui::ComboBox::from_id_salt("storey_source").selected_text(self.source.label()).show_ui(ui, |ui| {
                    for s in SourcePick::ALL {
                        ui.selectable_value(&mut self.source, s, s.label());
                    }
                });
                if self.source == SourcePick::Elevations {
                    ui.add(egui::TextEdit::singleline(&mut self.elevations).desired_width(160.0).hint_text(format!("e.g. 3.5, 7, 10.5 ({len})")));
                }
            });
            ui.horizontal(|ui| {
                let mut given = self.base.is_some();
                if ui.checkbox(&mut given, "Base elevation").on_hover_text("Off: the lowest supported joint").changed() {
                    self.base = given.then(|| keystone_core::model::storeys::levels::lowest_support(&state.model).unwrap_or(0.0));
                }
                if let Some(b) = &mut self.base {
                    widgets::quantity(ui, b, Quantity::Length, &u);
                } else {
                    ui.label(RichText::new("lowest supported joint").weak());
                }
                if ui.button("Generate").on_hover_text("Replace the list below (Apply keeps it)").clicked() {
                    self.generate(state);
                }
            });
            for n in &self.notes {
                ui.label(RichText::new(n).weak().small());
            }
            if let Some(e) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            ui.separator();
            let mut remove = None;
            egui::Grid::new("storeys_grid").num_columns(6).striped(true).show(ui, |ui| {
                ui.strong("Storey");
                ui.strong(format!("Elevation ({len})"));
                ui.strong(format!("Height ({len})"));
                ui.strong(format!("Bottom ({len})"));
                ui.strong("Diaphragm");
                ui.label("");
                ui.end_row();
                for (k, s) in self.draft.iter_mut().enumerate().rev() {
                    ui.add_sized([110.0, 18.0], egui::TextEdit::singleline(&mut s.name));
                    widgets::quantity(ui, &mut s.elevation, Quantity::Length, &u);
                    widgets::quantity(ui, &mut s.height, Quantity::Length, &u);
                    ui.label(fmt_num(u.to_display(Quantity::Length, s.bottom())));
                    let mut d = s.diaphragm;
                    egui::ComboBox::from_id_salt(("storey_diaphragm", k))
                        .selected_text(d.and_then(|d| state.model.diaphragms.get(d)).map_or("None", |x| x.name.as_str()))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut d, None, "None");
                            for (id, x) in state.model.diaphragms.iter() {
                                ui.selectable_value(&mut d, Some(id), &x.name);
                            }
                        });
                    s.diaphragm = d;
                    if ui.small_button("x").on_hover_text("Remove this storey").clicked() {
                        remove = Some(k);
                    }
                    ui.end_row();
                }
            });
            if self.draft.is_empty() {
                ui.label(RichText::new("No storeys: generate them or add one.").weak());
            }
            if let Some(k) = remove {
                self.draft.remove(k);
            }
            ui.horizontal(|ui| {
                if ui.button("Add storey").on_hover_text("A storey on top of the highest one").clicked() {
                    let (top, h) = self.draft.iter().max_by(|a, b| a.elevation.total_cmp(&b.elevation)).map_or((0.0, 3.0), |s| (s.elevation, s.height));
                    let name = (1..).map(|n| format!("Storey {n}")).find(|c| self.draft.iter().all(|s| &s.name != c)).unwrap();
                    self.draft.push(Storey { name, elevation: top + h, height: h, diaphragm: None });
                }
                if ui.button("Apply").clicked() {
                    let r = state.session.set_storeys(self.draft.clone());
                    let ok = r.is_ok();
                    state.apply(r);
                    if ok {
                        self.loaded = false;
                    }
                }
                if !state.model.storeys.is_empty() && ui.button("Delete all").clicked() {
                    let r = state.session.set_storeys(Vec::new());
                    state.apply(r);
                    self.loaded = false;
                }
            });
        });
        self.open = open;
    }
}
