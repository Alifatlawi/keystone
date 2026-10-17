//! Result lines in the model windows: the line, and while a result is shown
//! the diagram of its quantity along it (drawn off the areas along their
//! local 3 axis, or in their plane where local 3 points at the viewer, as in
//! a plan view), with the extreme value and the integral; and Draw › Result
//! line (a line dragged in a plan or elevation view).

use super::*;
use keystone_solver::post::LineDiagram;

pub(crate) const COLOR: Color32 = Color32::from_rgb(0, 160, 150);

/// Height of the largest value of a diagram on screen (points).
const HEIGHT: f32 = 42.0;

/// The value and integral texts of a diagram in display units.
pub(crate) fn texts(state: &State, q: LineQuantity, d: &LineDiagram, covered: f64) -> (String, String) {
    let u = state.units();
    let ((vu, vq), int) = keystone_io::tables::results::line_quantity_units(q, &u);
    let peak = u.to_display(vq, d.max.abs().max(d.min.abs()));
    let ext = d.extreme().map_or(0.0, |s| s.value);
    let value = format!("{} {}", crate::util::fmt_result(&u, u.to_display(vq, ext), peak, vq), vu);
    let total = match (int, d.integral) {
        (Some((iu, iq)), Some(v)) => format!("∫ {} {iu}", crate::util::fmt_result(&u, u.to_display(iq, v), 0.0, iq)),
        (None, Some(v)) if covered > 0.0 => format!("mean {} {vu}", crate::util::fmt_result(&u, u.to_display(vq, v / covered), peak, vq)),
        _ => String::new(),
    };
    (value, total)
}

/// Draws every result line, with its diagram for the result shown.
pub(crate) fn draw(painter: &egui::Painter, state: &State, project: &dyn Fn([f64; 3]) -> Option<Pos2>, pal: &Palette) {
    if !state.display.show_result_lines || state.model.result_lines.is_empty() {
        return;
    }
    let tol = state.model.merge_tolerance();
    let in_view = |p: [f64; 3]| state.view.contains(&state.model.grid, p, tol.max(1e-6) * 1e3);
    let src = super::section_cuts::shown_source(state).filter(|_| state.results.is_some());
    let geometry = state.post.line_geometry(&state.session);
    let results = src.map(|_| state.post.lines(&state.session));
    let font = egui::FontId::monospace(11.0);
    let label = |pos: Pos2, text: String| {
        if text.is_empty() {
            return;
        }
        let galley = painter.layout_no_wrap(text, font.clone(), COLOR);
        let bg = egui::Rect::from_min_size(pos, galley.size()).expand(2.0);
        painter.rect_filled(bg, 2.0, pal.background.gamma_multiply(0.85));
        painter.galley(pos, galley, COLOR);
    };
    for (id, g) in geometry.iter() {
        let Some(line) = state.model.result_lines.get(*id) else { continue };
        let Ok(g) = g else { continue };
        if !g.segments.iter().any(|s| in_view(s.a) || in_view(s.b)) {
            continue;
        }
        for seg in &g.segments {
            if let (Some(a), Some(b)) = (project(seg.a), project(seg.b)) {
                painter.add(Shape::dashed_line(&[a, b], Stroke::new(1.5, COLOR), 10.0, 3.0));
            }
        }
        let first = g.segments.first().map(|s| s.a);
        let diagrams: Vec<&LineDiagram> = match (&results, src) {
            (Some(r), Some(src)) => r.iter().find(|l| l.line == *id).map(|l| l.diagrams_of(src)).unwrap_or_default(),
            _ => Vec::new(),
        };
        if diagrams.is_empty() {
            if let Some(p) = first.and_then(project) {
                label(p + egui::vec2(6.0, 6.0), line.name.clone());
            }
            continue;
        }
        let peak = diagrams.iter().map(|d| d.max.abs().max(d.min.abs())).fold(0.0f64, f64::max);
        if !(peak > 0.0) {
            continue;
        }
        let span = g.length.max(1e-6) * 0.01;
        for d in &diagrams {
            for (seg, samples) in g.segments.iter().zip(&d.samples) {
                // Screen direction of the diagram's ordinate.
                let Some(base) = project(seg.a) else { continue };
                let along = |v: [f64; 3]| project([seg.a[0] + v[0] * span, seg.a[1] + v[1] * span, seg.a[2] + v[2] * span]).map(|p| p - base);
                let (Some(up), Some(normal)) = (along(seg.up()), along(seg.normal())) else { continue };
                let dir = if up.length() >= 0.3 * normal.length() { up } else { normal };
                if dir.length() <= 1e-6 {
                    continue;
                }
                let dir = dir.normalized();
                let pts: Vec<(Pos2, Pos2)> = samples
                    .iter()
                    .filter_map(|s| {
                        let p = project(s.point)?;
                        Some((p, p + dir * (s.value / peak) as f32 * HEIGHT))
                    })
                    .collect();
                for w in pts.windows(2) {
                    let quad = vec![w[0].0, w[1].0, w[1].1, w[0].1];
                    painter.add(Shape::convex_polygon(quad, COLOR.gamma_multiply(0.3), Stroke::NONE));
                }
                let outline: Vec<Pos2> = pts.iter().map(|p| p.1).collect();
                if outline.len() >= 2 {
                    painter.add(Shape::line(outline, Stroke::new(2.0, COLOR)));
                }
                for p in [pts.first(), pts.last()].into_iter().flatten() {
                    painter.line_segment([p.0, p.1], Stroke::new(1.0, COLOR));
                }
            }
            // The extreme value at its point; the line's name and integral at its start.
            let (value, total) = texts(state, line.quantity, d, g.covered);
            if let Some(s) = d.extreme().and_then(|s| project(s.point).map(|p| (s, p))) {
                let step = if d.step.is_empty() { String::new() } else { format!("{} ", d.step) };
                label(s.1 + egui::vec2(4.0, if d.step == "Min" { 4.0 } else { -16.0 }), format!("{step}{value}"));
            }
            if d.step != "Min" {
                if let Some(p) = first.and_then(project) {
                    label(p + egui::vec2(6.0, 6.0), format!("{} {}  {total}", line.name, line.quantity.label()));
                }
            }
        }
    }
}

/// The result line drawn from `a` to `b` (model points in the active plan
/// or elevation): projected along the view direction, on the areas lying in
/// the window's plane (a plan's slabs, an elevation's walls) when there are
/// any, else on every area it crosses over the window's depth.
pub(crate) fn line_through(state: &State, a: [f64; 3], b: [f64; 3]) -> Option<ResultLine> {
    let (axis, value) = state.view.coordinate(&state.model.grid)?;
    let projection = ProjectionAxis::ALL[axis];
    let mut line = ResultLine::new(state.session.next_result_line_name(), a, b, projection);
    if line.length() <= state.model.merge_tolerance() {
        return None;
    }
    let tol = keystone_core::model::storeys::levels::level_tolerance(&state.model);
    let m = &state.model;
    line.areas = m.areas.iter().filter(|(_, ar)| ar.joints.iter().all(|&j| (m.joints[j].position[axis] - value).abs() <= tol)).map(|(id, _)| id).collect();
    Some(line)
}
