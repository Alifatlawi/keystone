//! Member diagrams (Display › Member diagrams…, or a double-click on a frame
//! in a result view): the internal force diagrams of one frame stacked over
//! a common x axis, with the value at any position. The pointer reads the
//! diagrams as it moves; a click (or a typed x) locks the position, as an
//! engineer reads a diagram with a ruler. Not modal: the model stays usable.

use crate::state::{ResultView, State, force_name};
use crate::viewport::probes::value_at;
use eframe::egui::{self, Color32, Context, Id, Pos2, RichText, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use keystone_core::{AxisNaming, FrameId, Quantity, ResultSource};
use keystone_solver::{FrameResult, StaticResult};

/// One diagram of the window: its name, quantity and values along the frame.
pub(crate) struct Curve {
    pub name: String,
    pub q: Quantity,
    pub stations: Vec<f64>,
    pub max: Vec<f64>,
    /// The minimum side of an envelope (`None`: one result).
    pub min: Option<Vec<f64>>,
}

impl Curve {
    /// Largest and smallest value with their positions.
    pub fn extremes(&self) -> ((f64, f64), (f64, f64)) {
        let mut hi = (f64::NEG_INFINITY, 0.0);
        let mut lo = (f64::INFINITY, 0.0);
        for (k, &x) in self.stations.iter().enumerate() {
            let a = self.max[k];
            let b = self.min.as_ref().map_or(a, |m| m[k]);
            if a > hi.0 {
                hi = (a, x);
            }
            if b < lo.0 {
                lo = (b, x);
            }
        }
        (hi, lo)
    }

    fn at(&self, x: f64) -> (f64, Option<f64>) {
        (value_at(&self.stations, |k| self.max[k], x), self.min.as_ref().map(|m| value_at(&self.stations, |k| m[k], x)))
    }
}

/// The diagrams of a frame: the six internal forces in the project's order
/// (EN N, Vz, Vy, MT, My, Mz; SAP P, V2, V3, T, M2, M3) and the deflection.
pub(crate) fn curves(state: &State, frame: FrameId, max: &StaticResult, min: &StaticResult) -> Option<Vec<Curve>> {
    let (a, b): (&FrameResult, &FrameResult) = (max.frames.get(&frame)?, min.frames.get(&frame)?);
    let envelope = !std::ptr::eq(max, min);
    let m = &state.model;
    let order: [usize; 6] = if crate::state::axis_naming(m) == AxisNaming::Sap { [0, 1, 2, 3, 4, 5] } else { [0, 2, 1, 3, 5, 4] };
    let mut out: Vec<Curve> = order
        .into_iter()
        .map(|c| Curve {
            name: force_name(m, c).to_string(),
            q: if c < 3 { Quantity::Force } else { Quantity::Moment },
            stations: a.stations.clone(),
            max: a.forces.iter().map(|v| v[c]).collect(),
            min: envelope.then(|| b.forces.iter().map(|v| v[c]).collect()),
        })
        .collect();
    let total = |d: &[f64; 3]| (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    out.push(Curve {
        name: format!("Deflection {}", crate::state::DeformComponent::Total.label(crate::state::axis_naming(m))),
        q: Quantity::Displacement,
        stations: a.stations.clone(),
        max: a.deflections.iter().map(total).collect(),
        min: None,
    });
    Some(out)
}

fn hover_id() -> Id {
    Id::unique("keystone_member_diagram_hover")
}

const POSITIVE: Color32 = Color32::from_rgba_premultiplied(26, 58, 79, 100);
const NEGATIVE: Color32 = Color32::from_rgba_premultiplied(80, 20, 7, 100);

/// One diagram strip; returns the x under the pointer when it is over the strip.
fn strip(ui: &mut Ui, curve: &Curve, length: f64, x: Option<f64>, state: &State) -> (Option<f64>, bool) {
    let u = state.units();
    let c = crate::theme::colors(ui);
    let width = ui.available_width().max(200.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 54.0), Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect(rect, 2.0, c.field, Stroke::new(1.0, c.line), StrokeKind::Inside);
    let plot = rect.shrink2(vec2(6.0, 6.0));
    let peak = curve.max.iter().chain(curve.min.iter().flatten()).fold(0.0f64, |p, v| p.max(v.abs()));
    let sx = |x: f64| plot.left() + plot.width() * (x / length.max(1e-12)) as f32;
    let one_sign = curve.min.is_none() && curve.max.iter().all(|v| *v >= -1e-12 * peak.max(1e-30));
    let zero_y = if one_sign { plot.bottom() } else { plot.center().y };
    let span = if one_sign { plot.height() } else { plot.height() / 2.0 };
    let sy = |v: f64| zero_y - if peak > 0.0 { (v / peak) as f32 * span } else { 0.0 };
    painter.line_segment([pos2(plot.left(), zero_y), pos2(plot.right(), zero_y)], Stroke::new(1.0, c.control_line));
    for (k, vals) in std::iter::once(&curve.max).chain(curve.min.iter()).enumerate() {
        let pts: Vec<Pos2> = curve.stations.iter().zip(vals).map(|(&x, &v)| pos2(sx(x), sy(v))).collect();
        let mut mesh = egui::Mesh::default();
        for w in 1..pts.len() {
            let (a, b) = (pts[w - 1], pts[w]);
            let fill = if vals[w - 1] + vals[w] >= 0.0 { POSITIVE } else { NEGATIVE };
            crate::viewport::tri(&mut mesh, pos2(a.x, zero_y), a, b, fill);
            crate::viewport::tri(&mut mesh, pos2(a.x, zero_y), b, pos2(b.x, zero_y), fill);
        }
        painter.add(Shape::mesh(mesh));
        painter.add(Shape::line(pts, Stroke::new(if k == 0 { 1.5 } else { 1.0 }, if k == 0 { c.text } else { c.text.gamma_multiply(0.6) })));
    }
    let hover = resp.hover_pos().filter(|p| plot.x_range().contains(p.x)).map(|p| (((p.x - plot.left()) / plot.width()) as f64 * length).clamp(0.0, length));
    if let Some(x) = x {
        let px = sx(x);
        painter.line_segment([pos2(px, rect.top()), pos2(px, rect.bottom())], Stroke::new(1.0, c.accent));
    }
    // Name and unit at the top left.
    painter.text(rect.left_top() + vec2(6.0, 3.0), egui::Align2::LEFT_TOP, format!("{} ({})", curve.name, u.label(curve.q)), egui::FontId::proportional(11.0), c.text.gamma_multiply(0.8));
    (hover, resp.clicked())
}

fn fmt(state: &State, q: Quantity, v: f64, peak: f64) -> String {
    let u = state.units();
    crate::util::fmt_result(&u, u.to_display(q, v), u.to_display(q, peak).abs(), q)
}

/// The window, while `state.probes.diagram` is set.
pub(crate) fn show(ctx: &Context, state: &mut State) {
    let Some(mut w) = state.probes.diagram else { return };
    if !state.model.frames.contains(w.frame) {
        state.probes.diagram = None;
        return;
    }
    let mut open = true;
    let res = state.results.clone();
    let sources = res.as_ref().map(|r| keystone_io::tables::results::static_sources(&state.model, r)).unwrap_or_default();
    let shown = match state.result_view {
        ResultView::Deformed(s) | ResultView::Forces(s, _) | ResultView::Reactions(s) | ResultView::AreaForces(s, _) => Some(s),
        _ => None,
    };
    let src: Option<ResultSource> = w.source.filter(|s| sources.iter().any(|x| x.0 == *s)).or(shown).or(sources.first().map(|x| x.0));
    let hover_x: Option<f64> = ctx.data(|d| d.get_temp(hover_id()));
    let mut new_hover = None;
    let frame_name = state.model.frames.name_of(w.frame).to_string();
    let length = state.model.frame_length(w.frame);
    crate::util::dialog(ctx, "Member diagrams").open(&mut open).default_width(560.0).resizable(true).show(ctx, |ui| {
        let u = state.units();
        let section = state.model.sections.name_of(state.model.frames[w.frame].section).to_string();
        ui.label(RichText::new(format!("{} {frame_name}   {section}   L = {} {}", crate::terms::object(&state.model, "Frame"), u.format(Quantity::Length, length), u.label(Quantity::Length))).strong());
        let Some(res) = res.as_ref() else {
            crate::theme::hint(ui, "Run the analysis to see the diagrams of this member.");
            return;
        };
        ui.horizontal(|ui| {
            ui.label("Case or combination");
            let name = src.and_then(|s| sources.iter().find(|x| x.0 == s)).map_or("none".to_string(), |x| x.1.clone());
            egui::ComboBox::from_id_salt("member_diagram_source").selected_text(name).width(220.0).show_ui(ui, |ui| {
                for (s, n) in &sources {
                    if ui.selectable_label(src == Some(*s), n).clicked() {
                        w.source = Some(*s);
                    }
                }
            });
        });
        let Some((max, min)) = src.and_then(|s| res.envelope(s)) else {
            crate::theme::hint(ui, "No static results for this member.");
            return;
        };
        let Some(curves) = curves(state, w.frame, max, min) else {
            crate::theme::hint(ui, "No results for this member.");
            return;
        };
        ui.horizontal(|ui| {
            ui.label("Position x");
            let mut x = w.x.or(hover_x).unwrap_or(0.0);
            let shown_x = u.to_display(Quantity::Length, x);
            let mut typed = shown_x;
            if ui.add(egui::DragValue::new(&mut typed).speed(0.01).range(0.0..=u.to_display(Quantity::Length, length)).suffix(format!(" {}", u.label(Quantity::Length)))).changed() {
                x = u.from_display(Quantity::Length, typed);
                w.x = Some(x);
            }
            for (label, at) in [("End i", 0.0), ("Middle", 0.5 * length), ("End j", length)] {
                if ui.small_button(label).clicked() {
                    w.x = Some(at);
                }
            }
            let locked = w.x.is_some();
            if ui.add_enabled(locked, egui::Button::new("Follow pointer").small()).on_hover_text("Read the diagrams where the pointer is (a click on a diagram locks the position again)").clicked() {
                w.x = None;
            }
        });
        let x = w.x.or(hover_x);
        for curve in &curves {
            let (h, clicked) = strip(ui, curve, length, x, state);
            if h.is_some() {
                new_hover = h;
            }
            if clicked {
                w.x = h;
            }
        }
        // The values at x and the extremes, numbers right-aligned, units in the header.
        ui.add_space(crate::theme::tokens().space_sm);
        let envelope = curves[0].min.is_some();
        let at = x.unwrap_or(0.0);
        egui::Grid::new("member_diagram_values").num_columns(if envelope { 6 } else { 5 }).striped(true).spacing([14.0, 3.0]).show(ui, |ui| {
            let mut header = vec![format!("At x = {} {}", u.format(Quantity::Length, at), u.label(Quantity::Length))];
            if envelope {
                header.extend(["Max".to_string(), "Min".to_string()]);
            } else {
                header.push("Value".into());
            }
            header.extend(["Largest".to_string(), "Smallest".to_string(), "Unit".to_string()]);
            for (k, h) in header.iter().enumerate() {
                if k == 0 || k + 1 == header.len() {
                    ui.label(RichText::new(h).weak());
                } else {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(h).weak()));
                }
            }
            ui.end_row();
            for c in &curves {
                let peak = c.max.iter().chain(c.min.iter().flatten()).fold(0.0f64, |p, v| p.max(v.abs()));
                let (v, vmin) = c.at(at);
                let ((hi, xh), (lo, xl)) = c.extremes();
                let num = |ui: &mut Ui, text: String| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.monospace(text));
                };
                ui.label(&c.name);
                num(ui, fmt(state, c.q, v, peak));
                if envelope {
                    num(ui, vmin.map_or(String::new(), |m| fmt(state, c.q, m, peak)));
                }
                num(ui, format!("{} @ {}", fmt(state, c.q, hi, peak), u.format(Quantity::Length, xh)));
                num(ui, format!("{} @ {}", fmt(state, c.q, lo, peak), u.format(Quantity::Length, xl)));
                ui.label(RichText::new(u.label(c.q)).weak());
                ui.end_row();
            }
        });
        crate::theme::hint(ui, "Move the pointer over a diagram to read it; click to lock the position. Deflections are global displacements (with the supports' movement).");
    });
    ctx.data_mut(|d| match new_hover {
        Some(x) => {
            d.insert_temp(hover_id(), x);
        }
        None => d.remove::<f64>(hover_id()),
    });
    state.probes.diagram = open.then_some(w);
}

/// Clicks on a strip area of `rect` (for tests): the x under a screen point.
#[cfg(test)]
fn x_of(rect: egui::Rect, p: Pos2, length: f64) -> f64 {
    let plot = rect.shrink2(vec2(6.0, 6.0));
    (((p.x - plot.left()) / plot.width()) as f64 * length).clamp(0.0, length)
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::templates;

    #[test]
    fn curves_of_a_beam_follow_the_project_naming() {
        let mut s = State::new(templates::portal_frame_2d(1, 6.0, 1, 3.0));
        s.session.analyze().unwrap();
        let res = s.results.clone().unwrap();
        let src = keystone_io::tables::results::static_sources(&s.model, &res)[0].0;
        let (max, min) = res.envelope(src).unwrap();
        let f = s.model.frames.ids().next().unwrap();
        let c = curves(&s, f, max, min).unwrap();
        assert_eq!(c.len(), 7);
        assert!(c[6].name.starts_with("Deflection"));
        let names: Vec<&str> = c[..6].iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["P", "V2", "V3", "T", "M2", "M3"]);
        // The extremes are values of the curve, at its stations.
        for curve in &c {
            let ((hi, xh), (lo, xl)) = curve.extremes();
            assert!(hi >= lo);
            assert!(curve.stations.contains(&xh) && curve.stations.contains(&xl));
            assert_eq!(curve.at(xh).0, value_at(&curve.stations, |k| curve.max[k], xh));
        }
        let r = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(212.0, 54.0));
        assert_eq!(x_of(r, pos2(6.0, 10.0), 6.0), 0.0);
        assert_eq!(x_of(r, pos2(106.0, 10.0), 6.0), 3.0);
    }
}
