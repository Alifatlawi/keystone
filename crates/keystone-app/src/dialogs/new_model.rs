//! File › New model window (templates).

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TemplateKind {
    Blank,
    Beam,
    Portal,
    Truss,
    Building,
    Mixed,
}

pub struct NewModelDialog {
    pub open: bool,
    kind: TemplateKind,
    units: UnitSystem,
    spans: String,
    bays: usize,
    bays_y: usize,
    stories: usize,
    bay_width: f64,
    bay_width_y: f64,
    story_height: f64,
    /// Parameters of the mixed steel–concrete building.
    mixed: templates::MixedBuilding,
}

impl Default for NewModelDialog {
    fn default() -> Self {
        Self {
            open: false,
            kind: TemplateKind::Portal,
            units: UnitSystem::KN_M_C,
            spans: "6, 8, 6".into(),
            bays: 3,
            bays_y: 2,
            stories: 4,
            bay_width: 6.0,
            bay_width_y: 5.0,
            story_height: 3.5,
            mixed: templates::MixedBuilding::default(),
        }
    }
}

impl NewModelDialog {
    pub(crate) fn show(&mut self, ctx: &Context, state: &State) -> Option<Model> {
        if !self.open {
            return None;
        }
        let _ = state;
        let mut created = None;
        let mut open = true;
        crate::util::dialog(ctx, "New model").open(&mut open).collapsible(false).default_width(380.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Units");
                egui::ComboBox::from_id_salt("new_units").selected_text(self.units.to_string()).show_ui(ui, |ui| {
                    for u in UnitSystem::PRESETS {
                        ui.selectable_value(&mut self.units, u, u.to_string());
                    }
                });
            });
            ui.separator();
            for (k, label) in [
                (TemplateKind::Blank, "Grid only"),
                (TemplateKind::Beam, "Continuous beam"),
                (TemplateKind::Portal, "2D frame"),
                (TemplateKind::Truss, "2D truss"),
                (TemplateKind::Building, "3D frame"),
                (TemplateKind::Mixed, "Mixed steel–concrete building"),
            ] {
                ui.radio_value(&mut self.kind, k, label);
            }
            ui.separator();
            let u = self.units;
            let len = u.length.label();
            // Values below are entered in display units and converted on creation.
            egui::Grid::new("new_params").num_columns(2).show(ui, |ui| match self.kind {
                TemplateKind::Beam => {
                    ui.label(format!("Spans ({len})"));
                    ui.text_edit_singleline(&mut self.spans);
                    ui.end_row();
                }
                TemplateKind::Portal | TemplateKind::Truss => {
                    ui.label(if self.kind == TemplateKind::Truss { "Panels" } else { "Bays" });
                    ui.add(egui::DragValue::new(&mut self.bays).range(1..=100));
                    ui.end_row();
                    ui.label(format!("{} ({len})", if self.kind == TemplateKind::Truss { "Panel length" } else { "Bay width" }));
                    ui.add(egui::DragValue::new(&mut self.bay_width).speed(0.1));
                    ui.end_row();
                    if self.kind == TemplateKind::Portal {
                        ui.label("Stories");
                        ui.add(egui::DragValue::new(&mut self.stories).range(1..=200));
                        ui.end_row();
                    }
                    ui.label(format!("{} ({len})", if self.kind == TemplateKind::Truss { "Depth" } else { "Story height" }));
                    ui.add(egui::DragValue::new(&mut self.story_height).speed(0.1));
                    ui.end_row();
                }
                TemplateKind::Mixed => {
                    let b = &mut self.mixed;
                    ui.label("Bays in X");
                    ui.add(egui::DragValue::new(&mut b.bays_x).range(1..=20));
                    ui.end_row();
                    ui.label(format!("Spacing X ({len})"));
                    ui.add(egui::DragValue::new(&mut b.bay_x).speed(0.1));
                    ui.end_row();
                    ui.label("Bays in Y");
                    ui.add(egui::DragValue::new(&mut b.bays_y).range(1..=20));
                    ui.end_row();
                    ui.label(format!("Spacing Y ({len})"));
                    ui.add(egui::DragValue::new(&mut b.bay_y).speed(0.1));
                    ui.end_row();
                    ui.label("Steel storeys");
                    ui.add(egui::DragValue::new(&mut b.steel_storeys).range(1..=30));
                    ui.end_row();
                }
                TemplateKind::Building | TemplateKind::Blank => {
                    ui.label("Bays in X");
                    ui.add(egui::DragValue::new(&mut self.bays).range(1..=100));
                    ui.end_row();
                    ui.label(format!("Spacing X ({len})"));
                    ui.add(egui::DragValue::new(&mut self.bay_width).speed(0.1));
                    ui.end_row();
                    ui.label("Bays in Y");
                    ui.add(egui::DragValue::new(&mut self.bays_y).range(1..=100));
                    ui.end_row();
                    ui.label(format!("Spacing Y ({len})"));
                    ui.add(egui::DragValue::new(&mut self.bay_width_y).speed(0.1));
                    ui.end_row();
                    ui.label("Stories");
                    ui.add(egui::DragValue::new(&mut self.stories).range(1..=200));
                    ui.end_row();
                    ui.label(format!("Story height ({len})"));
                    ui.add(egui::DragValue::new(&mut self.story_height).speed(0.1));
                    ui.end_row();
                }
            });
            let note = if self.kind == TemplateKind::Mixed {
                "Concrete podium (2 storeys, 4.5 m and 4.0 m) under a braced steel frame (3.6 m storeys): slabs meshed at analysis time, auto-select steel sections, DEAD/LIVE/LROOF, modal and spectrum cases. Generate seismic and wind loads and combinations next."
            } else {
                "Templates include default steel sections, DEAD/LIVE patterns, a modal case and basic combinations."
            };
            ui.label(RichText::new(note).small().weak());
            if ui.button("Create").clicked() {
                let l = |v: f64| u.from_display(Quantity::Length, v);
                let model = match self.kind {
                    TemplateKind::Beam => {
                        let spans: Vec<f64> = self.spans.split(',').filter_map(|s| s.trim().parse::<f64>().ok()).filter(|v| *v > 0.0).map(l).collect();
                        (!spans.is_empty()).then(|| templates::continuous_beam(&spans))
                    }
                    TemplateKind::Portal => Some(templates::portal_frame_2d(self.bays, l(self.bay_width), self.stories, l(self.story_height))),
                    TemplateKind::Truss => Some(templates::pratt_truss_2d(self.bays, l(self.bay_width), l(self.story_height))),
                    TemplateKind::Building => Some(templates::space_frame(self.bays, l(self.bay_width), self.bays_y, l(self.bay_width_y), self.stories, l(self.story_height))),
                    TemplateKind::Mixed => {
                        let mut b = self.mixed.clone();
                        b.bay_x = l(b.bay_x);
                        b.bay_y = l(b.bay_y);
                        Some(templates::mixed_building(&b))
                    }
                    TemplateKind::Blank => Some(templates::blank(self.bays, l(self.bay_width), self.bays_y, l(self.bay_width_y), self.stories, l(self.story_height))),
                };
                if let Some(mut m) = model {
                    m.display_units = u;
                    created = Some(m);
                }
            }
        });
        if created.is_some() || !open {
            self.open = false;
        }
        created
    }
}
