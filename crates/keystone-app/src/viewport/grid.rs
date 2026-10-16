//! Grid lines, grid bubbles and level labels.

use super::*;

pub(crate) fn grid_extension(model_size: f64) -> f64 {
    0.06 * model_size
}

pub(crate) fn grid_points(state: &State) -> Vec<[f64; 3]> {
    let g = &state.model.grid;
    let tol = state.model.merge_tolerance();
    let or0 = |v: &Vec<f64>| if v.is_empty() { vec![0.0] } else { v.clone() };
    let (xs, ys, zs) = (or0(&g.x), or0(&g.y), or0(&g.z));
    let mut out = Vec::with_capacity(xs.len() * ys.len() * zs.len());
    for &x in &xs {
        for &y in &ys {
            for &z in &zs {
                let p = [x, y, z];
                if state.view.contains(g, p, tol) {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// Grid lines in world coordinates, as [`draw_grid`] draws them (for the GPU).
pub(crate) fn grid_lines(state: &State) -> Vec<GridLine> {
    let g = &state.model.grid;
    let mut out = Vec::new();
    if g.x.is_empty() && g.y.is_empty() && g.z.is_empty() {
        return out;
    }
    let span = |v: &Vec<f64>| -> (f64, f64) { if v.is_empty() { (0.0, 0.0) } else { (v[0], *v.last().unwrap()) } };
    let (x0, x1) = span(&g.x);
    let (y0, y1) = span(&g.y);
    let (z0, z1) = span(&g.z);
    let ext = {
        let (lo, hi) = state.model.bounds();
        grid_extension(keystone_core::distance(lo, hi).max(1.0))
    };
    let mut line = |a: [f64; 3], b: [f64; 3], dashed: bool| out.push(GridLine { a, b, dashed });
    match state.view {
        ViewPlane::Plan(_) | ViewPlane::ThreeD => {
            let z = match state.view {
                ViewPlane::Plan(k) => g.z.get(k).copied().unwrap_or(0.0),
                _ => z0,
            };
            for &x in &g.x {
                line([x, y0 - ext, z], [x, y1 + ext, z], false);
            }
            for &y in &g.y {
                line([x0 - ext, y, z], [x1 + ext, y, z], false);
            }
            if state.view == ViewPlane::ThreeD {
                for &zl in g.z.iter().skip(1) {
                    let c = [[x0, y0, zl], [x1, y0, zl], [x1, y1, zl], [x0, y1, zl]];
                    for k in 0..4 {
                        line(c[k], c[(k + 1) % 4], true);
                    }
                }
            }
        }
        ViewPlane::ElevationXZ(k) => {
            let y = g.y.get(k).copied().unwrap_or(0.0);
            for &x in &g.x {
                line([x, y, z0], [x, y, z1 + ext], false);
            }
            for &z in &g.z {
                line([x0 - ext, y, z], [x1 + ext, y, z], false);
            }
        }
        ViewPlane::ElevationYZ(k) => {
            let x = g.x.get(k).copied().unwrap_or(0.0);
            for &y in &g.y {
                line([x, y, z0], [x, y, z1 + ext], false);
            }
            for &z in &g.z {
                line([x, y0 - ext, z], [x, y1 + ext, z], false);
            }
        }
    }
    out
}

/// Grid bubbles and level labels, plus the lines themselves unless `lines` is false.
pub(crate) fn draw_grid(painter: &egui::Painter, state: &State, rect: Rect, pal: &Palette, lines: bool) {
    let g = &state.model.grid;
    if g.x.is_empty() && g.y.is_empty() && g.z.is_empty() {
        return;
    }
    let cam = state.camera;
    let p = |v: [f64; 3]| cam.project_checked(rect, v).filter(|_| cam.depth(rect, v) >= cam.near_depth(rect));
    let span = |v: &Vec<f64>| -> (f64, f64) {
        if v.is_empty() { (0.0, 0.0) } else { (v[0], *v.last().unwrap()) }
    };
    let (x0, x1) = span(&g.x);
    let (y0, y1) = span(&g.y);
    let (z0, z1) = span(&g.z);
    let stroke = Stroke::new(1.0, pal.grid);
    let font = FontId::proportional(11.0);
    let segment = |a: [f64; 3], b: [f64; 3]| {
        if let Some((a, b)) = cam.project_segment(rect, a, b) {
            painter.line_segment([a, b], stroke);
        }
    };
    let bubble = |pos: Pos2, text: String| {
        painter.circle_stroke(pos, 9.0, Stroke::new(1.0, pal.grid_text));
        painter.text(pos, Align2::CENTER_CENTER, text, FontId::proportional(10.0), pal.grid_text);
    };
    // Bubble beyond the start `a` of a grid line running from `a` to `b`.
    let end_bubble = |a: [f64; 3], b: [f64; 3], text: String| {
        if let (Some(sa), Some(sb)) = (p(a), p(b)) {
            bubble(sa + (sa - sb).normalized() * 12.0, text);
        }
    };
    let ext = {
        let (lo, hi) = state.model.bounds();
        grid_extension(keystone_core::distance(lo, hi).max(1.0))
    };
    // Level labels of a Z line from `a` to `b`: "Z=3.5" left of its start,
    // or, when the level is a storey's floor (or the base), a level head
    // with the floor's name and elevation right of its end (ETABS and
    // Revit show storey levels there; long names stay clear of the frame).
    let level_label = |a: [f64; 3], b: [f64; 3], z: f64| {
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
                    painter.text(sa + vec2(-6.0, 0.0), Align2::RIGHT_CENTER, format!("Z={v}"), font.clone(), pal.grid_text);
                }
            }
        }
    };
    match state.view {
        ViewPlane::Plan(_) | ViewPlane::ThreeD => {
            let z = match state.view {
                ViewPlane::Plan(k) => g.z.get(k).copied().unwrap_or(0.0),
                _ => z0,
            };
            for (i, &x) in g.x.iter().enumerate() {
                let (a, b) = ([x, y0 - ext, z], [x, y1 + ext, z]);
                if lines {
                    segment(a, b);
                }
                end_bubble(a, b, GridSystem::x_label(i));
            }
            for (j, &y) in g.y.iter().enumerate() {
                let (a, b) = ([x0 - ext, y, z], [x1 + ext, y, z]);
                if lines {
                    segment(a, b);
                }
                end_bubble(a, b, (j + 1).to_string());
            }
            if state.view == ViewPlane::ThreeD {
                for &zl in g.z.iter().skip(1) {
                    if lines {
                        let c = [[x0, y0, zl], [x1, y0, zl], [x1, y1, zl], [x0, y1, zl], [x0, y0, zl]];
                        let pts: Option<Vec<Pos2>> = c.iter().map(|v| p(*v)).collect();
                        if let Some(pts) = pts {
                            for s in Shape::dashed_line(&pts, Stroke::new(1.0, pal.grid), 4.0, 6.0) {
                                painter.add(s);
                            }
                        }
                    }
                    // Floor names at the level outlines (models with storeys).
                    if let (Some(name), Some(at)) = (crate::state::level_name(&state.model, zl), p([x0, y0, zl])) {
                        painter.text(at + vec2(-6.0, 0.0), Align2::RIGHT_CENTER, name, font.clone(), pal.grid_text);
                    }
                }
            }
        }
        ViewPlane::ElevationXZ(k) => {
            let y = g.y.get(k).copied().unwrap_or(0.0);
            for (i, &x) in g.x.iter().enumerate() {
                let (a, b) = ([x, y, z0], [x, y, z1 + ext]);
                if lines {
                    segment(a, b);
                }
                if let Some(top) = p(b) {
                    bubble(top + vec2(0.0, -12.0), GridSystem::x_label(i));
                }
            }
            for &z in &g.z {
                let (a, b) = ([x0 - ext, y, z], [x1 + ext, y, z]);
                if lines {
                    segment(a, b);
                }
                level_label(a, b, z);
            }
        }
        ViewPlane::ElevationYZ(k) => {
            let x = g.x.get(k).copied().unwrap_or(0.0);
            for (j, &y) in g.y.iter().enumerate() {
                let (a, b) = ([x, y, z0], [x, y, z1 + ext]);
                if lines {
                    segment(a, b);
                }
                if let Some(top) = p(b) {
                    bubble(top + vec2(0.0, -12.0), (j + 1).to_string());
                }
            }
            for &z in &g.z {
                let (a, b) = ([x, y0 - ext, z], [x, y1 + ext, z]);
                if lines {
                    segment(a, b);
                }
                level_label(a, b, z);
            }
        }
    }
}
