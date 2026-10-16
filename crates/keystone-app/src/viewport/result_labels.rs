//! Values written on deformed shapes and shell contours, the extremes panel
//! (largest and smallest value shown and where; a click selects the object)
//! and the Σ loads = Σ reactions box of the reactions view.

use super::*;
use crate::state::ValueLabels;
use std::sync::Arc;
use keystone_session::review::balance::{BalanceStatus, LoadBalance};

/// The largest or smallest value of the result shown, for the extremes panel.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Extreme {
    pub max: bool,
    /// Value with its unit (and component name for reactions).
    pub value: String,
    /// What a click selects.
    pub object: Picked,
    /// Where: "frame B12, x = 2.500 m".
    pub place: String,
}

/// One labelled object of a deformed shape: values and deformed screen points.
struct DeformObject {
    object: Picked,
    values: Vec<f64>,
    points: Vec<Pos2>,
    /// Name of each point ("x = 2.5 m" on frames, joint names on areas).
    names: Vec<String>,
}

/// Displacement labels on the deformed shape (component per
/// `display.deform_component`); returns the extremes for the panel.
#[allow(clippy::too_many_arguments)]
pub(crate) fn deformation_labels(
    painter: &egui::Painter,
    state: &State,
    frames: &[FrameGeom],
    areas: &[AreaGeom],
    r: &StaticResult,
    scale: f64,
    cam: &crate::viewport::camera::Camera,
    rect: Rect,
    pal: &Palette,
    placed: &mut Vec<Rect>,
) -> Vec<Extreme> {
    let m = &state.model;
    let u = state.units();
    let comp = state.display.deform_component;
    let len_label = |x: f64| format!("x = {} {}", u.format(Quantity::Length, x), u.label(Quantity::Length));
    let mut objects: Vec<DeformObject> = Vec::new();
    for f in frames {
        let Some(fr) = r.frames.get(&f.id) else { continue };
        let len = keystone_core::distance(f.a, f.b);
        let points = fr.stations.iter().zip(&fr.deflections).map(|(&x, d)| cam.project(rect, add(lerp(f.a, f.b, x / len), *d, scale))).collect();
        objects.push(DeformObject {
            object: Picked::Frame(f.id),
            values: fr.deflections.iter().map(|d| comp.of(d)).collect(),
            points,
            names: fr.stations.iter().map(|&x| len_label(x)).collect(),
        });
    }
    let mesh = state.results.as_ref().map(|res| &res.mesh);
    for a in areas {
        let meshed = mesh.and_then(|ms| ms.areas.get(&a.id)).zip(r.areas.get(&a.id).and_then(|x| x.mesh.as_ref()));
        let (values, points, names) = match meshed {
            Some((ma, res)) => (
                res.displacements.iter().map(|d| comp.of(d)).collect(),
                ma.positions.iter().zip(&res.displacements).map(|(p, d)| cam.project(rect, add(*p, [d[0], d[1], d[2]], scale))).collect(),
                vec![String::new(); res.displacements.len()],
            ),
            None => {
                let joints = &m.areas[a.id].joints;
                let ds: Vec<[f64; 6]> = joints.iter().map(|j| r.displacements.get(j).copied().unwrap_or([0.0; 6])).collect();
                (
                    ds.iter().map(|d| comp.of(d)).collect(),
                    a.pts.iter().zip(&ds).map(|(p, d)| cam.project(rect, add(*p, [d[0], d[1], d[2]], scale))).collect(),
                    joints.iter().map(|j| format!("joint {}", m.joints.name_of(*j))).collect(),
                )
            }
        };
        objects.push(DeformObject { object: Picked::Area(a.id), values, points, names });
    }
    let peak = objects.iter().flat_map(|o| o.values.iter()).fold(0.0f64, |p, v| p.max(v.abs()));
    if peak <= 0.0 {
        return Vec::new();
    }
    let q = Quantity::Displacement;
    let peak_d = u.to_display(q, peak);
    let text = |v: f64| format!("{} {}", crate::util::fmt_result(&u, u.to_display(q, v), peak_d, q), u.label(q));
    let sides: Vec<value_labels::Sides> = objects.iter().map(|o| [o.values.as_slice(), o.values.as_slice()]).collect();
    let tol = 1e-6 * peak;
    if state.display.show_values {
        let picks = value_labels::pick(state.display.value_labels.resolve(state.view), &sides, false, tol);
        let labels = picks.iter().take(4000).map(|p| value_labels::Label { pos: objects[p.obj].points[p.at] + vec2(4.0, -4.0), anchor: Align2::LEFT_BOTTOM, text: text(p.value) });
        value_labels::place(painter, placed, labels, FontId::proportional(10.5), pal.deformed, pal.background.gamma_multiply(0.6));
    }
    let naming = crate::state::axis_naming(m);
    value_labels::pick(ValueLabels::GlobalExtremes, &sides, false, tol)
        .into_iter()
        .map(|p| {
            let o = &objects[p.obj];
            let what = match o.object {
                Picked::Frame(f) => format!("frame {}, {}", m.frames.name_of(f), o.names[p.at]),
                Picked::Area(a) if o.names[p.at].is_empty() => format!("area {} (mesh)", m.areas.name_of(a)),
                Picked::Area(a) => format!("area {}, {}", m.areas.name_of(a), o.names[p.at]),
                Picked::Joint(j) => format!("joint {}", m.joints.name_of(j)),
            };
            Extreme { max: p.side == 0, value: format!("{} = {}", comp.label(naming), text(p.value)), object: o.object, place: what }
        })
        .collect()
}

/// Contour values at the corners of each mesh element, per meshed area.
pub(crate) type MeshValues = HashMap<AreaId, Vec<[f64; 4]>>;

/// Contour values of the shown areas as labelled objects: per area its
/// corner values (areas drawn whole) or its mesh element corners (meshed
/// areas), with their points.
pub(crate) struct ContourObjects {
    ids: Vec<AreaId>,
    values: Vec<Vec<f64>>,
    points: Vec<Vec<[f64; 3]>>,
}

impl ContourObjects {
    pub(crate) fn new(areas: &[AreaGeom], values: &[Option<Vec<f64>>], mesh: Option<(&keystone_solver::AnalysisMesh, &MeshValues)>) -> Self {
        let mut out = Self { ids: Vec::new(), values: Vec::new(), points: Vec::new() };
        for (a, v) in areas.iter().zip(values) {
            if let Some(v) = v {
                out.ids.push(a.id);
                out.values.push(v.clone());
                out.points.push(a.pts.clone());
            } else if let Some((ma, mv)) = mesh.and_then(|(m, mv)| Some((m.areas.get(&a.id)?, mv.get(&a.id)?))) {
                let (mut vals, mut pts) = (Vec::new(), Vec::new());
                for (e, ev) in mv.iter().enumerate() {
                    let ep = ma.element_points(e);
                    for (c, p) in ep.iter().enumerate() {
                        vals.push(ev[c]);
                        pts.push(*p);
                    }
                }
                out.ids.push(a.id);
                out.values.push(vals);
                out.points.push(pts);
            }
        }
        out
    }
}

/// Values on shell contours; returns the extremes for the legend.
#[allow(clippy::too_many_arguments)]
pub(crate) fn contour_labels(
    painter: &egui::Painter,
    state: &State,
    objects: &ContourObjects,
    comp: usize,
    project: &dyn Fn([f64; 3]) -> Option<Pos2>,
    pal: &Palette,
    placed: &mut Vec<Rect>,
) -> Vec<Extreme> {
    let u = state.units();
    let (q, unit) = resultant_unit(&u, comp);
    let peak = objects.values.iter().flatten().fold(0.0f64, |p, v| p.max(v.abs()));
    if peak <= 0.0 {
        return Vec::new();
    }
    let peak_d = u.to_display(q, peak);
    let text = |v: f64| format!("{} {unit}", crate::util::fmt_result(&u, u.to_display(q, v), peak_d, q));
    let sides: Vec<value_labels::Sides> = objects.values.iter().map(|v| [v.as_slice(), v.as_slice()]).collect();
    let tol = 1e-6 * peak;
    if state.display.show_values {
        let picks = value_labels::pick(state.display.value_labels.resolve(state.view), &sides, false, tol);
        let labels = picks
            .iter()
            .take(4000)
            .filter_map(|p| Some(value_labels::Label { pos: project(objects.points[p.obj][p.at])?, anchor: Align2::CENTER_CENTER, text: text(p.value) }));
        value_labels::place(painter, placed, labels, FontId::proportional(10.5), pal.text, pal.background.gamma_multiply(0.75));
    }
    let l = Quantity::Length;
    value_labels::pick(ValueLabels::GlobalExtremes, &sides, false, tol)
        .into_iter()
        .map(|p| {
            let id = objects.ids[p.obj];
            let pt = objects.points[p.obj][p.at];
            let f = |v: f64| u.format(l, v);
            Extreme {
                max: p.side == 0,
                value: format!("{} = {}", RESULTANT_LABELS[comp], text(p.value)),
                object: Picked::Area(id),
                place: format!("area {} at ({}, {}, {}) {}", state.model.areas.name_of(id), f(pt[0]), f(pt[1]), f(pt[2]), u.label(l)),
            }
        })
        .collect()
}

/// Draws the extremes rows (max first) from `top` down at the right of
/// `rect`; returns each row's rectangle and object for clicks.
pub(crate) fn draw_extremes(painter: &egui::Painter, rect: Rect, top: f32, title: Option<&str>, extremes: &[Extreme], pal: &Palette) -> Vec<(Rect, Picked)> {
    if extremes.is_empty() {
        return Vec::new();
    }
    let font = FontId::proportional(11.5);
    let mut rows: Vec<(Arc<egui::Galley>, Picked)> = Vec::new();
    let mut ordered: Vec<&Extreme> = extremes.iter().filter(|e| e.max).collect();
    ordered.extend(extremes.iter().filter(|e| !e.max));
    for e in ordered {
        let text = format!("{} {}  {}", if e.max { "max" } else { "min" }, e.value, e.place);
        rows.push((painter.layout_no_wrap(text, font.clone(), pal.text), e.object));
    }
    let title = title.map(|t| painter.layout_no_wrap(t.to_string(), FontId::proportional(12.0), pal.text));
    let width = rows.iter().map(|r| r.0.size().x).chain(title.iter().map(|t| t.size().x)).fold(0.0, f32::max) + 20.0;
    let row_h = 18.0;
    let height = rows.len() as f32 * row_h + title.as_ref().map_or(0.0, |_| 20.0) + 10.0;
    let panel = Rect::from_min_size(pos2(rect.right() - 12.0 - width, top), vec2(width, height));
    painter.rect(panel, 4.0, pal.background.gamma_multiply(0.92), Stroke::new(1.0, pal.grid), StrokeKind::Inside);
    let mut y = panel.top() + 5.0;
    if let Some(t) = title {
        painter.galley(pos2(panel.left() + 10.0, y), t, pal.text);
        y += 20.0;
    }
    let mut out = Vec::new();
    for (g, obj) in rows {
        let r = Rect::from_min_size(pos2(panel.left() + 4.0, y), vec2(width - 8.0, row_h));
        painter.galley(pos2(panel.left() + 10.0, y + (row_h - g.size().y) / 2.0), g, pal.text);
        out.push((r, obj));
        y += row_h;
    }
    out
}

/// One line of the Σ check for a case or combination (shown in the
/// reactions view and the results navigator).
pub(crate) fn balance_lines(u: &UnitSystem, b: &LoadBalance) -> (Vec<String>, BalanceStatus) {
    let q = Quantity::Force;
    let peak = b.loads.map_or(0.0, |l| l[..3].iter().fold(0.0f64, |m, v| m.max(v.abs()))).max(b.reactions[..3].iter().fold(0.0f64, |m, v| m.max(v.abs())));
    let pd = u.to_display(q, peak);
    let f = |v: f64| crate::util::fmt_result(u, u.to_display(q, v), pd, q);
    let unit = u.label(q);
    let mut lines = Vec::new();
    match b.loads {
        Some(l) => {
            lines.push(format!("Σ loads      FX {}  FY {}  FZ {} {unit}", f(l[0]), f(l[1]), f(l[2])));
            lines.push(format!("Σ reactions  FX {}  FY {}  FZ {} {unit}", f(b.reactions[0]), f(b.reactions[1]), f(b.reactions[2])));
            let d = b.difference.unwrap_or(0.0) * 100.0;
            let verdict = match b.status {
                BalanceStatus::Balanced => "in equilibrium (limit 0.1 %)".to_string(),
                _ => "exceeds 0.1 %".to_string(),
            };
            lines.push(format!("Difference {} %: {verdict}", keystone_core::units::fmt_fixed(d, 3)));
            if !b.note.is_empty() {
                lines.push(b.note.clone());
            }
        }
        None => {
            lines.push(format!("Σ reactions  FX {}  FY {}  FZ {} {unit}", f(b.reactions[0]), f(b.reactions[1]), f(b.reactions[2])));
            lines.push(format!("Σ loads = Σ reactions not checked: {}.", b.note));
        }
    }
    (lines, b.status)
}

/// The Σ loads = Σ reactions box at the bottom left of the reactions view.
pub(crate) fn draw_balance(painter: &egui::Painter, state: &State, rect: Rect, b: &LoadBalance, pal: &Palette) {
    let u = state.units();
    let (lines, status) = balance_lines(&u, b);
    let color = match status {
        BalanceStatus::Unbalanced => Color32::from_rgb(215, 40, 40),
        _ => pal.text,
    };
    let wrap = (rect.width() - 40.0).clamp(200.0, 720.0);
    let galleys: Vec<_> = lines
        .into_iter()
        .enumerate()
        .map(|(k, t)| painter.layout(t, if k < 2 { FontId::monospace(11.0) } else { FontId::proportional(11.5) }, if k >= 2 { color } else { pal.text }, wrap))
        .collect();
    let h: f32 = galleys.iter().map(|g| g.size().y + 2.0).sum();
    let w = galleys.iter().map(|g| g.size().x).fold(0.0, f32::max);
    let at = pos2(rect.left() + 10.0, rect.bottom() - h - 30.0);
    painter.rect(Rect::from_min_size(at, vec2(w, h)).expand(6.0), 4.0, pal.background.gamma_multiply(0.92), Stroke::new(1.0, if status == BalanceStatus::Unbalanced { color } else { pal.grid }), StrokeKind::Inside);
    let mut y = at.y;
    for g in galleys {
        let gh = g.size().y;
        painter.galley(pos2(at.x, y), g, pal.text);
        y += gh + 2.0;
    }
}

/// Selects `object` alone (a click on an extreme).
pub(crate) fn select_extreme(state: &mut State, object: Picked) {
    let mut sel = keystone_session::Selection::default();
    let name = match object {
        Picked::Joint(j) => {
            sel.joints.insert(j);
            format!("joint {}", state.model.joints.name_of(j))
        }
        Picked::Frame(f) => {
            sel.frames.insert(f);
            format!("frame {}", state.model.frames.name_of(f))
        }
        Picked::Area(a) => {
            sel.areas.insert(a);
            format!("area {}", state.model.areas.name_of(a))
        }
    };
    state.selection = sel;
    state.status = format!("Selected {name} (extreme value)");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::DeformComponent;

    /// Texts painted by the model window for the state's result view (no GPU:
    /// the wireframe path).
    fn painted(state: &mut State) -> Vec<String> {
        let ctx = egui::Context::default();
        let mut vp = Viewport::default();
        let mut texts = Vec::new();
        let input = || egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1400.0, 900.0))), ..Default::default() };
        // Two frames: the first fits the camera.
        for _ in 0..2 {
            let mut out = ctx.run_ui(input(), |ui| {
                let area = ui.max_rect();
                show(ui, state, &mut vp, None, 0, area, true);
            });
            // No renderer: the font atlas updates are dropped on purpose.
            out.textures_delta.clear();
            texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect();
        }
        texts
    }

    fn analysed() -> State {
        let mut s = State::new(templates::slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2));
        let r = keystone_solver::analyze(&s.model).unwrap();
        s.session.set_results(Arc::new(r));
        s
    }

    #[test]
    fn value_labels_follow_the_label_mode_with_units() {
        let mut s = analysed();
        let src = ResultSource::Case(s.model.cases.first_id().unwrap());
        s.result_view = ResultView::Forces(src, 5);
        let unit = format!(" {}", s.units().label(Quantity::Moment));
        let count = |s: &mut State| painted(s).iter().filter(|t| t.ends_with(&unit) && !t.starts_with("max ") && !t.starts_with("min ")).count();
        s.display.value_labels = ValueLabels::GlobalExtremes;
        let global = count(&mut s);
        s.display.value_labels = ValueLabels::ObjectExtremes;
        let object = count(&mut s);
        s.display.value_labels = ValueLabels::All;
        let all = count(&mut s);
        assert!((1..=2).contains(&global), "global extremes: {global} labels");
        assert!(object > global && all >= object, "{global} {object} {all}");
        s.display.show_values = false;
        assert_eq!(count(&mut s), 0, "values off: no labels on the diagrams");
        // The extremes panel names the frame and position.
        let texts = painted(&mut s);
        assert!(texts.iter().any(|t| t.starts_with("max ") && t.contains("frame ")), "{texts:?}");
    }

    #[test]
    fn reactions_show_the_sum_of_loads_line() {
        let mut s = analysed();
        let src = ResultSource::Case(s.model.cases.first_id().unwrap());
        s.result_view = ResultView::Reactions(src);
        let texts = painted(&mut s);
        assert!(texts.iter().any(|t| t.starts_with("Σ loads")), "{texts:?}");
        assert!(texts.iter().any(|t| t.starts_with("Difference") && t.contains("in equilibrium")), "{texts:?}");
        // Deformations and contours write their extremes too.
        s.result_view = ResultView::Deformed(src);
        s.display.deform_component = DeformComponent::Z;
        let texts = painted(&mut s);
        assert!(texts.iter().any(|t| t.starts_with("min uz") || t.starts_with("min UZ")), "{texts:?}");
        s.result_view = ResultView::AreaForces(src, 3);
        s.display.smooth_contours = false;
        let texts = painted(&mut s);
        assert!(texts.iter().any(|t| t.starts_with("max M11") && t.contains("area ")), "{texts:?}");
    }
}
