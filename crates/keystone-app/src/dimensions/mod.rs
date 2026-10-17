//! Dimension objects (Draw › Dimension) and the measure tool (Tools › Measure).
//!
//! Dimensions follow RFEM 6's guide objects: linear (true length, or the
//! projection on X, Y or Z: "horizontal" and "vertical" in the view),
//! angular (three points), radius (centre and a point) and level marks
//! (the elevation of a point). Their points are joints where a joint was
//! picked, so they follow the model when joints move, or fixed points
//! otherwise. They are saved in the model file's workspace section and are
//! not undo steps (like guide lines).
//!
//! The measure tool ([`measure`]) gives distances with ΔX/ΔY/ΔZ, the angle
//! between three points and the area of a picked polygon; nothing is saved.

pub mod measure;

use crate::drawing::Picking;
use crate::state::State;
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, vec2};
use glam::DVec3;
use keystone_core::{JointId, Model, Quantity, UnitSystem};
pub use measure::{MeasureKind, Measurement};
use serde::{Deserialize, Serialize};

/// A point of a dimension: a joint (follows it) or a fixed position.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DimPoint {
    Joint(JointId),
    At([f64; 3]),
}

impl DimPoint {
    /// The joint at `p` if there is one, else the point itself.
    pub fn at(model: &Model, p: [f64; 3]) -> Self {
        match model.joint_at(p, model.merge_tolerance()) {
            Some(j) => Self::Joint(j),
            None => Self::At(p),
        }
    }

    /// Where the point is now (`None`: its joint was deleted).
    pub fn position(&self, model: &Model) -> Option<[f64; 3]> {
        match self {
            Self::Joint(j) => model.joints.get(*j).map(|j| j.position),
            Self::At(p) => Some(*p),
        }
    }

    /// "Joint 12" or "(1.000, 2.000, 3.000)".
    pub fn label(&self, model: &Model, units: &UnitSystem) -> String {
        match self {
            Self::Joint(j) => model.joints.get(*j).map_or_else(|| "deleted joint".to_string(), |j| format!("Joint {}", j.name)),
            Self::At(p) => {
                let f = |v: f64| units.format(Quantity::Length, v);
                format!("({}, {}, {})", f(p[0]), f(p[1]), f(p[2]))
            }
        }
    }
}

/// What a linear dimension measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Along {
    /// The true distance.
    Aligned,
    X,
    Y,
    Z,
}

impl Along {
    pub const ALL: [Along; 4] = [Self::Aligned, Self::X, Self::Y, Self::Z];

    pub fn label(self) -> &'static str {
        match self {
            Self::Aligned => "true length",
            Self::X => "along X",
            Self::Y => "along Y",
            Self::Z => "along Z",
        }
    }

    fn axis(self) -> Option<DVec3> {
        match self {
            Self::Aligned => None,
            Self::X => Some(DVec3::X),
            Self::Y => Some(DVec3::Y),
            Self::Z => Some(DVec3::Z),
        }
    }
}

/// A dimension object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Dimension {
    /// Distance from `a` to `b`; the dimension line lies `offset` (m) to the
    /// side of `a`, the side being `normal × direction` (the normal of the
    /// view it was drawn in).
    Linear { a: DimPoint, b: DimPoint, along: Along, offset: f64, normal: [f64; 3] },
    /// Angle at `vertex` between the arms to `a` and `b`.
    Angular { a: DimPoint, vertex: DimPoint, b: DimPoint },
    /// Distance from `centre` to `point`.
    Radius { centre: DimPoint, point: DimPoint },
    /// Elevation (Z) of `point`.
    Level { point: DimPoint },
}

/// What a dimension looks like, in model coordinates.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DimGeom {
    pub segs: Vec<[[f64; 3]; 2]>,
    /// Points that get an architectural tick (a short slash).
    pub ticks: Vec<[f64; 3]>,
    pub text: String,
    pub text_at: [f64; 3],
    /// Direction the text runs along (`None`: horizontal on screen).
    pub text_along: Option<[f64; 3]>,
    /// Level mark (a triangle) at this point.
    pub mark: Option<[f64; 3]>,
}

fn v3(p: [f64; 3]) -> DVec3 {
    DVec3::from_array(p)
}

/// The side direction of a linear dimension: in the plane with normal `n`, perpendicular to `dir`.
fn side_of(dir: DVec3, n: DVec3) -> DVec3 {
    n.cross(dir).try_normalize().unwrap_or_else(|| {
        let other = if dir.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
        dir.cross(other).normalize()
    })
}

impl Dimension {
    pub fn kind_label(&self) -> &'static str {
        match self {
            Self::Linear { along: Along::Aligned, .. } => "Linear",
            Self::Linear { .. } => "Linear (projected)",
            Self::Angular { .. } => "Angular",
            Self::Radius { .. } => "Radius",
            Self::Level { .. } => "Level",
        }
    }

    pub fn points(&self) -> Vec<DimPoint> {
        match *self {
            Self::Linear { a, b, .. } => vec![a, b],
            Self::Angular { a, vertex, b } => vec![a, vertex, b],
            Self::Radius { centre, point } => vec![centre, point],
            Self::Level { point } => vec![point],
        }
    }

    fn positions(&self, model: &Model) -> Option<Vec<DVec3>> {
        self.points().iter().map(|p| p.position(model).map(v3)).collect()
    }

    /// The measured value: a length in m, an angle in degrees or an elevation in m
    /// (`None` when a joint of it was deleted or the angle is undefined).
    pub fn value(&self, model: &Model) -> Option<f64> {
        let p = self.positions(model)?;
        match self {
            Self::Linear { along, .. } => {
                let d = p[1] - p[0];
                Some(along.axis().map_or(d.length(), |e| d.dot(e).abs()))
            }
            Self::Angular { .. } => measure::angle_deg(p[0].to_array(), p[1].to_array(), p[2].to_array()),
            Self::Radius { .. } => Some(p[0].distance(p[1])),
            Self::Level { .. } => Some(p[0].z),
        }
    }

    /// The value as shown: "6.000", "45.00°", "R 3.000", "+3.500".
    pub fn value_text(&self, model: &Model, units: &UnitSystem) -> String {
        let Some(v) = self.value(model) else { return "–".into() };
        let len = |v: f64| units.format(Quantity::Length, v);
        match self {
            Self::Linear { .. } => len(v),
            Self::Angular { .. } => format!("{}°", keystone_core::units::fmt_fixed(v, 2)),
            Self::Radius { .. } => format!("R {}", len(v)),
            Self::Level { .. } => format!("{}{}", if v > 0.0 { "+" } else if v < 0.0 { "" } else { "±" }, len(v)),
        }
    }

    /// The lines, ticks and text of the dimension (`None` when a joint of it was deleted).
    pub fn geometry(&self, model: &Model, units: &UnitSystem) -> Option<DimGeom> {
        let p = self.positions(model)?;
        let text = self.value_text(model, units);
        let mut g = DimGeom { text, ..Default::default() };
        match self {
            Self::Linear { along, offset, normal, .. } => {
                let (a, b) = (p[0], p[1]);
                let d = b - a;
                let dir = match along.axis() {
                    Some(e) => {
                        if d.dot(e) < 0.0 { -e } else { e }
                    }
                    None => d.try_normalize()?,
                };
                let side = side_of(dir, v3(*normal));
                let l1 = a + side * *offset;
                let l2 = l1 + dir * d.dot(dir);
                g.segs.push([a.to_array(), l1.to_array()]);
                g.segs.push([b.to_array(), l2.to_array()]);
                g.segs.push([l1.to_array(), l2.to_array()]);
                g.ticks = vec![l1.to_array(), l2.to_array()];
                g.text_at = ((l1 + l2) / 2.0).to_array();
                g.text_along = Some(dir.to_array());
            }
            Self::Angular { .. } => {
                let (a, v, b) = (p[0], p[1], p[2]);
                let (u, w0) = ((a - v).try_normalize()?, (b - v).try_normalize()?);
                let theta = u.dot(w0).clamp(-1.0, 1.0).acos();
                let w = (w0 - u * u.dot(w0)).try_normalize()?;
                let r = 0.35 * (a - v).length().min((b - v).length());
                let n = ((theta.to_degrees() / 5.0).ceil() as usize).max(2);
                let arc: Vec<DVec3> = (0..=n).map(|k| {
                    let t = theta * k as f64 / n as f64;
                    v + (u * t.cos() + w * t.sin()) * r
                }).collect();
                for s in arc.windows(2) {
                    g.segs.push([s[0].to_array(), s[1].to_array()]);
                }
                g.segs.push([v.to_array(), (v + u * r * 1.15).to_array()]);
                g.segs.push([v.to_array(), (v + w0 * r * 1.15).to_array()]);
                let m = theta / 2.0;
                g.text_at = (v + (u * m.cos() + w * m.sin()) * r * 1.3).to_array();
            }
            Self::Radius { .. } => {
                let (c, q) = (p[0], p[1]);
                g.segs.push([c.to_array(), q.to_array()]);
                g.ticks = vec![q.to_array()];
                g.text_at = ((c + q) / 2.0).to_array();
                g.text_along = (q - c).try_normalize().map(|d| d.to_array());
            }
            Self::Level { .. } => {
                g.mark = Some(p[0].to_array());
                g.text_at = p[0].to_array();
            }
        }
        Some(g)
    }

    /// All its points exist (no joint of it was deleted).
    pub fn is_valid(&self, model: &Model) -> bool {
        self.positions(model).is_some()
    }
}

/// The dimensions of the model.
#[derive(Debug, Clone, PartialEq)]
pub struct Dimensions {
    items: Vec<Dimension>,
    /// Draw them (View; not saved).
    pub show: bool,
    rev: u64,
}

impl Default for Dimensions {
    fn default() -> Self {
        Self { items: Vec::new(), show: true, rev: 0 }
    }
}

impl Dimensions {
    pub fn items(&self) -> &[Dimension] {
        &self.items
    }

    pub fn rev(&self) -> u64 {
        self.rev
    }

    pub fn set(&mut self, items: Vec<Dimension>) {
        self.items = items;
        self.rev += 1;
    }

    pub fn push(&mut self, d: Dimension) {
        self.items.push(d);
        self.rev += 1;
    }
}

// ---- tools --------------------------------------------------------------------------------

/// Which dimension the next clicks draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimTool {
    /// True length between two points.
    Aligned,
    /// Along the view's horizontal axis (X in plans and XZ elevations, Y in YZ elevations).
    Horizontal,
    /// Along the view's vertical axis (Y in plans, Z in elevations).
    Vertical,
    Angular,
    Radius,
    Level,
}

impl DimTool {
    /// Points to pick (linear dimensions: two points and where the line goes).
    pub fn needed(self) -> usize {
        match self {
            Self::Aligned | Self::Horizontal | Self::Vertical | Self::Angular => 3,
            Self::Radius => 2,
            Self::Level => 1,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Aligned => "Linear dimension",
            Self::Horizontal => "Horizontal dimension",
            Self::Vertical => "Vertical dimension",
            Self::Angular => "Angular dimension",
            Self::Radius => "Radius dimension",
            Self::Level => "Level mark",
        }
    }

    fn prompt(self, n: usize) -> &'static str {
        match (self, n) {
            (Self::Angular, 0) => "pick a point on the first arm",
            (Self::Angular, 1) => "pick the vertex",
            (Self::Angular, _) => "pick a point on the second arm",
            (Self::Radius, 0) => "pick the centre",
            (Self::Radius, _) => "pick a point on the circle",
            (Self::Level, _) => "pick the point",
            (_, 0) => "pick the first point",
            (_, 1) => "pick the second point",
            (_, _) => "click where the dimension line goes",
        }
    }
}

/// The horizontal and vertical measuring directions and the normal of the
/// view (3D windows: of the work plane).
pub fn view_frame(state: &State) -> (Along, Along, [f64; 3]) {
    use crate::drawing::WorkPlaneMode;
    let grid = &state.model.grid;
    match state.view.coordinate(grid) {
        Some((2, _)) => (Along::X, Along::Y, [0.0, 0.0, 1.0]),
        Some((1, _)) => (Along::X, Along::Z, [0.0, 1.0, 0.0]),
        Some((0, _)) => (Along::Y, Along::Z, [1.0, 0.0, 0.0]),
        _ => match state.view.plane(grid) {
            Some(pl) => (Along::Aligned, Along::Z, pl.normal),
            None => match state.aids.work_plane {
                WorkPlaneMode::XZ(_) => (Along::X, Along::Z, [0.0, 1.0, 0.0]),
                WorkPlaneMode::YZ(_) => (Along::Y, Along::Z, [1.0, 0.0, 0.0]),
                WorkPlaneMode::Points(p) => {
                    let n = crate::drawing::Plane::through(p).map_or([0.0, 0.0, 1.0], |pl| pl.normal().to_array());
                    (Along::Aligned, Along::Aligned, n)
                }
                WorkPlaneMode::Grid { axis, .. } => {
                    let n = crate::drawing::grid_work_plane(state).map_or([0.0, 0.0, 1.0], |pl| pl.normal().to_array());
                    if axis == 2 { (Along::Aligned, Along::Aligned, n) } else { (Along::Aligned, Along::Z, n) }
                }
                _ => (Along::X, Along::Y, [0.0, 0.0, 1.0]),
            },
        },
    }
}

/// The dimension the picked points make (`pts` has [`DimTool::needed`] points;
/// a linear dimension may have two, the line then through the points).
pub fn build(state: &State, tool: DimTool, pts: &[[f64; 3]]) -> Option<Dimension> {
    let m = &state.model;
    let at = |k: usize| pts.get(k).map(|p| DimPoint::at(m, *p));
    let (horizontal, vertical, normal) = view_frame(state);
    Some(match tool {
        DimTool::Aligned | DimTool::Horizontal | DimTool::Vertical => {
            let along = match tool {
                DimTool::Horizontal => horizontal,
                DimTool::Vertical => vertical,
                _ => Along::Aligned,
            };
            let (a, b) = (v3(*pts.first()?), v3(*pts.get(1)?));
            let d = b - a;
            let dir = match along.axis() {
                Some(e) => if d.dot(e) < 0.0 { -e } else { e },
                None => d.try_normalize()?,
            };
            let offset = pts.get(2).map_or(0.0, |p| (v3(*p) - a).dot(side_of(dir, v3(normal))));
            Dimension::Linear { a: at(0)?, b: at(1)?, along, offset, normal }
        }
        DimTool::Angular => Dimension::Angular { a: at(0)?, vertex: at(1)?, b: at(2)? },
        DimTool::Radius => Dimension::Radius { centre: at(0)?, point: at(1)? },
        DimTool::Level => Dimension::Level { point: at(0)? },
    })
}

/// Starts picking points for a dimension.
pub fn start_dimension(state: &mut State, tool: DimTool) {
    state.aids.picking = Some(Picking::Dimension(tool, Vec::new()));
    state.status = format!("{}: {} (Esc or right-click ends)", tool.label(), tool.prompt(0));
}

/// Starts the measure tool.
pub fn start_measure(state: &mut State, kind: MeasureKind) {
    state.aids.picking = Some(Picking::Measure(kind, Vec::new()));
    state.aids.measured = None;
    state.status = format!("Measure {}: {}", kind.label(), kind.prompt(0));
}

/// What to pick next, appended to the snap readout in the status bar.
pub fn prompt(state: &State) -> Option<String> {
    match &state.aids.picking {
        Some(Picking::Dimension(tool, pts)) => Some(format!("{}: {}", tool.label(), tool.prompt(pts.len()))),
        Some(Picking::Measure(kind, pts)) => Some(format!("Measure {}: {}", kind.label(), kind.prompt(pts.len()))),
        _ => None,
    }
}

/// A point picked while measuring or drawing a dimension.
pub fn pick_point(state: &mut State, p: [f64; 3]) {
    let tol = state.model.merge_tolerance();
    let same = |a: [f64; 3], b: [f64; 3]| crate::util::same_point(a, b, tol);
    match state.aids.picking.clone() {
        Some(Picking::Measure(kind, mut pts)) => {
            if kind == MeasureKind::Area && pts.len() >= 3 && same(pts[0], p) {
                finish_area(state);
                return;
            }
            // Angles may come back to the first point; nothing else repeats a point.
            if pts.last().is_some_and(|q| same(*q, p)) {
                return;
            }
            if pts.is_empty() {
                state.aids.measured = None;
            }
            pts.push(p);
            if kind.needed() == Some(pts.len()) {
                let m = Measurement { kind, points: pts };
                state.status = m.summary(&state.units());
                state.aids.measured = Some(m);
                state.aids.picking = Some(Picking::Measure(kind, Vec::new()));
            } else {
                state.aids.picking = Some(Picking::Measure(kind, pts));
            }
        }
        Some(Picking::Dimension(tool, mut pts)) => {
            if pts.last().is_some_and(|q| same(*q, p)) {
                return;
            }
            pts.push(p);
            if pts.len() < tool.needed() {
                state.aids.picking = Some(Picking::Dimension(tool, pts));
                return;
            }
            state.aids.picking = Some(Picking::Dimension(tool, Vec::new()));
            match build(state, tool, &pts) {
                Some(d) => {
                    let text = d.value_text(&state.model, &state.units());
                    state.dimensions.push(d);
                    state.status = format!("Added {} {} (dimension {})", tool.label().to_lowercase(), text, state.dimensions.items().len());
                }
                None => state.status = format!("{}: the points coincide or lie on one line", tool.label()),
            }
        }
        _ => {}
    }
}

/// Finishes the area being measured (at least three corners). True when it did.
pub fn finish_area(state: &mut State) -> bool {
    let Some(Picking::Measure(MeasureKind::Area, pts)) = state.aids.picking.clone() else { return false };
    if pts.len() < 3 {
        return false;
    }
    let m = Measurement { kind: MeasureKind::Area, points: pts };
    state.status = m.summary(&state.units());
    state.aids.measured = Some(m);
    state.aids.picking = Some(Picking::Measure(MeasureKind::Area, Vec::new()));
    true
}

// ---- drawing --------------------------------------------------------------------------------

fn dim_color(background: Color32) -> Color32 {
    if crate::viewport::luminance(background) < 0.25 { Color32::from_rgb(236, 214, 120) } else { Color32::from_rgb(130, 82, 0) }
}

fn measure_color(background: Color32) -> Color32 {
    if crate::viewport::luminance(background) < 0.25 { Color32::from_rgb(255, 120, 210) } else { Color32::from_rgb(190, 0, 120) }
}

/// Draws the dimensions shown in the view, the dimension being drawn and the
/// measurement (`hover`: the snapped point under the pointer, if any).
pub fn paint(painter: &Painter, state: &State, rect: Rect, hover: Option<[f64; 3]>) {
    let model = &state.model;
    let units = state.units();
    let tol = model.merge_tolerance().max(1e-6);
    let color = dim_color(state.background);
    if state.dimensions.show {
        for d in state.dimensions.items() {
            let Some(pos) = d.points().iter().map(|p| p.position(model)).collect::<Option<Vec<_>>>() else { continue };
            if !pos.iter().all(|p| state.view.contains(&model.grid, *p, tol)) {
                continue;
            }
            if let Some(g) = d.geometry(model, &units) {
                paint_geom(painter, state, rect, &g, color);
            }
        }
    }
    // The dimension being drawn, to the point under the pointer.
    if let Some(Picking::Dimension(tool, pts)) = &state.aids.picking {
        let mut all = pts.clone();
        all.extend(hover);
        if all.len() >= 2.min(tool.needed()) {
            if let Some(g) = build(state, *tool, &all).and_then(|d| d.geometry(model, &units)) {
                paint_geom(painter, state, rect, &g, color.gamma_multiply(0.7));
            }
        }
    }
    // Measuring.
    let mc = measure_color(state.background);
    let project = |p: [f64; 3]| state.camera.project_checked(rect, p).filter(|_| state.camera.depth(rect, p) >= state.camera.near_depth(rect));
    if let Some(m) = &state.aids.measured {
        paint_measure(painter, &m.points, m.kind, true, project, mc, Some(m.label(&units)));
    }
    if let Some(Picking::Measure(kind, pts)) = &state.aids.picking {
        let mut all = pts.clone();
        all.extend(hover);
        if !all.is_empty() {
            let partial = Measurement { kind: *kind, points: all.clone() };
            let label = (all.len() >= 2).then(|| partial.label(&units));
            paint_measure(painter, &all, *kind, false, project, mc, label);
        }
    }
}

fn paint_measure(painter: &Painter, pts: &[[f64; 3]], kind: MeasureKind, done: bool, project: impl Fn([f64; 3]) -> Option<Pos2>, color: Color32, label: Option<String>) {
    let Some(screen) = pts.iter().map(|p| project(*p)).collect::<Option<Vec<Pos2>>>() else { return };
    let stroke = Stroke::new(1.6, color);
    let mut path = screen.clone();
    if kind == MeasureKind::Area && screen.len() >= 3 {
        path.push(screen[0]);
        if done {
            let fill = color.gamma_multiply(0.12);
            crate::viewport::fill_polygon(painter, &screen, fill);
        }
    }
    painter.extend(Shape::dashed_line(&path, stroke, 7.0, 4.0));
    for p in &screen {
        painter.circle_stroke(*p, 3.5, stroke);
    }
    if let Some(text) = label {
        let at = match kind {
            MeasureKind::Angle if screen.len() >= 2 => screen[1],
            _ => {
                let n = screen.len() as f32;
                Pos2::new(screen.iter().map(|p| p.x).sum::<f32>() / n, screen.iter().map(|p| p.y).sum::<f32>() / n)
            }
        };
        let galley = painter.layout_no_wrap(text, eframe::egui::FontId::proportional(12.0), color);
        let r = Rect::from_min_size(at + vec2(8.0, -galley.size().y - 6.0), galley.size()).expand(3.0);
        painter.rect_filled(r, 3.0, Color32::from_black_alpha(150));
        painter.galley(r.min + vec2(3.0, 3.0), galley, color);
    }
}

fn paint_geom(painter: &Painter, state: &State, rect: Rect, g: &DimGeom, color: Color32) {
    let cam = state.camera;
    let near = cam.near_depth(rect);
    let p = |v: [f64; 3]| (cam.depth(rect, v) >= near).then(|| cam.project(rect, v));
    let stroke = Stroke::new(1.0, color);
    for s in &g.segs {
        if let Some((a, b)) = cam.project_segment(rect, s[0], s[1]) {
            painter.line_segment([a, b], stroke);
        }
    }
    // Ticks: a short slash across the dimension line.
    let line_dir = g.text_along.and_then(|d| {
        let (a, b) = (p(g.text_at)?, p([g.text_at[0] + d[0], g.text_at[1] + d[1], g.text_at[2] + d[2]])?);
        let v = b - a;
        (v.length() > 1e-6).then(|| v.normalized())
    });
    for t in &g.ticks {
        if let (Some(at), Some(dir)) = (p(*t), line_dir) {
            let n = vec2(-dir.y, dir.x);
            painter.line_segment([at - (dir + n) * 3.5, at + (dir + n) * 3.5], Stroke::new(1.4, color));
        }
    }
    if let Some(m) = g.mark.and_then(p) {
        let tri = vec![m, m + vec2(-5.0, -8.0), m + vec2(5.0, -8.0)];
        painter.add(Shape::convex_polygon(tri, Color32::TRANSPARENT, stroke));
        painter.line_segment([m + vec2(-5.0, -8.0), m + vec2(40.0, -8.0)], stroke);
    }
    let Some(at) = p(g.text_at) else { return };
    match (g.mark, line_dir) {
        (Some(_), _) => crate::background::text_at(painter, at + vec2(8.0, -10.0), &g.text, 0.0, 0, 11.0, color),
        (None, Some(dir)) => {
            let mut angle = dir.y.atan2(dir.x);
            if angle > std::f32::consts::FRAC_PI_2 + 1e-3 {
                angle -= std::f32::consts::PI;
            } else if angle < -std::f32::consts::FRAC_PI_2 + 1e-3 {
                angle += std::f32::consts::PI;
            }
            // Above the line (screen), centred.
            let up = vec2(angle.sin(), -angle.cos());
            crate::background::text_at(painter, at + up * 3.0, &g.text, angle, 1, 11.0, color);
        }
        (None, None) => crate::background::text_at(painter, at, &g.text, 0.0, 4, 11.0, color),
    }
}

#[cfg(test)]
mod tests;
