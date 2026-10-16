//! Line plots of time functions and time history results.

use super::*;

/// Points of a time function for plotting, reduced to at most ~2 per pixel column.
pub(crate) fn time_function_samples(kind: &TimeFunctionKind, columns: usize) -> (f64, Vec<(f64, f64)>) {
    let duration = kind.duration();
    let t_max = match kind {
        TimeFunctionKind::Ramp { rise_time, .. } => 2.0 * rise_time,
        _ => duration * 1.05,
    }
    .max(1e-6);
    let raw: Vec<(f64, f64)> = match kind {
        TimeFunctionKind::Table { dt, values } => values.iter().enumerate().map(|(k, &v)| (k as f64 * dt, v)).collect(),
        TimeFunctionKind::Points { points } => points.iter().map(|p| (p[0], p[1])).collect(),
        _ => (0..=4 * columns).map(|k| {
            let t = t_max * k as f64 / (4 * columns) as f64;
            (t, kind.value(t))
        }).collect(),
    };
    (t_max, decimate(raw, t_max, columns))
}

/// Keeps the smallest and largest point of each of `columns` time slots, in
/// time order, so long records draw quickly without losing their peaks.
pub(crate) fn decimate(raw: Vec<(f64, f64)>, t_max: f64, columns: usize) -> Vec<(f64, f64)> {
    if raw.len() <= 2 * columns || !(t_max > 0.0) {
        return raw;
    }
    let mut out = Vec::with_capacity(2 * columns + 2);
    let width = t_max / columns as f64;
    let mut k = 0;
    while k < raw.len() {
        let col = (raw[k].0 / width).floor();
        let mut lo = raw[k];
        let mut hi = raw[k];
        while k < raw.len() && (raw[k].0 / width).floor() == col {
            if raw[k].1 < lo.1 {
                lo = raw[k];
            }
            if raw[k].1 > hi.1 {
                hi = raw[k];
            }
            k += 1;
        }
        if lo.0 <= hi.0 {
            out.extend([lo, hi]);
        } else {
            out.extend([hi, lo]);
        }
    }
    out
}

/// A named, coloured series of (time, value) points.
type Series<'a> = (&'a str, egui::Color32, Vec<(f64, f64)>);

/// Line plot of one or more series against time.
pub(crate) fn time_plot(ui: &mut Ui, size: egui::Vec2, t_max: f64, series: &[Series<'_>], y_label: &str) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    painter.rect_filled(rect, 4.0, visuals.extreme_bg_color);
    let peak = series.iter().flat_map(|s| s.2.iter().map(|p| p.1.abs())).fold(0.0f64, f64::max).max(1e-12);
    let y_max = peak * 1.15;
    let inner = egui::Rect::from_min_max(rect.min + egui::vec2(58.0, 16.0), rect.max - egui::vec2(12.0, 20.0));
    let to_screen = |t: f64, v: f64| {
        egui::pos2(
            inner.left() + (t / t_max) as f32 * inner.width(),
            inner.center().y - (v / y_max) as f32 * inner.height() * 0.5,
        )
    };
    let weak = visuals.weak_text_color();
    let grid = egui::Stroke::new(0.5, weak.gamma_multiply(0.35));
    let axis = egui::Stroke::new(1.0, weak);
    let font = egui::FontId::proportional(10.0);
    // Time ticks at a round step (1, 2 or 5 × 10^k) giving about five intervals.
    let raw = t_max / 5.0;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10.0 * mag);
    let mut t = 0.0;
    while t <= t_max * (1.0 + 1e-9) {
        let x = to_screen(t, 0.0).x;
        painter.line_segment([egui::pos2(x, inner.top()), egui::pos2(x, inner.bottom())], grid);
        painter.text(egui::pos2(x, inner.bottom() + 3.0), egui::Align2::CENTER_TOP, fmt_num((t / step).round() * step), font.clone(), weak);
        t += step;
    }
    // Values at ±peak, three significant digits.
    let short = |v: f64| {
        let digits = (2 - v.abs().log10().floor() as i32).max(0) as usize;
        if (1e-3..1e5).contains(&v.abs()) { format!("{v:.digits$}") } else { format!("{v:.2e}") }
    };
    for v in [peak, -peak] {
        let y = to_screen(0.0, v).y;
        painter.line_segment([egui::pos2(inner.left(), y), egui::pos2(inner.right(), y)], grid);
        painter.text(egui::pos2(inner.left() - 4.0, y), egui::Align2::RIGHT_CENTER, short(v), font.clone(), weak);
    }
    painter.line_segment([to_screen(0.0, 0.0), to_screen(t_max, 0.0)], axis);
    painter.line_segment([inner.left_bottom(), inner.left_top()], axis);
    painter.text(egui::pos2(inner.left() - 4.0, inner.center().y), egui::Align2::RIGHT_CENTER, "0", font.clone(), weak);
    painter.text(egui::pos2(rect.left() + 4.0, rect.bottom() - 4.0), egui::Align2::LEFT_BOTTOM, "t (s)", font.clone(), weak);
    painter.text(egui::pos2(rect.left() + 4.0, rect.top() + 3.0), egui::Align2::LEFT_TOP, y_label, font.clone(), weak);
    let mut legend_x = inner.right();
    for (name, color, points) in series.iter().rev() {
        let pts: Vec<egui::Pos2> = points.iter().map(|&(t, v)| to_screen(t, v)).collect();
        painter.add(egui::Shape::line(pts, egui::Stroke::new(1.5, *color)));
        if series.len() > 1 {
            let r = painter.text(egui::pos2(legend_x, rect.top() + 3.0), egui::Align2::RIGHT_TOP, *name, font.clone(), *color);
            legend_x = r.left() - 10.0;
        }
    }
}
