//! Guide lines parallel or perpendicular to grid lines and members.

use super::*;

/// Guide line parallel to grid line `axis` = `value` + `offset`, in the plane
/// of the current view (the plane at Z = `level` in the 3D view).
pub fn grid_offset_guide(state: &State, axis: usize, value: f64, offset: f64, level: f64) -> Option<Guide> {
    let plane = match state.view.coordinate(&state.model.grid) {
        Some((a, v)) => (a, v),
        None => (2, level),
    };
    if axis == plane.0 || axis > 2 {
        return None;
    }
    let along = 3 - axis - plane.0;
    let (lo, hi) = scene_box(state);
    let mut a = [0.0; 3];
    a[plane.0] = plane.1;
    a[axis] = value + offset;
    let mut b = a;
    a[along] = lo[along];
    b[along] = if hi[along] - lo[along] > 1e-9 { hi[along] } else { lo[along] + 1.0 };
    Some(Guide { a, b })
}

/// Normal of the plane in which offsets are measured: the view plane, or in
/// 3D the work plane (an XZ plane for members along its normal).
fn offset_normal(state: &State, dir: DVec3) -> DVec3 {
    let n = drawing_plane(state, state.viewport_rect, None).normal();
    if n.cross(dir).length() > 1e-6 { n } else { DVec3::Y }
}

/// Guide line parallel to the segment `a`-`b` at `offset` in the drawing plane.
pub fn parallel_guide(state: &State, a: [f64; 3], b: [f64; 3], offset: f64) -> Option<Guide> {
    let (a, b) = (v3(a), v3(b));
    let dir = (b - a).try_normalize()?;
    let side = offset_normal(state, dir).cross(dir).try_normalize()?;
    Some(Guide { a: (a + side * offset).to_array(), b: (b + side * offset).to_array() })
}

/// Guide line perpendicular to the segment `a`-`b` through the point at `distance` from `a`.
pub fn perpendicular_guide(state: &State, a: [f64; 3], b: [f64; 3], distance: f64) -> Option<Guide> {
    let (a, b) = (v3(a), v3(b));
    let dir = (b - a).try_normalize()?;
    let side = offset_normal(state, dir).cross(dir).try_normalize()?;
    let q = a + dir * distance;
    Some(Guide { a: q.to_array(), b: (q + side).to_array() })
}
