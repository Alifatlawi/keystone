//! The model view: drawing, navigation, picking and the drawing tools.

use crate::state::*;
use eframe::egui::{self, Align2, Color32, FontId, Mesh, PointerButton, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use keystone_core::*;
use keystone_io::tables::fmt_num;
use keystone_solver::element::{Mat3, local_axes};
use keystone_solver::{FORCE_LABELS, StaticResult};

#[derive(Default)]
pub struct Viewport {
    box_start: Option<Pos2>,
    last_rect: Option<Rect>,
}

struct Palette {
    background: Color32,
    grid: Color32,
    grid_text: Color32,
    joint: Color32,
    support: Color32,
    selected: Color32,
    text: Color32,
    faint: Color32,
    deformed: Color32,
    positive: Color32,
    negative: Color32,
    load: Color32,
}

impl Palette {
    fn new(dark: bool) -> Self {
        if dark {
            Self {
                background: Color32::from_rgb(16, 20, 26),
                grid: Color32::from_rgb(48, 58, 72),
                grid_text: Color32::from_rgb(120, 140, 165),
                joint: Color32::from_rgb(200, 205, 215),
                support: Color32::from_rgb(90, 200, 120),
                selected: Color32::from_rgb(255, 160, 40),
                text: Color32::from_rgb(220, 225, 232),
                faint: Color32::from_rgb(70, 80, 95),
                deformed: Color32::from_rgb(255, 214, 90),
                positive: Color32::from_rgba_unmultiplied(80, 150, 255, 120),
                negative: Color32::from_rgba_unmultiplied(255, 90, 90, 120),
                load: Color32::from_rgb(255, 120, 200),
            }
        } else {
            Self {
                background: Color32::from_rgb(250, 251, 253),
                grid: Color32::from_rgb(214, 220, 230),
                grid_text: Color32::from_rgb(90, 105, 130),
                joint: Color32::from_rgb(40, 45, 55),
                support: Color32::from_rgb(20, 140, 70),
                selected: Color32::from_rgb(230, 110, 0),
                text: Color32::from_rgb(25, 30, 40),
                faint: Color32::from_rgb(190, 198, 210),
                deformed: Color32::from_rgb(200, 120, 0),
                positive: Color32::from_rgba_unmultiplied(40, 110, 230, 110),
                negative: Color32::from_rgba_unmultiplied(220, 50, 50, 110),
                load: Color32::from_rgb(200, 30, 140),
            }
        }
    }
}

const SECTION_COLORS: [Color32; 8] = [
    Color32::from_rgb(86, 156, 214),
    Color32::from_rgb(78, 201, 176),
    Color32::from_rgb(197, 134, 192),
    Color32::from_rgb(220, 160, 90),
    Color32::from_rgb(160, 200, 90),
    Color32::from_rgb(230, 110, 110),
    Color32::from_rgb(120, 140, 230),
    Color32::from_rgb(200, 190, 100),
];

fn section_color(id: SectionId) -> Color32 {
    SECTION_COLORS[id.0 as usize % SECTION_COLORS.len()]
}

struct FrameGeom {
    id: FrameId,
    a: [f64; 3],
    b: [f64; 3],
    sa: Pos2,
    sb: Pos2,
}

fn add(a: [f64; 3], b: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s]
}

fn lerp(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn distance_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 <= f32::EPSILON {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

pub fn show(ui: &mut Ui, state: &mut State, vp: &mut Viewport) {
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let rect = response.rect;
    let pal = Palette::new(ui.visuals().dark_mode);
    painter.rect_filled(rect, 0.0, pal.background);
    let units = state.units();
    let tol = state.model.merge_tolerance();

    // ---- navigation -------------------------------------------------------------------
    if state.fit_requested || vp.last_rect.is_none() {
        fit(state, rect);
        state.fit_requested = false;
    }
    vp.last_rect = Some(rect);
    if response.hovered() {
        let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        if let Some(hp) = response.hover_pos() {
            if scroll != 0.0 {
                state.camera.zoom_at(rect, hp, (scroll as f64 * 0.0018).exp());
            }
            if zoom != 1.0 {
                state.camera.zoom_at(rect, hp, zoom as f64);
            }
        }
    }
    if response.dragged_by(PointerButton::Middle) {
        let d = response.drag_delta();
        state.camera.pan(d.x, d.y);
    }
    if response.dragged_by(PointerButton::Secondary) {
        let d = response.drag_delta();
        if state.view == ViewPlane::ThreeD {
            state.camera.orbit(d.x, d.y);
        } else {
            state.camera.pan(d.x, d.y);
        }
    }

    let cam = state.camera;
    let project = |p: [f64; 3]| cam.project(rect, p);
    let model = &state.model;
    let view = state.view;

    // ---- visible geometry -------------------------------------------------------------
    let frames: Vec<FrameGeom> = model
        .frames
        .iter()
        .filter_map(|(id, _)| {
            let (a, b) = model.frame_endpoints(id);
            (view.contains(&model.grid, a, tol) && view.contains(&model.grid, b, tol))
                .then(|| FrameGeom { id, a, b, sa: project(a), sb: project(b) })
        })
        .collect();
    let joints: Vec<(JointId, Pos2)> = model
        .joints
        .iter()
        .filter(|(_, j)| view.contains(&model.grid, j.position, tol))
        .map(|(id, j)| (id, project(j.position)))
        .collect();

    draw_grid(&painter, state, rect, &pal);

    // ---- hover picking ----------------------------------------------------------------
    let hover = response.hover_pos();
    let hovered_joint = hover.and_then(|h| {
        joints
            .iter()
            .map(|(id, p)| (*id, p.distance(h)))
            .filter(|(_, d)| *d < 8.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    });
    let hovered_frame = if hovered_joint.is_some() {
        None
    } else {
        hover.and_then(|h| {
            frames
                .iter()
                .map(|f| (f.id, distance_to_segment(h, f.sa, f.sb)))
                .filter(|(_, d)| *d < 6.0)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(id, _)| id)
        })
    };

    // ---- model / results drawing --------------------------------------------------------
    let results = state.results.clone();
    let result_view = if results.is_some() { state.result_view } else { ResultView::None };
    let showing_results = result_view != ResultView::None;
    let time = ui.input(|i| i.time);

    for f in &frames {
        let frame = &model.frames[f.id];
        let selected = state.selection.frames.contains(&f.id);
        let color = if showing_results { pal.faint } else { section_color(frame.section) };
        let width = if f.id == hovered_frame.unwrap_or(FrameId(0)) { 3.0 } else { 2.0 };
        if selected {
            painter.add(Shape::dashed_line(&[f.sa, f.sb], Stroke::new(3.0, pal.selected), 8.0, 4.0));
        } else {
            painter.line_segment([f.sa, f.sb], Stroke::new(width, color));
        }
        if frame.releases.any() && !showing_results {
            let dir = (f.sb - f.sa).normalized();
            for (end, flags, base) in [(f.sa, frame.releases.i, 1.0f32), (f.sb, frame.releases.j, -1.0)] {
                if flags[4] || flags[5] {
                    painter.circle_stroke(end + dir * 9.0 * base, 3.0, Stroke::new(1.2, pal.text));
                }
            }
        }
        let mid = f.sa + (f.sb - f.sa) * 0.5;
        let mut label = String::new();
        if state.display.frame_labels {
            label.push_str(&frame.name);
        }
        if state.display.section_labels {
            if !label.is_empty() {
                label.push(' ');
            }
            label.push_str(model.sections.name_of(frame.section));
        }
        if !label.is_empty() {
            painter.text(mid + vec2(0.0, -8.0), Align2::CENTER_BOTTOM, label, FontId::proportional(11.0), pal.text);
        }
        if state.display.local_axes {
            if let Some(rot) = local_axes(f.a, f.b, frame.angle) {
                let pm = lerp(f.a, f.b, 0.5);
                let size = 22.0 / cam.scale;
                let colors = [Color32::from_rgb(230, 70, 70), Color32::from_rgb(70, 200, 90), Color32::from_rgb(80, 140, 255)];
                for (k, c) in colors.into_iter().enumerate() {
                    let axis = [rot[(k, 0)], rot[(k, 1)], rot[(k, 2)]];
                    let tip = project(add(pm, axis, size));
                    painter.arrow(project(pm), tip - project(pm), Stroke::new(1.5, c));
                }
            }
        }
    }

    if state.display.show_joints || !state.selection.joints.is_empty() {
        for (id, p) in &joints {
            let joint = &model.joints[*id];
            let selected = state.selection.joints.contains(id);
            let r = if Some(*id) == hovered_joint { 4.5 } else { 3.0 };
            if state.display.show_joints || selected {
                painter.circle_filled(*p, r, if selected { pal.selected } else { pal.joint });
            }
            draw_support(&painter, *p, joint, &pal);
            if state.display.joint_labels {
                painter.text(*p + vec2(5.0, -5.0), Align2::LEFT_BOTTOM, &joint.name, FontId::proportional(11.0), pal.grid_text);
            }
        }
    } else {
        for (id, p) in &joints {
            draw_support(&painter, *p, &model.joints[*id], &pal);
        }
    }

    if let Some(pattern) = state.display.loads.filter(|_| !showing_results) {
        draw_loads(&painter, state, pattern, &frames, rect, &pal);
    }

    if let Some(res) = &results {
        match result_view {
            ResultView::None => {}
            ResultView::Deformed(src) => {
                if let Some((max, min)) = res.envelope(src) {
                    let scale = deformation_scale(state, max, min) * state.display.scale as f64;
                    draw_deformed(&painter, state, &frames, max, scale, &cam, rect, Stroke::new(2.0, pal.deformed));
                    if max != min {
                        draw_deformed(&painter, state, &frames, min, scale, &cam, rect, Stroke::new(1.5, pal.positive.to_opaque()));
                    }
                }
            }
            ResultView::Mode(case, k) => {
                if let Some(mode) = res.modal(case).and_then(|m| m.modes.get(k)) {
                    let amp = if state.display.animate {
                        ui.ctx().request_repaint();
                        (time * std::f64::consts::TAU * 0.6).sin()
                    } else {
                        1.0
                    };
                    let scale = deformation_scale(state, &mode.shape, &mode.shape) * state.display.scale as f64 * amp;
                    draw_deformed(&painter, state, &frames, &mode.shape, scale, &cam, rect, Stroke::new(2.0, pal.deformed));
                }
            }
            ResultView::Forces(src, comp) => {
                if let Some((max, min)) = res.envelope(src) {
                    draw_diagrams(&painter, state, &frames, max, min, comp, &cam, rect, &pal);
                }
            }
            ResultView::Reactions(src) => {
                if let Some((max, _)) = res.envelope(src) {
                    draw_reactions(&painter, state, max, &cam, rect, &pal);
                }
            }
        }
    }

    // ---- interaction --------------------------------------------------------------------
    let snap = if matches!(state.tool, Tool::DrawFrame | Tool::DrawJoint) {
        hover.and_then(|h| snap_point(state, rect, h))
    } else {
        None
    };
    if let Some(p) = snap {
        let sp = project(p);
        painter.circle_stroke(sp, 6.0, Stroke::new(1.5, pal.selected));
        if let (Tool::DrawFrame, Some(from)) = (state.tool, state.draw_from) {
            painter.add(Shape::dashed_line(&[project(from), sp], Stroke::new(1.5, pal.selected), 6.0, 4.0));
        }
        let fmt = |v: f64| fmt_num(units.to_display(Quantity::Length, v));
        state.status = format!("Snap: ({}, {}, {}) {}", fmt(p[0]), fmt(p[1]), fmt(p[2]), units.length.label());
    } else if state.tool == Tool::DrawFrame && state.draw_from.is_some() {
        if let (Some(from), Some(h)) = (state.draw_from, hover) {
            painter.add(Shape::dashed_line(&[project(from), h], Stroke::new(1.0, pal.faint), 6.0, 4.0));
        }
    }

    match state.tool {
        Tool::Select => {
            if response.drag_started_by(PointerButton::Primary) {
                vp.box_start = response.interact_pointer_pos();
            }
            if let (Some(start), Some(now)) = (vp.box_start, response.interact_pointer_pos().or(hover)) {
                let r = Rect::from_two_pos(start, now);
                let crossing = now.x < start.x;
                if crossing {
                    for s in Shape::dashed_line(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], Stroke::new(1.0, pal.selected), 5.0, 3.0) {
                        painter.add(s);
                    }
                } else {
                    painter.rect_stroke(r, 0.0, Stroke::new(1.0, pal.selected), StrokeKind::Inside);
                }
                if response.drag_stopped_by(PointerButton::Primary) {
                    let additive = ui.input(|i| i.modifiers.shift || i.modifiers.command);
                    if !additive {
                        state.selection.clear();
                    }
                    for (id, p) in &joints {
                        if r.contains(*p) {
                            state.selection.joints.insert(*id);
                        }
                    }
                    for f in &frames {
                        let inside = r.contains(f.sa) && r.contains(f.sb);
                        let touches = (0..=24).any(|k| r.contains(f.sa + (f.sb - f.sa) * (k as f32 / 24.0)));
                        if inside || (crossing && touches) {
                            state.selection.frames.insert(f.id);
                        }
                    }
                    vp.box_start = None;
                }
            }
            if response.clicked_by(PointerButton::Primary) {
                let toggle = ui.input(|i| i.modifiers.shift || i.modifiers.command);
                if !toggle {
                    state.selection.clear();
                }
                if let Some(j) = hovered_joint {
                    if !state.selection.joints.insert(j) {
                        state.selection.joints.remove(&j);
                    }
                } else if let Some(f) = hovered_frame {
                    if !state.selection.frames.insert(f) {
                        state.selection.frames.remove(&f);
                    }
                }
            }
        }
        Tool::DrawFrame => {
            if response.clicked_by(PointerButton::Primary) {
                if let Some(p) = snap {
                    match state.draw_from {
                        None => state.draw_from = Some(p),
                        Some(from) if crate::util::same_point(from, p, tol) => {}
                        Some(from) => {
                            if let Some(section) = state.active_section {
                                state.edit("Drew frame", |m| {
                                    let tol = m.merge_tolerance();
                                    let i = m.joint_at_or_add(from, tol);
                                    let j = m.joint_at_or_add(p, tol);
                                    if m.frame_between(i, j).is_none() {
                                        m.add_frame(i, j, section);
                                    }
                                });
                                state.draw_from = Some(p);
                            } else {
                                state.status = "Define a frame section before drawing".into();
                            }
                        }
                    }
                }
            }
            if response.secondary_clicked() {
                state.draw_from = None;
            }
        }
        Tool::DrawJoint => {
            if response.clicked_by(PointerButton::Primary) {
                if let Some(p) = snap {
                    state.edit("Added joint", |m| {
                        let tol = m.merge_tolerance();
                        m.joint_at_or_add(p, tol);
                    });
                }
            }
        }
    }

    // ---- hover tooltip ------------------------------------------------------------------
    if state.tool == Tool::Select && vp.box_start.is_none() {
        let tip = tooltip_text(state, hovered_joint, hovered_frame);
        if let Some(text) = tip {
            response.on_hover_ui_at_pointer(|ui| {
                ui.label(egui::RichText::new(text).monospace().size(11.5));
            });
        }
    }

    // View caption.
    painter.text(
        rect.left_top() + vec2(10.0, 8.0),
        Align2::LEFT_TOP,
        caption(state),
        FontId::proportional(13.0),
        pal.grid_text,
    );
    draw_axes_triad(&painter, rect, &cam);
}

fn fit(state: &mut State, rect: Rect) {
    if let Some((yaw, pitch)) = state.view.camera_angles() {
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
}

fn grid_extension(model_size: f64) -> f64 {
    0.06 * model_size
}

fn grid_points(state: &State) -> Vec<[f64; 3]> {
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

fn snap_point(state: &State, rect: Rect, h: Pos2) -> Option<[f64; 3]> {
    let tol = state.model.merge_tolerance();
    let mut best: Option<([f64; 3], f32)> = None;
    let mut consider = |p: [f64; 3]| {
        let d = state.camera.project(rect, p).distance(h);
        if d < 14.0 && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((p, d));
        }
    };
    for p in grid_points(state) {
        consider(p);
    }
    for j in state.model.joints.values() {
        if state.view.contains(&state.model.grid, j.position, tol) {
            consider(j.position);
        }
    }
    best.map(|(p, _)| p)
}

fn draw_grid(painter: &egui::Painter, state: &State, rect: Rect, pal: &Palette) {
    let g = &state.model.grid;
    if g.x.is_empty() && g.y.is_empty() && g.z.is_empty() {
        return;
    }
    let cam = state.camera;
    let p = |v: [f64; 3]| cam.project(rect, v);
    let span = |v: &Vec<f64>| -> (f64, f64) {
        if v.is_empty() { (0.0, 0.0) } else { (v[0], *v.last().unwrap()) }
    };
    let (x0, x1) = span(&g.x);
    let (y0, y1) = span(&g.y);
    let (z0, z1) = span(&g.z);
    let stroke = Stroke::new(1.0, pal.grid);
    let font = FontId::proportional(11.0);
    let bubble = |pos: Pos2, text: String| {
        painter.circle_stroke(pos, 9.0, Stroke::new(1.0, pal.grid_text));
        painter.text(pos, Align2::CENTER_CENTER, text, FontId::proportional(10.0), pal.grid_text);
    };
    let model_size = {
        let (lo, hi) = state.model.bounds();
        keystone_core::distance(lo, hi).max(1.0)
    };
    let ext = |_a: f64, _b: f64| grid_extension(model_size);
    match state.view {
        ViewPlane::Plan(_) | ViewPlane::ThreeD => {
            let z = match state.view {
                ViewPlane::Plan(k) => g.z.get(k).copied().unwrap_or(0.0),
                _ => z0,
            };
            let (ex, ey) = (ext(y0, y1), ext(x0, x1));
            for (i, &x) in g.x.iter().enumerate() {
                let a = p([x, y0 - ex, z]);
                painter.line_segment([a, p([x, y1 + ex, z])], stroke);
                bubble(a + (a - p([x, y1 + ex, z])).normalized() * 12.0, GridSystem::x_label(i));
            }
            for (j, &y) in g.y.iter().enumerate() {
                let a = p([x0 - ey, y, z]);
                painter.line_segment([a, p([x1 + ey, y, z])], stroke);
                bubble(a + (a - p([x1 + ey, y, z])).normalized() * 12.0, (j + 1).to_string());
            }
            if state.view == ViewPlane::ThreeD {
                for &zl in g.z.iter().skip(1) {
                    let pts = [p([x0, y0, zl]), p([x1, y0, zl]), p([x1, y1, zl]), p([x0, y1, zl]), p([x0, y0, zl])];
                    for s in Shape::dashed_line(&pts, Stroke::new(1.0, pal.grid), 4.0, 6.0) {
                        painter.add(s);
                    }
                }
            }
        }
        ViewPlane::ElevationXZ(k) => {
            let y = g.y.get(k).copied().unwrap_or(0.0);
            let ez = ext(x0, x1);
            for (i, &x) in g.x.iter().enumerate() {
                let top = p([x, y, z1 + ext(z0, z1)]);
                painter.line_segment([p([x, y, z0]), top], stroke);
                bubble(top + vec2(0.0, -12.0), GridSystem::x_label(i));
            }
            for &z in &g.z {
                let a = p([x0 - ez, y, z]);
                painter.line_segment([a, p([x1 + ez, y, z])], stroke);
                painter.text(a + vec2(-6.0, 0.0), Align2::RIGHT_CENTER, format!("Z={}", fmt_num(state.units().to_display(Quantity::Length, z))), font.clone(), pal.grid_text);
            }
        }
        ViewPlane::ElevationYZ(k) => {
            let x = g.x.get(k).copied().unwrap_or(0.0);
            let ez = ext(y0, y1);
            for (j, &y) in g.y.iter().enumerate() {
                let top = p([x, y, z1 + ext(z0, z1)]);
                painter.line_segment([p([x, y, z0]), top], stroke);
                bubble(top + vec2(0.0, -12.0), (j + 1).to_string());
            }
            for &z in &g.z {
                let a = p([x, y0 - ez, z]);
                painter.line_segment([a, p([x, y1 + ez, z])], stroke);
                painter.text(a + vec2(-6.0, 0.0), Align2::RIGHT_CENTER, format!("Z={}", fmt_num(state.units().to_display(Quantity::Length, z))), font.clone(), pal.grid_text);
            }
        }
    }
}

fn draw_support(painter: &egui::Painter, p: Pos2, joint: &Joint, pal: &Palette) {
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

/// Unit screen direction of a world-space direction at point `at`.
fn screen_dir(cam: &crate::camera::Camera, rect: Rect, at: [f64; 3], dir: [f64; 3]) -> Vec2 {
    let s = 1.0 / cam.scale;
    let v = cam.project(rect, add(at, dir, s)) - cam.project(rect, at);
    if v.length() < 1e-6 { Vec2::ZERO } else { v.normalized() }
}

fn draw_loads(painter: &egui::Painter, state: &State, pattern: PatternId, frames: &[FrameGeom], rect: Rect, pal: &Palette) {
    let m = &state.model;
    let u = state.units();
    let cam = &state.camera;
    let tol = m.merge_tolerance();
    let stroke = Stroke::new(1.5, pal.load);
    let font = FontId::proportional(10.5);
    for l in m.joint_loads.iter().filter(|l| l.pattern == pattern) {
        let Some(j) = m.joints.get(l.joint) else { continue };
        if !state.view.contains(&m.grid, j.position, tol) {
            continue;
        }
        let at = cam.project(rect, j.position);
        let f = [l.values[0], l.values[1], l.values[2]];
        let mag = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
        if mag > 0.0 {
            let d = screen_dir(cam, rect, j.position, [f[0] / mag, f[1] / mag, f[2] / mag]);
            let tail = at - d * 34.0;
            painter.arrow(tail, d * 30.0, stroke);
            painter.text(tail - d * 4.0, Align2::CENTER_CENTER, fmt_num(u.to_display(Quantity::Force, mag)), font.clone(), pal.load);
        }
        let mmag = (l.values[3].powi(2) + l.values[4].powi(2) + l.values[5].powi(2)).sqrt();
        if mmag > 0.0 {
            painter.circle_stroke(at, 12.0, stroke);
            painter.text(at + vec2(14.0, -12.0), Align2::LEFT_BOTTOM, format!("M {}", fmt_num(u.to_display(Quantity::Moment, mmag))), font.clone(), pal.load);
        }
    }
    let visible: std::collections::HashMap<FrameId, &FrameGeom> = frames.iter().map(|f| (f.id, f)).collect();
    for l in m.frame_loads.iter().filter(|l| l.pattern == pattern) {
        let Some(fg) = visible.get(&l.frame) else { continue };
        let frame = &m.frames[l.frame];
        let Some(rot) = local_axes(fg.a, fg.b, frame.angle) else { continue };
        let dir_of = |d: LoadDirection| -> [f64; 3] {
            match d {
                LoadDirection::GlobalX => [1.0, 0.0, 0.0],
                LoadDirection::GlobalY => [0.0, 1.0, 0.0],
                LoadDirection::GlobalZ => [0.0, 0.0, 1.0],
                LoadDirection::Gravity => [0.0, 0.0, -1.0],
                LoadDirection::Local1 => [rot[(0, 0)], rot[(0, 1)], rot[(0, 2)]],
                LoadDirection::Local2 => [rot[(1, 0)], rot[(1, 1)], rot[(1, 2)]],
                LoadDirection::Local3 => [rot[(2, 0)], rot[(2, 1)], rot[(2, 2)]],
            }
        };
        match l.kind {
            FrameLoadKind::Distributed { direction, start, end, value_start, value_end } => {
                let dir = dir_of(direction);
                let peak = value_start.abs().max(value_end.abs()).max(f64::MIN_POSITIVE);
                let mut tails = Vec::new();
                for k in 0..=6 {
                    let t = start + (end - start) * k as f64 / 6.0;
                    let w = value_start + (value_end - value_start) * k as f64 / 6.0;
                    let at3 = lerp(fg.a, fg.b, t);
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
                    fmt_num(u.to_display(Quantity::ForcePerLength, value_start))
                } else {
                    format!("{}…{}", fmt_num(u.to_display(Quantity::ForcePerLength, value_start)), fmt_num(u.to_display(Quantity::ForcePerLength, value_end)))
                };
                painter.text(tails[3] + vec2(0.0, -3.0), Align2::CENTER_BOTTOM, text, font.clone(), pal.load);
            }
            FrameLoadKind::Point { direction, at, value } => {
                let at3 = lerp(fg.a, fg.b, at);
                let d = screen_dir(cam, rect, at3, dir_of(direction)) * value.signum() as f32;
                let p = cam.project(rect, at3);
                painter.arrow(p - d * 32.0, d * 30.0, stroke);
                painter.text(p - d * 36.0, Align2::CENTER_CENTER, fmt_num(u.to_display(Quantity::Force, value.abs())), font.clone(), pal.load);
            }
            FrameLoadKind::Temperature { delta } => {
                let p = fg.sa + (fg.sb - fg.sa) * 0.5;
                painter.text(p + vec2(0.0, 6.0), Align2::CENTER_TOP, format!("ΔT={}", fmt_num(u.to_display(Quantity::TemperatureChange, delta))), font.clone(), pal.load);
            }
        }
    }
}

fn deformation_scale(state: &State, a: &StaticResult, b: &StaticResult) -> f64 {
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
fn draw_deformed(painter: &egui::Painter, state: &State, frames: &[FrameGeom], r: &StaticResult, scale: f64, cam: &crate::camera::Camera, rect: Rect, stroke: Stroke) {
    for f in frames {
        let Some(fr) = r.frames.get(&f.id) else { continue };
        let len = keystone_core::distance(f.a, f.b);
        let pts: Vec<Pos2> = fr
            .stations
            .iter()
            .zip(&fr.deflections)
            .map(|(&x, d)| cam.project(rect, add(lerp(f.a, f.b, x / len), *d, scale)))
            .collect();
        painter.add(Shape::line(pts, stroke));
    }
    let tol = state.model.merge_tolerance();
    for (id, d) in &r.displacements {
        let j = &state.model.joints[*id];
        if state.view.contains(&state.model.grid, j.position, tol) && state.display.show_joints {
            let p = cam.project(rect, add(j.position, [d[0], d[1], d[2]], scale));
            painter.circle_filled(p, 2.0, stroke.color);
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

#[allow(clippy::too_many_arguments)]
fn draw_diagrams(painter: &egui::Painter, state: &State, frames: &[FrameGeom], max: &StaticResult, min: &StaticResult, comp: usize, cam: &crate::camera::Camera, rect: Rect, pal: &Palette) {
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
        return;
    }
    let (lo, hi) = state.model.bounds();
    let size = keystone_core::distance(lo, hi).max(1e-6);
    let scale = 0.08 * size / peak * state.display.scale as f64;
    let units = state.units();
    let q = if comp < 3 { Quantity::Force } else { Quantity::Moment };
    let label_values = state.display.show_values && frames.len() <= 400;
    let sides: &[&StaticResult] = if max == min { &[max] } else { &[max, min] };
    let mut placed = Vec::new();
    for (side, r) in sides.iter().enumerate() {
        for f in frames {
            let Some(fr) = r.frames.get(&f.id) else { continue };
            let frame = &state.model.frames[f.id];
            let Some(rot) = local_axes(f.a, f.b, frame.angle) else { continue };
            let (axis, sign) = diagram_axis(&rot, comp);
            let len = keystone_core::distance(f.a, f.b);
            let base: Vec<Pos2> = fr.stations.iter().map(|&x| cam.project(rect, lerp(f.a, f.b, x / len))).collect();
            let vals: Vec<f64> = fr.forces.iter().map(|v| v[comp]).collect();
            let tip: Vec<Pos2> = fr
                .stations
                .iter()
                .zip(&vals)
                .map(|(&x, &v)| cam.project(rect, add(lerp(f.a, f.b, x / len), axis, sign * v * scale)))
                .collect();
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
            painter.line_segment([base[0], *base.last().unwrap()], Stroke::new(1.5, pal.faint));
            if label_values {
                if let Some((k, v)) = vals.iter().copied().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())) {
                    if v.abs() > 1e-6 * peak {
                        text_no_overlap(painter, &mut placed, tip[k], Align2::CENTER_BOTTOM, fmt_num(units.to_display(q, v)), FontId::proportional(10.5), pal.text);
                    }
                }
            }
        }
    }
}

/// Draws text unless it would overlap text already placed this frame.
fn text_no_overlap(painter: &egui::Painter, placed: &mut Vec<Rect>, pos: Pos2, anchor: Align2, text: String, font: FontId, color: Color32) {
    let galley = painter.layout_no_wrap(text, font, color);
    let rect = anchor.anchor_size(pos, galley.size());
    if placed.iter().any(|r| r.intersects(rect)) {
        return;
    }
    placed.push(rect.expand(2.0));
    painter.galley(rect.min, galley, color);
}

fn tri(mesh: &mut Mesh, a: Pos2, b: Pos2, c: Pos2, color: Color32) {
    let i = mesh.vertices.len() as u32;
    mesh.colored_vertex(a, color);
    mesh.colored_vertex(b, color);
    mesh.colored_vertex(c, color);
    mesh.add_triangle(i, i + 1, i + 2);
}

fn draw_reactions(painter: &egui::Painter, state: &State, r: &StaticResult, cam: &crate::camera::Camera, rect: Rect, pal: &Palette) {
    let units = state.units();
    let tol = state.model.merge_tolerance();
    let mut placed = Vec::new();
    for (id, v) in &r.reactions {
        let j = &state.model.joints[*id];
        if !state.view.contains(&state.model.grid, j.position, tol) {
            continue;
        }
        let at = cam.project(rect, j.position);
        let mut lines = Vec::new();
        for (k, name) in ["Fx", "Fy", "Fz"].iter().enumerate() {
            if v[k].abs() > 1e-9 {
                let mut dir = [0.0; 3];
                dir[k] = v[k].signum();
                let d = screen_dir(cam, rect, j.position, dir);
                painter.arrow(at - d * 36.0, d * 30.0, Stroke::new(2.0, pal.support));
                lines.push(format!("{name}={}", fmt_num(units.to_display(Quantity::Force, v[k]))));
            }
        }
        for (k, name) in ["Mx", "My", "Mz"].iter().enumerate() {
            if v[3 + k].abs() > 1e-9 {
                lines.push(format!("{name}={}", fmt_num(units.to_display(Quantity::Moment, v[3 + k]))));
            }
        }
        if !lines.is_empty() {
            text_no_overlap(painter, &mut placed, at + vec2(8.0, 16.0), Align2::LEFT_TOP, lines.join("\n"), FontId::monospace(10.5), pal.text);
        }
    }
}

fn caption(state: &State) -> String {
    let mut s = state.view.label(&state.model.grid, &state.units());
    if let Some(res) = &state.results {
        let m = &state.model;
        let extra = match state.result_view {
            ResultView::None => String::new(),
            ResultView::Deformed(src) => format!(" — Deformed shape: {}", m.source_name(src)),
            ResultView::Forces(src, c) => format!(" — {} diagram: {}", FORCE_LABELS[c], m.source_name(src)),
            ResultView::Reactions(src) => format!(" — Reactions: {}", m.source_name(src)),
            ResultView::Mode(case, k) => {
                let period = res.modal(case).and_then(|r| r.modes.get(k)).map(|md| md.period).unwrap_or(0.0);
                format!(" — {} mode {} (T = {} s)", m.cases.name_of(case), k + 1, fmt_num(period))
            }
        };
        s.push_str(&extra);
    }
    s
}

fn draw_axes_triad(painter: &egui::Painter, rect: Rect, cam: &crate::camera::Camera) {
    let origin = rect.left_bottom() + vec2(34.0, -34.0);
    let probe = Rect::from_center_size(pos2(0.0, 0.0), vec2(2.0, 2.0));
    let mut c = *cam;
    c.target = [0.0; 3];
    c.scale = 1.0;
    c.perspective = false;
    let o = c.project(probe, [0.0; 3]);
    for (k, (name, color)) in [("X", Color32::from_rgb(230, 80, 80)), ("Y", Color32::from_rgb(80, 200, 100)), ("Z", Color32::from_rgb(90, 150, 255))].into_iter().enumerate() {
        let mut d = [0.0; 3];
        d[k] = 1.0;
        let v = (c.project(probe, d) - o) * 22.0;
        painter.arrow(origin, v, Stroke::new(1.8, color));
        painter.text(origin + v * 1.25, Align2::CENTER_CENTER, name, FontId::proportional(11.0), color);
    }
}

fn tooltip_text(state: &State, joint: Option<JointId>, frame: Option<FrameId>) -> Option<String> {
    let m = &state.model;
    let u = state.units();
    let len = |v: f64| fmt_num(u.to_display(Quantity::Length, v));
    if let Some(j) = joint {
        let jt = &m.joints[j];
        let mut s = format!("Joint {}  ({}, {}, {}) {}", jt.name, len(jt.position[0]), len(jt.position[1]), len(jt.position[2]), u.length.label());
        if let (Some(res), ResultView::Deformed(src) | ResultView::Reactions(src)) = (&state.results, state.result_view) {
            if let Some((max, _)) = res.envelope(src) {
                if let Some(d) = max.displacements.get(&j) {
                    s.push_str(&format!("\nU1={} U2={} U3={} {}", len(d[0]), len(d[1]), len(d[2]), u.length.label()));
                    s.push_str(&format!("\nR1={:.3e} R2={:.3e} R3={:.3e} rad", d[3], d[4], d[5]));
                }
                if let Some(r) = max.reactions.get(&j) {
                    let f = |v: f64| fmt_num(u.to_display(Quantity::Force, v));
                    s.push_str(&format!("\nReaction F=({}, {}, {}) {}", f(r[0]), f(r[1]), f(r[2]), u.force.label()));
                }
            }
        }
        return Some(s);
    }
    let f = frame?;
    let fr = &m.frames[f];
    let mut s = format!(
        "Frame {}  section {}  L={} {}",
        fr.name,
        m.sections.name_of(fr.section),
        len(m.frame_length(f)),
        u.length.label()
    );
    if let (Some(res), ResultView::Forces(src, _) | ResultView::Deformed(src)) = (&state.results, state.result_view) {
        if let Some((max, min)) = res.envelope(src) {
            if let (Some(a), Some(b)) = (max.frames.get(&f), min.frames.get(&f)) {
                for c in 0..6 {
                    let q = if c < 3 { Quantity::Force } else { Quantity::Moment };
                    let hi = a.forces.iter().map(|v| v[c]).fold(f64::NEG_INFINITY, f64::max);
                    let lo = b.forces.iter().map(|v| v[c]).fold(f64::INFINITY, f64::min);
                    let ends = (a.forces[0][c], a.forces.last().unwrap()[c]);
                    s.push_str(&format!(
                        "\n{:<2}  i={:>10}  j={:>10}  max={:>10}  min={:>10}",
                        FORCE_LABELS[c],
                        fmt_num(u.to_display(q, ends.0)),
                        fmt_num(u.to_display(q, ends.1)),
                        fmt_num(u.to_display(q, hi)),
                        fmt_num(u.to_display(q, lo)),
                    ));
                }
            }
        }
    }
    Some(s)
}
