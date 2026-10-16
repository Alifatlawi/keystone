//! Clip plane and section box outlines, and the axes triad.

use super::*;

/// Colour of the clip plane and section box outlines.
const CLIP_COLOR: Color32 = Color32::from_rgb(70, 200, 235);

/// Outlines of the active clip planes (rectangles over the model extents) and
/// of the section box, dashed.
pub(crate) fn draw_clip_outlines(painter: &egui::Painter, state: &State, rect: Rect) {
    let cam = &state.camera;
    let clip = &state.clip;
    let (mut lo, mut hi) = state.model.bounds();
    if !lo.iter().chain(&hi).all(|v| v.is_finite()) {
        (lo, hi) = ([0.0; 3], [1.0; 3]);
    }
    let pad = 0.04 * keystone_core::distance(lo, hi).max(1.0);
    let stroke = Stroke::new(1.5, CLIP_COLOR);
    let dashed = |a: [f64; 3], b: [f64; 3]| {
        if let Some((sa, sb)) = cam.project_segment(rect, a, b) {
            painter.add(Shape::dashed_line(&[sa, sb], stroke, 7.0, 4.0));
        }
    };
    for p in clip.planes.iter().filter(|p| p.enabled) {
        let axis = p.axis.min(2);
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let corner = |su: f64, sv: f64| {
            let mut c = [0.0; 3];
            c[axis] = p.value;
            c[u] = su;
            c[v] = sv;
            c
        };
        let (u0, u1, v0, v1) = (lo[u] - pad, hi[u] + pad, lo[v] - pad, hi[v] + pad);
        let c = [corner(u0, v0), corner(u1, v0), corner(u1, v1), corner(u0, v1)];
        for k in 0..4 {
            dashed(c[k], c[(k + 1) % 4]);
        }
        if let Some(at) = cam.project_checked(rect, c[2]) {
            let side = if p.keep_above { ">" } else { "<" };
            let value = fmt_num(state.units().to_display(Quantity::Length, p.value));
            painter.text(at + vec2(4.0, -4.0), Align2::LEFT_BOTTOM, format!("{} {side} {value}", ["X", "Y", "Z"][axis]), FontId::proportional(11.0), CLIP_COLOR);
        }
    }
    if clip.section_box.enabled {
        for (a, b) in clip.section_box.edges() {
            dashed(a, b);
        }
    }
}

pub(crate) fn draw_axes_triad(painter: &egui::Painter, rect: Rect, cam: &crate::viewport::camera::Camera) {
    let origin = rect.left_bottom() + vec2(34.0, -34.0);
    let probe = Rect::from_center_size(pos2(0.0, 0.0), vec2(2.0, 2.0));
    let mut c = *cam;
    c.target = [0.0; 3];
    c.scale = 1.0;
    c.perspective = false;
    let o = c.project(probe, [0.0; 3]);
    for (k, (name, color)) in [("X", Color32::from_rgb(230, 80, 80)), ("Y", Color32::from_rgb(80, 200, 100)), ("Z", Color32::from_rgb(90, 150, 255))].into_iter().enumerate() {
        let mut d = [0.0; 3];
        d[k] = 1.0;
        let v = (c.project(probe, d) - o) * 22.0;
        painter.arrow(origin, v, Stroke::new(1.8, color));
        painter.text(origin + v * 1.25, Align2::CENTER_CENTER, name, FontId::proportional(11.0), color);
    }
}
