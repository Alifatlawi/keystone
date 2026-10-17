//! The drawing plane: the view plane in plan and elevation, the work plane in 3D.

use super::*;

/// The previous point of the drawing in progress (frame start, last area corner, last picked point).
pub fn previous_point(state: &State) -> Option<[f64; 3]> {
    if let Some(p) = &state.aids.picking {
        return p.points().last().copied();
    }
    match state.tool {
        Tool::DrawFrame => state.draw_from,
        Tool::DrawCurvedFrame => state.area_draft.last().copied(),
        Tool::DrawArea | Tool::DrawOpening => state.area_draft.last().copied(),
        Tool::DrawLoadArea => state.floor.draft.last().and_then(|j| state.model.joints.get(*j)).map(|j| j.position),
        _ => None,
    }
}

/// Automatic work plane level: the level of the previous point while drawing,
/// else the first grid level the pointer ray meets inside the model extents,
/// else the lowest level.
fn auto_level(state: &State, ray: Option<&Ray>) -> f64 {
    if let Some(p) = previous_point(state) {
        return p[2];
    }
    let g = &state.model.grid;
    let lowest = g.z.first().copied().unwrap_or(0.0);
    let Some(ray) = ray else { return lowest };
    let (lo, hi) = scene_box(state);
    let margin = (hi - lo).length().max(1.0) * 0.05;
    let mut best: Option<(f64, f64)> = None;
    for &z in &g.z {
        if ray.dir.z.abs() < 1e-9 {
            break;
        }
        let t = (z - ray.origin.z) / ray.dir.z;
        if state.camera.perspective && t <= 0.0 {
            continue;
        }
        let p = ray.at(t);
        let within = p.x >= lo.x - margin && p.x <= hi.x + margin && p.y >= lo.y - margin && p.y <= hi.y + margin;
        if within && best.is_none_or(|(bt, _)| t < bt) {
            best = Some((t, z));
        }
    }
    best.map_or(lowest, |b| b.1)
}

/// The plane free points lie on: the view plane in plan and elevation, the
/// work plane in 3D (`h`: pointer position, for the automatic level).
pub fn drawing_plane(state: &State, rect: Rect, h: Option<Pos2>) -> Plane {
    if let Some(plane) = view_plane(state) {
        return plane;
    }
    let lowest = state.model.grid.z.first().copied().unwrap_or(0.0);
    match state.aids.work_plane {
        WorkPlaneMode::XY(z) => Plane::axis_aligned(2, z),
        WorkPlaneMode::XZ(y) => Plane::axis_aligned(1, y),
        WorkPlaneMode::YZ(x) => Plane::axis_aligned(0, x),
        WorkPlaneMode::Points(p) => Plane::through(p).unwrap_or(Plane::axis_aligned(2, lowest)),
        WorkPlaneMode::Grid { .. } => grid_work_plane(state).unwrap_or(Plane::axis_aligned(2, lowest)),
        WorkPlaneMode::Auto => {
            let ray = h.map(|h| state.camera.ray(rect, h));
            Plane::axis_aligned(2, auto_level(state, ray.as_ref()))
        }
    }
}

/// The work plane of a grid system's line ([`WorkPlaneMode::Grid`]): in a
/// plan level the in-plane axes are the system's own X and Y (rotated with
/// it), in an elevation along the line and up. `None` when the grid line is
/// gone or is a circle.
pub fn grid_work_plane(state: &State) -> Option<Plane> {
    let WorkPlaneMode::Grid { system, axis, line } = state.aids.work_plane else { return None };
    let grid = &state.model.grid;
    let p = ViewPlane::SystemLine { system, axis, line }.plane(grid)?;
    let def = grid.systems.get((system as usize).checked_sub(1)?)?;
    let u = if axis == 2 { v3(def.x_dir()) } else { v3(p.u) };
    let n = v3(p.normal);
    // A level's normal is the system's Z (global Z unless inclined).
    let n = if axis == 2 { v3(def.z_dir()) } else { n };
    Some(Plane { origin: v3(p.point), u, v: n.cross(u) })
}

/// The plane of a plan or elevation, also along a rotated grid line or a
/// radial line (`None` in 3D views).
pub fn view_plane(state: &State) -> Option<Plane> {
    let grid = &state.model.grid;
    if let Some((axis, value)) = state.view.coordinate(grid) {
        return Some(Plane::axis_aligned(axis, value));
    }
    let p = state.view.plane(grid)?;
    let (n, u) = (v3(p.normal), v3(p.u));
    Some(Plane { origin: v3(p.point), u, v: n.cross(u) })
}

/// The point on the drawing plane under the pointer, rounded if asked.
pub fn free_point(state: &State, rect: Rect, h: Pos2) -> Option<[f64; 3]> {
    let plane = drawing_plane(state, rect, Some(h));
    let ray = state.camera.ray(rect, h);
    let p = plane.intersect(&ray, state.camera.perspective)?;
    let p = if state.aids.round { plane.round(p, state.aids.increment) } else { p };
    Some(p.to_array())
}

/// The drawing point at the pointer: an object snap, else the free point on
/// the drawing plane; with `shift`, held to 0/45/90° from the previous point.
pub fn locate(state: &State, cache: &mut SnapCache, rect: Rect, h: Pos2, shift: bool) -> Option<SnapHit> {
    cache.ensure(state, rect);
    let prev = previous_point(state).map(v3);
    let mut hit = cache.query(state, rect, h, prev);
    if hit.is_none() {
        hit = free_point(state, rect, h).map(|point| SnapHit { point, kind: SnapKind::WorkPlane, constrained: false });
    }
    let (Some(mut hit), Some(from)) = (hit, prev.filter(|_| shift)) else { return hit };
    let plane = drawing_plane(state, rect, Some(h));
    let mut p = constrain_direction(&plane, from, v3(hit.point), 45.0);
    if state.aids.round && hit.kind == SnapKind::WorkPlane && state.aids.increment > 0.0 {
        let d = p - from;
        let len = d.length();
        if len > 0.0 {
            p = from + d / len * (len / state.aids.increment).round() * state.aids.increment;
        }
    }
    hit.point = p.to_array();
    hit.constrained = true;
    Some(hit)
}
