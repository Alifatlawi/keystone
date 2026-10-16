//! Section cuts in the model windows: their cut points, the drawn line of a
//! limited planar cut, and a label with the cut's forces for the result case
//! shown; and Draw › Section cut (a line dragged in a plan or elevation view).

use super::*;

/// The result source the windows show, if any.
fn shown_source(state: &State) -> Option<ResultSource> {
    match state.result_view {
        ResultView::Deformed(s) | ResultView::Forces(s, _) | ResultView::Reactions(s) | ResultView::AreaForces(s, _) => Some(s),
        _ => None,
    }
}

/// The label of a cut: its name and, for the source shown, F1–F3 (and M3 for
/// horizontal planar cuts and torsion-like moments).
pub(crate) fn label(state: &State, id: SectionCutId, src: Option<ResultSource>) -> String {
    let m = &state.model;
    let name = m.section_cuts.name_of(id).to_string();
    let Some(src) = src.filter(|_| state.results.is_some()) else { return name };
    let cuts = state.post.cuts(&state.session);
    let Some(c) = cuts.iter().find(|c| c.cut == id) else { return name };
    let Some((_, Some(f))) = c.forces.iter().find(|(s, _)| *s == src) else { return name };
    let u = state.units();
    let fmt = |v: f64| keystone_io::tables::results::fmt_result(u.to_display(Quantity::Force, v), 0.0, Quantity::Force);
    let fl = u.label(Quantity::Force);
    let row = |v: &[f64; 6]| format!("F1 {}  F2 {}  F3 {} {fl}", fmt(v[0]), fmt(v[1]), fmt(v[2]));
    if results_envelope(state, src) {
        format!("{name}\nmax {}\nmin {}", row(&f.max), row(&f.min))
    } else {
        format!("{name}\n{}", row(&f.max))
    }
}

fn results_envelope(state: &State, src: ResultSource) -> bool {
    state.results.as_ref().is_some_and(|r| r.is_envelope(src))
}

/// Draws every resolved cut whose points lie in the window.
pub(crate) fn draw(painter: &egui::Painter, state: &State, project: &dyn Fn([f64; 3]) -> Option<Pos2>, pal: &Palette) {
    if !state.display.show_section_cuts || state.model.section_cuts.is_empty() {
        return;
    }
    let tol = state.model.merge_tolerance();
    let in_view = |p: [f64; 3]| state.view.contains(&state.model.grid, p, tol.max(1e-6) * 1e3);
    let color = Color32::from_rgb(196, 64, 170);
    let src = shown_source(state);
    let geometry = state.post.geometry(&state.session);
    for (id, g) in geometry.iter() {
        let Ok(g) = g else { continue };
        let Some(cut) = state.model.section_cuts.get(*id) else { continue };
        if let CutDefinition::Plane { limit: Some([a, b]), .. } = &cut.definition {
            if let (Some(pa), Some(pb)) = (project(*a), project(*b)) {
                painter.add(Shape::dashed_line(&[pa, pb], Stroke::new(1.5, color), 8.0, 4.0));
            }
        }
        let mut shown = 0;
        for c in &g.contributions {
            let p = c.point();
            if !in_view(p) {
                continue;
            }
            if let Some(sp) = project(p) {
                shown += 1;
                let r = 4.0;
                painter.add(Shape::convex_polygon(
                    vec![sp + egui::vec2(0.0, -r), sp + egui::vec2(r, 0.0), sp + egui::vec2(0.0, r), sp + egui::vec2(-r, 0.0)],
                    color,
                    Stroke::NONE,
                ));
            }
        }
        if shown == 0 {
            continue;
        }
        if let Some(o) = project(g.origin) {
            let text = label(state, *id, src);
            let galley = painter.layout_no_wrap(text, egui::FontId::monospace(11.0), color);
            let pos = o + egui::vec2(8.0, 6.0);
            let bg = egui::Rect::from_min_size(pos, galley.size()).expand(2.0);
            painter.rect_filled(bg, 2.0, pal.background.gamma_multiply(0.85));
            painter.galley(pos, galley, color);
        }
    }
}

/// The cut drawn as a line from `a` to `b` (model points in the active plan
/// or elevation): the plane through the line and the view direction, limited
/// to the line; the side summed is to the left of a → b on the screen.
pub(crate) fn cut_through_line(state: &State, a: [f64; 3], b: [f64; 3]) -> Option<SectionCut> {
    let (axis, _) = state.view.coordinate(&state.model.grid)?;
    let mut view = [0.0; 3];
    // Plan: seen from +Z; elevation XZ: seen from −Y; elevation YZ: seen from +X.
    view[axis] = match state.view {
        ViewPlane::ElevationXZ(_) => -1.0,
        _ => 1.0,
    };
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    if (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() <= state.model.merge_tolerance() {
        return None;
    }
    Some(SectionCut::through_line(state.session.next_section_cut_name(), a, b, view))
}
