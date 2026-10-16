//! Interaction diagram window of a designed concrete column (ACI 318-19 and
//! EN 1992-1-1): the P–M design strength curve at the moment direction of
//! the governing demand, or the M2–M3 contour at the governing axial force,
//! with the design actions of every design combination marked and the
//! governing one highlighted.

use super::{DesignKind, valid_run};
use crate::state::State;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, pos2, vec2};
use keystone_core::{FrameId, Quantity};
use keystone_design::concrete::{ColumnInteraction, project};
use keystone_io::tables::results::fmt_num;

/// Rays per side of the P–M curve and directions of the moment contour.
const CURVE_RAYS: usize = 90;
const CONTOUR_DIRECTIONS: usize = 144;

/// What the window plots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiagramView {
    /// P against the moment along the governing direction.
    #[default]
    PM,
    /// M3 against M2 at the governing axial force.
    MM,
}

/// Curves of one column, computed once per design run.
#[derive(Debug, Clone)]
pub struct DiagramData {
    pub interaction: ColumnInteraction,
    pub alpha: f64,
    /// (M, P) outline of the P–M curve.
    pub curve: Vec<[f64; 2]>,
    /// Axial force of the contour and its (M2, M3) outline.
    pub contour_p: f64,
    pub contour: Vec<[f64; 2]>,
}

impl DiagramData {
    pub fn new(interaction: ColumnInteraction) -> Self {
        let alpha = interaction.alpha();
        let curve = interaction.pm_curve(alpha, CURVE_RAYS).points;
        let contour_p = interaction.governing_demand().map_or(0.0, |g| g.design[0]);
        let contour = interaction.m_contour(contour_p, CONTOUR_DIRECTIONS);
        Self { interaction, alpha, curve, contour_p, contour }
    }
}

/// The interaction diagram window.
#[derive(Default)]
pub struct InteractionWindow {
    pub frame: Option<FrameId>,
    pub view: DiagramView,
    /// (frame, results revision, design revision) and the curves.
    pub(crate) cache: Option<((FrameId, u64, u64), Option<DiagramData>)>,
}

/// Opens the window for a column.
pub fn open(state: &mut State, frame: FrameId) {
    state.design_ui.interaction.frame = Some(frame);
}

/// Name of a combination of the concrete run (its own envelope combinations
/// in envelope mode).
fn name_of_source(state: &State, s: keystone_core::ResultSource) -> String {
    match valid_run(state, DesignKind::Concrete) {
        Some(run) => run.source_name(&state.model, s).to_string(),
        None => state.model.source_name(s).to_string(),
    }
}

/// True when the frame has interaction data in the current concrete run.
pub fn available(state: &State, frame: FrameId) -> bool {
    valid_run(state, DesignKind::Concrete).is_some_and(|r| r.column_interaction(frame).is_some())
}

/// The curves of a column (cached until the results or the design change).
pub fn data(state: &mut State, frame: FrameId) -> Option<DiagramData> {
    let key = (frame, state.results_rev, state.design.rev);
    if state.design_ui.interaction.cache.as_ref().is_none_or(|c| c.0 != key) {
        let d = valid_run(state, DesignKind::Concrete).and_then(|r| r.column_interaction(frame)).cloned().map(DiagramData::new);
        state.design_ui.interaction.cache = Some((key, d));
    }
    state.design_ui.interaction.cache.as_ref().and_then(|c| c.1.clone())
}

pub fn show(ctx: &egui::Context, state: &mut State) {
    let Some(frame) = state.design_ui.interaction.frame else { return };
    if !state.model.frames.contains(frame) {
        state.design_ui.interaction.frame = None;
        return;
    }
    let name = state.model.frames[frame].name.clone();
    let mut open = true;
    crate::util::dialog(ctx, format!("Interaction diagram - frame {name}"))
        .id(egui::Id::unique("design_interaction_diagram"))
        .open(&mut open)
        .default_size([620.0, 600.0])
        .resizable(true)
        .show(ctx, |ui| window_ui(ui, state, frame));
    if !open {
        state.design_ui.interaction.frame = None;
    }
}

fn window_ui(ui: &mut Ui, state: &mut State, frame: FrameId) {
    let Some(d) = data(state, frame) else {
        ui.label(RichText::new("No column design results for this member. Run the concrete design after the analysis.").weak());
        return;
    };
    let units = state.units();
    let inter = &d.interaction;
    let mut view = state.design_ui.interaction.view;
    ui.horizontal(|ui| {
        ui.selectable_value(&mut view, DiagramView::PM, "P–M curve");
        ui.selectable_value(&mut view, DiagramView::MM, "M2–M3 contour");
        ui.separator();
        ui.label(RichText::new(inter.code_label()).weak());
    });
    state.design_ui.interaction.view = view;
    let f = |v: f64| format!("{} {}", fmt_num(round4(units.to_display(Quantity::Force, v))), units.label(Quantity::Force));
    let m = |v: f64| format!("{} {}", fmt_num(round4(units.to_display(Quantity::Moment, v))), units.label(Quantity::Moment));
    let (cap_name, ten_name) = match inter.section.law {
        keystone_design::concrete::SectionLaw::Aci => ("φPn,max", "φPnt"),
        keystone_design::concrete::SectionLaw::Ec2(_) => ("NRd,0", "NRd,t"),
    };
    egui::Grid::new("interaction_header").num_columns(4).spacing([14.0, 2.0]).show(ui, |ui| {
        if let Some(g) = inter.governing_demand() {
            ui.label(RichText::new("Governing").weak());
            ui.label(format!("{} at x = {} {}", name_of_source(state, g.source), fmt_num(round4(units.to_display(Quantity::Length, g.station))), units.length.label()));
            ui.label(RichText::new("Ratio").weak());
            ui.label(RichText::new(format!("{:.3}", g.ratio)).strong().color(if g.ratio > 1.0 { FAIL } else { PASS }));
            ui.end_row();
            ui.label(RichText::new("P, M2, M3").weak());
            ui.label(format!("{}, {}, {}", f(g.design[0]), m(g.design[1]), m(g.design[2])));
            ui.label(RichText::new("Moment direction").weak());
            ui.label(format!("{:.1}° from M3", d.alpha.to_degrees()));
            ui.end_row();
        }
        ui.label(RichText::new(cap_name).weak());
        ui.label(f(inter.section.phi_pn_max()));
        ui.label(RichText::new(ten_name).weak());
        ui.label(f(-inter.section.phi_pnt()));
        ui.end_row();
    });
    let note = match view {
        DiagramView::PM => "Design strength curve in the plane of the governing moment direction (both signs of the moment). Other combinations are shown projected onto this plane; every ratio is from the full biaxial check.",
        DiagramView::MM => "Design strength contour at the governing axial force. Demands of other combinations are drawn at their own moments (their axial forces differ).",
    };
    ui.label(RichText::new(note).weak().size(11.0));
    let size = ui.available_size().max(vec2(300.0, 260.0));
    let (resp, painter) = ui.allocate_painter(size, Sense::hover());
    let visuals = ui.visuals().clone();
    let colors = PlotColors {
        text: visuals.text_color(),
        weak: visuals.weak_text_color(),
        grid: visuals.widgets.noninteractive.bg_stroke.color,
        curve: Color32::from_rgb(40, 110, 210),
        fill: Color32::from_rgba_unmultiplied(40, 110, 210, 28),
        background: visuals.extreme_bg_color,
    };
    let fu = Quantity::Force.si_per_unit(&units);
    let mu = Quantity::Moment.si_per_unit(&units);
    let hover = resp.hover_pos();
    let hovered = match view {
        DiagramView::PM => {
            let pts: Vec<[f64; 2]> = d.curve.iter().map(|p| [p[0] / mu, p[1] / fu]).collect();
            let demands: Vec<[f64; 2]> = inter.demands.iter().map(|x| {
                let p = project(&x.design, d.alpha);
                [p[0] / mu, p[1] / fu]
            }).collect();
            let labels = (format!("M ({})", units.label(Quantity::Moment)), format!("P ({})", units.label(Quantity::Force)));
            plot(&painter, resp.rect, &colors, &pts, &demands, inter, labels, false, hover)
        }
        DiagramView::MM => {
            // Horizontal M3, vertical M2, equal scales.
            let pts: Vec<[f64; 2]> = d.contour.iter().map(|p| [p[1] / mu, p[0] / mu]).collect();
            let demands: Vec<[f64; 2]> = inter.demands.iter().map(|x| [x.design[2] / mu, x.design[1] / mu]).collect();
            let unit = units.label(Quantity::Moment);
            plot(&painter, resp.rect, &colors, &pts, &demands, inter, (format!("M3 ({unit})"), format!("M2 ({unit})")), true, hover)
        }
    };
    if let Some(k) = hovered {
        let x = &inter.demands[k];
        let text = format!(
            "{} (x = {} {})\nP = {}\nM2 = {}\nM3 = {}\nratio {:.3}",
            name_of_source(state, x.source),
            fmt_num(round4(units.to_display(Quantity::Length, x.station))),
            units.length.label(),
            f(x.design[0]),
            m(x.design[1]),
            m(x.design[2]),
            x.ratio
        );
        resp.on_hover_text_at_pointer(text);
    }
    if view == DiagramView::MM && d.contour.is_empty() {
        ui.label(RichText::new("The governing axial force is outside the axial capacities: no contour.").weak());
    }
}

const PASS: Color32 = Color32::from_rgb(40, 160, 70);
const FAIL: Color32 = Color32::from_rgb(220, 50, 40);

struct PlotColors {
    text: Color32,
    weak: Color32,
    grid: Color32,
    curve: Color32,
    fill: Color32,
    background: Color32,
}

/// Rounds to 4 significant digits for labels.
fn round4(v: f64) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let p = 10f64.powi(3 - v.abs().log10().floor() as i32);
    (v * p).round() / p
}

/// A "nice" tick step (1, 2 or 5 × 10^k) for a span.
pub(crate) fn nice_step(span: f64, target: f64) -> f64 {
    if !(span > 0.0) || !span.is_finite() {
        return 1.0;
    }
    let raw = span / target.max(1.0);
    let mag = 10f64.powf(raw.log10().floor());
    let r = raw / mag;
    let k = if r < 1.5 {
        1.0
    } else if r < 3.5 {
        2.0
    } else if r < 7.5 {
        5.0
    } else {
        10.0
    };
    k * mag
}

/// Draws the outline and demand points; returns the demand under the pointer.
#[allow(clippy::too_many_arguments)]
fn plot(
    painter: &egui::Painter,
    rect: Rect,
    c: &PlotColors,
    outline: &[[f64; 2]],
    demands: &[[f64; 2]],
    inter: &ColumnInteraction,
    labels: (String, String),
    equal: bool,
    hover: Option<Pos2>,
) -> Option<usize> {
    let font = FontId::proportional(11.0);
    let area = Rect::from_min_max(rect.min + vec2(64.0, 8.0), rect.max - vec2(12.0, 40.0));
    painter.rect_filled(area, 2.0, c.background);
    // Data range with the origin, a margin and (optionally) equal scales.
    let (mut x0, mut x1, mut y0, mut y1) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for p in outline.iter().chain(demands) {
        if p[0].is_finite() && p[1].is_finite() {
            x0 = x0.min(p[0]);
            x1 = x1.max(p[0]);
            y0 = y0.min(p[1]);
            y1 = y1.max(p[1]);
        }
    }
    let pad = |a: &mut f64, b: &mut f64| {
        let s = (*b - *a).max(1e-9);
        *a -= 0.06 * s;
        *b += 0.06 * s;
    };
    pad(&mut x0, &mut x1);
    pad(&mut y0, &mut y1);
    if equal {
        let sx = (x1 - x0) / area.width() as f64;
        let sy = (y1 - y0) / area.height() as f64;
        let s = sx.max(sy);
        let (cx, cy) = (0.5 * (x0 + x1), 0.5 * (y0 + y1));
        x0 = cx - 0.5 * s * area.width() as f64;
        x1 = cx + 0.5 * s * area.width() as f64;
        y0 = cy - 0.5 * s * area.height() as f64;
        y1 = cy + 0.5 * s * area.height() as f64;
    }
    let to = |p: [f64; 2]| {
        pos2(
            area.min.x + ((p[0] - x0) / (x1 - x0)) as f32 * area.width(),
            area.max.y - ((p[1] - y0) / (y1 - y0)) as f32 * area.height(),
        )
    };
    // Grid and ticks.
    let grid = Stroke::new(1.0, c.grid.gamma_multiply(0.6));
    let sx = nice_step(x1 - x0, 6.0);
    let mut t = (x0 / sx).ceil() * sx;
    while t <= x1 {
        let x = to([t, y0]).x;
        painter.line_segment([pos2(x, area.min.y), pos2(x, area.max.y)], grid);
        painter.text(pos2(x, area.max.y + 3.0), Align2::CENTER_TOP, fmt_num(round4(if t.abs() < 1e-9 * sx { 0.0 } else { t })), font.clone(), c.weak);
        t += sx;
    }
    let sy = if equal { sx } else { nice_step(y1 - y0, 6.0) };
    let mut t = (y0 / sy).ceil() * sy;
    while t <= y1 {
        let y = to([x0, t]).y;
        painter.line_segment([pos2(area.min.x, y), pos2(area.max.x, y)], grid);
        painter.text(pos2(area.min.x - 4.0, y), Align2::RIGHT_CENTER, fmt_num(round4(if t.abs() < 1e-9 * sy { 0.0 } else { t })), font.clone(), c.weak);
        t += sy;
    }
    let axis = Stroke::new(1.2, c.weak);
    painter.line_segment([to([x0, 0.0]), to([x1, 0.0])], axis);
    painter.line_segment([to([0.0, y0]), to([0.0, y1])], axis);
    painter.text(pos2(area.center().x, rect.max.y - 4.0), Align2::CENTER_BOTTOM, labels.0, font.clone(), c.text);
    painter.text(pos2(area.min.x + 6.0, area.min.y + 4.0), Align2::LEFT_TOP, labels.1, font.clone(), c.text);
    // Outline: filled from the origin (star-shaped about it) and stroked.
    let pts: Vec<Pos2> = outline.iter().map(|p| to(*p)).collect();
    if pts.len() > 2 {
        let o = to([0.0, 0.0]);
        let mut mesh = egui::Mesh::default();
        for w in pts.windows(2) {
            let i = mesh.vertices.len() as u32;
            mesh.colored_vertex(o, c.fill);
            mesh.colored_vertex(w[0], c.fill);
            mesh.colored_vertex(w[1], c.fill);
            mesh.add_triangle(i, i + 1, i + 2);
        }
        painter.add(Shape::mesh(mesh));
        painter.add(Shape::line(pts, Stroke::new(2.0, c.curve)));
    }
    // Demands: all, then the governing one on top with its ratio.
    let mut hovered: Option<(usize, f32)> = None;
    let governing = inter.governing;
    for (k, p) in demands.iter().enumerate() {
        let at = to(*p);
        if !area.expand(4.0).contains(at) {
            continue;
        }
        let over = inter.demands[k].ratio > 1.0;
        let col = if over { FAIL } else { c.text.gamma_multiply(0.7) };
        if Some(k) != governing {
            painter.circle_stroke(at, 3.0, Stroke::new(1.2, col));
        }
        if let Some(h) = hover {
            let dist = h.distance(at);
            if dist < 8.0 && hovered.is_none_or(|b| dist < b.1) {
                hovered = Some((k, dist));
            }
        }
    }
    if let Some(k) = governing {
        let at = to(demands[k]);
        let r = inter.demands[k].ratio;
        let col = if r > 1.0 { FAIL } else { Color32::from_rgb(240, 140, 20) };
        // Ray from the origin through the governing demand. On the P–M curve
        // (its plane holds the governing demand) the ray meets the curve at
        // the capacity C = D/ratio, which is marked.
        if !equal && r > 1e-9 && r.is_finite() {
            let cp = to([demands[k][0] / r, demands[k][1] / r]);
            painter.line_segment([to([0.0, 0.0]), cp], Stroke::new(1.0, col.gamma_multiply(0.5)));
            painter.circle_stroke(cp, 4.0, Stroke::new(1.5, c.text));
            painter.text(cp + vec2(6.0, 4.0), Align2::LEFT_TOP, "C", font.clone(), c.weak);
        }
        painter.line_segment([to([0.0, 0.0]), at], Stroke::new(1.2, col.gamma_multiply(0.9)));
        painter.circle_filled(at, 5.5, col);
        painter.circle_stroke(at, 5.5, Stroke::new(1.5, c.text));
        let text = format!("governing, ratio {r:.3}");
        let galley = painter.layout_no_wrap(text, font.clone(), c.text);
        let size = galley.size();
        let mut pos = at + vec2(9.0, -size.y - 4.0);
        if pos.x + size.x > area.max.x {
            pos.x = at.x - 9.0 - size.x;
        }
        if pos.y < area.min.y {
            pos.y = at.y + 6.0;
        }
        let bg = Rect::from_min_size(pos, size).expand(2.0);
        painter.rect_filled(bg, 2.0, c.background.gamma_multiply(0.9));
        painter.galley(pos, galley, c.text);
    }
    hovered.map(|h| h.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_steps_are_round() {
        assert_eq!(nice_step(1000.0, 5.0), 200.0);
        assert_eq!(nice_step(7.0, 6.0), 1.0);
        assert_eq!(nice_step(3500.0, 6.0), 500.0);
        assert_eq!(round4(123_456.0), 123_500.0);
    }
}
