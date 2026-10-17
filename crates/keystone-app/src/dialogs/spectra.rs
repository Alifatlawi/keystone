//! Define › Response spectrum functions window.
//!
//! EN 1998-1 functions show their parameters as a table with the clause of
//! each value (as RFEM's spectrum dialog): agR and the importance factor γI
//! (consistent with Define › Seismic loads…, which a button copies from),
//! ground type, spectrum type, horizontal or vertical component, elastic or
//! design spectrum with q and the lower bound factor β. ASCE 7 functions can
//! include Ie/R so that the load case scale stays 1, with the Cd/Ie factor of
//! the displacements shown. Every function has a values table to copy.

use super::*;

#[derive(Default)]
pub struct SpectraDialog {
    pub open: bool,
    selected: Option<SpectrumId>,
    draft: Option<SpectrumFunction>,
    points_text: String,
    points_error: Option<String>,
    /// A switch or close waiting for an answer about unapplied edits.
    unsaved: widgets::Unsaved<SpectrumId>,
}

pub(crate) fn points_to_text(points: &[[f64; 2]]) -> String {
    points.iter().map(|p| format!("{}, {}", fmt_num(p[0]), fmt_num(p[1]))).collect::<Vec<_>>().join("\n")
}

pub(crate) fn text_to_points(text: &str) -> Result<Vec<[f64; 2]>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let nums: Vec<f64> = line
            .split(|c: char| c == ',' || c.is_whitespace() || c == ';')
            .filter(|t| !t.is_empty())
            .map(|t| t.parse::<f64>().map_err(|_| format!("line {}: '{t}' is not a number", n + 1)))
            .collect::<Result<_, _>>()?;
        if nums.len() != 2 {
            return Err(format!("line {}: expected 'period, acceleration'", n + 1));
        }
        out.push([nums[0], nums[1]]);
    }
    Ok(out)
}

/// Longest period of the plot and the values table (s).
const T_MAX: f64 = 4.0;

/// Small line plot of Sa(T) for 0 ≤ T ≤ 4 s.
fn spectrum_plot(ui: &mut Ui, kind: &SpectrumKind) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(360.0, 170.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    painter.rect_filled(rect, 4.0, visuals.extreme_bg_color);
    let samples: Vec<(f64, f64)> = (0..=200)
        .map(|k| {
            let t = T_MAX * k as f64 / 200.0;
            (t, kind.sa(t))
        })
        .collect();
    let sa_max = samples.iter().map(|s| s.1).fold(0.0f64, f64::max).max(1e-6) * 1.15;
    let inner = rect.shrink2(egui::vec2(34.0, 18.0));
    let to_screen = |t: f64, a: f64| egui::pos2(inner.left() + (t / T_MAX) as f32 * inner.width(), inner.bottom() - (a / sa_max) as f32 * inner.height());
    let axis = egui::Stroke::new(1.0, visuals.weak_text_color());
    painter.line_segment([inner.left_bottom(), inner.right_bottom()], axis);
    painter.line_segment([inner.left_bottom(), inner.left_top()], axis);
    let font = egui::FontId::proportional(10.0);
    for t in [0.0, 1.0, 2.0, 3.0, 4.0] {
        painter.text(to_screen(t, 0.0) + egui::vec2(0.0, 3.0), egui::Align2::CENTER_TOP, format!("{t}"), font.clone(), visuals.weak_text_color());
    }
    painter.text(to_screen(0.0, sa_max / 1.15), egui::Align2::RIGHT_CENTER, fmt_num(sa_max / 1.15), font.clone(), visuals.weak_text_color());
    painter.text(inner.right_bottom() + egui::vec2(0.0, -12.0), egui::Align2::RIGHT_BOTTOM, "T (s)", font.clone(), visuals.weak_text_color());
    painter.text(inner.left_top() + egui::vec2(4.0, -2.0), egui::Align2::LEFT_TOP, "Sa (g)", font, visuals.weak_text_color());
    let pts: Vec<egui::Pos2> = samples.iter().map(|&(t, a)| to_screen(t, a)).collect();
    painter.add(egui::Shape::line(pts, egui::Stroke::new(2.0, egui::Color32::from_rgb(90, 160, 255))));
}

/// One row of a parameter table: description, symbol, value widget, unit, clause.
fn param_row(ui: &mut Ui, description: &str, symbol: &str, unit: &str, reference: &str, value: impl FnOnce(&mut Ui)) {
    ui.label(description);
    ui.label(RichText::new(symbol).italics());
    value(ui);
    ui.label(unit);
    ui.label(RichText::new(reference).small().weak());
    ui.end_row();
}

fn value_label(ui: &mut Ui, v: f64) {
    ui.label(RichText::new(fmt_num(v)).monospace());
}

fn ec8_editor(ui: &mut Ui, e: &mut Ec8Spectrum, seismic: Option<&keystone_core::seismic::En1998Lf>) {
    if let Some(p) = seismic {
        if ui
            .small_button("Take from seismic loads")
            .on_hover_text("agR, γI, ground type, spectrum type and q of Define › Seismic loads… (EN 1998-1)")
            .clicked()
        {
            e.ag = p.agr;
            e.gamma_i = p.gamma_i;
            e.soil = p.soil;
            e.spectrum_type = p.spectrum_type;
            if e.q.is_some() {
                e.q = Some(p.q);
            }
        }
    }
    egui::Grid::new("ec8").num_columns(5).striped(true).show(ui, |ui| {
        for h in ["Description", "Symbol", "Value", "Unit", "Reference"] {
            ui.label(RichText::new(h).strong());
        }
        ui.end_row();
        param_row(ui, "Reference peak ground acceleration (ground type A)", "agR", "g", "3.2.1(1), NA", |ui| {
            ui.add(egui::DragValue::new(&mut e.ag).speed(0.005).range(0.0..=2.0).max_decimals(4));
        });
        param_row(ui, "Importance class", "", "", "4.2.5, Table 4.3", |ui| {
            let current = EC8_IMPORTANCE.iter().find(|(_, g)| *g == e.gamma_i).map_or("user", |(c, _)| *c);
            egui::ComboBox::from_id_salt("ec8_class").selected_text(current).width(60.0).show_ui(ui, |ui| {
                for (c, g) in EC8_IMPORTANCE {
                    ui.selectable_value(&mut e.gamma_i, g, format!("{c} (γI = {g})"));
                }
            });
        });
        param_row(ui, "Importance factor", "γI", "–", "4.2.5(5)P", |ui| {
            ui.add(egui::DragValue::new(&mut e.gamma_i).speed(0.01).range(0.5..=2.0));
        });
        param_row(ui, "Design ground acceleration ag = γI·agR", "ag", "g", "3.2.1(3)", |ui| value_label(ui, e.design_ag()));
        param_row(ui, "Ground type", "", "", "3.1.2, Table 3.1", |ui| {
            egui::ComboBox::from_id_salt("ec8_soil").selected_text(e.soil.label()).width(60.0).show_ui(ui, |ui| {
                for s in SoilClass::ALL {
                    ui.selectable_value(&mut e.soil, s, s.label());
                }
            });
        });
        param_row(ui, "Spectrum type", "", "", "3.2.2.2(2)P", |ui| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut e.spectrum_type, 1, "1");
                ui.radio_value(&mut e.spectrum_type, 2, "2");
            });
        });
        param_row(ui, "Component", "", "", if e.component.is_horizontal() { "3.2.2.2" } else { "3.2.2.3" }, |ui| {
            ui.horizontal(|ui| {
                for c in Ec8Component::ALL {
                    ui.radio_value(&mut e.component, c, c.label());
                }
            });
        });
        param_row(ui, "Spectrum", "", "", if e.q.is_some() { "3.2.2.5" } else { "3.2.2.2" }, |ui| {
            ui.horizontal(|ui| {
                if ui.radio(e.q.is_none(), "Elastic").clicked() {
                    e.q = None;
                }
                if ui.radio(e.q.is_some(), "Design").clicked() && e.q.is_none() {
                    e.q = Some(if e.component.is_horizontal() { 3.9 } else { 1.5 });
                }
            });
        });
        if !e.component.is_horizontal() {
            param_row(ui, "Vertical design ground acceleration", "avg", "g", "3.2.2.3, Table 3.4", |ui| {
                value_label(ui, e.reference_acceleration());
            });
        }
        match &mut e.q {
            None => {
                param_row(ui, "Viscous damping ratio", "ξ", "–", "3.2.2.2(3)", |ui| {
                    ui.add(egui::DragValue::new(&mut e.damping).speed(0.005).range(0.005..=0.5));
                });
                let eta = e.eta();
                param_row(ui, "Damping correction factor", "η", "–", "3.2.2.2(3)", |ui| value_label(ui, eta));
            }
            Some(q) => {
                param_row(ui, "Behaviour factor", "q", "–", "3.2.2.5(3), sections 5–9", |ui| {
                    ui.add(egui::DragValue::new(q).speed(0.05).range(1.0..=8.0));
                });
                param_row(ui, "Lower bound factor", "β", "–", "3.2.2.5(4), NA (0.2)", |ui| {
                    ui.add(egui::DragValue::new(&mut e.beta).speed(0.01).range(0.0..=1.0));
                });
            }
        }
        let (s, tb, tc, td) = e.parameters();
        let table = if e.component.is_horizontal() { if e.spectrum_type == 2 { "Table 3.3" } else { "Table 3.2" } } else { "Table 3.4" };
        param_row(ui, "Soil factor", "S", "–", table, |ui| value_label(ui, s));
        param_row(ui, "Lower limit of the constant branch", "TB", "s", table, |ui| value_label(ui, tb));
        param_row(ui, "Upper limit of the constant branch", "TC", "s", table, |ui| value_label(ui, tc));
        param_row(ui, "Beginning of the constant displacement range", "TD", "s", table, |ui| value_label(ui, td));
    });
    let note = match (e.component, e.q) {
        (Ec8Component::Vertical, Some(q)) if q > 1.5 => {
            Some("EN 1998-1 3.2.2.5(5): q for the vertical component should generally not exceed 1.5.".to_string())
        }
        (Ec8Component::Vertical, _) => Some(
            "Vertical component: needed where avg > 0.25 g for the members listed in 4.3.3.5.2 (long spans, cantilevers, beams supporting columns, base-isolated structures)."
                .to_string(),
        ),
        (Ec8Component::Horizontal, Some(_)) => Some(format!("Design spectrum: Sd ≥ β·ag = {} g at long periods.", fmt_num(e.beta * e.design_ag()))),
        _ => None,
    };
    if let Some(n) = note {
        ui.label(RichText::new(n).small().weak());
    }
}

fn asce7_editor(ui: &mut Ui, a: &mut Asce7Spectrum, seismic: Option<&keystone_core::seismic::Asce7Elf>) {
    if let Some(p) = seismic {
        if ui
            .small_button("Take from seismic loads")
            .on_hover_text("SDS, SD1, TL, R, Ie and Cd of Define › Seismic loads… (ASCE 7-22)")
            .clicked()
        {
            (a.sds, a.sd1, a.tl) = (p.sds, p.sd1, p.tl);
            if a.reduction.is_some() {
                let ie = p.ie.unwrap_or_else(|| keystone_loads::seismic::asce7::tables::importance_factor(p.risk));
                a.reduction = Some(Asce7Reduction { r: p.r, ie, cd: p.cd });
            }
        }
    }
    egui::Grid::new("asce7").num_columns(5).striped(true).show(ui, |ui| {
        for h in ["Description", "Symbol", "Value", "Unit", "Reference"] {
            ui.label(RichText::new(h).strong());
        }
        ui.end_row();
        param_row(ui, "Design spectral acceleration, short periods", "SDS", "g", "11.4.5", |ui| {
            ui.add(egui::DragValue::new(&mut a.sds).speed(0.01).range(0.0..=5.0));
        });
        param_row(ui, "Design spectral acceleration, 1 s", "SD1", "g", "11.4.5", |ui| {
            ui.add(egui::DragValue::new(&mut a.sd1).speed(0.01).range(0.0..=5.0));
        });
        param_row(ui, "Long-period transition period", "TL", "s", "11.4.6, Chapter 22", |ui| {
            ui.add(egui::DragValue::new(&mut a.tl).speed(0.1).range(0.1..=20.0));
        });
        let (t0, ts) = a.corner_periods();
        param_row(ui, "T0 = 0.2·SD1/SDS", "T0", "s", "11.4.6", |ui| value_label(ui, t0));
        param_row(ui, "TS = SD1/SDS", "TS", "s", "11.4.6", |ui| value_label(ui, ts));
        let mut reduce = a.reduction.is_some();
        param_row(ui, "Design forces of a modal response spectrum analysis", "", "", "12.9.1.2", |ui| {
            if ui.checkbox(&mut reduce, "Divide by R/Ie").changed() {
                a.reduction = reduce.then(Asce7Reduction::default);
            }
        });
        if let Some(r) = &mut a.reduction {
            param_row(ui, "Response modification coefficient", "R", "–", "Table 12.2-1", |ui| {
                ui.add(egui::DragValue::new(&mut r.r).speed(0.1).range(1.0..=10.0));
            });
            param_row(ui, "Importance factor", "Ie", "–", "Table 1.5-2", |ui| {
                ui.add(egui::DragValue::new(&mut r.ie).speed(0.05).range(0.5..=2.0));
            });
            param_row(ui, "Deflection amplification factor", "Cd", "–", "Table 12.2-1", |ui| {
                ui.add(egui::DragValue::new(&mut r.cd).speed(0.1).range(0.5..=10.0));
            });
        }
    });
    let note = match (a.reduction, a.displacement_factor()) {
        (Some(r), Some(cd_ie)) => format!(
            "Sa is multiplied by Ie/R = {}: keep the load case scale at 1. Displacements of the response spectrum case stay elastic; the storey drift check multiplies them by Cd/Ie = {} (12.9.1.2, 12.8.6). Scaling to the ELF base shear (12.9.1.4) and accidental torsion (12.9.1.5) are options of the response spectrum case (Define › Load cases…).",
            fmt_num(r.ie / r.r),
            fmt_num(cd_ie)
        ),
        _ => "The 11.4.6 design spectrum itself: set the load case scale to Ie/R for design forces, or tick “Divide by R/Ie”.".into(),
    };
    ui.label(RichText::new(note).small().weak());
}

fn values_table(ui: &mut Ui, kind: &SpectrumKind) {
    egui::CollapsingHeader::new("Values").id_salt("spectrum_values").show(ui, |ui| {
        if ui.small_button("Copy table").on_hover_text("Period and Sa as tab-separated text, for a spreadsheet").clicked() {
            ui.ctx().copy_text(kind.table_text(T_MAX));
        }
        let rows = kind.table(T_MAX);
        let corners = kind.corner_periods();
        egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
            egui::Grid::new("spectrum_values_grid").num_columns(2).striped(true).show(ui, |ui| {
                ui.label(RichText::new("T (s)").strong());
                ui.label(RichText::new("Sa (g)").strong());
                ui.end_row();
                for [t, a] in rows {
                    let text = RichText::new(format!("{t:.3}")).monospace();
                    ui.label(if corners.iter().any(|c| (c - t).abs() < 1e-9) { text.strong() } else { text });
                    ui.label(RichText::new(format!("{a:.4}")).monospace());
                    ui.end_row();
                }
            });
        });
    });
}

impl SpectraDialog {
    /// The working copy differs from the item in the model.
    fn dirty(&self, state: &State) -> bool {
        match (self.selected.and_then(|id| state.model.spectra.get(id)), &self.draft) {
            (Some(s), Some(d)) => s != d,
            _ => false,
        }
    }

    /// Switches to `target` now, or asks first when there are unapplied edits.
    pub(crate) fn request(&mut self, target: widgets::Pending<SpectrumId>, state: &State) {
        if let Some(t) = self.unsaved.request(target, self.dirty(state)) {
            self.perform(t, state);
        }
    }

    fn perform(&mut self, target: widgets::Pending<SpectrumId>, state: &State) {
        self.unsaved.clear();
        match target {
            widgets::Pending::Select(id) => self.select(state, id),
            widgets::Pending::Close => {
                self.open = false;
                // Reopening shows the model's values.
                self.select(state, self.selected);
            }
        }
    }

    /// Applies the working copy (one undo step); false when it cannot be.
    fn apply(&mut self, state: &mut State) -> bool {
        let (Some(id), Some(d)) = (self.selected, &self.draft) else { return true };
        if let Some(e) = d.kind.validate().err().or_else(|| self.points_error.clone()) {
            state.status = e;
            return false;
        }
        let item = d.clone();
        if state.model.spectra.find(&item.name).is_some_and(|o| o != id) {
            state.status = format!("A spectrum function named '{}' already exists", item.name);
            return false;
        }
        if state.model.spectra.get(id) != Some(&item) {
            state.edit("Edited spectrum function", |m| m.spectra[id] = item);
        }
        true
    }

    /// "… has changes that are not applied": the answer, inside the window.
    fn prompt(&mut self, ui: &mut Ui, state: &mut State) {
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
    }

    /// OK, Apply, Cancel or the title-bar close.
    fn finish(&mut self, footer: Option<widgets::Footer>, open: bool, state: &mut State) {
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

    /// Shows `id` (no prompt: see [`Self::request`]).
    pub(crate) fn select(&mut self, state: &State, id: Option<SpectrumId>) {
        self.unsaved.clear();
        let id = id.filter(|&i| state.model.spectra.contains(i));
        self.selected = id;
        self.draft = id.map(|i| state.model.spectra[i].clone());
        self.points_text = match &self.draft {
            Some(SpectrumFunction { kind: SpectrumKind::UserDefined { points }, .. }) => points_to_text(points),
            _ => String::new(),
        };
        self.points_error = None;
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if self.selected.is_none_or(|id| !state.model.spectra.contains(id)) {
            let first = state.model.spectra.first_id();
            self.select(state, first);
        }
        let mut open = true;
        let mut footer = None;
        crate::util::dialog(ctx, "Response spectrum functions").open(&mut open).default_size([760.0, 640.0]).show(ctx, |ui| {
            self.prompt(ui, state);
            widgets::window_body(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(160.0);
                        let mut clicked = None;
                        for (id, f) in state.model.spectra.iter() {
                            if ui.selectable_label(self.selected == Some(id), format!("{} ({})", f.name, f.kind.label())).clicked() {
                                clicked = Some(id);
                            }
                        }
                        if let Some(id) = clicked.filter(|&id| self.selected != Some(id)) {
                            self.request(widgets::Pending::Select(Some(id)), state);
                        }
                        ui.separator();
                        let mut add = None;
                        if ui.button("Add ASCE 7").clicked() {
                            add = Some(SpectrumFunction { name: state.model.spectra.unique_name("ASCE7"), kind: SpectrumKind::Asce7(Asce7Spectrum::new(1.0, 0.6, 8.0)) });
                        }
                        if ui.button("Add Eurocode 8").clicked() {
                            add = Some(SpectrumFunction {
                                name: state.model.spectra.unique_name("EC8"),
                                kind: SpectrumKind::Eurocode8(Ec8Spectrum::new(0.25, SoilClass::B, 1, Some(3.9))),
                            });
                        }
                        if ui.button("Add user defined").clicked() {
                            add = Some(SpectrumFunction {
                                name: state.model.spectra.unique_name("USER"),
                                kind: SpectrumKind::UserDefined { points: vec![[0.0, 0.4], [0.2, 1.0], [0.6, 1.0], [2.0, 0.3], [4.0, 0.15]] },
                            });
                        }
                        if let Some(f) = add {
                            let mut new_id = None;
                            state.edit("Added spectrum function", |m| new_id = Some(m.spectra.insert(f)));
                            self.request(widgets::Pending::Select(new_id), state);
                        }
                        if let Some(id) = self.selected {
                            if ui.button("Delete").clicked() {
                                if state.model.spectrum_in_use(id) {
                                    state.status = "Spectrum function is used by a load case and cannot be deleted".into();
                                } else {
                                    state.edit("Deleted spectrum function", |m| {
                                        m.spectra.remove(id);
                                    });
                                    self.select(state, None);
                                }
                            }
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        let Some(d) = &mut self.draft else {
                            ui.label("Add a spectrum function.");
                            return;
                        };
                        ui.horizontal(|ui| {
                            ui.label("Name");
                            ui.text_edit_singleline(&mut d.name);
                        });
                        let seismic = state.model.seismic.as_ref().map(|s| &s.code);
                        match &mut d.kind {
                            SpectrumKind::Asce7(a) => {
                                let p = match seismic {
                                    Some(keystone_core::seismic::SeismicCode::Asce7_22(p)) => Some(p),
                                    _ => None,
                                };
                                asce7_editor(ui, a, p);
                            }
                            SpectrumKind::Eurocode8(e) => {
                                let p = match seismic {
                                    Some(keystone_core::seismic::SeismicCode::En1998_1(p)) => Some(p),
                                    _ => None,
                                };
                                ec8_editor(ui, e, p);
                            }
                            SpectrumKind::UserDefined { points } => {
                                ui.label("One 'period, Sa (g)' pair per line:");
                                if ui.add(egui::TextEdit::multiline(&mut self.points_text).desired_rows(6).desired_width(220.0)).changed() {
                                    match text_to_points(&self.points_text) {
                                        Ok(p) => {
                                            *points = p;
                                            self.points_error = None;
                                        }
                                        Err(e) => self.points_error = Some(e),
                                    }
                                }
                                if let Some(e) = &self.points_error {
                                    ui.colored_label(ui.visuals().error_fg_color, e);
                                }
                            }
                        }
                        spectrum_plot(ui, &d.kind);
                        values_table(ui, &d.kind);
                    });
                });
            });
            let error = self.draft.as_ref().and_then(|d| d.kind.validate().err()).or_else(|| self.points_error.clone());
            footer = widgets::edit_footer(ui, self.dirty(state), error.as_deref());
        });
        self.finish(footer, open, state);
    }
}
