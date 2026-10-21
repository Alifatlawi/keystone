//! Result values at the pointer and pinned probes (docs/research/results-run-ux.md).
//!
//! While results are shown, the value under the pointer is written beside
//! it at once (no tooltip delay): the member force at the pointer's position
//! along the member, the contour value at that point of a shell, the
//! displacement or reaction of a joint. A click (with "Pin values on click"
//! on) or the P key pins the place as a numbered probe; probes keep their
//! place, not their value, so they show the value of whatever result is
//! displayed (switch from M3 to V2 and every probe follows).

use super::*;
use crate::state::State;
use keystone_solver::AnalysisMesh;

/// Where a probe reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProbeTarget {
    /// A frame at distance `x` from its joint i.
    Frame { frame: FrameId, x: f64 },
    Joint(JointId),
    /// A point of an area (on its plane).
    Area { area: AreaId, point: [f64; 3] },
}

/// A pinned probe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Probe {
    /// Its number on screen (1, 2, …; not reused after a removal).
    pub number: u32,
    pub target: ProbeTarget,
}

/// The member diagram window (Display › Member diagrams…).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiagramWindow {
    pub frame: FrameId,
    /// The position read (locked by a click or typed), `None`: the pointer's.
    pub x: Option<f64>,
    /// The result source shown (`None`: the one of the model windows).
    pub source: Option<ResultSource>,
}

/// Hover readout, pinned probes and the member diagram window.
#[derive(Debug, Clone, PartialEq)]
pub struct Probes {
    /// The value under the pointer is written beside it.
    pub hover: bool,
    /// A click on a result pins a probe instead of selecting.
    pub pin_on_click: bool,
    pub pinned: Vec<Probe>,
    next: u32,
    pub diagram: Option<DiagramWindow>,
}

impl Default for Probes {
    fn default() -> Self {
        Self { hover: true, pin_on_click: false, pinned: Vec::new(), next: 1, diagram: None }
    }
}

impl Probes {
    /// Pins `target` (a second pin on the same place is ignored); returns its number.
    pub fn pin(&mut self, target: ProbeTarget) -> u32 {
        if let Some(p) = self.pinned.iter().find(|p| p.target == target) {
            return p.number;
        }
        let number = self.next;
        self.next += 1;
        self.pinned.push(Probe { number, target });
        number
    }

    pub fn remove(&mut self, number: u32) {
        self.pinned.retain(|p| p.number != number);
    }

    /// Removes every probe; numbering starts again at 1.
    pub fn clear(&mut self) {
        self.pinned.clear();
        self.next = 1;
    }

    /// Drops probes on objects that no longer exist.
    pub fn retain_existing(&mut self, model: &Model) {
        self.pinned.retain(|p| match p.target {
            ProbeTarget::Frame { frame, .. } => model.frames.contains(frame),
            ProbeTarget::Joint(j) => model.joints.contains(j),
            ProbeTarget::Area { area, .. } => model.areas.contains(area),
        });
        if self.diagram.is_some_and(|d| !model.frames.contains(d.frame)) {
            self.diagram = None;
        }
    }
}

/// What a probe shows: the quantity's lines, where it reads, and the model
/// point to mark.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub lines: Vec<String>,
    pub place: String,
    pub point: [f64; 3],
}

/// The analysis mesh and its contour values per element corner.
pub(crate) type MeshValues<'a> = (&'a AnalysisMesh, &'a HashMap<AreaId, Vec<[f64; 4]>>);

/// The contour values on screen (as drawn), for area readings.
pub(crate) struct Shown<'a> {
    pub(crate) areas: &'a [AreaGeom],
    pub(crate) contour: Option<&'a [Option<Vec<f64>>]>,
    pub(crate) mesh: Option<MeshValues<'a>>,
}

/// Linear interpolation of `value(k)` over `stations` at `x` (clamped to the ends).
pub fn value_at(stations: &[f64], value: impl Fn(usize) -> f64, x: f64) -> f64 {
    let n = stations.len();
    if n == 0 {
        return 0.0;
    }
    if x <= stations[0] || n == 1 {
        return value(0);
    }
    for k in 1..n {
        if x <= stations[k] {
            let (a, b) = (stations[k - 1], stations[k]);
            let t = if b > a { (x - a) / (b - a) } else { 1.0 };
            return value(k - 1) + (value(k) - value(k - 1)) * t;
        }
    }
    value(n - 1)
}

/// The distance along a polyline (points `pts` at distances `xs`) of the
/// point nearest to `p`, and that point's screen distance from `p`.
pub(crate) fn nearest_on_polyline(pts: &[Pos2], xs: &[f64], p: Pos2) -> Option<(f64, f32)> {
    let mut best: Option<(f64, f32)> = None;
    for k in 1..pts.len() {
        let (a, b) = (pts[k - 1], pts[k]);
        let ab = b - a;
        let len2 = ab.length_sq();
        let t = if len2 > 0.0 { ((p - a).dot(ab) / len2).clamp(0.0, 1.0) } else { 0.0 };
        let d = (a + ab * t).distance(p);
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((xs[k - 1] + (xs[k] - xs[k - 1]) * t as f64, d));
        }
    }
    best
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: [f64; 3]) -> Option<[f64; 3]> {
    let l = dot(a, a).sqrt();
    (l > 1e-12).then(|| [a[0] / l, a[1] / l, a[2] / l])
}

/// Plane (origin, unit normal) of a polygon from its first three corners.
fn plane_of(pts: &[[f64; 3]]) -> Option<([f64; 3], [f64; 3])> {
    if pts.len() < 3 {
        return None;
    }
    let n = unit(cross(sub(pts[1], pts[0]), sub(pts[pts.len() - 1], pts[0])))?;
    Some((pts[0], n))
}

/// Weights of the corners of a triangle or quad (corner order as the
/// contours interpolate: bilinear for quads) at point `p`, or `None` when
/// `p` is outside. `p` is projected on the polygon's plane first.
pub fn corner_weights(pts: &[[f64; 3]], p: [f64; 3]) -> Option<Vec<f64>> {
    let (o, n) = plane_of(pts)?;
    let u = unit(sub(pts[1], pts[0]))?;
    let v = cross(n, u);
    let to2 = |q: [f64; 3]| {
        let d = sub(q, o);
        [dot(d, u), dot(d, v)]
    };
    let q: Vec<[f64; 2]> = pts.iter().map(|&c| to2(c)).collect();
    let p = to2(p);
    let size = q.iter().fold(0.0f64, |m, c| m.max(c[0].abs()).max(c[1].abs())).max(1e-12);
    let tol = 1e-6;
    match q.len() {
        3 => {
            let det = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]);
            if det.abs() < 1e-12 * size * size {
                return None;
            }
            let l1 = ((p[0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (p[1] - q[0][1])) / det;
            let l2 = ((q[1][0] - q[0][0]) * (p[1] - q[0][1]) - (p[0] - q[0][0]) * (q[1][1] - q[0][1])) / det;
            let l0 = 1.0 - l1 - l2;
            [l0, l1, l2].iter().all(|&l| l >= -tol).then(|| vec![l0, l1, l2])
        }
        4 => {
            // Newton on x(s, t) = Σ Nk(s, t) qk, Nk = (1−s)(1−t), s(1−t), st, (1−s)t.
            let (mut s, mut t) = (0.5, 0.5);
            for _ in 0..20 {
                let w = [(1.0 - s) * (1.0 - t), s * (1.0 - t), s * t, (1.0 - s) * t];
                let ds = [-(1.0 - t), 1.0 - t, t, -t];
                let dt = [-(1.0 - s), -s, s, 1.0 - s];
                let mut f = [-p[0], -p[1]];
                let (mut a, mut b, mut c, mut d) = (0.0, 0.0, 0.0, 0.0);
                for k in 0..4 {
                    f[0] += w[k] * q[k][0];
                    f[1] += w[k] * q[k][1];
                    a += ds[k] * q[k][0];
                    b += dt[k] * q[k][0];
                    c += ds[k] * q[k][1];
                    d += dt[k] * q[k][1];
                }
                let det = a * d - b * c;
                if det.abs() < 1e-14 * size * size {
                    return None;
                }
                let (es, et) = ((d * f[0] - b * f[1]) / det, (-c * f[0] + a * f[1]) / det);
                s -= es;
                t -= et;
                if es.abs() + et.abs() < 1e-12 {
                    break;
                }
            }
            ((-tol..=1.0 + tol).contains(&s) && (-tol..=1.0 + tol).contains(&t)).then(|| vec![(1.0 - s) * (1.0 - t), s * (1.0 - t), s * t, (1.0 - s) * t])
        }
        _ => None,
    }
}

/// Where the pointer ray meets the plane of the polygon `pts`.
pub(crate) fn ray_on_plane(ray: &crate::viewport::camera::Ray, pts: &[[f64; 3]]) -> Option<[f64; 3]> {
    let (o, n) = plane_of(pts)?;
    let (ro, rd) = (ray.origin.to_array(), ray.dir.to_array());
    let den = dot(rd, n);
    if den.abs() < 1e-9 {
        return None;
    }
    let t = dot(sub(o, ro), n) / den;
    Some(add(ro, rd, t))
}

/// The result source of a result view (`None`: no static results shown).
fn source_of(view: ResultView) -> Option<ResultSource> {
    match view {
        ResultView::Deformed(s) | ResultView::Forces(s, _) | ResultView::Reactions(s) | ResultView::AreaForces(s, _) => Some(s),
        ResultView::None | ResultView::Mode(..) => None,
    }
}

/// A value of `q` (SI) in display units, rounded against `peak` (SI), without the unit.
fn fmt(state: &State, q: Quantity, v: f64, peak: f64) -> String {
    let u = state.units();
    crate::util::fmt_result(&u, u.to_display(q, v), u.to_display(q, peak).abs(), q)
}

fn length(state: &State, x: f64) -> String {
    let u = state.units();
    format!("{} {}", u.format(Quantity::Length, x), u.label(Quantity::Length))
}

/// The place a frame probe reads, "frame B12, x = 2.35 m (0.47 L)".
pub(crate) fn frame_place(state: &State, frame: FrameId, x: f64) -> String {
    let len = state.model.frame_length(frame);
    let rel = if len > 0.0 { format!(" ({:.2} L)", x / len) } else { String::new() };
    format!("{} {}, x = {}{rel}", crate::terms::object(&state.model, "Frame").to_lowercase(), state.model.frames.name_of(frame), length(state, x))
}

/// The value of the shown result at `target`; `frames` and `shown` are the
/// geometry and contour values the window draws.
pub(crate) fn read(state: &State, frames: &[FrameGeom], shown: &Shown<'_>, target: ProbeTarget) -> Option<Reading> {
    let res = state.results.as_ref()?;
    let src = source_of(state.result_view)?;
    let (max, min) = res.envelope(src)?;
    let envelope = !std::ptr::eq(max, min);
    let m = &state.model;
    let u = state.units();
    match (state.result_view, target) {
        (ResultView::Forces(_, comp), ProbeTarget::Frame { frame, x }) => {
            let (a, b) = (max.frames.get(&frame)?, min.frames.get(&frame)?);
            let q = if comp < 3 { Quantity::Force } else { Quantity::Moment };
            let peak = a.forces.iter().chain(&b.forces).fold(0.0f64, |p, v| p.max(v[comp].abs()));
            let hi = value_at(&a.stations, |k| a.forces[k][comp], x);
            let lo = value_at(&b.stations, |k| b.forces[k][comp], x);
            let name = force_name(m, comp);
            let line = if envelope {
                format!("{name} max {} / min {} {}", fmt(state, q, hi, peak), fmt(state, q, lo, peak), u.label(q))
            } else {
                format!("{name} = {} {}", fmt(state, q, hi, peak), u.label(q))
            };
            Some(Reading { lines: vec![line], place: frame_place(state, frame, x), point: point_on(frames, m, frame, x) })
        }
        (ResultView::Deformed(_), ProbeTarget::Frame { frame, x }) => {
            let a = max.frames.get(&frame)?;
            let d: [f64; 3] = std::array::from_fn(|i| value_at(&a.stations, |k| a.deflections[k][i], x));
            Some(Reading { lines: displacement_lines(state, d), place: frame_place(state, frame, x), point: point_on(frames, m, frame, x) })
        }
        (ResultView::Deformed(_), ProbeTarget::Joint(j)) => {
            let d = max.displacements.get(&j)?;
            Some(Reading { lines: displacement_lines(state, [d[0], d[1], d[2]]), place: format!("joint {}", m.joints.name_of(j)), point: m.joints.get(j)?.position })
        }
        (ResultView::Reactions(_), ProbeTarget::Joint(j)) => {
            let joint = m.joints.get(j)?;
            let r = max.reactions.get(&j)?;
            let local = state.display.reactions_local;
            let r = if local { joint.to_local6(r) } else { *r };
            let names = if local { ["F1", "F2", "F3", "M1", "M2", "M3"] } else { ["FX", "FY", "FZ", "MX", "MY", "MZ"] };
            let fpeak = r[..3].iter().fold(0.0f64, |p, v| p.max(v.abs()));
            let mpeak = r[3..].iter().fold(0.0f64, |p, v| p.max(v.abs()));
            let f = |k: usize| fmt(state, if k < 3 { Quantity::Force } else { Quantity::Moment }, r[k], if k < 3 { fpeak } else { mpeak });
            let lines = vec![
                format!("{}={} {}={} {}={} {}", names[0], f(0), names[1], f(1), names[2], f(2), u.label(Quantity::Force)),
                format!("{}={} {}={} {}={} {}", names[3], f(3), names[4], f(4), names[5], f(5), u.label(Quantity::Moment)),
            ];
            Some(Reading { lines, place: format!("support {}", m.joints.name_of(j)), point: joint.position })
        }
        (ResultView::AreaForces(_, comp), ProbeTarget::Area { area, point }) => {
            let v = area_value(shown, area, point)?;
            let (q, unit) = resultant_unit(&u, comp);
            let peak = shown.contour.into_iter().flatten().flatten().flatten().fold(v.abs(), |p, x| p.max(x.abs()));
            let line = format!("{} = {} {unit}{}", RESULTANT_LABELS[comp], fmt(state, q, v, peak), if envelope { " (max)" } else { "" });
            Some(Reading { lines: vec![line], place: format!("area {}", m.areas.name_of(area)), point })
        }
        _ => None,
    }
}

/// The model point at `x` along `frame` (along its segments when it is drawn curved).
fn point_on(frames: &[FrameGeom], m: &Model, frame: FrameId, x: f64) -> [f64; 3] {
    match frames.iter().find(|f| f.id == frame) {
        Some(f) => f.point_at(x),
        None => {
            let (a, b) = m.frame_endpoints(frame);
            lerp(a, b, x / m.frame_length(frame).max(1e-12))
        }
    }
}

/// "|u| = 12.3 mm" and the three components in the project's names.
fn displacement_lines(state: &State, d: [f64; 3]) -> Vec<String> {
    let u = state.units();
    let q = Quantity::Displacement;
    let total = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let names = crate::terms::global_dofs(&state.model);
    let naming = axis_naming(&state.model);
    vec![
        format!("{} = {} {}", DeformComponent::Total.label(naming), fmt(state, q, total, total), u.label(q)),
        format!("{}={} {}={} {}={} {}", names[0], fmt(state, q, d[0], total), names[1], fmt(state, q, d[1], total), names[2], fmt(state, q, d[2], total), u.label(q)),
    ]
}

/// The contour value of `area` at `point`, as drawn (mesh elements of a
/// meshed area, the area's corner values otherwise).
fn area_value(shown: &Shown<'_>, area: AreaId, point: [f64; 3]) -> Option<f64> {
    if let Some((mesh, values)) = shown.mesh {
        if let (Some(ma), Some(v)) = (mesh.areas.get(&area), values.get(&area)) {
            return (0..ma.elements.len()).find_map(|e| {
                let pts = ma.element_points(e);
                let w = corner_weights(&pts, point)?;
                Some(w.iter().zip(&v[e]).map(|(w, x)| w * x).sum())
            });
        }
    }
    let k = shown.areas.iter().position(|a| a.id == area)?;
    let vals = shown.contour?.get(k)?.as_ref()?;
    let pts = &shown.areas[k].pts;
    if pts.len() > 4 {
        // Polygon areas: the mean of the corners.
        return Some(vals.iter().sum::<f64>() / vals.len().max(1) as f64);
    }
    let w = corner_weights(pts, point)?;
    Some(w.iter().zip(vals).map(|(w, x)| w * x).sum())
}

/// The probe target under the pointer at `hover` (joint, frame or area as
/// picked), for the result view shown.
#[allow(clippy::too_many_arguments)]
pub(crate) fn target_at(
    state: &State,
    frames: &[FrameGeom],
    areas: &[AreaGeom],
    ray: &crate::viewport::camera::Ray,
    project: &dyn Fn([f64; 3]) -> Pos2,
    hover: Pos2,
    picked: (Option<JointId>, Option<FrameId>, Option<AreaId>),
) -> Option<ProbeTarget> {
    let (joint, frame, area) = picked;
    match state.result_view {
        ResultView::Forces(..) | ResultView::Deformed(_) if frame.is_some() && joint.is_none() => {
            let f = frames.iter().find(|f| Some(f.id) == frame)?;
            let len = f.length();
            let n = if f.curve.is_some() { 96 } else { 1 };
            let xs: Vec<f64> = (0..=n).map(|k| len * k as f64 / n as f64).collect();
            let pts: Vec<Pos2> = xs.iter().map(|&x| project(f.point_at(x))).collect();
            let (x, _) = nearest_on_polyline(&pts, &xs, hover)?;
            Some(ProbeTarget::Frame { frame: f.id, x })
        }
        ResultView::Deformed(_) | ResultView::Reactions(_) => joint.map(ProbeTarget::Joint),
        ResultView::AreaForces(..) if joint.is_none() && frame.is_none() => {
            let a = areas.iter().find(|a| Some(a.id) == area)?;
            let point = ray_on_plane(ray, &a.pts)?;
            Some(ProbeTarget::Area { area: a.id, point })
        }
        _ => None,
    }
}

/// A probe's label: a framed box of lines at `at` (its top left corner moved
/// so the box stays in `view`).
pub(crate) fn draw_label(painter: &egui::Painter, view: Rect, at: Pos2, lines: &[String], pal: &Palette, accent: Color32) -> Rect {
    let font = FontId::proportional(12.0);
    let galleys: Vec<_> = lines.iter().map(|l| painter.layout_no_wrap(l.clone(), font.clone(), pal.text)).collect();
    let w = galleys.iter().map(|g| g.size().x).fold(0.0, f32::max) + 12.0;
    let h = galleys.iter().map(|g| g.size().y).sum::<f32>() + 8.0;
    let mut min = at;
    if min.x + w > view.right() - 4.0 {
        min.x = (at.x - w - 24.0).max(view.left() + 4.0);
    }
    if min.y + h > view.bottom() - 4.0 {
        min.y = view.bottom() - 4.0 - h;
    }
    min.y = min.y.max(view.top() + 4.0);
    let r = Rect::from_min_size(min, vec2(w, h));
    painter.rect(r, 3.0, pal.background.gamma_multiply(0.94), Stroke::new(1.0, accent), StrokeKind::Inside);
    let mut y = r.top() + 4.0;
    for g in galleys {
        let gh = g.size().y;
        painter.galley(pos2(r.left() + 6.0, y), g, pal.text);
        y += gh;
    }
    r
}

/// Colour of probe markers (the accent of the model windows, not a result colour).
pub(crate) fn marker_colour(pal: &Palette) -> Color32 {
    pal.grid_text
}

/// Draws the pinned probes that read a value in the result shown.
pub(crate) fn draw_pinned(painter: &egui::Painter, state: &State, frames: &[FrameGeom], shown: &Shown<'_>, view: Rect, project: &dyn Fn([f64; 3]) -> Option<Pos2>, pal: &Palette) {
    let colour = marker_colour(pal);
    for p in &state.probes.pinned {
        let Some(r) = read(state, frames, shown, p.target) else { continue };
        let Some(at) = project(r.point) else { continue };
        if !view.contains(at) {
            continue;
        }
        painter.circle_filled(at, 4.0, colour);
        painter.circle_stroke(at, 6.5, Stroke::new(1.5, colour));
        let mut lines = vec![format!("{}  {}", p.number, r.lines[0])];
        lines.extend(r.lines[1..].iter().cloned());
        let tip = at + vec2(10.0, -26.0);
        let rect = draw_label(painter, view, tip, &lines, pal, colour);
        painter.line_segment([at, rect.left_bottom()], Stroke::new(1.0, colour.gamma_multiply(0.7)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolation_along_stations() {
        let st = [0.0, 1.0, 1.0, 3.0];
        let v = [0.0, 10.0, 4.0, 0.0];
        assert_eq!(value_at(&st, |k| v[k], -1.0), 0.0);
        assert_eq!(value_at(&st, |k| v[k], 0.5), 5.0);
        // At a jump (two stations at x = 1) the value from the left.
        assert_eq!(value_at(&st, |k| v[k], 1.0), 10.0);
        assert_eq!(value_at(&st, |k| v[k], 2.0), 2.0);
        assert_eq!(value_at(&st, |k| v[k], 9.0), 0.0);
        assert_eq!(value_at(&[], |_| 1.0, 0.0), 0.0);
    }

    #[test]
    fn nearest_point_on_a_member() {
        let pts = [pos2(0.0, 0.0), pos2(100.0, 0.0)];
        let (x, d) = nearest_on_polyline(&pts, &[0.0, 6.0], pos2(25.0, 7.0)).unwrap();
        assert!((x - 1.5).abs() < 1e-6 && (d - 7.0).abs() < 1e-4);
        let (x, _) = nearest_on_polyline(&pts, &[0.0, 6.0], pos2(-30.0, 0.0)).unwrap();
        assert_eq!(x, 0.0);
    }

    #[test]
    fn weights_inside_triangles_and_quads() {
        let quad = [[0.0, 0.0, 3.0], [4.0, 0.0, 3.0], [4.0, 2.0, 3.0], [0.0, 2.0, 3.0]];
        let w = corner_weights(&quad, [1.0, 0.5, 3.0]).unwrap();
        let expect = [0.75 * 0.75, 0.25 * 0.75, 0.25 * 0.25, 0.75 * 0.25];
        for (a, b) in w.iter().zip(expect) {
            assert!((a - b).abs() < 1e-9, "{w:?}");
        }
        // A point above the plane reads on the plane; outside: none.
        assert!(corner_weights(&quad, [1.0, 0.5, 9.0]).is_some());
        assert!(corner_weights(&quad, [5.0, 0.5, 3.0]).is_none());
        // A skewed quad: the weights reproduce the point.
        let skew = [[0.0, 0.0, 0.0], [5.0, 1.0, 0.0], [6.0, 4.0, 0.0], [1.0, 3.0, 0.0]];
        let p = [3.0, 2.0, 0.0];
        let w = corner_weights(&skew, p).unwrap();
        for i in 0..2 {
            let x: f64 = w.iter().zip(&skew).map(|(w, c)| w * c[i]).sum();
            assert!((x - p[i]).abs() < 1e-9);
        }
        let tri = [[0.0, 0.0, 0.0], [0.0, 3.0, 0.0], [0.0, 0.0, 3.0]];
        let w = corner_weights(&tri, [0.0, 1.0, 1.0]).unwrap();
        assert!((w[0] - 1.0 / 3.0).abs() < 1e-9 && (w[1] - 1.0 / 3.0).abs() < 1e-9);
        assert!(corner_weights(&tri, [0.0, 3.0, 3.0]).is_none());
    }

    #[test]
    fn pins_are_numbered_and_kept_once() {
        let mut p = Probes::default();
        let a = ProbeTarget::Joint(JointId(1));
        assert_eq!(p.pin(a), 1);
        assert_eq!(p.pin(ProbeTarget::Joint(JointId(2))), 2);
        assert_eq!(p.pin(a), 1, "the same place is pinned once");
        p.remove(1);
        assert_eq!(p.pin(ProbeTarget::Joint(JointId(3))), 3, "numbers are not reused");
        p.clear();
        assert_eq!(p.pin(a), 1);
    }
}
