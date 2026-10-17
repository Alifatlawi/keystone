//! Free loads in the viewport (the load pattern shown): each load drawn on
//! every visible area it acts on, lifted onto the area's plane along the
//! projection axis. Surface loads: a dashed outline and arrows on a grid of
//! points inside the area, as long as the load there; line loads: the line
//! with arrows; concentrated loads: one arrow. A label gives the type and
//! value ("(proj.)" for loads per projected area or length).

use super::*;

/// Points of a lifted polyline that lie on the target area (others break the line).
fn on_area(t: &FreeTarget, q: [f64; 2], tol: f64) -> bool {
    t.contains(q, tol)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw(painter: &egui::Painter, state: &State, pattern: PatternId, areas: &[AreaGeom], rect: Rect, pal: &Palette, placed: &mut Vec<Rect>) {
    let m = &state.model;
    if !m.free_loads.iter().any(|l| l.pattern == pattern) {
        return;
    }
    let cam = &state.camera;
    let u = state.units();
    let tol = m.merge_tolerance();
    let shown: std::collections::HashSet<AreaId> = areas.iter().map(|a| a.id).collect();
    let font = FontId::proportional(10.5);
    let stroke = Stroke::new(1.5, pal.load);
    let thin = Stroke::new(1.0, pal.load);
    for l in m.free_loads.iter().filter(|l| l.pattern == pattern && l.problem().is_none()) {
        let mut targets: Vec<FreeTarget> = l.targets(m).into_iter().filter(|t| shown.contains(&t.area)).collect();
        // Floor load areas it acts on (carried to their beams).
        if state.display.show_load_areas {
            targets.extend(l.load_areas.iter().filter_map(|&id| l.load_area_target(m, id)));
        }
        let mut label_at: Option<Pos2> = None;
        // Arrow on screen ending at `p3` along the load (length ∝ value).
        let arrow = |t: &FreeTarget, p3: [f64; 3], value: f64, peak: f64, len: f32| {
            let g = l.force_direction(t.normal);
            let d = super::diagrams::screen_dir(cam, rect, p3, g) * value.signum() as f32;
            let tip = cam.project(rect, p3);
            let len = len * (value.abs() / peak.max(f64::MIN_POSITIVE)) as f32;
            if d.length() > 0.2 && len > 2.0 {
                painter.arrow(tip - d * len, d * (len - 1.0), thin);
            }
            tip - d * len
        };
        for t in &targets {
            match &l.shape {
                FreeShape::Point { at } if l.is_moment() => {
                    if !on_area(t, *at, tol) {
                        continue;
                    }
                    // A double-headed arrow along the moment's axis (right-hand rule).
                    let p3 = t.lift(l.plane, *at);
                    let axis = l.moment_vector(t.normal);
                    let d = super::diagrams::screen_dir(cam, rect, p3, axis.map(|c| c / l.values[0].abs().max(f64::MIN_POSITIVE)));
                    let tip = cam.project(rect, p3);
                    painter.circle_filled(tip, 2.5, pal.load);
                    if d.length() > 0.2 {
                        let d = d.normalized();
                        painter.arrow(tip, d * 30.0, stroke);
                        painter.arrow(tip, d * 24.0, stroke);
                        label_at.get_or_insert(tip + d * 34.0);
                    } else {
                        // Seen along its axis: a circle.
                        painter.circle_stroke(tip, 9.0, stroke);
                        label_at.get_or_insert(tip + vec2(0.0, -12.0));
                    }
                }
                FreeShape::Point { at } => {
                    if !on_area(t, *at, tol) {
                        continue;
                    }
                    let p3 = t.lift(l.plane, *at);
                    let g = l.force_direction(t.normal);
                    let d = super::diagrams::screen_dir(cam, rect, p3, g) * l.values[0].signum() as f32;
                    let tip = cam.project(rect, p3);
                    painter.arrow(tip - d * 34.0, d * 32.0, stroke);
                    painter.circle_filled(tip, 2.5, pal.load);
                    label_at.get_or_insert(tip - d * 38.0);
                }
                FreeShape::Line { from, to } => {
                    let peak = l.values[0].abs().max(l.values[1].abs());
                    let mut tails: Vec<Pos2> = Vec::new();
                    for k in 0..=12 {
                        let s = k as f64 / 12.0;
                        let q = [from[0] + (to[0] - from[0]) * s, from[1] + (to[1] - from[1]) * s];
                        if !on_area(t, q, tol) {
                            if tails.len() > 1 {
                                painter.add(Shape::line(std::mem::take(&mut tails), thin));
                            }
                            tails.clear();
                            continue;
                        }
                        let p3 = t.lift(l.plane, q);
                        tails.push(arrow(t, p3, l.line_value(s), peak, 26.0));
                    }
                    if tails.len() > 1 {
                        label_at.get_or_insert(tails[tails.len() / 2]);
                        painter.add(Shape::line(tails, thin));
                    }
                }
                _ => {
                    // Dashed outline on the area's plane.
                    let outline = l.outline();
                    let step = (outline.len() / 48).max(1);
                    let mut pts: Vec<Pos2> = outline.iter().step_by(step).map(|&q| cam.project(rect, t.lift(l.plane, q))).collect();
                    if let Some(&first) = pts.first() {
                        pts.push(first);
                    }
                    painter.extend(Shape::dashed_line(&pts, stroke, 5.0, 3.0));
                    // Arrows on a grid inside the load and the area.
                    let (lo, hi) = l.bounds();
                    let peak = l.values[0].abs().max(l.values[1].abs());
                    for i in 0..=4 {
                        for j in 0..=4 {
                            let q = [lo[0] + (hi[0] - lo[0]) * (0.1 + 0.2 * i as f64), lo[1] + (hi[1] - lo[1]) * (0.1 + 0.2 * j as f64)];
                            if !keystone_core::polygon::inside(q, &outline) || !on_area(t, q, tol) {
                                continue;
                            }
                            let tail = arrow(t, t.lift(l.plane, q), l.value_at(q), peak, 22.0);
                            if i == 2 && j == 2 {
                                label_at.get_or_insert(tail);
                            }
                        }
                    }
                    label_at.get_or_insert(pts[0]);
                }
            }
        }
        if let Some(at) = label_at {
            let q = match l.shape {
                FreeShape::Point { .. } if l.is_moment() => Quantity::Moment,
                FreeShape::Point { .. } => Quantity::Force,
                FreeShape::Line { .. } => Quantity::ForcePerLength,
                _ => Quantity::Pressure,
            };
            let mut text = if l.values[0] == l.values[1] || matches!(l.shape, FreeShape::Point { .. }) || l.variation.is_uniform() && !matches!(l.shape, FreeShape::Line { .. }) {
                u.format_with_unit(q, l.values[0].abs())
            } else {
                format!("{}…{} {}", u.format(q, l.values[0]), u.format(q, l.values[1]), u.label(q))
            };
            if l.projected && !matches!(l.shape, FreeShape::Point { .. }) {
                text.push_str(" (proj.)");
            }
            if !l.comment.is_empty() {
                text = format!("{text} {}", l.comment);
            }
            super::diagrams::text_no_overlap(painter, placed, at + vec2(0.0, -3.0), Align2::CENTER_BOTTOM, format!("free {text}"), font.clone(), pal.load);
        }
    }
}
