//! Grid lines, grid bubbles, dimension strings and level labels of every
//! visible grid system (the global grid and the further, rotated or
//! cylindrical systems of Define › Grid systems…).

use super::*;

pub(crate) fn grid_extension(model_size: f64) -> f64 {
    0.06 * model_size
}

fn extension(state: &State) -> f64 {
    let (lo, hi) = state.model.bounds();
    grid_extension(keystone_core::distance(lo, hi).max(1.0))
}

/// Where the label of a drawn grid line goes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LineLabel {
    None,
    /// A bubble beyond the start and/or end of the line (plans).
    Bubble(String, BubbleEnd),
    /// A bubble above the top end of a vertical line (elevations).
    Top(String),
    /// A bubble on a full circle at this point (cylindrical grids).
    OnCircle(String, [f64; 3]),
    /// A level (Z line in an elevation): its elevation and own label.
    Level(f64, Option<String>),
}

/// A grid line as drawn in the current view: a polyline in world coordinates.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ViewLine {
    pub pts: Vec<[f64; 3]>,
    pub dashed: bool,
    pub label: LineLabel,
}

/// A dimension string: ticks along a straight line; the text between two
/// ticks is their distance (or, with `angles`, the angle between radial lines).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DimChain {
    pub ticks: Vec<[f64; 3]>,
    /// Texts between ticks (one fewer than ticks), in display units.
    pub texts: Vec<String>,
    /// Direction away from the grid (world): the texts go on that side.
    pub away: [f64; 3],
    /// Pixels the chain is drawn further along `away` (clear of the bubbles).
    pub shift: f32,
}

fn unit(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-12);
    [d[0] / l, d[1] / l, d[2] / l]
}

const DOWN: [f64; 3] = [0.0, 0.0, -1.0];

/// The grid of the current view: lines and dimension strings.
#[derive(Debug, Clone, Default)]
pub(crate) struct ViewGrid {
    pub lines: Vec<ViewLine>,
    pub dims: Vec<DimChain>,
    /// Floor names at the level outlines of the 3D view.
    pub level_names: Vec<(String, [f64; 3])>,
}

fn span(v: &[f64]) -> (f64, f64) {
    if v.is_empty() { (0.0, 0.0) } else { (v[0], v[v.len() - 1]) }
}

fn visible(def: &GridDef, axis: usize) -> Vec<(usize, &keystone_core::GridLine)> {
    def.lines[axis].iter().enumerate().filter(|(_, l)| l.visible).collect()
}

/// Spacing texts between consecutive values.
fn spacing_texts(state: &State, values: &[f64]) -> Vec<String> {
    let u = state.units();
    values.windows(2).map(|w| fmt_num(u.to_display(Quantity::Length, (w[1] - w[0]).abs()))).collect()
}

/// Chains of `ticks` (local coordinates of `def`, sorted along the chain)
/// at the start of the crossing lines, drawn beyond their bubbles, plus the
/// overall dimension further out when there are more than two.
fn push_chain(out: &mut Vec<DimChain>, state: &State, def: &GridDef, values: &[f64], at: impl Fn(f64, f64) -> [f64; 3], offset: f64) {
    if values.len() < 2 {
        return;
    }
    let ticks: Vec<[f64; 3]> = values.iter().map(|&v| def.cartesian_to_global(at(v, offset))).collect();
    let away = unit(def.cartesian_to_global(at(values[0], 0.0)), def.cartesian_to_global(at(values[0], 1.0)));
    out.push(DimChain { texts: spacing_texts(state, values), ticks, away, shift: 30.0 });
    if values.len() > 2 {
        let ends = [values[0], values[values.len() - 1]];
        let ticks: Vec<[f64; 3]> = ends.iter().map(|&v| def.cartesian_to_global(at(v, offset))).collect();
        out.push(DimChain { texts: spacing_texts(state, &ends), ticks, away, shift: 48.0 });
    }
}

/// The elevations a grid system is limited to by its storey range (ETABS:
/// a grid system applies to a range of stories), if any.
fn storey_range(state: &State, def: &GridDef) -> Option<(f64, f64)> {
    def.storeys.as_ref().and_then(|r| state.model.storey_range_z(r))
}

/// True when grid system `def` applies at elevation `z` (no storey range,
/// or `z` within it).
pub(crate) fn applies_at(state: &State, def: &GridDef, z: f64) -> bool {
    let tol = state.model.merge_tolerance().max(1e-4);
    storey_range(state, def).is_none_or(|(lo, hi)| z >= lo - tol && z <= hi + tol)
}

/// Clips the elevations `(z0, z1)` of vertical grid lines to the system's storey range.
fn clip_to_range(state: &State, def: &GridDef, (z0, z1): (f64, f64)) -> (f64, f64) {
    match storey_range(state, def) {
        Some((lo, hi)) if lo.max(z0) < hi.min(z1) => (lo.max(z0), hi.min(z1)),
        Some((lo, hi)) => (lo, hi),
        None => (z0, z1),
    }
}

/// The plane of the view when it is horizontal: its elevation.
fn plan_z(state: &State) -> Option<f64> {
    match state.view.plane(&state.model.grid) {
        Some(p) if p.normal[2].abs() > 1.0 - 1e-9 => Some(p.point[2]),
        _ => None,
    }
}

/// Lines and dimension strings of a grid system in a plan at elevation `z`.
fn plan_of(out: &mut ViewGrid, state: &State, def: &GridDef, z: f64, ext: f64) {
    level_of(out, state, def, z - def.origin[2], ext);
}

/// Lines and dimension strings of a grid system on its level `zl` (its own
/// Z: a plan, or the inclined plane of an inclined system).
fn level_of(out: &mut ViewGrid, state: &State, def: &GridDef, zl: f64, ext: f64) {
    for l in def.level_lines(zl, ext) {
        let label = match &l.shape {
            LineShape::Arc { .. } if l.shape.is_full_circle() => {
                // On the circle between the first two radial lines.
                let t = visible(def, 1).iter().map(|(_, g)| g.ordinate).collect::<Vec<_>>();
                let a = match t.len() {
                    0 => 0.0,
                    1 => t[0] + 15.0,
                    _ => (t[0] + t[1]) / 2.0,
                };
                let r = def.lines[0][l.index].ordinate;
                if l.bubble == BubbleEnd::None { LineLabel::None } else { LineLabel::OnCircle(l.label.clone(), def.to_global([r, a, zl])) }
            }
            _ => LineLabel::Bubble(l.label.clone(), l.bubble),
        };
        out.lines.push(ViewLine { pts: l.shape.polyline(96), dashed: false, label });
    }
    if !def.dimensions {
        return;
    }
    let xs: Vec<f64> = visible(def, 0).iter().map(|(_, l)| l.ordinate).collect();
    let ys: Vec<f64> = visible(def, 1).iter().map(|(_, l)| l.ordinate).collect();
    match def.kind {
        GridKind::Cartesian => {
            let (y0, _) = span(&ys);
            let (x0, _) = span(&xs);
            push_chain(&mut out.dims, state, def, &xs, |v, o| [v, y0 - o, zl], ext);
            push_chain(&mut out.dims, state, def, &ys, |v, o| [x0 - o, v, zl], ext);
        }
        GridKind::Cylindrical => {
            // Radii along the first radial line, angles on the outer circle.
            let t0 = ys.first().copied().unwrap_or(0.0).to_radians();
            let radii: Vec<f64> = std::iter::once(0.0).chain(xs.iter().copied().filter(|r| *r > 1e-12)).collect();
            if radii.len() >= 2 {
                let ticks: Vec<[f64; 3]> = radii.iter().map(|&r| def.cartesian_to_global([r * t0.cos(), r * t0.sin(), zl])).collect();
                let away = unit(def.cartesian_to_global([0.0, 0.0, zl]), def.cartesian_to_global([t0.sin(), -t0.cos(), zl]));
                out.dims.push(DimChain { texts: spacing_texts(state, &radii), ticks, away, shift: 0.0 });
            }
        }
    }
}

/// Lines of the elevation along a vertical plane through line `k` of
/// direction `axis` of `def`: the lines crossing the plane (vertical) and
/// the system's Z lines (levels).
fn elevation_of(out: &mut ViewGrid, state: &State, def: &GridDef, axis: usize, k: usize, ext: f64) {
    let Some(line) = def.lines[axis].get(k) else { return };
    let across = 1 - axis; // the direction whose lines cross the plane
    let crossing: Vec<(usize, &keystone_core::GridLine)> = match def.kind {
        GridKind::Cylindrical => visible(def, 0).into_iter().filter(|(_, l)| l.ordinate > 1e-12).collect(),
        GridKind::Cartesian => visible(def, across),
    };
    let levels: Vec<(usize, &keystone_core::GridLine)> = visible(def, 2).into_iter().filter(|(_, l)| applies_at(state, def, l.ordinate + def.origin[2])).collect();
    let (z0, z1) = if levels.is_empty() { span(&state.model.grid.z) } else { span(&levels.iter().map(|(_, l)| l.ordinate + def.origin[2]).collect::<Vec<_>>()) };
    let (z0, z1) = clip_to_range(state, def, (z0, z1));
    // Local (u, z) of the plane → global.
    let point = |u: f64, z: f64| -> [f64; 3] {
        match def.kind {
            GridKind::Cartesian if axis == 0 => def.cartesian_to_global([line.ordinate, u, z - def.origin[2]]),
            GridKind::Cartesian => def.cartesian_to_global([u, line.ordinate, z - def.origin[2]]),
            GridKind::Cylindrical => def.to_global([u, line.ordinate, z - def.origin[2]]),
        }
    };
    let us: Vec<f64> = crossing.iter().map(|(_, l)| l.ordinate).collect();
    let (u0, u1) = span(&us);
    let u0 = if def.kind == GridKind::Cylindrical { 0.0 } else { u0 - ext };
    for (_, l) in &crossing {
        let label = if l.bubble == BubbleEnd::None { LineLabel::None } else { LineLabel::Top(l.label.clone()) };
        out.lines.push(ViewLine { pts: vec![point(l.ordinate, z0), point(l.ordinate, z1 + ext)], dashed: false, label });
    }
    for (_, l) in &levels {
        let z = l.ordinate + def.origin[2];
        out.lines.push(ViewLine { pts: vec![point(u0, z), point(u1 + ext, z)], dashed: false, label: LineLabel::Level(z, Some(l.label.clone())) });
    }
    if def.dimensions {
        let off = 0.35 * ext;
        if us.len() >= 2 {
            let ticks = us.iter().map(|&u| point(u, z0)).collect();
            // Down the system's Z (global −Z unless inclined).
            let down = if def.is_inclined() { def.z_dir().map(|c| -c) } else { DOWN };
            out.dims.push(DimChain { texts: spacing_texts(state, &us), ticks, away: down, shift: 20.0 });
        }
        let zs: Vec<f64> = levels.iter().map(|(_, l)| l.ordinate + def.origin[2]).collect();
        if zs.len() >= 2 {
            let ticks = zs.iter().map(|&z| point(u0 + ext - off, z)).collect();
            let away = unit(point(u0, z0), point(u0 - 1.0, z0));
            out.dims.push(DimChain { texts: spacing_texts(state, &zs), ticks, away, shift: 0.0 });
        }
    }
}

/// The global grid in its own plans and elevations (as before grid systems).
fn global_of(out: &mut ViewGrid, state: &State, def: &GridDef, ext: f64) {
    let g = &state.model.grid;
    let xs: Vec<(usize, &keystone_core::GridLine)> = visible(def, 0);
    let ys: Vec<(usize, &keystone_core::GridLine)> = visible(def, 1);
    let zs: Vec<(usize, &keystone_core::GridLine)> = visible(def, 2).into_iter().filter(|(_, l)| applies_at(state, def, l.ordinate)).collect();
    let vals = |v: &[(usize, &keystone_core::GridLine)]| v.iter().map(|(_, l)| l.ordinate).collect::<Vec<f64>>();
    let (xv, yv, zv) = (vals(&xs), vals(&ys), vals(&zs));
    let (x0, x1) = span(&xv);
    let (y0, y1) = span(&yv);
    let (z0, z1) = clip_to_range(state, def, span(&zv));
    let own = |axis: usize, k: usize| g.has_own_label(axis, k).then(|| g.label(axis, k));
    match state.view {
        ViewPlane::ElevationXZ(_) | ViewPlane::ElevationYZ(_) => {
            let Some((axis, at)) = state.view.coordinate(g) else { return };
            // Lines crossing the plane: X lines in XZ (axis 1), Y lines in YZ.
            let (crossing, cv, (a0, a1)) = if axis == 1 { (&xs, &xv, (x0, x1)) } else { (&ys, &yv, (y0, y1)) };
            let p = |u: f64, z: f64| if axis == 1 { [u, at, z] } else { [at, u, z] };
            for (_, l) in crossing {
                let label = if l.bubble == BubbleEnd::None { LineLabel::None } else { LineLabel::Top(l.label.clone()) };
                out.lines.push(ViewLine { pts: vec![p(l.ordinate, z0), p(l.ordinate, z1 + ext)], dashed: false, label });
            }
            for (k, l) in &zs {
                out.lines.push(ViewLine { pts: vec![p(a0 - ext, l.ordinate), p(a1 + ext, l.ordinate)], dashed: false, label: LineLabel::Level(l.ordinate, own(2, *k)) });
            }
            if def.dimensions {
                let off = 0.35 * ext;
                if cv.len() >= 2 {
                    out.dims.push(DimChain { texts: spacing_texts(state, cv), ticks: cv.iter().map(|&u| p(u, z0)).collect(), away: DOWN, shift: 20.0 });
                }
                if zv.len() >= 2 {
                    let away = unit(p(a0, z0), p(a0 - 1.0, z0));
                    out.dims.push(DimChain { texts: spacing_texts(state, &zv), ticks: zv.iter().map(|&z| p(a0 - off, z)).collect(), away, shift: 0.0 });
                }
            }
        }
        _ => {
            let z = plan_z(state).unwrap_or(z0);
            if !applies_at(state, def, z) {
                return;
            }
            plan_of(out, state, def, z, ext);
            if state.view == ViewPlane::ThreeD {
                for &zl in zv.iter().skip(1) {
                    let c = [[x0, y0, zl], [x1, y0, zl], [x1, y1, zl], [x0, y1, zl], [x0, y0, zl]];
                    out.lines.push(ViewLine { pts: c.to_vec(), dashed: true, label: LineLabel::None });
                    if let Some(name) = crate::state::level_name(&state.model, zl) {
                        out.level_names.push((name, [x0, y0, zl]));
                    }
                }
            }
        }
    }
}

/// Every grid line, dimension string and level name of the current view.
pub(crate) fn view_grid(state: &State) -> ViewGrid {
    let mut out = ViewGrid::default();
    let g = &state.model.grid;
    let ext = extension(state);
    let global = g.global();
    match state.view {
        ViewPlane::SystemLine { .. } => {
            if let Some((def, axis, k)) = state.view.system_line(g) {
                if axis == 2 && def.is_inclined() {
                    // An inclined system's level: only its own lines lie in it.
                    level_of(&mut out, state, &def, def.lines[2][k].ordinate, ext);
                } else if axis == 2 {
                    let z = def.origin[2] + def.lines[2][k].ordinate;
                    if global.visible && !global.lines.iter().all(|l| l.is_empty()) && applies_at(state, &global, z) {
                        plan_of(&mut out, state, &global, z, ext);
                    }
                    for d in g.systems.iter().filter(|d| d.visible && !d.is_inclined() && applies_at(state, d, z)) {
                        plan_of(&mut out, state, d, z, ext);
                    }
                } else {
                    elevation_of(&mut out, state, &def, axis, k, ext);
                }
            }
        }
        _ => {
            if global.visible && !global.lines.iter().all(|l| l.is_empty()) {
                global_of(&mut out, state, &global, ext);
            }
            // Further systems: in plans at the plan's elevation, in 3D at their
            // lowest level (inclined systems only in 3D, on their own lowest level).
            let plan = plan_z(state);
            if plan.is_some() || state.view == ViewPlane::ThreeD {
                for d in g.systems.iter().filter(|d| d.visible) {
                    if d.is_inclined() {
                        if plan.is_none() {
                            let zl = d.lines[2].iter().find(|l| l.visible).map_or(0.0, |l| l.ordinate);
                            level_of(&mut out, state, d, zl, ext);
                        }
                        continue;
                    }
                    let z = plan.unwrap_or_else(|| storey_range(state, d).map_or(d.levels()[0], |r| r.0));
                    if applies_at(state, d, z) {
                        plan_of(&mut out, state, d, z, ext);
                    }
                }
            }
        }
    }
    out
}

/// Grid intersections of every visible grid system in the current view
/// (snapping, zoom to fit). A system without Z lines has points on every plan.
pub(crate) fn grid_points(state: &State) -> Vec<[f64; 3]> {
    let g = &state.model.grid;
    let tol = state.model.merge_tolerance();
    let plan = plan_z(state);
    let mut out = Vec::new();
    for def in g.all().into_iter().filter(|d| d.visible) {
        let mut def = def;
        // (An inclined system's points lie on its own levels only.)
        if let (Some(z), true) = (plan, !def.is_inclined() && def.lines[2].iter().all(|l| !l.visible)) {
            def.lines[2] = vec![keystone_core::GridLine::new(z - def.origin[2], "")];
        }
        out.extend(def.points().into_iter().filter(|p| state.view.contains(g, *p, tol) && applies_at(state, &def, p[2])));
    }
    out
}

/// Grid lines in world coordinates, as [`draw_grid`] draws them (for the GPU).
pub(crate) fn grid_lines(state: &State) -> Vec<GridLine> {
    let mut out = Vec::new();
    for l in view_grid(state).lines {
        for w in l.pts.windows(2) {
            out.push(GridLine { a: w[0], b: w[1], dashed: l.dashed });
        }
    }
    out
}

#[cfg(test)]
#[path = "grid_tests.rs"]
mod tests;

/// Text centred at `pos`, turned by `angle` (radians, kept upright).
fn turned_text(painter: &egui::Painter, pos: Pos2, text: &str, angle: f32, color: Color32, font: FontId) {
    let mut angle = angle;
    if angle > std::f32::consts::FRAC_PI_2 + 1e-3 {
        angle -= std::f32::consts::PI;
    } else if angle < -std::f32::consts::FRAC_PI_2 + 1e-3 {
        angle += std::f32::consts::PI;
    }
    let galley = painter.layout_no_wrap(text.to_string(), font, color);
    let half = galley.size() / 2.0;
    let (s, c) = angle.sin_cos();
    let rotated = vec2(c * half.x - s * half.y, s * half.x + c * half.y);
    painter.add(egui::epaint::TextShape::new(pos - rotated, galley, color).with_angle(angle));
}

/// Grid bubbles, dimension strings and level labels, plus the lines
/// themselves unless `lines` is false (the GPU draws them).
pub(crate) fn draw_grid(painter: &egui::Painter, state: &State, rect: Rect, pal: &Palette, lines: bool) {
    let vg = view_grid(state);
    if vg.lines.is_empty() {
        return;
    }
    let cam = state.camera;
    let p = |v: [f64; 3]| cam.project_checked(rect, v).filter(|_| cam.depth(rect, v) >= cam.near_depth(rect));
    let stroke = Stroke::new(1.0, pal.grid);
    let font = FontId::proportional(11.0);
    let bubble = |pos: Pos2, text: &str| {
        let r = (9.0f32).max(4.0 + 3.2 * text.chars().count() as f32);
        painter.circle(pos, r, pal.background, Stroke::new(1.0, pal.grid_text));
        painter.text(pos, Align2::CENTER_CENTER, text, FontId::proportional(10.0), pal.grid_text);
    };
    // Level labels of a Z line from `a` to `b`: "Z=3.5" left of its start
    // (with the line's own label), or, when the level is a storey's floor
    // (or the base), a level head with the floor's name and elevation right
    // of its end (ETABS and Revit show storey levels there; long names stay
    // clear of the frame).
    let level_label = |a: [f64; 3], b: [f64; 3], z: f64, own: &Option<String>| {
        let v = fmt_num(state.units().to_display(Quantity::Length, z));
        match crate::state::level_name(&state.model, z) {
            Some(name) => {
                if let Some(sb) = p(b) {
                    let tri = [sb + vec2(4.0, 0.0), sb + vec2(12.0, -5.0), sb + vec2(12.0, 5.0)];
                    painter.add(Shape::convex_polygon(tri.to_vec(), pal.grid_text, Stroke::NONE));
                    painter.text(sb + vec2(16.0, 0.0), Align2::LEFT_CENTER, format!("{name}  Z={v}"), font.clone(), pal.grid_text);
                }
            }
            None => {
                if let Some(sa) = p(a) {
                    let text = match own {
                        Some(l) => format!("{l}  Z={v}"),
                        None => format!("Z={v}"),
                    };
                    painter.text(sa + vec2(-6.0, 0.0), Align2::RIGHT_CENTER, text, font.clone(), pal.grid_text);
                }
            }
        }
    };
    for l in &vg.lines {
        if lines {
            let pts: Option<Vec<Pos2>> = if l.pts.len() == 2 {
                cam.project_segment(rect, l.pts[0], l.pts[1]).map(|(a, b)| vec![a, b])
            } else {
                l.pts.iter().map(|v| p(*v)).collect()
            };
            if let Some(pts) = pts {
                if l.dashed {
                    for s in Shape::dashed_line(&pts, stroke, 4.0, 6.0) {
                        painter.add(s);
                    }
                } else {
                    painter.add(Shape::line(pts, stroke));
                }
            }
        }
        let (Some(&first), Some(&last)) = (l.pts.first(), l.pts.last()) else { continue };
        match &l.label {
            LineLabel::None => {}
            LineLabel::Bubble(text, end) => {
                let n = l.pts.len();
                // Beyond an end, along the line's direction there.
                let beyond = |at: [f64; 3], next: [f64; 3]| {
                    if let (Some(sa), Some(sb)) = (p(at), p(next)) {
                        let d = (sa - sb).normalized();
                        let r = (9.0f32).max(4.0 + 3.2 * text.chars().count() as f32);
                        bubble(sa + d * (3.0 + r), text);
                    }
                };
                if end.at_start() {
                    beyond(first, l.pts[1.min(n - 1)]);
                }
                if end.at_end() {
                    beyond(last, l.pts[n.saturating_sub(2)]);
                }
            }
            LineLabel::Top(text) => {
                if let Some(top) = p(last) {
                    bubble(top + vec2(0.0, -12.0), text);
                }
            }
            LineLabel::OnCircle(text, at) => {
                if let Some(s) = p(*at) {
                    bubble(s, text);
                }
            }
            LineLabel::Level(z, own) => level_label(first, last, *z, own),
        }
    }
    for (name, at) in &vg.level_names {
        if let Some(s) = p(*at) {
            painter.text(s + vec2(-6.0, 0.0), Align2::RIGHT_CENTER, name, font.clone(), pal.grid_text);
        }
    }
    // Dimension strings: the line, a tick at each grid line, the spacing between.
    let dim = Stroke::new(1.0, pal.grid_text);
    for d in &vg.dims {
        let pts: Option<Vec<Pos2>> = d.ticks.iter().map(|v| p(*v)).collect();
        let Some(pts) = pts else { continue };
        let (Some(&a0), Some(&b0)) = (pts.first(), pts.last()) else { continue };
        if (b0 - a0).length() < 1.0 {
            continue;
        }
        let dir = (b0 - a0).normalized();
        let n = vec2(-dir.y, dir.x);
        let t0 = d.ticks[0];
        let side = match p([t0[0] + d.away[0], t0[1] + d.away[1], t0[2] + d.away[2]]) {
            Some(q) if (q - a0).length() > 1e-3 => (q - a0).normalized(),
            _ => if n.y > 0.0 { -n } else { n },
        };
        let pts: Vec<Pos2> = pts.into_iter().map(|q| q + side * d.shift).collect();
        let (a, b) = (pts[0], pts[pts.len() - 1]);
        painter.line_segment([a, b], dim);
        for &t in &pts {
            // Architectural tick: a short slash.
            painter.line_segment([t - (dir + n) * 3.5, t + (dir + n) * 3.5], dim);
        }
        let angle = dir.y.atan2(dir.x);
        for (w, text) in pts.windows(2).zip(&d.texts) {
            if (w[1] - w[0]).length() < 8.0 * text.len() as f32 * 0.6 {
                continue;
            }
            let mid = w[0] + (w[1] - w[0]) / 2.0;
            turned_text(painter, mid + side * 7.0, text, angle, pal.grid_text, FontId::proportional(10.0));
        }
    }
}
