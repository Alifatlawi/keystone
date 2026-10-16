//! Floor load areas in the model windows: the outline and light fill of each
//! load area (with the span arrow of one-way areas), the tributary map (each
//! part coloured by the frame that carries it), and the cell under the
//! pointer and the corner draft of the floor load tool.

use super::*;
use keystone_loads::area_to_frame::geometry::PlaneFrame;
use keystone_loads::area_to_frame::{CellGraph, Generation, Receiver};

/// Per-window caches (rebuilt when the model changes).
#[derive(Default)]
pub(crate) struct FloorCache {
    /// Distributions of the model revision (tributary map).
    generation: Option<(u64, Generation)>,
    /// Cell graph of (model revision, plane key).
    cells: Option<((u64, [i64; 4]), CellGraph)>,
}

/// Colour of a receiver in the tributary map.
pub(crate) fn receiver_color(r: Receiver) -> Color32 {
    const HUES: [Color32; 10] = [
        Color32::from_rgb(230, 97, 92),
        Color32::from_rgb(76, 161, 230),
        Color32::from_rgb(98, 190, 112),
        Color32::from_rgb(236, 170, 64),
        Color32::from_rgb(164, 120, 220),
        Color32::from_rgb(64, 196, 196),
        Color32::from_rgb(222, 120, 182),
        Color32::from_rgb(170, 186, 74),
        Color32::from_rgb(120, 140, 230),
        Color32::from_rgb(210, 140, 100),
    ];
    match r {
        Receiver::Frame(f) => HUES[(f.0 as usize * 7) % HUES.len()],
        Receiver::Joints(..) => Color32::from_gray(150),
    }
}

/// Screen polygon of a load area when all its corners are shown in this window.
fn screen_polygon(state: &State, rect: Rect, a: &LoadArea) -> Option<(Vec<Pos2>, Vec<[f64; 3]>)> {
    let m = &state.model;
    let tol = m.merge_tolerance();
    let cam = &state.camera;
    let mut pts3 = Vec::with_capacity(a.joints.len());
    for &j in &a.joints {
        let p = m.joints.get(j)?.position;
        if !state.view.contains(&m.grid, p, tol) || cam.depth(rect, p) < cam.near_depth(rect) {
            return None;
        }
        pts3.push(p);
    }
    Some((pts3.iter().map(|p| cam.project(rect, *p)).collect(), pts3))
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

/// Draws the load areas and, when asked, the tributary map. Returns the
/// load area under the pointer (`hover`), the smallest one on screen.
pub(crate) fn draw(painter: &egui::Painter, state: &State, cache: &mut FloorCache, rect: Rect, pal: &Palette, hover: Option<Pos2>) -> Option<LoadAreaId> {
    let m = &state.model;
    if m.load_areas.is_empty() || !state.display.show_load_areas {
        return None;
    }
    let cam = &state.camera;
    let mut shown: Vec<(LoadAreaId, Vec<Pos2>, Vec<[f64; 3]>)> =
        m.load_areas.iter().filter_map(|(id, a)| screen_polygon(state, rect, a).map(|(s, p)| (id, s, p))).collect();
    let hovered = hover.and_then(|h| {
        shown.iter().filter(|(_, s, _)| contains(s, h)).min_by(|a, b| screen_area(&a.1).total_cmp(&screen_area(&b.1))).map(|x| x.0)
    });
    if state.display.tributary_map {
        if cache.generation.as_ref().is_none_or(|(rev, _)| *rev != state.model_rev) {
            cache.generation = Some((state.model_rev, keystone_loads::area_to_frame::compute(m)));
        }
        let (_, g) = cache.generation.as_ref().unwrap();
        let visible: std::collections::HashSet<LoadAreaId> = shown.iter().map(|x| x.0).collect();
        let mut carriers: std::collections::BTreeSet<FrameId> = std::collections::BTreeSet::new();
        for (id, d) in &g.distributions {
            if !visible.contains(id) {
                continue;
            }
            for r in &d.regions {
                let pts: Vec<Pos2> = r.polygon.iter().map(|p| cam.project(rect, *p)).collect();
                let c = receiver_color(r.receiver);
                fill_polygon(painter, &pts, c.gamma_multiply(0.45));
                if let Receiver::Frame(f) = r.receiver {
                    carriers.insert(f);
                }
            }
        }
        // The carrying frames in their colours.
        for f in carriers {
            if let Some(fr) = m.frames.get(f) {
                let (a, b) = (m.joints[fr.joint_i].position, m.joints[fr.joint_j].position);
                if cam.depth(rect, a) >= cam.near_depth(rect) && cam.depth(rect, b) >= cam.near_depth(rect) {
                    painter.line_segment([cam.project(rect, a), cam.project(rect, b)], Stroke::new(3.5, receiver_color(Receiver::Frame(f))));
                }
            }
        }
    }
    // Selected ones last, so their outline is on top.
    shown.sort_by_key(|(id, _, _)| state.selection.load_areas.contains(id));
    for (id, screen, pts3) in &shown {
        let a = &m.load_areas[*id];
        let selected = state.selection.load_areas.contains(id);
        let fill = if selected {
            pal.selected.gamma_multiply(0.22)
        } else if hovered == Some(*id) {
            pal.load.gamma_multiply(0.20)
        } else {
            pal.load.gamma_multiply(0.08)
        };
        if !state.display.tributary_map || selected {
            fill_polygon(painter, screen, fill);
        }
        let mut outline = screen.clone();
        outline.push(screen[0]);
        let stroke = if selected { Stroke::new(2.0, pal.selected) } else { Stroke::new(1.2, pal.load.gamma_multiply(0.8)) };
        painter.add(Shape::dashed_line(&outline, stroke, 7.0, 4.0));
        // Span arrow of one-way areas.
        if let (Distribution::OneWay { angle }, Some(plane)) = (a.distribution, PlaneFrame::of_polygon(pts3)) {
            let size = pts3.iter().flat_map(|p| pts3.iter().map(move |q| keystone_core::distance(*p, *q))).fold(0.0, f64::max);
            let dir = plane.direction(angle);
            let c = plane.origin;
            let half = 0.18 * size;
            let (p0, p1) = (add(c, dir, -half), add(c, dir, half));
            if cam.depth(rect, p0) >= cam.near_depth(rect) && cam.depth(rect, p1) >= cam.near_depth(rect) {
                let (s0, s1) = (cam.project(rect, p0), cam.project(rect, p1));
                let st = Stroke::new(1.5, if selected { pal.selected } else { pal.load });
                painter.arrow(s0 + (s1 - s0) * 0.5, (s1 - s0) * 0.5, st);
                painter.arrow(s0 + (s1 - s0) * 0.5, (s0 - s1) * 0.5, st);
            }
        }
        if state.display.frame_labels || selected {
            let c = screen.iter().fold(Vec2::ZERO, |s, p| s + p.to_vec2()) / screen.len() as f32;
            let text = format!("{} · {}", a.name, a.distribution.label());
            painter.text(c.to_pos2() + vec2(0.0, 10.0), Align2::CENTER_TOP, text, FontId::proportional(10.5), pal.load);
        }
    }
    hovered
}

/// The cell of frames under the pointer for the floor load tool (cell
/// mode): its corner joints, or why there is none. The plane is the view
/// plane in plan and elevation and the work plane in 3D.
pub(crate) fn hovered_cell(state: &State, cache: &mut FloorCache, rect: Rect, h: Pos2) -> Option<Result<Vec<JointId>, String>> {
    let plane = crate::drawing::drawing_plane(state, rect, Some(h));
    let ray = state.camera.ray(rect, h);
    let p = plane.intersect(&ray, state.camera.perspective)?;
    let n = plane.normal().normalize_or_zero();
    if n.length_squared() == 0.0 {
        return None;
    }
    let n = if n.z < -1e-9 { -n } else { n };
    let key = [(n.x * 1e6).round() as i64, (n.y * 1e6).round() as i64, (n.z * 1e6).round() as i64, (n.dot(plane.origin) * 1e4).round() as i64];
    if cache.cells.as_ref().is_none_or(|(k, _)| *k != (state.model_rev, key)) {
        let frame = PlaneFrame::from_normal(plane.origin.to_array(), n.to_array())?;
        cache.cells = Some(((state.model_rev, key), CellGraph::new(&state.model, frame, state.model.frames.ids())));
    }
    let (_, graph) = cache.cells.as_ref().unwrap();
    Some(graph.cell_around(&state.model, p.to_array()))
}

/// Draws the cell under the pointer (cell mode) or the corners picked so far
/// (corner mode).
pub(crate) fn draw_tool(painter: &egui::Painter, state: &State, rect: Rect, pal: &Palette, cell: Option<&Result<Vec<JointId>, String>>, snap: Option<Pos2>) {
    let m = &state.model;
    let cam = &state.camera;
    let project = |j: &JointId| m.joints.get(*j).map(|x| cam.project(rect, x.position));
    if let Some(Ok(corners)) = cell {
        let pts: Vec<Pos2> = corners.iter().filter_map(project).collect();
        if pts.len() >= 3 {
            fill_polygon(painter, &pts, pal.selected.gamma_multiply(0.3));
            let mut outline = pts.clone();
            outline.push(pts[0]);
            painter.add(Shape::line(outline, Stroke::new(2.0, pal.selected)));
        }
    }
    if !state.floor.cells && !state.floor.draft.is_empty() {
        let mut pts: Vec<Pos2> = state.floor.draft.iter().filter_map(project).collect();
        if let Some(h) = snap {
            pts.push(h);
        }
        if pts.len() >= 3 {
            fill_polygon(painter, &pts, pal.selected.gamma_multiply(0.15));
        }
        let mut outline = pts.clone();
        outline.push(pts[0]);
        painter.add(Shape::dashed_line(&outline, Stroke::new(1.5, pal.selected), 6.0, 4.0));
        for p in &pts[..state.floor.draft.len().min(pts.len())] {
            painter.circle_filled(*p, 3.5, pal.selected);
        }
    }
}

/// Load areas a selection box, lasso or polygon selects (window: the whole
/// outline inside; crossing: touching too).
pub(crate) fn in_region(state: &State, rect: Rect, region: &render::screen::Region, crossing: bool) -> Vec<LoadAreaId> {
    if !state.display.show_load_areas {
        return Vec::new();
    }
    state
        .model
        .load_areas
        .iter()
        .filter_map(|(id, a)| {
            let (s, _) = screen_polygon(state, rect, a)?;
            let s: Vec<_> = s.iter().map(|p| Some(super::region_select::sp(*p))).collect();
            render::picking::region_hit(region, &s, true, crossing).then_some(id)
        })
        .collect()
}
