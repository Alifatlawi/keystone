//! Box, lasso and polygon selection in a model window (left to right or
//! clockwise: a window, objects wholly inside; right to left or
//! counter-clockwise: crossing, objects touching too), the group brush, the
//! find marker and the colour-by-group legend.
//!
//! What a region holds is decided by `keystone_render::screen` and
//! `picking::region_hit` (shared with the box); the selection itself, with
//! the floor scope, by `crate::selection`.

use super::*;
use keystone_core::groups::ObjectSet;
use keystone_render::screen::{self as scr, Region};
use keystone_session::SelectMode;
use std::collections::BTreeSet;

/// The renderer's screen point of an egui point.
pub(crate) fn sp(p: Pos2) -> scr::Pos2 {
    scr::pos2(p.x, p.y)
}

/// The region of an outline of screen points.
pub(crate) fn outline_region(points: &[Pos2]) -> Region {
    Region::Polygon(points.iter().map(|p| sp(*p)).collect())
}

/// Window or crossing for an outline: clockwise on screen is a window.
pub(crate) fn outline_crossing(points: &[Pos2]) -> bool {
    !scr::is_clockwise(&points.iter().map(|p| sp(*p)).collect::<Vec<_>>())
}

/// The objects a region selects in this window: visible joints inside, and
/// frames, areas, floor load areas and openings by the window or crossing rule.
pub(crate) fn objects_in(
    state: &State,
    vp: &mut Viewport,
    rect: Rect,
    joints: &[(JointId, Pos2)],
    region: &Region,
    crossing: bool,
) -> (ObjectSet, BTreeSet<OpeningId>) {
    let cam = state.camera;
    let mut objects = ObjectSet { joints: joints.iter().filter(|(_, p)| region.contains(sp(*p))).map(|(id, _)| *id).collect(), ..Default::default() };
    let picked = vp.pick_scene(state).region_select(region, |p| cam.project_checked(rect, p.to_array()).map(sp), crossing);
    for o in picked {
        match o {
            ObjectRef::Frame(f) => objects.frames.insert(f),
            ObjectRef::Area(a) => objects.areas.insert(a),
        };
    }
    objects.load_areas = load_areas::in_region(state, rect, region, crossing).into_iter().collect();
    let openings = openings::in_region(state, rect, region, crossing).into_iter().collect();
    (objects, openings)
}

/// A finished region: the group brush takes the objects (Shift removes
/// them), else they become the selection (Shift or Ctrl adds).
pub(crate) fn finish(state: &mut State, objects: &ObjectSet, openings: &BTreeSet<OpeningId>, modifiers: egui::Modifiers) {
    if state.group_brush.is_some() {
        let mut all = objects.clone();
        all.openings.extend(openings.iter().copied());
        state.brush(&all, modifiers.shift);
        return;
    }
    let mode = if modifiers.shift || modifiers.command { SelectMode::Add } else { SelectMode::Replace };
    state.select_region_objects(objects, openings, mode);
}

/// Draws an outline in progress (closed back to its first point): solid for
/// a window, dashed for a crossing selection, with the rule next to the pointer.
pub(crate) fn paint_outline(painter: &egui::Painter, points: &[Pos2], pal: &Palette, at: Option<Pos2>) {
    if points.len() < 2 {
        if let Some(p) = points.first() {
            painter.circle_filled(*p, 3.0, pal.selected);
        }
        return;
    }
    let crossing = points.len() >= 3 && outline_crossing(points);
    let mut closed = points.to_vec();
    closed.push(points[0]);
    let stroke = Stroke::new(1.2, pal.selected);
    if crossing {
        painter.extend(Shape::dashed_line(&closed, stroke, 5.0, 3.0));
    } else {
        painter.add(Shape::line(closed, stroke));
    }
    if let (Some(at), true) = (at, points.len() >= 3) {
        let text = if crossing { "crossing" } else { "window" };
        painter.text(at + vec2(12.0, 12.0), Align2::LEFT_TOP, text, FontId::proportional(11.0), pal.selected);
    }
}

/// The objects under the pointer as a set (one object).
pub(crate) fn hovered_set(joint: Option<JointId>, frame: Option<FrameId>, area: Option<AreaId>, load_area: Option<LoadAreaId>) -> Option<keystone_core::groups::ObjectRef> {
    use keystone_core::groups::ObjectRef as O;
    joint.map(O::Joint).or(frame.map(O::Frame)).or(area.map(O::Area)).or(load_area.map(O::LoadArea))
}

/// Clicks of the polygon selection in window `key`: each click a corner, a
/// click on the first corner, a double-click, right-click or Enter closes it
/// (from three corners) and selects. Returns the finished outline.
pub(crate) fn polygon_clicks(state: &mut State, response: &egui::Response, key: u32, hover: Option<Pos2>) -> Option<Vec<Pos2>> {
    let draft = &mut state.polygon;
    if !draft.points.is_empty() && draft.window != key {
        // Another window: only its own polygon closes here.
        if response.clicked_by(PointerButton::Primary) {
            *draft = crate::selection::PolygonDraft { window: key, ..Default::default() };
        } else {
            return None;
        }
    }
    let mut close = std::mem::take(&mut draft.close);
    if response.clicked_by(PointerButton::Primary) {
        if let Some(p) = response.interact_pointer_pos().or(hover) {
            let near_first = draft.points.len() >= 3 && draft.points[0].distance(p) <= 8.0;
            // A double-click on the last corner closes; quick clicks at
            // different corners (also a "double-click" to egui) do not.
            let on_last = draft.points.last().is_some_and(|q| q.distance(p) <= 6.0);
            if near_first || (response.double_clicked() && on_last) {
                close = true;
            } else if !on_last {
                draft.window = key;
                draft.points.push(p);
            }
        }
    }
    if response.secondary_clicked() && !draft.points.is_empty() {
        if draft.points.len() >= 3 {
            close = true;
        } else {
            draft.points.clear();
        }
    }
    if close && draft.points.len() >= 3 {
        let pts = std::mem::take(&mut draft.points);
        return Some(pts);
    }
    if close {
        draft.points.clear();
    }
    None
}

/// Clicks of a three-click shape (Select › Shapes) in window `key`: each
/// click a point; the third returns the points (and starts over).
pub(crate) fn shape_clicks(state: &mut State, response: &egui::Response, key: u32, hover: Option<Pos2>) -> Option<Vec<Pos2>> {
    let draft = &mut state.polygon;
    if !response.clicked_by(PointerButton::Primary) {
        if response.secondary_clicked() {
            draft.points.clear();
        }
        return None;
    }
    if !draft.points.is_empty() && draft.window != key {
        draft.points.clear();
    }
    let p = response.interact_pointer_pos().or(hover)?;
    draft.window = key;
    draft.points.push(p);
    if draft.points.len() >= 3 {
        return Some(std::mem::take(&mut draft.points));
    }
    None
}

/// The outline of a three-click shape in progress through the pointer:
/// solid for a window, dashed for a crossing selection.
pub(crate) fn paint_shape(painter: &egui::Painter, shape: render::screen::ClickShape, points: &[Pos2], at: Pos2, pal: &Palette) {
    let pts: Vec<_> = points.iter().map(|p| sp(*p)).collect();
    let crossing = points.len() >= 2 && points[1].x < points[0].x || points.len() == 1 && at.x < points[0].x;
    let stroke = Stroke::new(1.2, pal.selected);
    for outline in shape.preview(&pts, sp(at)) {
        let mut line: Vec<Pos2> = outline.iter().map(|q| pos2(q.x, q.y)).collect();
        if line.len() > 2 {
            line.push(line[0]);
        }
        if crossing {
            painter.extend(Shape::dashed_line(&line, stroke, 5.0, 3.0));
        } else {
            painter.add(Shape::line(line, stroke));
        }
    }
    for p in points {
        painter.circle_filled(*p, 3.0, pal.selected);
    }
    let text = if crossing { "crossing" } else { "window" };
    painter.text(at + vec2(12.0, 12.0), Align2::LEFT_TOP, text, FontId::proportional(11.0), pal.selected);
}

/// Arrows at the objects found by Select › Find by label… (RFEM marks the
/// found object with an arrow until the next click).
pub(crate) fn draw_find_marker(painter: &egui::Painter, state: &State, project: &dyn Fn([f64; 3]) -> Option<Pos2>, pal: &Palette) {
    if let Some(m) = &state.find_mesh {
        // A mesh element: its outline; then the arrow at its centre (or the node).
        let outline: Vec<Pos2> = m.outline.iter().filter_map(|&p| project(p)).collect();
        if outline.len() == m.outline.len() && outline.len() >= 3 {
            let mut closed = outline.clone();
            closed.push(outline[0]);
            painter.add(Shape::line(closed, Stroke::new(2.5, pal.selected)));
        }
        if let Some(p) = project(m.point) {
            let from = p + vec2(-46.0, -46.0);
            painter.arrow(from, (p - from) * 0.9, Stroke::new(2.5, pal.selected));
            painter.circle_stroke(p, 4.0, Stroke::new(1.5, pal.selected));
            painter.text(from - vec2(2.0, 2.0), Align2::RIGHT_BOTTOM, &m.label, FontId::proportional(13.0), pal.selected);
        }
    }
    for &o in &state.find_marker {
        let Some(p) = crate::selection::marker_point(&state.model, o).and_then(project) else { continue };
        let from = p + vec2(-46.0, -46.0);
        let stroke = Stroke::new(2.5, pal.selected);
        painter.arrow(from, (p - from) * 0.9, stroke);
        let name = match o {
            keystone_core::groups::ObjectRef::Joint(j) => state.model.joints.get(j).map(|x| x.name.clone()),
            keystone_core::groups::ObjectRef::Frame(f) => state.model.frames.get(f).map(|x| x.name.clone()),
            keystone_core::groups::ObjectRef::Area(a) => state.model.areas.get(a).map(|x| x.name.clone()),
            keystone_core::groups::ObjectRef::LoadArea(a) => state.model.load_areas.get(a).map(|x| x.name.clone()),
            keystone_core::groups::ObjectRef::MemberSet(_) => None,
            keystone_core::groups::ObjectRef::Opening(o) => state.model.openings.get(o).map(|x| format!("O{}", x.name)),
        };
        if let Some(name) = name {
            painter.text(from - vec2(2.0, 2.0), Align2::RIGHT_BOTTOM, name, FontId::proportional(13.0), pal.selected);
        }
    }
}

/// The legend of "colour by group" at the bottom left of the window.
/// Returns the screen rectangle of each group's line (a click selects the
/// group: see [`legend_click`]).
pub(crate) fn draw_group_legend(painter: &egui::Painter, state: &State, rect: Rect, pal: &Palette, hover: Option<Pos2>) -> Vec<(Rect, GroupId)> {
    if state.display.color_mode != ColorMode::Group {
        return Vec::new();
    }
    let shown = crate::selection::coloured_groups(state);
    let mut lines: Vec<(Color32, String, Option<GroupId>)> = state
        .model
        .groups
        .iter()
        .filter(|(id, _)| shown.contains(id))
        .map(|(id, g)| (Color32::from_rgb(g.color[0], g.color[1], g.color[2]), g.name.clone(), Some(id)))
        .collect();
    const MAX: usize = 14;
    let more = lines.len().saturating_sub(MAX);
    lines.truncate(MAX);
    if more > 0 {
        lines.push((Color32::TRANSPARENT, format!("… {more} more"), None));
    }
    let [r, g, b, _] = render::mesh_builder::UNGROUPED.to_le_bytes();
    lines.push((Color32::from_rgb(r, g, b), if state.model.groups.is_empty() { "No groups defined".into() } else { "In no shown group".into() }, None));
    let font = FontId::proportional(11.0);
    let galleys: Vec<_> = lines.iter().map(|(c, t, id)| (*c, painter.layout_no_wrap(t.clone(), font.clone(), pal.text), *id)).collect();
    let width = galleys.iter().map(|(_, g, _)| g.size().x).fold(0.0, f32::max) + 44.0;
    let line_h = 16.0;
    let height = galleys.len() as f32 * line_h + 30.0;
    let panel = Rect::from_min_size(pos2(rect.left() + 12.0, rect.bottom() - 40.0 - height), vec2(width.max(110.0), height));
    painter.rect(panel, 4.0, pal.background.gamma_multiply(0.92), Stroke::new(1.0, pal.grid), StrokeKind::Inside);
    painter.text(pos2(panel.left() + 10.0, panel.top() + 7.0), Align2::LEFT_TOP, "Groups", FontId::proportional(12.0), pal.text);
    let mut y = panel.top() + 26.0;
    let mut hits = Vec::new();
    for (c, galley, id) in galleys {
        let line = Rect::from_min_size(pos2(panel.left() + 4.0, y - 1.0), vec2(panel.width() - 8.0, line_h));
        if let Some(id) = id {
            if hover.is_some_and(|h| line.contains(h)) {
                painter.rect_filled(line, 2.0, pal.selected.gamma_multiply(0.18));
            }
            hits.push((line, id));
        }
        if c != Color32::TRANSPARENT {
            painter.rect_filled(Rect::from_min_size(pos2(panel.left() + 10.0, y + 2.0), vec2(16.0, 10.0)), 2.0, c);
        }
        painter.galley(pos2(panel.left() + 32.0, y), galley, pal.text);
        y += line_h;
    }
    hits
}

/// The group under `at` in the colour-by-group legend (see [`draw_group_legend`]).
pub(crate) fn legend_group(hits: &[(Rect, GroupId)], at: Option<Pos2>) -> Option<GroupId> {
    let at = at?;
    hits.iter().find(|(r, _)| r.contains(at)).map(|(_, id)| *id)
}

/// A click on a legend line selects the group's objects (Shift or Ctrl adds them).
pub(crate) fn legend_click(state: &mut State, id: GroupId, modifiers: egui::Modifiers) {
    let mode = if modifiers.shift || modifiers.command { SelectMode::Add } else { SelectMode::Replace };
    let objects = state.model.group_objects(id);
    let what = format!("group {}", state.model.groups.name_of(id));
    crate::dialogs::groups::select(state, &objects, mode, &what);
}
