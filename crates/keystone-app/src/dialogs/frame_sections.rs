//! Define › Frame sections window and the CSV section import.

use super::*;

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
        "Tube" => SectionShape::Tube { depth: 0.2, width: 0.1, flange_thickness: 0.008, web_thickness: 0.008, corner_radius: 0.0 },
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
    pub(crate) selected: Option<SectionId>,
    pub(crate) draft: Option<FrameSection>,
    import: Option<SectionImport>,
    /// The "Add from library…" window.
    pub library: super::section_library::SectionLibraryWindow,
}

/// State of the "Import from CSV" window.
struct SectionImport {
    file_name: String,
    text: String,
    options: sections_csv::ImportOptions,
    filter_text: String,
    report: Result<sections_csv::ImportReport, String>,
}

impl SectionImport {
    fn refresh(&mut self) {
        let f = self.filter_text.trim();
        self.options.name_filter = if f.is_empty() { None } else { Some(f.to_string()) };
        self.report = sections_csv::import_csv(&self.text, &self.options);
    }
}

fn shape_fields(ui: &mut Ui, shape: &mut SectionShape, u: &UnitSystem) {
    let l = Quantity::SectionDimension;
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
        SectionShape::Tube { depth, width, flange_thickness, web_thickness, corner_radius } => {
            widgets::quantity_row(ui, "Depth", depth, l, u);
            widgets::quantity_row(ui, "Width", width, l, u);
            widgets::quantity_row(ui, "Flange thickness", flange_thickness, l, u);
            widgets::quantity_row(ui, "Web thickness", web_thickness, l, u);
            widgets::quantity_row(ui, "Corner radius (outer)", corner_radius, l, u).on_hover_text(
                "Outside corner radius; 0 = square corners. Cold-formed and AISC tubes: about 2× the wall \
                 thickness. The inside radius is this less the wall thickness.",
            );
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
            widgets::quantity_row(ui, "Area", &mut p.area, Quantity::SectionArea, u);
            widgets::quantity_row(ui, "Torsional constant J", &mut p.torsion, Quantity::Inertia, u);
            widgets::quantity_row(ui, "I33 (major)", &mut p.i33, Quantity::Inertia, u);
            widgets::quantity_row(ui, "I22 (minor)", &mut p.i22, Quantity::Inertia, u);
            widgets::quantity_row(ui, "Shear area As2", &mut p.as2, Quantity::SectionArea, u);
            widgets::quantity_row(ui, "Shear area As3", &mut p.as3, Quantity::SectionArea, u);
        }
    }
}

impl SectionsDialog {
    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        // The library window stays open when Frame sections is closed.
        self.library.show(ctx, state);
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
                    if ui.button("Add from library…").clicked() {
                        self.library.open(state);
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
                                    ui.monospace(u.format_with_unit(q, v));
                                };
                                cell(ui, "A", p.area, Quantity::SectionArea);
                                cell(ui, "J", p.torsion, Quantity::Inertia);
                                ui.end_row();
                                cell(ui, "I33", p.i33, Quantity::Inertia);
                                cell(ui, "I22", p.i22, Quantity::Inertia);
                                ui.end_row();
                                cell(ui, "As2", p.as2, Quantity::SectionArea);
                                cell(ui, "As3", p.as3, Quantity::SectionArea);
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
                let options = sections_csv::ImportOptions {
                    preset: sections_csv::ColumnPreset::AiscShapes,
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
                        sections_csv::ColumnPreset::AiscShapes => "AISC Shapes Database",
                        sections_csv::ColumnPreset::Generic => "Generic (name,shape,d,bf,tf,tw,t,od)",
                    })
                    .show_ui(ui, |ui| {
                        for (p, l) in [
                            (sections_csv::ColumnPreset::AiscShapes, "AISC Shapes Database"),
                            (sections_csv::ColumnPreset::Generic, "Generic (name,shape,d,bf,tf,tw,t,od)"),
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
