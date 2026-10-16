//! Define › Floor load areas window: the distribution and loads of new floor
//! load areas (what the floor load tool and Assign › Floor load areas in
//! cells use) or of the selected load areas, the list of load areas with
//! what each one distributes, and Update.

use super::*;
use keystone_loads::area_to_frame::Generation;
use std::collections::BTreeSet;

#[derive(Default)]
pub struct FloorLoadsDialog {
    pub open: bool,
    /// Edit the selected load areas (else the defaults of new ones).
    selected_mode: bool,
    /// Draft of the selected load areas' distribution and loads.
    distribution: Distribution,
    loads: Vec<LoadAreaLoad>,
    /// The selection the draft was loaded from.
    loaded_for: BTreeSet<LoadAreaId>,
    /// Distribution report and stale flag of a model revision.
    report: Option<(u64, Generation, bool)>,
}

/// Distribution radio buttons and the one-way span angle.
fn distribution_ui(ui: &mut Ui, d: &mut Distribution) {
    ui.horizontal(|ui| {
        ui.label("Distribution");
        let one_way = matches!(d, Distribution::OneWay { .. });
        if ui.radio(*d == Distribution::TwoWay, "Two-way").on_hover_text("45° lines from the corners (angle bisectors): trapezoids on the long sides, triangles on the short ones").clicked() {
            *d = Distribution::TwoWay;
        }
        if ui.radio(one_way, "One-way").on_hover_text("The floor spans in one direction: the two sides across the span carry it").clicked() && !one_way {
            *d = Distribution::OneWay { angle: 0.0 };
        }
        if ui.radio(*d == Distribution::Tributary, "Tributary").on_hover_text("Every point goes to the nearest beam (for irregular cells and sides without beams)").clicked() {
            *d = Distribution::Tributary;
        }
    });
    if let Distribution::OneWay { angle } = d {
        ui.horizontal(|ui| {
            ui.label("Span direction");
            ui.add(egui::DragValue::new(angle).speed(1.0).range(-180.0..=180.0).suffix("°"));
            if ui.selectable_label(*angle == 0.0, "X").on_hover_text("Span along global X (the plane's local 1 axis)").clicked() {
                *angle = 0.0;
            }
            if ui.selectable_label(*angle == 90.0, "Y").on_hover_text("Span along global Y on a level floor (local 2 on a sloped one)").clicked() {
                *angle = 90.0;
            }
        });
    }
    let help = match d {
        Distribution::TwoWay => "Each side carries the part of the area nearer to it than to any other side. A concave area is distributed by tributary areas.",
        Distribution::OneWay { .. } => "Strips along the span carry their load half to each end; sides parallel to the span carry nothing.",
        Distribution::Tributary => "Each point goes to the nearest beam; sides without a beam carry nothing (exact for convex cells with beams all round, sampled otherwise).",
    };
    ui.label(RichText::new(help).small().weak());
}

/// The loads table; returns true when something changed.
fn loads_ui(ui: &mut Ui, id: &str, loads: &mut Vec<LoadAreaLoad>, model: &Model) -> bool {
    let units = model.display_units;
    let mut changed = false;
    let mut remove = None;
    if loads.is_empty() {
        ui.label(RichText::new("No loads: add one per pattern (force per area).").weak());
    } else {
        egui::Grid::new(id).num_columns(5).striped(true).show(ui, |ui| {
            ui.strong("Pattern");
            ui.strong("Value");
            ui.strong("Direction");
            ui.strong("Projected");
            ui.label("");
            ui.end_row();
            for (k, l) in loads.iter_mut().enumerate() {
                let mut p = Some(l.pattern);
                if widgets::pick(ui, (id, "pattern", k), &mut p, &model.patterns) {
                    l.pattern = p.unwrap_or(l.pattern);
                    changed = true;
                }
                changed |= widgets::quantity(ui, &mut l.value, Quantity::Pressure, &units).changed();
                egui::ComboBox::from_id_salt((id, "dir", k)).selected_text(l.direction.label()).show_ui(ui, |ui| {
                    for d in LOAD_AREA_DIRECTIONS {
                        let text = if d == LoadDirection::Local3 { "Local 3 (normal)" } else { d.label() };
                        if ui.selectable_label(l.direction == d, text).clicked() {
                            l.direction = d;
                            changed = true;
                        }
                    }
                });
                let enabled = l.direction != LoadDirection::Local3;
                changed |= ui
                    .add_enabled(enabled, egui::Checkbox::without_text(&mut l.projected))
                    .on_hover_text("Per unit of the area projected across the load direction (snow on a roof), not per unit of true area")
                    .changed();
                if ui.small_button("Remove").on_hover_text("Remove this load").clicked() {
                    remove = Some(k);
                }
                ui.end_row();
            }
        });
    }
    if let Some(k) = remove {
        loads.remove(k);
        changed = true;
    }
    if ui.button("Add load").on_hover_text("A load of another pattern (dead, live, …) in force per area").clicked() {
        if let Some(pattern) = model.patterns.ids().find(|p| !loads.iter().any(|l| l.pattern == *p)).or(model.patterns.first_id()) {
            loads.push(LoadAreaLoad { pattern, value: 0.0, direction: LoadDirection::Gravity, projected: false });
            changed = true;
        }
    }
    changed
}

impl FloorLoadsDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.loaded_for.clear();
        self.report = None;
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let sel: BTreeSet<LoadAreaId> = state.selection.load_areas.iter().copied().filter(|a| state.model.load_areas.contains(*a)).collect();
        if sel.is_empty() {
            self.selected_mode = false;
        } else if sel != self.loaded_for {
            // A new selection: edit it, starting from its first load area.
            let first = &state.model.load_areas[*sel.iter().next().unwrap()];
            self.distribution = first.distribution;
            self.loads = first.loads.clone();
            self.selected_mode = true;
            self.loaded_for = sel.clone();
        }
        if self.report.as_ref().is_none_or(|r| r.0 != state.model_rev) {
            self.report = Some((state.model_rev, state.preview_floor_loads(), state.floor_loads_stale()));
        }
        let mut open = true;
        let mut apply = false;
        let mut update = false;
        let mut delete = false;
        let mut select: Option<LoadAreaId> = None;
        let mut draw = false;
        crate::util::dialog(ctx, "Floor load areas").open(&mut open).default_width(560.0).show(ctx, |ui| {
            ui.label("Floor loads carried to the beams around each load area, for floors modelled without shells (with shells carrying the load it would be counted twice).");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Edit");
                if ui.radio(!self.selected_mode, "New load areas").on_hover_text("What the floor load tool and Assign › Floor load areas in cells create").clicked() {
                    self.selected_mode = false;
                }
                let n = sel.len();
                if ui.add_enabled(n > 0, egui::RadioButton::new(self.selected_mode, format!("Selected load areas ({n})"))).clicked() {
                    self.selected_mode = true;
                }
            });
            ui.separator();
            let model = &state.session.model;
            if self.selected_mode {
                distribution_ui(ui, &mut self.distribution);
                ui.add_space(4.0);
                ui.label(RichText::new("Loads").strong());
                loads_ui(ui, "floor_sel_loads", &mut self.loads, model);
                ui.add_space(4.0);
                apply = ui.button("Apply to selected").on_hover_text("Give the selected load areas this distribution and these loads (one undo step)").clicked();
            } else {
                let f = &mut state.floor;
                distribution_ui(ui, &mut f.distribution);
                ui.add_space(4.0);
                ui.label(RichText::new("Loads").strong());
                loads_ui(ui, "floor_new_loads", &mut f.loads, model);
                ui.add_space(4.0);
                draw = ui.button("Draw floor load areas").on_hover_text("Close this window and click inside cells of beams (or pick corner joints) in the model windows").clicked();
            }
            ui.separator();
            let (_, report, stale) = self.report.as_ref().unwrap();
            let model = &state.session.model;
            let units = model.display_units;
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Load areas ({})", model.load_areas.len())).strong());
                update = ui.button("Update").on_hover_text("Regenerate the frame loads of every load area (also done before each analysis when they are out of date)").clicked();
                delete = ui.add_enabled(!sel.is_empty(), egui::Button::new("Delete selected")).clicked();
                ui.checkbox(&mut state.display.tributary_map, "Tributary map").on_hover_text("Colour each load area by the beam that carries each part");
            });
            if *stale {
                ui.label(RichText::new("The generated loads are out of date (geometry, frames or loads changed): Update, or they are updated before the next analysis.").color(ui.visuals().warn_fg_color));
            }
            if model.load_areas.is_empty() {
                ui.label(RichText::new("No floor load areas yet.").weak());
                return;
            }
            let force = |v: f64| format!("{} {}", fmt_num(units.to_display(Quantity::Force, v)), Quantity::Force.label(&units));
            egui::ScrollArea::vertical().max_height(260.0).id_salt("floor_list").show(ui, |ui| {
                egui::Grid::new("floor_areas").num_columns(5).striped(true).show(ui, |ui| {
                    ui.strong("Name");
                    ui.strong("Distribution");
                    ui.strong("Area");
                    ui.strong("Totals");
                    ui.strong("Status");
                    ui.end_row();
                    for r in &report.reports {
                        if ui.selectable_label(sel.contains(&r.id), &r.name).on_hover_text("Select this load area").clicked() {
                            select = Some(r.id);
                        }
                        ui.label(r.method.label());
                        ui.label(format!("{} {}", fmt_num(units.to_display(Quantity::Area, r.area)), Quantity::Area.label(&units)));
                        let totals: Vec<String> = r
                            .totals
                            .iter()
                            .map(|t| {
                                let off = (t.distributed - t.applied).abs() > 1e-6 * t.applied.abs().max(1.0);
                                format!("{} {}{}", model.patterns.name_of(t.pattern), force(t.distributed), if off { " (differs from the applied load)" } else { "" })
                            })
                            .collect();
                        ui.label(if totals.is_empty() { "—".to_string() } else { totals.join(", ") });
                        match (&r.error, r.warnings.len()) {
                            (Some(_), _) => ui.label(RichText::new("not distributed").color(ui.visuals().error_fg_color)),
                            (None, 0) => ui.label(format!("{} frame(s)", r.frames)),
                            (None, n) => ui.label(RichText::new(format!("{} frame(s), {n} warning(s)", r.frames)).color(ui.visuals().warn_fg_color)),
                        };
                        ui.end_row();
                    }
                });
            });
            // Messages of the selected load areas (or of all).
            let shown: Vec<String> = report
                .reports
                .iter()
                .filter(|r| sel.is_empty() || sel.contains(&r.id))
                .flat_map(|r| r.error.iter().map(move |e| format!("{}: not distributed: {e}", r.name)).chain(r.warnings.iter().map(move |w| format!("{}: {w}", r.name))))
                .collect();
            if !shown.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new("Warnings").strong());
                for m in shown.iter().take(12) {
                    ui.label(RichText::new(m).small());
                }
                if shown.len() > 12 {
                    ui.label(RichText::new(format!("… and {} more", shown.len() - 12)).small().weak());
                }
            }
        });
        if !open {
            self.open = false;
        }
        if apply {
            let (d, loads) = (self.distribution, self.loads.clone());
            let n = sel.len();
            let up = state.session.change_load_areas(&sel, &format!("Changed {n} floor load area(s)"), |a| {
                a.distribution = d;
                a.loads = loads.clone();
            });
            match up.changed {
                Some(c) => state.after_change(c),
                None => state.status = "Floor load areas unchanged".into(),
            }
            state.report_floor_messages(&up.generation);
        }
        if update {
            state.update_floor_loads();
        }
        if delete {
            if let Some(c) = state.session.delete_load_areas(&sel) {
                state.after_change(c);
            }
            self.loaded_for.clear();
        }
        if let Some(id) = select {
            state.selection.clear();
            state.selection.load_areas.insert(id);
        }
        if draw {
            // Back to the model windows to draw.
            self.open = false;
            state.tool = crate::state::Tool::DrawLoadArea;
            state.floor.draft.clear();
        }
    }
}
