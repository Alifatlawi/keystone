//! Define › Grid window.

use super::*;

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

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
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
