//! Background layers: DXF drawings (architectural plans, sections) shown
//! faintly behind the model in matching views, to trace columns, walls and
//! beams over them (RFEM 6 background layers, ETABS architectural plans).
//!
//! A background layer keeps the drawing as read (`keystone_io::import::dxf`,
//! drawing units) with its placement: the length unit of the drawing, a base
//! point of the drawing that goes to a point of the model plane, a rotation
//! and a scale, and the plane it lies in (a plan at a level, optionally shown
//! in every plan, or a vertical XZ / YZ plane). Each DXF layer can be hidden
//! or given its own colour. The layers are saved in the model file's
//! workspace section (`views::file`), drawing included, so a model sent to
//! a colleague keeps its background.
//!
//! [`Prepared`] is the drawing in plane coordinates (metres), arcs as short
//! segments, with the snap points (end points, midpoints, centres); it is
//! rebuilt when a layer changes, so drawing and snapping only map it into
//! the view.

use crate::state::ViewPlane;
use eframe::egui::{self, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke};
use keystone_core::GridSystem;
use keystone_io::import::dxf::{self, DxfDrawing, DxfGeom, DxfImport};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The plane a background layer lies in.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BgPlane {
    /// A plan at elevation `z`; with `all_plans` it is shown (and snapped
    /// to) in every plan at that plan's level, e.g. a typical floor plan.
    Plan {
        z: f64,
        #[serde(default)]
        all_plans: bool,
    },
    /// A vertical plane at `y`: drawing x along X, drawing y along Z.
    ElevationXz { y: f64 },
    /// A vertical plane at `x`: drawing x along Y, drawing y along Z.
    ElevationYz { x: f64 },
}

impl BgPlane {
    /// The global axis normal to the plane and its coordinate.
    pub fn axis_level(&self) -> (usize, f64) {
        match *self {
            Self::Plan { z, .. } => (2, z),
            Self::ElevationXz { y } => (1, y),
            Self::ElevationYz { x } => (0, x),
        }
    }

    /// The model point of plane coordinates (u, v) at `level` (the plane's own level or a view's).
    pub fn world(&self, uv: [f64; 2], level: f64) -> [f64; 3] {
        match self {
            Self::Plan { .. } => [uv[0], uv[1], level],
            Self::ElevationXz { .. } => [uv[0], level, uv[1]],
            Self::ElevationYz { .. } => [level, uv[0], uv[1]],
        }
    }

    /// Plane coordinates of a model point (dropping the normal coordinate).
    pub fn uv(&self, p: [f64; 3]) -> [f64; 2] {
        match self {
            Self::Plan { .. } => [p[0], p[1]],
            Self::ElevationXz { .. } => [p[0], p[2]],
            Self::ElevationYz { .. } => [p[1], p[2]],
        }
    }
}

/// Length unit of the drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawingUnit {
    Mm,
    Cm,
    Dm,
    M,
    In,
    Ft,
}

impl DrawingUnit {
    pub const ALL: [DrawingUnit; 6] = [Self::Mm, Self::Cm, Self::Dm, Self::M, Self::In, Self::Ft];

    pub fn metres(self) -> f64 {
        match self {
            Self::Mm => 0.001,
            Self::Cm => 0.01,
            Self::Dm => 0.1,
            Self::M => 1.0,
            Self::In => 0.0254,
            Self::Ft => 0.3048,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::Dm => "dm",
            Self::M => "m",
            Self::In => "in",
            Self::Ft => "ft",
        }
    }

    /// The unit of a DXF `$INSUNITS` code, if it is one of these.
    pub fn from_insunits(code: i32) -> Option<Self> {
        Some(match code {
            1 => Self::In,
            2 => Self::Ft,
            4 => Self::Mm,
            5 => Self::Cm,
            6 => Self::M,
            14 => Self::Dm,
            _ => return None,
        })
    }

    /// A guess for unitless drawings from their size: building plans larger
    /// than 1000 units across are in millimetres, else in metres.
    pub fn guess(drawing: &DxfDrawing) -> Self {
        match drawing.bounds() {
            Some((lo, hi)) if (hi[0] - lo[0]).max(hi[1] - lo[1]) > 1000.0 => Self::Mm,
            _ => Self::M,
        }
    }
}

/// Where the drawing goes: drawing point `base` (drawing units) lands on
/// plane point `insert` (m), the drawing turned by `rotation` (degrees,
/// counter-clockwise) and scaled by `scale` after converting its unit.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub plane: BgPlane,
    pub unit: DrawingUnit,
    #[serde(default)]
    pub base: [f64; 2],
    #[serde(default)]
    pub insert: [f64; 2],
    #[serde(default)]
    pub rotation: f64,
    #[serde(default = "one")]
    pub scale: f64,
}

fn one() -> f64 {
    1.0
}

fn yes() -> bool {
    true
}

fn default_contrast() -> f32 {
    0.55
}

impl Placement {
    /// Plane coordinates (m) of a drawing point.
    pub fn to_plane(&self, p: [f64; 2]) -> [f64; 2] {
        let k = self.unit.metres() * self.scale;
        let (s, c) = self.rotation.to_radians().sin_cos();
        let (x, y) = ((p[0] - self.base[0]) * k, (p[1] - self.base[1]) * k);
        [self.insert[0] + c * x - s * y, self.insert[1] + s * x + c * y]
    }

    /// Metres in the model per drawing unit.
    pub fn factor(&self) -> f64 {
        self.unit.metres() * self.scale
    }
}

/// Display of one DXF layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerStyle {
    pub name: String,
    #[serde(default = "yes")]
    pub visible: bool,
    /// Own colour instead of the drawing's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
}

/// A DXF drawing placed in the model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackgroundLayer {
    pub name: String,
    /// The file it was read from (for information).
    #[serde(default)]
    pub source: String,
    #[serde(default = "yes")]
    pub visible: bool,
    /// Drawing tools snap to its end points, midpoints, centres and crossings.
    #[serde(default = "yes")]
    pub snap: bool,
    /// Shown in 3D windows too (at its own level).
    #[serde(default = "yes")]
    pub in_3d: bool,
    #[serde(default = "yes")]
    pub show_text: bool,
    /// How strongly it is drawn against the window background (0.15 … 1).
    #[serde(default = "default_contrast")]
    pub contrast: f32,
    pub placement: Placement,
    /// One entry per layer of the drawing, in its order.
    #[serde(default)]
    pub layers: Vec<LayerStyle>,
    #[serde(serialize_with = "ser_drawing", deserialize_with = "de_drawing")]
    pub drawing: Arc<DxfDrawing>,
}

fn ser_drawing<S: serde::Serializer>(d: &Arc<DxfDrawing>, s: S) -> Result<S::Ok, S::Error> {
    d.as_ref().serialize(s)
}

fn de_drawing<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Arc<DxfDrawing>, D::Error> {
    DxfDrawing::deserialize(d).map(Arc::new)
}

impl PartialEq for BackgroundLayer {
    /// Equal settings and the same drawing (by identity: drawings are never edited in place).
    fn eq(&self, o: &Self) -> bool {
        self.name == o.name
            && self.source == o.source
            && self.visible == o.visible
            && self.snap == o.snap
            && self.in_3d == o.in_3d
            && self.show_text == o.show_text
            && self.contrast == o.contrast
            && self.placement == o.placement
            && self.layers == o.layers
            && (Arc::ptr_eq(&self.drawing, &o.drawing) || self.drawing == o.drawing)
    }
}

impl BackgroundLayer {
    /// A new layer for a read drawing: its unit from the file (or guessed
    /// from its size), placed in `plane` with the drawing origin on the
    /// model origin, or, when the drawing lies far from its origin
    /// (more than 1 km), its lower-left corner there.
    pub fn from_import(name: &str, source: &str, import: DxfImport, plane: BgPlane) -> (Self, String) {
        let d = import.drawing;
        let (unit, from_file) = match DrawingUnit::from_insunits(d.insunits) {
            Some(u) => (u, true),
            None => (DrawingUnit::guess(&d), false),
        };
        let base = match d.bounds() {
            Some((lo, _)) if (lo[0].abs().max(lo[1].abs())) * unit.metres() > 1000.0 => lo,
            _ => [0.0, 0.0],
        };
        let layers = d.layers.iter().map(|l| LayerStyle { name: l.name.clone(), visible: !l.off && !l.frozen, color: None }).collect();
        let mut report = import.report.summary();
        if !from_file {
            report.push_str(&format!(". The file gives no length unit: {} assumed from its size, check it", unit.label()));
        }
        let layer = Self {
            name: name.to_string(),
            source: source.to_string(),
            visible: true,
            snap: true,
            in_3d: true,
            show_text: true,
            contrast: default_contrast(),
            placement: Placement { plane, unit, base, insert: [0.0, 0.0], rotation: 0.0, scale: 1.0 },
            layers,
            drawing: Arc::new(d),
        };
        (layer, report)
    }

    /// The level at which the layer is drawn in `view` (`None`: not shown there).
    pub fn level_in(&self, view: ViewPlane, grid: &GridSystem, tol: f64) -> Option<f64> {
        if !self.visible {
            return None;
        }
        let (axis, level) = self.placement.plane.axis_level();
        match view.coordinate(grid) {
            Some((a, v)) if a == axis => {
                let all = matches!(self.placement.plane, BgPlane::Plan { all_plans: true, .. });
                (all || (v - level).abs() <= tol).then_some(v)
            }
            Some(_) => None,
            None if view == ViewPlane::ThreeD && self.in_3d => Some(level),
            None => None,
        }
    }

    fn layer_visible(&self, k: u32) -> bool {
        self.layers.get(k as usize).is_none_or(|l| l.visible)
    }

    /// Colour of an entity: the layer's own colour, else the drawing's
    /// (entity, then DXF layer); `None` for ACI 7 (black on white, white on black).
    fn color(&self, e: &dxf::DxfEntity) -> Option<[u8; 3]> {
        if let Some(c) = self.layers.get(e.layer as usize).and_then(|l| l.color) {
            return Some(c);
        }
        let aci = e.color.or_else(|| self.drawing.layers.get(e.layer as usize).map(|l| l.color)).unwrap_or(7);
        aci_rgb(aci)
    }

    /// The drawing in plane coordinates with its snap points.
    pub fn prepare(&self) -> Prepared {
        let pl = &self.placement;
        let f = pl.factor();
        let to = |p: [f64; 2]| pl.to_plane(p);
        let mut out = Prepared::default();
        for e in &self.drawing.entities {
            if !self.layer_visible(e.layer) {
                continue;
            }
            let color = self.color(e);
            let seg = |out: &mut Prepared, a: [f64; 2], b: [f64; 2], straight: bool| out.segs.push(PSeg { a, b, color, straight });
            match &e.geom {
                DxfGeom::Point(p) => out.points.push((to(*p), BgSnap::End)),
                DxfGeom::Line(l) => {
                    let (a, b) = (to([l[0], l[1]]), to([l[2], l[3]]));
                    seg(&mut out, a, b, true);
                    out.points.push((a, BgSnap::End));
                    out.points.push((b, BgSnap::End));
                    out.points.push((mid(a, b), BgSnap::Mid));
                }
                DxfGeom::Polyline { v, closed } => {
                    let n = v.len();
                    for p in v {
                        out.points.push((to([p[0], p[1]]), BgSnap::End));
                    }
                    let segs = if *closed { n } else { n.saturating_sub(1) };
                    for k in 0..segs {
                        let (p, q) = (v[k], v[(k + 1) % n]);
                        let (a, b) = ([p[0], p[1]], [q[0], q[1]]);
                        if p[2].abs() < 1e-12 {
                            let (a, b) = (to(a), to(b));
                            seg(&mut out, a, b, true);
                            out.points.push((mid(a, b), BgSnap::Mid));
                        } else {
                            let pts = dxf::bulge_points(a, b, p[2], 6.0);
                            for w in pts.windows(2) {
                                seg(&mut out, to(w[0]), to(w[1]), false);
                            }
                            if let Some((c, r, a0, sweep)) = dxf::bulge_arc(a, b, p[2]) {
                                let t = a0 + sweep / 2.0;
                                out.points.push((to([c[0] + r * t.cos(), c[1] + r * t.sin()]), BgSnap::Mid));
                                out.points.push((to(c), BgSnap::Centre));
                            }
                        }
                    }
                }
                DxfGeom::Circle([x, y, r]) => {
                    let pts = dxf::arc_points([*x, *y], *r, 0.0, 360.0, 6.0);
                    for w in pts.windows(2) {
                        seg(&mut out, to(w[0]), to(w[1]), false);
                    }
                    out.points.push((to([*x, *y]), BgSnap::Centre));
                    // Quadrant points.
                    for k in 0..4 {
                        let t = k as f64 * std::f64::consts::FRAC_PI_2;
                        out.points.push((to([x + r * t.cos(), y + r * t.sin()]), BgSnap::End));
                    }
                }
                DxfGeom::Arc([x, y, r, a0, a1]) => {
                    let pts = dxf::arc_points([*x, *y], *r, *a0, *a1, 6.0);
                    for w in pts.windows(2) {
                        seg(&mut out, to(w[0]), to(w[1]), false);
                    }
                    if let (Some(&s), Some(&t)) = (pts.first(), pts.last()) {
                        out.points.push((to(s), BgSnap::End));
                        out.points.push((to(t), BgSnap::End));
                    }
                    let m = (a0 + dxf::arc_sweep(*a0, *a1) / 2.0).to_radians();
                    out.points.push((to([x + r * m.cos(), y + r * m.sin()]), BgSnap::Mid));
                    out.points.push((to([*x, *y]), BgSnap::Centre));
                }
                DxfGeom::Text { at, height, angle, text, anchor } => {
                    if self.show_text {
                        out.texts.push(PText { at: to(*at), height: height * f, angle: angle + pl.rotation, text: text.clone(), anchor: *anchor, color });
                    }
                }
            }
        }
        out
    }
}

fn mid(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

/// What a background snap point is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BgSnap {
    End,
    Mid,
    Centre,
}

/// A drawn segment in plane coordinates (m); `straight` for real line
/// pieces (not pieces of arcs), which are used for crossings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PSeg {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub color: Option<[u8; 3]>,
    pub straight: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PText {
    pub at: [f64; 2],
    /// Height in m.
    pub height: f64,
    pub angle: f64,
    pub text: String,
    pub anchor: u8,
    pub color: Option<[u8; 3]>,
}

/// A background layer in plane coordinates (see the module docs).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Prepared {
    pub segs: Vec<PSeg>,
    pub points: Vec<([f64; 2], BgSnap)>,
    pub texts: Vec<PText>,
}

/// The background layers of the model, with their prepared geometry and a
/// revision that changes with every edit.
#[derive(Debug, Clone, Default)]
pub struct Backgrounds {
    layers: Vec<BackgroundLayer>,
    prepared: Vec<Arc<Prepared>>,
    rev: u64,
}

impl Backgrounds {
    pub fn layers(&self) -> &[BackgroundLayer] {
        &self.layers
    }

    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// Changes with every edit (for caches and the workspace signature).
    pub fn rev(&self) -> u64 {
        self.rev
    }

    pub fn prepared(&self, k: usize) -> &Prepared {
        &self.prepared[k]
    }

    /// Replaces the layers (unchanged layers keep their prepared geometry).
    pub fn set(&mut self, layers: Vec<BackgroundLayer>) {
        let prepared = layers
            .iter()
            .map(|l| match self.layers.iter().position(|o| o == l) {
                Some(k) => self.prepared[k].clone(),
                None => Arc::new(l.prepare()),
            })
            .collect();
        self.layers = layers;
        self.prepared = prepared;
        self.rev += 1;
    }

    /// Layers shown in `view`, with their level and prepared geometry.
    pub fn shown<'a>(&'a self, view: ViewPlane, grid: &'a GridSystem, tol: f64) -> impl Iterator<Item = (&'a BackgroundLayer, f64, &'a Prepared)> + 'a {
        self.layers.iter().zip(&self.prepared).filter_map(move |(l, p)| l.level_in(view, grid, tol).map(|z| (l, z, p.as_ref())))
    }
}

/// RGB of an AutoCAD colour index; `None` for 7 (the window's foreground).
pub fn aci_rgb(aci: u8) -> Option<[u8; 3]> {
    Some(match aci {
        1 => [255, 0, 0],
        2 => [255, 255, 0],
        3 => [0, 255, 0],
        4 => [0, 255, 255],
        5 => [0, 0, 255],
        6 => [255, 0, 255],
        0 | 7 => return None,
        8 => [128, 128, 128],
        9 => [192, 192, 192],
        250..=255 => {
            let g = [51, 91, 132, 173, 214, 255][(aci - 250) as usize];
            [g, g, g]
        }
        n => {
            // 10–249: 24 hues of 15°, five brightness steps, full or half saturation.
            let hue = ((n - 10) / 10) as f32 * 15.0;
            let k = (n % 10) as usize;
            let value = [1.0, 1.0, 0.65, 0.65, 0.5, 0.5, 0.3, 0.3, 0.15, 0.15][k];
            let sat = if k % 2 == 0 { 1.0 } else { 0.5 };
            let c = egui::ecolor::Hsva::new(hue / 360.0, sat, value, 1.0).to_srgb();
            [c[0], c[1], c[2]]
        }
    })
}

// ---- drawing --------------------------------------------------------------------------------

/// The colour a background entity is drawn with: its colour (or the
/// foreground) mixed into the window background by the layer's contrast.
fn faint(color: Option<[u8; 3]>, background: Color32, contrast: f32) -> Color32 {
    let dark = crate::viewport::luminance(background) < 0.25;
    let c = match color {
        Some([r, g, b]) => Color32::from_rgb(r, g, b),
        None if dark => Color32::WHITE,
        None => Color32::BLACK,
    };
    let t = contrast.clamp(0.1, 1.0);
    let mix = |a: u8, b: u8| (a as f32 * t + b as f32 * (1.0 - t)).round() as u8;
    Color32::from_rgb(mix(c.r(), background.r()), mix(c.g(), background.g()), mix(c.b(), background.b()))
}

/// Draws the background layers shown in the window's view, behind the model.
pub fn paint(painter: &Painter, state: &crate::state::State, rect: Rect) {
    let bg = &state.backgrounds;
    if bg.is_empty() {
        return;
    }
    let tol = state.model.merge_tolerance().max(1e-6);
    let cam = state.camera;
    let near = cam.near_depth(rect);
    let clip = rect.expand(2.0);
    let background = state.background;
    for (layer, level, prep) in bg.shown(state.view, &state.model.grid, tol) {
        let plane = layer.placement.plane;
        let w = |uv: [f64; 2]| plane.world(uv, level);
        // One path per run of joined segments of one colour, so a plan of
        // many short pieces stays a few shapes.
        let mut run: Vec<Pos2> = Vec::new();
        let mut run_color = Color32::TRANSPARENT;
        let flush = |run: &mut Vec<Pos2>, color: Color32| {
            if run.len() >= 2 {
                painter.add(Shape::line(std::mem::take(run), Stroke::new(1.0, color)));
            }
            run.clear();
        };
        for s in &prep.segs {
            let color = faint(s.color, background, layer.contrast);
            let (a, b) = (w(s.a), w(s.b));
            if cam.depth(rect, a) < near || cam.depth(rect, b) < near {
                flush(&mut run, run_color);
                continue;
            }
            let (sa, sb) = (cam.project(rect, a), cam.project(rect, b));
            let Some((ca, cb)) = crate::drawing::clip_segment(sa, sb, clip) else {
                flush(&mut run, run_color);
                continue;
            };
            let joined = color == run_color && run.last().is_some_and(|l| l.distance(ca) < 0.01) && ca == sa;
            if !joined {
                flush(&mut run, run_color);
                run.push(ca);
                run_color = color;
            }
            run.push(cb);
            if cb != sb {
                flush(&mut run, run_color);
            }
        }
        flush(&mut run, run_color);
        if layer.show_text {
            let px_per_m = pixels_per_metre(state, rect, w(prep.texts.first().map_or([0.0, 0.0], |t| t.at)));
            for t in &prep.texts {
                let size = (t.height * px_per_m) as f32;
                if !(4.0..=200.0).contains(&size) {
                    continue;
                }
                let at = w(t.at);
                if cam.depth(rect, at) < near {
                    continue;
                }
                let p = cam.project(rect, at);
                if !clip.expand(size * 10.0).contains(p) {
                    continue;
                }
                // Screen angle of the text direction.
                let dir = [t.angle.to_radians().cos(), t.angle.to_radians().sin()];
                let tip = cam.project(rect, w([t.at[0] + dir[0], t.at[1] + dir[1]]));
                let angle = (tip.y - p.y).atan2(tip.x - p.x);
                text_at(painter, p, &t.text, angle, t.anchor, size, faint(t.color, background, layer.contrast));
            }
        }
    }
}

/// Screen pixels per metre near `p` (orthographic views: the same everywhere).
fn pixels_per_metre(state: &crate::state::State, rect: Rect, p: [f64; 3]) -> f64 {
    let a = state.camera.project(rect, p);
    let b = state.camera.project(rect, [p[0] + 1.0, p[1], p[2]]);
    let c = state.camera.project(rect, [p[0], p[1] + 1.0, p[2]]);
    let d = state.camera.project(rect, [p[0], p[1], p[2] + 1.0]);
    [a.distance(b), a.distance(c), a.distance(d)].into_iter().fold(0.0f32, f32::max) as f64
}

/// Text with its anchor at `p`, turned by `angle` (radians, screen).
pub(crate) fn text_at(painter: &Painter, p: Pos2, text: &str, angle: f32, anchor: u8, size: f32, color: Color32) {
    let galley = painter.layout_no_wrap(text.to_string(), FontId::proportional(size), color);
    let sz = galley.size();
    let fx = [0.0, 0.5, 1.0][(anchor % 3) as usize];
    let fy = [1.0, 0.5, 0.0][(anchor / 3).min(2) as usize];
    let off = egui::vec2(-sz.x * fx, -sz.y * fy);
    let (s, c) = angle.sin_cos();
    let rotated = egui::vec2(c * off.x - s * off.y, s * off.x + c * off.y);
    painter.add(egui::epaint::TextShape::new(p + rotated, galley, color).with_angle(angle));
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_io::import::dxf::{DxfEntity, DxfLayer, DxfReport};

    fn drawing() -> DxfImport {
        let layers = vec![
            DxfLayer { name: "WALLS".into(), color: 1, off: false, frozen: false },
            DxfLayer { name: "FURN".into(), color: 3, off: true, frozen: false },
        ];
        let e = |layer, geom| DxfEntity { layer, color: None, geom };
        let entities = vec![
            e(0, DxfGeom::Line([1000.0, 1000.0, 7000.0, 1000.0])),
            e(0, DxfGeom::Circle([4000.0, 3000.0, 200.0])),
            e(1, DxfGeom::Line([0.0, 0.0, 500.0, 0.0])),
        ];
        DxfImport { drawing: DxfDrawing { insunits: 4, layers, entities }, report: DxfReport::default() }
    }

    #[test]
    fn units_and_placement() {
        let (layer, report) = BackgroundLayer::from_import("Plan", "plan.dxf", drawing(), BgPlane::Plan { z: 3.5, all_plans: false });
        assert_eq!(layer.placement.unit, DrawingUnit::Mm);
        assert_eq!(layer.placement.base, [0.0, 0.0]);
        assert!(!report.contains("assumed"));
        // Layers that are off in the drawing start hidden.
        assert!(layer.layers[0].visible && !layer.layers[1].visible);
        let mut pl = layer.placement;
        assert_eq!(pl.to_plane([7000.0, 1000.0]), [7.0, 1.0]);
        // Base point (1000, 1000) on model point (2, 3), turned 90°, at half scale.
        pl.base = [1000.0, 1000.0];
        pl.insert = [2.0, 3.0];
        pl.rotation = 90.0;
        pl.scale = 0.5;
        let p = pl.to_plane([7000.0, 1000.0]);
        assert!((p[0] - 2.0).abs() < 1e-12 && (p[1] - 6.0).abs() < 1e-12, "{p:?}");
        // Planes: a plan at its level, elevations with drawing y up.
        assert_eq!(BgPlane::Plan { z: 3.5, all_plans: false }.world([1.0, 2.0], 3.5), [1.0, 2.0, 3.5]);
        assert_eq!(BgPlane::ElevationXz { y: 4.0 }.world([1.0, 2.0], 4.0), [1.0, 4.0, 2.0]);
        assert_eq!(BgPlane::ElevationYz { x: 6.0 }.world([1.0, 2.0], 6.0), [6.0, 1.0, 2.0]);
        assert_eq!(BgPlane::ElevationYz { x: 6.0 }.uv([6.0, 1.0, 2.0]), [1.0, 2.0]);
        // Unitless drawings: a plan 7000 units wide is in millimetres, one 30 wide in metres.
        let mut d = drawing().drawing;
        d.insunits = 0;
        assert_eq!(DrawingUnit::guess(&d), DrawingUnit::Mm);
        d.entities.clear();
        d.entities.push(DxfEntity { layer: 0, color: None, geom: DxfGeom::Line([0.0, 0.0, 30.0, 0.0]) });
        assert_eq!(DrawingUnit::guess(&d), DrawingUnit::M);
        let (l, report) = BackgroundLayer::from_import("x", "", DxfImport { drawing: d, report: DxfReport::default() }, BgPlane::ElevationXz { y: 0.0 });
        assert_eq!(l.placement.unit, DrawingUnit::M);
        assert!(report.contains("assumed"), "{report}");
        // A drawing far from its origin goes to the model origin by its lower-left corner.
        let mut d = drawing();
        for e in &mut d.drawing.entities {
            if let DxfGeom::Line(l) = &mut e.geom {
                l[0] += 2.0e6;
                l[2] += 2.0e6;
            }
        }
        d.drawing.entities.remove(1);
        let (l, _) = BackgroundLayer::from_import("far", "", d, BgPlane::Plan { z: 0.0, all_plans: false });
        assert_eq!(l.placement.base, [2.0e6, 0.0]);
    }

    #[test]
    fn layer_filter_colours_and_snap_points() {
        let (mut layer, _) = BackgroundLayer::from_import("Plan", "", drawing(), BgPlane::Plan { z: 0.0, all_plans: false });
        let p = layer.prepare();
        // The hidden FURN layer adds nothing.
        assert!(p.segs.iter().all(|s| s.a != [0.0, 0.0]));
        assert!(p.points.contains(&([1.0, 1.0], BgSnap::End)));
        assert!(p.points.contains(&([4.0, 1.0], BgSnap::Mid)));
        assert!(p.points.contains(&([4.0, 3.0], BgSnap::Centre)));
        assert_eq!(p.segs.iter().filter(|s| s.straight).count(), 1);
        assert_eq!(p.segs[0].color, Some([255, 0, 0]));
        // Showing the layer and giving WALLS its own colour.
        layer.layers[1].visible = true;
        layer.layers[0].color = Some([10, 20, 30]);
        let p = layer.prepare();
        assert!(p.segs.iter().any(|s| s.a == [0.0, 0.0] && s.color == Some([0, 255, 0])));
        assert!(p.segs.iter().any(|s| s.color == Some([10, 20, 30])));
    }

    #[test]
    fn shown_in_matching_views() {
        let grid = keystone_core::templates::blank(2, 6.0, 2, 6.0, 3, 3.5).grid;
        let (mut layer, _) = BackgroundLayer::from_import("Plan", "", drawing(), BgPlane::Plan { z: 3.5, all_plans: false });
        assert_eq!(layer.level_in(ViewPlane::Plan(1), &grid, 1e-6), Some(3.5));
        assert_eq!(layer.level_in(ViewPlane::Plan(2), &grid, 1e-6), None);
        assert_eq!(layer.level_in(ViewPlane::ElevationXZ(0), &grid, 1e-6), None);
        assert_eq!(layer.level_in(ViewPlane::ThreeD, &grid, 1e-6), Some(3.5));
        layer.placement.plane = BgPlane::Plan { z: 3.5, all_plans: true };
        assert_eq!(layer.level_in(ViewPlane::Plan(2), &grid, 1e-6), Some(7.0));
        layer.in_3d = false;
        assert_eq!(layer.level_in(ViewPlane::ThreeD, &grid, 1e-6), None);
        layer.visible = false;
        assert_eq!(layer.level_in(ViewPlane::Plan(1), &grid, 1e-6), None);
        layer.visible = true;
        layer.placement.plane = BgPlane::ElevationXz { y: 6.0 };
        assert_eq!(layer.level_in(ViewPlane::ElevationXZ(1), &grid, 1e-6), Some(6.0));
        assert_eq!(layer.level_in(ViewPlane::ElevationXZ(0), &grid, 1e-6), None);
    }

    #[test]
    fn prepared_geometry_is_reused() {
        let (layer, _) = BackgroundLayer::from_import("Plan", "", drawing(), BgPlane::Plan { z: 0.0, all_plans: false });
        let mut b = Backgrounds::default();
        b.set(vec![layer.clone()]);
        let first = b.prepared[0].clone();
        let mut moved = layer.clone();
        moved.placement.insert = [1.0, 0.0];
        b.set(vec![layer.clone(), moved]);
        assert!(Arc::ptr_eq(&first, &b.prepared[0]));
        assert_eq!(b.prepared[1].points[0].0, [2.0, 1.0]);
        assert_eq!(b.rev(), 2);
    }

    #[test]
    fn aci_colours() {
        assert_eq!(aci_rgb(1), Some([255, 0, 0]));
        assert_eq!(aci_rgb(7), None);
        assert_eq!(aci_rgb(250), Some([51, 51, 51]));
        // 10: red, full; 11: red, half saturation.
        assert_eq!(aci_rgb(10), Some([255, 0, 0]));
        let c = aci_rgb(11).unwrap();
        assert!(c[0] == 255 && c[1] > 100 && c[1] == c[2]);
    }
}
