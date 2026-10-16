//! The floor stack input shared by File › New model and Define › Storeys:
//! basements, a ground storey, typical storeys and a top storey (or a list
//! of heights such as "4.5, 6x3.2, 3"), the level names and a live preview
//! of the elevation stack.

use super::*;
use keystone_core::model::storeys::stack::{self, FloorStack};

/// How the storey heights are entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackMode {
    /// Basements, ground storey, typical storeys, top storey.
    Typical,
    /// A list of heights from the bottom up.
    List,
}

/// The inputs of a floor stack (lengths in SI; the list in display units).
#[derive(Debug, Clone, PartialEq)]
pub struct FloorStackInput {
    pub mode: StackMode,
    /// Elevation of the ground level, m.
    pub ground: f64,
    pub basements: usize,
    pub basement_height: f64,
    pub ground_height: f64,
    pub typical: usize,
    pub typical_height: f64,
    /// A different top storey.
    pub top: bool,
    pub top_height: f64,
    /// Heights from the bottom up, display units ([`stack::parse_heights`]).
    pub list: String,
    /// How many of the listed storeys lie below the ground.
    pub list_basements: usize,
    /// Names of the levels from the base up, as last shown; `custom[k]`
    /// marks the ones the user typed (kept when the stack changes).
    pub names: Vec<String>,
    custom: Vec<bool>,
}

impl FloorStackInput {
    /// `stories` storeys of `height` (the ground storey too): the old "Stories × Story height".
    pub fn uniform(stories: usize, height: f64) -> Self {
        Self {
            mode: StackMode::Typical,
            ground: 0.0,
            basements: 0,
            basement_height: 3.0,
            ground_height: height,
            typical: stories.saturating_sub(1),
            typical_height: height,
            top: false,
            top_height: height,
            list: String::new(),
            list_basements: 0,
            names: Vec::new(),
            custom: Vec::new(),
        }
    }

    /// The stack the inputs describe.
    pub fn stack(&self, units: &UnitSystem) -> Result<FloorStack, String> {
        match self.mode {
            StackMode::Typical => {
                for (h, what) in [(self.ground_height, "ground storey"), (self.typical_height, "typical storeys"), (self.basement_height, "basements"), (self.top_height, "top storey")] {
                    if !(h > 0.0 && h.is_finite()) {
                        return Err(format!("The height of the {what} must be positive"));
                    }
                }
                Ok(FloorStack::typical(
                    self.ground,
                    self.basements,
                    self.basement_height,
                    self.ground_height,
                    self.typical,
                    self.typical_height,
                    self.top.then_some(self.top_height),
                ))
            }
            StackMode::List => {
                let heights: Vec<f64> = stack::parse_heights(&self.list)?.into_iter().map(|h| units.from_display(Quantity::Length, h)).collect();
                if heights.is_empty() {
                    return Err("Enter at least one storey height".into());
                }
                if self.list_basements >= heights.len() {
                    return Err("At least one storey must lie above the ground".into());
                }
                let (below, above) = heights.split_at(self.list_basements);
                Ok(FloorStack { ground: self.ground, basements: below.to_vec(), above: above.to_vec() })
            }
        }
    }

    /// Brings the level names in line with `s`: default names where none was typed.
    fn sync_names(&mut self, s: &FloorStack) {
        let defaults = s.level_names();
        let n = defaults.len();
        self.custom.resize(n, false);
        self.names.resize(n, String::new());
        for k in 0..n {
            if !self.custom[k] {
                self.names[k] = defaults[k].clone();
            }
        }
    }

    /// Level names from the base up (default names for the ones not typed).
    pub fn level_names(&mut self, units: &UnitSystem) -> Vec<String> {
        if let Ok(s) = self.stack(units) {
            self.sync_names(&s);
        }
        self.names.clone()
    }

    /// Back to the default names.
    pub fn reset_names(&mut self) {
        self.custom.iter_mut().for_each(|c| *c = false);
    }

    /// The inputs (left) and the level table with the preview (right).
    /// Returns the stack, or why it cannot be built.
    pub fn ui(&mut self, ui: &mut Ui, units: &UnitSystem, id: &str) -> Result<FloorStack, String> {
        let len = units.length.label();
        ui.horizontal(|ui| {
            ui.label("Storey heights");
            ui.selectable_value(&mut self.mode, StackMode::Typical, "Typical building");
            ui.selectable_value(&mut self.mode, StackMode::List, "List of heights");
        });
        egui::Grid::new((id, "stack_inputs")).num_columns(2).show(ui, |ui| {
            ui.label("Ground level elevation");
            widgets::quantity(ui, &mut self.ground, Quantity::Length, units).on_hover_text("Basements go below this level, the ground storey starts on it");
            ui.end_row();
            match self.mode {
                StackMode::Typical => {
                    ui.label("Basements");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.basements).range(0..=20));
                        ui.label("×");
                        widgets::quantity(ui, &mut self.basement_height, Quantity::Length, units);
                    });
                    ui.end_row();
                    ui.label("Ground storey");
                    widgets::quantity(ui, &mut self.ground_height, Quantity::Length, units).on_hover_text("From the ground level up to the first floor");
                    ui.end_row();
                    ui.label("Typical storeys");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.typical).range(0..=200));
                        ui.label("×");
                        widgets::quantity(ui, &mut self.typical_height, Quantity::Length, units);
                    });
                    ui.end_row();
                    ui.checkbox(&mut self.top, "Different top storey");
                    ui.add_enabled_ui(self.top, |ui| widgets::quantity(ui, &mut self.top_height, Quantity::Length, units));
                    ui.end_row();
                }
                StackMode::List => {
                    ui.label(format!("Heights ({len})"));
                    ui.add(egui::TextEdit::singleline(&mut self.list).desired_width(190.0).hint_text("e.g. 3, 4.5, 6x3.2, 3"))
                        .on_hover_text("From the lowest storey up; 6x3.2 (or 6*3.2, 6@3.2) is six storeys of 3.2");
                    ui.end_row();
                    ui.label("Of which basements");
                    ui.add(egui::DragValue::new(&mut self.list_basements).range(0..=50)).on_hover_text("The first storeys of the list that lie below the ground level");
                    ui.end_row();
                }
            }
        });
        let result = self.stack(units);
        match &result {
            Ok(s) => {
                self.sync_names(s);
                self.levels_ui(ui, s, units, id);
            }
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
        }
        result
    }

    /// The levels from the top down (name, elevation, storey height) next to
    /// a drawing of the stack.
    fn levels_ui(&mut self, ui: &mut Ui, s: &FloorStack, units: &UnitSystem, id: &str) {
        let levels = s.levels();
        let f = |v: f64| fmt_num(units.to_display(Quantity::Length, v));
        let len = units.length.label();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{} storeys, {} levels", s.storey_count(), levels.len())).weak());
                    if self.custom.iter().any(|&c| c) && ui.small_button("Default names").clicked() {
                        self.reset_names();
                        self.sync_names(s);
                    }
                });
                egui::ScrollArea::vertical().id_salt((id, "levels")).max_height(230.0).show(ui, |ui| {
                    egui::Grid::new((id, "levels_grid")).num_columns(3).striped(true).show(ui, |ui| {
                        ui.strong("Level");
                        ui.strong(format!("Elevation ({len})"));
                        ui.strong(format!("Storey below ({len})"));
                        ui.end_row();
                        for k in (0..levels.len()).rev() {
                            if ui.add_sized([100.0, 18.0], egui::TextEdit::singleline(&mut self.names[k])).changed() {
                                self.custom[k] = true;
                            }
                            ui.label(f(levels[k]));
                            ui.label(if k == 0 { "—".to_string() } else { f(levels[k] - levels[k - 1]) });
                            ui.end_row();
                        }
                    });
                });
            });
            stack_preview(ui, &levels, &self.names, s.basements.len(), units);
        });
    }
}

/// Draws an elevation stack: one line per level with its name and
/// elevation, the ground line, basements shaded, storey heights between.
pub fn stack_preview(ui: &mut Ui, levels: &[f64], names: &[String], basements: usize, units: &UnitSystem) {
    let height = 250.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(230.0, height), egui::Sense::hover());
    if levels.len() < 2 {
        return;
    }
    let p = ui.painter_at(rect);
    let v = ui.visuals();
    let (lo, hi) = (levels[0], *levels.last().unwrap());
    let span = (hi - lo).max(1e-9);
    let top = rect.top() + 10.0;
    let bottom = rect.bottom() - 10.0;
    let y = |z: f64| bottom - ((z - lo) / span) as f32 * (bottom - top);
    let (x0, x1) = (rect.left() + 70.0, rect.right() - 62.0);
    let line = egui::Stroke::new(1.0, v.text_color());
    let weak = v.weak_text_color();
    let f = |z: f64| {
        let d = units.to_display(Quantity::Length, z);
        if d >= 0.0 { format!("+{}", fmt_num(d)) } else { fmt_num(d) }
    };
    // Basements shaded, the building outline.
    if basements > 0 {
        let g = levels[basements];
        p.rect_filled(egui::Rect::from_min_max(egui::pos2(x0, y(g)), egui::pos2(x1, y(lo))), 0.0, v.faint_bg_color.gamma_multiply(2.0));
    }
    p.line_segment([egui::pos2(x0, y(lo)), egui::pos2(x0, y(hi))], line);
    p.line_segment([egui::pos2(x1, y(lo)), egui::pos2(x1, y(hi))], line);
    // Labels only where they do not overlap.
    let mut last_label = f32::INFINITY;
    for (k, &z) in levels.iter().enumerate() {
        let yy = y(z);
        let ground = k == basements;
        let stroke = if ground { egui::Stroke::new(2.0, v.text_color()) } else { line };
        let (a, b) = if ground { (rect.left() + 64.0, rect.right() - 56.0) } else { (x0, x1) };
        p.line_segment([egui::pos2(a, yy), egui::pos2(b, yy)], stroke);
        if ground {
            for i in 0..6 {
                let x = a + i as f32 * 8.0;
                p.line_segment([egui::pos2(x, yy), egui::pos2(x - 5.0, yy + 5.0)], egui::Stroke::new(1.0, weak));
            }
        }
        // The base and the top always show.
        if last_label - yy >= 11.0 || k == levels.len() - 1 || k == 0 {
            let name = names.get(k).map(String::as_str).unwrap_or("");
            p.text(egui::pos2(x0 - 4.0, yy), egui::Align2::RIGHT_CENTER, name, egui::FontId::proportional(10.0), v.text_color());
            p.text(egui::pos2(x1 + 4.0, yy), egui::Align2::LEFT_CENTER, f(z), egui::FontId::proportional(10.0), weak);
            last_label = yy;
        }
    }
}
