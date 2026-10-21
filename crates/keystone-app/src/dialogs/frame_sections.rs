//! Define › Frame sections window and the CSV section import.
//!
//! The Name field is a type-ahead (as RFEM's): typing "W18X50", "IPE 240"
//! or "SHS 100x6" lists the matching entries of the installed section tables
//! and, for names that define their geometry ("RHS 200x100x8", "Rect
//! 300x600"), the parametric shape; choosing one fills the shape. The right
//! side shows the section drawn to scale with its dimensions, its properties
//! in readable units (mm, cm², cm⁴ or in, in², in⁴) and where it is used.
//! "Along the member: Tapered" makes it a tapered section (see
//! [`super::taper_editor`]): the right side then shows the elevation of the
//! taper and the shape and properties at a station along it.

use super::section_drawing::{self, PropertyUnits, dim_unit};
use super::*;
use keystone_library::sections::names::producer_series;
use keystone_library::{Library, Suggestion};

pub(super) const SHAPE_KINDS: [&str; 12] = [
    "I / Wide Flange",
    "Asymmetric I",
    "Channel",
    "Double channel",
    "Tee",
    "Angle",
    "Double angle",
    "Tube",
    "Pipe",
    "Rectangle",
    "Circle",
    "General",
];

pub(super) fn default_shape(kind: &str) -> SectionShape {
    match kind {
        "I / Wide Flange" => SectionShape::ISection {
            depth: 0.3,
            flange_width: 0.15,
            flange_thickness: 0.0107,
            web_thickness: 0.0071,
            root_radius: 0.0,
        },
        "Asymmetric I" => SectionShape::AsymmetricI {
            depth: 0.6,
            top_flange_width: 0.25,
            top_flange_thickness: 0.02,
            bottom_flange_width: 0.3,
            bottom_flange_thickness: 0.025,
            web_thickness: 0.01,
        },
        "Channel" => SectionShape::Channel {
            depth: 0.2,
            flange_width: 0.075,
            flange_thickness: 0.0115,
            web_thickness: 0.0085,
            root_radius: 0.0,
        },
        "Double channel" => SectionShape::DoubleChannel {
            depth: 0.2,
            flange_width: 0.075,
            flange_thickness: 0.0115,
            web_thickness: 0.0085,
            separation: 0.01,
            root_radius: 0.0,
        },
        "Tee" => SectionShape::Tee {
            depth: 0.15,
            flange_width: 0.15,
            flange_thickness: 0.012,
            web_thickness: 0.008,
            root_radius: 0.0,
        },
        "Angle" => SectionShape::Angle {
            depth: 0.1,
            width: 0.1,
            flange_thickness: 0.01,
            web_thickness: 0.01,
            root_radius: 0.0,
        },
        "Double angle" => SectionShape::DoubleAngle {
            depth: 0.1,
            width: 0.1,
            flange_thickness: 0.01,
            web_thickness: 0.01,
            separation: 0.01,
            root_radius: 0.0,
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

/// Type-ahead state of the Name field.
#[derive(Default)]
struct TypeAhead {
    open: bool,
    suggestions: Vec<Suggestion>,
    /// Shown when nothing matches (what is missing, what can be typed).
    hint: Option<Hint>,
    /// Where the list was drawn last frame (to keep it while it is clicked).
    rect: Option<egui::Rect>,
}

#[derive(Debug, Clone, PartialEq)]
enum Hint {
    /// A producer series no installed table has.
    NoTable { series: &'static str, what: &'static str, any_tables: bool },
    /// Neither a table entry nor a parametric name.
    Nothing,
}

/// How many suggestions the Name field lists.
const SUGGESTIONS: usize = 8;

/// Names Keystone builds without a table (shown as examples).
const PARAMETRIC_EXAMPLES: &str = "RHS 200x100x8, SHS 100x6, CHS 168.3x8, Rect 300x600, FL 100x10, SQ 50, RD 20, L 100x10";

impl TypeAhead {
    fn refresh(&mut self, text: &str, lib: &Library, unit: keystone_core::units::LengthUnit) {
        self.suggestions = lib.suggest(text, unit, SUGGESTIONS);
        self.hint = if !self.suggestions.is_empty() || text.trim().is_empty() {
            None
        } else if let Some((series, what)) = producer_series(text) {
            Some(Hint::NoTable { series, what, any_tables: lib.has_user_tables() })
        } else {
            Some(Hint::Nothing)
        };
        self.open = !text.trim().is_empty();
    }
}

/// The name and the detail line a suggestion is listed with.
fn suggestion_label(s: &Suggestion, lib: &Library, u: &UnitSystem) -> (String, String) {
    match s {
        Suggestion::Entry(r) => {
            let e = lib.entry(*r);
            let (d, b) = e.shape.outline();
            let du = dim_unit(u).label();
            (
                e.name.clone(),
                format!(
                    "{} · {} × {} {du} · {}",
                    e.kind().label(),
                    section_drawing::dim(d, u),
                    section_drawing::dim(b, u),
                    lib.tables[r.table].meta.display_name()
                ),
            )
        }
        Suggestion::Parametric(p) => {
            (p.name.clone(), format!("parametric {} · {}", p.shape.kind_label().to_lowercase(), p.note))
        }
    }
}

#[derive(Default)]
pub struct SectionsDialog {
    pub open: bool,
    pub(crate) selected: Option<SectionId>,
    pub(crate) draft: Option<FrameSection>,
    import: Option<SectionImport>,
    typeahead: TypeAhead,
    /// The "Add from library…" window.
    pub library: super::section_library::SectionLibraryWindow,
    /// Station readout of a tapered section.
    taper_view: super::taper_editor::TaperView,
    /// A switch or close waiting for an answer about unapplied edits.
    unsaved: widgets::Unsaved<SectionId>,
    /// Open the Section Designer on this section (`Some(None)`: a new one).
    pub(crate) open_designer: Option<Option<SectionId>>,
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

/// A section dimension (SI, m) edited in mm or in.
fn dim_row(ui: &mut Ui, label: &str, value_si: &mut f64, u: &UnitSystem) -> egui::Response {
    ui.label(label);
    let unit = dim_unit(u);
    let mut v = *value_si / unit.to_si();
    let speed = (v.abs() * 0.01).max(0.01);
    let r = widgets::formula_value(ui, &mut v, unit.label(), speed);
    if r.changed() {
        *value_si = v * unit.to_si();
    }
    ui.end_row();
    r
}

fn root_radius_row(ui: &mut Ui, r: &mut f64, u: &UnitSystem) {
    dim_row(ui, "Root radius r", r, u).on_hover_text(
        "Radius of the fillets between web and flanges (rolled sections; from the producer's table). \
         0 = plates only. The fillets are included in A, I, S, Z and J.",
    );
}

pub(super) fn shape_fields(ui: &mut Ui, shape: &mut SectionShape, u: &UnitSystem, naming: AxisNaming) {
    match shape {
        SectionShape::Rectangle { depth, width } => {
            dim_row(ui, "Depth h (along 2)", depth, u);
            dim_row(ui, "Width b (along 3)", width, u);
        }
        SectionShape::Circle { diameter } => {
            dim_row(ui, "Diameter", diameter, u);
        }
        SectionShape::Pipe { diameter, thickness } => {
            dim_row(ui, "Outside diameter", diameter, u);
            dim_row(ui, "Wall thickness", thickness, u);
        }
        SectionShape::Tube { depth, width, flange_thickness, web_thickness, corner_radius } => {
            dim_row(ui, "Depth h", depth, u);
            dim_row(ui, "Width b", width, u);
            dim_row(ui, "Flange thickness", flange_thickness, u);
            dim_row(ui, "Web thickness", web_thickness, u);
            dim_row(ui, "Corner radius (outer)", corner_radius, u).on_hover_text(
                "Outside corner radius; 0 = square corners. EN 10219 cold-formed: 2t (t ≤ 6 mm), 2.5t (≤ 10 mm), 3t; \
                 EN 10210 hot-finished about 1.5t; AISC HSS 2t. The inside radius is this less the wall thickness.",
            );
        }
        SectionShape::ISection { depth, flange_width, flange_thickness, web_thickness, root_radius }
        | SectionShape::Channel { depth, flange_width, flange_thickness, web_thickness, root_radius }
        | SectionShape::Tee { depth, flange_width, flange_thickness, web_thickness, root_radius } => {
            dim_row(ui, "Depth h", depth, u);
            dim_row(ui, "Flange width b", flange_width, u);
            dim_row(ui, "Flange thickness tf", flange_thickness, u);
            dim_row(ui, "Web thickness tw", web_thickness, u);
            root_radius_row(ui, root_radius, u);
        }
        SectionShape::DoubleChannel { depth, flange_width, flange_thickness, web_thickness, separation, root_radius } => {
            dim_row(ui, "Depth h", depth, u);
            dim_row(ui, "Flange width b (each)", flange_width, u);
            dim_row(ui, "Flange thickness tf", flange_thickness, u);
            dim_row(ui, "Web thickness tw", web_thickness, u);
            dim_row(ui, "Gap between webs", separation, u);
            root_radius_row(ui, root_radius, u);
        }
        SectionShape::AsymmetricI {
            depth,
            top_flange_width,
            top_flange_thickness,
            bottom_flange_width,
            bottom_flange_thickness,
            web_thickness,
        } => {
            dim_row(ui, "Depth h", depth, u);
            dim_row(ui, "Top flange width", top_flange_width, u);
            dim_row(ui, "Top flange thickness", top_flange_thickness, u);
            dim_row(ui, "Bottom flange width", bottom_flange_width, u);
            dim_row(ui, "Bottom flange thickness", bottom_flange_thickness, u);
            dim_row(ui, "Web thickness tw", web_thickness, u);
        }
        SectionShape::Angle { depth, width, flange_thickness, web_thickness, root_radius } => {
            dim_row(ui, "Vertical leg", depth, u);
            dim_row(ui, "Horizontal leg", width, u);
            dim_row(ui, "Horizontal leg thickness", flange_thickness, u);
            dim_row(ui, "Vertical leg thickness", web_thickness, u);
            root_radius_row(ui, root_radius, u);
        }
        SectionShape::DoubleAngle { depth, width, flange_thickness, web_thickness, separation, root_radius } => {
            dim_row(ui, "Back-to-back leg", depth, u);
            dim_row(ui, "Outstanding leg", width, u);
            dim_row(ui, "Outstanding leg thickness", flange_thickness, u);
            dim_row(ui, "Back-to-back leg thickness", web_thickness, u);
            dim_row(ui, "Separation", separation, u);
            root_radius_row(ui, root_radius, u);
        }
        // Edited in the Section Designer (the window shows its summary).
        SectionShape::Designed(_) => {}
        SectionShape::General(p) => {
            let n = |sap| naming.term(TermKind::Section, sap);
            widgets::quantity_row(ui, "Area", &mut p.area, Quantity::SectionArea, u);
            widgets::quantity_row(ui, &format!("Torsional constant {}", n("J")), &mut p.torsion, Quantity::Inertia, u);
            widgets::quantity_row(ui, &format!("{} (major)", n("I33")), &mut p.i33, Quantity::Inertia, u);
            widgets::quantity_row(ui, &format!("{} (minor)", n("I22")), &mut p.i22, Quantity::Inertia, u);
            widgets::quantity_row(ui, &format!("Shear area {}", n("As2")), &mut p.as2, Quantity::SectionArea, u);
            widgets::quantity_row(ui, &format!("Shear area {}", n("As3")), &mut p.as3, Quantity::SectionArea, u);
        }
    }
}

/// The property table in the project's naming (EN: Iy, Wel,y …; SAP:
/// I33, S33 …); the other convention's name is in the hover text.
fn properties_grid(ui: &mut Ui, p: &SectionProperties, mass_per_m: f64, u: &UnitSystem, naming: AxisNaming) {
    let pu = PropertyUnits::new(u);
    let gyration = |i: f64| if p.area > 0.0 { (i / p.area).sqrt() } else { 0.0 };
    let (minor, major) = (naming.member_axis(2), naming.member_axis(3));
    let rows: [(&str, String, String); 13] = [
        ("A", "area".into(), pu.show(p.area, 2)),
        ("m", "mass per length (A × density)".into(), pu.mass(mass_per_m)),
        ("As2", format!("shear area along {minor}"), pu.show(p.as2, 2)),
        ("As3", format!("shear area along {major}"), pu.show(p.as3, 2)),
        ("I33", "second moment of area, major axis".into(), pu.show(p.i33, 4)),
        ("I22", "second moment of area, minor axis".into(), pu.show(p.i22, 4)),
        ("S33", "elastic section modulus, major axis".into(), pu.show(p.s33, 3)),
        ("S22", "elastic section modulus, minor axis".into(), pu.show(p.s22, 3)),
        ("Z33", "plastic section modulus, major axis".into(), pu.show(p.z33, 3)),
        ("Z22", "plastic section modulus, minor axis".into(), pu.show(p.z22, 3)),
        ("r33", "radius of gyration, major axis".into(), pu.show(gyration(p.i33), 1)),
        ("r22", "radius of gyration, minor axis".into(), pu.show(gyration(p.i22), 1)),
        ("J", "St. Venant torsion constant".into(), pu.show(p.torsion, 4)),
    ];
    let other = if naming == AxisNaming::Sap { AxisNaming::Eurocode } else { AxisNaming::Sap };
    egui::Grid::new("sec_props").num_columns(4).striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
        for pair in rows.chunks(2) {
            for (sap, what, value) in pair {
                let (sym, alt) = (naming.term(TermKind::Section, sap), other.term(TermKind::Section, sap));
                let tip = if sym == alt { what.clone() } else { format!("{what} ({alt} in {})", if other == AxisNaming::Sap { "SAP2000" } else { "EN / RFEM" }) };
                ui.label(sym).on_hover_text(tip);
                ui.monospace(value);
            }
            ui.end_row();
        }
    });
}

/// "Used by 12 members · total length 48 m · total mass 1.82 t".
fn usage_text(usage: &SectionUsage, u: &UnitSystem) -> String {
    if usage.members == 0 {
        return "Not used by any member".into();
    }
    let us = PropertyUnits::new(u).us;
    let (len, unit) = if us { (usage.length / 0.3048, "ft") } else { (usage.length, "m") };
    let mass = if us {
        format!("{} lb", fmt_num(usage.mass / 0.453_592_37))
    } else if usage.mass >= 1000.0 {
        format!("{} t", fmt_num(usage.mass / 1000.0))
    } else {
        format!("{} kg", fmt_num(usage.mass))
    };
    format!(
        "Used by {} member{} · total length {} {unit} · total mass {mass}",
        usage.members,
        if usage.members == 1 { "" } else { "s" },
        fmt_num(len)
    )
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
            self.unsaved.clear();
        }
        let u = state.units();
        let mut open = true;
        let mut name_field: Option<egui::Response> = None;
        let mut footer = None;
        crate::util::dialog(ctx, "Frame sections").open(&mut open).default_size([1000.0, 620.0]).show(ctx, |ui| {
            let name = self.draft.as_ref().map(|d| d.name.clone()).unwrap_or_default();
            match self.unsaved.prompt(ui, &name) {
                Some((widgets::Answer::Apply, target)) => {
                    if self.apply(state) {
                        self.perform(target, state);
                    }
                }
                Some((widgets::Answer::Discard, target)) => self.perform(target, state),
                _ => {}
            }
            let naming = crate::terms::naming(&state.model);
            widgets::window_body(ui, |ui| {
                ui.horizontal_top(|ui| {
                    self.list_and_buttons(ui, state);
                    ui.separator();
                    let Some(d) = &mut self.draft else {
                        ui.label("Select a section.");
                        return;
                    };
                    let mut valid = Ok(());
                    ui.vertical(|ui| {
                        ui.set_width(330.0);
                        egui::Grid::new("sec_edit").num_columns(2).show(ui, |ui| {
                            let label = ui.label("Name");
                            let r = ui
                                .add(
                                    egui::TextEdit::singleline(&mut d.name)
                                        .hint_text("e.g. IPE 240, W18X50, RHS 200x100x8")
                                        .desired_width(190.0),
                                )
                                .labelled_by(label.id)
                                .on_hover_text("Type a section name: matching sections of your tables, or a shape built from the name (RHS 200x100x8, Rect 300x600), are listed");
                            if r.changed() {
                                self.typeahead.refresh(&d.name, self.library.loaded(), dim_unit(&u));
                            }
                            name_field = Some(r);
                            ui.end_row();
                            ui.label("Material");
                            let mut mat = Some(d.material);
                            widgets::pick(ui, "sec_mat", &mut mat, &state.model.materials);
                            if let Some(m) = mat {
                                d.material = m;
                            }
                            ui.end_row();
                            ui.label("Along the member").on_hover_text(
                                "Uniform: the same shape all along. Tapered (non-prismatic): the shape below at joint i, then segments \
                                 to other shapes (haunches, tapered columns)",
                            );
                            let tapered = d.taper.is_some();
                            egui::ComboBox::from_id_salt("sec_along").selected_text(if tapered { "Tapered" } else { "Uniform" }).show_ui(ui, |ui| {
                                if ui.selectable_label(!tapered, "Uniform").clicked() && tapered {
                                    d.taper = None;
                                }
                                if ui.selectable_label(tapered, "Tapered").clicked() && !tapered {
                                    d.taper = Some(Taper::linear(super::taper_editor::with_depth(&d.shape, 0.5)));
                                }
                            });
                            ui.end_row();
                            if let SectionShape::Designed(ds) = &d.shape {
                                ui.label("Shape");
                                ui.label(format!(
                                    "Section Designer: {} part{}, {} bar{}",
                                    ds.parts.len(),
                                    if ds.parts.len() == 1 { "" } else { "s" },
                                    ds.rebars.len(),
                                    if ds.rebars.len() == 1 { "" } else { "s" }
                                ));
                                ui.end_row();
                                ui.label("");
                                if ui.button("Edit in Section Designer…").clicked() {
                                    self.open_designer = Some(self.selected);
                                }
                                ui.end_row();
                                return;
                            }
                            ui.label(if d.taper.is_some() { "Start shape (joint i)" } else { "Shape" });
                            let current = d.shape.kind_label();
                            egui::ComboBox::from_id_salt("sec_shape").selected_text(current).show_ui(ui, |ui| {
                                for k in SHAPE_KINDS {
                                    if ui.selectable_label(current == k, k).clicked() && current != k {
                                        d.shape = default_shape(k);
                                    }
                                }
                            });
                            ui.end_row();
                            shape_fields(ui, &mut d.shape, &u, naming);
                        });
                        ui.weak(format!("Dimensions in {}.", dim_unit(&u).label()));
                        if let Some(taper) = &mut d.taper {
                            let others: Vec<(String, SectionShape)> = state
                                .model
                                .sections
                                .iter()
                                .filter(|(id, _)| Some(*id) != self.selected)
                                .map(|(_, s)| (s.name.clone(), s.shape.clone()))
                                .collect();
                            ui.separator();
                            ui.label(RichText::new("Segments along the member").strong());
                            egui::ScrollArea::vertical().id_salt("taper_segments").max_height(300.0).show(ui, |ui| {
                                super::taper_editor::taper_fields(ui, &d.shape, taper, &others, &u, naming);
                            });
                        }
                        egui::CollapsingHeader::new("Property modifiers").show(ui, |ui| {
                            egui::Grid::new("mods").num_columns(2).show(ui, |ui| {
                                let m = &mut d.modifiers;
                                let n = |sap| naming.term(TermKind::Section, sap);
                                for (label, v) in [
                                    ("Area".to_string(), &mut m.area),
                                    (format!("Shear area {}", n("As2")), &mut m.as2),
                                    (format!("Shear area {}", n("As3")), &mut m.as3),
                                    ("Torsion".to_string(), &mut m.torsion),
                                    (n("I22").to_string(), &mut m.i22),
                                    (n("I33").to_string(), &mut m.i33),
                                    ("Mass".to_string(), &mut m.mass),
                                    ("Weight".to_string(), &mut m.weight),
                                ] {
                                    ui.label(label);
                                    ui.add(egui::DragValue::new(v).range(0.0..=100.0).speed(0.01));
                                    ui.end_row();
                                }
                            });
                        });
                        // Errors and "not applied" are shown in the footer.
                        valid = d.validate();
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        let density = state.model.materials.get(d.material).map_or(0.0, |m| m.unit_mass);
                        if d.taper.is_some() && valid.is_ok() {
                            Self::tapered_preview(&mut self.taper_view, self.selected, ui, d, density, state, &u);
                        } else {
                            section_drawing::section_drawing(ui, &d.shape, egui::vec2(400.0, 300.0), &u, true);
                        }
                        if valid.is_ok() && d.taper.is_none() {
                            let p = d.properties();
                            ui.add_space(4.0);
                            ui.label(RichText::new("Section properties").strong());
                            properties_grid(ui, &p, p.area * density, &u, naming);
                        }
                        if let Some(id) = self.selected {
                            ui.add_space(4.0);
                            ui.label(usage_text(&state.model.section_usage(id), &u)).on_hover_text(
                                "Frames assigned this section (as applied, not the draft); mass = A × density × length",
                            );
                        }
                    });
                });
            });
            let error = self.draft.as_ref().and_then(|d| d.validate().err());
            footer = widgets::edit_footer(ui, self.dirty(state), error.as_deref());
        });
        if let Some(r) = name_field {
            self.typeahead_list(ctx, &r, state, &u);
        }
        match footer {
            Some(widgets::Footer::Ok) => {
                if self.apply(state) {
                    self.perform(widgets::Pending::Close, state);
                }
            }
            Some(widgets::Footer::Apply) => {
                self.apply(state);
            }
            Some(widgets::Footer::Cancel) => self.perform(widgets::Pending::Close, state),
            None if !open => self.request(widgets::Pending::Close, state),
            None => {}
        }
        self.show_import(ctx, state);
    }

    /// The working copy differs from the section in the model.
    fn dirty(&self, state: &State) -> bool {
        match (self.selected.and_then(|id| state.model.sections.get(id)), &self.draft) {
            (Some(s), Some(d)) => s != d,
            _ => false,
        }
    }

    /// Switches to `target` now, or asks first when there are unapplied edits.
    pub(crate) fn request(&mut self, target: widgets::Pending<SectionId>, state: &State) {
        if let Some(t) = self.unsaved.request(target, self.dirty(state)) {
            self.perform(t, state);
        }
    }

    fn perform(&mut self, target: widgets::Pending<SectionId>, state: &State) {
        self.unsaved.clear();
        self.typeahead.open = false;
        match target {
            widgets::Pending::Select(id) => {
                self.selected = id;
                self.draft = id.and_then(|id| state.model.sections.get(id)).cloned();
            }
            widgets::Pending::Close => {
                self.open = false;
                // Reopening shows the model's values.
                self.draft = self.selected.and_then(|id| state.model.sections.get(id)).cloned();
            }
        }
    }

    /// Applies the working copy (one undo step); false when it cannot be.
    fn apply(&mut self, state: &mut State) -> bool {
        let (Some(id), Some(d)) = (self.selected, &self.draft) else { return true };
        if let Err(e) = d.validate() {
            state.status = e;
            return false;
        }
        let sec = d.clone();
        if state.model.sections.find(&sec.name).is_some_and(|o| o != id) {
            state.status = format!("A section named '{}' already exists", sec.name);
            return false;
        }
        if state.model.sections.get(id) != Some(&sec) {
            state.edit("Edited section", |m| m.sections[id] = sec);
        }
        true
    }

    /// Right side for a tapered section: elevation of the depth along a
    /// preview member, a station slider, and the shape and properties there.
    #[allow(clippy::too_many_arguments)]
    fn tapered_preview(
        tv: &mut super::taper_editor::TaperView,
        selected: Option<SectionId>,
        ui: &mut Ui,
        d: &FrameSection,
        density: f64,
        state: &State,
        u: &UnitSystem,
    ) {
        // The preview member: the first frame using the section (its clear length), or 10 m.
        let used = selected.and_then(|id| {
            state.model.frames.iter().find(|(_, f)| f.section == id).map(|(fid, f)| {
                (state.model.frame_length(fid) - f.offsets.i.max(0.0) - f.offsets.j.max(0.0)).max(0.0)
            })
        });
        let mut length = tv.length.or(used).unwrap_or(10.0);
        let Some(layout) = d.layout(length) else { return };
        let x = tv.station.clamp(0.0, 1.0) * length;
        let shape = layout.shape_at(x).unwrap_or_else(|| d.shape.clone());
        section_drawing::section_drawing(ui, &shape, egui::vec2(400.0, 200.0), u, true);
        super::taper_editor::elevation(ui, &layout, tv.station, egui::vec2(400.0, 90.0), u);
        egui::Grid::new("taper_station").num_columns(2).show(ui, |ui| {
            ui.label("Station x/L");
            ui.add(egui::Slider::new(&mut tv.station, 0.0..=1.0).fixed_decimals(3))
                .on_hover_text("Where along the member the shape and properties are shown");
            ui.end_row();
            ui.label("Preview member length");
            ui.horizontal(|ui| {
                if widgets::formula_value(ui, &mut length, "m", 0.1).changed() && length > 0.0 {
                    tv.length = Some(length);
                }
                if used.is_some() {
                    ui.weak("(first member using it, clear length)");
                }
            });
            ui.end_row();
        });
        if layout.squeezed {
            ui.colored_label(ui.visuals().warn_fg_color, "The absolute segment lengths exceed this member: they are scaled to fit");
        }
        let p = layout.properties_at(x);
        ui.add_space(4.0);
        ui.label(RichText::new(format!("Section properties at x = {} m", fmt_num(x))).strong());
        properties_grid(ui, &p, p.area * density, u, crate::terms::naming(&state.model));
        let mean = layout.area_integral() / length.max(1e-12);
        ui.weak(format!("Mean area along the member {} (mass and weight)", PropertyUnits::new(u).show(mean, 2)));
        ui.weak("Design checks do not support tapered members yet; the analysis integrates the varying section exactly.");
    }

    fn list_and_buttons(&mut self, ui: &mut Ui, state: &mut State) {
        ui.vertical(|ui| {
            ui.set_width(160.0);
            let mut select = None;
            egui::ScrollArea::vertical().id_salt("sec_list").max_height(360.0).show(ui, |ui| {
                for (id, s) in state.model.sections.iter() {
                    if ui.selectable_label(self.selected == Some(id), &s.name).clicked() && self.selected != Some(id) {
                        select = Some(id);
                    }
                }
            });
            if let Some(id) = select {
                self.request(widgets::Pending::Select(Some(id)), state);
            }
            ui.separator();
            if ui
                .add(crate::widgets::ListButton("Add section"))
                .on_hover_text("A new section; type its name (IPE 240, W18X50, RHS 200x100x8…) to fill the shape")
                .clicked()
            {
                if let Some(mat) = state.model.materials.first_id() {
                    let s = FrameSection::new(state.model.sections.unique_name("FSEC"), mat, default_shape("I / Wide Flange"));
                    let mut new_id = None;
                    state.edit("Added section", |m| new_id = Some(m.sections.insert(s)));
                    self.request(widgets::Pending::Select(new_id), state);
                } else {
                    state.status = "Define a material first".into();
                }
            }
            if ui
                .add(crate::widgets::ListButton("Section Designer…"))
                .on_hover_text("A new section drawn from polygons and standard shapes (built-up, composite, odd shapes)")
                .clicked()
            {
                self.open_designer = Some(None);
            }
            if crate::widgets::list_button(ui, "Add from library…").clicked() {
                self.library.open(state);
            }
            if crate::widgets::list_button(ui, "Import from CSV…").clicked() {
                self.start_import(state);
            }
            if let Some(id) = self.selected {
                if crate::widgets::list_button(ui, "Copy").clicked() {
                    let mut s = state.model.sections[id].clone();
                    s.name = state.model.sections.unique_name(&s.name);
                    let mut new_id = None;
                    state.edit("Copied section", |m| new_id = Some(m.sections.insert(s)));
                    self.request(widgets::Pending::Select(new_id), state);
                }
                if crate::widgets::list_button(ui, "Delete").clicked() {
                    if state.model.section_in_use(id) {
                        state.status = "Section is assigned to frames and cannot be deleted".into();
                    } else {
                        state.edit("Deleted section", |m| m.delete_section(id));
                        self.selected = None;
                        self.draft = None;
                        self.unsaved.clear();
                    }
                }
            }
        });
    }

    /// The type-ahead list below the Name field (`name`): click a line, or
    /// press Enter for the first one; Escape or leaving the field closes it.
    fn typeahead_list(&mut self, ctx: &Context, name: &egui::Response, state: &mut State, u: &UnitSystem) {
        if !self.typeahead.open || self.draft.is_none() {
            return;
        }
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let enter = name.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter));
        let over_list = self.typeahead.rect.is_some_and(|lr| ctx.pointer_hover_pos().is_some_and(|p| lr.contains(p)));
        if escape || (name.lost_focus() && !over_list && !enter) {
            self.typeahead.open = false;
            return;
        }
        if enter {
            match self.typeahead.suggestions.first().cloned() {
                Some(s) => self.apply_suggestion(&s, state),
                None => self.typeahead.open = false,
            }
            return;
        }
        let mut chosen = None;
        let mut get_tables = false;
        let lib = self.library.loaded();
        let ta = &self.typeahead;
        let area = egui::Area::new(egui::Id::unique("sec_name_typeahead"))
            .order(egui::Order::Foreground)
            .fixed_pos(name.rect.left_bottom() + egui::vec2(0.0, 2.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(560.0);
                    for s in &ta.suggestions {
                        let (label, detail) = suggestion_label(s, lib, u);
                        ui.horizontal(|ui| {
                            if ui.selectable_label(false, RichText::new(label).strong()).clicked() {
                                chosen = Some(s.clone());
                            }
                            ui.weak(detail);
                        });
                    }
                    match &ta.hint {
                        Some(Hint::NoTable { series, what, any_tables }) => {
                            ui.label(format!(
                                "{series}: {what}. Its dimensions come from a producer's table, which Keystone does not include."
                            ));
                            ui.label(if *any_tables {
                                "None of your installed tables has this name."
                            } else {
                                "No producer table is installed yet."
                            });
                            if ui.button("Get section tables…").clicked() {
                                get_tables = true;
                            }
                        }
                        Some(Hint::Nothing) => {
                            ui.weak("No section in your tables has this name, and Keystone cannot build a shape from it.");
                        }
                        None => {}
                    }
                    ui.weak(format!("Shapes built from the name alone: {PARAMETRIC_EXAMPLES}"));
                });
            });
        self.typeahead.rect = Some(area.response.rect);
        if let Some(s) = chosen {
            self.apply_suggestion(&s, state);
        }
        if get_tables {
            self.typeahead.open = false;
            self.library.open_get_tables(state);
        }
    }

    /// Fills the draft from a type-ahead suggestion (name and shape; the
    /// material and modifiers stay). Apply commits it.
    fn apply_suggestion(&mut self, s: &Suggestion, state: &mut State) {
        let lib = self.library.loaded();
        let Some(d) = &mut self.draft else { return };
        match s {
            Suggestion::Entry(r) => {
                let e = lib.entry(*r);
                d.name = e.name.clone();
                d.shape = e.shape.clone();
                state.status = format!("{} from {}: press Apply to keep it", e.name, lib.tables[r.table].meta.display_name());
            }
            Suggestion::Parametric(p) => {
                d.name = p.name.clone();
                d.shape = p.shape.clone();
                state.status = format!("{}: {}. Press Apply to keep it", p.name, p.note);
            }
        }
        self.typeahead.open = false;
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
