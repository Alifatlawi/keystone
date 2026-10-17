//! Select › Intersecting line: the frames and areas a line drawn on the
//! screen crosses, among the objects the window shows.

use crate::state::State;
use crate::views::ViewFilter;
use eframe::egui::Pos2;
use keystone_core::{AreaId, FrameId};

fn cross(o: Pos2, a: Pos2, b: Pos2) -> f32 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}

fn on_segment(p: Pos2, a: Pos2, b: Pos2) -> bool {
    p.x >= a.x.min(b.x) && p.x <= a.x.max(b.x) && p.y >= a.y.min(b.y) && p.y <= a.y.max(b.y)
}

/// True when segments a-b and c-d meet (touching counts).
pub fn segments_cross(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> bool {
    let (d1, d2) = (cross(c, d, a), cross(c, d, b));
    let (d3, d4) = (cross(a, b, c), cross(a, b, d));
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0)) {
        return true;
    }
    (d1 == 0.0 && on_segment(a, c, d)) || (d2 == 0.0 && on_segment(b, c, d)) || (d3 == 0.0 && on_segment(c, a, b)) || (d4 == 0.0 && on_segment(d, a, b))
}

/// True when point `p` lies inside polygon `poly` (even-odd rule).
fn inside(p: Pos2, poly: &[Pos2]) -> bool {
    let mut odd = false;
    let n = poly.len();
    for k in 0..n {
        let (a, b) = (poly[k], poly[(k + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            odd = !odd;
        }
    }
    odd
}

/// The shown frames and areas that the screen segment `a`-`b` crosses;
/// `project` maps world points to the screen (`None` behind the camera).
pub fn crossing(state: &State, project: impl Fn([f64; 3]) -> Option<Pos2>, a: Pos2, b: Pos2) -> (Vec<FrameId>, Vec<AreaId>) {
    let filter = ViewFilter::of(state);
    let m = &state.model;
    let tol = m.merge_tolerance();
    let in_view = |p: [f64; 3]| state.view.contains(&m.grid, p, tol);
    let mut frames = Vec::new();
    if state.display.show_frames {
        for (id, _) in m.frames.iter() {
            let (p, q) = m.frame_endpoints(id);
            if !filter.frame(id, p, q) || !in_view(p) || !in_view(q) || !super::frame_in_view(m, state.view, id, tol) {
                continue;
            }
            // Along the segments of a curved frame.
            let pts: Vec<Option<Pos2>> = m.frame_points(id).into_iter().map(&project).collect();
            if pts.windows(2).any(|w| matches!((w[0], w[1]), (Some(sp), Some(sq)) if segments_cross(a, b, sp, sq))) {
                frames.push(id);
            }
        }
    }
    let mut areas = Vec::new();
    if state.display.show_areas {
        for id in m.areas.ids() {
            let pts = m.area_points(id);
            if !filter.area(id, &pts) || !pts.iter().all(|&p| in_view(p)) {
                continue;
            }
            let Some(poly) = pts.iter().map(|&p| project(p)).collect::<Option<Vec<Pos2>>>() else { continue };
            let n = poly.len();
            if (0..n).any(|k| segments_cross(a, b, poly[k], poly[(k + 1) % n])) || inside(a, &poly) {
                areas.push(id);
            }
        }
    }
    (frames, areas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn segments() {
        assert!(segments_cross(pos2(0.0, 0.0), pos2(10.0, 10.0), pos2(0.0, 10.0), pos2(10.0, 0.0)));
        assert!(!segments_cross(pos2(0.0, 0.0), pos2(4.0, 4.0), pos2(0.0, 10.0), pos2(10.0, 0.0)));
        assert!(segments_cross(pos2(0.0, 0.0), pos2(5.0, 5.0), pos2(0.0, 10.0), pos2(10.0, 0.0)), "touching");
        assert!(!segments_cross(pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(0.0, 1.0), pos2(10.0, 1.0)), "parallel");
        assert!(inside(pos2(1.0, 1.0), &[pos2(0.0, 0.0), pos2(2.0, 0.0), pos2(2.0, 2.0), pos2(0.0, 2.0)]));
        assert!(!inside(pos2(3.0, 1.0), &[pos2(0.0, 0.0), pos2(2.0, 0.0), pos2(2.0, 2.0), pos2(0.0, 2.0)]));
    }
}
