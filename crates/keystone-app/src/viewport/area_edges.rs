//! Line supports and line hinges on area edges: a support is a line along
//! the edge with small symbols on its outer side (filled bars where it is
//! fixed, open triangles where it holds translations only, zigzags for
//! springs); a hinge is a row of small rings (hinge pins) just inside the area.

use super::*;

/// Colour of line hinges: light rings with a dark rim and centre, readable
/// on any area colour and on light and dark backgrounds.
const HINGE: Color32 = Color32::from_rgb(240, 240, 240);

/// Draws the edge assignments of the visible areas.
pub(crate) fn draw_area_edges(painter: &egui::Painter, model: &Model, areas: &[AreaGeom], pal: &Palette) {
    let support = Stroke::new(2.0, pal.support);
    let thin = Stroke::new(1.2, pal.support);
    for a in areas {
        let area = &model.areas[a.id];
        if area.edges.is_empty() || a.screen.len() != area.joints.len() {
            continue;
        }
        let centre = a.centroid();
        let at = |j: JointId| area.joints.iter().position(|&x| x == j).map(|k| a.screen[k]);
        for e in &area.edges {
            let (Some(pa), Some(pb)) = (at(e.joints[0]), at(e.joints[1])) else { continue };
            let along = pb - pa;
            let len = along.length();
            if len < 12.0 {
                continue;
            }
            let dir = along / len;
            let mid = pa + along * 0.5;
            // Unit normal on screen pointing away from the area's centre.
            let mut out = vec2(-dir.y, dir.x);
            if (mid - centre).dot(out) < 0.0 {
                out = -out;
            }
            if let Some(s) = e.support.filter(|s| !s.is_empty()) {
                painter.line_segment([pa, pb], support);
                let fixed_rot = s.dofs[3..].iter().any(|d| d.is_fixed());
                let holds = s.dofs[..3].iter().any(|d| d.is_fixed());
                let springs = s.dofs.iter().any(|d| d.spring() > 0.0);
                let count = ((len / 28.0).floor() as usize).clamp(1, 12);
                for k in 0..count {
                    let p = pa + along * ((k as f32 + 0.5) / count as f32);
                    if springs && !holds {
                        let side = dir;
                        let pts: Vec<Pos2> = (0..=6).map(|i| p + out * (2.0 + i as f32 * 1.8) + side * if i == 0 || i == 6 { 0.0 } else if i % 2 == 0 { -3.0 } else { 3.0 }).collect();
                        painter.add(Shape::line(pts, thin));
                    } else if fixed_rot {
                        // Hatching: short slanted strokes.
                        painter.line_segment([p, p + out * 7.0 - dir * 4.0], thin);
                    } else {
                        let tri = vec![p, p + out * 8.0 - dir * 4.5, p + out * 8.0 + dir * 4.5];
                        painter.add(Shape::convex_polygon(tri, Color32::TRANSPARENT, thin));
                    }
                }
            }
            if e.hinge.is_some_and(|h| !h.is_rigid()) {
                let count = ((len / 24.0).floor() as usize).clamp(2, 14);
                for k in 0..count {
                    let p = pa + along * ((k as f32 + 0.5) / count as f32) - out * 5.0;
                    painter.circle_filled(p, 3.8, HINGE);
                    painter.circle_stroke(p, 3.8, Stroke::new(1.0, pal.background));
                    painter.circle_filled(p, 1.4, pal.background);
                }
            }
        }
    }
}
