//! Hover texts of joints, frames and areas.

use super::*;

pub(crate) fn area_tooltip(state: &State, id: AreaId, src: Option<ResultSource>) -> String {
    let m = &state.model;
    let u = state.units();
    let area = &m.areas[id];
    let pts = m.area_points(id);
    let joints: Vec<&str> = area.joints.iter().map(|&j| m.joints.name_of(j)).collect();
    let mut s = format!(
        "Area {}  section {}  A={} {}\nJoints {}",
        area.name,
        m.shell_sections.name_of(area.section),
        fmt_num(u.to_display(Quantity::Area, polygon_area(&pts))),
        Quantity::Area.label(&u),
        joints.join(", ")
    );
    let src = src.or(match state.result_view {
        ResultView::Deformed(s) | ResultView::Forces(s, _) | ResultView::Reactions(s) | ResultView::AreaForces(s, _) => Some(s),
        _ => None,
    });
    if let (Some(res), Some(src)) = (&state.results, src) {
        if let Some((max, min)) = res.envelope(src) {
            let sides: &[(&str, &StaticResult)] = if std::ptr::eq(max, min) { &[("", max)] } else { &[(" max", max), (" min", min)] };
            for (side, r) in sides {
                let Some(ar) = r.areas.get(&id) else { continue };
                let n = ar.forces.len().max(1) as f64;
                s.push_str(&format!("\nResultants at centre{side}:"));
                for c in 0..8 {
                    let v = ar.forces.iter().map(|f| f[c]).sum::<f64>() / n;
                    let v = if v.abs() < 1e-6 { 0.0 } else { v };
                    let (q, unit) = resultant_unit(&u, c);
                    s.push_str(&format!("{}{:<3} = {:>10} {:<8}", if c % 2 == 0 { "\n" } else { "  " }, RESULTANT_LABELS[c], fmt_num(u.to_display(q, v)), unit));
                }
            }
        }
    }
    s
}

/// Hover text of an object; with `src` the results of that source are added
/// whatever is displayed.
pub(crate) fn tooltip_text(state: &State, joint: Option<JointId>, frame: Option<FrameId>, area: Option<AreaId>, src: Option<ResultSource>) -> Option<String> {
    let m = &state.model;
    let u = state.units();
    let len = |v: f64| fmt_num(u.to_display(Quantity::Length, v));
    if let Some(j) = joint {
        let jt = &m.joints[j];
        let mut s = format!("Joint {}  ({}, {}, {}) {}", jt.name, len(jt.position[0]), len(jt.position[1]), len(jt.position[2]), u.length.label());
        let shown = match state.result_view {
            ResultView::Deformed(s) | ResultView::Reactions(s) => Some(s),
            _ => None,
        };
        if let (Some(res), Some(src)) = (&state.results, src.or(shown)) {
            if let Some((max, _)) = res.envelope(src) {
                if let Some(d) = max.displacements.get(&j) {
                    let peak = d[..3].iter().fold(0.0f64, |a, x| a.max(u.to_display(Quantity::Length, *x).abs()));
                    let len = |v: f64| keystone_io::tables::results::fmt_result(u.to_display(Quantity::Length, v), peak, Quantity::Length);
                    let rpeak = d[3..].iter().fold(0.0f64, |a, x| a.max(x.abs()));
                    let rot = |v: f64| {
                        let v = keystone_io::tables::results::denoise(v, rpeak, Quantity::Dimensionless);
                        if v == 0.0 { "0".to_string() } else { format!("{v:.3e}") }
                    };
                    s.push_str(&format!("\nU1={} U2={} U3={} {}", len(d[0]), len(d[1]), len(d[2]), u.length.label()));
                    s.push_str(&format!("\nR1={} R2={} R3={} rad", rot(d[3]), rot(d[4]), rot(d[5])));
                }
                if let Some(r) = max.reactions.get(&j) {
                    let peak = r[..3].iter().fold(0.0f64, |a, x| a.max(u.to_display(Quantity::Force, *x).abs()));
                    let f = |v: f64| keystone_io::tables::results::fmt_result(u.to_display(Quantity::Force, v), peak, Quantity::Force);
                    s.push_str(&format!("\nReaction F=({}, {}, {}) {}", f(r[0]), f(r[1]), f(r[2]), u.force.label()));
                }
            }
        }
        return Some(s);
    }
    let Some(f) = frame else { return area.map(|a| area_tooltip(state, a, src)) };
    let fr = &m.frames[f];
    let mut s = format!(
        "Frame {}  section {}  L={} {}",
        fr.name,
        m.sections.name_of(fr.section),
        len(m.frame_length(f)),
        u.length.label()
    );
    let shown = match state.result_view {
        ResultView::Forces(s, _) | ResultView::Deformed(s) => Some(s),
        _ => None,
    };
    if let (Some(res), Some(src)) = (&state.results, src.or(shown)) {
        if let Some((max, min)) = res.envelope(src) {
            if let (Some(a), Some(b)) = (max.frames.get(&f), min.frames.get(&f)) {
                // Largest |force| and |moment| of the frame, for rounding off noise.
                let peak = |range: std::ops::Range<usize>, q: Quantity| {
                    a.forces.iter().chain(&b.forces).flat_map(|v| v[range.clone()].iter().map(|x| u.to_display(q, *x).abs())).fold(0.0, f64::max)
                };
                let peaks = [peak(0..3, Quantity::Force), peak(3..6, Quantity::Moment)];
                for c in 0..6 {
                    let q = if c < 3 { Quantity::Force } else { Quantity::Moment };
                    let hi = a.forces.iter().map(|v| v[c]).fold(f64::NEG_INFINITY, f64::max);
                    let lo = b.forces.iter().map(|v| v[c]).fold(f64::INFINITY, f64::min);
                    let ends = (a.forces[0][c], a.forces.last().unwrap()[c]);
                    let fv = |v: f64| keystone_io::tables::results::fmt_result(u.to_display(q, v), peaks[c / 3], q);
                    s.push_str(&format!(
                        "\n{:<2}  i={:>10}  j={:>10}  max={:>10}  min={:>10}",
                        FORCE_LABELS[c],
                        fv(ends.0),
                        fv(ends.1),
                        fv(hi),
                        fv(lo),
                    ));
                }
            }
        }
    }
    if let Some(line) = crate::design::display::tooltip_line(state, f) {
        s.push('\n');
        s.push_str(&line);
    }
    Some(s)
}
