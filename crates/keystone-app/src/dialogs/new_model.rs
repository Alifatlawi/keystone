//! File › New model window: (1) the project standards (RFEM: Base Data ›
//! Standards I), which set the defaults of the new model — units, material
//! grades, combination standard and action categories, design codes,
//! seismic mass, spectra, axis naming — and (2) the structure template. The
//! grid-only and 3D frame templates take the floors as engineers give them
//! (basements, ground storey, typical storeys, top storey, or a list of
//! heights) and create the storeys with the model, Z grid lines on every
//! level.

use super::floor_stack::{FloorStackInput, StackMode};
use super::project_standards::standards_form;
use super::units::units_detail;
use super::*;
use keystone_core::{ProjectStandards, Region};
use keystone_library::materials::StarterSet;

/// A template model with the defaults of the project standards: the
/// standards' units, categories, spectra and mass ([`templates::apply_standards`]),
/// the display units chosen, the code combinations of the combination
/// standard and the material grades. The design settings follow from
/// `Model::standards` when the model replaces the open one.
pub fn new_model_for_standards(template: Model, standards: &ProjectStandards, units: UnitSystem, materials: Option<StarterSet>) -> Model {
    let mut m = template;
    templates::apply_standards(&mut m, standards);
    m.display_units = units;
    let mut m = keystone_loads::combinations::with_standard_combinations(m);
    if let Some(set) = materials {
        keystone_library::materials::apply_starter_set(&mut m, set);
    }
    m
}

/// The floors of the grid-only and 3D frame templates (and their names), as entered.
type Floors = Option<(Result<keystone_core::model::storeys::stack::FloorStack, String>, Vec<String>)>;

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
    /// Project standards of the new model (the "Standards" part).
    pub standards: ProjectStandards,
    units: UnitSystem,
    /// The units the dimension fields below are written in; they are
    /// converted when `units` changes (see [`Self::sync_dimension_units`]).
    dims_units: UnitSystem,
    /// Concrete, steel and rebar grades the template starts with (`None`:
    /// the template's generic materials).
    materials: Option<StarterSet>,
    /// The material set was chosen by the user (else it follows the standards).
    materials_chosen: bool,
    spans: String,
    bays: usize,
    stories: usize,
    bay_width: f64,
    story_height: f64,
    /// Parameters of the mixed steel–concrete building.
    mixed: templates::MixedBuilding,
    /// Floors of the grid-only and 3D frame templates.
    pub floors: FloorStackInput,
    /// Bays of the grid-only and 3D frame templates in X and Y, display
    /// units: "3*6, 7.5" (three bays of 6 and one of 7.5; see
    /// [`keystone_core::parse_bays`]).
    pub x_bays: String,
    pub y_bays: String,
    /// Grid labels: X lines numbered 1, 2, 3… and Y lines lettered A, B,
    /// C… (common in Europe) instead of X lettered and Y numbered.
    pub numbers_along_x: bool,
    /// The page shown under the template choice.
    step: Step,
}

/// The two pages of the window: the standards first (as RFEM's Base Data),
/// then the dimensions of the template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Standards,
    Dimensions,
}

const TEMPLATES: [(TemplateKind, &str); 6] = [
    (TemplateKind::Blank, "Grid only"),
    (TemplateKind::Beam, "Continuous beam"),
    (TemplateKind::Portal, "2D frame"),
    (TemplateKind::Truss, "2D truss"),
    (TemplateKind::Building, "3D frame"),
    (TemplateKind::Mixed, "Mixed steel–concrete building"),
];

impl Default for NewModelDialog {
    fn default() -> Self {
        Self {
            open: false,
            kind: TemplateKind::Blank,
            standards: ProjectStandards::for_region(Region::Eurocode),
            units: UnitSystem::KN_M_C,
            dims_units: UnitSystem::KN_M_C,
            materials: Some(StarterSet::Eurocode),
            materials_chosen: false,
            spans: "6, 8, 6".into(),
            bays: 3,
            stories: 4,
            bay_width: 6.0,
            story_height: 3.5,
            mixed: templates::MixedBuilding::default(),
            floors: FloorStackInput::uniform(4, 3.5),
            x_bays: "3*6".into(),
            y_bays: "2*5".into(),
            numbers_along_x: false,
            step: Step::Standards,
        }
    }
}

impl NewModelDialog {
    /// The display units the window creates the model in.
    pub fn units(&self) -> UnitSystem {
        self.units
    }

    /// Starts the window with these standards and units (the last ones
    /// used, from the per-user settings); the material grades follow them.
    pub fn set_defaults(&mut self, standards: ProjectStandards, units: UnitSystem) {
        self.standards = standards;
        self.units = units;
        self.sync_dimension_units();
        self.materials_chosen = false;
        self.materials = StarterSet::for_standards(&self.standards, &self.units);
    }

    /// Rewrites the typed dimensions (spans, bays, heights) in the chosen
    /// units when those changed, so "3*6" metres becomes "3*19.69" feet
    /// instead of being read as 6 feet.
    fn sync_dimension_units(&mut self) {
        if self.units == self.dims_units {
            return;
        }
        let (old, new) = (self.dims_units, self.units);
        let conv = |v: f64| {
            let d = new.to_display(Quantity::Length, old.from_display(Quantity::Length, v));
            (d * 100.0).round() / 100.0
        };
        self.spans = convert_lengths(&self.spans, conv);
        self.x_bays = convert_lengths(&self.x_bays, conv);
        self.y_bays = convert_lengths(&self.y_bays, conv);
        self.bay_width = conv(self.bay_width);
        self.story_height = conv(self.story_height);
        self.mixed.bay_x = conv(self.mixed.bay_x);
        self.mixed.bay_y = conv(self.mixed.bay_y);
        if self.floors.mode == StackMode::List {
            self.floors.list = convert_lengths(&self.floors.list, conv);
        }
        self.dims_units = new;
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &State) -> Option<Model> {
        if !self.open {
            return None;
        }
        let _ = state;
        let mut created = None;
        let mut open = true;
        crate::util::dialog(ctx, "New model").open(&mut open).collapsible(false).resizable(false).default_width(660.0).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Template").strong());
                for (k, label) in TEMPLATES {
                    ui.radio_value(&mut self.kind, k, label);
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.step, Step::Standards, RichText::new("1  Standards").strong());
                ui.label("›");
                ui.selectable_value(&mut self.step, Step::Dimensions, RichText::new("2  Dimensions and floors").strong());
            });
            ui.add_space(4.0);
            match self.step {
                Step::Standards => self.standards_column(ui),
                Step::Dimensions => self.structure_column(ui),
            }
            ui.separator();
            ui.label(RichText::new(self.note()).small().weak());
            let floors = self.floors();
            // The footer at the bottom right, as in every window: [‹ Back | Next ›] [Create].
            let w = crate::theme::tokens().footer_button_width;
            crate::widgets::footer_row(ui, 2, |ui| {
                let error = match &floors {
                    Some((Err(e), _)) => Some(e.clone()),
                    _ => None,
                };
                let r = ui.add_enabled(error.is_none(), egui::Button::new("Create").min_size(egui::vec2(w, 0.0)));
                if let Some(e) = error {
                    r.on_disabled_hover_text(e);
                } else if r.clicked() {
                    created = self.build(&floors);
                }
                match self.step {
                    Step::Standards => {
                        if ui.add(egui::Button::new("Next ›").min_size(egui::vec2(w, 0.0))).on_hover_text("Dimensions and floors of the template").clicked() {
                            self.step = Step::Dimensions;
                        }
                    }
                    Step::Dimensions => {
                        if ui.add(egui::Button::new("‹ Back").min_size(egui::vec2(w, 0.0))).on_hover_text("The project standards").clicked() {
                            self.step = Step::Standards;
                        }
                    }
                }
            });
        });
        if created.is_some() || !open {
            self.open = false;
        }
        created
    }

    /// (1) The project standards and the display units.
    fn standards_column(&mut self, ui: &mut Ui) {
        let mut chosen = self.materials_chosen;
        let change = standards_form(ui, &mut self.standards, Some((&mut self.materials, &mut chosen)), "new_model");
        self.materials_chosen = chosen;
        if change.region {
            self.units = self.standards.units.units();
            self.materials_chosen = false;
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Units");
            egui::ComboBox::from_id_salt("new_units").selected_text(self.units.to_string()).show_ui(ui, |ui| {
                for u in UnitSystem::PRESETS {
                    ui.selectable_value(&mut self.units, u, u.to_string());
                }
            });
            ui.label(RichText::new(units_detail(&self.units)).small().weak());
        });
        self.standards.units = super::project_standards::template_of(&self.units);
        self.sync_dimension_units();
        if !self.materials_chosen {
            self.materials = StarterSet::for_standards(&self.standards, &self.units);
        }
    }

    /// (2) The dimensions of the template and its floors.
    fn structure_column(&mut self, ui: &mut Ui) {
        self.sync_dimension_units();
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
                let tip = format!(
                    "Bay widths in {len}: every number is one bay, n*s is n bays of s.\nExample: 3*6, 7.5 → three bays of 6 and one of 7.5 (grid lines at 0, 6, 12, 18, 25.5).\nThe grid can be edited later in Define › Grid systems…"
                );
                for (name, text) in [("X", &mut self.x_bays), ("Y", &mut self.y_bays)] {
                    ui.label(format!("Bays in {name} ({len})"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(text).desired_width(160.0).hint_text("3*6, 7.5")).on_hover_text(tip.clone());
                        match keystone_core::parse_bays(text) {
                            Ok(v) => ui.label(RichText::new(format!("{} bays, {} {len}", v.len() - 1, fmt_num(*v.last().unwrap_or(&0.0)))).weak()),
                            Err(e) => ui.colored_label(ui.visuals().error_fg_color, e),
                        };
                    });
                    ui.end_row();
                }
                ui.label("Grid labels");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.numbers_along_x, false, "X: A, B, C…  Y: 1, 2, 3…");
                    ui.radio_value(&mut self.numbers_along_x, true, "X: 1, 2, 3…  Y: A, B, C…");
                });
                ui.end_row();
            }
        });
        if matches!(self.kind, TemplateKind::Building | TemplateKind::Blank) {
            ui.separator();
            ui.strong("Floors");
            let _ = self.floors.ui(ui, &u, "new_model");
        }
    }

    /// What the template includes with the chosen standards.
    fn note(&self) -> String {
        let combos = match self.standards.combination {
            Some(code) => format!("the {} combinations (Define › Combination wizard…)", code.label()),
            None => "no code combinations (none of the standards' rules are implemented: use Define › Combination wizard… with a standard you choose)".into(),
        };
        if self.kind == TemplateKind::Mixed {
            format!("Concrete podium (2 storeys, 4.5 m and 4.0 m) under a braced steel frame (3.6 m storeys): slabs meshed at analysis time, auto-select steel sections, DEAD/LIVE/LROOF, modal and spectrum cases and {combos}. Generate seismic and wind loads next, then Regenerate the combinations (Define › Load combinations).")
        } else {
            format!("Templates include the chosen concrete, steel and rebar grades, default steel sections, DEAD/LIVE patterns, a modal case, the seismic mass of the standard and {combos}.")
        }
    }

    /// The floors of the grid-only and 3D frame templates, as entered.
    fn floors(&mut self) -> Floors {
        self.sync_dimension_units();
        if matches!(self.kind, TemplateKind::Building | TemplateKind::Blank) {
            for (name, text) in [("X", &self.x_bays), ("Y", &self.y_bays)] {
                if let Err(e) = keystone_core::parse_bays(text) {
                    return Some((Err(format!("Bays in {name}: {e}")), Vec::new()));
                }
            }
        }
        let u = self.units;
        matches!(self.kind, TemplateKind::Building | TemplateKind::Blank).then(|| (self.floors.stack(&u), self.floors.level_names(&u)))
    }

    /// The new model of the chosen template, standards and units.
    fn build(&self, floors: &Floors) -> Option<Model> {
        let u = self.units;
        let l = |v: f64| u.from_display(Quantity::Length, v);
        let bays = |t: &str| keystone_core::parse_bays(t).unwrap_or_else(|_| vec![0.0]).into_iter().map(l).collect::<Vec<f64>>();
        let (xs, ys) = (bays(&self.x_bays), bays(&self.y_bays));
        let numbers_along_x = self.numbers_along_x;
        let with_floors = |mut m: Model| {
            if let Some((Ok(stack), names)) = floors {
                m.set_storeys(stack.storeys(names));
            }
            if numbers_along_x {
                let mut g = m.grid.global();
                for (axis, letters) in [(0, false), (1, true)] {
                    for (k, line) in g.lines[axis].iter_mut().enumerate() {
                        line.label = if letters { keystone_core::letter_label(k) } else { (k + 1).to_string() };
                    }
                }
                m.grid.set_global(&g);
            }
            m
        };
        let levels = match floors {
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
        model.map(|m| new_model_for_standards(m, &self.standards, u, self.materials))
    }
}

/// `text` (a comma list of lengths such as "3*6, 7.5" or "4.5, 6x3.2") with
/// every length mapped through `f`; the repeat counts and anything that is
/// not a number stay as typed.
fn convert_lengths(text: &str, f: impl Fn(f64) -> f64) -> String {
    text.split(',')
        .map(|item| {
            let item = item.trim();
            let (count, value) = match item.find(['*', 'x', 'X']) {
                Some(i) => (Some(&item[..=i]), item[i + 1..].trim()),
                None => (None, item),
            };
            match value.parse::<f64>() {
                Ok(v) => format!("{}{}", count.unwrap_or(""), fmt_num(f(v))),
                Err(_) => item.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_in_lists_are_converted_and_counts_kept() {
        assert_eq!(convert_lengths("3*6, 7.5", |v| v * 2.0), "3*12, 15");
        assert_eq!(convert_lengths("4.5, 6x3.2, 3", |v| v * 10.0), "45, 6x32, 30");
        assert_eq!(convert_lengths("abc, 2", |v| v + 1.0), "abc, 3");
    }

    #[test]
    fn changing_units_converts_the_typed_dimensions() {
        let mut d = NewModelDialog::default();
        d.set_defaults(ProjectStandards::for_region(Region::Eurocode), UnitSystem::KIP_FT_F);
        // 6 m is 19.69 ft, not 6 ft; 3.5 m is 11.48 ft.
        assert_eq!(d.x_bays, "3*19.69");
        assert_eq!(d.y_bays, "2*16.4");
        assert_eq!(d.bay_width, 19.69);
        assert_eq!(d.story_height, 11.48);
        // Back to metres restores the numbers (to the rounding of the display).
        d.set_defaults(ProjectStandards::for_region(Region::Eurocode), UnitSystem::KN_M_C);
        assert_eq!(d.bay_width, 6.0);
        assert_eq!(d.x_bays, "3*6");
    }
}
