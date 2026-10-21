//! Result data on the solids, shell contours and the legend.

use super::*;

/// Display quantity and unit label of a shell resultant (moments are per unit length).
pub(crate) fn resultant_unit(u: &UnitSystem, comp: usize) -> (Quantity, String) {
    if (3..6).contains(&comp) {
        (Quantity::Force, format!("{}-{}/{}", u.force.label(), u.length.label(), u.length.label()))
    } else {
        (Quantity::ForcePerLength, Quantity::ForcePerLength.label(u))
    }
}

/// Legend value with a precision suited to the span of the scale.
fn legend_num(v: f64, span: f64) -> String {
    if span <= 0.0 || !span.is_finite() {
        return fmt_num(v);
    }
    let decimals = (2 - span.log10().floor() as i32).clamp(0, 6) as usize;
    let s = format!("{v:.decimals$}");
    if s.parse::<f64>() == Ok(0.0) { format!("{:.decimals$}", 0.0) } else { s }
}

fn ramp(palette: crate::colours::ContourPalette, t: f64) -> Color32 {
    let [r, g, b] = palette.rgb(t);
    Color32::from_rgb(r, g, b)
}

/// Result data drawn on the solids.
#[derive(Default)]
pub(crate) struct SolidResults<'a> {
    pub(crate) deform: Option<&'a StaticResult>,
    pub(crate) scale: f64,
    pub(crate) fade: [f32; 2],
}

/// Deformed shape (with its scale) and fading of the solids for a result view.
pub(crate) fn solid_results<'a>(state: &State, res: &'a keystone_solver::AnalysisResults, view: ResultView, amplitude: f64) -> SolidResults<'a> {
    const FADE: f32 = 0.6;
    match view {
        ResultView::None => SolidResults::default(),
        ResultView::Deformed(src) => match res.envelope(src) {
            Some((max, min)) => SolidResults { deform: Some(max), scale: deformation_scale(state, max, min) * state.display.scale as f64, fade: [0.0; 2] },
            None => SolidResults::default(),
        },
        ResultView::Mode(case, k) => match res.modal(case).and_then(|m| m.modes.get(k)) {
            Some(mode) => SolidResults {
                deform: Some(&mode.shape),
                scale: deformation_scale(state, &mode.shape, &mode.shape) * state.display.scale as f64 * amplitude,
                fade: [0.0; 2],
            },
            None => SolidResults::default(),
        },
        ResultView::Forces(..) | ResultView::Reactions(..) => SolidResults { fade: [FADE; 2], ..Default::default() },
        ResultView::AreaForces(..) => SolidResults { fade: [FADE, 0.0], ..Default::default() },
    }
}

/// Nodal values of a resultant for each area, averaged over the areas that share a
/// joint and face the same way (smooth contours).
fn smoothed_values(state: &State, areas: &[AreaGeom], r: &StaticResult, comp: usize) -> Vec<Option<Vec<f64>>> {
    let model = &state.model;
    let normal = |a: &AreaGeom| shell_axes(&a.pts).map(|m| [m[(2, 0)], m[(2, 1)], m[(2, 2)]]);
    let normals: Vec<Option<[f64; 3]>> = areas.iter().map(normal).collect();
    let mut at_joint: HashMap<JointId, Vec<([f64; 3], f64)>> = HashMap::new();
    for (a, n) in areas.iter().zip(&normals) {
        let (Some(res), Some(n)) = (r.areas.get(&a.id), n) else { continue };
        for (&j, f) in model.areas[a.id].joints.iter().zip(&res.forces) {
            at_joint.entry(j).or_default().push((*n, f[comp]));
        }
    }
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    areas
        .iter()
        .zip(&normals)
        .map(|(a, n)| {
            let n = (*n)?;
            r.areas.get(&a.id)?;
            let values = model.areas[a.id].joints.iter().map(|j| {
                let (sum, count) = at_joint.get(j).into_iter().flatten().filter(|(m, _)| dot(n, *m) > 0.99).fold((0.0, 0), |(s, c), (_, v)| (s + v, c + 1));
                sum / count.max(1) as f64
            });
            Some(values.collect())
        })
        .collect()
}

/// Nodal values of a shell resultant for each area (smoothed unless
/// `display.smooth_contours` is off) and their (min, max) range.
#[allow(clippy::type_complexity)]
pub(crate) fn contour_values(state: &State, areas: &[AreaGeom], r: &StaticResult, comp: usize) -> Option<(Vec<Option<Vec<f64>>>, (f64, f64))> {
    let values = if state.display.smooth_contours {
        smoothed_values(state, areas, r, comp)
    } else {
        // Each area's own corner values (jumps between areas show).
        areas.iter().map(|a| r.areas.get(&a.id).map(|res| res.forces.iter().map(|f| f[comp]).collect())).collect()
    };
    let (lo, hi) = values.iter().flatten().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    lo.is_finite().then_some((values, (lo, hi)))
}

/// Draws smooth contours of a shell resultant over the range `(lo, hi)`.
pub(crate) fn draw_contours(painter: &egui::Painter, areas: &[AreaGeom], values: &[Option<Vec<f64>>], (lo, hi): (f64, f64), palette: crate::colours::ContourPalette) {
    let t = |v: f64| if hi - lo > 1e-9 * hi.abs().max(lo.abs()).max(1e-30) { (v - lo) / (hi - lo) } else { 0.5 };
    let n = match areas.len() {
        0..=300 => 6,
        301..=1500 => 3,
        _ => 1,
    };
    let mut mesh = Mesh::default();
    for (a, vals) in areas.iter().zip(values) {
        let Some(vals) = vals else { continue };
        let s = &a.screen;
        let (p, v) = if s.len() == 4 {
            ([s[0], s[1], s[2], s[3]], [vals[0], vals[1], vals[2], vals[3]])
        } else {
            ([s[0], s[1], s[2], s[2]], [vals[0], vals[1], vals[2], vals[2]])
        };
        let base = mesh.vertices.len() as u32;
        for i in 0..=n {
            for j in 0..=n {
                let (u, w) = (i as f32 / n as f32, j as f32 / n as f32);
                let wts = [(1.0 - u) * (1.0 - w), u * (1.0 - w), u * w, (1.0 - u) * w];
                let pos = (0..4).fold(Vec2::ZERO, |acc, k| acc + p[k].to_vec2() * wts[k]).to_pos2();
                let val = (0..4).map(|k| v[k] * wts[k] as f64).sum::<f64>();
                mesh.colored_vertex(pos, ramp(palette, t(val)));
            }
        }
        let k = |i: usize, j: usize| base + (i * (n + 1) + j) as u32;
        for i in 0..n {
            for j in 0..n {
                mesh.add_triangle(k(i, j), k(i + 1, j), k(i + 1, j + 1));
                mesh.add_triangle(k(i, j), k(i + 1, j + 1), k(i, j + 1));
            }
        }
    }
    painter.add(Shape::mesh(mesh));
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_legend(painter: &egui::Painter, state: &State, rect: Rect, comp: usize, lo: f64, hi: f64, pal: &Palette) {
    let u = state.units();
    let (q, unit) = resultant_unit(&u, comp);
    let ticks = if hi - lo > 0.0 { 6 } else { 1 };
    let span = u.to_display(q, hi) - u.to_display(q, lo);
    let labels: Vec<_> = (0..ticks)
        .map(|k| {
            let f = if ticks > 1 { k as f64 / (ticks - 1) as f64 } else { 0.5 };
            let text = legend_num(u.to_display(q, lo + (hi - lo) * f), span);
            (f, painter.layout_no_wrap(text, FontId::proportional(11.0), pal.text))
        })
        .collect();
    let title = painter.layout_no_wrap(format!("{} ({unit})", RESULTANT_LABELS[comp]), FontId::proportional(12.0), pal.text);
    let label_w = labels.iter().map(|(_, g)| g.size().x).fold(0.0, f32::max);
    let width = title.size().x.max(16.0 + 8.0 + label_w) + 20.0;
    let panel = Rect::from_min_size(pos2(rect.right() - 12.0 - width, rect.top() + 34.0), vec2(width, 262.0));
    painter.rect(panel, 4.0, pal.background.gamma_multiply(0.92), Stroke::new(1.0, pal.grid), StrokeKind::Inside);
    painter.galley(panel.min + vec2(10.0, 8.0), title, pal.text);
    let bar = Rect::from_min_size(panel.min + vec2(10.0, 36.0), vec2(16.0, 212.0));
    let mut mesh = Mesh::default();
    let steps = 48;
    for k in 0..=steps {
        let f = k as f64 / steps as f64;
        let y = bar.bottom() - bar.height() * f as f32;
        mesh.colored_vertex(pos2(bar.left(), y), ramp(state.colours.contour, f));
        mesh.colored_vertex(pos2(bar.right(), y), ramp(state.colours.contour, f));
        if k > 0 {
            let i = 2 * k as u32;
            mesh.add_triangle(i - 2, i - 1, i + 1);
            mesh.add_triangle(i - 2, i + 1, i);
        }
    }
    painter.add(Shape::mesh(mesh));
    painter.rect_stroke(bar, 0.0, Stroke::new(1.0, pal.grid_text), StrokeKind::Outside);
    for (f, galley) in labels {
        let y = bar.bottom() - bar.height() * f as f32;
        painter.line_segment([pos2(bar.right(), y), pos2(bar.right() + 4.0, y)], Stroke::new(1.0, pal.grid_text));
        let size = galley.size();
        painter.galley(pos2(bar.right() + 8.0, y - size.y / 2.0), galley, pal.text);
    }
}

pub(crate) fn caption(state: &State) -> Option<String> {
    if let Some(text) = crate::design::display::caption(state) {
        return Some(text);
    }
    let mut s = String::new();
    if let Some(res) = &state.results {
        let m = &state.model;
        let u = state.units();
        let extra = match state.result_view {
            ResultView::None => String::new(),
            ResultView::Deformed(src) => format!("Deformed shape: {} (values: {} in {})", m.source_name(src), state.display.deform_component.label(axis_naming(m)), u.label(Quantity::Displacement)),
            ResultView::Forces(src, c) => {
                let q = if c < 3 { Quantity::Force } else { Quantity::Moment };
                format!("{} diagram [{}]: {}", force_name(m, c), u.label(q), m.source_name(src))
            }
            ResultView::Reactions(src) => format!("Reactions [{}, {}]: {}", u.label(Quantity::Force), u.label(Quantity::Moment), m.source_name(src)),
            ResultView::Mode(case, k) => {
                let period = res.modal(case).and_then(|r| r.modes.get(k)).map(|md| md.period).unwrap_or(0.0);
                format!("{} mode {} (T = {} s)", m.cases.name_of(case), k + 1, fmt_num(period))
            }
            ResultView::AreaForces(src, c) => {
                let envelope = res.envelope(src).is_some_and(|(a, b)| !std::ptr::eq(a, b));
                format!("{} contour [{}]: {}{}", RESULTANT_LABELS[c], resultant_unit(&u, c).1, m.source_name(src), if envelope { " (max)" } else { "" })
            }
        };
        s.push_str(&extra);
    }
    (!s.is_empty()).then_some(s)
}
