//! Painting of guide lines, the work plane, snap markers and the drawing readouts.

use super::*;

struct AidColors {
    marker: Color32,
    guide: Color32,
    plane: Color32,
    text: Color32,
    label_bg: Color32,
}

fn colors(background: Color32) -> AidColors {
    if crate::viewport::luminance(background) < 0.25 {
        AidColors {
            marker: Color32::from_rgb(120, 235, 110),
            guide: Color32::from_rgb(90, 200, 235),
            plane: Color32::from_rgb(110, 160, 230),
            text: Color32::from_rgb(230, 235, 240),
            label_bg: Color32::from_rgba_unmultiplied(20, 26, 34, 225),
        }
    } else {
        AidColors {
            marker: Color32::from_rgb(10, 140, 40),
            guide: Color32::from_rgb(0, 125, 175),
            plane: Color32::from_rgb(60, 110, 190),
            text: Color32::from_rgb(20, 25, 35),
            label_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 230),
        }
    }
}

/// Guide lines as dashed lines (in every window that shows them).
pub fn paint_guides(painter: &Painter, state: &State, rect: Rect) {
    if state.aids.guides.is_empty() {
        return;
    }
    let c = colors(state.background);
    let (reach, bounds) = (guide_reach(state), scene_box(state));
    for g in visible_guides(state) {
        let Some((a, b)) = guide_extent(g, reach, bounds) else { continue };
        if let Some((sa, sb)) = state.camera.project_segment(rect, a.to_array(), b.to_array()) {
            if let Some((sa, sb)) = clip_segment(sa, sb, rect.expand(4.0)) {
                painter.extend(Shape::dashed_line(&[sa, sb], Stroke::new(1.2, c.guide), 9.0, 5.0));
            }
        }
    }
    // Points picked so far for a new guide line or work plane.
    if let Some(p @ (Picking::Guide(_) | Picking::WorkPlane(_) | Picking::SelectPlane(_) | Picking::SelectPlanePolygon(_))) = &state.aids.picking {
        let polygon = matches!(p, Picking::SelectPlanePolygon(_));
        let p = p.points();
        let screen: Vec<Option<egui::Pos2>> = p.iter().map(|q| state.camera.project_checked(rect, *q)).collect();
        for s in screen.iter().flatten() {
            painter.circle_stroke(*s, 4.5, Stroke::new(1.5, c.guide));
        }
        if polygon {
            // The boundary so far, dashed back to the first corner.
            for w in screen.windows(2) {
                if let (Some(a), Some(b)) = (w[0], w[1]) {
                    painter.line_segment([a, b], Stroke::new(1.5, c.guide));
                }
            }
            if let (true, Some(Some(a)), Some(Some(b))) = (screen.len() >= 3, screen.last(), screen.first()) {
                painter.extend(Shape::dashed_line(&[*a, *b], Stroke::new(1.0, c.guide), 6.0, 4.0));
            }
        }
    }
}

/// The work plane as a faint rectangle over the model extents (3D window).
pub fn paint_work_plane(painter: &Painter, state: &State, rect: Rect, h: Option<Pos2>) {
    if state.view != ViewPlane::ThreeD || !state.aids.show_work_plane {
        return;
    }
    let plane = drawing_plane(state, rect, h);
    let (lo, hi) = scene_box(state);
    let margin = (hi - lo).length().max(1.0) * 0.06;
    let (lo, hi) = (lo - DVec3::splat(margin), hi + DVec3::splat(margin));
    let (mut a0, mut a1, mut b0, mut b1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for k in 0..8 {
        let corner = DVec3::new([lo.x, hi.x][k & 1], [lo.y, hi.y][(k >> 1) & 1], [lo.z, hi.z][(k >> 2) & 1]);
        let (a, b) = plane.local(corner);
        (a0, a1, b0, b1) = (a0.min(a), a1.max(a), b0.min(b), b1.max(b));
    }
    let corners = [plane.point(a0, b0), plane.point(a1, b0), plane.point(a1, b1), plane.point(a0, b1)];
    let cam = state.camera;
    if corners.iter().any(|p| cam.depth(rect, p.to_array()) < cam.near_depth(rect)) {
        return;
    }
    let pts: Vec<Pos2> = corners.iter().map(|p| cam.project(rect, p.to_array())).collect();
    let c = colors(state.background);
    let mut mesh = egui::Mesh::default();
    for p in &pts {
        mesh.colored_vertex(*p, c.plane.gamma_multiply(0.10));
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
    let mut outline = pts.clone();
    outline.push(pts[0]);
    painter.add(Shape::line(outline, Stroke::new(1.0, c.plane.gamma_multiply(0.7))));
    let units = state.units();
    let f = |v: f64| fmt_num(units.to_display(Quantity::Length, v));
    let n = plane.normal();
    let label = if n.abs().abs_diff_eq(DVec3::Z, 1e-9) {
        format!("Work plane Z = {} {}", f(plane.origin.z), units.length.label())
    } else if n.abs().abs_diff_eq(DVec3::Y, 1e-9) {
        format!("Work plane Y = {} {}", f(plane.origin.y), units.length.label())
    } else if n.abs().abs_diff_eq(DVec3::X, 1e-9) {
        format!("Work plane X = {} {}", f(plane.origin.x), units.length.label())
    } else {
        "Work plane (3 points)".to_string()
    };
    let at = pts.iter().copied().max_by(|a, b| (a.y - a.x * 0.2).total_cmp(&(b.y - b.x * 0.2))).unwrap_or(pts[0]);
    painter.text(at + vec2(6.0, 4.0), Align2::LEFT_TOP, label, FontId::proportional(11.0), c.plane);
}

/// The marker glyph of a snap kind centred at `at`.
pub fn paint_marker(painter: &Painter, at: Pos2, kind: SnapKind, color: Color32) {
    let s = Stroke::new(1.8, color);
    let r = 6.0;
    let line = |a: Vec2, b: Vec2| painter.line_segment([at + a, at + b], s);
    match kind {
        SnapKind::Joint => {
            painter.rect_stroke(Rect::from_center_size(at, Vec2::splat(2.0 * r)), 0.0, s, egui::StrokeKind::Middle);
        }
        SnapKind::End => {
            painter.rect_filled(Rect::from_center_size(at, Vec2::splat(1.5 * r)), 0.0, color);
        }
        SnapKind::Grid => {
            line(vec2(-r - 2.0, 0.0), vec2(r + 2.0, 0.0));
            line(vec2(0.0, -r - 2.0), vec2(0.0, r + 2.0));
            painter.circle_stroke(at, r * 0.6, s);
        }
        SnapKind::Midpoint => {
            let pts = vec![at + vec2(0.0, -r - 1.0), at + vec2(r + 1.0, r), at + vec2(-r - 1.0, r)];
            painter.add(Shape::closed_line(pts, s));
        }
        SnapKind::EdgeMidpoint => {
            // A small filled triangle on a wide bar (the edge).
            let pts = vec![at + vec2(0.0, -r), at + vec2(r * 0.8, r * 0.4), at + vec2(-r * 0.8, r * 0.4)];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
            line(vec2(-r - 4.0, r * 0.4 + 2.5), vec2(r + 4.0, r * 0.4 + 2.5));
        }
        SnapKind::Intersection => {
            line(vec2(-r, -r), vec2(r, r));
            line(vec2(-r, r), vec2(r, -r));
        }
        SnapKind::Perpendicular => {
            line(vec2(-r, r), vec2(r, r));
            line(vec2(-r, r), vec2(-r, -r));
            line(vec2(-r, 0.0), vec2(0.0, 0.0));
            line(vec2(0.0, 0.0), vec2(0.0, r));
        }
        SnapKind::OnLine => {
            // Hourglass: two triangles tip to tip.
            painter.add(Shape::closed_line(vec![at + vec2(-r, -r), at + vec2(r, -r), at + vec2(-r, r), at + vec2(r, r)], s));
        }
        SnapKind::OnGuide => {
            let pts = vec![at + vec2(0.0, -r - 1.0), at + vec2(r + 1.0, 0.0), at + vec2(0.0, r + 1.0), at + vec2(-r - 1.0, 0.0)];
            painter.add(Shape::closed_line(pts, s));
            painter.circle_filled(at, 1.8, color);
        }
        SnapKind::WorkPlane => {
            line(vec2(-r, 0.0), vec2(-2.0, 0.0));
            line(vec2(2.0, 0.0), vec2(r, 0.0));
            line(vec2(0.0, -r), vec2(0.0, -2.0));
            line(vec2(0.0, 2.0), vec2(0.0, r));
        }
        // Background (DXF) snaps: the model marks, hollow, with a dot.
        SnapKind::BackgroundEnd => {
            painter.rect_stroke(Rect::from_center_size(at, Vec2::splat(1.5 * r)), 0.0, s, egui::StrokeKind::Middle);
            painter.circle_filled(at, 1.6, color);
        }
        SnapKind::BackgroundMid => {
            let pts = vec![at + vec2(0.0, -r), at + vec2(r, r * 0.8), at + vec2(-r, r * 0.8)];
            painter.add(Shape::closed_line(pts, s));
            painter.circle_filled(at, 1.6, color);
        }
        SnapKind::BackgroundCentre => {
            painter.circle_stroke(at, r, s);
            line(vec2(-r * 0.5, 0.0), vec2(r * 0.5, 0.0));
            line(vec2(0.0, -r * 0.5), vec2(0.0, r * 0.5));
        }
    }
}

fn label_box(painter: &Painter, at: Pos2, text: String, c: &AidColors) -> Rect {
    let galley = painter.layout_no_wrap(text, FontId::proportional(11.5), c.text);
    let r = Rect::from_min_size(at, galley.size()).expand2(vec2(4.0, 2.0));
    painter.rect_filled(r, 3.0, c.label_bg);
    painter.rect_stroke(r, 3.0, Stroke::new(0.8, c.marker.gamma_multiply(0.6)), egui::StrokeKind::Inside);
    painter.galley(at, galley, c.text);
    r
}

/// The snap marker, its label and, while drawing a frame, the rubber band
/// readout (length and angle) and the typed length.
pub fn paint_feedback(painter: &Painter, state: &State, rect: Rect, hit: &SnapHit, h: Pos2) {
    let c = colors(state.background);
    let cam = state.camera;
    let Some(sp) = cam.project_checked(rect, hit.point) else { return };
    paint_marker(painter, sp, hit.kind, c.marker);
    let units = state.units();
    let len_label = units.length.label();
    let f = |v: f64| fmt_num(units.to_display(Quantity::Length, v));
    let mut lines = Vec::new();
    let in_2d = state.view != ViewPlane::ThreeD;
    if !(hit.kind == SnapKind::WorkPlane && in_2d && !hit.constrained) {
        let mut text = hit.kind.label().to_string();
        if hit.constrained {
            text = if hit.kind == SnapKind::WorkPlane { "Angle held (Shift)".into() } else { format!("{text}, angle held") };
        }
        lines.push(text);
    }
    if let Some(from) = previous_point(state).filter(|_| state.tool == Tool::DrawFrame || state.aids.picking.is_some()) {
        let (a, b) = (v3(from), v3(hit.point));
        if (b - a).length() > state.model.merge_tolerance() {
            let plane = drawing_plane(state, rect, Some(h));
            let angle = plane_angle(&plane, a, b);
            lines.push(format!("L = {} {len_label}   {}°", f((b - a).length()), fmt_num((angle * 100.0).round() / 100.0)));
        }
    }
    if !state.aids.typed.is_empty() {
        lines.push(format!("Length: {}_  (Enter)", state.aids.typed));
    }
    // Below and right of the pointer, flipped to stay inside the window.
    let font = FontId::proportional(11.5);
    let size = lines.iter().fold(Vec2::ZERO, |acc, t| {
        let g = painter.layout_no_wrap(t.clone(), font.clone(), c.text).size();
        vec2(acc.x.max(g.x + 8.0), acc.y + g.y + 7.0)
    });
    let mut at = h + vec2(18.0, 16.0);
    if at.x + size.x > rect.right() - 2.0 {
        at.x = h.x - 12.0 - size.x;
    }
    if at.y + size.y > rect.bottom() - 2.0 {
        at.y = h.y - 10.0 - size.y;
    }
    for text in lines {
        let r = label_box(painter, at + vec2(4.0, 2.0), text, &c);
        at.y = r.bottom() + 3.0;
    }
}

/// Status line text for a snap: "Midpoint: (3, 0, 3.5) m".
pub fn status_text(state: &State, hit: &SnapHit) -> String {
    let units = state.units();
    let f = |v: f64| fmt_num(units.to_display(Quantity::Length, v));
    let p = hit.point;
    format!("{}: ({}, {}, {}) {}", hit.kind.label(), f(p[0]), f(p[1]), f(p[2]), units.length.label())
}
