//! Windows for the drawing aids (guide lines, work plane), the parameters
//! window and the coordinate entry of the status bar.

use crate::drawing::{Guide, Picking, WorkPlaneMode, parallel_guide, perpendicular_guide};
use crate::state::{State, Tool, ViewPlane};
use crate::widgets;
use eframe::egui::{self, Context, RichText, Ui};
use keystone_core::{GridSystem, Quantity};

/// Open flags and form fields of the drawing aid windows.
pub struct AidWindows {
    pub guides: bool,
    pub work_plane: bool,
    pub parameters: bool,
    /// Two points of a new guide line.
    new_guide: [[f64; 3]; 2],
    /// Grid line for an offset guide: (axis, index).
    grid_line: (usize, usize),
    grid_offset: f64,
    frame_offset: f64,
    frame_distance: f64,
    /// New parameter: name and value text (may be a formula).
    param_name: String,
    param_value: String,
    param_error: Option<String>,
}

impl Default for AidWindows {
    fn default() -> Self {
        Self {
            guides: false,
            work_plane: false,
            parameters: false,
            new_guide: [[0.0; 3], [1.0, 0.0, 0.0]],
            grid_line: (0, 0),
            grid_offset: 1.0,
            frame_offset: 1.0,
            frame_distance: 0.0,
            param_name: String::new(),
            param_value: String::new(),
            param_error: None,
        }
    }
}

impl AidWindows {
    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        self.guides_window(ctx, state);
        self.work_plane_window(ctx, state);
        self.parameters_window(ctx, state);
    }

    fn guides_window(&mut self, ctx: &Context, s: &mut State) {
        if !self.guides {
            return;
        }
        let mut open = true;
        let units = s.units();
        crate::util::dialog(ctx, "Guide lines").open(&mut open).default_width(420.0).show(ctx, |ui| {
            ui.label(RichText::new("Construction lines for drawing: shown dashed, snapped to (points on them and their crossings). They are not saved in the model file.").weak().size(11.5));
            ui.separator();
            if s.aids.guides.is_empty() {
                ui.label("No guide lines yet.");
            } else {
                let mut delete = None;
                egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                    egui::Grid::new("guide_list").num_columns(8).striped(true).show(ui, |ui| {
                        ui.label("");
                        for h in ["X1", "Y1", "Z1", "X2", "Y2", "Z2"] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.label("");
                        ui.end_row();
                        for (k, g) in s.aids.guides.iter_mut().enumerate() {
                            ui.label(format!("{}", k + 1));
                            for p in [&mut g.a, &mut g.b] {
                                for v in p.iter_mut() {
                                    widgets::quantity(ui, v, Quantity::Length, &units);
                                }
                            }
                            if ui.small_button("Delete").on_hover_text(format!("Delete guide line {}", k + 1)).clicked() {
                                delete = Some(k);
                            }
                            ui.end_row();
                        }
                    });
                });
                if let Some(k) = delete {
                    s.aids.guides.remove(k);
                }
                if ui.button("Delete all guide lines").clicked() {
                    s.aids.guides.clear();
                }
            }
            ui.separator();
            ui.label(RichText::new("Through two points").strong());
            egui::Grid::new("guide_points").num_columns(4).show(ui, |ui| {
                for (k, p) in self.new_guide.iter_mut().enumerate() {
                    ui.label(format!("Point {}", k + 1));
                    for v in p.iter_mut() {
                        widgets::quantity(ui, v, Quantity::Length, &units);
                    }
                    ui.end_row();
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Add guide line").clicked() {
                    let [a, b] = self.new_guide;
                    if keystone_core::distance(a, b) > 1e-9 {
                        s.aids.guides.push(Guide { a, b });
                    } else {
                        s.status = "The two points of a guide line must differ".into();
                    }
                }
                if ui.button("Pick two points…").on_hover_text("Click two points in a model window (snaps apply); Esc or right-click cancels").clicked() {
                    s.aids.picking = Some(Picking::Guide(Vec::new()));
                    s.status = "Guide line: pick the first point".into();
                }
            });
            ui.separator();
            ui.label(RichText::new("Offset of a grid line").strong());
            self.grid_offset_row(ui, s);
            ui.separator();
            ui.label(RichText::new("From the selected frame").strong());
            let frame = (s.selection.frames.len() == 1).then(|| *s.selection.frames.iter().next().unwrap());
            egui::Grid::new("guide_frame").num_columns(3).show(ui, |ui| {
                ui.label("Parallel at offset");
                widgets::quantity(ui, &mut self.frame_offset, Quantity::Length, &units);
                if ui.add_enabled(frame.is_some(), egui::Button::new("Add parallel")).on_disabled_hover_text("Select one frame").clicked() {
                    if let Some(f) = frame {
                        let (a, b) = s.model.frame_endpoints(f);
                        if let Some(g) = parallel_guide(s, a, b, self.frame_offset) {
                            s.aids.guides.push(g);
                        }
                    }
                }
                ui.end_row();
                ui.label("Perpendicular at distance from end I");
                widgets::quantity(ui, &mut self.frame_distance, Quantity::Length, &units);
                if ui.add_enabled(frame.is_some(), egui::Button::new("Add perpendicular")).on_disabled_hover_text("Select one frame").clicked() {
                    if let Some(f) = frame {
                        let (a, b) = s.model.frame_endpoints(f);
                        if let Some(g) = perpendicular_guide(s, a, b, self.frame_distance) {
                            s.aids.guides.push(g);
                        }
                    }
                }
                ui.end_row();
            });
        });
        self.guides = open;
    }

    fn grid_offset_row(&mut self, ui: &mut Ui, s: &mut State) {
        let grid = s.model.grid.clone();
        let units = s.units();
        let plane_axis = s.view.coordinate(&grid).map_or(2, |(a, _)| a);
        let g = &grid;
        let lines: Vec<(usize, usize, String)> = [0usize, 1, 2]
            .into_iter()
            .filter(|&a| a != plane_axis)
            .flat_map(|a| {
                let values = [&grid.x, &grid.y, &grid.z][a];
                values.iter().enumerate().map(move |(k, v)| (a, k, grid_line_name(g, a, k, *v, &units)))
            })
            .collect();
        if lines.is_empty() {
            ui.label("The current view has no grid lines.");
            return;
        }
        if !lines.iter().any(|(a, k, _)| (*a, *k) == self.grid_line) {
            self.grid_line = (lines[0].0, lines[0].1);
        }
        let current = lines.iter().find(|(a, k, _)| (*a, *k) == self.grid_line).map(|l| l.2.clone()).unwrap_or_default();
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("guide_grid_line").selected_text(current).show_ui(ui, |ui| {
                for (a, k, name) in &lines {
                    ui.selectable_value(&mut self.grid_line, (*a, *k), name);
                }
            });
            ui.label("offset");
            widgets::quantity(ui, &mut self.grid_offset, Quantity::Length, &units);
            if ui.button("Add offset guide").clicked() {
                let (a, k) = self.grid_line;
                let value = [&grid.x, &grid.y, &grid.z][a][k];
                let level = match s.aids.work_plane {
                    WorkPlaneMode::XY(z) => z,
                    _ => grid.z.first().copied().unwrap_or(0.0),
                };
                if let Some(g) = crate::drawing::grid_offset_guide(s, a, value, self.grid_offset, level) {
                    s.aids.guides.push(g);
                }
            }
        });
    }

    fn work_plane_window(&mut self, ctx: &Context, s: &mut State) {
        if !self.work_plane {
            return;
        }
        let mut open = true;
        let units = s.units();
        let grid = s.model.grid.clone();
        let first = |v: &Vec<f64>| v.first().copied().unwrap_or(0.0);
        crate::util::dialog(ctx, "Work plane").open(&mut open).default_width(340.0).show(ctx, |ui| {
            ui.label(RichText::new("Plane on which points are placed in 3D windows when nothing is snapped. Plan and elevation windows always use their own plane.").weak().size(11.5));
            ui.separator();
            let wp = &mut s.aids.work_plane;
            let mode = match wp {
                WorkPlaneMode::Auto => 0,
                WorkPlaneMode::XY(_) => 1,
                WorkPlaneMode::XZ(_) => 2,
                WorkPlaneMode::YZ(_) => 3,
                WorkPlaneMode::Points(_) => 4,
            };
            if ui.radio(mode == 0, "Automatic: grid level under the pointer").on_hover_text("While drawing, the level of the previous point").clicked() {
                *wp = WorkPlaneMode::Auto;
            }
            for (k, (label, axis)) in [("XY plane at Z", 2usize), ("XZ plane at Y", 1), ("YZ plane at X", 0)].into_iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui.radio(mode == k + 1, label).clicked() && mode != k + 1 {
                        let v = first([&grid.x, &grid.y, &grid.z][axis]);
                        *wp = [WorkPlaneMode::XY(v), WorkPlaneMode::XZ(v), WorkPlaneMode::YZ(v)][k];
                    }
                    if let (WorkPlaneMode::XY(v), 1) | (WorkPlaneMode::XZ(v), 2) | (WorkPlaneMode::YZ(v), 3) = (&mut *wp, k + 1) {
                        widgets::quantity(ui, v, Quantity::Length, &units);
                        let levels = [&grid.x, &grid.y, &grid.z][axis];
                        if !levels.is_empty() {
                            egui::ComboBox::from_id_salt(("wp_level", k)).selected_text("Grid").width(60.0).show_ui(ui, |ui| {
                                for (i, l) in levels.iter().enumerate() {
                                    if ui.selectable_label((*v - l).abs() < 1e-9, grid_line_name(&grid, axis, i, *l, &units)).clicked() {
                                        *v = *l;
                                    }
                                }
                            });
                        }
                    }
                });
            }
            ui.horizontal(|ui| {
                let radio = ui.radio(mode == 4, "Through 3 points").clicked() && mode != 4;
                if ui.button("Pick 3 points…").on_hover_text("Click three points in a model window (snaps apply); Esc or right-click cancels").clicked() || radio {
                    s.aids.picking = Some(Picking::WorkPlane(Vec::new()));
                    s.status = "Work plane: pick point 1 of 3".into();
                }
            });
            if let WorkPlaneMode::Points(p) = s.aids.work_plane {
                let f = |v: f64| crate::util::fmt_num(units.to_display(Quantity::Length, v));
                for q in p {
                    ui.label(RichText::new(format!("    ({}, {}, {})", f(q[0]), f(q[1]), f(q[2]))).monospace().size(11.0));
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.checkbox(&mut s.aids.round, "Round free points to");
                ui.add_enabled_ui(s.aids.round, |ui| widgets::quantity(ui, &mut s.aids.increment, Quantity::Length, &units));
            });
            s.aids.increment = s.aids.increment.max(1e-6);
            ui.checkbox(&mut s.aids.show_work_plane, "Show the work plane in the 3D window while drawing");
        });
        self.work_plane = open;
    }

    fn parameters_window(&mut self, ctx: &Context, s: &mut State) {
        if !self.parameters {
            return;
        }
        let mut open = true;
        crate::util::dialog(ctx, "Parameters").open(&mut open).default_width(320.0).show(ctx, |ui| {
            ui.label(RichText::new("Named numbers for any numeric field, e.g. span/2 + 0.3. A formula is evaluated in the units the field shows. Saved with the model.").weak().size(11.5));
            ui.separator();
            if s.model.parameters.is_empty() {
                ui.label("No parameters yet.");
            } else {
                let mut change = None;
                let mut delete = None;
                egui::Grid::new("parameter_list").num_columns(3).striped(true).show(ui, |ui| {
                    for (name, value) in &s.model.parameters {
                        ui.label(RichText::new(name).monospace());
                        let mut v = *value;
                        let speed = (v.abs() * 0.01).max(1e-3);
                        if widgets::formula_value(ui, &mut v, "", speed).changed() && v != *value {
                            change = Some((name.clone(), v));
                        }
                        if ui.small_button("Delete").on_hover_text(format!("Delete parameter {name}")).clicked() {
                            delete = Some(name.clone());
                        }
                        ui.end_row();
                    }
                });
                if let Some((name, v)) = change {
                    s.edit(&format!("Changed parameter {name}"), |m| {
                        m.parameters.insert(name.clone(), v);
                    });
                }
                if let Some(name) = delete {
                    s.edit(&format!("Deleted parameter {name}"), |m| {
                        m.parameters.remove(&name);
                    });
                }
            }
            ui.separator();
            ui.label(RichText::new("New parameter").strong());
            let mut add = false;
            egui::Grid::new("new_parameter").num_columns(3).show(ui, |ui| {
                let l = ui.label("Name");
                ui.add_sized([140.0, 20.0], egui::TextEdit::singleline(&mut self.param_name).hint_text("e.g. span")).labelled_by(l.id);
                ui.end_row();
                let l = ui.label("Value");
                let r = ui.add_sized([140.0, 20.0], egui::TextEdit::singleline(&mut self.param_value).hint_text("number or formula")).labelled_by(l.id);
                add = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                add |= ui.button("Add").clicked();
                ui.end_row();
            });
            if add {
                self.add_parameter(s);
            }
            if let Some(e) = &self.param_error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
        });
        self.parameters = open;
    }

    fn add_parameter(&mut self, s: &mut State) {
        let name = self.param_name.trim().to_string();
        let result = crate::drawing::expr::check_name(&name).and_then(|_| crate::drawing::expr::eval(&self.param_value, &s.model.parameters));
        match result {
            Ok(v) => {
                let verb = if s.model.parameters.contains_key(&name) { "Changed" } else { "Added" };
                s.edit(&format!("{verb} parameter {name}"), |m| {
                    m.parameters.insert(name.clone(), v);
                });
                self.param_name.clear();
                self.param_value.clear();
                self.param_error = None;
            }
            Err(e) => self.param_error = Some(e),
        }
    }
}

/// "Grid line B (X = 6 m)" / "Level Z2 (Z = 3.5 m)", with the grid's labels.
fn grid_line_name(grid: &GridSystem, axis: usize, k: usize, value: f64, units: &keystone_core::UnitSystem) -> String {
    let v = crate::util::fmt_num(units.to_display(Quantity::Length, value));
    let len = units.length.label();
    let label = grid.label(axis, k);
    match axis {
        0 => format!("Grid line {label} (X = {v} {len})"),
        1 => format!("Grid line {label} (Y = {v} {len})"),
        _ => format!("Level {label} (Z = {v} {len})"),
    }
}

/// Coordinate entry in the status bar while a drawing tool is active:
/// `x, y, z` or `@dx, dy, dz` (formulas allowed), Enter places the point.
pub fn command_bar(ui: &mut Ui, s: &mut State) {
    let drawing = matches!(s.tool, Tool::DrawFrame | Tool::DrawJoint | Tool::DrawArea | Tool::DrawOpening)
        || (s.tool == Tool::DrawLoadArea && !s.floor.cells)
        || s.aids.picking.is_some();
    if !drawing {
        return;
    }
    let csys = (s.aids.csys > 0).then(|| s.model.grid.get(s.aids.csys)).flatten();
    let xyz = match &csys {
        Some(d) if d.kind == keystone_core::GridKind::Cylindrical => format!("r, θ (°), z in grid system {}", d.name),
        Some(d) => format!("x, y, z in grid system {}", d.name),
        None => "x, y, z".to_string(),
    };
    let hint = if s.view == ViewPlane::ThreeD { format!("{xyz}  or  @dx, dy, dz") } else { format!("{xyz}  or  @dx, dy, dz  (or 2 values in the view plane)") };
    let r = ui.add(egui::TextEdit::singleline(&mut s.aids.command).hint_text("x, y, z  or  @dx, dy, dz").desired_width(170.0).font(egui::TextStyle::Monospace));
    let r = r.on_hover_text(format!("Point entry: {hint}, in {} (formulas and parameters allowed); Enter places the point", s.units().length.label()));
    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        match crate::drawing::parse_point(s, &s.aids.command) {
            Ok(p) => {
                crate::drawing::place_point(s, p);
                s.aids.command.clear();
            }
            Err(e) => s.status = format!("Point entry: {e}"),
        }
        r.request_focus();
    }
    let l = ui.label("Point");
    r.labelled_by(l.id);
    ui.separator();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameters_are_saved_with_the_model_and_undoable() {
        let mut s = State::new(keystone_core::templates::portal_frame_2d(1, 6.0, 1, 3.5));
        let mut w = AidWindows { param_name: "span".into(), param_value: "2 * 3".into(), ..Default::default() };
        w.add_parameter(&mut s);
        assert_eq!(s.model.parameters.get("span"), Some(&6.0));
        w.param_name = "half".into();
        w.param_value = "span / 2".into();
        w.add_parameter(&mut s);
        assert_eq!(s.model.parameters.get("half"), Some(&3.0));
        w.param_name = "cos".into();
        w.param_value = "1".into();
        w.add_parameter(&mut s);
        assert!(w.param_error.is_some());
        assert_eq!(s.model.parameters.len(), 2);
        let text = keystone_io::to_string(&s.model).unwrap();
        let back = keystone_io::from_str(&text).unwrap();
        assert_eq!(back.parameters, s.model.parameters);
        // Files written before parameters existed still load.
        let old = keystone_io::from_str(&text.replace("\"parameters\"", "\"_parameters\"")).unwrap();
        assert!(old.parameters.is_empty());
        s.undo();
        assert_eq!(s.model.parameters.len(), 1);
    }
}
