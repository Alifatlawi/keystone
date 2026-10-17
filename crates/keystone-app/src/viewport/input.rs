//! Navigation helpers and the drawing aids under the pointer (snapping, work plane, guide lines: see `crate::drawing`).

use super::*;

/// Exact intersection of the pointer ray with the plane of a 2D view.
pub(crate) fn plane_point(state: &State, rect: Rect, h: Pos2) -> Option<[f64; 3]> {
    let ray = state.camera.ray(rect, h);
    let Some((axis, value)) = state.view.coordinate(&state.model.grid) else {
        // Elevations along rotated grid lines.
        let plane = crate::drawing::view_plane(state)?;
        return plane.intersect(&ray, false).map(|p| p.to_array());
    };
    if ray.dir[axis].abs() < 1e-12 {
        return None;
    }
    let t = (value - ray.origin[axis]) / ray.dir[axis];
    let mut p = ray.at(t).to_array();
    p[axis] = value;
    Some(p)
}

pub(crate) fn fit(state: &mut State, rect: Rect) {
    if let Some((yaw, pitch)) = state.view.camera_angles(&state.model.grid) {
        state.camera.set_view(yaw, pitch);
    }
    let tol = state.model.merge_tolerance();
    let g = &state.model.grid;
    let mut pts: Vec<[f64; 3]> = state
        .model
        .joints
        .values()
        .map(|j| j.position)
        .filter(|p| state.view.contains(g, *p, tol))
        .collect();
    pts.extend(grid_points(state));
    // Leave room for the grid-line extensions, bubbles and level labels.
    let (lo, hi) = state.model.bounds();
    let e = grid_extension(keystone_core::distance(lo, hi).max(1.0)) * 1.6;
    let snapshot = pts.clone();
    for p in snapshot {
        for k in 0..3 {
            let mut a = p;
            a[k] -= e;
            let mut b = p;
            b[k] += e;
            pts.push(a);
            pts.push(b);
        }
    }
    state.camera.fit(rect, &pts);
    // Room for the level heads right of the Z lines in elevations of a
    // model with storeys (named floor levels): about 130 pixels.
    let axis = match state.view {
        ViewPlane::ElevationXZ(_) => Some(0),
        ViewPlane::ElevationYZ(_) => Some(1),
        _ => None,
    };
    if let (Some(axis), false) = (axis, state.model.storeys.is_empty()) {
        if let Some(far) = pts.iter().copied().max_by(|a, b| a[axis].total_cmp(&b[axis])) {
            for _ in 0..3 {
                let mut q = far;
                q[axis] += 130.0 / state.camera.scale.max(1e-9);
                let mut with = pts.clone();
                with.push(q);
                state.camera.fit(rect, &with);
            }
        }
    }
}

// ---- drawing aids (snapping, work plane, guide lines: see `crate::drawing`) ----------------

/// True when clicks in a model window place points (a drawing tool or point picking).
pub(crate) fn is_drawing(state: &State) -> bool {
    matches!(state.tool, Tool::DrawFrame | Tool::DrawCurvedFrame | Tool::DrawJoint | Tool::DrawArea | Tool::DrawOpening)
        || (state.tool == Tool::DrawLoadArea && !state.floor.cells)
        || state.aids.picking.is_some()
}

/// The drawing point under the pointer (snapped, on the work plane, or held by
/// Shift); remembered in `state.aids` for the hovered window.
pub(crate) fn locate_aid(state: &mut State, vp: &mut Viewport, response: &egui::Response, rect: Rect, hover: Option<Pos2>, drawing: bool) -> Option<[f64; 3]> {
    let navigating = response.dragged_by(PointerButton::Middle) || response.dragged_by(PointerButton::Secondary);
    let shift = response.ctx.input(|i| i.modifiers.shift);
    let hit = match hover {
        Some(h) if drawing && !navigating => crate::drawing::locate(state, &mut vp.snap, rect, h, shift),
        _ => None,
    };
    if response.hovered() {
        state.aids.last_hit = hit;
        let from = crate::drawing::previous_point(state);
        state.aids.direction = match (hit, from) {
            (Some(hit), Some(from)) => (glam::DVec3::from_array(hit.point) - glam::DVec3::from_array(from)).try_normalize().map(|d| d.to_array()),
            _ => None,
        };
        if let Some(hit) = &hit {
            state.status = crate::drawing::status_text(state, hit);
        }
    }
    hit.map(|h| h.point)
}

/// Guide lines (every window) and the work plane (active 3D window while drawing), under the model.
pub(crate) fn draw_aid_underlay(painter: &egui::Painter, state: &State, rect: Rect, hover: Option<Pos2>, active: bool) {
    crate::drawing::paint_guides(painter, state, rect);
    if active && is_drawing(state) {
        crate::drawing::paint_work_plane(painter, state, rect, hover);
    }
}

/// Snap marker, label and length readout at the pointer.
pub(crate) fn draw_aid_feedback(painter: &egui::Painter, state: &State, rect: Rect, hover: Option<Pos2>) {
    if let (Some(hit), Some(h)) = (state.aids.last_hit, hover) {
        crate::drawing::paint_feedback(painter, state, rect, &hit, h);
    }
}

/// Clicks while picking points for a guide line or the work plane; right-click cancels.
pub(crate) fn pick_clicks(state: &mut State, response: &egui::Response, snap: Option<[f64; 3]>) {
    if response.clicked_by(PointerButton::Primary) {
        if let Some(p) = snap {
            crate::drawing::place_point(state, p);
        }
    }
    if response.secondary_clicked() && !crate::dimensions::finish_area(state) && !crate::drawing::points::finish_plane_polygon(state) {
        let measuring = matches!(state.aids.picking, Some(crate::drawing::Picking::Measure(..) | crate::drawing::Picking::Dimension(..)));
        state.aids.picking = None;
        state.status = if measuring { "Measuring and dimensioning ended".into() } else { "Point picking cancelled".into() };
    }
}
