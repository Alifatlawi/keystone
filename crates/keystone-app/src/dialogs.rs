//! "Define" windows. Each edits a draft copy and commits it with one undoable edit.

use crate::state::State;
use crate::widgets;
use eframe::egui::{self, Context, RichText, Ui};
use keystone_core::*;
use keystone_loads::notional;
use keystone_io::section_import;
use keystone_io::tables::fmt_num;

#[derive(Default)]
pub struct Dialogs {
    pub new_model: NewModelDialog,
    pub grid: GridDialog,
    pub materials: MaterialsDialog,
    pub sections: SectionsDialog,
    pub shell_sections: ShellSectionsDialog,
    pub diaphragms: DiaphragmsDialog,
    pub patterns: PatternsDialog,
    pub cases: CasesDialog,
    pub combos: CombosDialog,
    pub combo_wizard: crate::combo_wizard::ComboWizard,
    pub notional: NotionalDialog,
    pub options: OptionsDialog,
    pub spectra: SpectraDialog,
    pub time_functions: TimeFunctionsDialog,
    pub time_history_plot: TimeHistoryPlot,
    pub about: bool,
}

impl Dialogs {
    /// Shows every open window. Returns a model created by the "New model" window.
    pub fn show(&mut self, ctx: &Context, state: &mut State) -> Option<Model> {
        let created = self.new_model.show(ctx, state);
        self.grid.show(ctx, state);
        self.materials.show(ctx, state);
        self.sections.show(ctx, state);
        self.shell_sections.show(ctx, state);
        self.diaphragms.show(ctx, state);
        self.patterns.show(ctx, state);
        self.cases.show(ctx, state);
        self.combos.show(ctx, state);
        self.combo_wizard.show(ctx, state);
        self.notional.show(ctx, state);
        self.options.show(ctx, state);
        self.spectra.show(ctx, state);
        self.time_functions.show(ctx, state);
        self.time_history_plot.show(ctx, state);
        messages_window(ctx, state);
        if self.about {
            crate::util::dialog(ctx, "About Keystone").open(&mut self.about).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.heading("Keystone");
                ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                ui.label("Structural analysis for frames and shells: linear static, P-Delta, modal and response spectrum analysis.");
                ui.label("All calculations use SI units internally.");
            });
        }
        created
    }
}

fn messages_window(ctx: &Context, state: &mut State) {
    if !state.show_messages {
        return;
    }
    let mut open = true;
    crate::util::dialog(ctx, "Analysis messages").open(&mut open).default_width(520.0).show(ctx, |ui| {
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for m in &state.messages {
                let text = if m.starts_with("Warning") || m.starts_with("Analysis failed") {
                    RichText::new(m).color(ui.visuals().warn_fg_color)
                } else {
                    RichText::new(m)
                };
                ui.label(text);
            }
        });
    });
    state.show_messages = open;
}

// ---- New model --------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TemplateKind {
    Blank,
    Beam,
    Portal,
    Truss,
    Building,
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
        }
    }
}

impl NewModelDialog {
    fn show(&mut self, ctx: &Context, state: &State) -> Option<Model> {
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
            ui.label(RichText::new("Templates include default steel sections, DEAD/LIVE patterns, a modal case and basic combinations.").small().weak());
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

// ---- Grid ----------------------------------------------------------------------------------------

#[derive(Default)]
pub struct GridDialog {
    pub open: bool,
    text: [String; 3],
    loaded: bool,
    error: Option<String>,
}

impl GridDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.loaded = false;
    }

    fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let u = state.units();
        if !self.loaded {
            let g = &state.model.grid;
            self.text = [&g.x, &g.y, &g.z].map(|v| widgets::format_list(v, Quantity::Length, &u));
            self.loaded = true;
            self.error = None;
        }
        let mut open = true;
        crate::util::dialog(ctx, "Grid").open(&mut open).default_width(460.0).show(ctx, |ui| {
            ui.label(format!("Grid line ordinates in {}, separated by commas.", u.length.label()));
            egui::Grid::new("grid_edit").num_columns(2).show(ui, |ui| {
                for (k, n) in ["X", "Y", "Z"].iter().enumerate() {
                    ui.label(*n);
                    ui.add(egui::TextEdit::singleline(&mut self.text[k]).desired_width(360.0));
                    ui.end_row();
                }
            });
            if let Some(e) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            if ui.button("Apply").clicked() {
                let parsed: Result<Vec<Vec<f64>>, String> =
                    self.text.iter().map(|t| widgets::parse_list(t, Quantity::Length, &u)).collect();
                match parsed {
                    Ok(v) => {
                        let grid = GridSystem { x: v[0].clone(), y: v[1].clone(), z: v[2].clone() };
                        state.edit("Edited grid", |m| m.grid = grid);
                        state.fit_requested = true;
                        self.error = None;
                    }
                    Err(e) => self.error = Some(e),
                }
            }
        });
        self.open = open;
    }
}

// ---- Materials -----------------------------------------------------------------------------------

#[derive(Default)]
pub struct MaterialsDialog {
    pub open: bool,
    selected: Option<MaterialId>,
    draft: Option<Material>,
}

impl MaterialsDialog {
    fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_none_or(|id| !state.model.materials.contains(id)) {
            self.selected = state.model.materials.first_id();
            self.draft = self.selected.map(|id| state.model.materials[id].clone());
        }
        let u = state.units();
        let mut open = true;
        crate::util::dialog(ctx, "Materials").open(&mut open).default_size([560.0, 380.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(160.0);
                    for (id, m) in state.model.materials.iter() {
                        if ui.selectable_label(self.selected == Some(id), &m.name).clicked() {
                            self.selected = Some(id);
                            self.draft = Some(m.clone());
                        }
                    }
                    ui.separator();
                    let mut add: Option<Material> = None;
                    if ui.button("Add steel").clicked() {
                        add = Some(Material::steel(state.model.materials.unique_name("STEEL"), 345.0e6, 450.0e6));
                    }
                    if ui.button("Add concrete").clicked() {
                        add = Some(Material::concrete(state.model.materials.unique_name("CONC"), 28.0e6));
                    }
                    if ui.button("Add aluminum").clicked() {
                        add = Some(Material::aluminum(state.model.materials.unique_name("ALUM")));
                    }
                    if let Some(m) = add {
                        let mut new_id = None;
                        let draft = m.clone();
                        state.edit("Added material", |model| new_id = Some(model.materials.insert(m)));
                        self.selected = new_id;
                        self.draft = Some(draft);
                    }
                    if let Some(id) = self.selected {
                        if ui.button("Delete").clicked() {
                            if state.model.material_in_use(id) {
                                state.status = "Material is used by a section and cannot be deleted".into();
                            } else {
                                state.edit("Deleted material", |m| {
                                    m.materials.remove(id);
                                });
                                self.selected = None;
                                self.draft = None;
                            }
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    let Some(d) = &mut self.draft else {
                        ui.label("Select a material.");
                        return;
                    };
                    egui::Grid::new("mat_edit").num_columns(2).show(ui, |ui| {
                        ui.label("Name");
                        ui.text_edit_singleline(&mut d.name);
                        ui.end_row();
                        ui.label("Type");
                        egui::ComboBox::from_id_salt("mat_kind").selected_text(d.kind.label()).show_ui(ui, |ui| {
                            for k in MaterialKind::ALL {
                                ui.selectable_value(&mut d.kind, k, k.label());
                            }
                        });
                        ui.end_row();
                        widgets::quantity_row(ui, "Modulus of elasticity E", &mut d.e, Quantity::Stress, &u);
                        ui.label("Poisson's ratio ν");
                        ui.add(egui::DragValue::new(&mut d.nu).range(-0.99..=0.499).speed(0.005));
                        ui.end_row();
                        ui.label("Shear modulus G");
                        ui.label(format!("{} {}", fmt_num(u.to_display(Quantity::Stress, d.shear_modulus())), u.label(Quantity::Stress)));
                        ui.end_row();
                        widgets::quantity_row(ui, "Thermal coefficient α", &mut d.alpha, Quantity::ThermalCoefficient, &u);
                        widgets::quantity_row(ui, "Weight per volume", &mut d.unit_weight, Quantity::UnitWeight, &u);
                        widgets::quantity_row(ui, "Mass per volume", &mut d.unit_mass, Quantity::MassDensity, &u);
                        match d.kind {
                            MaterialKind::Concrete => {
                                widgets::quantity_row(ui, "f'c", &mut d.fc, Quantity::Stress, &u);
                            }
                            _ => {
                                widgets::quantity_row(ui, "Fy", &mut d.fy, Quantity::Stress, &u);
                                widgets::quantity_row(ui, "Fu", &mut d.fu, Quantity::Stress, &u);
                            }
                        }
                    });
                    if let Err(e) = d.validate() {
                        ui.colored_label(ui.visuals().error_fg_color, e);
                    } else if ui.button("Apply").clicked() {
                        if let Some(id) = self.selected {
                            let mat = d.clone();
                            let clash = state.model.materials.find(&mat.name).is_some_and(|other| other != id);
                            if clash {
                                state.status = format!("A material named '{}' already exists", mat.name);
                            } else {
                                state.edit("Edited material", |m| m.materials[id] = mat);
                            }
                        }
                    }
                });
            });
        });
        self.open = open;
    }
}

// ---- Sections ------------------------------------------------------------------------------------

const SHAPE_KINDS: [&str; 10] =
    ["I / Wide Flange", "Channel", "Tee", "Angle", "Double angle", "Tube", "Pipe", "Rectangle", "Circle", "General"];

fn default_shape(kind: &str) -> SectionShape {
    match kind {
        "I / Wide Flange" => SectionShape::ISection { depth: 0.3, flange_width: 0.15, flange_thickness: 0.0107, web_thickness: 0.0071 },
        "Channel" => SectionShape::Channel { depth: 0.2, flange_width: 0.075, flange_thickness: 0.0115, web_thickness: 0.0085 },
        "Tee" => SectionShape::Tee { depth: 0.15, flange_width: 0.15, flange_thickness: 0.012, web_thickness: 0.008 },
        "Angle" => SectionShape::Angle { depth: 0.1, width: 0.1, flange_thickness: 0.01, web_thickness: 0.01 },
        "Double angle" => SectionShape::DoubleAngle {
            depth: 0.1,
            width: 0.1,
            flange_thickness: 0.01,
            web_thickness: 0.01,
            separation: 0.01,
        },
        "Tube" => SectionShape::Tube { depth: 0.2, width: 0.1, flange_thickness: 0.008, web_thickness: 0.008 },
        "Pipe" => SectionShape::Pipe { diameter: 0.168, thickness: 0.007 },
        "Rectangle" => SectionShape::Rectangle { depth: 0.5, width: 0.3 },
        "Circle" => SectionShape::Circle { diameter: 0.4 },
        _ => SectionShape::General(SectionProperties {
            area: 0.01,
            torsion: 1.0e-6,
            i33: 1.0e-4,
            i22: 1.0e-5,
            as2: 0.0,
            as3: 0.0,
            s33: 0.0,
            s22: 0.0,
            z33: 0.0,
            z22: 0.0,
        }),
    }
}

#[derive(Default)]
pub struct SectionsDialog {
    pub open: bool,
    selected: Option<SectionId>,
    draft: Option<FrameSection>,
    import: Option<SectionImport>,
}

/// State of the "Import from CSV" window.
struct SectionImport {
    file_name: String,
    text: String,
    options: section_import::ImportOptions,
    filter_text: String,
    report: Result<section_import::ImportReport, String>,
}

impl SectionImport {
    fn refresh(&mut self) {
        let f = self.filter_text.trim();
        self.options.name_filter = if f.is_empty() { None } else { Some(f.to_string()) };
        self.report = section_import::import_csv(&self.text, &self.options);
    }
}

fn shape_fields(ui: &mut Ui, shape: &mut SectionShape, u: &UnitSystem) {
    let l = Quantity::Length;
    match shape {
        SectionShape::Rectangle { depth, width } => {
            widgets::quantity_row(ui, "Depth (t3)", depth, l, u);
            widgets::quantity_row(ui, "Width (t2)", width, l, u);
        }
        SectionShape::Circle { diameter } => {
            widgets::quantity_row(ui, "Diameter", diameter, l, u);
        }
        SectionShape::Pipe { diameter, thickness } => {
            widgets::quantity_row(ui, "Outside diameter", diameter, l, u);
            widgets::quantity_row(ui, "Wall thickness", thickness, l, u);
        }
        SectionShape::Tube { depth, width, flange_thickness, web_thickness } => {
            widgets::quantity_row(ui, "Depth", depth, l, u);
            widgets::quantity_row(ui, "Width", width, l, u);
            widgets::quantity_row(ui, "Flange thickness", flange_thickness, l, u);
            widgets::quantity_row(ui, "Web thickness", web_thickness, l, u);
        }
        SectionShape::ISection { depth, flange_width, flange_thickness, web_thickness }
        | SectionShape::Channel { depth, flange_width, flange_thickness, web_thickness }
        | SectionShape::Tee { depth, flange_width, flange_thickness, web_thickness } => {
            widgets::quantity_row(ui, "Depth", depth, l, u);
            widgets::quantity_row(ui, "Flange width", flange_width, l, u);
            widgets::quantity_row(ui, "Flange thickness", flange_thickness, l, u);
            widgets::quantity_row(ui, "Web thickness", web_thickness, l, u);
        }
        SectionShape::Angle { depth, width, flange_thickness, web_thickness } => {
            widgets::quantity_row(ui, "Vertical leg", depth, l, u);
            widgets::quantity_row(ui, "Horizontal leg", width, l, u);
            widgets::quantity_row(ui, "Horizontal leg thickness", flange_thickness, l, u);
            widgets::quantity_row(ui, "Vertical leg thickness", web_thickness, l, u);
        }
        SectionShape::DoubleAngle { depth, width, flange_thickness, web_thickness, separation } => {
            widgets::quantity_row(ui, "Back-to-back leg", depth, l, u);
            widgets::quantity_row(ui, "Outstanding leg", width, l, u);
            widgets::quantity_row(ui, "Outstanding leg thickness", flange_thickness, l, u);
            widgets::quantity_row(ui, "Back-to-back leg thickness", web_thickness, l, u);
            widgets::quantity_row(ui, "Separation", separation, l, u);
        }
        SectionShape::General(p) => {
            widgets::quantity_row(ui, "Area", &mut p.area, Quantity::Area, u);
            widgets::quantity_row(ui, "Torsional constant J", &mut p.torsion, Quantity::Inertia, u);
            widgets::quantity_row(ui, "I33 (major)", &mut p.i33, Quantity::Inertia, u);
            widgets::quantity_row(ui, "I22 (minor)", &mut p.i22, Quantity::Inertia, u);
            widgets::quantity_row(ui, "Shear area As2", &mut p.as2, Quantity::Area, u);
            widgets::quantity_row(ui, "Shear area As3", &mut p.as3, Quantity::Area, u);
        }
    }
}

impl SectionsDialog {
    fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_none_or(|id| !state.model.sections.contains(id)) {
            self.selected = state.model.sections.first_id();
            self.draft = self.selected.map(|id| state.model.sections[id].clone());
        }
        let u = state.units();
        let mut open = true;
        crate::util::dialog(ctx, "Frame sections").open(&mut open).default_size([640.0, 460.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(160.0);
                    egui::ScrollArea::vertical().id_salt("sec_list").max_height(300.0).show(ui, |ui| {
                        for (id, s) in state.model.sections.iter() {
                            if ui.selectable_label(self.selected == Some(id), &s.name).clicked() {
                                self.selected = Some(id);
                                self.draft = Some(s.clone());
                            }
                        }
                    });
                    ui.separator();
                    if ui.button("Add section").clicked() {
                        if let Some(mat) = state.model.materials.first_id() {
                            let s = FrameSection::new(state.model.sections.unique_name("FSEC"), mat, default_shape("I / Wide Flange"));
                            let draft = s.clone();
                            let mut new_id = None;
                            state.edit("Added section", |m| new_id = Some(m.sections.insert(s)));
                            self.selected = new_id;
                            self.draft = Some(draft);
                        } else {
                            state.status = "Define a material first".into();
                        }
                    }
                    if ui.button("Import from CSV...").clicked() {
                        self.start_import(state);
                    }
                    if let Some(id) = self.selected {
                        if ui.button("Copy").clicked() {
                            let mut s = state.model.sections[id].clone();
                            s.name = state.model.sections.unique_name(&s.name);
                            let draft = s.clone();
                            let mut new_id = None;
                            state.edit("Copied section", |m| new_id = Some(m.sections.insert(s)));
                            self.selected = new_id;
                            self.draft = Some(draft);
                        }
                        if ui.button("Delete").clicked() {
                            if state.model.section_in_use(id) {
                                state.status = "Section is assigned to frames and cannot be deleted".into();
                            } else {
                                state.edit("Deleted section", |m| m.delete_section(id));
                                self.selected = None;
                                self.draft = None;
                            }
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    let Some(d) = &mut self.draft else {
                        ui.label("Select a section.");
                        return;
                    };
                    egui::Grid::new("sec_edit").num_columns(2).show(ui, |ui| {
                        ui.label("Name");
                        ui.text_edit_singleline(&mut d.name);
                        ui.end_row();
                        ui.label("Material");
                        let mut mat = Some(d.material);
                        widgets::pick(ui, "sec_mat", &mut mat, &state.model.materials);
                        if let Some(m) = mat {
                            d.material = m;
                        }
                        ui.end_row();
                        ui.label("Shape");
                        let current = d.shape.kind_label();
                        egui::ComboBox::from_id_salt("sec_shape").selected_text(current).show_ui(ui, |ui| {
                            for k in SHAPE_KINDS {
                                if ui.selectable_label(current == k, k).clicked() && current != k {
                                    d.shape = default_shape(k);
                                }
                            }
                        });
                        ui.end_row();
                        shape_fields(ui, &mut d.shape, &u);
                    });
                    egui::CollapsingHeader::new("Property modifiers").show(ui, |ui| {
                        egui::Grid::new("mods").num_columns(2).show(ui, |ui| {
                            let m = &mut d.modifiers;
                            for (label, v) in [
                                ("Area", &mut m.area),
                                ("Shear area 2", &mut m.as2),
                                ("Shear area 3", &mut m.as3),
                                ("Torsion", &mut m.torsion),
                                ("I22", &mut m.i22),
                                ("I33", &mut m.i33),
                                ("Mass", &mut m.mass),
                                ("Weight", &mut m.weight),
                            ] {
                                ui.label(label);
                                ui.add(egui::DragValue::new(v).range(0.0..=100.0).speed(0.01));
                                ui.end_row();
                            }
                        });
                    });
                    match d.shape.validate() {
                        Err(e) => {
                            ui.colored_label(ui.visuals().error_fg_color, e);
                        }
                        Ok(()) => {
                            let p = d.properties();
                            ui.label(RichText::new("Section properties").strong());
                            egui::Grid::new("sec_props").num_columns(4).striped(true).show(ui, |ui| {
                                let cell = |ui: &mut Ui, name: &str, v: f64, q: Quantity| {
                                    ui.label(name);
                                    ui.monospace(format!("{} {}", fmt_num(u.to_display(q, v)), q.label(&u)));
                                };
                                cell(ui, "A", p.area, Quantity::Area);
                                cell(ui, "J", p.torsion, Quantity::Inertia);
                                ui.end_row();
                                cell(ui, "I33", p.i33, Quantity::Inertia);
                                cell(ui, "I22", p.i22, Quantity::Inertia);
                                ui.end_row();
                                cell(ui, "As2", p.as2, Quantity::Area);
                                cell(ui, "As3", p.as3, Quantity::Area);
                                ui.end_row();
                                cell(ui, "S33", p.s33, Quantity::SectionModulus);
                                cell(ui, "S22", p.s22, Quantity::SectionModulus);
                                ui.end_row();
                                cell(ui, "Z33", p.z33, Quantity::SectionModulus);
                                cell(ui, "Z22", p.z22, Quantity::SectionModulus);
                                ui.end_row();
                            });
                            if ui.button("Apply").clicked() {
                                if let Some(id) = self.selected {
                                    let sec = d.clone();
                                    if state.model.sections.find(&sec.name).is_some_and(|o| o != id) {
                                        state.status = format!("A section named '{}' already exists", sec.name);
                                    } else {
                                        state.edit("Edited section", |m| m.sections[id] = sec);
                                    }
                                }
                            }
                        }
                    }
                });
            });
        });
        self.open = open;
        self.show_import(ctx, state);
    }

    pub fn start_import(&mut self, state: &mut State) {
        let Some(material) = state.model.materials.first_id() else {
            state.status = "Define a material first".into();
            return;
        };
        let Some(path) = rfd::FileDialog::new().add_filter("CSV table", &["csv"]).pick_file() else {
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => {
                let text = String::from_utf8(bytes.clone()).unwrap_or_else(|_| bytes.iter().map(|&b| b as char).collect());
                let options = section_import::ImportOptions {
                    preset: section_import::ColumnPreset::AiscShapes,
                    length_unit: keystone_core::units::LengthUnit::In,
                    name_filter: None,
                    material,
                };
                let mut imp = SectionImport {
                    file_name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                    text,
                    options,
                    filter_text: String::new(),
                    report: Err(String::new()),
                };
                imp.refresh();
                self.import = Some(imp);
            }
            Err(e) => state.status = format!("Could not read {}: {e}", path.display()),
        }
    }

    fn show_import(&mut self, ctx: &Context, state: &mut State) {
        let Some(imp) = &mut self.import else {
            return;
        };
        let mut open = true;
        let mut do_import = false;
        let mut changed = false;
        crate::util::dialog(ctx, "Import sections from CSV").open(&mut open).default_width(420.0).show(ctx, |ui| {
            ui.label(format!("File: {}", imp.file_name));
            egui::Grid::new("sec_import_opts").num_columns(2).show(ui, |ui| {
                ui.label("Column preset");
                let cur = imp.options.preset;
                egui::ComboBox::from_id_salt("imp_preset")
                    .selected_text(match cur {
                        section_import::ColumnPreset::AiscShapes => "AISC Shapes Database",
                        section_import::ColumnPreset::Generic => "Generic (name,shape,d,bf,tf,tw,t,od)",
                    })
                    .show_ui(ui, |ui| {
                        for (p, l) in [
                            (section_import::ColumnPreset::AiscShapes, "AISC Shapes Database"),
                            (section_import::ColumnPreset::Generic, "Generic (name,shape,d,bf,tf,tw,t,od)"),
                        ] {
                            if ui.selectable_label(cur == p, l).clicked() && cur != p {
                                imp.options.preset = p;
                                changed = true;
                            }
                        }
                    });
                ui.end_row();
                ui.label("Length unit in file");
                let cur = imp.options.length_unit;
                egui::ComboBox::from_id_salt("imp_unit").selected_text(cur.label()).show_ui(ui, |ui| {
                    for u in keystone_core::units::LengthUnit::ALL {
                        if ui.selectable_label(cur == u, u.label()).clicked() && cur != u {
                            imp.options.length_unit = u;
                            changed = true;
                        }
                    }
                });
                ui.end_row();
                ui.label("Material");
                let mut mat = Some(imp.options.material);
                widgets::pick(ui, "imp_mat", &mut mat, &state.model.materials);
                if let Some(m) = mat {
                    imp.options.material = m;
                }
                ui.end_row();
                ui.label("Name filter");
                changed |= ui.text_edit_singleline(&mut imp.filter_text).changed();
                ui.end_row();
            });
            ui.separator();
            match &imp.report {
                Err(e) => {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
                Ok(r) => {
                    ui.label(format!("{} sections will be imported, {} rows skipped", r.sections.len(), r.skipped.len()));
                    for s in r.sections.iter().take(10) {
                        ui.monospace(format!("{}  ({})", s.name, s.shape.kind_label()));
                    }
                    if r.sections.len() > 10 {
                        ui.label(format!("... and {} more", r.sections.len() - 10));
                    }
                    if !r.skipped.is_empty() {
                        egui::CollapsingHeader::new(format!("Skipped rows ({})", r.skipped.len())).show(ui, |ui| {
                            egui::ScrollArea::vertical().id_salt("imp_skipped").max_height(160.0).show(ui, |ui| {
                                for (line, why) in &r.skipped {
                                    ui.label(format!("line {line}: {why}"));
                                }
                            });
                        });
                    }
                    if ui.add_enabled(!r.sections.is_empty(), egui::Button::new("Import")).clicked() {
                        do_import = true;
                    }
                }
            }
        });
        if changed {
            imp.refresh();
        }
        if do_import {
            if let Ok(report) = &imp.report {
                let secs = report.sections.clone();
                let n = secs.len();
                state.edit("Imported sections", |m| {
                    for mut s in secs {
                        s.name = m.sections.unique_name(&s.name);
                        m.sections.insert(s);
                    }
                });
                state.status = format!("Imported {n} sections");
            }
            open = false;
        }
        if !open {
            self.import = None;
        }
    }
}

// ---- Shell sections ------------------------------------------------------------------------------

#[derive(Default)]
pub struct ShellSectionsDialog {
    pub open: bool,
    selected: Option<ShellSectionId>,
    draft: Option<ShellSection>,
}

impl ShellSectionsDialog {
    fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_none_or(|id| !state.model.shell_sections.contains(id)) {
            self.selected = state.model.shell_sections.first_id();
            self.draft = self.selected.map(|id| state.model.shell_sections[id].clone());
        }
        let u = state.units();
        let mut open = true;
        crate::util::dialog(ctx, "Shell sections").open(&mut open).default_size([560.0, 340.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(160.0);
                    egui::ScrollArea::vertical().id_salt("shell_list").max_height(240.0).show(ui, |ui| {
                        for (id, s) in state.model.shell_sections.iter() {
                            let n = state.model.areas.values().filter(|a| a.section == id).count();
                            if ui.selectable_label(self.selected == Some(id), format!("{}  ({n})", s.name)).clicked() {
                                self.selected = Some(id);
                                self.draft = Some(s.clone());
                            }
                        }
                    });
                    ui.separator();
                    if ui.button("Add section").clicked() {
                        let mat = state
                            .model
                            .materials
                            .iter()
                            .find(|(_, m)| m.kind == MaterialKind::Concrete)
                            .map(|(id, _)| id)
                            .or_else(|| state.model.materials.first_id());
                        if let Some(mat) = mat {
                            let s = ShellSection::new(state.model.shell_sections.unique_name("SLAB"), mat, ShellKind::Shell, 0.2);
                            let draft = s.clone();
                            let mut new_id = None;
                            state.edit("Added shell section", |m| new_id = Some(m.shell_sections.insert(s)));
                            self.selected = new_id;
                            self.draft = Some(draft);
                            if state.active_shell_section.is_none() {
                                state.active_shell_section = new_id;
                            }
                        } else {
                            state.status = "Define a material first".into();
                        }
                    }
                    if let Some(id) = self.selected {
                        if ui.button("Copy").clicked() {
                            let mut s = state.model.shell_sections[id].clone();
                            s.name = state.model.shell_sections.unique_name(&s.name);
                            let draft = s.clone();
                            let mut new_id = None;
                            state.edit("Copied shell section", |m| new_id = Some(m.shell_sections.insert(s)));
                            self.selected = new_id;
                            self.draft = Some(draft);
                        }
                        if ui.button("Delete").clicked() {
                            if state.model.shell_section_in_use(id) {
                                state.status = "Shell section is assigned to areas and cannot be deleted".into();
                            } else {
                                state.edit("Deleted shell section", |m| {
                                    m.shell_sections.remove(id);
                                });
                                self.selected = None;
                                self.draft = None;
                            }
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    let Some(d) = &mut self.draft else {
                        ui.label("No shell sections. Add one to draw areas.");
                        return;
                    };
                    egui::Grid::new("shell_edit").num_columns(2).show(ui, |ui| {
                        ui.label("Name");
                        ui.text_edit_singleline(&mut d.name);
                        ui.end_row();
                        ui.label("Material");
                        let mut mat = Some(d.material);
                        widgets::pick(ui, "shell_mat", &mut mat, &state.model.materials);
                        if let Some(m) = mat {
                            d.material = m;
                        }
                        ui.end_row();
                        ui.label("Type");
                        egui::ComboBox::from_id_salt("shell_kind").selected_text(d.kind.label()).show_ui(ui, |ui| {
                            for k in ShellKind::ALL {
                                ui.selectable_value(&mut d.kind, k, k.label());
                            }
                        });
                        ui.end_row();
                        widgets::quantity_row(ui, "Thickness", &mut d.thickness, Quantity::Length, &u);
                        ui.label("Membrane stiffness ×");
                        ui.add_enabled(d.kind.membrane(), egui::DragValue::new(&mut d.membrane_modifier).range(0.0..=100.0).speed(0.01));
                        ui.end_row();
                        ui.label("Bending stiffness ×");
                        ui.add_enabled(d.kind.plate(), egui::DragValue::new(&mut d.bending_modifier).range(0.0..=100.0).speed(0.01));
                        ui.end_row();
                    });
                    let note = match d.kind {
                        ShellKind::Shell => "Membrane and plate bending behaviour.",
                        ShellKind::Membrane => "In-plane behaviour only (walls, diaphragm slabs).",
                        ShellKind::Plate => "Out-of-plane bending only.",
                    };
                    ui.label(RichText::new(note).weak());
                    if let Some(mat) = state.model.materials.get(d.material) {
                        let w = mat.unit_weight * d.thickness;
                        ui.label(format!("Self-weight: {} {}", fmt_num(u.to_display(Quantity::Pressure, w)), u.label(Quantity::Pressure)));
                    }
                    if d.thickness <= 0.0 {
                        ui.colored_label(ui.visuals().error_fg_color, "Thickness must be positive");
                    } else if d.name.trim().is_empty() {
                        ui.colored_label(ui.visuals().error_fg_color, "Name must not be empty");
                    } else if ui.button("Apply").clicked() {
                        if let Some(id) = self.selected {
                            let sec = d.clone();
                            if state.model.shell_sections.find(&sec.name).is_some_and(|o| o != id) {
                                state.status = format!("A shell section named '{}' already exists", sec.name);
                            } else {
                                state.edit("Edited shell section", |m| m.shell_sections[id] = sec);
                            }
                        }
                    }
                });
            });
        });
        self.open = open;
    }
}

// ---- Diaphragms ----------------------------------------------------------------------------------

#[derive(Default)]
pub struct DiaphragmsDialog {
    pub open: bool,
    draft: Vec<(Option<DiaphragmId>, Diaphragm)>,
    loaded: bool,
}

impl DiaphragmsDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.loaded = false;
    }

    fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if !self.loaded {
            self.draft = state.model.diaphragms.iter().map(|(id, d)| (Some(id), d.clone())).collect();
            self.loaded = true;
        }
        let mut open = true;
        crate::util::dialog(ctx, "Diaphragms").open(&mut open).default_width(360.0).show(ctx, |ui| {
            ui.label(RichText::new("Rigid in-plane (XY) constraints. Assign joints in the inspector.").weak());
            let mut remove = None;
            egui::Grid::new("diaphragms").num_columns(3).striped(true).show(ui, |ui| {
                ui.strong("Name");
                ui.strong("Joints");
                ui.label("");
                ui.end_row();
                for (k, (id, d)) in self.draft.iter_mut().enumerate() {
                    ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(140.0));
                    let n = id.map(|id| state.model.joints.values().filter(|j| j.diaphragm == Some(id)).count()).unwrap_or(0);
                    ui.label(n.to_string());
                    if ui.small_button("x").on_hover_text("Delete (its joints are released)").clicked() {
                        remove = Some(k);
                    }
                    ui.end_row();
                }
            });
            if let Some(k) = remove {
                self.draft.remove(k);
            }
            if ui.button("Add diaphragm").clicked() {
                let name = (1..).map(|n| format!("D{n}")).find(|c| self.draft.iter().all(|(_, d)| &d.name != c)).unwrap();
                self.draft.push((None, Diaphragm { name }));
            }
            let names: std::collections::BTreeSet<&str> = self.draft.iter().map(|(_, d)| d.name.as_str()).collect();
            if names.len() != self.draft.len() || self.draft.iter().any(|(_, d)| d.name.trim().is_empty()) {
                ui.colored_label(ui.visuals().error_fg_color, "Diaphragm names must be unique and non-empty");
            } else if ui.button("Apply").clicked() {
                let draft = self.draft.clone();
                state.edit("Edited diaphragms", |m| {
                    let keep: Vec<DiaphragmId> = draft.iter().filter_map(|(id, _)| *id).collect();
                    let removed: Vec<DiaphragmId> = m.diaphragms.ids().filter(|id| !keep.contains(id)).collect();
                    for id in removed {
                        m.delete_diaphragm(id);
                    }
                    for (id, d) in draft {
                        match id {
                            Some(id) => m.diaphragms[id] = d,
                            None => {
                                m.diaphragms.insert(d);
                            }
                        }
                    }
                });
                self.loaded = false;
            }
        });
        self.open = open;
    }
}

// ---- Load patterns -----------------------------------------------------------------------------

#[derive(Default)]
pub struct PatternsDialog {
    pub open: bool,
    draft: Vec<(Option<PatternId>, LoadPattern)>,
    loaded: bool,
    auto_case: bool,
}

impl PatternsDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.loaded = false;
        self.auto_case = true;
    }

    fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if !self.loaded {
            self.draft = state.model.patterns.iter().map(|(id, p)| (Some(id), p.clone())).collect();
            self.loaded = true;
        }
        let mut open = true;
        crate::util::dialog(ctx, "Load patterns").open(&mut open).default_width(480.0).show(ctx, |ui| {
            let mut remove = None;
            egui::Grid::new("patterns").num_columns(4).striped(true).show(ui, |ui| {
                ui.strong("Name");
                ui.strong("Type");
                ui.strong("Self-weight ×");
                ui.label("");
                ui.end_row();
                for (k, (_, p)) in self.draft.iter_mut().enumerate() {
                    ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(110.0));
                    egui::ComboBox::from_id_salt(("pat_type", k)).selected_text(p.kind.label()).show_ui(ui, |ui| {
                        for t in PatternType::ALL {
                            ui.selectable_value(&mut p.kind, t, t.label());
                        }
                    });
                    ui.add(egui::DragValue::new(&mut p.self_weight).speed(0.05));
                    if ui.small_button("x").clicked() {
                        remove = Some(k);
                    }
                    ui.end_row();
                }
            });
            if let Some(k) = remove {
                self.draft.remove(k);
            }
            ui.horizontal(|ui| {
                if ui.button("Add pattern").clicked() {
                    let n = self.draft.len() + 1;
                    self.draft.push((None, LoadPattern { name: format!("PAT{n}"), kind: PatternType::Other, self_weight: 0.0, notional: None }));
                }
                ui.checkbox(&mut self.auto_case, "Create a load case for new patterns");
            });
            let names: std::collections::BTreeSet<&str> = self.draft.iter().map(|(_, p)| p.name.as_str()).collect();
            if names.len() != self.draft.len() || self.draft.iter().any(|(_, p)| p.name.trim().is_empty()) {
                ui.colored_label(ui.visuals().error_fg_color, "Pattern names must be unique and non-empty");
            } else if ui.button("Apply").clicked() {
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
                                m.add_pattern_with_case(&p.name, p.kind, p.self_weight);
                            }
                            None => {
                                m.patterns.insert(p);
                            }
                        }
                    }
                });
                self.loaded = false;
            }
        });
        self.open = open;
    }
}

// ---- Load cases ----------------------------------------------------------------------------------

#[derive(Default)]
pub struct CasesDialog {
    pub open: bool,
    selected: Option<CaseId>,
    draft: Option<LoadCase>,
    /// Rayleigh helper inputs: damping ratio and two periods (s).
    rayleigh_helper: Option<[f64; 3]>,
}

impl CasesDialog {
    fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_none_or(|id| !state.model.cases.contains(id)) {
            self.selected = state.model.cases.first_id();
            self.draft = self.selected.map(|id| state.model.cases[id].clone());
        }
        let mut open = true;
        crate::util::dialog(ctx, "Load cases").open(&mut open).default_size([560.0, 360.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(160.0);
                    for (id, c) in state.model.cases.iter() {
                        if ui.selectable_label(self.selected == Some(id), format!("{} ({})", c.name, c.type_label())).clicked() {
                            self.selected = Some(id);
                            self.draft = Some(c.clone());
                        }
                    }
                    ui.separator();
                    let mut add = None;
                    if ui.button("Add static case").clicked() {
                        add = Some(LoadCase {
                            name: state.model.cases.unique_name("CASE"),
                            kind: LoadCaseKind::LinearStatic { loads: Vec::new(), use_pdelta: false },
                        });
                    }
                    if ui.button("Add modal case").clicked() {
                        add = Some(LoadCase { name: state.model.cases.unique_name("MODAL"), kind: LoadCaseKind::Modal { modes: 12, use_pdelta: false } });
                    }
                    let modal = state.model.cases.iter().find(|(_, c)| matches!(c.kind, LoadCaseKind::Modal { .. })).map(|(id, _)| id);
                    let spectrum = state.model.spectra.first_id();
                    let can_rs = modal.is_some() && spectrum.is_some();
                    if ui
                        .add_enabled(can_rs, egui::Button::new("Add response spectrum case"))
                        .on_disabled_hover_text("Needs a modal case and a response spectrum function")
                        .clicked()
                    {
                        if let (Some(modal_case), Some(function)) = (modal, spectrum) {
                            add = Some(LoadCase {
                                name: state.model.cases.unique_name("RS"),
                                kind: LoadCaseKind::ResponseSpectrum {
                                    modal_case,
                                    loads: vec![SpectrumLoad { direction: 0, function, scale: 1.0 }],
                                    modal_combination: ModalCombination::Cqc,
                                    directional_combination: DirectionalCombination::Srss,
                                    damping: 0.05,
                                },
                            });
                        }
                    }
                    let function = state.model.time_functions.first_id();
                    if ui
                        .add_enabled(function.is_some(), egui::Button::new("Add time history case"))
                        .on_disabled_hover_text("Needs a time function (Define > Time functions)")
                        .clicked()
                    {
                        if let Some(function) = function {
                            add = Some(new_time_history_case(&state.model, modal, function));
                        }
                    }
                    if let Some(c) = add {
                        let draft = c.clone();
                        let mut new_id = None;
                        state.edit("Added load case", |m| new_id = Some(m.cases.insert(c)));
                        self.selected = new_id;
                        self.draft = Some(draft);
                    }
                    if let Some(id) = self.selected {
                        if ui.button("Delete").clicked() {
                            state.edit("Deleted load case", |m| m.delete_case(id));
                            self.selected = None;
                            self.draft = None;
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    let Some(d) = &mut self.draft else {
                        ui.label("Select a load case.");
                        return;
                    };
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        ui.text_edit_singleline(&mut d.name);
                    });
                    let pdelta_defined = state.model.options.p_delta.is_some();
                    match &mut d.kind {
                        LoadCaseKind::LinearStatic { loads, use_pdelta } => {
                            ui.label(RichText::new("Loads applied").strong());
                            let mut remove = None;
                            egui::Grid::new("case_loads").num_columns(3).show(ui, |ui| {
                                for (k, pf) in loads.iter_mut().enumerate() {
                                    let mut p = Some(pf.pattern);
                                    widgets::pick(ui, ("case_pat", k), &mut p, &state.model.patterns);
                                    if let Some(p) = p {
                                        pf.pattern = p;
                                    }
                                    ui.add(egui::DragValue::new(&mut pf.factor).speed(0.05));
                                    if ui.small_button("x").clicked() {
                                        remove = Some(k);
                                    }
                                    ui.end_row();
                                }
                            });
                            if let Some(k) = remove {
                                loads.remove(k);
                            }
                            if ui.button("Add load pattern").clicked() {
                                if let Some(p) = state.model.patterns.first_id() {
                                    loads.push(PatternFactor { pattern: p, factor: 1.0 });
                                }
                            }
                            ui.add_enabled(pdelta_defined, egui::Checkbox::new(use_pdelta, "Use P-Delta stiffness"))
                                .on_disabled_hover_text("Define P-Delta loads under Analyze > Options first");
                        }
                        LoadCaseKind::Modal { modes, use_pdelta } => {
                            ui.horizontal(|ui| {
                                ui.label("Number of modes");
                                ui.add(egui::DragValue::new(modes).range(1..=1000));
                            });
                            ui.add_enabled(pdelta_defined, egui::Checkbox::new(use_pdelta, "Use P-Delta stiffness"));
                        }
                        LoadCaseKind::ResponseSpectrum { modal_case, loads, modal_combination, directional_combination, damping } => {
                            egui::Grid::new("rs_settings").num_columns(2).show(ui, |ui| {
                                ui.label("Modal case");
                                let name = state.model.cases.name_of(*modal_case).to_string();
                                egui::ComboBox::from_id_salt("rs_modal").selected_text(name).show_ui(ui, |ui| {
                                    for (id, c) in state.model.cases.iter() {
                                        if matches!(c.kind, LoadCaseKind::Modal { .. }) {
                                            ui.selectable_value(modal_case, id, &c.name);
                                        }
                                    }
                                });
                                ui.end_row();
                                ui.label("Modal combination");
                                egui::ComboBox::from_id_salt("rs_mc").selected_text(modal_combination.label()).show_ui(ui, |ui| {
                                    for c in ModalCombination::ALL {
                                        ui.selectable_value(modal_combination, c, c.label());
                                    }
                                });
                                ui.end_row();
                                ui.label("Directional combination");
                                egui::ComboBox::from_id_salt("rs_dc").selected_text(directional_combination.label()).show_ui(ui, |ui| {
                                    for c in DirectionalCombination::ALL {
                                        ui.selectable_value(directional_combination, c, c.label());
                                    }
                                });
                                ui.end_row();
                                ui.label("Damping ratio");
                                ui.add(egui::DragValue::new(damping).range(0.0..=0.5).speed(0.005));
                                ui.end_row();
                            });
                            ui.label(RichText::new("Ground accelerations (acceleration = Sa · g · scale)").strong());
                            let mut remove = None;
                            egui::Grid::new("rs_loads").num_columns(4).show(ui, |ui| {
                                ui.label("Direction");
                                ui.label("Function");
                                ui.label("Scale");
                                ui.end_row();
                                for (k, l) in loads.iter_mut().enumerate() {
                                    egui::ComboBox::from_id_salt(("rs_dir", k)).selected_text(["X", "Y", "Z"][l.direction.min(2)]).width(50.0).show_ui(ui, |ui| {
                                        for (d, n) in ["X", "Y", "Z"].iter().enumerate() {
                                            ui.selectable_value(&mut l.direction, d, *n);
                                        }
                                    });
                                    let mut f = Some(l.function);
                                    widgets::pick(ui, ("rs_fn", k), &mut f, &state.model.spectra);
                                    if let Some(f) = f {
                                        l.function = f;
                                    }
                                    ui.add(egui::DragValue::new(&mut l.scale).speed(0.01)).on_hover_text("For design spectra this is often Ie/R");
                                    if ui.small_button("x").clicked() {
                                        remove = Some(k);
                                    }
                                    ui.end_row();
                                }
                            });
                            if let Some(k) = remove {
                                loads.remove(k);
                            }
                            if ui.button("Add direction").clicked() {
                                if let Some(f) = state.model.spectra.first_id() {
                                    let used: Vec<usize> = loads.iter().map(|l| l.direction).collect();
                                    let direction = (0..3).find(|d| !used.contains(d)).unwrap_or(0);
                                    loads.push(SpectrumLoad { direction, function: f, scale: 1.0 });
                                }
                            }
                        }
                        LoadCaseKind::LinearTimeHistory { method, loads, steps, dt } => {
                            let helper = self.rayleigh_helper.get_or_insert([0.05, 1.0, 0.1]);
                            time_history_case_editor(ui, &state.model, method, loads, steps, dt, helper);
                        }
                    }
                    if ui.button("Apply").clicked() {
                        if let Some(id) = self.selected {
                            let c = d.clone();
                            if state.model.cases.find(&c.name).is_some_and(|o| o != id) {
                                state.status = format!("A load case named '{}' already exists", c.name);
                            } else {
                                state.edit("Edited load case", |m| m.cases[id] = c);
                            }
                        }
                    }
                });
            });
        });
        self.open = open;
    }
}

/// A new linear time history case: modal superposition when a modal case
/// exists, otherwise direct integration; X ground acceleration from `function`.
fn new_time_history_case(model: &Model, modal: Option<CaseId>, function: TimeFunctionId) -> LoadCase {
    let method = match modal {
        Some(modal_case) => TimeHistoryMethod::ModalSuperposition { modal_case, damping: 0.05 },
        None => TimeHistoryMethod::average_acceleration(RayleighDamping::from_periods(1.0, 0.1, 0.05)),
    };
    let dt = 0.01;
    let duration = model.time_functions[function].kind.duration();
    let steps = ((duration / dt).ceil() as usize).clamp(100, 100_000);
    LoadCase {
        name: model.cases.unique_name("TH"),
        kind: LoadCaseKind::LinearTimeHistory {
            method,
            loads: vec![TimeHistoryLoad { source: TimeHistorySource::GroundAcceleration { direction: 0 }, function, scale: 1.0 }],
            steps,
            dt,
        },
    }
}

fn th_source_label(model: &Model, source: TimeHistorySource) -> String {
    match source {
        TimeHistorySource::GroundAcceleration { direction } => format!("Ground accel. {}", ["X", "Y", "Z"][direction.min(2)]),
        TimeHistorySource::Pattern(p) => format!("Pattern {}", model.patterns.name_of(p)),
    }
}

/// Editor for the settings and loads of a linear time history case.
fn time_history_case_editor(
    ui: &mut Ui,
    model: &Model,
    method: &mut TimeHistoryMethod,
    loads: &mut Vec<TimeHistoryLoad>,
    steps: &mut usize,
    dt: &mut f64,
    helper: &mut [f64; 3],
) {
    let modal = model.cases.iter().find(|(_, c)| matches!(c.kind, LoadCaseKind::Modal { .. })).map(|(id, _)| id);
    egui::Grid::new("th_settings").num_columns(2).show(ui, |ui| {
        ui.label("Method");
        let mut is_modal = matches!(method, TimeHistoryMethod::ModalSuperposition { .. });
        ui.horizontal(|ui| {
            if ui
                .add_enabled(modal.is_some(), egui::RadioButton::new(is_modal, "Modal superposition"))
                .on_disabled_hover_text("Needs a modal case")
                .clicked()
            {
                is_modal = true;
            }
            if ui.radio(!is_modal, "Direct integration").clicked() {
                is_modal = false;
            }
        });
        match (is_modal, &*method) {
            (true, TimeHistoryMethod::DirectIntegration { .. }) => {
                if let Some(modal_case) = modal {
                    *method = TimeHistoryMethod::ModalSuperposition { modal_case, damping: 0.05 };
                }
            }
            (false, TimeHistoryMethod::ModalSuperposition { .. }) => {
                *method = TimeHistoryMethod::average_acceleration(RayleighDamping::from_periods(helper[1], helper[2], helper[0]));
            }
            _ => {}
        }
        ui.end_row();
        match method {
            TimeHistoryMethod::ModalSuperposition { modal_case, damping } => {
                ui.label("Modal case");
                egui::ComboBox::from_id_salt("th_modal").selected_text(model.cases.name_of(*modal_case).to_string()).show_ui(ui, |ui| {
                    for (id, c) in model.cases.iter() {
                        if matches!(c.kind, LoadCaseKind::Modal { .. }) {
                            ui.selectable_value(modal_case, id, &c.name);
                        }
                    }
                });
                ui.end_row();
                ui.label("Damping ratio (all modes)");
                ui.add(egui::DragValue::new(damping).range(0.0..=0.99).speed(0.005));
                ui.end_row();
            }
            TimeHistoryMethod::DirectIntegration { damping, gamma, beta, alpha } => {
                ui.label("Rayleigh mass coeff. (1/s)");
                ui.add(egui::DragValue::new(&mut damping.mass_coeff).range(0.0..=f64::MAX).speed(0.01).max_decimals(6));
                ui.end_row();
                ui.label("Rayleigh stiffness coeff. (s)");
                ui.add(egui::DragValue::new(&mut damping.stiffness_coeff).range(0.0..=f64::MAX).speed(0.0001).max_decimals(8));
                ui.end_row();
                ui.label("Newmark gamma");
                ui.add(egui::DragValue::new(gamma).range(0.5..=1.0).speed(0.005));
                ui.end_row();
                ui.label("Newmark beta");
                ui.add(egui::DragValue::new(beta).range(0.01..=1.0).speed(0.005));
                ui.end_row();
                ui.label("HHT alpha");
                ui.add(egui::DragValue::new(alpha).range(-1.0 / 3.0..=0.0).speed(0.005));
                ui.end_row();
            }
        }
        ui.label("Time step (s)");
        ui.add(egui::DragValue::new(dt).range(1e-6..=10.0).speed(0.001).max_decimals(6));
        ui.end_row();
        ui.label("Number of steps");
        ui.add(egui::DragValue::new(steps).range(1..=MAX_TIME_STEPS));
        ui.end_row();
    });
    ui.label(RichText::new(format!("Analysed duration: {} s", fmt_num(*steps as f64 * *dt))).small().weak());
    if let TimeHistoryMethod::DirectIntegration { damping, gamma, beta, alpha } = method {
        ui.horizontal(|ui| {
            if ui.small_button("Average acceleration").on_hover_text("gamma = 1/2, beta = 1/4, alpha = 0").clicked() {
                (*gamma, *beta, *alpha) = (0.5, 0.25, 0.0);
            }
            if ui.small_button("HHT alpha = -0.1").on_hover_text("Mild numerical damping of the high modes").clicked() {
                if let TimeHistoryMethod::DirectIntegration { gamma: g, beta: b, alpha: a, .. } = TimeHistoryMethod::hht(*damping, -0.1) {
                    (*gamma, *beta, *alpha) = (g, b, a);
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Damping");
            ui.add(egui::DragValue::new(&mut helper[0]).range(0.0..=0.5).speed(0.005));
            ui.label("at T1");
            ui.add(egui::DragValue::new(&mut helper[1]).range(0.001..=100.0).speed(0.01).suffix(" s"));
            ui.label("and T2");
            ui.add(egui::DragValue::new(&mut helper[2]).range(0.001..=100.0).speed(0.01).suffix(" s"));
            if ui.button("Set").on_hover_text("Rayleigh coefficients giving this damping ratio at both periods").clicked() {
                *damping = RayleighDamping::from_periods(helper[1], helper[2], helper[0]);
            }
        });
        let ratio = |t: f64| damping.ratio_at(2.0 * std::f64::consts::PI / t);
        ui.label(
            RichText::new(format!(
                "Damping ratio {:.3} at T1 = {} s, {:.3} at T2 = {} s",
                ratio(helper[1]),
                fmt_num(helper[1]),
                ratio(helper[2]),
                fmt_num(helper[2])
            ))
            .small()
            .weak(),
        );
    }
    ui.label(RichText::new("Loads (ground acceleration = f(t) · scale · g; pattern = loads · f(t) · scale)").strong());
    let mut remove = None;
    egui::Grid::new("th_loads").num_columns(4).show(ui, |ui| {
        ui.label("Load");
        ui.label("Function");
        ui.label("Scale");
        ui.end_row();
        for (k, l) in loads.iter_mut().enumerate() {
            egui::ComboBox::from_id_salt(("th_src", k)).selected_text(th_source_label(model, l.source)).width(150.0).show_ui(ui, |ui| {
                for direction in 0..3 {
                    let src = TimeHistorySource::GroundAcceleration { direction };
                    ui.selectable_value(&mut l.source, src, th_source_label(model, src));
                }
                for (p, _) in model.patterns.iter() {
                    let src = TimeHistorySource::Pattern(p);
                    ui.selectable_value(&mut l.source, src, th_source_label(model, src));
                }
            });
            let mut f = Some(l.function);
            widgets::pick(ui, ("th_fn", k), &mut f, &model.time_functions);
            if let Some(f) = f {
                l.function = f;
            }
            ui.add(egui::DragValue::new(&mut l.scale).speed(0.01));
            if ui.small_button("x").clicked() {
                remove = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove {
        loads.remove(k);
    }
    if ui.button("Add load").clicked() {
        if let Some(function) = model.time_functions.first_id() {
            loads.push(TimeHistoryLoad { source: TimeHistorySource::GroundAcceleration { direction: 0 }, function, scale: 1.0 });
        }
    }
}

// ---- Combinations ------------------------------------------------------------------------------

#[derive(Default)]
pub struct CombosDialog {
    pub open: bool,
    selected: Option<ComboId>,
    draft: Option<Combination>,
}

/// Basic strength combinations for the dead/live patterns present in the model.
fn generate_combos(model: &mut Model, eurocode: bool) {
    let case_of = |m: &Model, kinds: &[PatternType]| -> Vec<CaseId> {
        m.cases
            .iter()
            .filter(|(_, c)| match &c.kind {
                LoadCaseKind::LinearStatic { loads, .. } => {
                    loads.len() == 1 && m.patterns.get(loads[0].pattern).is_some_and(|p| kinds.contains(&p.kind))
                }
                _ => false,
            })
            .map(|(id, _)| id)
            .collect()
    };
    let dead = case_of(model, &[PatternType::Dead, PatternType::SuperDead]);
    let live = case_of(model, &[PatternType::Live, PatternType::RoofLive, PatternType::Snow]);
    if dead.is_empty() {
        return;
    }
    let items = |cases: &[CaseId], f: f64| cases.iter().map(|&c| (ResultSource::Case(c), f)).collect::<Vec<_>>();
    let (a, b, (gd, gl)) = if eurocode { ("EC 1.35G", "EC 1.35G+1.5Q", (1.35, 1.5)) } else { ("1.4D", "1.2D+1.6L", (1.2, 1.6)) };
    let first = if eurocode { 1.35 } else { 1.4 };
    let n1 = model.combos.unique_name(a);
    let c1 = model.add_combo(&n1, ComboType::LinearAdd, &items(&dead, first));
    let mut env = vec![(ResultSource::Combo(c1), 1.0)];
    if !live.is_empty() {
        let mut it = items(&dead, gd);
        it.extend(items(&live, gl));
        let n2 = model.combos.unique_name(b);
        env.push((ResultSource::Combo(model.add_combo(&n2, ComboType::LinearAdd, &it)), 1.0));
    }
    let name = model.combos.unique_name(if eurocode { "EC ENVELOPE" } else { "ENVELOPE" });
    model.add_combo(&name, ComboType::Envelope, &env);
}

impl CombosDialog {
    fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_none_or(|id| !state.model.combos.contains(id)) {
            self.selected = state.model.combos.first_id();
            self.draft = self.selected.map(|id| state.model.combos[id].clone());
        }
        let mut open = true;
        crate::util::dialog(ctx, "Load combinations").open(&mut open).default_size([600.0, 380.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(170.0);
                    egui::ScrollArea::vertical().id_salt("combo_list").max_height(260.0).show(ui, |ui| {
                        for (id, c) in state.model.combos.iter() {
                            if ui.selectable_label(self.selected == Some(id), &c.name).clicked() {
                                self.selected = Some(id);
                                self.draft = Some(c.clone());
                            }
                        }
                    });
                    ui.separator();
                    if ui.button("Add combination").clicked() {
                        let c = Combination { name: state.model.combos.unique_name("COMB"), kind: ComboType::LinearAdd, items: Vec::new() };
                        let draft = c.clone();
                        let mut new_id = None;
                        state.edit("Added combination", |m| new_id = Some(m.combos.insert(c)));
                        self.selected = new_id;
                        self.draft = Some(draft);
                    }
                    if ui.button("Add basic US combos").on_hover_text("1.4D, 1.2D+1.6L and their envelope").clicked() {
                        state.edit("Added combinations", |m| generate_combos(m, false));
                    }
                    if ui.button("Add basic Eurocode combos").on_hover_text("1.35G, 1.35G+1.5Q and their envelope").clicked() {
                        state.edit("Added combinations", |m| generate_combos(m, true));
                    }
                    if let Some(id) = self.selected {
                        if ui.button("Delete").clicked() {
                            state.edit("Deleted combination", |m| m.delete_combo(id));
                            self.selected = None;
                            self.draft = None;
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    let Some(d) = &mut self.draft else {
                        ui.label("Select a combination.");
                        return;
                    };
                    let model = &state.model;
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        ui.text_edit_singleline(&mut d.name);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Type");
                        egui::ComboBox::from_id_salt("combo_type").selected_text(d.kind.label()).show_ui(ui, |ui| {
                            for t in ComboType::ALL {
                                ui.selectable_value(&mut d.kind, t, t.label());
                            }
                        });
                    });
                    let sources: Vec<(ResultSource, String)> = model
                        .cases
                        .iter()
                        .filter(|(_, c)| c.is_combinable())
                        .map(|(id, c)| (ResultSource::Case(id), c.name.clone()))
                        .chain(
                            model
                                .combos
                                .iter()
                                .filter(|(id, _)| Some(*id) != self.selected)
                                .map(|(id, c)| (ResultSource::Combo(id), format!("{} (combo)", c.name))),
                        )
                        .collect();
                    let mut remove = None;
                    egui::Grid::new("combo_items").num_columns(3).show(ui, |ui| {
                        for (k, it) in d.items.iter_mut().enumerate() {
                            let label = sources.iter().find(|s| s.0 == it.source).map(|s| s.1.clone()).unwrap_or_else(|| "?".into());
                            egui::ComboBox::from_id_salt(("combo_src", k)).selected_text(label).width(170.0).show_ui(ui, |ui| {
                                for (s, n) in &sources {
                                    ui.selectable_value(&mut it.source, *s, n);
                                }
                            });
                            ui.add(egui::DragValue::new(&mut it.factor).speed(0.05));
                            if ui.small_button("x").clicked() {
                                remove = Some(k);
                            }
                            ui.end_row();
                        }
                    });
                    if let Some(k) = remove {
                        d.items.remove(k);
                    }
                    if ui.button("Add item").clicked() {
                        if let Some((s, _)) = sources.first() {
                            d.items.push(ComboItem { source: *s, factor: 1.0 });
                        }
                    }
                    if ui.button("Apply").clicked() {
                        if let Some(id) = self.selected {
                            let c = d.clone();
                            if state.model.combos.find(&c.name).is_some_and(|o| o != id) {
                                state.status = format!("A combination named '{}' already exists", c.name);
                            } else {
                                state.edit("Edited combination", |m| m.combos[id] = c);
                            }
                        }
                    }
                });
            });
        });
        self.open = open;
    }
}

// ---- Notional loads ----------------------------------------------------------------------------

/// Define › Notional loads…: creates one notional pattern (and case) per
/// gravity pattern and direction (AISC 360-16 C2.2b). The forces are computed
/// at analysis time from the gravity the pattern puts on each joint, so they
/// follow later changes of the gravity loads.
#[derive(Default)]
pub struct NotionalDialog {
    pub open: bool,
    gravity: Vec<(PatternId, bool)>,
    directions: [bool; 2],
    ratio: f64,
    /// Total gravity and notional force per selected pattern (preview).
    preview: Option<Result<Vec<(String, f64)>, String>>,
}

impl NotionalDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.gravity.clear();
        self.preview = None;
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.gravity.is_empty() {
            let defaults = notional::default_gravity_patterns(&state.model);
            self.gravity = state
                .model
                .patterns
                .iter()
                .filter(|(_, p)| p.notional.is_none())
                .map(|(id, _)| (id, defaults.contains(&id)))
                .collect();
            self.directions = [true, true];
            self.ratio = state.model.options.direct_analysis().map_or(0.002, |d| d.notional_ratio());
        }
        let mut open = true;
        let mut generate = false;
        crate::util::dialog(ctx, "Notional loads").open(&mut open).default_width(420.0).show(ctx, |ui| {
            ui.label("AISC 360-16 C2.2b: Ni = ratio · Yi at every joint carrying gravity, in each horizontal direction.");
            ui.add_space(4.0);
            ui.label(RichText::new("Gravity patterns").strong());
            for (id, on) in &mut self.gravity {
                ui.checkbox(on, state.model.patterns.name_of(*id));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Directions");
                ui.checkbox(&mut self.directions[0], "X");
                ui.checkbox(&mut self.directions[1], "Y");
            });
            ui.horizontal(|ui| {
                ui.label("Ratio Ni / Yi");
                ui.add(egui::DragValue::new(&mut self.ratio).speed(0.0001).range(0.0..=0.05).max_decimals(4));
            })
            .response
            .on_hover_text("0.002 (C2.2b, α applied by the analysis for ASD); 0.003 with the τb = 1 option of C2.3(c).");
            if state.model.options.direct_analysis().is_none() {
                ui.label(
                    RichText::new("The direct analysis method is off (Analysis options): notional loads are still generated.")
                        .small()
                        .weak(),
                );
            }
            ui.label(
                RichText::new(
                    "One pattern and one linear static case per gravity pattern and direction; the combination \
                     wizard adds them to the ASCE 7 gravity combinations with the factor of their gravity case.",
                )
                .small()
                .weak(),
            );
            ui.separator();
            if ui.button("Preview totals").clicked() {
                let mut rows = Vec::new();
                let mut err = None;
                for &(id, on) in &self.gravity {
                    if !on {
                        continue;
                    }
                    match keystone_solver::gravity_joint_loads(&state.model, id) {
                        Ok(y) => rows.push((state.model.patterns.name_of(id).to_string(), y.iter().map(|v| v.1).sum::<f64>())),
                        Err(e) => err = Some(e.to_string()),
                    }
                }
                self.preview = Some(match err {
                    Some(e) => Err(e),
                    None => Ok(rows),
                });
            }
            if let Some(p) = &self.preview {
                match p {
                    Ok(rows) => {
                        let u = &state.model.display_units;
                        egui::Grid::new("notional_preview").num_columns(3).striped(true).show(ui, |ui| {
                            ui.strong("Pattern");
                            ui.strong("ΣYi");
                            ui.strong("ΣNi");
                            ui.end_row();
                            for (name, total) in rows {
                                ui.label(name);
                                let force = |v: f64| format!("{} {}", fmt_num(u.to_display(Quantity::Force, v)), Quantity::Force.label(u));
                                ui.label(force(*total));
                                ui.label(force(self.ratio * total));
                                ui.end_row();
                            }
                        });
                    }
                    Err(e) => {
                        ui.label(RichText::new(e).color(ui.visuals().error_fg_color));
                    }
                }
            }
            ui.separator();
            generate = ui.button("Generate").clicked();
        });
        if generate {
            let spec = notional::NotionalSpec {
                gravity: self.gravity.iter().filter(|g| g.1).map(|g| g.0).collect(),
                directions: NotionalDirection::ALL.into_iter().zip(self.directions).filter(|d| d.1).map(|d| d.0).collect(),
                ratio: self.ratio,
            };
            let mut out = notional::NotionalOutcome::default();
            state.edit("Generated notional loads", |m| out = notional::add_notional_patterns(m, &spec));
            state.status = format!(
                "Notional loads: {} pattern(s), {} new case(s), {} updated",
                out.patterns.len(),
                out.cases.len(),
                out.updated
            );
            open = false;
        }
        self.open = open;
    }
}

// ---- Analysis options --------------------------------------------------------------------------

#[derive(Default)]
pub struct OptionsDialog {
    pub open: bool,
    draft: Option<AnalysisOptions>,
}

impl OptionsDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.draft = None;
    }

    fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let d = self.draft.get_or_insert_with(|| state.model.options.clone());
        let mut open = true;
        let mut apply = false;
        crate::util::dialog(ctx, "Analysis options").open(&mut open).default_width(460.0).show(ctx, |ui| {
            ui.label(RichText::new("Active degrees of freedom").strong());
            ui.horizontal(|ui| {
                for (label, preset) in [
                    ("Space frame", AnalysisOptions::SPACE_FRAME),
                    ("Plane frame XZ", AnalysisOptions::PLANE_FRAME_XZ),
                    ("Plane grid XY", AnalysisOptions::PLANE_GRID_XY),
                    ("Space truss", AnalysisOptions::SPACE_TRUSS),
                ] {
                    if ui.selectable_label(d.active_dofs == preset, label).clicked() {
                        d.active_dofs = preset;
                    }
                }
            });
            ui.horizontal(|ui| {
                for (k, n) in DOF_LABELS.iter().enumerate() {
                    ui.checkbox(&mut d.active_dofs[k], *n);
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Output stations per frame (minimum)");
                ui.add(egui::DragValue::new(&mut d.output_stations).range(2..=101));
            });
            ui.separator();
            let mut has_pdelta = d.p_delta.is_some();
            if ui.checkbox(&mut has_pdelta, RichText::new("P-Delta (geometric stiffness from gravity loads)").strong()).changed() {
                d.p_delta = if has_pdelta { Some(PDeltaOptions::default()) } else { None };
            }
            if let Some(pd) = &mut d.p_delta {
                pattern_factor_table(ui, "pd_loads", &mut pd.loads, &state.model);
                ui.horizontal(|ui| {
                    ui.label("Max iterations");
                    ui.add(egui::DragValue::new(&mut pd.max_iterations).range(2..=200));
                    ui.label("Tolerance");
                    ui.add(egui::DragValue::new(&mut pd.tolerance).range(1e-10..=0.1).speed(1e-5));
                });
                ui.label(RichText::new("Load cases opt in with “Use P-Delta stiffness”.").small().weak());
                ui.add_space(4.0);
                let mut dam = pd.direct_analysis.is_some();
                if ui
                    .checkbox(&mut dam, "Direct analysis method (AISC 360-16 Chapter C)")
                    .on_hover_text(
                        "Static P-Delta cases use 0.8·τb·EI and 0.8·EA for steel members (C2.3); \
                         steel design then takes K = 1 (C3). Modal cases keep the full stiffness.",
                    )
                    .changed()
                {
                    pd.direct_analysis = dam.then(DirectAnalysis::default);
                }
                if let Some(da) = &mut pd.direct_analysis {
                    ui.indent("dam", |ui| {
                        for t in TauB::ALL {
                            ui.radio_value(&mut da.tau_b, t, t.label());
                        }
                        ui.horizontal(|ui| {
                            ui.label("Design basis");
                            ui.radio_value(&mut da.asd, false, "LRFD (α = 1.0)");
                            ui.radio_value(&mut da.asd, true, "ASD (α = 1.6)")
                                .on_hover_text("P-Delta loads are ASD level; their axial forces are multiplied by 1.6 (C2.1(4)).");
                        });
                        ui.label(
                            RichText::new(format!(
                                "Notional loads: {} × gravity (Define › Notional loads…).",
                                da.notional_ratio()
                            ))
                            .small()
                            .weak(),
                        );
                    });
                }
            }
            ui.separator();
            ui.label(RichText::new("Mass source").strong());
            ui.checkbox(&mut d.mass_source.element_self_mass, "Element self mass");
            ui.checkbox(&mut d.mass_source.joint_mass, "Additional joint masses");
            ui.label("Gravity loads converted to mass:");
            pattern_factor_table(ui, "mass_loads", &mut d.mass_source.patterns, &state.model);
            ui.separator();
            apply = ui.button("Apply").clicked();
        });
        if apply {
            let opts = d.clone();
            state.edit("Edited analysis options", |m| m.options = opts);
        }
        self.open = open;
    }
}

fn pattern_factor_table(ui: &mut Ui, id: &str, rows: &mut Vec<PatternFactor>, model: &Model) {
    let mut remove = None;
    egui::Grid::new(id).num_columns(3).show(ui, |ui| {
        for (k, pf) in rows.iter_mut().enumerate() {
            let mut p = Some(pf.pattern);
            widgets::pick(ui, (id, k), &mut p, &model.patterns);
            if let Some(p) = p {
                pf.pattern = p;
            }
            ui.add(egui::DragValue::new(&mut pf.factor).speed(0.05));
            if ui.small_button("x").clicked() {
                remove = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove {
        rows.remove(k);
    }
    if ui.small_button("Add pattern").clicked() {
        if let Some(p) = model.patterns.first_id() {
            rows.push(PatternFactor { pattern: p, factor: 1.0 });
        }
    }
}

// ---- Response spectrum functions ---------------------------------------------------------------

#[derive(Default)]
pub struct SpectraDialog {
    pub open: bool,
    selected: Option<SpectrumId>,
    draft: Option<SpectrumFunction>,
    points_text: String,
    points_error: Option<String>,
}

fn points_to_text(points: &[[f64; 2]]) -> String {
    points.iter().map(|p| format!("{}, {}", fmt_num(p[0]), fmt_num(p[1]))).collect::<Vec<_>>().join("\n")
}

fn text_to_points(text: &str) -> Result<Vec<[f64; 2]>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let nums: Vec<f64> = line
            .split(|c: char| c == ',' || c.is_whitespace() || c == ';')
            .filter(|t| !t.is_empty())
            .map(|t| t.parse::<f64>().map_err(|_| format!("line {}: '{t}' is not a number", n + 1)))
            .collect::<Result<_, _>>()?;
        if nums.len() != 2 {
            return Err(format!("line {}: expected 'period, acceleration'", n + 1));
        }
        out.push([nums[0], nums[1]]);
    }
    Ok(out)
}

/// Small line plot of Sa(T) for 0 ≤ T ≤ 4 s.
fn spectrum_plot(ui: &mut Ui, kind: &SpectrumKind) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(360.0, 170.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    painter.rect_filled(rect, 4.0, visuals.extreme_bg_color);
    let t_max = 4.0;
    let samples: Vec<(f64, f64)> = (0..=200).map(|k| {
        let t = t_max * k as f64 / 200.0;
        (t, kind.sa(t))
    }).collect();
    let sa_max = samples.iter().map(|s| s.1).fold(0.0f64, f64::max).max(1e-6) * 1.15;
    let inner = rect.shrink2(egui::vec2(34.0, 18.0));
    let to_screen = |t: f64, a: f64| egui::pos2(inner.left() + (t / t_max) as f32 * inner.width(), inner.bottom() - (a / sa_max) as f32 * inner.height());
    let axis = egui::Stroke::new(1.0, visuals.weak_text_color());
    painter.line_segment([inner.left_bottom(), inner.right_bottom()], axis);
    painter.line_segment([inner.left_bottom(), inner.left_top()], axis);
    let font = egui::FontId::proportional(10.0);
    for t in [0.0, 1.0, 2.0, 3.0, 4.0] {
        painter.text(to_screen(t, 0.0) + egui::vec2(0.0, 3.0), egui::Align2::CENTER_TOP, format!("{t}"), font.clone(), visuals.weak_text_color());
    }
    painter.text(to_screen(0.0, sa_max / 1.15), egui::Align2::RIGHT_CENTER, fmt_num(sa_max / 1.15), font.clone(), visuals.weak_text_color());
    painter.text(inner.right_bottom() + egui::vec2(0.0, -12.0), egui::Align2::RIGHT_BOTTOM, "T (s)", font.clone(), visuals.weak_text_color());
    painter.text(inner.left_top() + egui::vec2(4.0, -2.0), egui::Align2::LEFT_TOP, "Sa (g)", font, visuals.weak_text_color());
    let pts: Vec<egui::Pos2> = samples.iter().map(|&(t, a)| to_screen(t, a)).collect();
    painter.add(egui::Shape::line(pts, egui::Stroke::new(2.0, egui::Color32::from_rgb(90, 160, 255))));
}

impl SpectraDialog {
    fn select(&mut self, state: &State, id: Option<SpectrumId>) {
        self.selected = id;
        self.draft = id.map(|i| state.model.spectra[i].clone());
        self.points_text = match &self.draft {
            Some(SpectrumFunction { kind: SpectrumKind::UserDefined { points }, .. }) => points_to_text(points),
            _ => String::new(),
        };
        self.points_error = None;
    }

    fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_none_or(|id| !state.model.spectra.contains(id)) {
            let first = state.model.spectra.first_id();
            self.select(state, first);
        }
        let mut open = true;
        crate::util::dialog(ctx, "Response spectrum functions").open(&mut open).default_size([640.0, 440.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(160.0);
                    let mut clicked = None;
                    for (id, f) in state.model.spectra.iter() {
                        if ui.selectable_label(self.selected == Some(id), format!("{} ({})", f.name, f.kind.label())).clicked() {
                            clicked = Some(id);
                        }
                    }
                    if let Some(id) = clicked {
                        self.select(state, Some(id));
                    }
                    ui.separator();
                    let mut add = None;
                    if ui.button("Add ASCE 7").clicked() {
                        add = Some(SpectrumFunction { name: state.model.spectra.unique_name("ASCE7"), kind: SpectrumKind::Asce7 { sds: 1.0, sd1: 0.6, tl: 8.0 } });
                    }
                    if ui.button("Add Eurocode 8").clicked() {
                        add = Some(SpectrumFunction {
                            name: state.model.spectra.unique_name("EC8"),
                            kind: SpectrumKind::Eurocode8 { ag: 0.25, soil: SoilClass::B, spectrum_type: 1, damping: 0.05, q: Some(3.9) },
                        });
                    }
                    if ui.button("Add user defined").clicked() {
                        add = Some(SpectrumFunction {
                            name: state.model.spectra.unique_name("USER"),
                            kind: SpectrumKind::UserDefined { points: vec![[0.0, 0.4], [0.2, 1.0], [0.6, 1.0], [2.0, 0.3], [4.0, 0.15]] },
                        });
                    }
                    if let Some(f) = add {
                        let mut new_id = None;
                        state.edit("Added spectrum function", |m| new_id = Some(m.spectra.insert(f)));
                        self.select(state, new_id);
                    }
                    if let Some(id) = self.selected {
                        if ui.button("Delete").clicked() {
                            if state.model.spectrum_in_use(id) {
                                state.status = "Spectrum function is used by a load case and cannot be deleted".into();
                            } else {
                                state.edit("Deleted spectrum function", |m| {
                                    m.spectra.remove(id);
                                });
                                self.select(state, None);
                            }
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    let Some(d) = &mut self.draft else {
                        ui.label("Add a spectrum function.");
                        return;
                    };
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        ui.text_edit_singleline(&mut d.name);
                    });
                    match &mut d.kind {
                        SpectrumKind::Asce7 { sds, sd1, tl } => {
                            egui::Grid::new("asce7").num_columns(2).show(ui, |ui| {
                                ui.label("SDS (g)");
                                ui.add(egui::DragValue::new(sds).speed(0.01).range(0.0..=5.0));
                                ui.end_row();
                                ui.label("SD1 (g)");
                                ui.add(egui::DragValue::new(sd1).speed(0.01).range(0.0..=5.0));
                                ui.end_row();
                                ui.label("TL (s)");
                                ui.add(egui::DragValue::new(tl).speed(0.1).range(0.1..=20.0));
                                ui.end_row();
                            });
                        }
                        SpectrumKind::Eurocode8 { ag, soil, spectrum_type, damping, q } => {
                            egui::Grid::new("ec8").num_columns(2).show(ui, |ui| {
                                ui.label("ag (g)");
                                ui.add(egui::DragValue::new(ag).speed(0.01).range(0.0..=2.0));
                                ui.end_row();
                                ui.label("Ground type");
                                egui::ComboBox::from_id_salt("ec8_soil").selected_text(soil.label()).show_ui(ui, |ui| {
                                    for s in SoilClass::ALL {
                                        ui.selectable_value(soil, s, s.label());
                                    }
                                });
                                ui.end_row();
                                ui.label("Spectrum type");
                                ui.horizontal(|ui| {
                                    ui.radio_value(spectrum_type, 1, "1");
                                    ui.radio_value(spectrum_type, 2, "2");
                                });
                                ui.end_row();
                                let mut design = q.is_some();
                                ui.label("Design spectrum");
                                if ui.checkbox(&mut design, "use behaviour factor q").changed() {
                                    *q = if design { Some(3.9) } else { None };
                                }
                                ui.end_row();
                                match q {
                                    Some(qv) => {
                                        ui.label("q");
                                        ui.add(egui::DragValue::new(qv).speed(0.05).range(1.0..=8.0));
                                    }
                                    None => {
                                        ui.label("Damping ratio");
                                        ui.add(egui::DragValue::new(damping).speed(0.005).range(0.005..=0.5));
                                    }
                                }
                                ui.end_row();
                            });
                            let (s, tb, tc, td) = SpectrumKind::ec8_parameters(*soil, *spectrum_type);
                            ui.label(RichText::new(format!("S = {s}, TB = {tb} s, TC = {tc} s, TD = {td} s")).small().weak());
                        }
                        SpectrumKind::UserDefined { points } => {
                            ui.label("One 'period, Sa (g)' pair per line:");
                            if ui.add(egui::TextEdit::multiline(&mut self.points_text).desired_rows(6).desired_width(220.0)).changed() {
                                match text_to_points(&self.points_text) {
                                    Ok(p) => {
                                        *points = p;
                                        self.points_error = None;
                                    }
                                    Err(e) => self.points_error = Some(e),
                                }
                            }
                            if let Some(e) = &self.points_error {
                                ui.colored_label(ui.visuals().error_fg_color, e);
                            }
                        }
                    }
                    spectrum_plot(ui, &d.kind);
                    match d.kind.validate() {
                        Err(e) => {
                            ui.colored_label(ui.visuals().error_fg_color, e);
                        }
                        Ok(()) if self.points_error.is_none() => {
                            if ui.button("Apply").clicked() {
                                if let Some(id) = self.selected {
                                    let f = d.clone();
                                    if state.model.spectra.find(&f.name).is_some_and(|o| o != id) {
                                        state.status = format!("A spectrum function named '{}' already exists", f.name);
                                    } else {
                                        state.edit("Edited spectrum function", |m| m.spectra[id] = f);
                                    }
                                }
                            }
                        }
                        Ok(()) => {}
                    }
                });
            });
        });
        self.open = open;
    }
}

// ---- Time functions ----------------------------------------------------------------------------

/// Text import settings and the last file read.
struct TimeImport {
    file: Option<(String, String)>,
    header_lines: usize,
    pairs: bool,
    dt: f64,
    message: Option<Result<String, String>>,
}

impl Default for TimeImport {
    fn default() -> Self {
        Self { file: None, header_lines: 0, pairs: false, dt: 0.01, message: None }
    }
}

/// Tables longer than this are not shown as editable text.
const MAX_EDITABLE_VALUES: usize = 2000;

#[derive(Default)]
pub struct TimeFunctionsDialog {
    pub open: bool,
    selected: Option<TimeFunctionId>,
    draft: Option<TimeFunction>,
    text: String,
    text_error: Option<String>,
    import: TimeImport,
}

fn values_to_text(values: &[f64]) -> String {
    values.iter().map(|v| fmt_num(*v)).collect::<Vec<_>>().join("\n")
}

/// Points of a time function for plotting, reduced to at most ~2 per pixel column.
fn time_function_samples(kind: &TimeFunctionKind, columns: usize) -> (f64, Vec<(f64, f64)>) {
    let duration = kind.duration();
    let t_max = match kind {
        TimeFunctionKind::Ramp { rise_time, .. } => 2.0 * rise_time,
        _ => duration * 1.05,
    }
    .max(1e-6);
    let raw: Vec<(f64, f64)> = match kind {
        TimeFunctionKind::Table { dt, values } => values.iter().enumerate().map(|(k, &v)| (k as f64 * dt, v)).collect(),
        TimeFunctionKind::Points { points } => points.iter().map(|p| (p[0], p[1])).collect(),
        _ => (0..=4 * columns).map(|k| {
            let t = t_max * k as f64 / (4 * columns) as f64;
            (t, kind.value(t))
        }).collect(),
    };
    (t_max, decimate(raw, t_max, columns))
}

/// Keeps the smallest and largest point of each of `columns` time slots, in
/// time order, so long records draw quickly without losing their peaks.
fn decimate(raw: Vec<(f64, f64)>, t_max: f64, columns: usize) -> Vec<(f64, f64)> {
    if raw.len() <= 2 * columns || !(t_max > 0.0) {
        return raw;
    }
    let mut out = Vec::with_capacity(2 * columns + 2);
    let width = t_max / columns as f64;
    let mut k = 0;
    while k < raw.len() {
        let col = (raw[k].0 / width).floor();
        let mut lo = raw[k];
        let mut hi = raw[k];
        while k < raw.len() && (raw[k].0 / width).floor() == col {
            if raw[k].1 < lo.1 {
                lo = raw[k];
            }
            if raw[k].1 > hi.1 {
                hi = raw[k];
            }
            k += 1;
        }
        if lo.0 <= hi.0 {
            out.extend([lo, hi]);
        } else {
            out.extend([hi, lo]);
        }
    }
    out
}

/// A named, coloured series of (time, value) points.
type Series<'a> = (&'a str, egui::Color32, Vec<(f64, f64)>);

/// Line plot of one or more series against time.
fn time_plot(ui: &mut Ui, size: egui::Vec2, t_max: f64, series: &[Series<'_>], y_label: &str) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    painter.rect_filled(rect, 4.0, visuals.extreme_bg_color);
    let peak = series.iter().flat_map(|s| s.2.iter().map(|p| p.1.abs())).fold(0.0f64, f64::max).max(1e-12);
    let y_max = peak * 1.15;
    let inner = egui::Rect::from_min_max(rect.min + egui::vec2(58.0, 16.0), rect.max - egui::vec2(12.0, 20.0));
    let to_screen = |t: f64, v: f64| {
        egui::pos2(
            inner.left() + (t / t_max) as f32 * inner.width(),
            inner.center().y - (v / y_max) as f32 * inner.height() * 0.5,
        )
    };
    let weak = visuals.weak_text_color();
    let grid = egui::Stroke::new(0.5, weak.gamma_multiply(0.35));
    let axis = egui::Stroke::new(1.0, weak);
    let font = egui::FontId::proportional(10.0);
    // Time ticks at a round step (1, 2 or 5 × 10^k) giving about five intervals.
    let raw = t_max / 5.0;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10.0 * mag);
    let mut t = 0.0;
    while t <= t_max * (1.0 + 1e-9) {
        let x = to_screen(t, 0.0).x;
        painter.line_segment([egui::pos2(x, inner.top()), egui::pos2(x, inner.bottom())], grid);
        painter.text(egui::pos2(x, inner.bottom() + 3.0), egui::Align2::CENTER_TOP, fmt_num((t / step).round() * step), font.clone(), weak);
        t += step;
    }
    // Values at ±peak, three significant digits.
    let short = |v: f64| {
        let digits = (2 - v.abs().log10().floor() as i32).max(0) as usize;
        if (1e-3..1e5).contains(&v.abs()) { format!("{v:.digits$}") } else { format!("{v:.2e}") }
    };
    for v in [peak, -peak] {
        let y = to_screen(0.0, v).y;
        painter.line_segment([egui::pos2(inner.left(), y), egui::pos2(inner.right(), y)], grid);
        painter.text(egui::pos2(inner.left() - 4.0, y), egui::Align2::RIGHT_CENTER, short(v), font.clone(), weak);
    }
    painter.line_segment([to_screen(0.0, 0.0), to_screen(t_max, 0.0)], axis);
    painter.line_segment([inner.left_bottom(), inner.left_top()], axis);
    painter.text(egui::pos2(inner.left() - 4.0, inner.center().y), egui::Align2::RIGHT_CENTER, "0", font.clone(), weak);
    painter.text(egui::pos2(rect.left() + 4.0, rect.bottom() - 4.0), egui::Align2::LEFT_BOTTOM, "t (s)", font.clone(), weak);
    painter.text(egui::pos2(rect.left() + 4.0, rect.top() + 3.0), egui::Align2::LEFT_TOP, y_label, font.clone(), weak);
    let mut legend_x = inner.right();
    for (name, color, points) in series.iter().rev() {
        let pts: Vec<egui::Pos2> = points.iter().map(|&(t, v)| to_screen(t, v)).collect();
        painter.add(egui::Shape::line(pts, egui::Stroke::new(1.5, *color)));
        if series.len() > 1 {
            let r = painter.text(egui::pos2(legend_x, rect.top() + 3.0), egui::Align2::RIGHT_TOP, *name, font.clone(), *color);
            legend_x = r.left() - 10.0;
        }
    }
}

fn time_function_plot(ui: &mut Ui, kind: &TimeFunctionKind) {
    let (t_max, samples) = time_function_samples(kind, 360);
    time_plot(ui, egui::vec2(380.0, 170.0), t_max, &[("f(t)", egui::Color32::from_rgb(90, 160, 255), samples)], "f(t)");
}

impl TimeFunctionsDialog {
    pub fn open(&mut self) {
        self.open = true;
    }

    fn select(&mut self, state: &State, id: Option<TimeFunctionId>) {
        self.selected = id;
        self.draft = id.map(|i| state.model.time_functions[i].clone());
        self.refresh_text();
    }

    fn refresh_text(&mut self) {
        self.text = match self.draft.as_ref().map(|d| &d.kind) {
            Some(TimeFunctionKind::Points { points }) => points_to_text(points),
            Some(TimeFunctionKind::Table { values, .. }) if values.len() <= MAX_EDITABLE_VALUES => values_to_text(values),
            _ => String::new(),
        };
        self.text_error = None;
    }

    /// Re-reads the imported file with the current settings into the draft.
    fn apply_import(&mut self) {
        let Some((name, text)) = &self.import.file else { return };
        let layout = if self.import.pairs { SeriesLayout::TimeValue } else { SeriesLayout::EqualSpacing { dt: self.import.dt } };
        match parse_time_series(text, self.import.header_lines, layout) {
            Ok(kind) => {
                self.import.message = Some(Ok(format!(
                    "{name}: {} values over {} s, peak {}",
                    kind.sample_count(),
                    fmt_num(kind.duration()),
                    fmt_num(kind.peak())
                )));
                if let Some(d) = &mut self.draft {
                    d.kind = kind;
                }
                self.refresh_text();
            }
            Err(e) => self.import.message = Some(Err(format!("{name}: {e}"))),
        }
    }

    fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_none_or(|id| !state.model.time_functions.contains(id)) {
            let first = state.model.time_functions.first_id();
            self.select(state, first);
        }
        let mut open = true;
        crate::util::dialog(ctx, "Time functions").open(&mut open).default_size([680.0, 500.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(160.0);
                    let mut clicked = None;
                    for (id, f) in state.model.time_functions.iter() {
                        if ui.selectable_label(self.selected == Some(id), format!("{} ({})", f.name, f.kind.label())).clicked() {
                            clicked = Some(id);
                        }
                    }
                    if let Some(id) = clicked {
                        self.select(state, Some(id));
                    }
                    ui.separator();
                    let names = &state.model.time_functions;
                    let mut add = None;
                    if ui.button("Add sine").clicked() {
                        add = Some(TimeFunction {
                            name: names.unique_name("SINE"),
                            kind: TimeFunctionKind::Sine { period: 0.5, amplitude: 1.0, cycles: 4.0 },
                        });
                    }
                    if ui.button("Add ramp").clicked() {
                        add = Some(TimeFunction { name: names.unique_name("RAMP"), kind: TimeFunctionKind::Ramp { rise_time: 1.0, amplitude: 1.0 } });
                    }
                    if ui.button("Add points").clicked() {
                        add = Some(TimeFunction {
                            name: names.unique_name("POINTS"),
                            kind: TimeFunctionKind::Points { points: vec![[0.0, 0.0], [0.1, 1.0], [0.2, 0.0]] },
                        });
                    }
                    if ui.button("Add table").clicked() {
                        add = Some(TimeFunction {
                            name: names.unique_name("RECORD"),
                            kind: TimeFunctionKind::Table { dt: 0.01, values: vec![0.0, 0.05, -0.08, 0.1, -0.04, 0.0] },
                        });
                    }
                    if let Some(f) = add {
                        let mut new_id = None;
                        state.edit("Added time function", |m| new_id = Some(m.time_functions.insert(f)));
                        self.select(state, new_id);
                    }
                    if let Some(id) = self.selected {
                        if ui.button("Delete").clicked() {
                            if state.model.time_function_in_use(id) {
                                state.status = "Time function is used by a load case and cannot be deleted".into();
                            } else {
                                state.edit("Deleted time function", |m| {
                                    m.time_functions.remove(id);
                                });
                                self.select(state, None);
                            }
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| self.editor(ui, state));
            });
        });
        self.open = open;
    }

    fn editor(&mut self, ui: &mut Ui, state: &mut State) {
        if self.draft.is_none() {
            ui.label("Add a time function. Accelerograms can be imported from text files into a table or points function.");
            return;
        }
        let mut import_now = false;
        {
            let d = self.draft.as_mut().unwrap();
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut d.name);
            });
            match &mut d.kind {
                TimeFunctionKind::Sine { period, amplitude, cycles } => {
                    egui::Grid::new("tf_sine").num_columns(2).show(ui, |ui| {
                        ui.label("Period (s)");
                        ui.add(egui::DragValue::new(period).speed(0.01).range(1e-4..=1000.0));
                        ui.end_row();
                        ui.label("Amplitude");
                        ui.add(egui::DragValue::new(amplitude).speed(0.01));
                        ui.end_row();
                        ui.label("Number of cycles");
                        ui.add(egui::DragValue::new(cycles).speed(0.1).range(0.01..=1.0e5));
                        ui.end_row();
                    });
                }
                TimeFunctionKind::Ramp { rise_time, amplitude } => {
                    egui::Grid::new("tf_ramp").num_columns(2).show(ui, |ui| {
                        ui.label("Rise time (s)");
                        ui.add(egui::DragValue::new(rise_time).speed(0.01).range(1e-6..=1000.0));
                        ui.end_row();
                        ui.label("Amplitude");
                        ui.add(egui::DragValue::new(amplitude).speed(0.01));
                        ui.end_row();
                    });
                }
                TimeFunctionKind::Points { points } => {
                    ui.label("One 'time (s), value' pair per line:");
                    let edit = egui::TextEdit::multiline(&mut self.text).desired_rows(6).desired_width(240.0);
                    if egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| ui.add(edit)).inner.changed() {
                        match text_to_points(&self.text) {
                            Ok(p) => {
                                *points = p;
                                self.text_error = None;
                            }
                            Err(e) => self.text_error = Some(e),
                        }
                    }
                }
                TimeFunctionKind::Table { dt, values } => {
                    ui.horizontal(|ui| {
                        ui.label("Time step (s)");
                        ui.add(egui::DragValue::new(dt).speed(0.001).range(1e-6..=100.0).max_decimals(6));
                    });
                    if values.len() <= MAX_EDITABLE_VALUES {
                        ui.label("Values at t = 0, dt, 2 dt, ... (any separators):");
                        let edit = egui::TextEdit::multiline(&mut self.text).desired_rows(6).desired_width(240.0);
                        if egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| ui.add(edit)).inner.changed() {
                            match parse_time_series(&self.text, 0, SeriesLayout::EqualSpacing { dt: *dt }) {
                                Ok(TimeFunctionKind::Table { values: v, .. }) => {
                                    *values = v;
                                    self.text_error = None;
                                }
                                Ok(_) => {}
                                Err(e) => self.text_error = Some(e),
                            }
                        }
                    } else {
                        ui.label(RichText::new("Large table: edit the source file and import it again.").weak());
                    }
                }
            }
            if let Some(e) = &self.text_error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            let k = &d.kind;
            let what = if matches!(k, TimeFunctionKind::Points { .. }) { "points" } else { "values" };
            let summary = match k.sample_count() {
                0 => format!("Duration {} s, peak {}", fmt_num(k.duration()), fmt_num(k.peak())),
                n => format!("{n} {what}, duration {} s, peak {}", fmt_num(k.duration()), fmt_num(k.peak())),
            };
            ui.label(RichText::new(summary).small().weak());
            time_function_plot(ui, k);
        }

        egui::CollapsingHeader::new("Import from text file").default_open(true).show(ui, |ui| {
            let imp = &mut self.import;
            let mut changed = false;
            ui.horizontal(|ui| {
                changed |= ui.radio_value(&mut imp.pairs, false, "Values at equal steps").changed();
                changed |= ui.radio_value(&mut imp.pairs, true, "Time, value pairs").changed();
            });
            ui.horizontal(|ui| {
                ui.label("Header lines to skip");
                changed |= ui.add(egui::DragValue::new(&mut imp.header_lines).range(0..=1000)).changed();
                if !imp.pairs {
                    ui.label("Time step (s)");
                    changed |= ui.add(egui::DragValue::new(&mut imp.dt).speed(0.001).range(1e-6..=100.0).max_decimals(6)).changed();
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Choose file...").clicked() {
                    if let Some(path) = rfd::FileDialog::new().add_filter("Text", &["txt", "csv", "dat", "acc", "at2", "th"]).add_filter("All files", &["*"]).pick_file() {
                        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        match std::fs::read_to_string(&path) {
                            Ok(text) => {
                                imp.file = Some((name, text));
                                import_now = true;
                            }
                            Err(e) => imp.message = Some(Err(format!("Could not read {name}: {e}"))),
                        }
                    }
                }
                if imp.file.is_some() && ui.button("Read again").on_hover_text("Re-read the file with these settings").clicked() {
                    import_now = true;
                }
            });
            import_now |= changed && imp.file.is_some();
            if let Some((_, text)) = &imp.file {
                let head: Vec<&str> = text.lines().take(3).collect();
                ui.label(RichText::new(format!("First lines:\n{}", head.join("\n"))).small().monospace().weak());
            }
            match &imp.message {
                Some(Ok(m)) => {
                    ui.label(RichText::new(m).small());
                }
                Some(Err(e)) => {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
                None => {
                    ui.label(RichText::new("The file replaces this function's data (Apply to keep it).").small().weak());
                }
            }
        });
        if import_now {
            self.apply_import();
        }

        let d = self.draft.as_ref().unwrap();
        match d.kind.validate() {
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            Ok(()) if self.text_error.is_none() => {
                if ui.button("Apply").clicked() {
                    if let Some(id) = self.selected {
                        let f = d.clone();
                        if state.model.time_functions.find(&f.name).is_some_and(|o| o != id) {
                            state.status = format!("A time function named '{}' already exists", f.name);
                        } else {
                            state.edit("Edited time function", |m| m.time_functions[id] = f);
                        }
                    }
                }
            }
            Ok(()) => {}
        }
    }
}

// ---- Time history plot -----------------------------------------------------------------------

#[derive(Default)]
pub struct TimeHistoryPlot {
    pub open: bool,
    case: Option<CaseId>,
    joint: Option<JointId>,
    base_reaction: bool,
}

impl TimeHistoryPlot {
    fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let mut open = true;
        crate::util::dialog(ctx, "Time history plot").open(&mut open).default_width(600.0).show(ctx, |ui| {
            let Some(res) = state.results.clone() else {
                ui.label("Run the analysis to see time history results.");
                return;
            };
            let model = &state.model;
            let cases: Vec<CaseId> = model.cases.ids().filter(|&id| res.time_history(id).is_some()).collect();
            if self.case.is_none_or(|c| !cases.contains(&c)) {
                self.case = cases.first().copied();
            }
            let Some(case) = self.case else {
                ui.label("No time history case has results.");
                return;
            };
            let th = res.time_history(case).unwrap();
            if self.joint.is_none_or(|j| !th.joint_histories.contains_key(&j)) {
                self.joint = state
                    .selection
                    .joints
                    .iter()
                    .copied()
                    .find(|j| th.joint_histories.contains_key(j))
                    .or_else(|| keystone_io::tables::default_history_joints(model, &res, case).first().copied());
            }
            ui.horizontal(|ui| {
                ui.label("Case");
                egui::ComboBox::from_id_salt("thp_case").selected_text(model.cases.name_of(case).to_string()).show_ui(ui, |ui| {
                    for &c in &cases {
                        ui.selectable_value(&mut self.case, Some(c), model.cases.name_of(c));
                    }
                });
                ui.radio_value(&mut self.base_reaction, false, "Joint displacement");
                ui.radio_value(&mut self.base_reaction, true, "Base reaction");
            });
            let units = state.units();
            let (labels, quantity, values): ([&str; 3], Quantity, Vec<[f64; 6]>) = if self.base_reaction {
                (["FX", "FY", "FZ"], Quantity::Force, th.base_reaction_history.clone())
            } else {
                ui.horizontal(|ui| {
                    ui.label("Joint");
                    let mut j = self.joint;
                    let current = j.map(|j| model.joints.name_of(j).to_string()).unwrap_or_else(|| "-".into());
                    egui::ComboBox::from_id_salt("thp_joint").selected_text(current).show_ui(ui, |ui| {
                        for &id in th.joint_histories.keys() {
                            ui.selectable_value(&mut j, Some(id), model.joints.name_of(id));
                        }
                    });
                    self.joint = j;
                });
                let h = self.joint.and_then(|j| th.joint_histories.get(&j)).cloned().unwrap_or_default();
                (["UX", "UY", "UZ"], Quantity::Length, h)
            };
            let colors = [egui::Color32::from_rgb(230, 90, 80), egui::Color32::from_rgb(90, 190, 100), egui::Color32::from_rgb(90, 160, 255)];
            let mut series = Vec::new();
            let mut peaks = Vec::new();
            let largest = values.iter().flat_map(|v| v[..3].iter()).fold(0.0f64, |m, v| m.max(v.abs()));
            for d in 0..3 {
                let pts: Vec<(f64, f64)> = th.times.iter().zip(&values).map(|(&t, v)| (t, units.to_display(quantity, v[d]))).collect();
                let (tp, vp) = pts.iter().fold((0.0, 0.0f64), |b, &(t, v)| if v.abs() > b.1.abs() { (t, v) } else { b });
                // Components at round-off level relative to the others are not shown.
                let raw_peak = values.iter().fold(0.0f64, |m, v| m.max(v[d].abs()));
                if raw_peak > 1e-6 * largest && raw_peak > 0.0 {
                    peaks.push((labels[d], vp, tp));
                    series.push((labels[d], colors[d], decimate(pts, th.times.last().copied().unwrap_or(1.0), 560)));
                }
            }
            let t_max = th.times.last().copied().unwrap_or(1.0).max(1e-9);
            let unit = units.label(quantity);
            time_plot(ui, egui::vec2(560.0, 240.0), t_max, &series, &unit);
            if peaks.is_empty() {
                ui.label(RichText::new("No response in X, Y or Z.").weak());
            }
            for (label, vp, tp) in peaks {
                ui.label(format!("{label} peak {} {unit} at t = {} s", fmt_num(vp), fmt_num(tp)));
            }
        });
        self.open = open;
    }
}

// ---- Opening a define window at an item (navigator "Edit…") ------------------------------------

/// A named item edited in one of the define windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefineItem {
    Material(MaterialId),
    Section(SectionId),
    ShellSection(ShellSectionId),
    Diaphragm(DiaphragmId),
    Pattern(PatternId),
    Case(CaseId),
    Combo(ComboId),
    Spectrum(SpectrumId),
    TimeFunction(TimeFunctionId),
}

impl Dialogs {
    /// Opens the define window of `item` with the item selected (the list
    /// windows of diaphragms and patterns show every item at once).
    pub fn edit_item(&mut self, state: &State, item: DefineItem) {
        let m = &state.model;
        match item {
            DefineItem::Material(id) => {
                let d = &mut self.materials;
                d.open = true;
                d.selected = Some(id);
                d.draft = m.materials.get(id).cloned();
            }
            DefineItem::Section(id) => {
                let d = &mut self.sections;
                d.open = true;
                d.selected = Some(id);
                d.draft = m.sections.get(id).cloned();
            }
            DefineItem::ShellSection(id) => {
                let d = &mut self.shell_sections;
                d.open = true;
                d.selected = Some(id);
                d.draft = m.shell_sections.get(id).cloned();
            }
            DefineItem::Diaphragm(_) => self.diaphragms.open(),
            DefineItem::Pattern(_) => self.patterns.open(),
            DefineItem::Case(id) => {
                let d = &mut self.cases;
                d.open = true;
                d.selected = Some(id);
                d.draft = m.cases.get(id).cloned();
            }
            DefineItem::Combo(id) => {
                let d = &mut self.combos;
                d.open = true;
                d.selected = Some(id);
                d.draft = m.combos.get(id).cloned();
            }
            DefineItem::Spectrum(id) => {
                self.spectra.open = true;
                self.spectra.select(state, Some(id).filter(|&i| m.spectra.contains(i)));
            }
            DefineItem::TimeFunction(id) => {
                self.time_functions.open = true;
                self.time_functions.select(state, Some(id).filter(|&i| m.time_functions.contains(i)));
            }
        }
    }
}
