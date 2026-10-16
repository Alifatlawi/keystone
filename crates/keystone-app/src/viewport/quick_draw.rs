//! Draw › Quick draw: click a grid line segment (frames) or a grid cell
//! (braces, secondary beams, areas) in a plan or elevation window.

use super::*;
use keystone_core::edit::quick_draw::{self as qd, GridPlane};

/// What a click would draw.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum QuickTarget {
    Segment([f64; 3], [f64; 3]),
    Cell([[f64; 3]; 4]),
}

/// The grid segment or cell under the pointer, or why there is none.
pub(crate) fn target(state: &State, rect: Rect, h: Pos2) -> Result<QuickTarget, String> {
    let Some((axis, level)) = state.view.coordinate(&state.model.grid) else {
        return Err("Quick draw works in a plan or elevation window".into());
    };
    let plane = GridPlane { axis, level };
    let p = plane_point(state, rect, h).ok_or("point the mouse at the grid")?;
    match state.quick.kind {
        QuickKind::Frames => {
            // Reach: 12 pixels in model units.
            let q = plane_point(state, rect, h + vec2(12.0, 0.0)).unwrap_or(p);
            let reach = keystone_core::distance(p, q).max(1e-9);
            qd::grid_segment_near(&state.model.grid, plane, p, reach)
                .map(|(a, b)| QuickTarget::Segment(a, b))
                .ok_or_else(|| "move onto a grid line between two intersections".into())
        }
        _ => qd::grid_cell_at(&state.model.grid, plane, p).map(QuickTarget::Cell).ok_or_else(|| "move inside a grid cell".into()),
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
