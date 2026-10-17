//! Placing points: the drawing tools, point picking, typed lengths and coordinate entry.

use super::*;

/// Uses `p` as the next point of the active drawing tool (or of the point
/// picking in progress).
pub fn place_point(state: &mut State, p: [f64; 3]) {
    state.aids.typed.clear();
    if state.aids.picking.is_some() {
        pick_point(state, p);
        return;
    }
    let tol = state.model.merge_tolerance();
    match state.tool {
        Tool::Select | Tool::QuickDraw => {}
        Tool::DrawFrame => match state.draw_from {
            None => state.draw_from = Some(p),
            Some(from) if crate::util::same_point(from, p, tol) => {}
            Some(from) => {
                if let Some(section) = state.active_section {
                    state.drawing(|state| {
                        state.edit("Drew frame", |m| {
                            let tol = m.merge_tolerance();
                            let i = m.joint_at_or_add(from, tol);
                            let j = m.joint_at_or_add(p, tol);
                            if m.frame_between(i, j).is_none() {
                                m.add_frame(i, j, section);
                            }
                        })
                    });
                    state.draw_from = Some(p);
                } else {
                    state.status = "Define a frame section before drawing".into();
                }
            }
        },
        Tool::DrawCurvedFrame => super::curve::place_curve_point(state, p),
        Tool::DrawJoint => state.drawing(|state| {
            state.edit("Added joint", |m| {
                let tol = m.merge_tolerance();
                m.joint_at_or_add(p, tol);
            })
        }),
        Tool::DrawLoadArea => {
            if state.floor.cells {
                return;
            }
            match state.model.joint_at(p, tol) {
                Some(j) if state.floor.draft.len() >= 3 && state.floor.draft.first() == Some(&j) => state.finish_floor_polygon(),
                Some(j) if !state.floor.draft.contains(&j) => state.floor.draft.push(j),
                Some(_) => {}
                None => state.status = "Floor load area corners are joints: snap to a joint".into(),
            }
        }
        Tool::DrawOpening if state.opening_rect => match state.area_draft.first() {
            None => state.area_draft.push(p),
            Some(&a) if crate::util::same_point(a, p, tol) => {}
            Some(&a) => match super::curve::tool_rectangle(state, a, p) {
                Some(corners) => {
                    state.area_draft.clear();
                    state.add_opening(&corners);
                }
                None => state.status = "Opening: the two corners must differ in two directions".into(),
            },
        },
        // Rectangular areas: two opposite corners on the drawing plane.
        Tool::DrawArea if state.area_rect => match state.area_draft.first() {
            None => state.area_draft.push(p),
            Some(&a) if crate::util::same_point(a, p, tol) => {}
            Some(&a) => match super::curve::tool_rectangle(state, a, p) {
                Some(corners) => {
                    state.area_draft = corners;
                    state.finish_area();
                }
                None => state.status = "Area: the two corners must differ along both sides of the drawing plane".into(),
            },
        },
        Tool::DrawArea | Tool::DrawOpening => {
            // Any number of corners; Enter, right-click or the first corner finishes.
            let draft = &state.area_draft;
            if draft.len() >= 3 && crate::util::same_point(draft[0], p, tol) {
                state.finish_area();
            } else if !draft.iter().any(|q| crate::util::same_point(*q, p, tol)) {
                state.area_draft.push(p);
            }
        }
    }
}

/// The corners of the rectangle with opposite corners `a` and `b`, in the
/// plane of the two coordinate axes along which they differ most (a plan
/// rectangle in a plan view, a wall opening in an elevation). `None` when
/// they differ along fewer than two axes.
pub fn rectangle_corners(a: [f64; 3], b: [f64; 3], tol: f64) -> Option<Vec<[f64; 3]>> {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let mut axes = [0usize, 1, 2];
    axes.sort_by(|&x, &y| d[y].abs().total_cmp(&d[x].abs()));
    let (u, v) = (axes[0].min(axes[1]), axes[0].max(axes[1]));
    if d[u].abs() <= tol || d[v].abs() <= tol {
        return None;
    }
    let mut c1 = a;
    c1[u] = b[u];
    let mut c3 = a;
    c3[v] = b[v];
    let mut c2 = a;
    c2[u] = b[u];
    c2[v] = b[v];
    Some(vec![a, c1, c2, c3])
}

fn pick_point(state: &mut State, p: [f64; 3]) {
    let tol = state.model.merge_tolerance();
    let Some(picking) = &mut state.aids.picking else { return };
    let points = match picking {
        Picking::Guide(v) | Picking::WorkPlane(v) | Picking::SelectPlane(v) | Picking::SelectPlanePolygon(v) => v,
        Picking::Measure(..) | Picking::Dimension(..) => return crate::dimensions::pick_point(state, p),
        Picking::GridOrigin(_) => {
            match state.model.joint_at(p, tol) {
                Some(j) => {
                    let at = state.model.joints[j].position;
                    state.aids.picked_origin = Some(at);
                    state.aids.picking = None;
                    state.status = format!("Grid origin at joint {}: Apply in the grid window to use it", state.model.joints[j].name);
                }
                None => state.status = "Grid origin: pick a joint (Esc cancels)".into(),
            }
            return;
        }
    };
    if points.iter().any(|q| crate::util::same_point(*q, p, tol)) {
        // The first corner again closes a plane polygon.
        let closes = matches!(picking, Picking::SelectPlanePolygon(v) if v.len() >= 3 && crate::util::same_point(v[0], p, tol));
        if closes {
            finish_plane_polygon(state);
        }
        return;
    }
    points.push(p);
    match picking.clone() {
        Picking::Guide(v) if v.len() == 2 => {
            state.aids.guides.push(Guide { a: v[0], b: v[1] });
            state.aids.picking = None;
            state.status = format!("Added guide line {}", state.aids.guides.len());
        }
        Picking::WorkPlane(v) if v.len() == 3 => {
            let p = [v[0], v[1], v[2]];
            state.aids.picking = None;
            if Plane::through(p).is_some() {
                state.aids.work_plane = WorkPlaneMode::Points(p);
                state.status = "Work plane set through 3 points".into();
            } else {
                state.status = "The 3 points are on one line; the work plane was not changed".into();
            }
        }
        Picking::SelectPlane(v) if v.len() == 3 => {
            state.aids.picking = None;
            state.select_in_plane([v[0], v[1], v[2]], keystone_session::SelectMode::Replace);
        }
        Picking::SelectPlane(v) => state.status = format!("Select in plane: pick point {} of 3 (Esc cancels)", v.len() + 1),
        Picking::SelectPlanePolygon(v) => state.status = plane_polygon_prompt(v.len()),
        Picking::Guide(_) => state.status = "Guide line: pick the second point".into(),
        Picking::WorkPlane(v) => state.status = format!("Work plane: pick point {} of 3", v.len() + 1),
        Picking::Measure(..) | Picking::Dimension(..) | Picking::GridOrigin(_) => {}
    }
}

/// The prompt of Select › In plane by a polygon boundary with `n` corners picked.
pub fn plane_polygon_prompt(n: usize) -> String {
    if n < 3 {
        format!("In plane by a polygon boundary: pick corner {} (Esc cancels)", n + 1)
    } else {
        format!("In plane by a polygon boundary: pick corner {} — the first corner, Enter or right-click closes it (Esc cancels)", n + 1)
    }
}

/// Closes the plane polygon being picked (three corners or more) and
/// selects the objects within it. True when it did.
pub fn finish_plane_polygon(state: &mut State) -> bool {
    let Some(Picking::SelectPlanePolygon(v)) = state.aids.picking.clone() else { return false };
    if v.len() < 3 {
        return false;
    }
    state.aids.picking = None;
    state.select_in_plane_polygon(&v, keystone_session::SelectMode::Replace);
    true
}

/// Keyboard input for the drawing aids, before the workbench shortcuts:
/// Escape cancels point picking; while drawing a frame, digits and operators
/// build a length, Backspace edits it, Enter draws the frame with that length
/// along the current direction and Escape clears it.
pub fn keys(ctx: &egui::Context, state: &mut State) {
    if matches!(&state.aids.picking, Some(Picking::SelectPlanePolygon(v)) if v.len() >= 3) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
        finish_plane_polygon(state);
        return;
    }
    if matches!(state.aids.picking, Some(Picking::Measure(..))) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
        crate::dimensions::finish_area(state);
        return;
    }
    if state.aids.picking.is_some() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        state.aids.picking = None;
        state.status = "Point picking cancelled".into();
        return;
    }
    if state.tool != Tool::DrawFrame || state.draw_from.is_none() || state.aids.picking.is_some() {
        state.aids.typed.clear();
        return;
    }
    let mut typed = std::mem::take(&mut state.aids.typed);
    ctx.input_mut(|i| {
        i.events.retain(|e| match e {
            egui::Event::Text(t) if t.chars().all(|c| c.is_ascii_digit() || ".+-*/()^ ".contains(c)) && !(typed.is_empty() && t.trim().is_empty()) => {
                typed.push_str(t);
                false
            }
            _ => true,
        })
    });
    if !typed.is_empty() {
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace)) {
            typed.pop();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            typed.clear();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            apply_typed_length(state, &typed);
            return;
        }
    }
    state.aids.typed = typed;
}

/// Draws the frame from the previous point with the typed length along the current direction.
pub fn apply_typed_length(state: &mut State, text: &str) {
    let units = state.units();
    let (Some(from), Some(dir)) = (state.draw_from, state.aids.direction) else {
        state.status = "Point in the direction of the frame, then type its length".into();
        return;
    };
    match crate::drawing::expr::eval(text, &state.model.parameters) {
        Ok(v) if v > 0.0 => {
            let len = units.from_display(Quantity::Length, v);
            let p = v3(from) + v3(dir) * len;
            place_point(state, p.to_array());
        }
        Ok(_) => state.status = "The length must be positive".into(),
        Err(e) => state.status = format!("Length '{}': {e}", text.trim()),
    }
}

/// Parses a coordinate entry: `x, y, z` (or `a, b` in the plane of a plan or
/// elevation) or `@dx, dy, dz` relative to the previous point. Values are in
/// display units and may be formulas. Three values are coordinates of the
/// active coordinate system (`aids.csys`: the global system or a grid
/// system, cylindrical systems take r, θ in degrees, z; relative entries
/// are along the system's axes).
pub fn parse_point(state: &State, text: &str) -> Result<[f64; 3], String> {
    let text = text.trim();
    let (relative, body) = match text.strip_prefix('@') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let units = state.units();
    let raw = crate::drawing::expr::eval_list(body, &state.model.parameters)?;
    let csys = (state.aids.csys > 0).then(|| state.model.grid.csys(state.aids.csys)).flatten();
    let angle_axis = |k: usize| !relative && raw.len() == 3 && csys.as_ref().is_some_and(|d| d.kind.is_angle(k));
    let vals: Vec<f64> = raw.iter().enumerate().map(|(k, &v)| if angle_axis(k) { v } else { units.from_display(Quantity::Length, v) }).collect();
    let plane = crate::drawing::view_plane(state);
    let p = match (vals.len(), plane) {
        (3, _) => match &csys {
            Some(d) if relative => {
                let (x, y, z) = (v3(d.x_dir()), v3(d.y_dir()), v3(d.z_dir()));
                x * vals[0] + y * vals[1] + z * vals[2]
            }
            Some(d) => v3(d.to_global([vals[0], vals[1], vals[2]])),
            None => DVec3::new(vals[0], vals[1], vals[2]),
        },
        (2, Some(pl)) => {
            if relative { pl.u * vals[0] + pl.v * vals[1] } else { pl.point(vals[0], vals[1]) }
        }
        _ => return Err("Enter x, y, z or @dx, dy, dz".into()),
    };
    if relative {
        let base = previous_point(state).ok_or("No previous point for a relative entry (@)")?;
        Ok((v3(base) + p).to_array())
    } else {
        Ok(p.to_array())
    }
}
