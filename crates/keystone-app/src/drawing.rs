//! Drawing aids for the model windows: snapping to model, grid and guide
//! geometry (through a screen-space bucket index), work planes, guide lines,
//! the Shift angle constraint, typed lengths and coordinate entry.
//!
//! Everything here works on the window whose fields are checked out into the
//! [`State`] (`state.view`, `state.camera`) and on the rectangle passed in.

use crate::camera::Ray;
use crate::state::{SnapOptions, State, Tool, ViewPlane};
use eframe::egui::{self, Align2, Color32, FontId, Key, Modifiers, Painter, Pos2, Rect, Shape, Stroke, Vec2, vec2};
use glam::DVec3;
use keystone_core::Quantity;
use keystone_io::tables::fmt_num;

/// Pixel radius within which the drawing tools snap.
pub const SNAP_PIXELS: f32 = 14.0;
/// Side of a screen bucket of the snap index, in pixels (at least twice the snap radius).
const CELL: f32 = 32.0;
/// Most segments near the pointer tested against each other for intersections.
const MAX_NEAR: usize = 32;

/// What a drawing point was snapped to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SnapKind {
    Joint,
    /// End of a frame.
    End,
    /// Intersection of grid lines.
    Grid,
    /// Midpoint of a frame.
    Midpoint,
    /// Midpoint of an area edge.
    EdgeMidpoint,
    /// Crossing of frames, grid lines and guide lines.
    Intersection,
    /// Foot of the perpendicular from the previous point onto a frame or guide.
    Perpendicular,
    /// Nearest point on a frame.
    OnLine,
    /// Nearest point on a guide line.
    OnGuide,
    /// No object near: the point on the work plane.
    WorkPlane,
}

impl SnapKind {
    pub const ALL: [SnapKind; 10] = [
        SnapKind::Joint,
        SnapKind::End,
        SnapKind::Grid,
        SnapKind::Midpoint,
        SnapKind::EdgeMidpoint,
        SnapKind::Intersection,
        SnapKind::Perpendicular,
        SnapKind::OnLine,
        SnapKind::OnGuide,
        SnapKind::WorkPlane,
    ];

    /// Label shown next to the snap marker.
    pub fn label(self) -> &'static str {
        match self {
            Self::Joint => "Joint",
            Self::End => "End point",
            Self::Grid => "Grid point",
            Self::Midpoint => "Midpoint",
            Self::EdgeMidpoint => "Edge midpoint",
            Self::Intersection => "Intersection",
            Self::Perpendicular => "Perpendicular",
            Self::OnLine => "On frame",
            Self::OnGuide => "On guide line",
            Self::WorkPlane => "Work plane",
        }
    }

    /// Pixels added to the pointer distance when ranking candidates, so a
    /// joint wins over a grid point or midpoint at (nearly) the same place.
    fn bias(self) -> f32 {
        match self {
            Self::Joint => 0.0,
            Self::End => 0.5,
            Self::Grid | Self::Midpoint => 1.0,
            Self::EdgeMidpoint => 1.2,
            Self::Intersection => 1.5,
            Self::Perpendicular => 2.0,
            Self::OnLine | Self::OnGuide | Self::WorkPlane => 0.0,
        }
    }
}

/// The point the drawing tools would use at the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapHit {
    pub point: [f64; 3],
    pub kind: SnapKind,
    /// Held to a multiple of 45° from the previous point (Shift).
    pub constrained: bool,
}

/// A construction line through two points (drawn and snapped to as an
/// unbounded line, clipped to the model extents).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Guide {
    pub a: [f64; 3],
    pub b: [f64; 3],
}

/// Which plane free points lie on in 3D windows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WorkPlaneMode {
    /// The grid level under the pointer (the level of the previous point while drawing).
    Auto,
    /// Horizontal plane at Z.
    XY(f64),
    /// Vertical plane at Y.
    XZ(f64),
    /// Vertical plane at X.
    YZ(f64),
    /// Plane through three points.
    Points([[f64; 3]; 3]),
}

/// What the next clicks in a model window pick points for.
#[derive(Debug, Clone, PartialEq)]
pub enum Picking {
    /// A guide line through two points.
    Guide(Vec<[f64; 3]>),
    /// The work plane through three points.
    WorkPlane(Vec<[f64; 3]>),
}

/// Drawing aid settings and transient drawing input (not saved in the model file).
#[derive(Debug, Clone, PartialEq)]
pub struct DrawingAids {
    pub work_plane: WorkPlaneMode,
    /// Show the work plane in the active 3D window while drawing.
    pub show_work_plane: bool,
    /// Round free points (no snap) to `increment` in the work plane.
    pub round: bool,
    /// Rounding increment (m).
    pub increment: f64,
    pub guides: Vec<Guide>,
    pub picking: Option<Picking>,
    /// Length typed while drawing a frame (display units, may be a formula).
    pub typed: String,
    /// Unit direction from the previous point to the pointer while drawing a frame.
    pub direction: Option<[f64; 3]>,
    /// The snap under the pointer in the hovered window, if a drawing tool is active.
    pub last_hit: Option<SnapHit>,
    /// Text of the coordinate entry in the status bar.
    pub command: String,
}

impl Default for DrawingAids {
    fn default() -> Self {
        Self {
            work_plane: WorkPlaneMode::Auto,
            show_work_plane: true,
            round: false,
            increment: 0.1,
            guides: Vec::new(),
            picking: None,
            typed: String::new(),
            direction: None,
            last_hit: None,
            command: String::new(),
        }
    }
}

// ---- geometry ---------------------------------------------------------------------------

fn v3(p: [f64; 3]) -> DVec3 {
    DVec3::from_array(p)
}

/// A plane with an origin and orthonormal in-plane axes `u`, `v` (normal `u × v`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plane {
    pub origin: DVec3,
    pub u: DVec3,
    pub v: DVec3,
}

impl Plane {
    /// The plane where coordinate `axis` equals `value`: XY (axis 2), XZ (1) or YZ (0).
    pub fn axis_aligned(axis: usize, value: f64) -> Self {
        let mut origin = DVec3::ZERO;
        origin[axis.min(2)] = value;
        let (u, v) = match axis {
            2 => (DVec3::X, DVec3::Y),
            1 => (DVec3::X, DVec3::Z),
            _ => (DVec3::Y, DVec3::Z),
        };
        Self { origin, u, v }
    }

    /// The plane through three points; `None` when they are (nearly) on one line.
    pub fn through(p: [[f64; 3]; 3]) -> Option<Self> {
        let (a, b, c) = (v3(p[0]), v3(p[1]), v3(p[2]));
        let u = (b - a).try_normalize()?;
        let n = u.cross(c - a);
        if n.length() <= 1e-9 * (b - a).length().max((c - a).length()).max(1.0) {
            return None;
        }
        let n = n.normalize();
        Some(Self { origin: a, u, v: n.cross(u) })
    }

    pub fn normal(&self) -> DVec3 {
        self.u.cross(self.v)
    }

    /// Where `ray` meets the plane; with `forward_only`, only in front of its origin.
    pub fn intersect(&self, ray: &Ray, forward_only: bool) -> Option<DVec3> {
        let n = self.normal();
        let den = n.dot(ray.dir);
        if den.abs() < 1e-9 {
            return None;
        }
        let t = n.dot(self.origin - ray.origin) / den;
        if forward_only && t <= 0.0 {
            return None;
        }
        // Remove the rounding error across the plane.
        let p = ray.at(t);
        Some(p - n * n.dot(p - self.origin))
    }

    /// In-plane coordinates of `p`.
    pub fn local(&self, p: DVec3) -> (f64, f64) {
        let d = p - self.origin;
        (d.dot(self.u), d.dot(self.v))
    }

    pub fn point(&self, a: f64, b: f64) -> DVec3 {
        self.origin + self.u * a + self.v * b
    }

    /// `p` with its in-plane coordinates rounded to multiples of `step`.
    pub fn round(&self, p: DVec3, step: f64) -> DVec3 {
        if step <= 0.0 {
            return p;
        }
        let (a, b) = self.local(p);
        let off = self.normal() * self.normal().dot(p - self.origin);
        self.point((a / step).round() * step, (b / step).round() * step) + off
    }
}

pub fn midpoint(a: DVec3, b: DVec3) -> DVec3 {
    (a + b) * 0.5
}

/// Point where the segments `a`-`b` and `c`-`d` meet (their closest points
/// closer than `tol`), within both segments.
pub fn segment_intersection(a: DVec3, b: DVec3, c: DVec3, d: DVec3, tol: f64) -> Option<DVec3> {
    let (u, v, w) = (b - a, d - c, a - c);
    let (aa, bb, cc, dd, ee) = (u.dot(u), u.dot(v), v.dot(v), u.dot(w), v.dot(w));
    let den = aa * cc - bb * bb;
    if den <= 1e-12 * aa * cc {
        return None;
    }
    let t = (bb * ee - cc * dd) / den;
    let s = (aa * ee - bb * dd) / den;
    let eps = 1e-9;
    if !(-eps..=1.0 + eps).contains(&t) || !(-eps..=1.0 + eps).contains(&s) {
        return None;
    }
    let (x, y) = (a + u * t, c + v * s);
    ((x - y).length() <= tol.max(1e-9)).then_some(x)
}

/// Foot of the perpendicular from `p` onto the segment `a`-`b` (`None` when it falls outside).
pub fn perpendicular_foot(p: DVec3, a: DVec3, b: DVec3) -> Option<DVec3> {
    let ab = b - a;
    let len2 = ab.length_squared();
    if len2 <= 0.0 {
        return None;
    }
    let t = (p - a).dot(ab) / len2;
    (-1e-9..=1.0 + 1e-9).contains(&t).then(|| a + ab * t.clamp(0.0, 1.0))
}

/// Point of the segment `a`-`b` closest to the ray (the pointer line).
pub fn closest_on_segment(ray: &Ray, a: DVec3, b: DVec3) -> DVec3 {
    let e = b - a;
    let w = ray.origin - a;
    let (aa, bb, cc, dd, ee) = (ray.dir.dot(ray.dir), ray.dir.dot(e), e.dot(e), ray.dir.dot(w), e.dot(w));
    if cc <= 0.0 {
        return a;
    }
    let den = aa * cc - bb * bb;
    let t = if den.abs() <= 1e-12 * aa * cc { ee / cc } else { (aa * ee - bb * dd) / den };
    a + e * t.clamp(0.0, 1.0)
}

/// `p` moved onto the nearest direction from `from` that is a multiple of
/// `step_deg` in the plane's axes, keeping the distance along that direction.
pub fn constrain_direction(plane: &Plane, from: DVec3, p: DVec3, step_deg: f64) -> DVec3 {
    let d = p - from;
    let (du, dv) = (d.dot(plane.u), d.dot(plane.v));
    if du == 0.0 && dv == 0.0 {
        return from;
    }
    let step = step_deg.to_radians();
    let angle = (dv.atan2(du) / step).round() * step;
    let dir = plane.u * angle.cos() + plane.v * angle.sin();
    from + dir * d.dot(dir)
}

/// In-plane angle (degrees, -180..180) of the direction `from` → `to`.
pub fn plane_angle(plane: &Plane, from: DVec3, to: DVec3) -> f64 {
    let d = to - from;
    let a = d.dot(plane.v).atan2(d.dot(plane.u)).to_degrees();
    if a.abs() < 1e-9 { 0.0 } else { a }
}

/// Screen distance from `p` to the segment `a`-`b`.
pub fn segment_distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    (a + ab * t).distance(p)
}

/// The part of the screen segment `a`-`b` inside `r` (Liang–Barsky).
pub fn clip_segment(a: Pos2, b: Pos2, r: Rect) -> Option<(Pos2, Pos2)> {
    let d = b - a;
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (p, q) in [(-d.x, a.x - r.min.x), (d.x, r.max.x - a.x), (-d.y, a.y - r.min.y), (d.y, r.max.y - a.y)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                return None;
            }
        }
    }
    Some((a + d * t0, a + d * t1))
}

// ---- screen buckets ---------------------------------------------------------------------

/// Item ids bucketed by screen cell, so the candidates near the pointer are
/// found without looking at every object.
#[derive(Default)]
pub struct ScreenBuckets {
    origin: Pos2,
    cols: usize,
    rows: usize,
    cells: Vec<Vec<u32>>,
}

impl ScreenBuckets {
    pub fn new(area: Rect) -> Self {
        let cols = (area.width() / CELL).ceil().max(1.0) as usize;
        let rows = (area.height() / CELL).ceil().max(1.0) as usize;
        Self { origin: area.min, cols, rows, cells: vec![Vec::new(); cols * rows] }
    }

    fn cell(&self, p: Pos2) -> Option<(usize, usize)> {
        let (x, y) = ((p.x - self.origin.x) / CELL, (p.y - self.origin.y) / CELL);
        (x >= 0.0 && y >= 0.0 && (x as usize) < self.cols && (y as usize) < self.rows).then_some((x as usize, y as usize))
    }

    pub fn insert_point(&mut self, id: u32, p: Pos2) {
        if let Some((x, y)) = self.cell(p) {
            self.cells[y * self.cols + x].push(id);
        }
    }

    /// Adds a segment to every cell it passes through (sampled at half a cell,
    /// which the 3 x 3 query neighbourhood covers).
    pub fn insert_segment(&mut self, id: u32, a: Pos2, b: Pos2) {
        let n = ((b - a).length() / (CELL * 0.5)).ceil().max(1.0) as usize;
        let mut last = usize::MAX;
        for k in 0..=n {
            if let Some((x, y)) = self.cell(a + (b - a) * (k as f32 / n as f32)) {
                let c = y * self.cols + x;
                if c != last {
                    last = c;
                    if self.cells[c].last() != Some(&id) {
                        self.cells[c].push(id);
                    }
                }
            }
        }
    }

    /// Ids in the cell of `p` and its neighbours (sorted, without duplicates).
    pub fn near(&self, p: Pos2, out: &mut Vec<u32>) {
        out.clear();
        let (x, y) = ((p.x - self.origin.x) / CELL, (p.y - self.origin.y) / CELL);
        let (cx, cy) = (x.floor() as i64, y.floor() as i64);
        for j in cy - 1..=cy + 1 {
            for i in cx - 1..=cx + 1 {
                if i >= 0 && j >= 0 && (i as usize) < self.cols && (j as usize) < self.rows {
                    out.extend_from_slice(&self.cells[j as usize * self.cols + i as usize]);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
    }
}

// ---- snap index -------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SegKind {
    Frame,
    Grid,
    Guide,
}

struct Seg {
    a: DVec3,
    b: DVec3,
    sa: Pos2,
    sb: Pos2,
    kind: SegKind,
}

struct Pt {
    p: DVec3,
    s: Pos2,
    kind: SnapKind,
}

#[derive(Clone, PartialEq)]
struct CacheKey {
    model_rev: u64,
    view: ViewPlane,
    camera: crate::camera::Camera,
    rect: Rect,
    snap: SnapOptions,
    guides: Vec<Guide>,
}

/// Snap candidates of one model window, rebuilt when the model, the view,
/// the camera, the snap options or the guide lines change.
#[derive(Default)]
pub struct SnapCache {
    key: Option<CacheKey>,
    segs: Vec<Seg>,
    pts: Vec<Pt>,
    seg_cells: ScreenBuckets,
    pt_cells: ScreenBuckets,
    /// Number of rebuilds (for tests).
    pub builds: u64,
}

/// Lowest and highest corner of the model and its grid.
fn scene_box(state: &State) -> (DVec3, DVec3) {
    let (lo, hi) = state.model.bounds();
    (v3(lo), v3(hi))
}

/// Length by which guide lines extend beyond the model.
fn guide_reach(state: &State) -> f64 {
    let (lo, hi) = scene_box(state);
    (hi - lo).length().max(1.0) * 0.6
}

/// The drawn (clipped) extent of a guide line.
pub fn guide_extent(g: &Guide, reach: f64, (lo, hi): (DVec3, DVec3)) -> Option<(DVec3, DVec3)> {
    let (a, b) = (v3(g.a), v3(g.b));
    let dir = (b - a).try_normalize()?;
    // Centre the drawn piece on the model box, measured along the guide.
    let centre = midpoint(lo, hi);
    let t = (centre - a).dot(dir);
    let half = (hi - lo).length() * 0.5 + reach;
    Some((a + dir * (t - half), a + dir * (t + half)))
}

/// Guide lines shown in the current view (in plan and elevation, the ones in its plane).
fn visible_guides(state: &State) -> impl Iterator<Item = &Guide> {
    let tol = state.model.merge_tolerance().max(1e-6);
    let (grid, view) = (&state.model.grid, state.view);
    state.aids.guides.iter().filter(move |g| view.contains(grid, g.a, tol) && view.contains(grid, g.b, tol))
}

impl SnapCache {
    fn ensure(&mut self, state: &State, rect: Rect) {
        let key = CacheKey {
            model_rev: state.model_rev,
            view: state.view,
            camera: state.camera,
            rect,
            snap: state.snap,
            guides: state.aids.guides.clone(),
        };
        if self.key.as_ref() == Some(&key) {
            return;
        }
        self.build(state, rect);
        self.key = Some(key);
        self.builds += 1;
    }

    fn build(&mut self, state: &State, rect: Rect) {
        let area = rect.expand(SNAP_PIXELS);
        self.segs.clear();
        self.pts.clear();
        self.seg_cells = ScreenBuckets::new(area);
        self.pt_cells = ScreenBuckets::new(area);
        let cam = state.camera;
        let model = &state.model;
        let tol = model.merge_tolerance();
        let (grid, view) = (&model.grid, state.view);
        let inside = |p: [f64; 3]| view.contains(grid, p, tol);
        let near = cam.near_depth(rect);
        let snap = state.snap;

        let add_pt = |pts: &mut Vec<Pt>, cells: &mut ScreenBuckets, p: [f64; 3], kind: SnapKind| {
            if cam.depth(rect, p) < near {
                return;
            }
            if let Some(s) = cam.project_checked(rect, p).filter(|s| area.contains(*s)) {
                cells.insert_point(pts.len() as u32, s);
                pts.push(Pt { p: v3(p), s, kind });
            }
        };
        let add_seg = |segs: &mut Vec<Seg>, cells: &mut ScreenBuckets, a: [f64; 3], b: [f64; 3], kind: SegKind| {
            let Some((sa, sb)) = cam.project_segment(rect, a, b) else { return };
            if let Some((ca, cb)) = clip_segment(sa, sb, area) {
                cells.insert_segment(segs.len() as u32, ca, cb);
                segs.push(Seg { a: v3(a), b: v3(b), sa, sb, kind });
            }
        };

        if snap.joints {
            for j in model.joints.values() {
                if inside(j.position) {
                    add_pt(&mut self.pts, &mut self.pt_cells, j.position, SnapKind::Joint);
                }
            }
        }
        if snap.grid {
            for p in crate::viewport::grid_points(state) {
                add_pt(&mut self.pts, &mut self.pt_cells, p, SnapKind::Grid);
            }
        }
        let frame_segments = snap.intersections || snap.perpendicular || snap.on_line || snap.guides;
        if snap.ends_mid || frame_segments {
            for id in model.frames.ids() {
                let (a, b) = model.frame_endpoints(id);
                if !(inside(a) && inside(b)) {
                    continue;
                }
                if snap.ends_mid {
                    add_pt(&mut self.pts, &mut self.pt_cells, a, SnapKind::End);
                    add_pt(&mut self.pts, &mut self.pt_cells, b, SnapKind::End);
                    add_pt(&mut self.pts, &mut self.pt_cells, midpoint(v3(a), v3(b)).to_array(), SnapKind::Midpoint);
                }
                if frame_segments {
                    add_seg(&mut self.segs, &mut self.seg_cells, a, b, SegKind::Frame);
                }
            }
        }
        if snap.area_mid {
            for id in model.areas.ids() {
                let pts = model.area_points(id);
                if pts.len() < 3 || !pts.iter().all(|p| inside(*p)) {
                    continue;
                }
                for k in 0..pts.len() {
                    let m = midpoint(v3(pts[k]), v3(pts[(k + 1) % pts.len()]));
                    add_pt(&mut self.pts, &mut self.pt_cells, m.to_array(), SnapKind::EdgeMidpoint);
                }
            }
        }
        if snap.intersections || snap.guides {
            for line in crate::viewport::grid_lines(state) {
                add_seg(&mut self.segs, &mut self.seg_cells, line.a, line.b, SegKind::Grid);
            }
        }
        if snap.guides {
            let (reach, bounds) = (guide_reach(state), scene_box(state));
            for g in visible_guides(state) {
                if let Some((a, b)) = guide_extent(g, reach, bounds) {
                    add_seg(&mut self.segs, &mut self.seg_cells, a.to_array(), b.to_array(), SegKind::Guide);
                }
            }
        }
    }

    /// The best object snap near `h` (`None`: nothing within reach).
    fn query(&self, state: &State, rect: Rect, h: Pos2, prev: Option<DVec3>) -> Option<SnapHit> {
        let cam = &state.camera;
        let snap = state.snap;
        let tol = state.model.merge_tolerance();
        let mut best: Option<(f32, SnapHit)> = None;
        let consider = |best: &mut Option<(f32, SnapHit)>, p: DVec3, kind: SnapKind| {
            if cam.depth(rect, p.to_array()) < cam.near_depth(rect) {
                return;
            }
            let Some(s) = cam.project_checked(rect, p.to_array()) else { return };
            let d = s.distance(h);
            if d >= SNAP_PIXELS {
                return;
            }
            let score = d + kind.bias();
            if best.is_none_or(|(b, _)| score < b) {
                *best = Some((score, SnapHit { point: p.to_array(), kind, constrained: false }));
            }
        };
        let mut ids = Vec::new();
        self.pt_cells.near(h, &mut ids);
        for &i in &ids {
            let pt = &self.pts[i as usize];
            if pt.s.distance(h) < SNAP_PIXELS {
                consider(&mut best, pt.p, pt.kind);
            }
        }
        self.seg_cells.near(h, &mut ids);
        let mut near: Vec<(f32, &Seg)> = ids
            .iter()
            .map(|&i| &self.segs[i as usize])
            .map(|s| (segment_distance(h, s.sa, s.sb), s))
            .filter(|(d, _)| *d < SNAP_PIXELS)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(MAX_NEAR);
        for (k, (_, s)) in near.iter().enumerate() {
            for (_, t) in &near[k + 1..] {
                let allowed = match (s.kind, t.kind) {
                    (SegKind::Grid, SegKind::Grid) => false,
                    (SegKind::Guide, _) | (_, SegKind::Guide) => snap.guides,
                    _ => snap.intersections,
                };
                if allowed {
                    if let Some(p) = segment_intersection(s.a, s.b, t.a, t.b, tol) {
                        consider(&mut best, p, SnapKind::Intersection);
                    }
                }
            }
        }
        if let (true, Some(from)) = (snap.perpendicular, prev) {
            for (_, s) in &near {
                if matches!(s.kind, SegKind::Frame | SegKind::Guide) {
                    if let Some(foot) = perpendicular_foot(from, s.a, s.b).filter(|f| f.distance(from) > tol) {
                        consider(&mut best, foot, SnapKind::Perpendicular);
                    }
                }
            }
        }
        if best.is_none() {
            let ray = cam.ray(rect, h);
            for (_, s) in &near {
                let kind = match s.kind {
                    SegKind::Frame if snap.on_line => SnapKind::OnLine,
                    SegKind::Guide if snap.guides => SnapKind::OnGuide,
                    _ => continue,
                };
                consider(&mut best, closest_on_segment(&ray, s.a, s.b), kind);
            }
        }
        best.map(|b| b.1)
    }
}

// ---- drawing plane ----------------------------------------------------------------------

/// The previous point of the drawing in progress (frame start, last area corner, last picked point).
pub fn previous_point(state: &State) -> Option<[f64; 3]> {
    match &state.aids.picking {
        Some(Picking::Guide(p) | Picking::WorkPlane(p)) => return p.last().copied(),
        None => {}
    }
    match state.tool {
        Tool::DrawFrame => state.draw_from,
        Tool::DrawArea => state.area_draft.last().copied(),
        _ => None,
    }
}

/// Automatic work plane level: the level of the previous point while drawing,
/// else the first grid level the pointer ray meets inside the model extents,
/// else the lowest level.
fn auto_level(state: &State, ray: Option<&Ray>) -> f64 {
    if let Some(p) = previous_point(state) {
        return p[2];
    }
    let g = &state.model.grid;
    let lowest = g.z.first().copied().unwrap_or(0.0);
    let Some(ray) = ray else { return lowest };
    let (lo, hi) = scene_box(state);
    let margin = (hi - lo).length().max(1.0) * 0.05;
    let mut best: Option<(f64, f64)> = None;
    for &z in &g.z {
        if ray.dir.z.abs() < 1e-9 {
            break;
        }
        let t = (z - ray.origin.z) / ray.dir.z;
        if state.camera.perspective && t <= 0.0 {
            continue;
        }
        let p = ray.at(t);
        let within = p.x >= lo.x - margin && p.x <= hi.x + margin && p.y >= lo.y - margin && p.y <= hi.y + margin;
        if within && best.is_none_or(|(bt, _)| t < bt) {
            best = Some((t, z));
        }
    }
    best.map_or(lowest, |b| b.1)
}

/// The plane free points lie on: the view plane in plan and elevation, the
/// work plane in 3D (`h`: pointer position, for the automatic level).
pub fn drawing_plane(state: &State, rect: Rect, h: Option<Pos2>) -> Plane {
    if let Some((axis, value)) = state.view.coordinate(&state.model.grid) {
        return Plane::axis_aligned(axis, value);
    }
    let lowest = state.model.grid.z.first().copied().unwrap_or(0.0);
    match state.aids.work_plane {
        WorkPlaneMode::XY(z) => Plane::axis_aligned(2, z),
        WorkPlaneMode::XZ(y) => Plane::axis_aligned(1, y),
        WorkPlaneMode::YZ(x) => Plane::axis_aligned(0, x),
        WorkPlaneMode::Points(p) => Plane::through(p).unwrap_or(Plane::axis_aligned(2, lowest)),
        WorkPlaneMode::Auto => {
            let ray = h.map(|h| state.camera.ray(rect, h));
            Plane::axis_aligned(2, auto_level(state, ray.as_ref()))
        }
    }
}

/// The point on the drawing plane under the pointer, rounded if asked.
pub fn free_point(state: &State, rect: Rect, h: Pos2) -> Option<[f64; 3]> {
    let plane = drawing_plane(state, rect, Some(h));
    let ray = state.camera.ray(rect, h);
    let p = plane.intersect(&ray, state.camera.perspective)?;
    let p = if state.aids.round { plane.round(p, state.aids.increment) } else { p };
    Some(p.to_array())
}

/// The drawing point at the pointer: an object snap, else the free point on
/// the drawing plane; with `shift`, held to 0/45/90° from the previous point.
pub fn locate(state: &State, cache: &mut SnapCache, rect: Rect, h: Pos2, shift: bool) -> Option<SnapHit> {
    cache.ensure(state, rect);
    let prev = previous_point(state).map(v3);
    let mut hit = cache.query(state, rect, h, prev);
    if hit.is_none() {
        hit = free_point(state, rect, h).map(|point| SnapHit { point, kind: SnapKind::WorkPlane, constrained: false });
    }
    let (Some(mut hit), Some(from)) = (hit, prev.filter(|_| shift)) else { return hit };
    let plane = drawing_plane(state, rect, Some(h));
    let mut p = constrain_direction(&plane, from, v3(hit.point), 45.0);
    if state.aids.round && hit.kind == SnapKind::WorkPlane && state.aids.increment > 0.0 {
        let d = p - from;
        let len = d.length();
        if len > 0.0 {
            p = from + d / len * (len / state.aids.increment).round() * state.aids.increment;
        }
    }
    hit.point = p.to_array();
    hit.constrained = true;
    Some(hit)
}

// ---- placing points ---------------------------------------------------------------------

/// Uses `p` as the next point of the active drawing tool (or of the point
/// picking in progress).
pub fn place_point(state: &mut State, p: [f64; 3]) {
    state.aids.typed.clear();
    if state.aids.picking.is_some() {
        pick_point(state, p);
        return;
    }
    let tol = state.model.merge_tolerance();
    match state.tool {
        Tool::Select => {}
        Tool::DrawFrame => match state.draw_from {
            None => state.draw_from = Some(p),
            Some(from) if crate::util::same_point(from, p, tol) => {}
            Some(from) => {
                if let Some(section) = state.active_section {
                    state.edit("Drew frame", |m| {
                        let tol = m.merge_tolerance();
                        let i = m.joint_at_or_add(from, tol);
                        let j = m.joint_at_or_add(p, tol);
                        if m.frame_between(i, j).is_none() {
                            m.add_frame(i, j, section);
                        }
                    });
                    state.draw_from = Some(p);
                } else {
                    state.status = "Define a frame section before drawing".into();
                }
            }
        },
        Tool::DrawJoint => state.edit("Added joint", |m| {
            let tol = m.merge_tolerance();
            m.joint_at_or_add(p, tol);
        }),
        Tool::DrawArea => {
            let draft = &state.area_draft;
            if draft.len() >= 3 && crate::util::same_point(draft[0], p, tol) {
                state.finish_area();
            } else if !draft.iter().any(|q| crate::util::same_point(*q, p, tol)) {
                state.area_draft.push(p);
                if state.area_draft.len() == 4 {
                    state.finish_area();
                }
            }
        }
    }
}

fn pick_point(state: &mut State, p: [f64; 3]) {
    let tol = state.model.merge_tolerance();
    let Some(picking) = &mut state.aids.picking else { return };
    let points = match picking {
        Picking::Guide(v) | Picking::WorkPlane(v) => v,
    };
    if points.iter().any(|q| crate::util::same_point(*q, p, tol)) {
        return;
    }
    points.push(p);
    match picking.clone() {
        Picking::Guide(v) if v.len() == 2 => {
            state.aids.guides.push(Guide { a: v[0], b: v[1] });
            state.aids.picking = None;
            state.status = format!("Added guide line {}", state.aids.guides.len());
        }
        Picking::WorkPlane(v) if v.len() == 3 => {
            let p = [v[0], v[1], v[2]];
            state.aids.picking = None;
            if Plane::through(p).is_some() {
                state.aids.work_plane = WorkPlaneMode::Points(p);
                state.status = "Work plane set through 3 points".into();
            } else {
                state.status = "The 3 points are on one line; the work plane was not changed".into();
            }
        }
        Picking::Guide(_) => state.status = "Guide line: pick the second point".into(),
        Picking::WorkPlane(v) => state.status = format!("Work plane: pick point {} of 3", v.len() + 1),
    }
}

/// Keyboard input for the drawing aids, before the workbench shortcuts:
/// Escape cancels point picking; while drawing a frame, digits and operators
/// build a length, Backspace edits it, Enter draws the frame with that length
/// along the current direction and Escape clears it.
pub fn keys(ctx: &egui::Context, state: &mut State) {
    if state.aids.picking.is_some() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        state.aids.picking = None;
        state.status = "Point picking cancelled".into();
        return;
    }
    if state.tool != Tool::DrawFrame || state.draw_from.is_none() || state.aids.picking.is_some() {
        state.aids.typed.clear();
        return;
    }
    let mut typed = std::mem::take(&mut state.aids.typed);
    ctx.input_mut(|i| {
        i.events.retain(|e| match e {
            egui::Event::Text(t) if t.chars().all(|c| c.is_ascii_digit() || ".+-*/()^ ".contains(c)) && !(typed.is_empty() && t.trim().is_empty()) => {
                typed.push_str(t);
                false
            }
            _ => true,
        })
    });
    if !typed.is_empty() {
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace)) {
            typed.pop();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            typed.clear();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            apply_typed_length(state, &typed);
            return;
        }
    }
    state.aids.typed = typed;
}

/// Draws the frame from the previous point with the typed length along the current direction.
pub fn apply_typed_length(state: &mut State, text: &str) {
    let units = state.units();
    let (Some(from), Some(dir)) = (state.draw_from, state.aids.direction) else {
        state.status = "Point in the direction of the frame, then type its length".into();
        return;
    };
    match crate::expr::eval(text, &state.model.parameters) {
        Ok(v) if v > 0.0 => {
            let len = units.from_display(Quantity::Length, v);
            let p = v3(from) + v3(dir) * len;
            place_point(state, p.to_array());
        }
        Ok(_) => state.status = "The length must be positive".into(),
        Err(e) => state.status = format!("Length '{}': {e}", text.trim()),
    }
}

/// Parses a coordinate entry: `x, y, z` (or `a, b` in the plane of a plan or
/// elevation) or `@dx, dy, dz` relative to the previous point. Values are in
/// display units and may be formulas.
pub fn parse_point(state: &State, text: &str) -> Result<[f64; 3], String> {
    let text = text.trim();
    let (relative, body) = match text.strip_prefix('@') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let units = state.units();
    let vals: Vec<f64> = crate::expr::eval_list(body, &state.model.parameters)?
        .into_iter()
        .map(|v| units.from_display(Quantity::Length, v))
        .collect();
    let plane = state.view.coordinate(&state.model.grid);
    let p = match (vals.len(), plane) {
        (3, _) => DVec3::new(vals[0], vals[1], vals[2]),
        (2, Some((axis, value))) => {
            let pl = Plane::axis_aligned(axis, value);
            if relative { pl.u * vals[0] + pl.v * vals[1] } else { pl.point(vals[0], vals[1]) }
        }
        _ => return Err("Enter x, y, z or @dx, dy, dz".into()),
    };
    if relative {
        let base = previous_point(state).ok_or("No previous point for a relative entry (@)")?;
        Ok((v3(base) + p).to_array())
    } else {
        Ok(p.to_array())
    }
}

// ---- guide lines ------------------------------------------------------------------------

/// Guide line parallel to grid line `axis` = `value` + `offset`, in the plane
/// of the current view (the plane at Z = `level` in the 3D view).
pub fn grid_offset_guide(state: &State, axis: usize, value: f64, offset: f64, level: f64) -> Option<Guide> {
    let plane = match state.view.coordinate(&state.model.grid) {
        Some((a, v)) => (a, v),
        None => (2, level),
    };
    if axis == plane.0 || axis > 2 {
        return None;
    }
    let along = 3 - axis - plane.0;
    let (lo, hi) = scene_box(state);
    let mut a = [0.0; 3];
    a[plane.0] = plane.1;
    a[axis] = value + offset;
    let mut b = a;
    a[along] = lo[along];
    b[along] = if hi[along] - lo[along] > 1e-9 { hi[along] } else { lo[along] + 1.0 };
    Some(Guide { a, b })
}

/// Normal of the plane in which offsets are measured: the view plane, or in
/// 3D the work plane (an XZ plane for members along its normal).
fn offset_normal(state: &State, dir: DVec3) -> DVec3 {
    let n = drawing_plane(state, state.viewport_rect, None).normal();
    if n.cross(dir).length() > 1e-6 { n } else { DVec3::Y }
}

/// Guide line parallel to the segment `a`-`b` at `offset` in the drawing plane.
pub fn parallel_guide(state: &State, a: [f64; 3], b: [f64; 3], offset: f64) -> Option<Guide> {
    let (a, b) = (v3(a), v3(b));
    let dir = (b - a).try_normalize()?;
    let side = offset_normal(state, dir).cross(dir).try_normalize()?;
    Some(Guide { a: (a + side * offset).to_array(), b: (b + side * offset).to_array() })
}

/// Guide line perpendicular to the segment `a`-`b` through the point at `distance` from `a`.
pub fn perpendicular_guide(state: &State, a: [f64; 3], b: [f64; 3], distance: f64) -> Option<Guide> {
    let (a, b) = (v3(a), v3(b));
    let dir = (b - a).try_normalize()?;
    let side = offset_normal(state, dir).cross(dir).try_normalize()?;
    let q = a + dir * distance;
    Some(Guide { a: q.to_array(), b: (q + side).to_array() })
}

// ---- painting ---------------------------------------------------------------------------

struct AidColors {
    marker: Color32,
    guide: Color32,
    plane: Color32,
    text: Color32,
    label_bg: Color32,
}

fn colors(background: Color32) -> AidColors {
    if crate::viewport::luminance(background) < 0.25 {
        AidColors {
            marker: Color32::from_rgb(120, 235, 110),
            guide: Color32::from_rgb(90, 200, 235),
            plane: Color32::from_rgb(110, 160, 230),
            text: Color32::from_rgb(230, 235, 240),
            label_bg: Color32::from_rgba_unmultiplied(20, 26, 34, 225),
        }
    } else {
        AidColors {
            marker: Color32::from_rgb(10, 140, 40),
            guide: Color32::from_rgb(0, 125, 175),
            plane: Color32::from_rgb(60, 110, 190),
            text: Color32::from_rgb(20, 25, 35),
            label_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 230),
        }
    }
}

/// Guide lines as dashed lines (in every window that shows them).
pub fn paint_guides(painter: &Painter, state: &State, rect: Rect) {
    if state.aids.guides.is_empty() {
        return;
    }
    let c = colors(state.background);
    let (reach, bounds) = (guide_reach(state), scene_box(state));
    for g in visible_guides(state) {
        let Some((a, b)) = guide_extent(g, reach, bounds) else { continue };
        if let Some((sa, sb)) = state.camera.project_segment(rect, a.to_array(), b.to_array()) {
            if let Some((sa, sb)) = clip_segment(sa, sb, rect.expand(4.0)) {
                painter.extend(Shape::dashed_line(&[sa, sb], Stroke::new(1.2, c.guide), 9.0, 5.0));
            }
        }
    }
    // Points picked so far for a new guide line or work plane.
    if let Some(Picking::Guide(p) | Picking::WorkPlane(p)) = &state.aids.picking {
        for q in p {
            if let Some(s) = state.camera.project_checked(rect, *q) {
                painter.circle_stroke(s, 4.5, Stroke::new(1.5, c.guide));
            }
        }
    }
}

/// The work plane as a faint rectangle over the model extents (3D window).
pub fn paint_work_plane(painter: &Painter, state: &State, rect: Rect, h: Option<Pos2>) {
    if state.view != ViewPlane::ThreeD || !state.aids.show_work_plane {
        return;
    }
    let plane = drawing_plane(state, rect, h);
    let (lo, hi) = scene_box(state);
    let margin = (hi - lo).length().max(1.0) * 0.06;
    let (lo, hi) = (lo - DVec3::splat(margin), hi + DVec3::splat(margin));
    let (mut a0, mut a1, mut b0, mut b1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for k in 0..8 {
        let corner = DVec3::new([lo.x, hi.x][k & 1], [lo.y, hi.y][(k >> 1) & 1], [lo.z, hi.z][(k >> 2) & 1]);
        let (a, b) = plane.local(corner);
        (a0, a1, b0, b1) = (a0.min(a), a1.max(a), b0.min(b), b1.max(b));
    }
    let corners = [plane.point(a0, b0), plane.point(a1, b0), plane.point(a1, b1), plane.point(a0, b1)];
    let cam = state.camera;
    if corners.iter().any(|p| cam.depth(rect, p.to_array()) < cam.near_depth(rect)) {
        return;
    }
    let pts: Vec<Pos2> = corners.iter().map(|p| cam.project(rect, p.to_array())).collect();
    let c = colors(state.background);
    let mut mesh = egui::Mesh::default();
    for p in &pts {
        mesh.colored_vertex(*p, c.plane.gamma_multiply(0.10));
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
    let mut outline = pts.clone();
    outline.push(pts[0]);
    painter.add(Shape::line(outline, Stroke::new(1.0, c.plane.gamma_multiply(0.7))));
    let units = state.units();
    let f = |v: f64| fmt_num(units.to_display(Quantity::Length, v));
    let n = plane.normal();
    let label = if n.abs().abs_diff_eq(DVec3::Z, 1e-9) {
        format!("Work plane Z = {} {}", f(plane.origin.z), units.length.label())
    } else if n.abs().abs_diff_eq(DVec3::Y, 1e-9) {
        format!("Work plane Y = {} {}", f(plane.origin.y), units.length.label())
    } else if n.abs().abs_diff_eq(DVec3::X, 1e-9) {
        format!("Work plane X = {} {}", f(plane.origin.x), units.length.label())
    } else {
        "Work plane (3 points)".to_string()
    };
    let at = pts.iter().copied().max_by(|a, b| (a.y - a.x * 0.2).total_cmp(&(b.y - b.x * 0.2))).unwrap_or(pts[0]);
    painter.text(at + vec2(6.0, 4.0), Align2::LEFT_TOP, label, FontId::proportional(11.0), c.plane);
}

/// The marker glyph of a snap kind centred at `at`.
pub fn paint_marker(painter: &Painter, at: Pos2, kind: SnapKind, color: Color32) {
    let s = Stroke::new(1.8, color);
    let r = 6.0;
    let line = |a: Vec2, b: Vec2| painter.line_segment([at + a, at + b], s);
    match kind {
        SnapKind::Joint => {
            painter.rect_stroke(Rect::from_center_size(at, Vec2::splat(2.0 * r)), 0.0, s, egui::StrokeKind::Middle);
        }
        SnapKind::End => {
            painter.rect_filled(Rect::from_center_size(at, Vec2::splat(1.5 * r)), 0.0, color);
        }
        SnapKind::Grid => {
            line(vec2(-r - 2.0, 0.0), vec2(r + 2.0, 0.0));
            line(vec2(0.0, -r - 2.0), vec2(0.0, r + 2.0));
            painter.circle_stroke(at, r * 0.6, s);
        }
        SnapKind::Midpoint => {
            let pts = vec![at + vec2(0.0, -r - 1.0), at + vec2(r + 1.0, r), at + vec2(-r - 1.0, r)];
            painter.add(Shape::closed_line(pts, s));
        }
        SnapKind::EdgeMidpoint => {
            // A small filled triangle on a wide bar (the edge).
            let pts = vec![at + vec2(0.0, -r), at + vec2(r * 0.8, r * 0.4), at + vec2(-r * 0.8, r * 0.4)];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
            line(vec2(-r - 4.0, r * 0.4 + 2.5), vec2(r + 4.0, r * 0.4 + 2.5));
        }
        SnapKind::Intersection => {
            line(vec2(-r, -r), vec2(r, r));
            line(vec2(-r, r), vec2(r, -r));
        }
        SnapKind::Perpendicular => {
            line(vec2(-r, r), vec2(r, r));
            line(vec2(-r, r), vec2(-r, -r));
            line(vec2(-r, 0.0), vec2(0.0, 0.0));
            line(vec2(0.0, 0.0), vec2(0.0, r));
        }
        SnapKind::OnLine => {
            // Hourglass: two triangles tip to tip.
            painter.add(Shape::closed_line(vec![at + vec2(-r, -r), at + vec2(r, -r), at + vec2(-r, r), at + vec2(r, r)], s));
        }
        SnapKind::OnGuide => {
            let pts = vec![at + vec2(0.0, -r - 1.0), at + vec2(r + 1.0, 0.0), at + vec2(0.0, r + 1.0), at + vec2(-r - 1.0, 0.0)];
            painter.add(Shape::closed_line(pts, s));
            painter.circle_filled(at, 1.8, color);
        }
        SnapKind::WorkPlane => {
            line(vec2(-r, 0.0), vec2(-2.0, 0.0));
            line(vec2(2.0, 0.0), vec2(r, 0.0));
            line(vec2(0.0, -r), vec2(0.0, -2.0));
            line(vec2(0.0, 2.0), vec2(0.0, r));
        }
    }
}

fn label_box(painter: &Painter, at: Pos2, text: String, c: &AidColors) -> Rect {
    let galley = painter.layout_no_wrap(text, FontId::proportional(11.5), c.text);
    let r = Rect::from_min_size(at, galley.size()).expand2(vec2(4.0, 2.0));
    painter.rect_filled(r, 3.0, c.label_bg);
    painter.rect_stroke(r, 3.0, Stroke::new(0.8, c.marker.gamma_multiply(0.6)), egui::StrokeKind::Inside);
    painter.galley(at, galley, c.text);
    r
}

/// The snap marker, its label and, while drawing a frame, the rubber band
/// readout (length and angle) and the typed length.
pub fn paint_feedback(painter: &Painter, state: &State, rect: Rect, hit: &SnapHit, h: Pos2) {
    let c = colors(state.background);
    let cam = state.camera;
    let Some(sp) = cam.project_checked(rect, hit.point) else { return };
    paint_marker(painter, sp, hit.kind, c.marker);
    let units = state.units();
    let len_label = units.length.label();
    let f = |v: f64| fmt_num(units.to_display(Quantity::Length, v));
    let mut lines = Vec::new();
    let in_2d = state.view != ViewPlane::ThreeD;
    if !(hit.kind == SnapKind::WorkPlane && in_2d && !hit.constrained) {
        let mut text = hit.kind.label().to_string();
        if hit.constrained {
            text = if hit.kind == SnapKind::WorkPlane { "Angle held (Shift)".into() } else { format!("{text}, angle held") };
        }
        lines.push(text);
    }
    if let Some(from) = previous_point(state).filter(|_| state.tool == Tool::DrawFrame || state.aids.picking.is_some()) {
        let (a, b) = (v3(from), v3(hit.point));
        if (b - a).length() > state.model.merge_tolerance() {
            let plane = drawing_plane(state, rect, Some(h));
            let angle = plane_angle(&plane, a, b);
            lines.push(format!("L = {} {len_label}   {}°", f((b - a).length()), fmt_num((angle * 100.0).round() / 100.0)));
        }
    }
    if !state.aids.typed.is_empty() {
        lines.push(format!("Length: {}_  (Enter)", state.aids.typed));
    }
    // Below and right of the pointer, flipped to stay inside the window.
    let font = FontId::proportional(11.5);
    let size = lines.iter().fold(Vec2::ZERO, |acc, t| {
        let g = painter.layout_no_wrap(t.clone(), font.clone(), c.text).size();
        vec2(acc.x.max(g.x + 8.0), acc.y + g.y + 7.0)
    });
    let mut at = h + vec2(18.0, 16.0);
    if at.x + size.x > rect.right() - 2.0 {
        at.x = h.x - 12.0 - size.x;
    }
    if at.y + size.y > rect.bottom() - 2.0 {
        at.y = h.y - 10.0 - size.y;
    }
    for text in lines {
        let r = label_box(painter, at + vec2(4.0, 2.0), text, &c);
        at.y = r.bottom() + 3.0;
    }
}

/// Status line text for a snap: "Midpoint: (3, 0, 3.5) m".
pub fn status_text(state: &State, hit: &SnapHit) -> String {
    let units = state.units();
    let f = |v: f64| fmt_num(units.to_display(Quantity::Length, v));
    let p = hit.point;
    format!("{}: ({}, {}, {}) {}", hit.kind.label(), f(p[0]), f(p[1]), f(p[2]), units.length.label())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn close(a: DVec3, b: [f64; 3]) -> bool {
        (a - v3(b)).length() < 1e-9
    }

    #[test]
    fn intersection_of_segments() {
        let p = segment_intersection(DVec3::new(0.0, 0.0, 0.0), DVec3::new(4.0, 4.0, 0.0), DVec3::new(0.0, 4.0, 0.0), DVec3::new(4.0, 0.0, 0.0), 1e-6);
        assert!(close(p.unwrap(), [2.0, 2.0, 0.0]));
        // T-junction at an end point.
        let p = segment_intersection(DVec3::new(0.0, 0.0, 0.0), DVec3::new(2.0, 0.0, 0.0), DVec3::new(2.0, -1.0, 0.0), DVec3::new(2.0, 1.0, 0.0), 1e-6);
        assert!(close(p.unwrap(), [2.0, 0.0, 0.0]));
        // Parallel, skew and non-overlapping segments do not meet.
        assert!(segment_intersection(DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::new(1.0, 1.0, 0.0), 1e-6).is_none());
        assert!(segment_intersection(DVec3::new(0.0, 0.0, 0.0), DVec3::new(4.0, 0.0, 0.0), DVec3::new(2.0, -1.0, 1.0), DVec3::new(2.0, 1.0, 1.0), 1e-6).is_none());
        assert!(segment_intersection(DVec3::new(0.0, 0.0, 0.0), DVec3::new(1.0, 0.0, 0.0), DVec3::new(2.0, -1.0, 0.0), DVec3::new(2.0, 1.0, 0.0), 1e-6).is_none());
        // In space: a diagonal brace crossing a column.
        let p = segment_intersection(DVec3::new(0.0, 0.0, 0.0), DVec3::new(6.0, 0.0, 6.0), DVec3::new(3.0, 0.0, 0.0), DVec3::new(3.0, 0.0, 10.0), 1e-6);
        assert!(close(p.unwrap(), [3.0, 0.0, 3.0]));
    }

    #[test]
    fn perpendicular_foot_and_midpoint() {
        let foot = perpendicular_foot(DVec3::new(1.0, 3.0, 0.0), DVec3::new(0.0, 0.0, 0.0), DVec3::new(4.0, 0.0, 0.0));
        assert!(close(foot.unwrap(), [1.0, 0.0, 0.0]));
        let foot = perpendicular_foot(DVec3::new(0.0, 0.0, 0.0), DVec3::new(2.0, 0.0, 0.0), DVec3::new(0.0, 2.0, 0.0));
        assert!(close(foot.unwrap(), [1.0, 1.0, 0.0]));
        assert!(perpendicular_foot(DVec3::new(9.0, 3.0, 0.0), DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)).is_none());
        assert!(close(midpoint(DVec3::new(0.0, 2.0, 4.0), DVec3::new(6.0, 2.0, 0.0)), [3.0, 2.0, 2.0]));
    }

    #[test]
    fn closest_point_to_the_pointer_ray() {
        let ray = Ray { origin: DVec3::new(1.5, 7.0, 10.0), dir: DVec3::new(0.0, 0.0, -1.0) };
        let p = closest_on_segment(&ray, DVec3::new(0.0, 7.0, 0.0), DVec3::new(6.0, 7.0, 0.0));
        assert!(close(p, [1.5, 7.0, 0.0]));
        // Clamped to the segment.
        let ray = Ray { origin: DVec3::new(9.0, 7.0, 10.0), dir: DVec3::new(0.0, 0.0, -1.0) };
        assert!(close(closest_on_segment(&ray, DVec3::new(0.0, 7.0, 0.0), DVec3::new(6.0, 7.0, 0.0)), [6.0, 7.0, 0.0]));
    }

    #[test]
    fn planes() {
        let xy = Plane::axis_aligned(2, 3.5);
        let ray = Ray { origin: DVec3::new(1.0, 2.0, 10.0), dir: DVec3::new(0.0, 0.6, -0.8) };
        let p = xy.intersect(&ray, true).unwrap();
        assert!((p.z - 3.5).abs() < 1e-12 && (p.y - (2.0 + 6.5 * 0.75)).abs() < 1e-9);
        assert!(xy.intersect(&Ray { origin: DVec3::ZERO, dir: DVec3::X }, false).is_none());
        assert!(close(xy.round(DVec3::new(1.26, -0.74, 3.5), 0.5), [1.5, -0.5, 3.5]));
        let xz = Plane::axis_aligned(1, 2.0);
        assert!(close(xz.point(3.0, 4.0), [3.0, 2.0, 4.0]));
        // Through three points: a sloping roof plane.
        let roof = Plane::through([[0.0, 0.0, 3.0], [6.0, 0.0, 3.0], [0.0, 4.0, 5.0]]).unwrap();
        assert!(roof.normal().dot(DVec3::new(0.0, 4.0, 2.0)).abs() < 1e-12);
        assert!(Plane::through([[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]).is_none());
        let p = roof.intersect(&Ray { origin: DVec3::new(3.0, 2.0, 20.0), dir: -DVec3::Z }, true).unwrap();
        assert!(close(p, [3.0, 2.0, 4.0]));
    }

    #[test]
    fn angle_constraint() {
        let xy = Plane::axis_aligned(2, 0.0);
        let from = DVec3::ZERO;
        assert!(close(constrain_direction(&xy, from, DVec3::new(4.0, 0.3, 0.0), 45.0), [4.0, 0.0, 0.0]));
        assert!(close(constrain_direction(&xy, from, DVec3::new(0.2, 3.0, 0.0), 45.0), [0.0, 3.0, 0.0]));
        assert!(close(constrain_direction(&xy, from, DVec3::new(2.0, 2.2, 0.0), 45.0), [2.1, 2.1, 0.0]));
        assert!(close(constrain_direction(&xy, from, DVec3::new(-3.0, -0.2, 0.0), 45.0), [-3.0, 0.0, 0.0]));
        assert!((plane_angle(&xy, from, DVec3::new(1.0, 1.0, 0.0)) - 45.0).abs() < 1e-12);
        let xz = Plane::axis_aligned(1, 0.0);
        assert!((plane_angle(&xz, from, DVec3::new(0.0, 0.0, 2.0)) - 90.0).abs() < 1e-12);
    }

    #[test]
    fn clipping_and_buckets() {
        let r = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 100.0));
        let (a, b) = clip_segment(pos2(-50.0, 50.0), pos2(150.0, 50.0), r).unwrap();
        assert_eq!((a, b), (pos2(0.0, 50.0), pos2(100.0, 50.0)));
        assert!(clip_segment(pos2(-50.0, -10.0), pos2(150.0, -10.0), r).is_none());

        let area = Rect::from_min_max(pos2(0.0, 0.0), pos2(640.0, 480.0));
        let mut cells = ScreenBuckets::new(area);
        // A long diagonal and many short segments far away.
        cells.insert_segment(0, pos2(0.0, 0.0), pos2(640.0, 480.0));
        for k in 1..500u32 {
            let x = 400.0 + (k % 20) as f32 * 10.0;
            cells.insert_segment(k, pos2(x, 10.0), pos2(x + 5.0, 12.0));
        }
        cells.insert_point(1000, pos2(321.0, 239.0));
        let mut out = Vec::new();
        cells.near(pos2(330.0, 250.0), &mut out);
        assert!(out.contains(&0) && out.contains(&1000));
        assert!(out.len() <= 3, "{out:?}");
        // Any point within the snap radius of a segment finds it.
        for k in 0..200 {
            let t = k as f32 / 200.0;
            let on = pos2(640.0 * t, 480.0 * t);
            cells.near(on + vec2(SNAP_PIXELS * 0.7, -SNAP_PIXELS * 0.7), &mut out);
            assert!(out.contains(&0), "missed at t = {t}");
        }
    }

    fn plan_state() -> State {
        let mut s = State::new(keystone_core::templates::portal_frame_2d(2, 6.0, 1, 4.0));
        s.view = ViewPlane::ElevationXZ(0);
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        if let Some((yaw, pitch)) = s.view.camera_angles() {
            s.camera.set_view(yaw, pitch);
        }
        s.camera.fit(rect, &[[-1.0, 0.0, -1.0], [13.0, 0.0, 5.0]]);
        s
    }

    #[test]
    fn locate_snaps_by_kind() {
        let mut s = plan_state();
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let mut cache = SnapCache::default();
        s.snap = SnapOptions { joints: true, grid: true, ends_mid: true, intersections: true, perpendicular: true, on_line: true, area_mid: true, guides: true };
        s.tool = Tool::DrawFrame;
        let at = |s: &State, p: [f64; 3]| s.camera.project(rect, p);
        // The beam from (0,0,4) to (6,0,4): midpoint.
        let hit = locate(&s, &mut cache, rect, at(&s, [3.0, 0.0, 4.0]) + vec2(3.0, 2.0), false).unwrap();
        assert_eq!(hit.kind, SnapKind::Midpoint);
        assert!(close(v3(hit.point), [3.0, 0.0, 4.0]));
        // A joint beats the grid point at the same place.
        let hit = locate(&s, &mut cache, rect, at(&s, [6.0, 0.0, 4.0]), false).unwrap();
        assert_eq!(hit.kind, SnapKind::Joint);
        // On the beam away from special points.
        let hit = locate(&s, &mut cache, rect, at(&s, [1.3, 0.0, 4.0]) + vec2(0.0, 3.0), false).unwrap();
        assert_eq!(hit.kind, SnapKind::OnLine);
        assert!((hit.point[0] - 1.3).abs() < 0.05 && (hit.point[2] - 4.0).abs() < 1e-9);
        // Free point in the view plane, rounded.
        s.aids.round = true;
        s.aids.increment = 0.5;
        let hit = locate(&s, &mut cache, rect, at(&s, [2.3, 0.0, 1.9]), false).unwrap();
        assert_eq!(hit.kind, SnapKind::WorkPlane);
        assert!(close(v3(hit.point), [2.5, 0.0, 2.0]));
        // Perpendicular foot from a previous point onto the beam.
        s.draw_from = Some([1.0, 0.0, 1.5]);
        s.aids.round = false;
        let hit = locate(&s, &mut cache, rect, at(&s, [1.0, 0.0, 4.0]) + vec2(2.0, 0.0), false).unwrap();
        assert_eq!(hit.kind, SnapKind::Perpendicular);
        assert!(close(v3(hit.point), [1.0, 0.0, 4.0]));
        // Shift holds the direction to 0/45/90 degrees.
        let hit = locate(&s, &mut cache, rect, at(&s, [3.0, 0.0, 1.8]), true).unwrap();
        assert!(hit.constrained);
        assert!((hit.point[2] - 1.5).abs() < 1e-9, "{:?}", hit.point);
        // A guide line crossing the beam gives an intersection.
        s.draw_from = None;
        s.aids.guides.push(Guide { a: [4.5, 0.0, 0.0], b: [4.5, 0.0, 1.0] });
        let hit = locate(&s, &mut cache, rect, at(&s, [4.5, 0.0, 4.0]) + vec2(2.0, -2.0), false).unwrap();
        assert_eq!(hit.kind, SnapKind::Intersection);
        assert!(close(v3(hit.point), [4.5, 0.0, 4.0]));
        let hit = locate(&s, &mut cache, rect, at(&s, [4.5, 0.0, 2.2]) + vec2(3.0, 0.0), false).unwrap();
        assert_eq!(hit.kind, SnapKind::OnGuide);
        // Toggles are honoured.
        s.snap.on_line = false;
        s.snap.guides = false;
        let hit = locate(&s, &mut cache, rect, at(&s, [1.3, 0.0, 4.0]) + vec2(0.0, 3.0), false).unwrap();
        assert_eq!(hit.kind, SnapKind::WorkPlane);
    }

    #[test]
    fn coordinate_entry() {
        let mut s = plan_state();
        s.model.parameters.insert("span".into(), 6.0);
        assert_eq!(parse_point(&s, "1, 0, span/2").unwrap(), [1.0, 0.0, 3.0]);
        assert_eq!(parse_point(&s, "2, 3").unwrap(), [2.0, 0.0, 3.0]);
        assert!(parse_point(&s, "@1, 0, 0").is_err());
        s.tool = Tool::DrawFrame;
        s.draw_from = Some([1.0, 0.0, 1.0]);
        assert_eq!(parse_point(&s, "@1, 0, 2").unwrap(), [2.0, 0.0, 3.0]);
        assert!(parse_point(&s, "1, x").is_err());
    }

    #[test]
    fn index_scales_to_50k_frames() {
        // A 40 x 40 bay, 10 storey space frame (49 610 frames), built directly.
        use keystone_core::{EndOffsets, Frame, Joint, Releases};
        let mut m = keystone_core::templates::blank(40, 5.0, 40, 5.0, 10, 3.5);
        let section = m.sections.first_id().unwrap();
        let n = 41;
        let mut ids = Vec::new();
        for k in 0..=10 {
            for j in 0..n {
                for i in 0..n {
                    let name = (ids.len() + 1).to_string();
                    ids.push(m.joints.insert(Joint::new(name, [i as f64 * 5.0, j as f64 * 5.0, k as f64 * 3.5])));
                }
            }
        }
        let at = |i: usize, j: usize, k: usize| ids[(k * n + j) * n + i];
        let mut pairs = Vec::new();
        for k in 0..=10 {
            for j in 0..n {
                for i in 0..n {
                    if k > 0 {
                        pairs.push((at(i, j, k - 1), at(i, j, k)));
                        if i + 1 < n {
                            pairs.push((at(i, j, k), at(i + 1, j, k)));
                        }
                        if j + 1 < n {
                            pairs.push((at(i, j, k), at(i, j + 1, k)));
                        }
                    }
                }
            }
        }
        for (k, (joint_i, joint_j)) in pairs.into_iter().enumerate() {
            let f = Frame { name: (k + 1).to_string(), joint_i, joint_j, section, angle: 0.0, releases: Releases::NONE, offsets: EndOffsets::default(), auto_select: None };
            m.frames.insert(f);
        }
        let mut s = State::new(m);
        assert!(s.model.frames.len() > 49_000, "{}", s.model.frames.len());
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0));
        let pts: Vec<[f64; 3]> = s.model.joints.values().map(|j| j.position).collect();
        s.camera.fit(rect, &pts);
        s.tool = Tool::DrawFrame;
        s.snap.intersections = true;
        s.snap.ends_mid = true;
        let mut cache = SnapCache::default();
        let start = std::time::Instant::now();
        for k in 0..200 {
            let h = pos2(100.0 + (k * 5) as f32, 400.0 + (k % 7) as f32);
            let _ = locate(&s, &mut cache, rect, h, false);
        }
        assert_eq!(cache.builds, 1, "the index is rebuilt only when the view changes");
        eprintln!("50k frames: build + 200 queries in {:?}", start.elapsed());
    }
}
