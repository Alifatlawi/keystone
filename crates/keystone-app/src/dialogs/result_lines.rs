//! Define › Result lines… window: lines across areas along which a shell
//! result is shown (end points, projection direction, result, areas), and
//! for the analysis results its diagram with the integral, mean and extreme
//! values for every load case and combination. Draw › Result line adds a
//! line dragged in a plan or elevation window.

use super::*;
use keystone_solver::post::{LineDiagram, LineResult};

#[derive(Default)]
pub struct ResultLinesDialog {
    pub open: bool,
    /// The line being edited (`None`: a new one).
    pub selected: Option<ResultLineId>,
    pub draft: Option<ResultLine>,
    /// The new line as first proposed (a new line is "edited" once it differs).
    fresh: Option<ResultLine>,
    /// A switch or close waiting for an answer about unapplied edits.
    unsaved: widgets::Unsaved<ResultLineId>,
    /// Output case of the diagram (`None`: the first one).
    pub source: Option<ResultSource>,
}

const AXES: [&str; 3] = ["X", "Y", "Z"];

fn point_row(ui: &mut Ui, label: &str, v: &mut [f64; 3], u: &UnitSystem) {
    ui.label(label);
    ui.horizontal(|ui| {
        for (k, x) in v.iter_mut().enumerate() {
            ui.label(AXES[k]);
            widgets::quantity(ui, x, Quantity::Length, u);
        }
    });
    ui.end_row();
}

impl ResultLinesDialog {
    /// Opens the window at line `id` (or a new line).
    pub fn open_at(&mut self, state: &State, id: Option<ResultLineId>) {
        if std::mem::replace(&mut self.open, true) {
            self.request(widgets::Pending::Select(id), state);
        } else {
            self.select(state, id);
        }
    }

    fn dirty(&self, state: &State) -> bool {
        match self.selected {
            Some(id) => self.draft.as_ref() != state.model.result_lines.get(id),
            None => self.draft != self.fresh,
        }
    }

    fn request(&mut self, target: widgets::Pending<ResultLineId>, state: &State) {
        if let Some(t) = self.unsaved.request(target, self.dirty(state)) {
            self.perform(t, state);
        }
    }

    fn perform(&mut self, target: widgets::Pending<ResultLineId>, state: &State) {
        match target {
            widgets::Pending::Select(id) => self.select(state, id),
            widgets::Pending::Close => {
                self.open = false;
                self.select(state, self.selected);
            }
        }
    }

    /// Adds or changes the line (one undo step); false when refused.
    fn apply(&mut self, state: &mut State) -> bool {
        let Some(l) = self.draft.clone() else { return true };
        if self.selected.is_some() && !self.dirty(state) {
            return true;
        }
        let selected = self.selected;
        let r = match selected {
            Some(id) => state.session.change_result_line(id, l),
            None => state.session.add_result_line(l),
        };
        let ok = r.is_ok();
        state.apply(r);
        if ok {
            let id = selected.or_else(|| state.model.result_lines.ids().last());
            self.select(state, id);
        }
        ok
    }

    fn select(&mut self, state: &State, id: Option<ResultLineId>) {
        self.unsaved.clear();
        self.selected = id.filter(|&i| state.model.result_lines.contains(i));
        self.draft = match self.selected {
            Some(i) => state.model.result_lines.get(i).cloned(),
            None => {
                // Across the middle of the selected areas, or of the model, in X at mid-depth.
                let (lo, hi) = state.model.bounds();
                let (y, z) = (0.5 * (lo[1] + hi[1]), if state.model.areas.is_empty() { 0.5 * (lo[2] + hi[2]) } else { hi[2] });
                Some(ResultLine::new(state.session.next_result_line_name(), [lo[0], y, z], [hi[0], y, z], ProjectionAxis::Z))
            }
        };
        self.fresh = if self.selected.is_none() { self.draft.clone() } else { None };
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_some_and(|i| !state.model.result_lines.contains(i)) || self.draft.is_none() {
            self.select(state, None);
        }
        let u = state.units();
        let mut open = true;
        let mut footer = None;
        crate::util::dialog(ctx, "Result lines").open(&mut open).default_width(760.0).show(ctx, |ui| {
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
            widgets::window_body(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(170.0);
                        ui.strong("Lines");
                        let mut pick = None;
                        for (id, l) in state.model.result_lines.iter() {
                            if ui.selectable_label(self.selected == Some(id), &l.name).clicked() {
                                pick = Some(Some(id));
                            }
                        }
                        if state.model.result_lines.is_empty() {
                            ui.label(RichText::new("No lines yet").weak());
                        }
                        ui.separator();
                        if ui.button("New line").clicked() {
                            pick = Some(None);
                        }
                        ui.label(RichText::new("Or Draw › Result line: drag a line across the areas in a plan or elevation window.").weak().small());
                        if let Some(p) = pick.filter(|&p| p != self.selected || p.is_none()) {
                            self.request(widgets::Pending::Select(p), state);
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| self.editor(ui, state, &u));
                });
            });
            footer = widgets::edit_footer(ui, self.selected.is_none() || self.dirty(state), None);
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

    fn editor(&mut self, ui: &mut Ui, state: &mut State, u: &UnitSystem) {
        let Some(line) = &mut self.draft else { return };
        egui::Grid::new("result_line_def").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut line.name).desired_width(160.0));
            ui.end_row();
            point_row(ui, "Start", &mut line.start, u);
            point_row(ui, "End", &mut line.end, u);
            ui.label("Projection");
            ui.horizontal(|ui| {
                for a in ProjectionAxis::ALL {
                    ui.radio_value(&mut line.projection, a, a.label());
                }
                ui.label(RichText::new("the plane through the line along this axis cuts the areas").weak().small());
            });
            ui.end_row();
            ui.label("Result");
            egui::ComboBox::from_id_salt("result_line_quantity").width(280.0).selected_text(line.quantity.describe()).show_ui(ui, |ui| {
                for q in LineQuantity::ALL {
                    ui.selectable_value(&mut line.quantity, q, q.describe());
                }
            });
            ui.end_row();
            ui.label("Areas");
            ui.horizontal(|ui| {
                if line.areas.is_empty() {
                    ui.label("every area the line crosses");
                } else {
                    ui.label(format!("{} area(s)", line.areas.len()));
                    if ui.small_button("All areas").clicked() {
                        line.areas.clear();
                    }
                }
                let selected: Vec<AreaId> = state.selection.areas.iter().copied().collect();
                if ui.add_enabled(!selected.is_empty(), egui::Button::new("Use the selected areas").small()).clicked() {
                    line.areas = selected;
                }
            });
            ui.end_row();
        });
        ui.label(
            RichText::new("On each area: n = t × local 3 (t along the line); Mn = n·M·n is the bending moment about the line, Vn the shear and Nn the normal force on the section, Mnt the twisting moment, per unit length; the integral is their resultant.")
                .weak()
                .small(),
        );
        let selected = self.selected;
        let mut delete = false;
        if selected.is_none() {
            ui.label(RichText::new("A new line: OK or Apply adds it.").weak().small());
        } else {
            delete = ui.button("Delete line").clicked();
        }
        if let (true, Some(id)) = (delete, selected) {
            let r = state.session.delete_result_lines(&[id]);
            state.apply(r);
            self.select(state, None);
            return;
        }
        ui.separator();
        self.results(ui, state, u);
    }

    /// Where the selected line lies on the areas and its diagram.
    fn results(&mut self, ui: &mut Ui, state: &mut State, u: &UnitSystem) {
        let Some(id) = self.selected else { return };
        let geometry = state.post.line_geometry(&state.session);
        let Some((_, g)) = geometry.iter().find(|(l, _)| *l == id) else { return };
        let g = match g {
            Ok(g) => g,
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
                return;
            }
        };
        let areas: std::collections::BTreeSet<AreaId> = g.segments.iter().flat_map(|s| s.parts.iter().map(|p| p.area)).collect();
        ui.label(format!(
            "Crosses {} area(s) over {} of {} {}",
            areas.len(),
            u.format(Quantity::Length, g.covered),
            u.format(Quantity::Length, g.length),
            u.label(Quantity::Length)
        ));
        for n in &g.notes {
            ui.label(RichText::new(n).weak().small());
        }
        if state.results.is_none() {
            ui.label(RichText::new("Run the analysis to see the diagram.").weak());
            return;
        }
        let lines = state.post.lines(&state.session);
        let Some(res) = lines.iter().find(|l| l.line == id) else { return };
        let mut sources: Vec<ResultSource> = Vec::new();
        for d in &res.diagrams {
            if !sources.contains(&d.source) {
                sources.push(d.source);
            }
        }
        let Some(&first) = sources.first() else { return };
        let src = self.source.filter(|s| sources.contains(s)).unwrap_or(first);
        self.source = Some(src);
        ui.horizontal(|ui| {
            ui.label("Output case");
            egui::ComboBox::from_id_salt("result_line_source").selected_text(state.model.source_name(src)).show_ui(ui, |ui| {
                for &s in &sources {
                    ui.selectable_value(&mut self.source, Some(s), state.model.source_name(s));
                }
            });
        });
        let size = egui::vec2(ui.available_width().min(560.0), 170.0);
        plot(ui, size, state, res, &res.diagrams_of(src), g.length);
        values(ui, state, res, g.covered, u);
    }
}

/// The diagram against the distance along the line.
fn plot(ui: &mut Ui, size: egui::Vec2, state: &State, res: &LineResult, diagrams: &[&LineDiagram], length: f64) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let vis = ui.visuals();
    painter.rect_filled(rect, 2.0, vis.extreme_bg_color);
    let plot = egui::Rect::from_min_max(rect.min + egui::vec2(56.0, 18.0), rect.max - egui::vec2(12.0, 22.0));
    let u = state.units();
    let ((vu, vq), _) = keystone_io::tables::results::line_quantity_units(res.quantity, &u);
    let peak = diagrams.iter().map(|d| d.max.abs().max(d.min.abs())).fold(0.0f64, f64::max);
    let hi = diagrams.iter().map(|d| d.max).fold(0.0f64, f64::max);
    let lo = diagrams.iter().map(|d| d.min).fold(0.0f64, f64::min);
    let (hi, lo) = if hi - lo > 0.0 { (hi, lo) } else { (1.0, -1.0) };
    let x = |s: f64| plot.left() + (s / length.max(1e-12)) as f32 * plot.width();
    // Positive values upwards.
    let y = |v: f64| plot.top() + ((hi - v) / (hi - lo)) as f32 * plot.height();
    let faint = vis.weak_text_color();
    let small = egui::FontId::proportional(10.0);
    painter.line_segment([egui::pos2(plot.left(), y(0.0)), egui::pos2(plot.right(), y(0.0))], egui::Stroke::new(1.0, faint));
    painter.text(rect.left_top() + egui::vec2(4.0, 3.0), egui::Align2::LEFT_TOP, format!("{} ({vu})", res.quantity.describe()), small.clone(), vis.text_color());
    let fmt = |v: f64| crate::util::fmt_result(&u, u.to_display(vq, v), u.to_display(vq, peak), vq);
    for v in [hi, lo] {
        painter.text(egui::pos2(plot.left() - 4.0, y(v)), egui::Align2::RIGHT_CENTER, fmt(v), small.clone(), faint);
    }
    let lu = u.label(Quantity::Length);
    painter.text(egui::pos2(plot.left(), plot.bottom() + 4.0), egui::Align2::LEFT_TOP, format!("0 {lu}"), small.clone(), faint);
    painter.text(egui::pos2(plot.right(), plot.bottom() + 4.0), egui::Align2::RIGHT_TOP, format!("{} {lu}", u.format(Quantity::Length, length)), small.clone(), faint);
    let color = crate::viewport::result_lines::COLOR;
    for d in diagrams {
        for seg in &d.samples {
            let pts: Vec<egui::Pos2> = seg.iter().map(|s| egui::pos2(x(s.s), y(s.value))).collect();
            for w in seg.windows(2) {
                let quad = vec![egui::pos2(x(w[0].s), y(0.0)), egui::pos2(x(w[1].s), y(0.0)), egui::pos2(x(w[1].s), y(w[1].value)), egui::pos2(x(w[0].s), y(w[0].value))];
                painter.add(egui::Shape::convex_polygon(quad, color.gamma_multiply(0.15), egui::Stroke::NONE));
            }
            if pts.len() >= 2 {
                painter.add(egui::Shape::line(pts, egui::Stroke::new(1.5, color)));
            }
        }
        if let Some(s) = d.extreme() {
            let (dx, align) = if x(s.s) > plot.center().x { (-4.0, egui::Align2::RIGHT_CENTER) } else { (4.0, egui::Align2::LEFT_CENTER) };
            painter.text(egui::pos2(x(s.s) + dx, y(s.value)), align, fmt(s.value), small.clone(), color);
        }
    }
}

/// Integral, mean and extreme values for every output case.
fn values(ui: &mut Ui, state: &State, res: &LineResult, covered: f64, u: &UnitSystem) {
    let ((vu, vq), int) = keystone_io::tables::results::line_quantity_units(res.quantity, u);
    let peak = res.diagrams.iter().map(|d| u.to_display(vq, d.max.abs().max(d.min.abs()))).fold(0.0f64, f64::max);
    egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
        egui::Grid::new("result_line_values").num_columns(7).striped(true).show(ui, |ui| {
            ui.strong("Output case");
            ui.strong("");
            match &int {
                Some((iu, _)) => ui.strong(format!("Integral ({iu})")),
                None => ui.strong(""),
            };
            for h in ["Mean", "Max", "Min"] {
                ui.strong(format!("{h} ({vu})"));
            }
            ui.end_row();
            for d in &res.diagrams {
                ui.label(state.model.source_name(d.source));
                ui.label(d.step);
                match (&int, d.integral) {
                    (Some((_, iq)), Some(v)) => ui.monospace(crate::util::fmt_result(u, u.to_display(*iq, v), 0.0, *iq)),
                    (Some(_), None) => ui.label(RichText::new("not available").weak()),
                    (None, _) => ui.label(""),
                };
                match d.integral {
                    Some(v) if covered > 0.0 => ui.monospace(crate::util::fmt_result(u, u.to_display(vq, v / covered), peak, vq)),
                    _ => ui.label(""),
                };
                for v in [d.max, d.min] {
                    ui.monospace(crate::util::fmt_result(u, u.to_display(vq, v), peak, vq));
                }
                ui.end_row();
            }
        });
    });
}
