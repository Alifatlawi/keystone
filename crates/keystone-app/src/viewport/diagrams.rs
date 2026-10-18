//! Supports, loads, deformed shapes, force diagrams and reactions.

use super::*;

pub(crate) fn draw_support(painter: &egui::Painter, p: Pos2, joint: &Joint, pal: &Palette) {
    let r = joint.restraint;
    let stroke = Stroke::new(1.5, pal.support);
    if r.iter().all(|&x| x) {
        let rect = Rect::from_center_size(p + vec2(0.0, 7.0), vec2(16.0, 6.0));
        painter.rect_filled(rect, 1.0, pal.support);
    } else if r[0] && r[1] && r[2] {
        let pts = vec![p, p + vec2(-7.0, 11.0), p + vec2(7.0, 11.0)];
        painter.add(Shape::convex_polygon(pts, pal.support, Stroke::NONE));
    } else if r[..3].iter().any(|&x| x) {
        let pts = vec![p, p + vec2(-7.0, 10.0), p + vec2(7.0, 10.0)];
        painter.add(Shape::convex_polygon(pts, Color32::TRANSPARENT, stroke));
        painter.line_segment([p + vec2(-8.0, 13.0), p + vec2(8.0, 13.0)], stroke);
    } else if r[3..].iter().any(|&x| x) {
        painter.rect_stroke(Rect::from_center_size(p, vec2(9.0, 9.0)), 0.0, stroke, StrokeKind::Outside);
    }
    if joint.spring.iter().any(|&k| k > 0.0) {
        let pts: Vec<Pos2> = (0..=6).map(|k| p + vec2(if k % 2 == 0 { -4.0 } else { 4.0 }, 4.0 + k as f32 * 2.5)).collect();
        painter.add(Shape::line(pts, stroke));
    }
}

/// Colour of joint constraint links.
const CONSTRAINT: Color32 = Color32::from_rgb(170, 110, 230);

/// Joint constraints: dashed links from each visible joint of a constraint to
/// their centre, a small diamond there with the constraint's name. Welds
/// link only the joints within their tolerance (pairwise).
pub(crate) fn draw_constraints(painter: &egui::Painter, model: &Model, joints: &[(JointId, Pos2)]) {
    if model.constraints.is_empty() {
        return;
    }
    let stroke = Stroke::new(1.2, CONSTRAINT);
    let at: HashMap<JointId, Pos2> = joints.iter().copied().collect();
    for (id, c) in model.constraints.iter() {
        let members: Vec<(JointId, Pos2)> = model.constraint_joints(id).into_iter().filter_map(|j| at.get(&j).map(|p| (j, *p))).collect();
        if members.len() < 2 {
            continue;
        }
        if let ConstraintKind::Weld { tolerance, .. } = c.kind {
            for (n, (a, pa)) in members.iter().enumerate() {
                for (b, pb) in &members[n + 1..] {
                    if distance(model.joints[*a].position, model.joints[*b].position) <= tolerance {
                        painter.circle_stroke(*pa, 6.0, stroke);
                        painter.line_segment([*pa, *pb], stroke);
                    }
                }
            }
            continue;
        }
        let n = members.len() as f32;
        let centre = (members.iter().fold(Vec2::ZERO, |s, (_, p)| s + p.to_vec2()) / n).to_pos2();
        for (_, p) in &members {
            painter.add(Shape::dashed_line(&[*p, centre], stroke, 5.0, 3.0));
        }
        let d = 4.5;
        let diamond = vec![centre + vec2(0.0, -d), centre + vec2(d, 0.0), centre + vec2(0.0, d), centre + vec2(-d, 0.0)];
        painter.add(Shape::convex_polygon(diamond, CONSTRAINT, Stroke::NONE));
        painter.text(centre + vec2(6.0, -6.0), Align2::LEFT_BOTTOM, &c.name, FontId::proportional(10.0), CONSTRAINT);
    }
}

/// A small spring symbol (zigzag) from `p` along the screen direction `dir`.
fn spring_symbol(painter: &egui::Painter, p: Pos2, dir: Vec2, stroke: Stroke) {
    let side = vec2(-dir.y, dir.x);
    let pts: Vec<Pos2> = (0..=6).map(|k| p + dir * (3.0 + k as f32 * 2.2) + side * if k == 0 || k == 6 { 0.0 } else if k % 2 == 0 { -3.5 } else { 3.5 }).collect();
    painter.add(Shape::line(pts, stroke));
    let base = p + dir * 16.0;
    painter.line_segment([base - side * 5.0, base + side * 5.0], stroke);
}

/// Line springs (spring symbols along the frame, on the side away from its
/// screen normal) and area springs (symbols at the area's centre).
pub(crate) fn draw_distributed_springs(painter: &egui::Painter, model: &Model, frames: &[FrameGeom], areas: &[AreaGeom], pal: &Palette) {
    let stroke = Stroke::new(1.2, pal.support);
    for f in frames {
        if !model.frames[f.id].line_spring.is_some_and(|s| !s.is_zero()) {
            continue;
        }
        let along = f.sb - f.sa;
        if along.length() < 20.0 {
            continue;
        }
        let normal = vec2(-along.y, along.x).normalized();
        // Hang the symbols below the member on screen.
        let down = if normal.y >= 0.0 { normal } else { -normal };
        for t in [0.2f32, 0.5, 0.8] {
            spring_symbol(painter, f.sa + along * t, down, stroke);
        }
    }
    for a in areas {
        if !model.areas[a.id].springs.is_some_and(|s| !s.is_zero()) {
            continue;
        }
        let c = a.centroid();
        for dx in [-10.0f32, 10.0] {
            spring_symbol(painter, c + vec2(dx, 0.0), vec2(0.0, 1.0), stroke);
        }
    }
}

/// Unit screen direction of a world-space direction at point `at`.
pub(crate) fn screen_dir(cam: &crate::viewport::camera::Camera, rect: Rect, at: [f64; 3], dir: [f64; 3]) -> Vec2 {
    let s = 1.0 / cam.scale;
    let v = cam.project(rect, add(at, dir, s)) - cam.project(rect, at);
    if v.length() < 1e-6 { Vec2::ZERO } else { v.normalized() }
}

/// The global direction of `d` for an object with local axes `rot`; X, Y, Z
/// along the axes of a load's user system `axes` (gravity stays −Z).
fn global_direction(d: LoadDirection, rot: Option<&Mat3>, axes: Option<&keystone_core::Axes3>) -> [f64; 3] {
    let row = |k: usize| rot.map(|r| [r[(k, 0)], r[(k, 1)], r[(k, 2)]]).unwrap_or([0.0; 3]);
    if let Some(v) = axes.and_then(|a| d.vector_in(Some(a))) {
        return v;
    }
    match d {
        LoadDirection::GlobalX => [1.0, 0.0, 0.0],
        LoadDirection::GlobalY => [0.0, 1.0, 0.0],
        LoadDirection::GlobalZ => [0.0, 0.0, 1.0],
        LoadDirection::Gravity => [0.0, 0.0, -1.0],
        LoadDirection::Local1 => row(0),
        LoadDirection::Local2 => row(1),
        LoadDirection::Local3 => row(2),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_loads(painter: &egui::Painter, state: &State, pattern: PatternId, frames: &[FrameGeom], areas: &[AreaGeom], rect: Rect, pal: &Palette) {
    let m = &state.model;
    let u = state.units();
    let cam = &state.camera;
    let tol = m.merge_tolerance();
    let stroke = Stroke::new(1.5, pal.load);
    let font = FontId::proportional(10.5);
    for l in m.joint_loads.iter().filter(|l| l.pattern == pattern) {
        let Some(j) = m.joints.get(l.joint) else { continue };
        if !state.view.contains(&m.grid, j.position, tol) || cam.depth(rect, j.position) < cam.near_depth(rect) || !ViewFilter::of(state).joint(l.joint, j.position) {
            continue;
        }
        let at = cam.project(rect, j.position);
        // Loads in joint local axes or a user system are drawn in their global direction.
        let values = m.joint_load_values(l);
        let f = [values[0], values[1], values[2]];
        let mag = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
        if mag > 0.0 {
            let d = screen_dir(cam, rect, j.position, [f[0] / mag, f[1] / mag, f[2] / mag]);
            let tail = at - d * 34.0;
            painter.arrow(tail, d * 30.0, stroke);
            painter.text(tail - d * 4.0, Align2::CENTER_CENTER, u.format_with_unit(Quantity::Force, mag), font.clone(), pal.load);
        }
        let mmag = (l.values[3].powi(2) + l.values[4].powi(2) + l.values[5].powi(2)).sqrt();
        if mmag > 0.0 {
            painter.circle_stroke(at, 12.0, stroke);
            painter.text(at + vec2(14.0, -12.0), Align2::LEFT_BOTTOM, format!("M {}", u.format_with_unit(Quantity::Moment, mmag)), font.clone(), pal.load);
        }
    }
    // Imposed displacements: a dashed arrow from the joint, in the joint's
    // restraint axes.
    for l in m.joint_displacements.iter().filter(|l| l.pattern == pattern) {
        let Some(j) = m.joints.get(l.joint) else { continue };
        if !state.view.contains(&m.grid, j.position, tol) || cam.depth(rect, j.position) < cam.near_depth(rect) || !ViewFilter::of(state).joint(l.joint, j.position) {
            continue;
        }
        let at = cam.project(rect, j.position);
        let g = keystone_core::to_global(&j.rotation().unwrap_or([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]), &l.values);
        let mag = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
        let text = if mag > 0.0 {
            let d = screen_dir(cam, rect, j.position, [g[0] / mag, g[1] / mag, g[2] / mag]);
            painter.extend(Shape::dashed_line(&[at, at + d * 26.0], stroke, 3.0, 2.0));
            painter.arrow(at + d * 20.0, d * 8.0, stroke);
            format!("δ {}", u.format_with_unit(Quantity::Displacement, mag))
        } else {
            "θ imposed".to_string()
        };
        painter.text(at + vec2(10.0, 14.0), Align2::LEFT_TOP, text, font.clone(), pal.load);
    }
    let visible: std::collections::HashMap<FrameId, &FrameGeom> = frames.iter().map(|f| (f.id, f)).collect();
    for l in m.frame_loads.iter().filter(|l| l.pattern == pattern) {
        let Some(fg) = visible.get(&l.frame) else { continue };
        // Positions along the frame (its segments when curved), local axes there.
        let length = fg.length();
        let point = |t: f64| fg.point_at(t * length);
        let Some(rot) = fg.axes_at(m, 0.5 * length) else { continue };
        let axes = m.load_axes(l.system.as_deref()).map(|s| s.axes);
        let dir_at = |d: LoadDirection, t: f64| global_direction(d, fg.axes_at(m, t * length).as_ref().or(Some(&rot)), axes.as_ref());
        let dir_of = |d: LoadDirection| global_direction(d, Some(&rot), axes.as_ref());
        // Positions as fractions of the frame (absolute loads included).
        let kind = l.relative_kind(m.frame_length(l.frame));
        let projected = if l.uses_projection() { " (proj.)" } else { "" };
        match kind {
            FrameLoadKind::Distributed { direction, start, end, value_start, value_end } => {
                let dir = dir_of(direction);
                let peak = value_start.abs().max(value_end.abs()).max(f64::MIN_POSITIVE);
                let mut tails = Vec::new();
                for k in 0..=6 {
                    let t = start + (end - start) * k as f64 / 6.0;
                    let w = value_start + (value_end - value_start) * k as f64 / 6.0;
                    let at3 = point(t);
                    let dir = if fg.curve.is_some() { dir_at(direction, t) } else { dir };
                    let d = screen_dir(cam, rect, at3, dir) * w.signum() as f32;
                    let len = 26.0 * (w.abs() / peak) as f32;
                    let at = cam.project(rect, at3);
                    if len > 1.0 {
                        painter.arrow(at - d * len, d * (len - 2.0), Stroke::new(1.0, pal.load));
                    }
                    tails.push(at - d * len);
                }
                painter.add(Shape::line(tails.clone(), Stroke::new(1.0, pal.load)));
                let text = if (value_start - value_end).abs() < 1e-12 {
                    u.format_with_unit(Quantity::ForcePerLength, value_start)
                } else {
                    format!("{}…{} {}", u.format(Quantity::ForcePerLength, value_start), u.format(Quantity::ForcePerLength, value_end), u.label(Quantity::ForcePerLength))
                };
                painter.text(tails[3] + vec2(0.0, -3.0), Align2::CENTER_BOTTOM, format!("{text}{projected}"), font.clone(), pal.load);
            }
            FrameLoadKind::Point { direction, at, value } => {
                let at3 = point(at);
                let d = screen_dir(cam, rect, at3, dir_at(direction, at)) * value.signum() as f32;
                let p = cam.project(rect, at3);
                painter.arrow(p - d * 32.0, d * 30.0, stroke);
                painter.text(p - d * 36.0, Align2::CENTER_CENTER, u.format_with_unit(Quantity::Force, value.abs()), font.clone(), pal.load);
            }
            FrameLoadKind::PointMoment { direction, at, value } => {
                // A curved arrow (with the axis as a double-headed arrow when
                // it does not point at the viewer) and the value.
                let at3 = point(at);
                let p = cam.project(rect, at3);
                let axis = screen_dir(cam, rect, at3, dir_at(direction, at)) * value.signum() as f32;
                if axis.length() > 0.3 {
                    painter.arrow(p, axis * 22.0, stroke);
                    painter.arrow(p, axis * 16.0, stroke);
                }
                crate::dialogs::loads::moment_arrow(painter, p, 11.0, value >= 0.0, stroke);
                painter.text(p + vec2(0.0, -15.0), Align2::CENTER_BOTTOM, format!("M {}", u.format_with_unit(Quantity::Moment, value.abs())), font.clone(), pal.load);
            }
            FrameLoadKind::Temperature { delta } => {
                let p = cam.project(rect, point(0.5));
                painter.text(p + vec2(0.0, 6.0), Align2::CENTER_TOP, format!("ΔT={}", u.format_with_unit(Quantity::TemperatureChange, delta)), font.clone(), pal.load);
            }
            FrameLoadKind::TemperatureGradient { direction, delta } => {
                let p = cam.project(rect, point(0.5));
                let axis = if direction == LoadDirection::Local3 { "3" } else { "2" };
                painter.text(p + vec2(0.0, 6.0), Align2::CENTER_TOP, format!("ΔT{axis}={}", u.format_with_unit(Quantity::TemperatureChange, delta)), font.clone(), pal.load);
            }
            FrameLoadKind::Strain { strain, value } => {
                let p = cam.project(rect, point(0.5));
                let (name, q) = match strain {
                    FrameStrain::Axial => ("ε", Quantity::Dimensionless),
                    FrameStrain::Elongation => ("Δ", Quantity::Displacement),
                    FrameStrain::Curvature2 => ("κ2", Quantity::Curvature),
                    FrameStrain::Curvature3 => ("κ3", Quantity::Curvature),
                };
                painter.text(p + vec2(0.0, 6.0), Align2::CENTER_TOP, format!("{name}={}", u.format_with_unit(q, value)), font.clone(), pal.load);
            }
        }
    }
    let visible: HashMap<AreaId, &AreaGeom> = areas.iter().map(|a| (a.id, a)).collect();
    let mut per_area: HashMap<AreaId, usize> = HashMap::new();
    let mut placed = Vec::new();
    for l in m.area_loads.iter().filter(|l| l.pattern == pattern) {
        let axes = m.load_axes(l.system.as_deref()).map(|s| s.axes);
        let Some(a) = visible.get(&l.area) else { continue };
        let index = per_area.entry(l.area).or_default();
        let c3 = a.centroid3();
        let c = cam.project(rect, c3);
        let text_at = c + vec2(0.0, 8.0 + 12.0 * *index as f32);
        *index += 1;
        let by_pattern = l.joint_pattern.filter(|id| l.kind.takes_joint_pattern() && m.joint_patterns.contains(*id));
        let factor = |p: [f64; 3]| by_pattern.map_or(1.0, |id| m.joint_pattern_on_area(id, l.area, p));
        let pattern_name = by_pattern.map_or(String::new(), |id| format!(" × {}", m.joint_patterns.name_of(id)));
        let text = match l.kind {
            AreaLoadKind::Uniform { direction, value } if by_pattern.is_none() => {
                let rot = shell_axes(&a.pts);
                let d = screen_dir(cam, rect, c3, global_direction(direction, rot.as_ref(), axes.as_ref())) * value.signum() as f32;
                if d.length() > 0.2 {
                    painter.arrow(c - d * 28.0, d * 26.0, stroke);
                } else {
                    painter.circle_stroke(c, 5.0, stroke);
                    painter.line_segment([c + vec2(-3.5, -3.5), c + vec2(3.5, 3.5)], stroke);
                    painter.line_segment([c + vec2(-3.5, 3.5), c + vec2(3.5, -3.5)], stroke);
                }
                u.format_with_unit(Quantity::Pressure, value.abs())
            }
            AreaLoadKind::Temperature { delta } if by_pattern.is_none() => format!("ΔT={}", u.format_with_unit(Quantity::TemperatureChange, delta)),
            AreaLoadKind::Temperature { delta } => format!("T={}{pattern_name}", crate::util::fmt_num(delta)),
            AreaLoadKind::TemperatureGradient { delta } if by_pattern.is_none() => {
                format!("ΔT±={}", u.format_with_unit(Quantity::TemperatureChange, delta))
            }
            AreaLoadKind::TemperatureGradient { delta } => format!("ΔT±={}{pattern_name}", crate::util::fmt_num(delta)),
            AreaLoadKind::Strain { strain, value } => {
                let q = if strain.is_curvature() { Quantity::Curvature } else { Quantity::Dimensionless };
                if by_pattern.is_none() {
                    format!("{}={}", strain.symbol(), u.format_with_unit(q, value))
                } else {
                    format!("{}={}{pattern_name}", strain.symbol(), crate::util::fmt_num(value))
                }
            }
            AreaLoadKind::Uniform { direction, .. }
            | AreaLoadKind::Linear { direction, .. }
            | AreaLoadKind::Hydrostatic { direction, .. }
            | AreaLoadKind::ZProfile { direction, .. } => {
                // The pressure diagram: arrows at the corners and edge
                // midpoints, as long as the load there, joined at their tails.
                let rot = shell_axes(&a.pts);
                let dir = global_direction(direction, rot.as_ref(), axes.as_ref());
                let n = a.pts.len();
                let samples: Vec<[f64; 3]> = (0..n).flat_map(|k| [a.pts[k], lerp(a.pts[k], a.pts[(k + 1) % n], 0.5)]).collect();
                let values: Vec<f64> = samples.iter().map(|&p| l.kind.value_at(p).unwrap_or(0.0) * factor(p)).collect();
                let peak = values.iter().fold(0.0f64, |m, v| m.max(v.abs()));
                if peak > 0.0 {
                    let mut tails = Vec::with_capacity(samples.len() + 1);
                    for (p3, v) in samples.iter().zip(&values) {
                        let d = screen_dir(cam, rect, *p3, dir) * v.signum() as f32;
                        let len = 30.0 * (v.abs() / peak) as f32;
                        let p = cam.project(rect, *p3);
                        if len > 2.0 {
                            painter.arrow(p - d * len, d * (len - 1.0), Stroke::new(1.0, pal.load));
                        }
                        tails.push(p - d * len);
                    }
                    tails.push(tails[0]);
                    painter.add(Shape::line(tails, Stroke::new(1.0, pal.load)));
                }
                let lo = values.iter().copied().fold(f64::INFINITY, f64::min);
                let hi = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                // One sign: the magnitudes (the arrows show the direction), as
                // for uniform loads; both signs: the signed range.
                let (lo, hi) = if hi <= 0.0 { (-hi, -lo) } else { (lo, hi) };
                format!("{}…{} {}", u.format(Quantity::Pressure, lo), u.format(Quantity::Pressure, hi), u.label(Quantity::Pressure))
            }
        };
        let text = if l.projected && l.kind.direction().is_some_and(|d| d.is_global()) { format!("{text} (proj.)") } else { text };
        text_no_overlap(painter, &mut placed, text_at, Align2::CENTER_TOP, text, font.clone(), pal.load);
    }
    super::free_loads::draw(painter, state, pattern, areas, rect, pal, &mut placed);
    super::openings::draw_loads(painter, state, pattern, rect, pal, &mut placed);
}

pub(crate) fn deformation_scale(state: &State, a: &StaticResult, b: &StaticResult) -> f64 {
    let (lo, hi) = state.model.bounds();
    let size = keystone_core::distance(lo, hi).max(1e-6);
    let mut max = a.max_translation().max(b.max_translation());
    for r in [a, b] {
        for f in r.frames.values() {
            for d in &f.deflections {
                max = max.max(d[0].abs()).max(d[1].abs()).max(d[2].abs());
            }
        }
    }
    if max <= 0.0 { 0.0 } else { 0.07 * size / max }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_deformed(painter: &egui::Painter, state: &State, frames: &[FrameGeom], areas: &[AreaGeom], r: &StaticResult, scale: f64, cam: &crate::viewport::camera::Camera, rect: Rect, stroke: Stroke) {
    // Meshed areas: the deformed analysis mesh.
    let mesh = state.results.as_ref().map(|res| &res.mesh).filter(|m| !m.is_empty());
    if let Some(m) = mesh {
        let shown: std::collections::HashSet<AreaId> = areas.iter().map(|a| a.id).collect();
        let project = |p: [f64; 3]| cam.project_checked(rect, p);
        super::mesh::draw_deformed(painter, m, r, scale, &|id| shown.contains(&id), &project, stroke);
    }
    for a in areas {
        if mesh.is_some_and(|m| m.areas.contains_key(&a.id)) {
            continue;
        }
        let mut pts: Vec<Pos2> = state.model.areas[a.id]
            .joints
            .iter()
            .zip(&a.pts)
            .map(|(j, p)| {
                let d = r.displacements.get(j).copied().unwrap_or([0.0; 6]);
                cam.project(rect, add(*p, [d[0], d[1], d[2]], scale))
            })
            .collect();
        pts.push(pts[0]);
        painter.add(Shape::line(pts, Stroke::new(1.0, stroke.color)));
    }
    for f in frames {
        let Some(fr) = r.frames.get(&f.id) else { continue };
        let pts: Vec<Pos2> = fr.stations.iter().zip(&fr.deflections).map(|(&x, d)| cam.project(rect, add(f.point_at(x), *d, scale))).collect();
        painter.add(Shape::line(pts, stroke));
    }
    let tol = state.model.merge_tolerance();
    for (id, d) in &r.displacements {
        let j = &state.model.joints[*id];
        if state.view.contains(&state.model.grid, j.position, tol) && state.display.show_joints && ViewFilter::of(state).joint(*id, j.position) {
            if let Some(p) = cam.project_checked(rect, add(j.position, [d[0], d[1], d[2]], scale)) {
                painter.circle_filled(p, 2.0, stroke.color);
            }
        }
    }
}

/// Offset direction for a force component: local 2 for P/V2/T/M3, local 3 for V3/M2.
/// Moments are drawn on the tension side.
fn diagram_axis(rot: &Mat3, comp: usize) -> ([f64; 3], f64) {
    let row = |k: usize| [rot[(k, 0)], rot[(k, 1)], rot[(k, 2)]];
    match comp {
        2 => (row(2), 1.0),
        4 => (row(2), 1.0),
        5 => (row(1), -1.0),
        _ => (row(1), 1.0),
    }
}

/// Member force diagrams with their value labels (see [`value_labels`]);
/// returns the largest and smallest value shown, for the extremes panel.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_diagrams(
    painter: &egui::Painter,
    state: &State,
    frames: &[FrameGeom],
    max: &StaticResult,
    min: &StaticResult,
    comp: usize,
    cam: &crate::viewport::camera::Camera,
    rect: Rect,
    pal: &Palette,
    placed: &mut Vec<Rect>,
) -> Vec<Extreme> {
    let mut peak = 0.0f64;
    for r in [max, min] {
        for f in frames {
            if let Some(fr) = r.frames.get(&f.id) {
                for v in &fr.forces {
                    peak = peak.max(v[comp].abs());
                }
            }
        }
    }
    if peak <= 0.0 {
        return Vec::new();
    }
    let (lo, hi) = state.model.bounds();
    let size = keystone_core::distance(lo, hi).max(1e-6);
    let scale = 0.08 * size / peak * state.display.scale as f64;
    let envelope = !std::ptr::eq(max, min);
    let sides: &[&StaticResult] = if envelope { &[max, min] } else { &[max] };
    // Per drawn frame: id, stations, and values, tips and bases on each side.
    struct Drawn {
        id: FrameId,
        stations: Vec<f64>,
        vals: [Vec<f64>; 2],
        tips: [Vec<Pos2>; 2],
        base: Vec<Pos2>,
    }
    let mut drawn: Vec<Drawn> = Vec::new();
    for f in frames {
        let Some(rot) = f.axes_at(&state.model, 0.0) else { continue };
        let (axis, sign) = diagram_axis(&rot, comp);
        // The offset direction at each station (it turns along a curved frame).
        let axis_at = |x: f64| if f.curve.is_some() { f.axes_at(&state.model, x).map_or(axis, |r| diagram_axis(&r, comp).0) } else { axis };
        let mut d: Option<Drawn> = None;
        for (side, r) in sides.iter().enumerate() {
            let Some(fr) = r.frames.get(&f.id) else { continue };
            let base: Vec<Pos2> = fr.stations.iter().map(|&x| cam.project(rect, f.point_at(x))).collect();
            let vals: Vec<f64> = fr.forces.iter().map(|v| v[comp]).collect();
            let tip: Vec<Pos2> = fr.stations.iter().zip(&vals).map(|(&x, &v)| cam.project(rect, add(f.point_at(x), axis_at(x), sign * v * scale))).collect();
            if state.display.fill_diagrams {
                let mut mesh = Mesh::default();
                for k in 0..base.len().saturating_sub(1) {
                    let (v0, v1) = (vals[k], vals[k + 1]);
                    let color = |v: f64| if v >= 0.0 { pal.positive } else { pal.negative };
                    if v0 * v1 < 0.0 {
                        let t = (v0 / (v0 - v1)) as f32;
                        let z = base[k] + (base[k + 1] - base[k]) * t;
                        tri(&mut mesh, base[k], tip[k], z, color(v0));
                        tri(&mut mesh, z, tip[k + 1], base[k + 1], color(v1));
                    } else {
                        let c = color(if v0 != 0.0 { v0 } else { v1 });
                        tri(&mut mesh, base[k], tip[k], tip[k + 1], c);
                        tri(&mut mesh, base[k], tip[k + 1], base[k + 1], c);
                    }
                }
                painter.add(Shape::mesh(mesh));
            }
            let outline = if side == 0 { pal.text } else { pal.grid_text };
            painter.add(Shape::line(tip.clone(), Stroke::new(1.0, outline)));
            painter.add(Shape::line(if f.curve.is_some() { base.clone() } else { vec![base[0], *base.last().unwrap()] }, Stroke::new(1.5, pal.faint)));
            match &mut d {
                None => d = Some(Drawn { id: f.id, stations: fr.stations.clone(), vals: [vals.clone(), vals], tips: [tip.clone(), tip], base }),
                Some(d) if d.vals[1].len() == vals.len() => {
                    d.vals[1] = vals;
                    d.tips[1] = tip;
                }
                Some(_) => {}
            }
        }
        drawn.extend(d);
    }
    let units = state.units();
    let q = if comp < 3 { Quantity::Force } else { Quantity::Moment };
    let peak_d = units.to_display(q, peak);
    let text = |v: f64| format!("{} {}", crate::util::fmt_result(&units, units.to_display(q, v), peak_d, q), units.label(q));
    let objects: Vec<value_labels::Sides> = drawn.iter().map(|d| [d.vals[0].as_slice(), d.vals[1].as_slice()]).collect();
    let tol = 1e-6 * peak;
    if state.display.show_values {
        let picks = value_labels::pick(state.display.value_labels.resolve(state.view), &objects, envelope, tol);
        let labels = picks.iter().take(4000).map(|p| {
            let d = &drawn[p.obj];
            let (tip, base) = (d.tips[p.side][p.at], d.base[p.at]);
            // Beyond the tip, away from the member.
            let anchor = if tip.y <= base.y { Align2::CENTER_BOTTOM } else { Align2::CENTER_TOP };
            value_labels::Label { pos: tip, anchor, text: text(p.value) }
        });
        value_labels::place(painter, placed, labels, FontId::proportional(10.5), pal.text, pal.background.gamma_multiply(0.6));
    }
    let l = Quantity::Length;
    value_labels::pick(ValueLabels::GlobalExtremes, &objects, envelope, tol)
        .into_iter()
        .map(|p| {
            let d = &drawn[p.obj];
            Extreme {
                max: p.side == 0,
                value: text(p.value),
                object: Picked::Frame(d.id),
                place: format!("frame {}, x = {} {}", state.model.frames.name_of(d.id), units.format(l, d.stations[p.at]), units.label(l)),
            }
        })
        .collect()
}

/// Draws text unless it would overlap text already placed this frame.
pub(crate) fn text_no_overlap(painter: &egui::Painter, placed: &mut Vec<Rect>, pos: Pos2, anchor: Align2, text: String, font: FontId, color: Color32) {
    let galley = painter.layout_no_wrap(text, font, color);
    let rect = anchor.anchor_size(pos, galley.size());
    if placed.iter().any(|r| r.intersects(rect)) {
        return;
    }
    placed.push(rect.expand(2.0));
    painter.galley(rect.min, galley, color);
}

pub(crate) fn tri(mesh: &mut Mesh, a: Pos2, b: Pos2, c: Pos2, color: Color32) {
    let i = mesh.vertices.len() as u32;
    mesh.colored_vertex(a, color);
    mesh.colored_vertex(b, color);
    mesh.colored_vertex(c, color);
    mesh.add_triangle(i, i + 1, i + 2);
}

/// Reaction arrows and values. Extremes of each object and all values label
/// every support; extremes of the model only the supports with the largest
/// and smallest value of a component (that component only).
pub(crate) fn draw_reactions(painter: &egui::Painter, state: &State, r: &StaticResult, cam: &crate::viewport::camera::Camera, rect: Rect, pal: &Palette, placed: &mut Vec<Rect>) -> Vec<Extreme> {
    let units = state.units();
    let tol = state.model.merge_tolerance();
    // Global X, Y, Z, or each joint's local 1, 2, 3 (the same at joints
    // without local axes).
    let local = state.display.reactions_local;
    let names = if local { ["F1", "F2", "F3", "M1", "M2", "M3"] } else { ["FX", "FY", "FZ", "MX", "MY", "MZ"] };
    let shown: Vec<(JointId, [f64; 6], Pos2)> = r
        .reactions
        .iter()
        .filter_map(|(id, v)| {
            let j = &state.model.joints[*id];
            let visible = state.view.contains(&state.model.grid, j.position, tol) && cam.depth(rect, j.position) >= cam.near_depth(rect) && ViewFilter::of(state).joint(*id, j.position);
            let v = if local { j.to_local6(v) } else { *v };
            visible.then(|| (*id, v, cam.project(rect, j.position)))
        })
        .collect();
    let peak = |k: usize| shown.iter().fold(0.0f64, |m, s| m.max(s.1[k].abs()));
    let peaks: [f64; 6] = std::array::from_fn(peak);
    let q = |k: usize| if k < 3 { Quantity::Force } else { Quantity::Moment };
    let value = |k: usize, v: f64| {
        let pd = units.to_display(q(k), peaks[if k < 3 { 2 } else { 5 }].max(peaks[k]));
        format!("{}={} {}", names[k], crate::util::fmt_result(&units, units.to_display(q(k), v), pd, q(k)), units.label(q(k)))
    };
    // Supports with the largest and smallest value of each component.
    let mut extremes = Vec::new();
    for k in 0..6 {
        let small = 1e-9 * peaks[k].max(1e-9);
        let hi = shown.iter().filter(|s| s.1[k] > small).max_by(|a, b| a.1[k].total_cmp(&b.1[k]));
        let lo = shown.iter().filter(|s| s.1[k] < -small).min_by(|a, b| a.1[k].total_cmp(&b.1[k]));
        for (is_max, s) in [(true, hi), (false, lo)] {
            if let Some(s) = s {
                extremes.push((k, is_max, s.0));
            }
        }
    }
    let mut labels = Vec::new();
    for (id, v, at) in &shown {
        let j = &state.model.joints[*id];
        let axes = match (local, j.rotation()) {
            (true, Some(r)) => r,
            _ => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        };
        for k in 0..3 {
            if v[k].abs() > 1e-9 {
                let dir = axes[k].map(|c| c * v[k].signum());
                let d = screen_dir(cam, rect, j.position, dir);
                painter.arrow(*at - d * 36.0, d * 30.0, Stroke::new(2.0, pal.support));
            }
        }
        if !state.display.show_values {
            continue;
        }
        let comps: Vec<usize> = match state.display.value_labels.resolve(state.view) {
            ValueLabels::GlobalExtremes => extremes.iter().filter(|e| e.2 == *id).map(|e| e.0).collect(),
            _ => (0..6).filter(|&k| v[k].abs() > 1e-9 * peaks[k].max(1e-9)).collect(),
        };
        let mut comps = comps;
        comps.dedup();
        if comps.is_empty() {
            continue;
        }
        let lines: Vec<String> = comps.iter().map(|&k| value(k, v[k])).collect();
        // The supports of the model extremes first.
        let rank = if extremes.iter().any(|e| e.2 == *id) { 0 } else { 1 };
        labels.push((rank, value_labels::Label { pos: *at + vec2(8.0, 16.0), anchor: Align2::LEFT_TOP, text: lines.join("\n") }));
    }
    labels.sort_by_key(|l| l.0);
    value_labels::place(painter, placed, labels.into_iter().map(|l| l.1), FontId::monospace(10.5), pal.text, pal.background.gamma_multiply(0.6));
    extremes
        .into_iter()
        .filter(|e| e.0 == 2 || matches!(e.0, 0 | 1) && peaks[e.0] > 1e-3 * peaks[2])
        .map(|(k, is_max, id)| Extreme {
            max: is_max,
            value: value(k, r.reactions[&id][k]),
            object: Picked::Joint(id),
            place: format!("joint {}", state.model.joints.name_of(id)),
        })
        .collect()
}
