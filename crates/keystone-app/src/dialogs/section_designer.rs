//! Define › Section Designer…: frame sections made of polygons and placed
//! standard shapes (built-up steel, composite and odd concrete sections),
//! with openings, parts of other materials and reinforcing bars.
//!
//! Left: the section's name and material, the parts (in the order they are
//! stacked: a later part covers an earlier one where they overlap; openings
//! cut every part), the tools to add parts (rectangle, standard shape by
//! kind, by name from the section tables or from a frame section of the
//! model, polygon drawn on the grid, opening, bar) and the selected part's
//! fields. Middle: the drawing on a grid with snapping (grid and corners),
//! zoom (wheel), pan (right or middle drag), moving parts and polygon
//! corners by dragging, the centroid, the principal axes and the shear
//! centre. Right: the properties in readable units and the project's naming.
//!
//! A, I, S and Z are recomputed at once on every change; J, the shear
//! centre, Cw and the shear areas come from finite elements, computed in
//! the background shortly after the last change and always on Apply (see
//! `keystone_core::properties::designer`). The window edits a working copy:
//! OK / Cancel / Apply and the unapplied-changes prompt as every define
//! window (`widgets::footer`); Apply saves it as a frame section (new or
//! the one opened).

use super::frame_sections::{SHAPE_KINDS, default_shape, shape_fields};
use super::section_drawing::{PropertyUnits, dim_unit, loop_groups};
use super::*;
use eframe::egui::{Color32, Pos2, Rect, Stroke, Vec2};
use keystone_core::properties::designer::{
    DesignPart, DesignedProperties, DesignedSection, MaterialRatios, PartGeometry, Placement, RebarPoint,
};
use keystone_library::{Library, Suggestion};
use std::collections::HashMap;
use std::sync::mpsc;

/// What a click on the drawing does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tool {
    #[default]
    Select,
    /// Click corners; click the first one again (or double-click) to close.
    Polygon,
    /// As Polygon, the result being an opening.
    Opening,
    /// Click to place a bar.
    Bar,
}

/// What the pointer is dragging on the drawing.
#[derive(Debug, Clone)]
enum Drag {
    Part { part: usize, start: [f64; 2], original: Box<DesignPart> },
    Vertex { part: usize, index: usize },
    Bar { bar: usize },
}

/// What the properties were computed from: the geometry (computed values
/// cleared), the section's material and every material ratio used.
#[derive(Debug, Clone, PartialEq)]
struct Key {
    geometry: DesignedSection,
    material: MaterialId,
    ratios: Vec<(Option<MaterialId>, MaterialRatios)>,
    rebar: MaterialRatios,
}

/// A background computation of the finite element properties.
struct Calc {
    key: Key,
    rx: mpsc::Receiver<Result<DesignedProperties, String>>,
}

/// The drawing's view: section coordinates at the centre and pixels per metre.
#[derive(Debug, Clone, Copy)]
struct View {
    centre: [f64; 2],
    scale: f64,
}

#[derive(Default)]
pub struct SectionDesigner {
    pub open: bool,
    /// The section edited (`None`: a new one, created by Apply).
    target: Option<SectionId>,
    draft: Option<FrameSection>,
    part: Option<usize>,
    bar: Option<usize>,
    tool: Tool,
    drawing: Vec<[f64; 2]>,
    view: Option<View>,
    /// Grid spacing, m.
    grid: f64,
    no_snap: bool,
    drag: Option<Drag>,
    basic: Option<(Key, Result<DesignedProperties, String>)>,
    full: Option<(Key, Result<DesignedProperties, String>)>,
    calc: Option<Calc>,
    /// When the geometry last changed (seconds, egui time).
    changed_at: f64,
    /// The name typed to add a shape from the section tables.
    add_name: String,
    bar_diameter: f64,
    unsaved: widgets::Unsaved<SectionId>,
    /// The section the last Apply created (Frame sections selects it).
    pub created: Option<SectionId>,
}

/// Default grid: 10 mm.
const GRID: f64 = 0.01;
/// Default bar: 20 mm.
const BAR: f64 = 0.02;
/// Seconds after the last change before the finite elements run.
const SETTLE: f64 = 0.35;

fn designed(d: &FrameSection) -> Option<&DesignedSection> {
    match &d.shape {
        SectionShape::Designed(s) => Some(s),
        _ => None,
    }
}

fn designed_mut(d: &mut FrameSection) -> Option<&mut DesignedSection> {
    match &mut d.shape {
        SectionShape::Designed(s) => Some(s),
        _ => None,
    }
}

/// A short description of a part for the list.
fn part_label(k: usize, p: &DesignPart, model: &Model) -> String {
    let what = match &p.geometry {
        PartGeometry::Polygon { points, holes } if holes.is_empty() => format!("Polygon ({} corners)", points.len()),
        PartGeometry::Polygon { points, holes } => format!("Polygon ({} corners, {} holes)", points.len(), holes.len()),
        PartGeometry::Shape { shape, .. } => shape.kind_label().to_string(),
    };
    let name = if p.name.is_empty() { format!("{}", k + 1) } else { p.name.clone() };
    let mut s = format!("{name} · {what}");
    if p.opening {
        s.push_str(" · opening");
    } else if let Some(m) = p.material.and_then(|m| model.materials.get(m)) {
        s.push_str(&format!(" · {}", m.name));
    }
    s
}

/// Fill colour of a part's material (the section's own: the selection tint).
fn material_fill(ui: &Ui, material: Option<MaterialId>) -> Color32 {
    match material {
        None => ui.visuals().selection.bg_fill.gamma_multiply(0.55),
        Some(m) => {
            let palette = [
                Color32::from_rgb(150, 150, 140),
                Color32::from_rgb(196, 140, 80),
                Color32::from_rgb(110, 160, 120),
                Color32::from_rgb(170, 110, 160),
                Color32::from_rgb(90, 140, 190),
            ];
            palette[m.0 as usize % palette.len()].gamma_multiply(0.75)
        }
    }
}

impl SectionDesigner {
    /// Opens the window with a new section (asks first when the window has
    /// unapplied edits).
    pub fn open_new(&mut self, state: &State) {
        self.open = true;
        self.request(widgets::Pending::Select(None), state);
    }

    /// Opens the window on section `id` (a standard shape becomes a designed
    /// section of that one shape when applied).
    pub fn open_section(&mut self, id: SectionId, state: &State) {
        self.open = true;
        self.request(widgets::Pending::Select(Some(id)), state);
    }

    fn request(&mut self, target: widgets::Pending<SectionId>, state: &State) {
        let dirty = self.draft.is_some() && self.dirty(state);
        if let Some(t) = self.unsaved.request(target, dirty) {
            self.perform(t, state);
        }
    }

    fn perform(&mut self, target: widgets::Pending<SectionId>, state: &State) {
        self.unsaved.clear();
        self.drag = None;
        self.drawing.clear();
        self.tool = Tool::Select;
        match target {
            widgets::Pending::Select(Some(id)) => {
                self.target = Some(id);
                self.draft = state.model.sections.get(id).cloned().map(|mut s| {
                    if !matches!(s.shape, SectionShape::Designed(_)) {
                        s.shape = SectionShape::Designed(Box::new(DesignedSection::from_shape(s.shape.clone())));
                        s.taper = None;
                    }
                    s
                });
            }
            widgets::Pending::Select(None) => {
                self.target = None;
                self.draft = state.model.materials.first_id().map(|mat| {
                    let d = DesignedSection { parts: vec![DesignPart::rectangle([0.0, 0.0], 0.3, 0.2)], ..Default::default() };
                    FrameSection::new(state.model.sections.unique_name("SD1"), mat, SectionShape::Designed(Box::new(d)))
                });
            }
            widgets::Pending::Close => {
                self.open = false;
                self.draft = None;
                self.target = None;
            }
        }
        self.part = None;
        self.bar = None;
        self.view = None;
        self.basic = None;
        self.full = None;
        self.calc = None;
    }

    /// The working copy differs from the model (a new section always does).
    fn dirty(&self, state: &State) -> bool {
        let Some(d) = &self.draft else { return false };
        let Some(s) = self.target.and_then(|id| state.model.sections.get(id)) else { return true };
        let mut d = d.clone();
        // Computed values are not edits.
        if let (Some(dd), Some(sd)) = (designed_mut(&mut d), designed(s)) {
            dd.computed = sd.computed.clone();
        }
        &d != s
    }

    /// The key of the current draft's properties.
    fn key(&self, model: &Model) -> Option<Key> {
        let d = self.draft.as_ref()?;
        let mut geometry = designed(d)?.clone();
        geometry.computed = DesignedProperties::default();
        let mut ratios: Vec<(Option<MaterialId>, MaterialRatios)> = vec![(None, MaterialRatios::ONE)];
        for p in &geometry.parts {
            if let Some(m) = p.material {
                if !ratios.iter().any(|r| r.0 == Some(m)) {
                    ratios.push((Some(m), model.material_ratios(d.material, Some(m))));
                }
            }
        }
        let rebar = model.rebar_ratios(d.material, geometry.rebar_material);
        Some(Key { geometry, material: d.material, ratios, rebar })
    }

    fn compute(key: &Key, torsion: bool) -> Result<DesignedProperties, String> {
        let mut g = key.geometry.clone();
        let map: HashMap<Option<MaterialId>, MaterialRatios> = key.ratios.iter().copied().collect();
        g.compute(&|m| map.get(&m).copied().unwrap_or(MaterialRatios::ONE), key.rebar, torsion)?;
        Ok(g.computed)
    }

    /// Keeps the live (exact integrals) and background (finite element)
    /// properties up to date; returns the best ones for the current draft
    /// and whether the finite element values are current.
    fn properties(&mut self, ctx: &Context, model: &Model) -> (Option<Result<DesignedProperties, String>>, bool) {
        let Some(key) = self.key(model) else { return (None, false) };
        if self.basic.as_ref().is_none_or(|(k, _)| *k != key) {
            self.basic = Some((key.clone(), Self::compute(&key, false)));
            self.changed_at = ctx.input(|i| i.time);
        }
        // A finished background run.
        if let Some(c) = &self.calc {
            if let Ok(r) = c.rx.try_recv() {
                self.full = Some((c.key.clone(), r));
                self.calc = None;
            }
        }
        let full_current = self.full.as_ref().is_some_and(|(k, _)| *k == key);
        if !full_current {
            let now = ctx.input(|i| i.time);
            let running = self.calc.as_ref().is_some_and(|c| c.key == key);
            let basic_ok = self.basic.as_ref().is_some_and(|(_, r)| r.is_ok());
            if !running && basic_ok && now - self.changed_at >= SETTLE {
                let (tx, rx) = mpsc::channel();
                let k = key.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(Self::compute(&k, true));
                });
                self.calc = Some(Calc { key: key.clone(), rx });
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        match (&self.full, &self.basic) {
            (Some((k, r)), _) if *k == key => (Some(r.clone()), true),
            (_, Some((_, r))) => (Some(r.clone()), false),
            _ => (None, false),
        }
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State, library: &Library) {
        if !self.open {
            return;
        }
        if self.draft.is_none() {
            self.perform(widgets::Pending::Select(self.target), state);
            if self.draft.is_none() {
                state.status = "Define a material first".into();
                self.open = false;
                return;
            }
        }
        if self.target.is_some_and(|id| !state.model.sections.contains(id)) {
            self.perform(widgets::Pending::Select(None), state);
        }
        let u = state.units();
        let naming = crate::terms::naming(&state.model);
        let (props, fe_current) = self.properties(ctx, &state.model);
        let mut open = true;
        let mut footer = None;
        let title = "Section Designer";
        crate::util::dialog(ctx, title).open(&mut open).default_size([1280.0, 720.0]).show(ctx, |ui| {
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
            if self.draft.is_none() {
                return;
            }
            widgets::window_body(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(330.0);
                        egui::ScrollArea::vertical().id_salt("sd_left").max_height(600.0).show(ui, |ui| {
                            self.left_panel(ui, state, library, &u, naming);
                        });
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        self.toolbar(ui, &u);
                        let p = props.as_ref().and_then(|r| r.as_ref().ok());
                        self.canvas(ui, state, p, fe_current, &u, naming);
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.set_width(330.0);
                        self.properties_panel(ui, state, props.as_ref(), fe_current, &u, naming);
                    });
                });
            });
            let error = match (&props, self.draft.as_ref().map(|d| d.name.trim().is_empty())) {
                (_, Some(true)) => Some("The section needs a name".to_string()),
                (Some(Err(e)), _) => Some(e.clone()),
                _ => None,
            };
            footer = widgets::edit_footer(ui, self.dirty(state), error.as_deref());
        });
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
    }

    /// Computes the properties and saves the draft as a frame section (one
    /// undo step); false when it cannot be.
    fn apply(&mut self, state: &mut State) -> bool {
        let Some(key) = self.key(&state.model) else { return true };
        let result = match &self.full {
            Some((k, r)) if *k == key => r.clone(),
            _ => Self::compute(&key, true),
        };
        let computed = match result {
            Ok(p) => p,
            Err(e) => {
                state.status = format!("Section Designer: {e}");
                return false;
            }
        };
        self.full = Some((key, Ok(computed.clone())));
        let Some(d) = &mut self.draft else { return true };
        if let Some(dd) = designed_mut(d) {
            dd.computed = computed;
        }
        let sec = d.clone();
        if let Err(e) = sec.validate() {
            state.status = e;
            return false;
        }
        if state.model.sections.find(&sec.name).is_some_and(|o| Some(o) != self.target) {
            state.status = format!("A section named '{}' already exists", sec.name);
            return false;
        }
        match self.target {
            Some(id) => {
                if state.model.sections.get(id) != Some(&sec) {
                    state.edit("Edited section (Section Designer)", |m| m.sections[id] = sec);
                }
            }
            None => {
                let mut new_id = None;
                state.edit("Added section (Section Designer)", |m| new_id = Some(m.sections.insert(sec)));
                self.target = new_id;
                self.created = new_id;
            }
        }
        true
    }

    /// Adds `part` (selected) to the draft.
    fn add_part(&mut self, part: DesignPart) {
        if let Some(d) = self.draft.as_mut().and_then(designed_mut) {
            d.parts.push(part);
            self.part = Some(d.parts.len() - 1);
            self.bar = None;
        }
    }

    fn left_panel(&mut self, ui: &mut Ui, state: &mut State, library: &Library, u: &UnitSystem, naming: AxisNaming) {
        let model = &state.model;
        let Some(d) = &mut self.draft else { return };
        egui::Grid::new("sd_head").num_columns(2).show(ui, |ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(200.0));
            ui.end_row();
            ui.label("Material").on_hover_text(
                "The section's material: the properties are those of the transformed section in this material \
                 (parts of other materials count by E, G and density ratios)",
            );
            let mut mat = Some(d.material);
            widgets::pick(ui, "sd_mat", &mut mat, &model.materials);
            if let Some(m) = mat {
                d.material = m;
            }
            ui.end_row();
        });
        ui.separator();
        ui.label(RichText::new("Parts").strong()).on_hover_text(
            "In stacking order: where parts overlap, the later one counts. Openings cut every part.",
        );
        let Some(ds) = designed(d) else { return };
        let labels: Vec<String> = ds.parts.iter().enumerate().map(|(k, p)| part_label(k, p, model)).collect();
        let mut select = None;
        egui::ScrollArea::vertical().id_salt("sd_parts").max_height(130.0).show(ui, |ui| {
            for (k, l) in labels.iter().enumerate() {
                if ui.selectable_label(self.part == Some(k), l).clicked() {
                    select = Some(k);
                }
            }
        });
        if let Some(k) = select {
            self.part = Some(k);
            self.bar = None;
        }
        // Adding parts.
        ui.horizontal_wrapped(|ui| {
            if ui.button("Add rectangle").on_hover_text("A 100 × 100 rectangle at the origin (edit its corners below)").clicked() {
                self.add_part(DesignPart::rectangle([0.0, 0.0], 0.1, 0.1));
            }
            let mut kind = None;
            egui::ComboBox::from_id_salt("sd_add_kind").selected_text("Add shape").show_ui(ui, |ui| {
                for k in SHAPE_KINDS.iter().filter(|k| **k != "General") {
                    if ui.selectable_label(false, *k).clicked() {
                        kind = Some(*k);
                    }
                }
            });
            if let Some(k) = kind {
                self.add_part(DesignPart::shape(default_shape(k), Placement::default()));
            }
            let sections: Vec<(String, SectionShape)> = model
                .sections
                .values()
                .filter(|s| s.taper.is_none() && !matches!(s.shape, SectionShape::General(_) | SectionShape::Designed(_)))
                .map(|s| (s.name.clone(), s.shape.clone()))
                .collect();
            let mut from = None;
            egui::ComboBox::from_id_salt("sd_add_section").selected_text("From frame section").show_ui(ui, |ui| {
                if sections.is_empty() {
                    ui.weak("No frame section with a standard shape");
                }
                for (name, shape) in &sections {
                    if ui.selectable_label(false, name).clicked() {
                        from = Some((name.clone(), shape.clone()));
                    }
                }
            });
            if let Some((name, shape)) = from {
                self.add_part(DesignPart { name, ..DesignPart::shape(shape, Placement::default()) });
            }
        });
        ui.horizontal(|ui| {
            ui.label("By name");
            ui.add(egui::TextEdit::singleline(&mut self.add_name).hint_text("IPE 240, UPN 200, RHS 200x100x8").desired_width(190.0))
                .on_hover_text("A section of your section tables, or a shape built from its name");
        });
        let suggestions = if self.add_name.trim().is_empty() { Vec::new() } else { library.suggest(&self.add_name, dim_unit(u), 5) };
        let mut chosen = None;
        for s in &suggestions {
            let (name, shape) = match s {
                Suggestion::Entry(r) => {
                    let e = library.entry(*r);
                    (e.name.clone(), e.shape.clone())
                }
                Suggestion::Parametric(p) => (p.name.clone(), p.shape.clone()),
            };
            if ui.selectable_label(false, format!("+ {name} ({})", shape.kind_label())).clicked() {
                chosen = Some((name, shape));
            }
        }
        if let Some((name, shape)) = chosen {
            self.add_part(DesignPart { name, ..DesignPart::shape(shape, Placement::default()) });
            self.add_name.clear();
        }
        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(self.tool == Tool::Polygon, "Draw polygon").on_hover_text("Click the corners on the grid; click the first corner again or double-click to close; Esc cancels").clicked() {
                self.tool = if self.tool == Tool::Polygon { Tool::Select } else { Tool::Polygon };
                self.drawing.clear();
            }
            if ui.selectable_label(self.tool == Tool::Opening, "Draw opening").on_hover_text("As Draw polygon; the polygon cuts every part").clicked() {
                self.tool = if self.tool == Tool::Opening { Tool::Select } else { Tool::Opening };
                self.drawing.clear();
            }
            if ui.selectable_label(self.tool == Tool::Bar, "Place bars").on_hover_text("Click to place reinforcing bars of the diameter below").clicked() {
                self.tool = if self.tool == Tool::Bar { Tool::Select } else { Tool::Bar };
            }
        });
        ui.separator();
        if let Some(k) = self.part {
            self.part_editor(ui, state, k, u, naming);
        }
        ui.separator();
        self.bars_editor(ui, state, u);
    }

    /// Fields and tools of part `k`.
    fn part_editor(&mut self, ui: &mut Ui, state: &mut State, k: usize, u: &UnitSystem, naming: AxisNaming) {
        let model = &state.model;
        let Some(ds) = self.draft.as_mut().and_then(designed_mut) else { return };
        if k >= ds.parts.len() {
            self.part = None;
            return;
        }
        let mut remove = false;
        let mut duplicate = false;
        let mut order: Option<isize> = None;
        let centre = {
            let loops = ds.parts[k].loops(48);
            let pts: Vec<[f64; 2]> = loops.into_iter().flatten().collect();
            let (lo, hi) = bounds2(&pts);
            [0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1])]
        };
        ui.label(RichText::new(format!("Part {}", k + 1)).strong());
        let part = &mut ds.parts[k];
        egui::Grid::new("sd_part").num_columns(2).show(ui, |ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut part.name).desired_width(170.0));
            ui.end_row();
            ui.label("Opening");
            ui.checkbox(&mut part.opening, "cuts the other parts");
            ui.end_row();
            if !part.opening {
                ui.label("Material");
                let current = part.material.and_then(|m| model.materials.get(m)).map_or("Section's material".to_string(), |m| m.name.clone());
                egui::ComboBox::from_id_salt("sd_part_mat").selected_text(current).show_ui(ui, |ui| {
                    if ui.selectable_label(part.material.is_none(), "Section's material").clicked() {
                        part.material = None;
                    }
                    for (id, m) in model.materials.iter() {
                        if ui.selectable_label(part.material == Some(id), &m.name).clicked() {
                            part.material = Some(id);
                        }
                    }
                });
                ui.end_row();
            }
            match &mut part.geometry {
                PartGeometry::Shape { shape, placement } => {
                    ui.label("Shape");
                    ui.label(shape.kind_label());
                    ui.end_row();
                    shape_fields(ui, shape, u, naming);
                    let (a2, a3) = (naming.member_axis(2), naming.member_axis(3));
                    widgets::quantity_row(ui, &format!("Centroid at {a2}"), &mut placement.offset[0], Quantity::SectionDimension, u);
                    widgets::quantity_row(ui, &format!("Centroid at {a3}"), &mut placement.offset[1], Quantity::SectionDimension, u);
                    ui.label("Rotation");
                    widgets::formula_value(ui, &mut placement.rotation, "°", 1.0).on_hover_text("Counter-clockwise as drawn");
                    ui.end_row();
                    ui.label("Mirror");
                    ui.checkbox(&mut placement.mirror, "left–right");
                    ui.end_row();
                }
                PartGeometry::Polygon { points, holes } => {
                    let (a2, a3) = (naming.member_axis(2), naming.member_axis(3));
                    ui.label("Corners");
                    ui.label(format!("{a2}, {a3} from the origin"));
                    ui.end_row();
                    let mut delete = None;
                    for (i, p) in points.iter_mut().enumerate() {
                        ui.label(format!("{}", i + 1));
                        ui.horizontal(|ui| {
                            widgets::quantity(ui, &mut p[0], Quantity::SectionDimension, u);
                            widgets::quantity(ui, &mut p[1], Quantity::SectionDimension, u);
                            if ui.small_button("×").on_hover_text("Delete the corner").clicked() {
                                delete = Some(i);
                            }
                        });
                        ui.end_row();
                    }
                    if let Some(i) = delete.filter(|_| points.len() > 3) {
                        points.remove(i);
                    }
                    ui.label("");
                    if ui.button("Add corner").on_hover_text("Between the last and the first corner").clicked() {
                        let (a, b) = (points[points.len() - 1], points[0]);
                        points.push([0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])]);
                    }
                    ui.end_row();
                    if !holes.is_empty() {
                        ui.label("Holes");
                        ui.label(format!("{}", holes.len()));
                        ui.end_row();
                    }
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Duplicate").clicked() {
                duplicate = true;
            }
            if ui.button("Delete part").clicked() {
                remove = true;
            }
            if ui.button("Mirror").on_hover_text("Left–right about the part's middle").clicked() {
                part.mirror(centre[1]);
            }
            if ui.button("Rotate 90°").on_hover_text("Counter-clockwise about the part's middle").clicked() {
                part.rotate(90.0, centre);
            }
            if ui.button("Up").on_hover_text("Earlier in the stack").clicked() {
                order = Some(-1);
            }
            if ui.button("Down").on_hover_text("Later in the stack (on top)").clicked() {
                order = Some(1);
            }
        });
        if duplicate {
            let mut copy = ds.parts[k].clone();
            copy.translate([0.0, 0.02]);
            ds.parts.push(copy);
            self.part = Some(ds.parts.len() - 1);
        } else if remove {
            ds.parts.remove(k);
            self.part = None;
        } else if let Some(dir) = order {
            let j = k as isize + dir;
            if j >= 0 && (j as usize) < ds.parts.len() {
                ds.parts.swap(k, j as usize);
                self.part = Some(j as usize);
            }
        }
    }

    fn bars_editor(&mut self, ui: &mut Ui, state: &mut State, u: &UnitSystem) {
        let model = &state.model;
        if self.bar_diameter <= 0.0 {
            self.bar_diameter = BAR;
        }
        let Some(ds) = self.draft.as_mut().and_then(designed_mut) else { return };
        ui.label(RichText::new(format!("Reinforcing bars ({})", ds.rebars.len())).strong());
        egui::Grid::new("sd_bars_opts").num_columns(2).show(ui, |ui| {
            widgets::quantity_row(ui, "New bar diameter", &mut self.bar_diameter, Quantity::SectionDimension, u);
            ui.label("Bar material");
            let current = ds.rebar_material.and_then(|m| model.materials.get(m)).map_or("Steel, E = 200 GPa".to_string(), |m| m.name.clone());
            egui::ComboBox::from_id_salt("sd_bar_mat").selected_text(current).show_ui(ui, |ui| {
                if ui.selectable_label(ds.rebar_material.is_none(), "Steel, E = 200 GPa").clicked() {
                    ds.rebar_material = None;
                }
                for (id, m) in model.materials.iter() {
                    if ui.selectable_label(ds.rebar_material == Some(id), &m.name).clicked() {
                        ds.rebar_material = Some(id);
                    }
                }
            });
            ui.end_row();
            ui.label("Properties");
            ui.checkbox(&mut ds.rebar_in_properties, "include the bars").on_hover_text(
                "Transformed section with the bars (n − 1 times their area). Off: gross section, as concrete codes \
                 expect (their cracked-section factors are property modifiers).",
            );
            ui.end_row();
        });
        if ui.button("Add bar").on_hover_text("At the origin; or use Place bars on the drawing").clicked() {
            ds.rebars.push(RebarPoint { position: [0.0, 0.0], diameter: self.bar_diameter });
            self.bar = Some(ds.rebars.len() - 1);
            self.part = None;
        }
        if let Some(b) = self.bar.filter(|&b| b < ds.rebars.len()) {
            let mut remove = false;
            egui::Grid::new("sd_bar").num_columns(2).show(ui, |ui| {
                let bar = &mut ds.rebars[b];
                widgets::quantity_row(ui, "Bar at 2", &mut bar.position[0], Quantity::SectionDimension, u);
                widgets::quantity_row(ui, "Bar at 3", &mut bar.position[1], Quantity::SectionDimension, u);
                widgets::quantity_row(ui, "Diameter", &mut bar.diameter, Quantity::SectionDimension, u);
                ui.label("");
                remove = ui.button("Delete bar").clicked();
                ui.end_row();
            });
            if remove {
                ds.rebars.remove(b);
                self.bar = None;
            }
        }
    }

    fn toolbar(&mut self, ui: &mut Ui, u: &UnitSystem) {
        if self.grid <= 0.0 {
            self.grid = GRID;
        }
        ui.horizontal(|ui| {
            ui.label("Grid");
            widgets::quantity(ui, &mut self.grid, Quantity::SectionDimension, u);
            if self.grid <= 0.0 {
                self.grid = GRID;
            }
            let mut snap = !self.no_snap;
            ui.checkbox(&mut snap, "Snap").on_hover_text("To the grid and to the corners of the parts");
            self.no_snap = !snap;
            if ui.button("Fit").on_hover_text("Fit the section in the drawing").clicked() {
                self.view = None;
            }
            ui.weak(match self.tool {
                Tool::Select => "Click a part to select it, drag to move it or its corners; wheel zooms, right-drag pans",
                Tool::Polygon | Tool::Opening => "Click the corners; the first corner again or a double-click closes; Esc cancels",
                Tool::Bar => "Click to place bars; Esc ends",
            });
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn canvas(&mut self, ui: &mut Ui, state: &mut State, props: Option<&DesignedProperties>, fe_current: bool, u: &UnitSystem, naming: AxisNaming) {
        let size = egui::vec2(560.0, 520.0);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, "Section drawing"));
        let painter = ui.painter_at(rect);
        let visuals = ui.visuals().clone();
        painter.rect_filled(rect, 3.0, visuals.extreme_bg_color);
        let Some(ds) = self.draft.as_ref().and_then(designed).cloned() else { return };
        // View: fit the parts (and the origin) on first show.
        let view = *self.view.get_or_insert_with(|| {
            let (mut lo, mut hi) = ds.bounds();
            for k in 0..2 {
                lo[k] = lo[k].min(0.0);
                hi[k] = hi[k].max(0.0);
            }
            let (h, w) = ((hi[0] - lo[0]).max(0.05), (hi[1] - lo[1]).max(0.05));
            let scale = (0.8 * rect.width() as f64 / w).min(0.8 * rect.height() as f64 / h);
            View { centre: [0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1])], scale }
        });
        let c = rect.center();
        let to_screen = move |p: [f64; 2]| Pos2::new(c.x + ((p[1] - view.centre[1]) * view.scale) as f32, c.y - ((p[0] - view.centre[0]) * view.scale) as f32);
        let to_section = move |q: Pos2| [view.centre[0] - (q.y - c.y) as f64 / view.scale, view.centre[1] + (q.x - c.x) as f64 / view.scale];

        // Zoom about the pointer, pan with the secondary or middle button.
        if response.hovered() {
            let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = zoom as f64 * (scroll as f64 / 300.0).exp();
            if (factor - 1.0).abs() > 1e-6 {
                if let Some(pos) = response.hover_pos() {
                    let at = to_section(pos);
                    let v = self.view.as_mut().unwrap();
                    v.scale = (v.scale * factor).clamp(10.0, 1.0e6);
                    v.centre = [at[0] + (v.centre[0] - at[0]) / factor, at[1] + (v.centre[1] - at[1]) / factor];
                }
            }
        }
        if response.dragged_by(egui::PointerButton::Secondary) || response.dragged_by(egui::PointerButton::Middle) {
            let d = response.drag_delta();
            let v = self.view.as_mut().unwrap();
            v.centre = [v.centre[0] + d.y as f64 / v.scale, v.centre[1] - d.x as f64 / v.scale];
        }

        // Grid: lines at least 8 px apart.
        let mut g = self.grid.max(1e-4);
        while g * view.scale < 8.0 {
            g *= if (g / self.grid).log10().fract().abs() < 1e-9 { 5.0 } else { 2.0 };
        }
        let (lo, hi) = (to_section(rect.left_bottom()), to_section(rect.right_top()));
        let weak = Stroke::new(0.5, visuals.weak_text_color().gamma_multiply(0.35));
        let mut y = (lo[0] / g).floor() * g;
        while y <= hi[0] {
            let s = to_screen([y, 0.0]).y;
            painter.line_segment([Pos2::new(rect.left(), s), Pos2::new(rect.right(), s)], weak);
            y += g;
        }
        let mut z = (lo[1] / g).floor() * g;
        while z <= hi[1] {
            let s = to_screen([0.0, z]).x;
            painter.line_segment([Pos2::new(s, rect.top()), Pos2::new(s, rect.bottom())], weak);
            z += g;
        }
        let axis = Stroke::new(1.0, visuals.weak_text_color());
        let o = to_screen([0.0, 0.0]);
        painter.line_segment([Pos2::new(rect.left(), o.y), Pos2::new(rect.right(), o.y)], axis);
        painter.line_segment([Pos2::new(o.x, rect.top()), Pos2::new(o.x, rect.bottom())], axis);
        let font = egui::FontId::proportional(11.0);
        painter.text(Pos2::new(rect.right() - 4.0, o.y - 2.0), egui::Align2::RIGHT_BOTTOM, naming.member_axis(3), font.clone(), axis.color);
        painter.text(Pos2::new(o.x + 4.0, rect.top() + 2.0), egui::Align2::LEFT_TOP, naming.member_axis(2), font.clone(), axis.color);

        // Parts: solids in stacking order, then openings over them.
        let fill_group = |loops: &[Vec<[f64; 2]>], color: Color32| {
            for group in loop_groups(loops) {
                let tris = keystone_render::mesh_builder::triangulate(&group);
                let mut mesh = egui::Mesh::default();
                for p in group.iter().flatten() {
                    mesh.colored_vertex(to_screen(*p), color);
                }
                for t in tris {
                    mesh.add_triangle(t[0], t[1], t[2]);
                }
                painter.add(egui::Shape::mesh(mesh));
            }
        };
        let outline = Stroke::new(1.2, visuals.strong_text_color());
        let part_loops: Vec<Vec<Vec<[f64; 2]>>> = ds.parts.iter().map(|p| p.loops(48)).collect();
        for (k, p) in ds.parts.iter().enumerate().filter(|(_, p)| !p.opening) {
            fill_group(&part_loops[k], material_fill(ui, p.material));
            for l in &part_loops[k] {
                painter.add(egui::Shape::closed_line(l.iter().map(|&q| to_screen(q)).collect(), outline));
            }
        }
        for (k, _) in ds.parts.iter().enumerate().filter(|(_, p)| p.opening) {
            fill_group(&part_loops[k], visuals.extreme_bg_color);
            for l in &part_loops[k] {
                let pts: Vec<Pos2> = l.iter().chain(l.first()).map(|&q| to_screen(q)).collect();
                painter.extend(egui::Shape::dashed_line(&pts, outline, 5.0, 3.0));
            }
        }
        if let Some(k) = self.part.filter(|&k| k < ds.parts.len()) {
            let hl = Stroke::new(2.5, visuals.selection.stroke.color);
            for l in &part_loops[k] {
                painter.add(egui::Shape::closed_line(l.iter().map(|&q| to_screen(q)).collect(), hl));
            }
            if let PartGeometry::Polygon { points, .. } = &ds.parts[k].geometry {
                for p in points {
                    painter.rect_filled(Rect::from_center_size(to_screen(*p), Vec2::splat(6.0)), 1.0, hl.color);
                }
            }
        }
        for (b, bar) in ds.rebars.iter().enumerate() {
            let r = ((bar.diameter / 2.0 * view.scale) as f32).max(2.0);
            painter.circle_filled(to_screen(bar.position), r, Color32::from_rgb(60, 60, 70));
            if self.bar == Some(b) {
                painter.circle_stroke(to_screen(bar.position), r + 2.0, Stroke::new(2.0, visuals.selection.stroke.color));
            }
        }

        // Centroid, principal axes and shear centre.
        if let Some(p) = props {
            let red = Color32::from_rgb(200, 90, 60);
            let cs = to_screen(p.centroid);
            painter.circle_stroke(cs, 4.0, Stroke::new(1.5, red));
            painter.line_segment([cs - Vec2::new(6.0, 0.0), cs + Vec2::new(6.0, 0.0)], Stroke::new(1.0, red));
            painter.line_segment([cs - Vec2::new(0.0, 6.0), cs + Vec2::new(0.0, 6.0)], Stroke::new(1.0, red));
            let a = p.principal_angle.to_radians();
            // Axis 2' = (cos α, sin α) in (2, 3); on screen 3 is right and 2 up.
            let d2 = Vec2::new(a.sin() as f32, -(a.cos() as f32));
            let d3 = Vec2::new(a.cos() as f32, a.sin() as f32);
            let len = 0.45 * rect.width().min(rect.height());
            let dash = Stroke::new(1.0, red.gamma_multiply(0.9));
            painter.extend(egui::Shape::dashed_line(&[cs - d2 * len, cs + d2 * len], dash, 8.0, 4.0));
            painter.extend(egui::Shape::dashed_line(&[cs - d3 * len, cs + d3 * len], dash, 8.0, 4.0));
            let (n2, n3) = principal_names(naming);
            painter.text(cs + d2 * (len * 0.6), egui::Align2::LEFT_BOTTOM, n2, font.clone(), red);
            painter.text(cs + d3 * (len * 0.6), egui::Align2::LEFT_BOTTOM, n3, font.clone(), red);
            if fe_current && p.fe.is_some() {
                let s = to_screen([p.centroid[0] + p.shear_centre[0], p.centroid[1] + p.shear_centre[1]]);
                let sc = Color32::from_rgb(40, 120, 200);
                painter.line_segment([s - Vec2::new(4.0, 4.0), s + Vec2::new(4.0, 4.0)], Stroke::new(1.5, sc));
                painter.line_segment([s - Vec2::new(4.0, -4.0), s + Vec2::new(4.0, -4.0)], Stroke::new(1.5, sc));
                painter.text(s + Vec2::new(5.0, 2.0), egui::Align2::LEFT_TOP, "S", font.clone(), sc);
            }
        }

        // Snapping: corners of the parts within 8 px, else the grid.
        let (grid, no_snap) = (self.grid, self.no_snap);
        let snap = move |q: Pos2, ds: &DesignedSection, skip: Option<(usize, usize)>| -> [f64; 2] {
            let p = to_section(q);
            if no_snap {
                return p;
            }
            let mut best: Option<(f32, [f64; 2])> = None;
            for (k, part) in ds.parts.iter().enumerate() {
                let corners: Vec<[f64; 2]> = match &part.geometry {
                    PartGeometry::Polygon { points, holes } => points.iter().chain(holes.iter().flatten()).copied().enumerate().filter(|(i, _)| skip != Some((k, *i))).map(|(_, p)| p).collect(),
                    PartGeometry::Shape { .. } => part.loops(16).into_iter().flatten().collect(),
                };
                for c in corners {
                    let d = to_screen(c).distance(q);
                    if d <= 8.0 && best.is_none_or(|b| d < b.0) {
                        best = Some((d, c));
                    }
                }
            }
            match best {
                Some((_, c)) => c,
                None => [(p[0] / grid).round() * grid, (p[1] / grid).round() * grid],
            }
        };
        let pointer = response.hover_pos().or(response.interact_pointer_pos());
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
        match self.tool {
            Tool::Polygon | Tool::Opening => {
                if escape {
                    self.drawing.clear();
                    self.tool = Tool::Select;
                }
                if ui.input(|i| i.key_pressed(egui::Key::Backspace)) {
                    self.drawing.pop();
                }
                let close = |pts: &[[f64; 2]], q: Pos2| pts.len() >= 3 && to_screen(pts[0]).distance(q) <= 8.0;
                if response.double_clicked() && self.drawing.len() >= 3 {
                    self.finish_polygon();
                } else if response.clicked_by(egui::PointerButton::Primary) {
                    if let Some(q) = response.interact_pointer_pos() {
                        if close(&self.drawing, q) {
                            self.finish_polygon();
                        } else {
                            let p = snap(q, &ds, None);
                            if self.drawing.last() != Some(&p) {
                                self.drawing.push(p);
                            }
                        }
                    }
                }
                if !self.drawing.is_empty() {
                    let mut pts: Vec<Pos2> = self.drawing.iter().map(|&p| to_screen(p)).collect();
                    if let Some(q) = pointer {
                        pts.push(to_screen(snap(q, &ds, None)));
                    }
                    painter.add(egui::Shape::line(pts.clone(), Stroke::new(1.5, visuals.selection.stroke.color)));
                    for p in &pts {
                        painter.circle_filled(*p, 3.0, visuals.selection.stroke.color);
                    }
                }
            }
            Tool::Bar => {
                if escape {
                    self.tool = Tool::Select;
                }
                if response.clicked_by(egui::PointerButton::Primary) {
                    if let Some(q) = response.interact_pointer_pos() {
                        let p = snap(q, &ds, None);
                        if let Some(d) = self.draft.as_mut().and_then(designed_mut) {
                            d.rebars.push(RebarPoint { position: p, diameter: if self.bar_diameter > 0.0 { self.bar_diameter } else { BAR } });
                            self.bar = Some(d.rebars.len() - 1);
                            self.part = None;
                        }
                    }
                }
            }
            Tool::Select => {
                let hit_part = |q: Pos2| -> Option<usize> {
                    let p = to_section(q);
                    (0..ds.parts.len()).rev().find(|&k| part_loops[k].iter().filter(|l| keystone_core::polygon::inside(p, l)).count() % 2 == 1)
                };
                let hit_bar = |q: Pos2| -> Option<usize> {
                    ds.rebars.iter().position(|b| to_screen(b.position).distance(q) <= ((b.diameter / 2.0 * view.scale) as f32).max(2.0) + 3.0)
                };
                if response.drag_started_by(egui::PointerButton::Primary) {
                    if let Some(q) = response.interact_pointer_pos() {
                        let vertex = self.part.filter(|&k| k < ds.parts.len()).and_then(|k| match &ds.parts[k].geometry {
                            PartGeometry::Polygon { points, .. } => points.iter().position(|&p| to_screen(p).distance(q) <= 6.0).map(|i| (k, i)),
                            _ => None,
                        });
                        self.drag = if let Some((part, index)) = vertex {
                            Some(Drag::Vertex { part, index })
                        } else if let Some(bar) = hit_bar(q) {
                            self.bar = Some(bar);
                            self.part = None;
                            Some(Drag::Bar { bar })
                        } else if let Some(part) = hit_part(q) {
                            self.part = Some(part);
                            self.bar = None;
                            Some(Drag::Part { part, start: snap(q, &ds, None), original: Box::new(ds.parts[part].clone()) })
                        } else {
                            None
                        };
                    }
                }
                if response.dragged_by(egui::PointerButton::Primary) {
                    if let (Some(q), Some(drag)) = (response.interact_pointer_pos(), self.drag.clone()) {
                        if let Some(d) = self.draft.as_mut().and_then(designed_mut) {
                            match drag {
                                Drag::Part { part, start, original } if part < d.parts.len() => {
                                    let to = if self.no_snap { to_section(q) } else { let p = to_section(q); [(p[0] / self.grid).round() * self.grid, (p[1] / self.grid).round() * self.grid] };
                                    let mut moved = (*original).clone();
                                    moved.translate([to[0] - start[0], to[1] - start[1]]);
                                    d.parts[part] = moved;
                                }
                                Drag::Vertex { part, index } => {
                                    let p = snap(q, &ds, Some((part, index)));
                                    if let Some(PartGeometry::Polygon { points, .. }) = d.parts.get_mut(part).map(|x| &mut x.geometry) {
                                        if let Some(v) = points.get_mut(index) {
                                            *v = p;
                                        }
                                    }
                                }
                                Drag::Bar { bar } => {
                                    let p = snap(q, &ds, None);
                                    if let Some(b) = d.rebars.get_mut(bar) {
                                        b.position = p;
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                if response.drag_stopped() {
                    self.drag = None;
                }
                if response.clicked_by(egui::PointerButton::Primary) {
                    if let Some(q) = response.interact_pointer_pos() {
                        if let Some(b) = hit_bar(q) {
                            self.bar = Some(b);
                            self.part = None;
                        } else {
                            self.part = hit_part(q);
                            self.bar = None;
                        }
                    }
                }
            }
        }
        // Pointer position.
        if let Some(q) = response.hover_pos() {
            let p = to_section(q);
            let du = dim_unit(u).label();
            painter.text(
                rect.left_bottom() + Vec2::new(6.0, -6.0),
                egui::Align2::LEFT_BOTTOM,
                format!("{} = {}  {} = {} {du}", naming.member_axis(2), u.format(Quantity::SectionDimension, p[0]), naming.member_axis(3), u.format(Quantity::SectionDimension, p[1])),
                font,
                visuals.weak_text_color(),
            );
        }
        let _ = state;
    }

    fn finish_polygon(&mut self) {
        let points = std::mem::take(&mut self.drawing);
        let opening = self.tool == Tool::Opening;
        self.tool = Tool::Select;
        if points.len() >= 3 {
            self.add_part(DesignPart { opening, ..DesignPart::polygon(points) });
        }
    }

    fn properties_panel(
        &mut self,
        ui: &mut Ui,
        state: &State,
        props: Option<&Result<DesignedProperties, String>>,
        fe_current: bool,
        u: &UnitSystem,
        naming: AxisNaming,
    ) {
        ui.label(RichText::new("Section properties").strong());
        let p = match props {
            Some(Ok(p)) => p,
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
                return;
            }
            None => return,
        };
        let pu = PropertyUnits::new(u);
        let density = self.draft.as_ref().and_then(|d| state.model.materials.get(d.material)).map_or(0.0, |m| m.unit_mass);
        let n = |sap| naming.term(TermKind::Section, sap);
        let (a2, a3) = (naming.member_axis(2), naming.member_axis(3));
        let dim = |v: f64| format!("{} {}", u.format(Quantity::SectionDimension, v), dim_unit(u).label());
        let gyration = |i: f64| if p.area > 0.0 { (i / p.area).sqrt() } else { 0.0 };
        let fe = |v: String| if fe_current && p.fe.is_some() { v } else { "calculating…".to_string() };
        let rows: Vec<(String, String, String)> = vec![
            (n("A").into(), pu.show(p.area, 2), "area (transformed to the section's material)".into()),
            ("m".into(), pu.mass(p.mass_area * density), "mass per length (each part with its own density)".into()),
            ("Centroid".into(), format!("{a2} {}, {a3} {}", dim(p.centroid[0]), dim(p.centroid[1])), "elastic centroid from the drawing's origin".into()),
            (n("I33").into(), pu.show(p.i33, 4), format!("second moment about local {a3} through the centroid")),
            (n("I22").into(), pu.show(p.i22, 4), format!("second moment about local {a2}")),
            (n("I23").into(), pu.show(p.i23, 4), "product of inertia ∫ y·z dA (0 when the local axes are principal)".into()),
            ("α".into(), format!("{:.2}°", p.principal_angle), format!("angle from local {a2} to principal axis {}, measured as the member's local-axis angle", principal_names(naming).0)),
            (n("I33'").into(), pu.show(p.i33_principal, 4), "about the principal axis nearer local 3".into()),
            (n("I22'").into(), pu.show(p.i22_principal, 4), "about the principal axis nearer local 2".into()),
            (n("S33").into(), pu.show(p.s33, 3), "elastic modulus I33 / largest distance (geometric axes)".into()),
            (n("S22").into(), pu.show(p.s22, 3), "elastic modulus, minor geometric axis".into()),
            (n("Z33").into(), pu.show(p.z33, 3), "plastic modulus about the equal-area axis parallel to 3".into()),
            (n("Z22").into(), pu.show(p.z22, 3), "plastic modulus, parallel to 2".into()),
            (n("S33'").into(), pu.show(p.s33_principal, 3), "elastic modulus, principal axis".into()),
            (n("S22'").into(), pu.show(p.s22_principal, 3), "elastic modulus, principal axis".into()),
            (n("Z33'").into(), pu.show(p.z33_principal, 3), "plastic modulus, principal axis".into()),
            (n("Z22'").into(), pu.show(p.z22_principal, 3), "plastic modulus, principal axis".into()),
            (n("r33").into(), pu.show(gyration(p.i33), 1), "radius of gyration".into()),
            (n("r22").into(), pu.show(gyration(p.i22), 1), "radius of gyration".into()),
            (n("J").into(), fe(pu.show(p.torsion, 4)), "St. Venant torsion constant (finite elements)".into()),
            (n("Cw").into(), fe(pu.show(p.warping, 6)), "warping constant about the shear centre (finite elements)".into()),
            ("Shear centre".into(), fe(format!("{a2} {}, {a3} {}", dim(p.shear_centre[0]), dim(p.shear_centre[1]))), "from the centroid (Trefftz; finite elements)".into()),
            (n("As2").into(), fe(pu.show(p.as2, 2)), format!("shear area along {a2} (finite elements, ν = 0)")),
            (n("As3").into(), fe(pu.show(p.as3, 2)), format!("shear area along {a3}")),
        ];
        egui::Grid::new("sd_props").num_columns(2).striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
            for (name, value, tip) in rows {
                ui.label(name).on_hover_text(tip);
                ui.monospace(value);
                ui.end_row();
            }
        });
        if let (true, Some(fe)) = (fe_current, p.fe) {
            ui.weak(format!(
                "Finite elements: {} six-node triangles; J changed by {:.3} % in the last refinement.",
                fe.elements,
                100.0 * fe.j_change
            ));
        }
        if p.i23 != 0.0 {
            ui.weak(format!(
                "The principal axes are turned by {:.2}° from the local axes: the analysis bends members about the principal \
                 axes and reports forces in the local axes.",
                p.principal_angle
            ));
        }
        if self.draft.as_ref().and_then(designed).is_some_and(|d| d.as_standard_shape().is_none()) {
            ui.weak("Steel and concrete design do not check Section Designer sections (unless the section is one standard shape).");
        }
    }
}

/// Names of the principal axes 2' and 3' (EN / RFEM: v and u).
fn principal_names(naming: AxisNaming) -> (&'static str, &'static str) {
    if naming == AxisNaming::Sap { ("2'", "3'") } else { ("v", "u") }
}

fn bounds2(points: &[[f64; 2]]) -> ([f64; 2], [f64; 2]) {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in points {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    if lo[0].is_finite() { (lo, hi) } else { ([0.0; 2], [0.0; 2]) }
}
