//! Edit › Edit areas › Add opening to selected areas… window: a rectangle
//! or a circle placed in each selected area.

use super::*;
use keystone_session::OpeningShape;
use std::collections::BTreeSet;

/// Add an opening of a given shape to each selected area, at its centroid
/// moved by an offset along the area's in-plane axes.
pub struct AddOpeningDialog {
    pub open: bool,
    circle: bool,
    width: f64,
    height: f64,
    diameter: f64,
    sides: u32,
    offset: [f64; 2],
}

impl Default for AddOpeningDialog {
    fn default() -> Self {
        Self { open: false, circle: false, width: 1.0, height: 1.0, diameter: 1.0, sides: 16, offset: [0.0, 0.0] }
    }
}

impl AddOpeningDialog {
    pub fn open(&mut self) {
        self.open = true;
    }

    pub fn shape(&self) -> OpeningShape {
        if self.circle {
            OpeningShape::Circle { diameter: self.diameter, sides: self.sides }
        } else {
            OpeningShape::Rectangle { width: self.width, height: self.height }
        }
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let areas: BTreeSet<AreaId> = state.selection.areas.iter().copied().collect();
        let units = state.units();
        let mut open = true;
        let mut apply = false;
        crate::util::dialog(ctx, "Add opening").open(&mut open).default_width(380.0).show(ctx, |ui| {
            ui.label(format!("An opening in each selected area ({}), centred on the area.", areas.len()));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.circle, false, "Rectangle");
                ui.radio_value(&mut self.circle, true, "Circle");
            });
            egui::Grid::new("add_opening_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                if self.circle {
                    widgets::quantity_row(ui, "Diameter", &mut self.diameter, Quantity::Length, &units);
                    ui.label("Sides");
                    ui.add(egui::DragValue::new(&mut self.sides).range(3..=256));
                    ui.end_row();
                } else {
                    widgets::quantity_row(ui, "Width (local 1)", &mut self.width, Quantity::Length, &units);
                    widgets::quantity_row(ui, "Height (local 2)", &mut self.height, Quantity::Length, &units);
                }
                widgets::quantity_row(ui, "Offset along 1", &mut self.offset[0], Quantity::Length, &units);
                widgets::quantity_row(ui, "Offset along 2", &mut self.offset[1], Quantity::Length, &units);
            });
            ui.label(
                RichText::new(
                    "Local 1 is global X projected on the area (Y for walls normal to X), local 2 is at right angles in the area. \
                     The opening cuts every area it overlaps; areas without a mesh get the automatic mesh.",
                )
                .small()
                .weak(),
            );
            match widgets::action_footer(ui, areas.is_empty().then_some("Select areas first")) {
                Some(widgets::Footer::Ok) => {
                    apply = true;
                    self.open = false;
                }
                Some(widgets::Footer::Apply) => apply = true,
                Some(widgets::Footer::Cancel) => self.open = false,
                None => {}
            }
        });
        if apply {
            let r = state.session.add_opening_in_areas(&areas, self.shape(), self.offset);
            state.apply(r);
        }
        if !open {
            self.open = false;
        }
    }
}
