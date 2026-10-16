//! File › New model window (templates). The grid-only and 3D frame
//! templates take the floors as engineers give them (basements, ground
//! storey, typical storeys, top storey, or a list of heights) and create
//! the storeys with the model, Z grid lines on every level.

use super::floor_stack::FloorStackInput;
use super::*;
use keystone_library::materials::StarterSet;

/// The material set of a new model when the user has not chosen one: US
/// grades with US customary units, Eurocode grades otherwise.
fn default_set(u: &UnitSystem) -> StarterSet {
    if super::material_library::us_units(u) { StarterSet::UsCustomary } else { StarterSet::Eurocode }
}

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
    /// Concrete, steel and rebar grades the template starts with.
    materials: StarterSet,
    /// The material set was chosen by the user (else it follows the units).
    materials_chosen: bool,
    spans: String,
    bays: usize,
    bays_y: usize,
    stories: usize,
    bay_width: f64,
    bay_width_y: f64,
    story_height: f64,
    /// Parameters of the mixed steel–concrete building.
    mixed: templates::MixedBuilding,
    /// Floors of the grid-only and 3D frame templates.
    pub floors: FloorStackInput,
}

impl Default for NewModelDialog {
    fn default() -> Self {
        Self {
            open: false,
            kind: TemplateKind::Blank,
            units: UnitSystem::KN_M_C,
            materials: StarterSet::Eurocode,
            materials_chosen: false,
            spans: "6, 8, 6".into(),
            bays: 3,
            bays_y: 2,
            stories: 4,
            bay_width: 6.0,
            bay_width_y: 5.0,
            story_height: 3.5,
            mixed: templates::MixedBuilding::default(),
            floors: FloorStackInput::uniform(4, 3.5),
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
        crate::util::dialog(ctx, "New model").open(&mut open).collapsible(false).default_width(560.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Units");
                egui::ComboBox::from_id_salt("new_units").selected_text(self.units.to_string()).show_ui(ui, |ui| {
                    for u in UnitSystem::PRESETS {
                        ui.selectable_value(&mut self.units, u, u.to_string());
                    }
                });
            });
            if !self.materials_chosen {
                self.materials = default_set(&self.units);
            }
            ui.horizontal(|ui| {
                ui.label("Materials");
                egui::ComboBox::from_id_salt("new_materials").selected_text(self.materials.label()).show_ui(ui, |ui| {
                    for s in StarterSet::ALL {
                        if ui.selectable_value(&mut self.materials, s, s.label()).changed() {
                            self.materials_chosen = true;
                        }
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
                }
            });
            let floors = matches!(self.kind, TemplateKind::Building | TemplateKind::Blank).then(|| {
                ui.separator();
                ui.strong("Floors");
                let stack = self.floors.ui(ui, &u, "new_model");
                (stack, self.floors.level_names(&u))
            });
            let note = if self.kind == TemplateKind::Mixed {
                "Concrete podium (2 storeys, 4.5 m and 4.0 m) under a braced steel frame (3.6 m storeys): slabs meshed at analysis time, auto-select steel sections, DEAD/LIVE/LROOF, modal and spectrum cases, ASCE 7-22 strength combinations. Generate seismic and wind loads next, then Regenerate the combinations (Define › Load combinations)."
            } else {
                "Templates include the chosen concrete, steel and rebar grades, default steel sections, DEAD/LIVE patterns, a modal case and the ASCE 7-22 strength combinations (Define › Combination wizard…)."
            };
            ui.label(RichText::new(note).small().weak());
            let can_create = !matches!(floors, Some((Err(_), _)));
            if ui.add_enabled(can_create, egui::Button::new("Create")).clicked() {
                let l = |v: f64| u.from_display(Quantity::Length, v);
                let line = |n: usize, d: f64| (0..=n).map(|k| k as f64 * l(d)).collect::<Vec<f64>>();
                let (xs, ys) = (line(self.bays, self.bay_width), line(self.bays_y, self.bay_width_y));
                let with_floors = |mut m: Model| {
                    if let Some((Ok(stack), names)) = &floors {
                        m.set_storeys(stack.storeys(names));
                    }
                    m
                };
                let levels = match &floors {
                    Some((Ok(stack), _)) => stack.levels(),
                    _ => vec![0.0],
                };
                let model = match self.kind {
                    TemplateKind::Beam => {
                        let spans: Vec<f64> = self.spans.split(',').filter_map(|s| s.trim().parse::<f64>().ok()).filter(|v| *v > 0.0).map(l).collect();
                        (!spans.is_empty()).then(|| templates::continuous_beam(&spans))
                    }
                    TemplateKind::Portal => Some(templates::portal_frame_2d(self.bays, l(self.bay_width), self.stories, l(self.story_height))),
                    TemplateKind::Truss => Some(templates::pratt_truss_2d(self.bays, l(self.bay_width), l(self.story_height))),
                    TemplateKind::Building => Some(with_floors(templates::space_frame_on(&xs, &ys, &levels))),
                    TemplateKind::Mixed => {
                        let mut b = self.mixed.clone();
                        b.bay_x = l(b.bay_x);
                        b.bay_y = l(b.bay_y);
                        Some(templates::mixed_building(&b))
                    }
                    TemplateKind::Blank => Some(with_floors(templates::blank_on(&xs, &ys, &levels))),
                };
                if let Some(m) = model {
                    // The template's code combinations (ASCE 7-22 LRFD) from the combination wizard.
                    let mut m = keystone_loads::combinations::with_code_combinations(m);
                    m.display_units = u;
                    keystone_library::materials::apply_starter_set(&mut m, self.materials);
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
