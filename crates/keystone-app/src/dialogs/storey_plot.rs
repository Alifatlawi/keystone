//! Display › Storey response plot: storey shear and drift ratio against
//! height for one load case or combination, in X and Y: the largest drift on
//! the column lines (solid) and the drift at the centre of mass (dashed);
//! and the choice of what the storey stiffness divides the shear by.

use super::*;
use keystone_solver::post::{StoreyResults, StoreyRow};

#[derive(Default)]
pub struct StoreyPlot {
    pub open: bool,
    /// Output case shown (`None`: the first one).
    pub source: Option<ResultSource>,
}

/// What a panel shows.
#[derive(Clone, Copy)]
enum Quantity2 {
    Shear,
    Drift,
    /// Drift ratio at the centre of mass (drawn dashed in the drift panel).
    CmDrift,
}

const COLORS: [egui::Color32; 2] = [egui::Color32::from_rgb(52, 120, 205), egui::Color32::from_rgb(214, 96, 40)];

impl StoreyPlot {
    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let sr = state.post.storeys(&state.session);
        let mut open = true;
        crate::util::dialog(ctx, "Storey response").open(&mut open).default_size([760.0, 520.0]).show(ctx, |ui| {
            let Some(sr) = sr.as_ref() else {
                ui.label(RichText::new("Define the storeys (Define › Storeys…) and run the analysis.").weak());
                return;
            };
            let mut sources: Vec<ResultSource> = Vec::new();
            for r in &sr.rows {
                if !sources.contains(&r.source) {
                    sources.push(r.source);
                }
            }
            let Some(&first) = sources.first() else {
                ui.label(RichText::new("No static results.").weak());
                return;
            };
            let src = self.source.filter(|s| sources.contains(s)).unwrap_or(first);
            self.source = Some(src);
            ui.horizontal(|ui| {
                ui.label("Output case");
                egui::ComboBox::from_id_salt("storey_plot_source").selected_text(state.model.source_name(src)).show_ui(ui, |ui| {
                    for &s in &sources {
                        ui.selectable_value(&mut self.source, Some(s), state.model.source_name(s));
                    }
                });
                ui.label(RichText::new("X blue, Y orange; envelopes: largest magnitude of Max and Min").weak());
            });
            ui.horizontal(|ui| {
                ui.label("Storey stiffness from").on_hover_text("The storey stiffness in the storey results table is the storey shear divided by this drift.");
                let current = state.model.storey_stiffness;
                let mut chosen = current;
                egui::ComboBox::from_id_salt("storey_plot_stiffness").selected_text(current.label()).show_ui(ui, |ui| {
                    for b in [StoreyStiffnessBasis::MeanDrift, StoreyStiffnessBasis::CentreOfMassDrift] {
                        ui.selectable_value(&mut chosen, b, b.label());
                    }
                });
                if chosen != current {
                    let r = state.session.set_storey_stiffness(chosen);
                    state.apply(r);
                }
            });
            ui.separator();
            let u = state.units();
            let w = (ui.available_width() - 16.0) / 2.0;
            let h = ui.available_height().clamp(240.0, 600.0);
            ui.horizontal(|ui| {
                panel(ui, egui::vec2(w, h), sr, src, Quantity2::Shear, &u);
                panel(ui, egui::vec2(w, h), sr, src, Quantity2::Drift, &u);
            });
        });
        self.open = open;
    }
}

/// The value of a row for direction `d`, display units (shear) or ratio (drift).
fn value(row: &StoreyRow, height: f64, q: Quantity2, d: usize, u: &UnitSystem) -> Option<f64> {
    match q {
        Quantity2::Shear => row.shear.map(|v| u.to_display(Quantity::Force, v[d])),
        Quantity2::Drift => row.drift[d].map(|x| x.ratio),
        Quantity2::CmDrift => row.cm_drift_ratio(height).map(|v| v[d]),
    }
}

/// Per storey (bottom up): the value with the largest magnitude over the
/// steps of `src` (the Max step on a tie).
fn series(sr: &StoreyResults, src: ResultSource, q: Quantity2, d: usize, u: &UnitSystem) -> Vec<Option<f64>> {
    (0..sr.storeys.len())
        .map(|k| {
            sr.rows
                .iter()
                .filter(|r| r.source == src && r.storey == k)
                .filter_map(|r| value(r, sr.storeys[k].height, q, d, u))
                .fold(None, |best: Option<f64>, v| if best.is_none_or(|b| v.abs() > b.abs()) { Some(v) } else { best })
        })
        .collect()
}

/// Values below 1e-6 of the largest are round-off: shown as 0.
fn denoise(data: &mut [Vec<Option<f64>>]) {
    let peak = data.iter().flatten().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
    for v in data.iter_mut().flatten().flatten() {
        if v.abs() <= 1e-6 * peak {
            *v = 0.0;
        }
    }
}

fn panel(ui: &mut Ui, size: egui::Vec2, sr: &StoreyResults, src: ResultSource, q: Quantity2, u: &UnitSystem) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let vis = ui.visuals();
    painter.rect_filled(rect, 2.0, vis.extreme_bg_color);
    let title = match q {
        Quantity2::Shear => format!("Storey shear ({})", u.label(Quantity::Force)),
        Quantity2::Drift | Quantity2::CmDrift => "Drift ratio: max (solid), at the centre of mass (dashed)".to_string(),
    };
    let font = egui::FontId::proportional(12.0);
    painter.text(rect.center_top() + egui::vec2(0.0, 4.0), egui::Align2::CENTER_TOP, title, font.clone(), vis.text_color());
    let plot = egui::Rect::from_min_max(rect.min + egui::vec2(60.0, 24.0), rect.max - egui::vec2(14.0, 28.0));
    let z_lo = sr.storeys.iter().map(|s| s.bottom).fold(f64::INFINITY, f64::min);
    let z_hi = sr.storeys.iter().map(|s| s.elevation).fold(f64::NEG_INFINITY, f64::max);
    if !(z_hi > z_lo) {
        return;
    }
    // Series: X and Y, and in the drift panel X and Y at the centre of mass (dashed).
    let mut data: Vec<Vec<Option<f64>>> = (0..2).map(|d| series(sr, src, q, d, u)).collect();
    if matches!(q, Quantity2::Drift) {
        data.extend((0..2).map(|d| series(sr, src, Quantity2::CmDrift, d, u)));
    }
    denoise(&mut data);
    let vmax = data.iter().flatten().flatten().fold(0.0f64, |m, v| m.max(v.abs())).max(1e-12);
    let vmin = data.iter().flatten().flatten().fold(0.0f64, |m, v| m.min(*v));
    let lo = if vmin < 0.0 { -vmax } else { 0.0 };
    let x = |v: f64| plot.left() + ((v - lo) / (vmax - lo)) as f32 * plot.width();
    let y = |z: f64| plot.bottom() - ((z - z_lo) / (z_hi - z_lo)) as f32 * plot.height();
    let faint = vis.weak_text_color();
    // Axes and storey levels.
    painter.line_segment([plot.left_bottom(), plot.right_bottom()], egui::Stroke::new(1.0, faint));
    painter.line_segment([egui::pos2(x(0.0), plot.top()), egui::pos2(x(0.0), plot.bottom())], egui::Stroke::new(1.0, faint));
    let small = egui::FontId::proportional(10.0);
    let mut levels: Vec<f64> = sr.storeys.iter().map(|s| s.elevation).collect();
    levels.push(z_lo);
    for z in levels {
        painter.line_segment([egui::pos2(plot.left(), y(z)), egui::pos2(plot.right(), y(z))], egui::Stroke::new(0.5, faint.gamma_multiply(0.5)));
        painter.text(egui::pos2(plot.left() - 4.0, y(z)), egui::Align2::RIGHT_CENTER, fmt_num(u.to_display(Quantity::Length, z)), small.clone(), faint);
    }
    for (v, align) in [(lo, egui::Align2::LEFT_TOP), (vmax, egui::Align2::RIGHT_TOP)] {
        let text = match q {
            Quantity2::Shear => fmt_num(v),
            _ if v == 0.0 => "0".to_string(),
            _ => format!("{v:.2e}"),
        };
        painter.text(egui::pos2(x(v), plot.bottom() + 4.0), align, text, small.clone(), faint);
    }
    // Shear: constant over each storey (steps); drift ratio: one value per storey (steps too).
    for (series_index, values) in data.iter().enumerate() {
        let (d, dashed) = (series_index % 2, series_index >= 2);
        let mut pts: Vec<egui::Pos2> = Vec::new();
        for (k, v) in values.iter().enumerate() {
            let Some(v) = v else { continue };
            let s = &sr.storeys[k];
            pts.push(egui::pos2(x(*v), y(s.bottom)));
            pts.push(egui::pos2(x(*v), y(s.elevation)));
        }
        if pts.len() >= 2 {
            if dashed {
                painter.extend(egui::Shape::dashed_line(&pts, egui::Stroke::new(1.5, COLORS[d]), 6.0, 4.0));
            } else {
                painter.add(egui::Shape::line(pts.clone(), egui::Stroke::new(2.0, COLORS[d])));
            }
        }
        if dashed {
            // Values of the solid lines only: the table lists the others.
            continue;
        }
        for (k, v) in values.iter().enumerate() {
            if let Some(v) = v {
                let text = match q {
                    Quantity2::Shear => fmt_num(*v),
                    _ if *v == 0.0 => "0".to_string(),
                    _ => format!("{v:.2e}"),
                };
                let s = &sr.storeys[k];
                let (dx, align) = if x(*v) > plot.left() + 0.7 * plot.width() { (-4.0, egui::Align2::RIGHT_CENTER) } else { (4.0, egui::Align2::LEFT_CENTER) };
                let anchor = egui::pos2(x(*v) + dx, y(0.5 * (s.bottom + s.elevation)) + if d == 0 { -7.0 } else { 7.0 });
                painter.text(anchor, align, text, small.clone(), COLORS[d]);
            }
        }
    }
}
