//! Define › Frame sections › Add from library…: search the built-in and user
//! section tables, preview dimensions and properties, add several sections in
//! one undoable step; Import table… converts a table the user is licensed to
//! use into their section library folder.

use super::*;
use egui_extras::{Column, TableBuilder};
use keystone_core::units::LengthUnit;
use keystone_library::sections::compare::{self, SIGNIFICANT};
use keystone_library::sections::{aisc, format, library};
use keystone_library::{EntryRef, Library, MassUnit, PropertySource, Query, SectionEntry, ShapeKind, TableMeta};
use std::collections::BTreeSet;
use std::path::PathBuf;

/// Unit for section dimensions in lists: mm with SI model units, in otherwise.
fn dim_unit(u: &UnitSystem) -> LengthUnit {
    match u.length {
        LengthUnit::In | LengthUnit::Ft => LengthUnit::In,
        _ => LengthUnit::Mm,
    }
}

fn mass_unit(u: &UnitSystem) -> MassUnit {
    if dim_unit(u) == LengthUnit::In { MassUnit::LbPerFt } else { MassUnit::KgPerM }
}

fn dim(v: f64, u: &UnitSystem) -> String {
    fmt_num(v / dim_unit(u).to_si())
}

/// What a file chosen with "Import table…" turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImportKind {
    /// Already in the Keystone format (header block included).
    Keystone,
    /// An AISC Shapes Database export.
    Aisc,
    /// A CSV with Keystone columns and no header block.
    Plain,
}

struct TableImport {
    file_name: String,
    text: String,
    kind: ImportKind,
    meta: TableMeta,
    /// Converted table and skipped rows, or why it failed.
    result: Result<(keystone_library::SectionTable, Vec<(usize, String)>), String>,
}

impl TableImport {
    fn new(file_name: String, text: String) -> Self {
        let stem = file_name.rsplit_once('.').map_or(file_name.as_str(), |(s, _)| s).to_string();
        let (kind, meta) = if aisc::looks_like_aisc(&text) {
            let mut m = TableMeta::new(&library::file_stem_for(&stem), "AISC Shapes Database");
            m.source = "AISC Shapes Database, American Institute of Steel Construction (user's own copy)".into();
            m.edition = "v16.0".into();
            m.licence = "Downloaded by the user from aisc.org for their own use; not redistributed".into();
            m.url = "https://www.aisc.org/publications/steel-construction-manual-resources/".into();
            (ImportKind::Aisc, m)
        } else if text.trim_start_matches('\u{feff}').trim_start().starts_with('#') {
            (ImportKind::Keystone, TableMeta::new(&library::file_stem_for(&stem), &stem))
        } else {
            (ImportKind::Plain, TableMeta::new(&library::file_stem_for(&stem), &stem))
        };
        let mut imp = Self { file_name, text, kind, meta, result: Err(String::new()) };
        imp.refresh();
        imp
    }

    fn refresh(&mut self) {
        self.result = match self.kind {
            ImportKind::Aisc => aisc::convert(&self.text, self.meta.clone()),
            ImportKind::Keystone => format::parse(&self.text, &self.meta.id, None).map(|p| {
                self.meta = p.table.meta.clone();
                (p.table, p.skipped)
            }),
            ImportKind::Plain => format::parse(&self.text, &self.meta.id, Some(&self.meta)).map(|p| (p.table, p.skipped)),
        };
    }
}

/// The "Add sections from library" window.
pub struct SectionLibraryWindow {
    pub open: bool,
    library: Option<Library>,
    dir: Option<PathBuf>,
    query: Query,
    /// Depth and mass limits in display units (0 = no limit).
    depth_limits: [f64; 2],
    mass_limits: [f64; 2],
    results: Vec<EntryRef>,
    stale: bool,
    checked: BTreeSet<EntryRef>,
    focus: Option<EntryRef>,
    material: Option<MaterialId>,
    source: PropertySource,
    import: Option<TableImport>,
}

impl Default for SectionLibraryWindow {
    fn default() -> Self {
        Self {
            open: false,
            library: None,
            dir: None,
            query: Query::default(),
            depth_limits: [0.0; 2],
            mass_limits: [0.0; 2],
            results: Vec::new(),
            stale: true,
            checked: BTreeSet::new(),
            focus: None,
            material: None,
            source: PropertySource::Dimensions,
            import: None,
        }
    }
}

impl SectionLibraryWindow {
    /// Opens the window, (re)loading the built-in tables and the user's folder.
    pub fn open(&mut self, state: &State) {
        self.open = true;
        self.reload();
        let m = &state.model.materials;
        if self.material.is_none_or(|id| !m.contains(id)) {
            self.material = m.iter().find(|(_, x)| x.kind == MaterialKind::Steel).map(|(id, _)| id).or(m.first_id());
        }
    }

    fn reload(&mut self) {
        self.dir = keystone_library::user_library_dir();
        self.library = Some(Library::with_dir(self.dir.as_deref()));
        self.checked.clear();
        self.focus = None;
        self.query.table = None;
        self.query.series = None;
        self.stale = true;
    }

    fn refresh(&mut self, u: &UnitSystem) {
        let Some(lib) = &self.library else { return };
        let l = dim_unit(u).to_si();
        let mu = mass_unit(u).to_si();
        let lim = |v: f64, s: f64| (v > 0.0).then_some(v * s);
        self.query.depth = (lim(self.depth_limits[0], l), lim(self.depth_limits[1], l));
        self.query.mass = (lim(self.mass_limits[0], mu), lim(self.mass_limits[1], mu));
        self.results = lib.search(&self.query);
        if self.focus.is_none_or(|f| !self.results.contains(&f)) {
            self.focus = self.results.first().copied();
        }
        self.stale = false;
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.library.is_none() {
            self.reload();
        }
        let u = state.units();
        if self.stale {
            self.refresh(&u);
        }
        let mut open = true;
        let mut add = false;
        let mut start_import = false;
        crate::util::dialog(ctx, "Add sections from library").open(&mut open).default_width(900.0).show(ctx, |ui| {
            self.filters(ui, &u);
            ui.separator();
            let lib = self.library.as_ref().expect("loaded");
            if lib.is_empty() {
                ui.label("No section tables are installed.");
            }
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(500.0);
                    self.list(ui, &u);
                });
                // (A vertical separator would grow to the window's full available height.)
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.set_min_width(330.0);
                    match self.focus {
                        Some(r) => preview(ui, self.library.as_ref().expect("loaded"), r, &u),
                        None => {
                            ui.label("No section matches the search.");
                        }
                    }
                });
            });
            ui.separator();
            egui::Grid::new("lib_add_opts").num_columns(2).show(ui, |ui| {
                ui.label("Material");
                widgets::pick(ui, "lib_mat", &mut self.material, &state.model.materials);
                ui.end_row();
                ui.label("Properties");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.source, PropertySource::Dimensions, "From dimensions (Keystone computes)")
                        .on_hover_text("The shape with its nominal dimensions; fillets are not modelled. Steel design needs this.");
                    ui.radio_value(&mut self.source, PropertySource::Tabulated, "Tabulated (General section)").on_hover_text(
                        "The table's A, I, J, S and Z (computed values where the table lists none). Design checks that need plate dimensions cannot run on it.",
                    );
                });
                ui.end_row();
            });
            ui.horizontal(|ui| {
                let n = self.checked.len();
                let label = if n == 1 { "Add 1 section".to_string() } else { format!("Add {n} sections") };
                if ui.add_enabled(n > 0 && self.material.is_some(), egui::Button::new(label)).clicked() {
                    add = true;
                }
                if ui.button("Import table…").on_hover_text("Add a section table you are licensed to use to your library folder").clicked() {
                    start_import = true;
                }
                if let Some(d) = &self.dir {
                    ui.weak(format!("Library folder: {}", d.display()));
                }
            });
            let lib = self.library.as_ref().expect("loaded");
            ui.weak(
                "Producer tables (AISC, European, regional) are not built in: import a copy you are licensed to use. \
                 Keystone's built-in table is its own solid bars.",
            );
            if !lib.warnings.is_empty() {
                egui::CollapsingHeader::new(format!("Problems reading tables ({})", lib.warnings.len())).show(ui, |ui| {
                    for w in &lib.warnings {
                        ui.label(w);
                    }
                });
            }
        });
        if add {
            self.add_checked(state);
        }
        if start_import {
            self.start_import(state);
        }
        self.open = open;
        self.show_import(ctx, state);
    }

    fn filters(&mut self, ui: &mut Ui, u: &UnitSystem) {
        let Some(lib) = &self.library else { return };
        let mut changed = false;
        ui.horizontal(|ui| {
            let label = ui.label("Search");
            changed |= ui
                .add(egui::TextEdit::singleline(&mut self.query.text).hint_text("name, e.g. RD 20").desired_width(150.0))
                .labelled_by(label.id)
                .changed();
            ui.label("Table");
            let cur = self.query.table.map_or("All tables".to_string(), |t| lib.tables[t].meta.display_name());
            egui::ComboBox::from_id_salt("lib_table").selected_text(cur).width(190.0).show_ui(ui, |ui| {
                changed |= ui.selectable_value(&mut self.query.table, None, "All tables").changed();
                for (i, t) in lib.tables.iter().enumerate() {
                    changed |= ui.selectable_value(&mut self.query.table, Some(i), t.meta.display_name()).changed();
                }
            });
            ui.label("Series");
            let cur = self.query.series.clone().unwrap_or_else(|| "All".into());
            egui::ComboBox::from_id_salt("lib_series").selected_text(cur).width(90.0).show_ui(ui, |ui| {
                changed |= ui.selectable_value(&mut self.query.series, None, "All").changed();
                for s in lib.series(self.query.table) {
                    changed |= ui.selectable_value(&mut self.query.series, Some(s.clone()), s).changed();
                }
            });
            ui.label("Shape");
            let cur = self.query.kind.map_or("All", ShapeKind::label);
            egui::ComboBox::from_id_salt("lib_kind").selected_text(cur).width(150.0).show_ui(ui, |ui| {
                changed |= ui.selectable_value(&mut self.query.kind, None, "All").changed();
                for k in lib.kinds(self.query.table) {
                    changed |= ui.selectable_value(&mut self.query.kind, Some(k), k.label()).changed();
                }
            });
        });
        ui.horizontal(|ui| {
            let du = dim_unit(u).label();
            let mu = mass_unit(u).label();
            let limit = |ui: &mut Ui, v: &mut f64| ui.add(egui::DragValue::new(v).range(0.0..=f64::MAX).speed(1.0)).changed();
            ui.label(format!("Depth ({du}) from"));
            changed |= limit(ui, &mut self.depth_limits[0]);
            ui.label("to");
            changed |= limit(ui, &mut self.depth_limits[1]);
            ui.label(format!("   Mass ({mu}) from"));
            changed |= limit(ui, &mut self.mass_limits[0]);
            ui.label("to");
            changed |= limit(ui, &mut self.mass_limits[1]);
            ui.weak("(0 = no limit)");
        });
        if changed {
            self.stale = true;
        }
    }

    fn list(&mut self, ui: &mut Ui, u: &UnitSystem) {
        let Some(lib) = &self.library else { return };
        ui.horizontal(|ui| {
            let n = self.results.len();
            ui.label(format!("{n} section{} shown, {} selected", if n == 1 { "" } else { "s" }, self.checked.len()));
            if ui.small_button("Select shown").clicked() {
                self.checked.extend(self.results.iter().copied());
            }
            if ui.small_button("Clear").clicked() {
                self.checked.clear();
            }
        });
        let (du, mu) = (dim_unit(u).label(), mass_unit(u));
        let mut clicked = None;
        let mut toggled = None;
        TableBuilder::new(ui)
            .id_salt("lib_list")
            .striped(true)
            .auto_shrink(false)
            .max_scroll_height(320.0)
            .sense(egui::Sense::click())
            .column(Column::exact(22.0))
            .column(Column::initial(150.0).at_least(80.0).clip(true))
            .column(Column::initial(60.0).clip(true))
            .column(Column::initial(70.0))
            .column(Column::initial(80.0))
            .column(Column::remainder().clip(true))
            .header(20.0, |mut h| {
                for t in ["", "Name", "Series", &format!("Depth {du}"), &format!("Mass {}", mu.label()), "Table"] {
                    h.col(|ui| {
                        ui.add(egui::Label::new(RichText::new(t).strong()).truncate().selectable(false));
                    });
                }
            })
            .body(|body| {
                body.rows(18.0, self.results.len(), |mut row| {
                    let r = self.results[row.index()];
                    let e = lib.entry(r);
                    row.set_selected(self.focus == Some(r));
                    row.col(|ui| {
                        let mut on = self.checked.contains(&r);
                        if ui.checkbox(&mut on, "").changed() {
                            toggled = Some((r, on));
                        }
                    });
                    row.col(|ui| {
                        ui.add(egui::Label::new(&e.name).truncate().selectable(false));
                    });
                    row.col(|ui| {
                        ui.add(egui::Label::new(&e.series).truncate().selectable(false));
                    });
                    row.col(|ui| {
                        ui.monospace(dim(e.depth(), u));
                    });
                    row.col(|ui| {
                        let m = e.mass_per_length() / mu.to_si();
                        let text = if e.mass.is_some() { format!("{m:.2}") } else { format!("≈{m:.2}") };
                        ui.monospace(text);
                    });
                    row.col(|ui| {
                        ui.add(egui::Label::new(&lib.tables[r.table].meta.title).truncate().selectable(false));
                    });
                    if row.response().clicked() {
                        clicked = Some(r);
                    }
                    if row.response().double_clicked() {
                        toggled = Some((r, !self.checked.contains(&r)));
                    }
                });
            });
        if let Some(r) = clicked {
            self.focus = Some(r);
        }
        if let Some((r, on)) = toggled {
            self.focus = Some(r);
            if on {
                self.checked.insert(r);
            } else {
                self.checked.remove(&r);
            }
        }
    }

    /// Adds the checked entries in one undoable step; names already in the
    /// model are skipped.
    fn add_checked(&mut self, state: &mut State) {
        let (Some(lib), Some(material)) = (&self.library, self.material) else { return };
        let sections: Vec<FrameSection> =
            self.checked.iter().map(|&r| lib.entry(r).to_frame_section(material, self.source)).collect();
        let (new, existing): (Vec<_>, Vec<_>) =
            sections.into_iter().partition(|s| state.model.sections.find(&s.name).is_none());
        let n = new.len();
        if n > 0 {
            let what = if n == 1 { format!("Added section {} from library", new[0].name) } else { format!("Added {n} sections from library") };
            state.edit(&what, |m| {
                for s in new {
                    m.sections.insert(s);
                }
            });
        }
        state.status = match (n, existing.len()) {
            (_, 0) => format!("Added {n} section{} from the library", if n == 1 { "" } else { "s" }),
            (0, k) => format!("Nothing added: {k} section{} already in the model", if k == 1 { " is" } else { "s are" }),
            (_, k) => format!("Added {n} sections; {k} already in the model were skipped"),
        };
        self.checked.clear();
    }

    fn start_import(&mut self, state: &mut State) {
        let Some(path) = rfd::FileDialog::new().add_filter("CSV table", &["csv"]).pick_file() else {
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => {
                let text = String::from_utf8(bytes.clone()).unwrap_or_else(|_| bytes.iter().map(|&b| b as char).collect());
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.import = Some(TableImport::new(name, text));
            }
            Err(e) => state.status = format!("Could not read {}: {e}", path.display()),
        }
    }

    /// Opens the import window on a table text (the file dialog's result, or a test's).
    pub fn import_text(&mut self, file_name: &str, text: &str) {
        self.import = Some(TableImport::new(file_name.to_string(), text.to_string()));
    }

    fn show_import(&mut self, ctx: &Context, state: &mut State) {
        let Some(imp) = &mut self.import else { return };
        let mut open = true;
        let mut save = false;
        let mut changed = false;
        crate::util::dialog(ctx, "Import section table").open(&mut open).default_width(480.0).show(ctx, |ui| {
            ui.label(format!("File: {}", imp.file_name));
            ui.label(match imp.kind {
                ImportKind::Aisc => "Recognised as an AISC Shapes Database export (U.S. customary columns are read).",
                ImportKind::Keystone => "A Keystone section table: its header states the source and licence.",
                ImportKind::Plain => "A plain CSV with Keystone columns: state where it comes from and its units.",
            });
            if imp.kind != ImportKind::Keystone {
                egui::Grid::new("lib_imp_meta").num_columns(2).show(ui, |ui| {
                    for (label, v) in [
                        ("Title", &mut imp.meta.title),
                        ("Source", &mut imp.meta.source),
                        ("Edition", &mut imp.meta.edition),
                        ("Licence / permission", &mut imp.meta.licence),
                        ("URL", &mut imp.meta.url),
                    ] {
                        ui.label(label);
                        changed |= ui.add(egui::TextEdit::singleline(v).desired_width(300.0)).changed();
                        ui.end_row();
                    }
                    if imp.kind == ImportKind::Plain {
                        ui.label("Length unit");
                        let cur = imp.meta.length_unit;
                        egui::ComboBox::from_id_salt("lib_imp_unit").selected_text(cur.label()).show_ui(ui, |ui| {
                            for lu in LengthUnit::ALL {
                                changed |= ui.selectable_value(&mut imp.meta.length_unit, lu, lu.label()).changed();
                            }
                        });
                        ui.end_row();
                        ui.label("Mass unit");
                        egui::ComboBox::from_id_salt("lib_imp_mass").selected_text(imp.meta.mass_unit.label()).show_ui(ui, |ui| {
                            for mu in [MassUnit::KgPerM, MassUnit::LbPerFt] {
                                changed |= ui.selectable_value(&mut imp.meta.mass_unit, mu, mu.label()).changed();
                            }
                        });
                        ui.end_row();
                    }
                });
            }
            ui.separator();
            match &imp.result {
                Err(e) => {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
                Ok((table, skipped)) => {
                    let m = &table.meta;
                    ui.label(format!("{}: {} sections, {} rows skipped", m.display_name(), table.entries.len(), skipped.len()));
                    ui.weak(format!("Source: {}  ·  Licence: {}", m.source, m.licence));
                    if !skipped.is_empty() {
                        egui::CollapsingHeader::new(format!("Skipped rows ({})", skipped.len())).show(ui, |ui| {
                            egui::ScrollArea::vertical().id_salt("lib_imp_skipped").max_height(140.0).show(ui, |ui| {
                                for (line, why) in skipped {
                                    ui.label(format!("line {line}: {why}"));
                                }
                            });
                        });
                    }
                    ui.label("Only import tables you are licensed to use. The table is saved in your library folder and is not shared.");
                    if ui.add_enabled(!table.entries.is_empty(), egui::Button::new("Save to library")).clicked() {
                        save = true;
                    }
                }
            }
        });
        if changed {
            imp.refresh();
        }
        if save {
            if let (Ok((table, _)), Some(dir)) = (&imp.result, &self.dir) {
                match library::save_table(dir, table) {
                    Ok(path) => {
                        state.status = format!("Saved {} sections to {}", table.entries.len(), path.display());
                        open = false;
                        self.import = None;
                        self.reload();
                    }
                    Err(e) => state.status = format!("Could not save the table: {e}"),
                }
            } else if self.dir.is_none() {
                state.status = "No section library folder (set KEYSTONE_SECTION_LIBRARY)".into();
            }
        }
        if !open {
            self.import = None;
        }
    }
}

/// Dimensions, outline and computed against tabulated properties of one entry.
fn preview(ui: &mut Ui, lib: &Library, r: EntryRef, u: &UnitSystem) {
    let e = lib.entry(r);
    let meta = &lib.tables[r.table].meta;
    ui.label(RichText::new(&e.name).strong().size(15.0));
    ui.weak(format!("{} · {}", meta.display_name(), e.kind().label()));
    ui.horizontal_top(|ui| {
        egui::Grid::new("lib_dims").num_columns(2).show(ui, |ui| {
            for (label, v) in dimensions(e) {
                ui.label(label);
                ui.monospace(format!("{} {}", dim(v, u), dim_unit(u).label()));
                ui.end_row();
            }
            if let Some(r) = e.root_radius {
                ui.label("Root radius r");
                ui.monospace(format!("{} {}", dim(r, u), dim_unit(u).label()));
                ui.end_row();
            }
            ui.label("Mass");
            let mu = mass_unit(u);
            let m = fmt_num(e.mass_per_length() / mu.to_si());
            ui.monospace(if e.mass.is_some() { format!("{m} {}", mu.label()) } else { format!("≈{m} {} (A × 7850)", mu.label()) });
            ui.end_row();
        });
        outline(ui, &e.shape);
    });
    if e.sloped_flanges {
        ui.weak("Sloped flanges: tf is the mean thickness; minor-axis properties computed with it are high.");
    }
    let p = e.properties();
    let checks = compare::compare(e);
    egui::Grid::new("lib_props").num_columns(4).striped(true).show(ui, |ui| {
        ui.strong("");
        ui.strong("Computed");
        ui.strong("Tabulated");
        ui.strong("Diff.");
        ui.end_row();
        for (prop, label, v, q) in [
            (compare::Prop::Area, "A", p.area, Quantity::Area),
            (compare::Prop::I33, "I33", p.i33, Quantity::Inertia),
            (compare::Prop::I22, "I22", p.i22, Quantity::Inertia),
            (compare::Prop::J, "J", p.torsion, Quantity::Inertia),
            (compare::Prop::S33, "S33", p.s33, Quantity::SectionModulus),
            (compare::Prop::S22, "S22", p.s22, Quantity::SectionModulus),
            (compare::Prop::Z33, "Z33", p.z33, Quantity::SectionModulus),
            (compare::Prop::Z22, "Z22", p.z22, Quantity::SectionModulus),
        ] {
            ui.label(label);
            ui.monospace(format!("{} {}", fmt_num(u.to_display(q, v)), q.label(u)));
            match checks.iter().find(|c| c.prop == prop) {
                Some(c) => {
                    ui.monospace(fmt_num(u.to_display(q, c.tabulated)));
                    let text = format!("{:+.1} %", 100.0 * c.difference());
                    if c.significant() {
                        ui.colored_label(ui.visuals().warn_fg_color, text).on_hover_text(format!(
                            "Differs by more than {:.0} % (fillets, sloped flanges or corner radii not modelled): consider the tabulated properties",
                            100.0 * SIGNIFICANT
                        ));
                    } else {
                        ui.monospace(text);
                    }
                }
                None => {
                    ui.weak("—");
                    ui.label("");
                }
            }
            ui.end_row();
        }
    });
    if !meta.licence.is_empty() {
        ui.weak(format!("Source: {}  ·  Licence: {}", meta.source, meta.licence));
    }
}

/// Named nominal dimensions of an entry's shape.
fn dimensions(e: &SectionEntry) -> Vec<(&'static str, f64)> {
    match e.shape {
        SectionShape::ISection { depth, flange_width, flange_thickness, web_thickness }
        | SectionShape::Channel { depth, flange_width, flange_thickness, web_thickness }
        | SectionShape::Tee { depth, flange_width, flange_thickness, web_thickness } => vec![
            ("Depth d", depth),
            ("Flange width bf", flange_width),
            ("Flange thickness tf", flange_thickness),
            ("Web thickness tw", web_thickness),
        ],
        SectionShape::Angle { depth, width, flange_thickness, web_thickness } => vec![
            ("Vertical leg", depth),
            ("Horizontal leg", width),
            ("Horizontal leg t", flange_thickness),
            ("Vertical leg t", web_thickness),
        ],
        SectionShape::DoubleAngle { depth, width, flange_thickness, web_thickness, separation } => vec![
            ("Back-to-back leg", depth),
            ("Outstanding leg", width),
            ("Outstanding leg t", flange_thickness),
            ("Back-to-back leg t", web_thickness),
            ("Separation", separation),
        ],
        SectionShape::Tube { depth, width, flange_thickness, web_thickness, corner_radius } => {
            let mut dims =
                vec![("Depth", depth), ("Width", width), ("Flange thickness", flange_thickness), ("Web thickness", web_thickness)];
            if corner_radius > 0.0 {
                dims.push(("Corner radius (outer)", corner_radius));
            }
            dims
        }
        SectionShape::Pipe { diameter, thickness } => vec![("Outside diameter", diameter), ("Wall thickness", thickness)],
        SectionShape::Rectangle { depth, width } => vec![("Depth", depth), ("Width", width)],
        SectionShape::Circle { diameter } => vec![("Diameter", diameter)],
        SectionShape::General(_) => Vec::new(),
    }
}

/// The section outline, local 2 up and local 3 to the right, scaled to fit.
fn outline(ui: &mut Ui, shape: &SectionShape) {
    let size = egui::vec2(120.0, 120.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let prof = shape.profile();
    let (lo, hi) = prof.bounds();
    let extent = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    if extent <= 0.0 {
        return;
    }
    let scale = (size.x - 12.0) / extent as f32;
    let c = rect.center();
    let to_screen = |p: [f64; 2]| egui::pos2(c.x + (p[1] as f32) * scale, c.y - (p[0] as f32) * scale);
    let stroke = egui::Stroke::new(1.5, ui.visuals().strong_text_color());
    let painter = ui.painter_at(rect);
    painter.rect_stroke(rect, 2.0, ui.visuals().widgets.noninteractive.bg_stroke, egui::StrokeKind::Inside);
    for l in &prof.loops {
        let pts: Vec<egui::Pos2> = l.iter().map(|&p| to_screen(p)).collect();
        painter.add(egui::Shape::closed_line(pts, stroke));
    }
}
