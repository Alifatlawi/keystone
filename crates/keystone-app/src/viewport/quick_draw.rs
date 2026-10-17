//! Draw › Quick draw: click a grid line segment (frames) or a grid cell
//! (braces, secondary beams, areas) in a plan or elevation window (also
//! along a rotated grid system's lines and on its levels), or in a 3D
//! window on the work plane when that is a grid plane.

use super::*;
use crate::drawing::WorkPlaneMode;
use keystone_core::edit::quick_draw::{self as qd, GridPlane, LinePlane};

/// What a click would draw.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum QuickTarget {
    Segment([f64; 3], [f64; 3]),
    Cell([[f64; 3]; 4]),
}

/// The grid segment or cell under the pointer, or why there is none.
pub(crate) fn target(state: &State, rect: Rect, h: Pos2) -> Result<QuickTarget, String> {
    let plane = line_plane(state, rect, h)?;
    let on_plane = |h: Pos2| -> Option<[f64; 3]> {
        let pl = crate::drawing::Plane { origin: glam::DVec3::from_array(plane.origin), u: glam::DVec3::from_array(plane.u), v: glam::DVec3::from_array(plane.v) };
        pl.intersect(&state.camera.ray(rect, h), state.camera.perspective).map(|p| p.to_array())
    };
    let p = on_plane(h).ok_or("point the mouse at the grid")?;
    match state.quick.kind {
        QuickKind::Frames => {
            // Reach: 12 pixels in model units.
            let q = on_plane(h + vec2(12.0, 0.0)).unwrap_or(p);
            let reach = keystone_core::distance(p, q).max(1e-9);
            plane.segment_near(p, reach).map(|(a, b)| QuickTarget::Segment(a, b)).ok_or_else(|| "move onto a grid line between two intersections".into())
        }
        _ => plane.cell_at(p).map(QuickTarget::Cell).ok_or_else(|| "move inside a grid cell".into()),
    }
}

/// The grid plane quick draw works on: the plan or elevation of the window
/// (global or of a grid system), in 3D the work plane when it is a grid
/// plane (a level under the pointer for the automatic work plane).
pub(crate) fn line_plane(state: &State, rect: Rect, h: Pos2) -> Result<LinePlane, String> {
    let grid = &state.model.grid;
    let system = |system: u16, axis: u8, line: u16| -> Result<LinePlane, String> {
        let def = grid.systems.get((system as usize).checked_sub(1).ok_or("no grid system")?).ok_or("the grid system was deleted")?;
        LinePlane::system(def, axis as usize, line as usize).ok_or_else(|| {
            if def.kind == keystone_core::GridKind::Cylindrical {
                "quick draw on a cylindrical grid works in elevations along its radial lines (its plans have no rectangular cells)".into()
            } else {
                "the grid line was deleted".into()
            }
        })
    };
    if let ViewPlane::SystemLine { system: s, axis, line } = state.view {
        return system(s, axis, line);
    }
    if let Some((axis, level)) = state.view.coordinate(grid) {
        return Ok(LinePlane::global(grid, GridPlane { axis, level }));
    }
    // A 3D window: on the work plane.
    match state.aids.work_plane {
        WorkPlaneMode::XY(z) => Ok(LinePlane::global(grid, GridPlane { axis: 2, level: z })),
        WorkPlaneMode::XZ(y) => Ok(LinePlane::global(grid, GridPlane { axis: 1, level: y })),
        WorkPlaneMode::YZ(x) => Ok(LinePlane::global(grid, GridPlane { axis: 0, level: x })),
        WorkPlaneMode::Grid { system: s, axis, line } => system(s, axis, line),
        WorkPlaneMode::Auto => {
            let level = crate::drawing::drawing_plane(state, rect, Some(h)).origin.z;
            Ok(LinePlane::global(grid, GridPlane { axis: 2, level }))
        }
        WorkPlaneMode::Points(_) => Err("in 3D, quick draw needs a grid plane as the work plane (a level, an elevation or a grid system's plane: Draw › Work plane…)".into()),
    }
}

/// The lines a click would add (for the preview): the new frames, or the
/// cell outline for an area.
pub(crate) fn preview(state: &State, t: &QuickTarget) -> Vec<([f64; 3], [f64; 3])> {
    let q = state.quick;
    let releases = if q.pinned { Releases::PINNED } else { Releases::NONE };
    let Some(section) = state.active_section.filter(|s| state.model.sections.contains(*s)) else {
        return Vec::new();
    };
    // A scratch copy (cheap: the model is persistent) shows exactly what the
    // command will add.
    let mut m = state.model.clone();
    let added: Vec<FrameId> = match (t, q.kind) {
        (QuickTarget::Segment(a, b), _) => qd::quick_frame(&mut m, *a, *b, section, Releases::NONE).into_iter().collect(),
        (QuickTarget::Cell(c), QuickKind::Braces) => qd::quick_braces(&mut m, c, q.brace, section, releases),
        (QuickTarget::Cell(c), QuickKind::Beams) => qd::quick_secondary_beams(&mut m, c, q.beams, q.along_u, section, releases),
        (QuickTarget::Cell(c), _) => return (0..4).map(|k| (c[k], c[(k + 1) % 4])).collect(),
    };
    added.into_iter().map(|f| m.frame_endpoints(f)).collect()
}

/// Draws what a click on `t` adds (one undoable step, with the copies on
/// the similar or all floors when drawing on them).
pub(crate) fn apply(state: &mut State, t: &QuickTarget) {
    state.drawing(|state| apply_here(state, t));
}

fn apply_here(state: &mut State, t: &QuickTarget) {
    let q = state.quick;
    let releases = if q.pinned { Releases::PINNED } else { Releases::NONE };
    let result = match (t, q.kind) {
        (QuickTarget::Cell(c), QuickKind::Areas) => match state.active_shell_section {
            Some(s) => state.session.quick_draw_area(c, s),
            None => Err(keystone_session::CommandError("Define a shell section before drawing areas".into())),
        },
        _ => {
            let Some(section) = state.active_section else {
                state.status = "Define a frame section before drawing".into();
                return;
            };
            match (t, q.kind) {
                (QuickTarget::Segment(a, b), _) => state.session.quick_draw_frame(*a, *b, section),
                (QuickTarget::Cell(c), QuickKind::Braces) => state.session.quick_draw_braces(c, q.brace, section, releases),
                (QuickTarget::Cell(c), _) => state.session.quick_draw_secondary_beams(c, q.beams, q.along_u, section, releases),
            }
        }
    };
    if matches!(result, Ok(None)) {
        state.status = format!("Quick draw: the {} are there already", q.kind.label());
    }
    state.apply(result);
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::GridDef;

    /// A portal model with a further grid system turned 30° at (20, 0, 0).
    fn rotated() -> (State, GridDef, Rect) {
        let mut s = State::new(keystone_core::templates::portal_frame_2d(2, 6.0, 1, 4.0));
        let mut def = GridDef::cartesian("Wing", &[0.0, 6.0, 12.0], &[0.0, 5.0], &[0.0, 4.0]);
        def.origin = [20.0, 0.0, 0.0];
        def.rotation = 30.0;
        s.model.grid.systems.push(def.clone());
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        (s, def, rect)
    }

    fn look(s: &mut State, rect: Rect, pts: &[[f64; 3]]) {
        if let Some((yaw, pitch)) = s.view.camera_angles(&s.model.grid) {
            s.camera.set_view(yaw, pitch);
        }
        s.camera.fit(rect, pts);
    }

    #[test]
    fn quick_draw_along_a_rotated_grid_line_and_on_its_level_in_3d() {
        let (mut s, def, rect) = rotated();
        let close = |a: [f64; 3], b: [f64; 3]| keystone_core::distance(a, b) < 1e-6;
        // The elevation along the system's Y line y = 5: a cell between x = 6 and 12.
        s.view = ViewPlane::SystemLine { system: 1, axis: 1, line: 1 };
        let corners: Vec<[f64; 3]> = [[0.0, 5.0, 0.0], [12.0, 5.0, 4.0]].iter().map(|&p| def.cartesian_to_global(p)).collect();
        look(&mut s, rect, &corners);
        s.quick.kind = QuickKind::Areas;
        let h = s.camera.project(rect, def.cartesian_to_global([9.0, 5.0, 2.0]));
        let Ok(QuickTarget::Cell(c)) = target(&s, rect, h) else { panic!("{:?}", target(&s, rect, h)) };
        assert!(close(c[0], def.cartesian_to_global([6.0, 5.0, 0.0])) && close(c[2], def.cartesian_to_global([12.0, 5.0, 4.0])), "{c:?}");
        // A frame on its line x = 12, from the base to the level.
        s.quick.kind = QuickKind::Frames;
        let h = s.camera.project(rect, def.cartesian_to_global([12.0, 5.0, 1.5]));
        let Ok(QuickTarget::Segment(a, b)) = target(&s, rect, h) else { panic!("{:?}", target(&s, rect, h)) };
        assert!(close(a, def.cartesian_to_global([12.0, 5.0, 0.0])) && close(b, def.cartesian_to_global([12.0, 5.0, 4.0])));
        apply(&mut s, &QuickTarget::Segment(a, b));
        assert!(s.model.frames.values().any(|f| close(s.model.joints[f.joint_i].position, a) && close(s.model.joints[f.joint_j].position, b)));

        // In 3D on the system's level Z = 4: cells along its rotated axes.
        s.view = ViewPlane::ThreeD;
        s.aids.work_plane = crate::drawing::WorkPlaneMode::Grid { system: 1, axis: 2, line: 1 };
        s.camera.set_view(-60.0, 35.0);
        let all: Vec<[f64; 3]> = [[0.0, 0.0, 4.0], [12.0, 5.0, 4.0], [0.0, 5.0, 0.0]].iter().map(|&p| def.cartesian_to_global(p)).collect();
        s.camera.fit(rect, &all);
        s.quick.kind = QuickKind::Beams;
        let h = s.camera.project(rect, def.cartesian_to_global([3.0, 2.0, 4.0]));
        let Ok(QuickTarget::Cell(c)) = target(&s, rect, h) else { panic!("{:?}", target(&s, rect, h)) };
        assert!(close(c[0], def.cartesian_to_global([0.0, 0.0, 4.0])) && close(c[2], def.cartesian_to_global([6.0, 5.0, 4.0])), "{c:?}");
        // A work plane through three points has no grid lines.
        s.aids.work_plane = crate::drawing::WorkPlaneMode::Points([[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 1.0]]);
        assert!(target(&s, rect, h).unwrap_err().contains("work plane"));
        // The global grid's level under the pointer with the automatic work plane.
        s.aids.work_plane = crate::drawing::WorkPlaneMode::Auto;
        s.camera.fit(rect, &[[0.0, 0.0, 4.0], [12.0, 0.0, 4.0]]);
        assert!(line_plane(&s, rect, s.camera.project(rect, [3.0, 0.0, 4.0])).is_ok());
    }
}
