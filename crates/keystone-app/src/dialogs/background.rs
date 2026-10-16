//! View › Background layers…: DXF drawings behind the model (see `background`).
//!
//! The window edits a working copy of all layers: Import DXF… adds one,
//! the list selects, the right side edits units, plane and level, base
//! point, model point, rotation and scale, contrast, snapping and the DXF
//! layers (visibility, own colour). OK / Cancel / Apply as every window;
//! the layers live in the model file's workspace, so applying is an unsaved
//! change of the model (not an undo step, like guide lines).

use super::*;
use crate::background::{BackgroundLayer, BgPlane, DrawingUnit};
use keystone_io::import::dxf;
use std::path::Path;

#[derive(Default)]
pub struct BackgroundDialog {
    pub open: bool,
    draft: Vec<BackgroundLayer>,
    loaded: bool,
    selected: Option<usize>,
    /// The last import: its report, or why it failed.
    message: Option<Result<String, String>>,
    unsaved: widgets::Unsaved<()>,
}

/// The plane a new layer goes in: the active plan or elevation, else the lowest level.
pub(crate) fn default_plane(state: &State) -> BgPlane {
    let grid = &state.model.grid;
    match state.view.coordinate(grid) {
        Some((2, z)) => BgPlane::Plan { z, all_plans: false },
        Some((1, y)) => BgPlane::ElevationXz { y },
        Some((0, x)) => BgPlane::ElevationYz { x },
        _ => BgPlane::Plan { z: grid.z.first().copied().unwrap_or(0.0), all_plans: false },
    }
}

impl BackgroundDialog {
    pub fn open(&mut self, state: &State) {
        self.open = true;
        self.loaded = false;
        self.message = None;
        if self.selected.is_none() && !state.backgrounds.is_empty() {
            self.selected = Some(0);
        }
    }

    fn load(&mut self, state: &State) {
        if !self.loaded {
            self.draft = state.backgrounds.layers().to_vec();
            self.loaded = true;
            self.selected = self.selected.filter(|&k| k < self.draft.len()).or((!self.draft.is_empty()).then_some(0));
        }
    }

    fn dirty(&self, state: &State) -> bool {
        self.loaded && self.draft.as_slice() != state.backgrounds.layers()
    }

    fn close(&mut self) {
        self.open = false;
        self.loaded = false;
        self.unsaved.clear();
    }

    fn error(&self) -> Option<String> {
        for l in &self.draft {
            let p = &l.placement;
            if l.name.trim().is_empty() {
                return Some("Every background layer needs a name".into());
            }
            if !(p.scale > 0.0 && p.scale.is_finite()) {
                return Some(format!("'{}': the scale must be positive", l.name));
            }
            if ![p.rotation, p.base[0], p.base[1], p.insert[0], p.insert[1], p.plane.axis_level().1].iter().all(|v| v.is_finite()) {
                return Some(format!("'{}': a value is not a number", l.name));
            }
        }
        None
    }

    /// Applies the working copy; false when it cannot be.
    pub(crate) fn apply(&mut self, state: &mut State) -> bool {
        if let Some(e) = self.error() {
            state.status = e;
            return false;
        }
        if self.dirty(state) {
            state.backgrounds.set(self.draft.clone());
            state.status = format!("{} background layer(s)", self.draft.len());
        }
        true
    }

    /// Reads a DXF file into a new layer of the working copy (selected).
    pub(crate) fn import_path(&mut self, state: &State, path: &Path) {
        self.load(state);
        match dxf::read_dxf_file(path) {
            Ok(import) => {
                let name = path.file_stem().map_or_else(|| "Drawing".to_string(), |s| s.to_string_lossy().to_string());
                let name = (1..).map(|n| if n == 1 { name.clone() } else { format!("{name} ({n})") }).find(|c| self.draft.iter().all(|l| &l.name != c)).unwrap_or(name);
                let empty = import.drawing.entities.is_empty();
                let (layer, report) = BackgroundLayer::from_import(&name, &path.display().to_string(), import, default_plane(state));
                self.draft.push(layer);
                self.selected = Some(self.draft.len() - 1);
                self.message = Some(if empty { Err(format!("'{name}' has nothing Keystone can draw: {report}")) } else { Ok(format!("'{name}': {report}")) });
            }
            Err(e) => self.message = Some(Err(format!("{}: {e}", path.file_name().map_or_else(String::new, |f| f.to_string_lossy().to_string())))),
        }
    }

    fn prompt(&mut self, ui: &mut Ui, state: &mut State) {
        match self.unsaved.prompt(ui, "Background layers") {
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
        self.load(state);
        let mut open = true;
        let mut footer = None;
        crate::util::dialog(ctx, "Background layers").open(&mut open).default_width(680.0).show(ctx, |ui| {
            self.prompt(ui, state);
            widgets::window_body(ui, |ui| self.body(ui, state));
            let error = self.error();
            footer = widgets::edit_footer(ui, self.dirty(state), error.as_deref());
        });
        self.finish(footer, open, state);
    }

    fn body(&mut self, ui: &mut Ui, state: &State) {
        ui.label(
            RichText::new("Architectural plans (ASCII DXF) drawn faintly behind the model, to trace columns, walls and beams by snapping to them. DWG drawings: export them as DXF in the CAD program first.")
                .weak(),
        );
        ui.horizontal(|ui| {
            if ui.button("Import DXF…").on_hover_text("Read a DXF drawing as a new background layer").clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("DXF drawing", &["dxf", "DXF"]).add_filter("All files", &["*"]).pick_file() {
                    self.import_path(state, &path);
                }
            }
            if let Some(k) = self.selected.filter(|&k| k < self.draft.len()) {
                if ui.button("Delete").on_hover_text("Remove this background layer (the DXF file is not touched)").clicked() {
                    self.draft.remove(k);
                    self.selected = (!self.draft.is_empty()).then(|| k.min(self.draft.len() - 1));
                }
            }
        });
        match &self.message {
            Some(Ok(m)) => {
                ui.label(RichText::new(m).small());
            }
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            None => {}
        }
        ui.separator();
        if self.draft.is_empty() {
            ui.weak("No background layers yet.");
            return;
        }
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(170.0);
                for (k, l) in self.draft.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut l.visible, "").on_hover_text("Shown");
                        if ui.selectable_label(self.selected == Some(k), &l.name).clicked() {
                            self.selected = Some(k);
                        }
                    });
                }
            });
            ui.separator();
            if let Some(l) = self.selected.and_then(|k| self.draft.get_mut(k)) {
                ui.vertical(|ui| layer_editor(ui, l, state));
            }
        });
    }
}

fn plane_name(p: &BgPlane) -> &'static str {
    match p {
        BgPlane::Plan { .. } => "Plan (horizontal)",
        BgPlane::ElevationXz { .. } => "Elevation in XZ (vertical, along X)",
        BgPlane::ElevationYz { .. } => "Elevation in YZ (vertical, along Y)",
    }
}

fn layer_editor(ui: &mut Ui, l: &mut BackgroundLayer, state: &State) {
    let units = state.units();
    let len = Quantity::Length;
    egui::Grid::new("bg_general").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
        ui.label("Name");
        ui.add(egui::TextEdit::singleline(&mut l.name).desired_width(220.0));
        ui.end_row();
        ui.label("File");
        ui.label(RichText::new(if l.source.is_empty() { "–" } else { &l.source }).weak().small());
        ui.end_row();
        ui.label("Show");
        ui.horizontal(|ui| {
            ui.checkbox(&mut l.visible, "Visible");
            ui.checkbox(&mut l.in_3d, "In 3D windows");
            ui.checkbox(&mut l.show_text, "Text");
        });
        ui.end_row();
        ui.label("Snap");
        ui.checkbox(&mut l.snap, "End points, midpoints, centres and crossings")
            .on_hover_text("Drawing tools snap to this drawing (also Draw › Snap to › Background layers)");
        ui.end_row();
        ui.label("Contrast");
        ui.add(egui::Slider::new(&mut l.contrast, 0.15..=1.0).show_value(false)).on_hover_text("Faint (left) to full colour (right)");
        ui.end_row();
    });
    ui.add_space(4.0);
    ui.strong("Units and placement");
    let p = &mut l.placement;
    egui::Grid::new("bg_place").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
        ui.label("Drawing unit");
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("bg_unit").selected_text(p.unit.label()).show_ui(ui, |ui| {
                for u in DrawingUnit::ALL {
                    ui.selectable_value(&mut p.unit, u, u.label());
                }
            });
            let from = match DrawingUnit::from_insunits(l.drawing.insunits) {
                Some(u) => format!("the file says {}", u.label()),
                None if l.drawing.insunits == 0 => "the file gives no unit".into(),
                None => format!("the file says {}", dxf::insunits_name(l.drawing.insunits)),
            };
            ui.weak(from);
        });
        ui.end_row();
        ui.label("Size in the model");
        match l.drawing.bounds() {
            Some((lo, hi)) => {
                let f = p.factor();
                ui.label(format!(
                    "{} × {}",
                    units.format_with_unit(len, (hi[0] - lo[0]) * f),
                    units.format_with_unit(len, (hi[1] - lo[1]) * f)
                ))
                .on_hover_text("Check this against the plan's known dimensions; a wrong unit makes it 1000 times too big or small");
            }
            None => {
                ui.weak("empty drawing");
            }
        }
        ui.end_row();
        ui.label("Plane");
        let (_, level) = p.plane.axis_level();
        egui::ComboBox::from_id_salt("bg_plane").selected_text(plane_name(&p.plane)).width(240.0).show_ui(ui, |ui| {
            for c in [BgPlane::Plan { z: level, all_plans: false }, BgPlane::ElevationXz { y: level }, BgPlane::ElevationYz { x: level }] {
                if ui.selectable_label(std::mem::discriminant(&c) == std::mem::discriminant(&p.plane), plane_name(&c)).clicked() {
                    p.plane = c;
                }
            }
        });
        ui.end_row();
        match &mut p.plane {
            BgPlane::Plan { z, all_plans } => {
                ui.label("Level Z");
                ui.horizontal(|ui| {
                    widgets::quantity(ui, z, len, &units);
                    if !state.model.storeys.is_empty() {
                        let current = state.model.storeys.values().find(|s| (s.elevation - *z).abs() < 1e-9).map(|s| s.name.clone());
                        egui::ComboBox::from_id_salt("bg_storey").selected_text(current.unwrap_or_else(|| "at storey…".into())).show_ui(ui, |ui| {
                            for s in state.model.storeys.values() {
                                if ui.selectable_label((s.elevation - *z).abs() < 1e-9, &s.name).clicked() {
                                    *z = s.elevation;
                                }
                            }
                        });
                    }
                });
                ui.end_row();
                ui.label("");
                ui.checkbox(all_plans, "Show in every plan").on_hover_text("A typical floor plan: shown and snapped to in the plan of every level");
                ui.end_row();
            }
            BgPlane::ElevationXz { y } => {
                ui.label("At Y");
                widgets::quantity(ui, y, len, &units);
                ui.end_row();
            }
            BgPlane::ElevationYz { x } => {
                ui.label("At X");
                widgets::quantity(ui, x, len, &units);
                ui.end_row();
            }
        }
        ui.label("Drawing base point");
        ui.horizontal(|ui| {
            let unit = p.unit.label();
            widgets::formula_value(ui, &mut p.base[0], unit, 1.0);
            widgets::formula_value(ui, &mut p.base[1], unit, 1.0);
            if let Some((lo, hi)) = l.drawing.bounds() {
                ui.menu_button("Set…", |ui| {
                    if ui.button("Drawing origin (0, 0)").clicked() {
                        p.base = [0.0, 0.0];
                        ui.close();
                    }
                    if ui.button("Lower-left corner").clicked() {
                        p.base = lo;
                        ui.close();
                    }
                    if ui.button("Centre").clicked() {
                        p.base = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
                        ui.close();
                    }
                });
            }
        })
        .response
        .on_hover_text("This point of the drawing (in drawing units) is placed on the model point below, e.g. the intersection of grid lines A and 1");
        ui.end_row();
        let (u, v) = match p.plane {
            BgPlane::Plan { .. } => ("X", "Y"),
            BgPlane::ElevationXz { .. } => ("X", "Z"),
            BgPlane::ElevationYz { .. } => ("Y", "Z"),
        };
        ui.label(format!("Model point {u}, {v}"));
        ui.horizontal(|ui| {
            widgets::quantity(ui, &mut p.insert[0], len, &units);
            widgets::quantity(ui, &mut p.insert[1], len, &units);
        });
        ui.end_row();
        ui.label("Rotation");
        widgets::formula_value(ui, &mut p.rotation, "°", 0.5).on_hover_text("Counter-clockwise, about the base point");
        ui.end_row();
        ui.label("Scale");
        widgets::formula_value(ui, &mut p.scale, "", 0.01).on_hover_text("1 for a drawing in true size; e.g. 100 for a drawing scaled 1:100 on paper");
        ui.end_row();
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.strong(format!("DXF layers ({})", l.layers.len()));
        if ui.small_button("Show all").clicked() {
            l.layers.iter_mut().for_each(|s| s.visible = true);
        }
        if ui.small_button("Hide all").clicked() {
            l.layers.iter_mut().for_each(|s| s.visible = false);
        }
    });
    let mut counts = vec![0usize; l.layers.len()];
    for e in &l.drawing.entities {
        if let Some(c) = counts.get_mut(e.layer as usize) {
            *c += 1;
        }
    }
    egui::ScrollArea::vertical().id_salt("bg_layers").max_height(200.0).show(ui, |ui| {
        egui::Grid::new("bg_layer_table").num_columns(4).striped(true).show(ui, |ui| {
            ui.weak("Shown");
            ui.weak("Colour");
            ui.weak("Layer");
            ui.weak("Objects");
            ui.end_row();
            for (k, s) in l.layers.iter_mut().enumerate() {
                ui.checkbox(&mut s.visible, "");
                ui.horizontal(|ui| {
                    let own = s.color;
                    let drawing = l.drawing.layers.get(k).and_then(|d| crate::background::aci_rgb(d.color)).unwrap_or([200, 200, 200]);
                    let mut c = own.unwrap_or(drawing);
                    if ui.color_edit_button_srgb(&mut c).on_hover_text("Own colour for this layer").changed() {
                        s.color = Some(c);
                    }
                    if own.is_some() && ui.small_button("Reset").on_hover_text("Back to the drawing's colour").clicked() {
                        s.color = None;
                    }
                });
                ui.label(&s.name);
                ui.label(counts[k].to_string());
                ui.end_row();
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../keystone-io/tests/fixtures/dxf/plan.dxf")
    }

    #[test]
    fn import_apply_and_cancel() {
        let mut s = State::new(keystone_core::templates::slab_building(2, 6.0, 2, 6.0, 2, 3.5, 1));
        s.load_workspace();
        s.view = crate::state::ViewPlane::Plan(1);
        let mut d = BackgroundDialog::default();
        d.open(&s);
        d.import_path(&s, &fixture());
        assert!(matches!(&d.message, Some(Ok(m)) if m.starts_with("'plan'")), "{:?}", d.message);
        assert_eq!(d.draft.len(), 1);
        let l = &d.draft[0];
        assert_eq!(l.placement.unit, DrawingUnit::Mm);
        assert_eq!(l.placement.plane, BgPlane::Plan { z: 3.5, all_plans: false });
        assert!(d.dirty(&s));
        // Nothing reaches the model before Apply.
        assert!(s.backgrounds.is_empty());
        assert!(d.apply(&mut s));
        assert_eq!(s.backgrounds.layers().len(), 1);
        assert!(!d.dirty(&s));
        // A second import of the same file gets its own name.
        d.import_path(&s, &fixture());
        assert_eq!(d.draft[1].name, "plan (2)");
        // A bad scale blocks Apply.
        d.draft[1].placement.scale = 0.0;
        assert!(d.error().is_some());
        assert!(!d.apply(&mut s));
        assert_eq!(s.backgrounds.layers().len(), 1);
        // A file that is not DXF gives a message and adds nothing.
        let dir = std::env::temp_dir().join(format!("keystone-bg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dwg = dir.join("plan.dwg");
        std::fs::write(&dwg, b"AC1027\0\0\0\0").unwrap();
        d.draft.pop();
        d.import_path(&s, &dwg);
        assert!(matches!(&d.message, Some(Err(e)) if e.contains("DWG") && e.contains("DXF")), "{:?}", d.message);
        assert_eq!(d.draft.len(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn default_planes() {
        let mut s = State::new(keystone_core::templates::slab_building(2, 6.0, 2, 6.0, 2, 3.5, 1));
        assert_eq!(default_plane(&s), BgPlane::Plan { z: 0.0, all_plans: false });
        s.view = crate::state::ViewPlane::ElevationXZ(1);
        assert_eq!(default_plane(&s), BgPlane::ElevationXz { y: 6.0 });
        s.view = crate::state::ViewPlane::ElevationYZ(2);
        assert_eq!(default_plane(&s), BgPlane::ElevationYz { x: 12.0 });
    }
}
