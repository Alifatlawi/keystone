//! Openings in the model windows: each opening hatched inside its outline
//! (over the solid view too), the opening under the pointer, box selection,
//! and the fill triangles of areas that are polygons or have openings.

use super::*;
use std::sync::Arc;

/// Triangles (corner positions) of each area that needs them.
pub(crate) type Fills = HashMap<AreaId, Vec<[[f64; 3]; 3]>>;

/// Fill triangles of areas that are not plain triangles or quadrilaterals
/// (polygon areas, areas cut by openings), per model revision.
#[derive(Default)]
pub(crate) struct OpeningCache {
    fills: Option<(u64, Arc<Fills>)>,
}

impl OpeningCache {
    pub(crate) fn fills(&mut self, state: &State) -> Arc<Fills> {
        if self.fills.as_ref().is_none_or(|(rev, _)| *rev != state.model_rev) {
            let m = &state.model;
            let map: Fills = m
                .areas
                .iter()
                .filter(|(id, a)| a.joints.len() > 4 || (!m.openings.is_empty() && !m.area_openings(*id).is_empty()))
                .map(|(id, _)| (id, render::mesh_builder::area_triangles(m, id)))
                .collect();
            self.fills = Some((state.model_rev, Arc::new(map)));
        }
        self.fills.as_ref().expect("fills").1.clone()
    }
}

/// Screen polygon of opening `id` when all its corners are shown in this window.
fn screen_polygon(state: &State, rect: Rect, id: OpeningId) -> Option<Vec<Pos2>> {
    let m = &state.model;
    let tol = m.merge_tolerance();
    let cam = &state.camera;
    let pts = m.opening_points(id)?;
    if pts.len() < 3 || pts.iter().any(|&p| !state.view.contains(&m.grid, p, tol) || cam.depth(rect, p) < cam.near_depth(rect)) {
        return None;
    }
    Some(pts.iter().map(|p| cam.project(rect, *p)).collect())
}

fn contains(poly: &[Pos2], p: Pos2) -> bool {
    let mut inside = false;
    let n = poly.len();
    for k in 0..n {
        let (a, b) = (poly[k], poly[(k + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

fn screen_area(poly: &[Pos2]) -> f32 {
    let n = poly.len();
    (0..n).map(|k| poly[k].x * poly[(k + 1) % n].y - poly[(k + 1) % n].x * poly[k].y).sum::<f32>().abs() * 0.5
}

/// Hatch lines at 45° every `gap` pixels clipped to a screen polygon.
pub(crate) fn hatch(painter: &egui::Painter, poly: &[Pos2], gap: f32, stroke: Stroke) {
    let n = poly.len();
    if n < 3 {
        return;
    }
    // Lines x − y = c.
    let cs: Vec<f32> = poly.iter().map(|p| p.x - p.y).collect();
    let (lo, hi) = cs.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), &c| (a.min(c), b.max(c)));
    if !(hi - lo).is_finite() || hi - lo > 1.0e5 {
        return;
    }
    let mut c = (lo / gap).ceil() * gap;
    while c < hi {
        let mut ts: Vec<f32> = Vec::new();
        for k in 0..n {
            let (a, b) = (poly[k], poly[(k + 1) % n]);
            let (ca, cb) = (a.x - a.y, b.x - b.y);
            if (ca < c) != (cb < c) {
                let t = (c - ca) / (cb - ca);
                ts.push(a.y + (b.y - a.y) * t);
            }
        }
        ts.sort_by(f32::total_cmp);
        for pair in ts.chunks_exact(2) {
            painter.line_segment([pos2(c + pair[0], pair[0]), pos2(c + pair[1], pair[1])], stroke);
        }
        c += gap;
    }
}

/// Draws the openings shown in this window, hatched; returns the one under
/// the pointer (`hover`), the smallest on screen.
pub(crate) fn draw(painter: &egui::Painter, state: &State, rect: Rect, pal: &Palette, hover: Option<Pos2>) -> Option<OpeningId> {
    let m = &state.model;
    if m.openings.is_empty() || !state.display.show_areas {
        return None;
    }
    let mut shown: Vec<(OpeningId, Vec<Pos2>)> = m.openings.ids().filter_map(|id| screen_polygon(state, rect, id).map(|s| (id, s))).collect();
    let hovered = hover.and_then(|h| {
        shown.iter().filter(|(_, s)| contains(s, h)).min_by(|a, b| screen_area(&a.1).total_cmp(&screen_area(&b.1))).map(|x| x.0)
    });
    shown.sort_by_key(|(id, _)| state.selection.openings.contains(id));
    // Colour by group: an opening takes the colour of its first coloured group.
    let group_colour = |id: OpeningId| -> Option<Color32> {
        if state.display.color_mode != keystone_render::ColorMode::Group {
            return None;
        }
        let shown = crate::selection::coloured_groups(state);
        m.groups.iter().find(|(g, x)| shown.contains(g) && x.objects.openings.contains(&id)).map(|(_, x)| Color32::from_rgb(x.color[0], x.color[1], x.color[2]))
    };
    for (id, screen) in &shown {
        let selected = state.selection.openings.contains(id);
        let base = group_colour(*id).unwrap_or(pal.text);
        let color = if selected { pal.selected } else { base.gamma_multiply(if hovered == Some(*id) { 0.9 } else { 0.6 }) };
        if selected {
            fill_polygon(painter, screen, pal.selected.gamma_multiply(0.12));
        }
        hatch(painter, screen, 7.0, Stroke::new(1.0, color));
        let mut outline = screen.clone();
        outline.push(screen[0]);
        let width = if selected || hovered == Some(*id) { 2.0 } else { 1.4 };
        painter.add(Shape::line(outline, Stroke::new(width, color)));
        if state.display.frame_labels {
            let c = screen.iter().fold(Vec2::ZERO, |s, p| s + p.to_vec2()) / screen.len() as f32;
            painter.text(c.to_pos2(), Align2::CENTER_CENTER, format!("O{}", m.openings[*id].name), FontId::proportional(10.5), color);
        }
    }
    hovered
}

/// Openings a selection box, lasso or polygon selects (window: the whole
/// outline inside; crossing: touching too).
pub(crate) fn in_region(state: &State, rect: Rect, region: &render::screen::Region, crossing: bool) -> Vec<OpeningId> {
    if !state.display.show_areas {
        return Vec::new();
    }
    state
        .model
        .openings
        .ids()
        .filter_map(|id| {
            let s = screen_polygon(state, rect, id)?;
            let s: Vec<_> = s.iter().map(|p| Some(super::region_select::sp(*p))).collect();
            render::picking::region_hit(region, &s, true, crossing).then_some(id)
        })
        .collect()
}

/// Opening loads of the pattern shown: arrows along each opening's edges as
/// long as the line load there (the trapezoids and triangles of the
/// tributary split), joined at their tails, and a label with the pressure.
pub(crate) fn draw_loads(painter: &egui::Painter, state: &State, pattern: PatternId, rect: Rect, pal: &Palette, placed: &mut Vec<Rect>) {
    let m = &state.model;
    if !state.display.show_areas || !m.opening_loads.iter().any(|l| l.pattern == pattern) {
        return;
    }
    let cam = &state.camera;
    let u = state.units();
    let thin = Stroke::new(1.0, pal.load);
    for l in m.opening_loads.iter().filter(|l| l.pattern == pattern && l.problem(m).is_none()) {
        let e = l.edge_loads(m);
        let peak = e.pieces.iter().map(|p| p.wa.abs().max(p.wb.abs())).fold(0.0, f64::max);
        if !(peak > 0.0) {
            continue;
        }
        let mut tails: Vec<Pos2> = Vec::new();
        for p in &e.pieces {
            let steps = ((p.length() / 0.25).ceil() as usize).clamp(2, 12);
            for k in 0..=steps {
                let s = k as f64 / steps as f64;
                let at: [f64; 3] = std::array::from_fn(|i| p.a[i] + (p.b[i] - p.a[i]) * s);
                let w = p.wa + (p.wb - p.wa) * s;
                let d = super::diagrams::screen_dir(cam, rect, at, p.dir) * w.signum() as f32;
                let tip = cam.project(rect, at);
                let len = 26.0 * (w.abs() / peak) as f32;
                if len > 2.0 && k % 2 == 0 {
                    painter.arrow(tip - d * len, d * (len - 1.0), thin);
                }
                tails.push(tip - d * len);
            }
        }
        if let Some(&first) = tails.first() {
            tails.push(first);
            painter.add(Shape::line(tails, thin));
        }
        let Some(pts) = m.opening_points(l.opening) else { continue };
        let c = pts.iter().fold([0.0; 3], |s, p| [s[0] + p[0], s[1] + p[1], s[2] + p[2]]).map(|v| v / pts.len() as f64);
        let mut text = format!("opening {}", u.format_with_unit(Quantity::Pressure, l.value.abs()));
        if l.projected {
            text.push_str(" (proj.)");
        }
        if l.distribution == keystone_core::loads::OpeningDistribution::Constant {
            text.push_str(" constant");
        }
        super::diagrams::text_no_overlap(painter, placed, cam.project(rect, c), Align2::CENTER_CENTER, text, FontId::proportional(10.5), pal.load);
    }
}
