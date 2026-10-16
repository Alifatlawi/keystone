//! Define › Response spectrum functions window.

use super::*;

#[derive(Default)]
pub struct SpectraDialog {
    pub open: bool,
    selected: Option<SpectrumId>,
    draft: Option<SpectrumFunction>,
    points_text: String,
    points_error: Option<String>,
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

/// Small line plot of Sa(T) for 0 ≤ T ≤ 4 s.
fn spectrum_plot(ui: &mut Ui, kind: &SpectrumKind) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(360.0, 170.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    painter.rect_filled(rect, 4.0, visuals.extreme_bg_color);
    let t_max = 4.0;
    let samples: Vec<(f64, f64)> = (0..=200).map(|k| {
        let t = t_max * k as f64 / 200.0;
        (t, kind.sa(t))
    }).collect();
    let sa_max = samples.iter().map(|s| s.1).fold(0.0f64, f64::max).max(1e-6) * 1.15;
    let inner = rect.shrink2(egui::vec2(34.0, 18.0));
    let to_screen = |t: f64, a: f64| egui::pos2(inner.left() + (t / t_max) as f32 * inner.width(), inner.bottom() - (a / sa_max) as f32 * inner.height());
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

impl SpectraDialog {
    pub(crate) fn select(&mut self, state: &State, id: Option<SpectrumId>) {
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
        crate::util::dialog(ctx, "Response spectrum functions").open(&mut open).default_size([640.0, 440.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(160.0);
                    let mut clicked = None;
                    for (id, f) in state.model.spectra.iter() {
                        if ui.selectable_label(self.selected == Some(id), format!("{} ({})", f.name, f.kind.label())).clicked() {
                            clicked = Some(id);
                        }
                    }
                    if let Some(id) = clicked {
                        self.select(state, Some(id));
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
                        self.select(state, new_id);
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
                    match &mut d.kind {
                        SpectrumKind::Asce7(Asce7Spectrum { sds, sd1, tl, .. }) => {
                            egui::Grid::new("asce7").num_columns(2).show(ui, |ui| {
                                ui.label("SDS (g)");
                                ui.add(egui::DragValue::new(sds).speed(0.01).range(0.0..=5.0));
                                ui.end_row();
                                ui.label("SD1 (g)");
                                ui.add(egui::DragValue::new(sd1).speed(0.01).range(0.0..=5.0));
                                ui.end_row();
                                ui.label("TL (s)");
                                ui.add(egui::DragValue::new(tl).speed(0.1).range(0.1..=20.0));
                                ui.end_row();
                            });
                        }
                        SpectrumKind::Eurocode8(Ec8Spectrum { ag, soil, spectrum_type, damping, q, .. }) => {
                            egui::Grid::new("ec8").num_columns(2).show(ui, |ui| {
                                ui.label("ag (g)");
                                ui.add(egui::DragValue::new(ag).speed(0.01).range(0.0..=2.0));
                                ui.end_row();
                                ui.label("Ground type");
                                egui::ComboBox::from_id_salt("ec8_soil").selected_text(soil.label()).show_ui(ui, |ui| {
                                    for s in SoilClass::ALL {
                                        ui.selectable_value(soil, s, s.label());
                                    }
                                });
                                ui.end_row();
                                ui.label("Spectrum type");
                                ui.horizontal(|ui| {
                                    ui.radio_value(spectrum_type, 1, "1");
                                    ui.radio_value(spectrum_type, 2, "2");
                                });
                                ui.end_row();
                                let mut design = q.is_some();
                                ui.label("Design spectrum");
                                if ui.checkbox(&mut design, "use behaviour factor q").changed() {
                                    *q = if design { Some(3.9) } else { None };
                                }
                                ui.end_row();
                                match q {
                                    Some(qv) => {
                                        ui.label("q");
                                        ui.add(egui::DragValue::new(qv).speed(0.05).range(1.0..=8.0));
                                    }
                                    None => {
                                        ui.label("Damping ratio");
                                        ui.add(egui::DragValue::new(damping).speed(0.005).range(0.005..=0.5));
                                    }
                                }
                                ui.end_row();
                            });
                            let (s, tb, tc, td) = SpectrumKind::ec8_parameters(*soil, *spectrum_type);
                            ui.label(RichText::new(format!("S = {s}, TB = {tb} s, TC = {tc} s, TD = {td} s")).small().weak());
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
                    match d.kind.validate() {
                        Err(e) => {
                            ui.colored_label(ui.visuals().error_fg_color, e);
                        }
                        Ok(()) if self.points_error.is_none() => {
                            if ui.button("Apply").clicked() {
                                if let Some(id) = self.selected {
                                    let f = d.clone();
                                    if state.model.spectra.find(&f.name).is_some_and(|o| o != id) {
                                        state.status = format!("A spectrum function named '{}' already exists", f.name);
                                    } else {
                                        state.edit("Edited spectrum function", |m| m.spectra[id] = f);
                                    }
                                }
                            }
                        }
                        Ok(()) => {}
                    }
                });
            });
        });
        self.open = open;
    }
}
