//! Edit › Edit areas › Add opening to selected areas… window (a rectangle
//! or a circle placed in each selected area) and Assign › Opening loads…
//! (a pressure over the selected openings carried to their edges).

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

/// Assign › Opening loads…: a uniform pressure over each selected opening
/// (a hatch, skylight or grating), applied by the analysis as line loads on
/// the opening's edges.
pub struct OpeningLoadsDialog {
    pub open: bool,
    pattern: Option<PatternId>,
    value: f64,
    direction: usize,
    projected: bool,
    constant: bool,
}

impl Default for OpeningLoadsDialog {
    fn default() -> Self {
        Self { open: false, pattern: None, value: 1.0e3, direction: 0, projected: false, constant: false }
    }
}

impl OpeningLoadsDialog {
    pub fn open(&mut self) {
        self.open = true;
    }

    /// The load the window describes, on no opening yet (`None` without a pattern).
    pub fn load(&self, m: &Model) -> Option<keystone_core::loads::OpeningLoad> {
        let pattern = self.pattern.filter(|&p| m.patterns.contains(p)).or_else(|| m.patterns.first_id())?;
        Some(keystone_core::loads::OpeningLoad {
            pattern,
            opening: OpeningId(0),
            direction: keystone_core::loads::OPENING_LOAD_DIRECTIONS[self.direction.min(4)],
            value: self.value,
            projected: self.projected && self.direction < 4,
            distribution: if self.constant { keystone_core::loads::OpeningDistribution::Constant } else { Default::default() },
        })
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let openings: BTreeSet<OpeningId> = state.selection.openings.iter().copied().collect();
        let units = state.units();
        if self.pattern.is_none_or(|p| !state.model.patterns.contains(p)) {
            self.pattern = state.display.loads.filter(|&p| state.model.patterns.contains(p)).or_else(|| state.model.patterns.first_id());
        }
        let mut open = true;
        let mut act: Option<keystone_core::AssignMode> = None;
        crate::util::dialog(ctx, "Opening loads").open(&mut open).default_width(420.0).show(ctx, |ui| {
            let m = &state.model;
            ui.label(format!("A pressure over each selected opening ({}), carried to the opening's edges.", openings.len()));
            ui.add_space(4.0);
            egui::Grid::new("opening_load_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label("Load pattern");
                let shown = self.pattern.and_then(|p| m.patterns.get(p)).map_or("(none)", |p| p.name.as_str());
                egui::ComboBox::from_id_salt("opening_load_pattern").selected_text(shown).show_ui(ui, |ui| {
                    for (id, p) in m.patterns.iter() {
                        ui.selectable_value(&mut self.pattern, Some(id), &p.name);
                    }
                });
                ui.end_row();
                widgets::quantity_row(ui, "Pressure", &mut self.value, Quantity::Pressure, &units);
                ui.label("Direction");
                let dirs = keystone_core::loads::OPENING_LOAD_DIRECTIONS;
                egui::ComboBox::from_id_salt("opening_load_dir").selected_text(dirs[self.direction.min(4)].label()).show_ui(ui, |ui| {
                    for (k, d) in dirs.iter().enumerate() {
                        ui.selectable_value(&mut self.direction, k, d.label());
                    }
                });
                ui.end_row();
                ui.label("");
                ui.add_enabled(self.direction < 4, egui::Checkbox::new(&mut self.projected, "Per projected area"))
                    .on_hover_text("The pressure acts on the opening's area projected on the plane normal to the direction (snow on a sloping skylight)");
                ui.end_row();
                ui.label("To the edges");
                ui.vertical(|ui| {
                    ui.radio_value(&mut self.constant, false, keystone_core::loads::OpeningDistribution::Tributary.label())
                        .on_hover_text("Each part of the opening goes to its nearest edge: trapezoids on the long sides, triangles on the short ones (convex openings)");
                    ui.radio_value(&mut self.constant, true, keystone_core::loads::OpeningDistribution::Constant.label())
                        .on_hover_text("The same line load q·A/P on every edge");
                });
                ui.end_row();
            });
            // A preview of the split for the first selected opening.
            if let (Some(&o), Some(l)) = (openings.first(), self.load(m)) {
                let l = keystone_core::loads::OpeningLoad { opening: o, ..l };
                let e = l.edge_loads(m);
                if !e.pieces.is_empty() {
                    let n = m.openings.get(o).map_or(0, |x| x.joints.len());
                    let mut per_edge = vec![0.0; n];
                    for p in &e.pieces {
                        per_edge[p.edge] += p.total();
                    }
                    let f = |v: f64| units.format_with_unit(Quantity::Force, v);
                    let list: Vec<String> = per_edge.iter().map(|&v| f(v)).collect();
                    ui.label(
                        RichText::new(format!(
                            "Opening {}: A = {}, Σ = q·A = {}; edges {}{}",
                            m.openings[o].name,
                            units.format_with_unit(Quantity::Area, e.area),
                            f(e.pressure * e.area),
                            list.join(", "),
                            if e.fell_back { " (not convex: constant along the edges)" } else { "" }
                        ))
                        .small(),
                    );
                }
                if m.opening_areas(o).is_empty() {
                    ui.label(RichText::new("This opening cuts no area: the analysis ignores its load.").small().color(ui.visuals().warn_fg_color));
                }
            }
            // The opening loads of the pattern on the selected openings.
            let existing: Vec<String> = m
                .opening_loads
                .iter()
                .filter(|l| Some(l.pattern) == self.pattern && openings.contains(&l.opening))
                .map(|l| format!("{} {} {}", m.openings.name_of(l.opening), units.format_with_unit(Quantity::Pressure, l.value), l.direction.label()))
                .collect();
            if !existing.is_empty() {
                ui.label(RichText::new(format!("In this pattern now: {}", existing.join("; "))).small().weak());
            }
            ui.separator();
            let blocked = if openings.is_empty() {
                Some("Select openings first")
            } else if self.pattern.is_none() {
                Some("Define a load pattern first")
            } else {
                None
            };
            ui.horizontal(|ui| {
                for (mode, text, tip) in [
                    (keystone_core::AssignMode::Add, "Add", "Add the load to the selected openings"),
                    (keystone_core::AssignMode::Replace, "Replace", "Replace the selected openings' loads of this pattern"),
                    (keystone_core::AssignMode::Delete, "Delete", "Delete the selected openings' loads of this pattern"),
                ] {
                    if ui.add_enabled(blocked.is_none(), egui::Button::new(text)).on_hover_text(tip).on_disabled_hover_text(blocked.unwrap_or("")).clicked() {
                        act = Some(mode);
                    }
                }
                if ui.button("Close").clicked() {
                    self.open = false;
                }
            });
        });
        if let (Some(mode), Some(load)) = (act, self.load(&state.model)) {
            let what = match mode {
                keystone_core::AssignMode::Add => "Added opening loads",
                keystone_core::AssignMode::Replace => "Replaced opening loads",
                keystone_core::AssignMode::Delete => "Deleted opening loads",
            };
            state.edit(&format!("{what} ({} opening(s))", openings.len()), |m| m.assign_opening_loads(&openings, &load, mode));
            state.display.loads = Some(load.pattern);
        }
        if !open {
            self.open = false;
        }
    }
}
