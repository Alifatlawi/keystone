//! Free loads: loads on surfaces that are not attached to an object (RFEM 6
//! "free loads"; a wheel or equipment load at any point of a slab, a load
//! along a line that is no edge, a partial rectangle, circle or polygon of
//! load, a snow drift whose edge falls inside a roof panel).
//!
//! A free load is drawn in a global plane (XY, YZ or XZ, its coordinates u
//! and v) and projected along the plane's normal (Z, X or Y) onto the areas
//! it hits: the listed areas, or every area when the list is empty. Five
//! shapes: a concentrated force, a line load between two points (linear
//! from one end to the other), and rectangular, circular and polygonal
//! surface loads, uniform or varying linearly in a direction of the plane
//! (circles also radially from the centre to the rim). Surface and line
//! values are per unit of the load plane (projected, `projected`) or per
//! unit of the loaded surface's true area or length.
//!
//! The analysis integrates the load over the elements of the analysis mesh
//! (`keystone_solver`), with the element shape functions; parts of
//! elements are handled by clipping the load against each element, so the
//! load's resultant is exact. This module holds the definition and the
//! geometry both the analysis and the load summaries use: which areas a
//! load hits ([`FreeLoad::targets`]), how points and line pieces are shared
//! out when they lie on an edge between two areas (each location is loaded
//! once), and quadrature samples of the load over a convex piece of a
//! surface ([`FreeLoad::surface_samples`]) or along a piece of its line
//! ([`FreeLoad::line_samples`]). [`FreeLoad::applied_forces`] sums the load
//! over the target areas (net of openings) as point forces, independently of
//! the analysis mesh, for the model review's load totals.
//!
//! A rectangle may be turned in its plane by [`FreeLoad::rotation`]
//! (about its centre; RFEM's rotation of the rectangle). A concentrated load
//! may be a moment ([`FreeLoad::moment`], RFEM's free concentrated moment)
//! about a global axis or the surface normal. Free loads can also act on
//! floor load areas ([`FreeLoad::load_areas`]): they are carried to the
//! beams with the floor load area's distribution
//! (`keystone_loads::area_to_frame`), not by the analysis.
//!
//! All values are SI: forces N, moments N·m, line loads N/m, surface loads
//! Pa, coordinates m, the rotation in degrees.

use super::frame::LoadDirection;
use crate::ids::{AreaId, LoadAreaId, PatternId};
use crate::polygon::{self, P2, P3};
use serde::{Deserialize, Serialize};

/// The plane a free load is drawn in; it is projected along the plane's
/// normal onto the areas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FreePlane {
    /// Coordinates X, Y; projected along Z (floors, roofs).
    #[default]
    XY,
    /// Coordinates Y, Z; projected along X (walls normal to X).
    YZ,
    /// Coordinates X, Z; projected along Y (walls normal to Y).
    XZ,
}

impl FreePlane {
    pub const ALL: [FreePlane; 3] = [Self::XY, Self::YZ, Self::XZ];

    pub fn label(self) -> &'static str {
        match self {
            Self::XY => "XY (projected along Z)",
            Self::YZ => "YZ (projected along X)",
            Self::XZ => "XZ (projected along Y)",
        }
    }

    /// Global indices of the plane's coordinates u, v and of the projection axis w.
    pub fn axes(self) -> [usize; 3] {
        match self {
            Self::XY => [0, 1, 2],
            Self::YZ => [1, 2, 0],
            Self::XZ => [0, 2, 1],
        }
    }

    /// Names of u, v and w ("X", "Y", "Z").
    pub fn axis_names(self) -> [&'static str; 3] {
        self.axes().map(|k| ["X", "Y", "Z"][k])
    }

    /// The plane coordinates of a point.
    pub fn to2(self, p: P3) -> P2 {
        let [u, v, _] = self.axes();
        [p[u], p[v]]
    }

    /// The point at plane coordinates `q` and coordinate `w` along the projection axis.
    pub fn to3(self, q: P2, w: f64) -> P3 {
        let [u, v, a] = self.axes();
        let mut p = [0.0; 3];
        p[u] = q[0];
        p[v] = q[1];
        p[a] = w;
        p
    }
}

/// A load plane in space: [`FreePlane`] of the global axes, or of a user
/// coordinate system (its origin and axes; RFEM's free loads in a
/// user-defined system). Plane coordinates u, v and the projection
/// coordinate w are then measured along the system's axes from its origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FreeFrame {
    pub plane: FreePlane,
    /// The user system; `None`: the global axes (the computations are then
    /// exactly those of [`FreePlane`]).
    pub system: Option<crate::model::UserAxes>,
}

impl FreeFrame {
    pub fn global(plane: FreePlane) -> Self {
        Self { plane, system: None }
    }

    /// Coordinates of a global point in the frame's system.
    pub fn local(&self, p: P3) -> P3 {
        match &self.system {
            None => p,
            Some(s) => s.point_to_local(p),
        }
    }

    /// Components of a global vector along the frame's system axes.
    pub fn local_vector(&self, v: P3) -> P3 {
        match &self.system {
            None => v,
            Some(s) => s.vector_to_local(v),
        }
    }

    /// The global vector of components `v` along the system's axes.
    pub fn global_vector(&self, v: P3) -> P3 {
        match &self.system {
            None => v,
            Some(s) => s.vector_to_global(v),
        }
    }

    /// The plane coordinates of a global point.
    pub fn to2(&self, p: P3) -> P2 {
        self.plane.to2(self.local(p))
    }

    /// The global point at plane coordinates `q` and coordinate `w` along
    /// the projection axis.
    pub fn to3(&self, q: P2, w: f64) -> P3 {
        let l = self.plane.to3(q, w);
        match &self.system {
            None => l,
            Some(s) => s.point_to_global(l),
        }
    }

    /// The coordinate of a global point along the projection axis.
    pub fn w_of(&self, p: P3) -> f64 {
        self.local(p)[self.plane.axes()[2]]
    }

    /// The global unit vector of the projection axis.
    pub fn projection_axis(&self) -> P3 {
        let mut e = [0.0; 3];
        e[self.plane.axes()[2]] = 1.0;
        self.global_vector(e)
    }

    /// The global unit vector of a load direction: X, Y, Z along the
    /// system's axes, gravity global −Z; `None` for local directions.
    pub fn direction_vector(&self, d: LoadDirection) -> Option<P3> {
        d.vector_in(self.system.as_ref().map(|s| &s.axes))
    }
}

/// The shape of a free load, in the coordinates of its plane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FreeShape {
    /// Concentrated force (N) at a point.
    Point { at: P2 },
    /// Line load (N/m) from `from` to `to`, `values[0]` at `from` and
    /// `values[1]` at `to`, linear in between.
    Line { from: P2, to: P2 },
    /// Rectangle with opposite corners `from` and `to`, sides along u and v.
    Rectangle { from: P2, to: P2 },
    /// Circle of `radius` about `centre`.
    Circle { centre: P2, radius: f64 },
    /// A simple polygon (no crossing edges), at least three corners.
    Polygon { points: Vec<P2> },
}

impl FreeShape {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Point { .. } => "Concentrated",
            Self::Line { .. } => "Line",
            Self::Rectangle { .. } => "Rectangular",
            Self::Circle { .. } => "Circular",
            Self::Polygon { .. } => "Polygon",
        }
    }

    pub fn is_surface(&self) -> bool {
        matches!(self, Self::Rectangle { .. } | Self::Circle { .. } | Self::Polygon { .. })
    }
}

/// How a surface load's value varies over its shape.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum FreeVariation {
    /// `values[0]` everywhere.
    #[default]
    Uniform,
    /// Linear along the direction from `from` to `to`: `values[0]` on the
    /// line through `from` normal to it, `values[1]` on the one through
    /// `to`, extended beyond (RFEM "linear in X / Y").
    Linear { from: P2, to: P2 },
    /// Circles: `values[0]` at the centre, `values[1]` at the rim.
    Radial,
}

impl FreeVariation {
    pub fn is_uniform(&self) -> bool {
        *self == Self::Uniform
    }
}

/// The load directions a free load can act in: the global ones and the
/// normal of the loaded surface (its local 3).
pub const FREE_DIRECTIONS: [LoadDirection; 5] =
    [LoadDirection::Gravity, LoadDirection::GlobalX, LoadDirection::GlobalY, LoadDirection::GlobalZ, LoadDirection::Local3];

/// A free load (see the module documentation).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FreeLoad {
    pub pattern: PatternId,
    pub plane: FreePlane,
    pub shape: FreeShape,
    /// Point: [force, unused]; line: the values at its two ends; surfaces:
    /// the value (uniform) or the two values of the variation.
    pub values: [f64; 2],
    #[serde(default, skip_serializing_if = "FreeVariation::is_uniform")]
    pub variation: FreeVariation,
    pub direction: LoadDirection,
    /// Values per unit of the load plane (the area or length projected on
    /// it) rather than per unit of the loaded surface's true area or
    /// length. Not written to files when unset.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub projected: bool,
    /// The areas the load acts on; empty: every area its projection hits.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub areas: Vec<AreaId>,
    /// Limits along the projection axis (m): only areas reaching into this
    /// range take the load (RFEM's acting region; one floor of several
    /// stacked ones). `None`: no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<[f64; 2]>,
    /// A note shown in tables and the viewport ("crane wheel", "drift").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
    /// Rectangles: the rotation in the load plane about the rectangle's
    /// centre (degrees, positive by the right-hand rule about the positive
    /// projection axis Z, X or Y). Not written when zero.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: f64,
    /// Concentrated loads: the value is a moment (N·m) about `direction`
    /// (a global axis, or the surface normal for `Local3`) instead of a
    /// force. Not written when unset.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub moment: bool,
    /// Floor load areas the load acts on (carried to their beams). The load
    /// acts on the listed areas and load areas; with both lists empty, on
    /// every area its projection hits. Not written when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub load_areas: Vec<LoadAreaId>,
    /// The plane, the shape's coordinates, the acting range and the
    /// directions X, Y, Z are those of this user coordinate system (a grid
    /// or coordinate system, by name). Not written when global.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// The axes a free moment can turn about.
pub const FREE_MOMENT_AXES: [LoadDirection; 4] = [LoadDirection::GlobalX, LoadDirection::GlobalY, LoadDirection::GlobalZ, LoadDirection::Local3];

/// An area a free load acts on, projected on the load's plane.
#[derive(Debug, Clone, PartialEq)]
pub struct FreeTarget {
    pub area: AreaId,
    /// The area's outline in plane coordinates (counter-clockwise).
    pub outline: Vec<P2>,
    /// The openings cutting the area, in plane coordinates.
    pub holes: Vec<Vec<P2>>,
    /// A point of the area's mean plane and its unit normal (Newell's, by
    /// the order of the area's joints: the area's local 3).
    pub origin: P3,
    pub normal: P3,
    /// |n·w|: the cosine between the area's normal and the projection axis.
    pub cos: f64,
    /// The load's plane in space.
    pub frame: FreeFrame,
}

/// Areas whose normal is closer than this (as a cosine) to lying in the
/// load plane are edge-on to the projection and take no load.
pub const EDGE_ON: f64 = 1e-6;

impl FreeTarget {
    /// True when `q` lies on the area (boundary included, within `tol`) and
    /// not inside one of its openings.
    pub fn contains(&self, q: P2, tol: f64) -> bool {
        let on = polygon::inside(q, &self.outline) || polygon::boundary_distance(q, &self.outline) <= tol;
        on && !self.holes.iter().any(|h| polygon::inside(q, h) && polygon::boundary_distance(q, h) > tol)
    }

    /// The point of the area's plane above or below plane point `q`.
    pub fn lift(&self, q: P2) -> P3 {
        let [u, v, w] = self.frame.plane.axes();
        let (n, o) = (self.frame.local_vector(self.normal), self.frame.local(self.origin));
        let wq = o[w] - (n[u] * (q[0] - o[u]) + n[v] * (q[1] - o[v])) / n[w];
        self.frame.to3(q, wq)
    }

    /// Ratio of the true length on the area to the projected length of a
    /// line along plane direction `d`.
    pub fn length_factor(&self, d: P2) -> f64 {
        let [u, v, w] = self.frame.plane.axes();
        let n = self.frame.local_vector(self.normal);
        let dw = -(n[u] * d[0] + n[v] * d[1]) / n[w];
        let l2 = d[0].hypot(d[1]);
        if l2 > 0.0 { (d[0] * d[0] + d[1] * d[1] + dw * dw).sqrt() / l2 } else { 1.0 }
    }
}

/// Number of sides of the polygon a circle is integrated as; its radius is
/// scaled so that the polygon has the circle's area.
const CIRCLE_SIDES: usize = 96;

/// Dunavant's 7-point rule, exact for polynomials of degree 5 on a triangle:
/// barycentric coordinates and weights (summing to 1).
const TRIANGLE_RULE: [([f64; 3], f64); 7] = [
    ([1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0], 0.225),
    ([0.059_715_871_789_770, 0.470_142_064_105_115, 0.470_142_064_105_115], 0.132_394_152_788_506),
    ([0.470_142_064_105_115, 0.059_715_871_789_770, 0.470_142_064_105_115], 0.132_394_152_788_506),
    ([0.470_142_064_105_115, 0.470_142_064_105_115, 0.059_715_871_789_770], 0.132_394_152_788_506),
    ([0.797_426_985_353_087, 0.101_286_507_323_456, 0.101_286_507_323_456], 0.125_939_180_544_827),
    ([0.101_286_507_323_456, 0.797_426_985_353_087, 0.101_286_507_323_456], 0.125_939_180_544_827),
    ([0.101_286_507_323_456, 0.101_286_507_323_456, 0.797_426_985_353_087], 0.125_939_180_544_827),
];

/// Three-point Gauss rule on [0, 1] (exact to degree 5).
const LINE_RULE: [(f64, f64); 3] = [(0.112_701_665_379_258_3, 5.0 / 18.0), (0.5, 8.0 / 18.0), (0.887_298_334_620_741_7, 5.0 / 18.0)];

fn lerp2(a: P2, b: P2, t: f64) -> P2 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn dist3(a: P3, b: P3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The polygon counter-clockwise.
pub fn ccw(poly: &[P2]) -> Vec<P2> {
    let mut v = poly.to_vec();
    if polygon::signed_area(&v) < 0.0 {
        v.reverse();
    }
    v
}

/// Sutherland–Hodgman: the part of convex polygon `subject` inside convex
/// polygon `clip` (both counter-clockwise).
pub fn clip_convex(subject: &[P2], clip: &[P2]) -> Vec<P2> {
    let mut out = subject.to_vec();
    let m = clip.len();
    for k in 0..m {
        if out.is_empty() {
            break;
        }
        let (a, b) = (clip[k], clip[(k + 1) % m]);
        let side = |p: P2| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        let input = std::mem::take(&mut out);
        let n = input.len();
        for i in 0..n {
            let (p, q) = (input[i], input[(i + 1) % n]);
            let (sp, sq) = (side(p), side(q));
            if sp >= 0.0 {
                out.push(p);
            }
            if (sp >= 0.0) != (sq >= 0.0) {
                let t = sp / (sp - sq);
                out.push(lerp2(p, q, t));
            }
        }
    }
    out
}

/// Ear-clipping triangulation of a simple polygon (either orientation);
/// the triangles are counter-clockwise.
pub fn triangulate(poly: &[P2]) -> Vec<[P2; 3]> {
    let pts = ccw(poly);
    let mut idx: Vec<usize> = (0..pts.len()).collect();
    let mut out = Vec::new();
    let cross = |a: P2, b: P2, c: P2| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let scale = pts.iter().fold(0.0f64, |s, p| s.max(p[0].abs()).max(p[1].abs())).max(1.0);
    let eps = 1e-14 * scale * scale;
    let mut guard = 0;
    while idx.len() > 3 && guard < 10 * pts.len() * pts.len() + 10 {
        guard += 1;
        let n = idx.len();
        let mut clipped = false;
        for i in 0..n {
            let (ia, ib, ic) = (idx[(i + n - 1) % n], idx[i], idx[(i + 1) % n]);
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            let turn = cross(a, b, c);
            if turn <= eps {
                // A collinear corner without area is dropped; a reflex one is no ear.
                if turn.abs() <= eps {
                    idx.remove(i);
                    clipped = true;
                    break;
                }
                continue;
            }
            let blocked = idx.iter().any(|&k| {
                if k == ia || k == ib || k == ic {
                    return false;
                }
                let p = pts[k];
                cross(a, b, p) >= -eps && cross(b, c, p) >= -eps && cross(c, a, p) >= -eps
            });
            if !blocked {
                out.push([a, b, c]);
                idx.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }
    if idx.len() == 3 {
        let t = [pts[idx[0]], pts[idx[1]], pts[idx[2]]];
        if cross(t[0], t[1], t[2]) > eps {
            out.push(t);
        }
    }
    out
}

impl FreeLoad {
    pub fn new(pattern: PatternId, plane: FreePlane, shape: FreeShape, values: [f64; 2], direction: LoadDirection) -> Self {
        Self {
            pattern,
            plane,
            shape,
            values,
            variation: FreeVariation::Uniform,
            direction,
            projected: false,
            areas: Vec::new(),
            range: None,
            comment: String::new(),
            rotation: 0.0,
            moment: false,
            load_areas: Vec::new(),
            system: None,
        }
    }

    /// The load's plane in space (its user system resolved in `model`; a
    /// system that no longer exists counts as global).
    pub fn frame(&self, model: &crate::Model) -> FreeFrame {
        FreeFrame { plane: self.plane, system: model.load_axes(self.system.as_deref()) }
    }

    /// "Free rectangular", "Free concentrated moment", …
    pub fn type_label(&self) -> String {
        if self.is_moment() {
            return "Free concentrated moment".into();
        }
        format!("Free {}", self.shape.label().to_lowercase())
    }

    /// True for a concentrated moment.
    pub fn is_moment(&self) -> bool {
        self.moment && matches!(self.shape, FreeShape::Point { .. })
    }

    /// True when the load acts on shell areas (listed, or every area hit).
    pub fn acts_on_areas(&self) -> bool {
        !self.areas.is_empty() || self.load_areas.is_empty()
    }

    /// The moment vector of a concentrated moment on a surface with unit
    /// normal `normal` (N·m).
    pub fn moment_vector(&self, frame: &FreeFrame, normal: P3) -> P3 {
        frame.direction_vector(self.direction).unwrap_or(normal).map(|c| c * self.values[0])
    }

    /// What is wrong with the definition, if anything.
    pub fn problem(&self) -> Option<String> {
        let finite2 = |p: &P2| p[0].is_finite() && p[1].is_finite();
        if !self.values.iter().all(|v| v.is_finite()) {
            return Some("the load values must be numbers".into());
        }
        if self.is_moment() {
            if !FREE_MOMENT_AXES.contains(&self.direction) {
                return Some("a free moment turns about a global axis X, Y, Z or the surface normal (local 3)".into());
            }
        } else if !FREE_DIRECTIONS.contains(&self.direction) {
            return Some("a free load acts in a global direction or normal to the surface (local 3)".into());
        }
        if self.moment && !matches!(self.shape, FreeShape::Point { .. }) {
            return Some("only a concentrated load can be a moment".into());
        }
        if !self.rotation.is_finite() {
            return Some("the rotation must be a number".into());
        }
        if let Some(r) = self.range {
            if !(r[0].is_finite() && r[1].is_finite()) {
                return Some("the acting range must be two numbers".into());
            }
        }
        match &self.shape {
            FreeShape::Point { at } if !finite2(at) => return Some("the point's coordinates must be numbers".into()),
            FreeShape::Line { from, to } => {
                if !(finite2(from) && finite2(to)) || (to[0] - from[0]).hypot(to[1] - from[1]) <= 0.0 {
                    return Some("the line needs two different points".into());
                }
            }
            FreeShape::Rectangle { from, to } => {
                if !(finite2(from) && finite2(to)) || (to[0] - from[0]).abs() <= 0.0 || (to[1] - from[1]).abs() <= 0.0 {
                    return Some("the rectangle needs two opposite corners that differ in both coordinates".into());
                }
            }
            FreeShape::Circle { centre, radius } => {
                if !finite2(centre) || !(*radius > 0.0 && radius.is_finite()) {
                    return Some("the circle needs a centre and a positive radius".into());
                }
            }
            FreeShape::Polygon { points } => {
                if points.len() < 3 || !points.iter().all(finite2) {
                    return Some("the polygon needs at least three corners".into());
                }
                let size = points.iter().fold(0.0f64, |s, p| s.max(p[0].abs()).max(p[1].abs())).max(1.0);
                if !polygon::is_simple(points, 1e-9 * size) || polygon::signed_area(points).abs() <= 1e-12 * size * size {
                    return Some("the polygon's edges must not cross and it must enclose an area".into());
                }
            }
            FreeShape::Point { .. } => {}
        }
        match self.variation {
            FreeVariation::Uniform => {}
            FreeVariation::Linear { from, to } => {
                if !self.shape.is_surface() {
                    return Some("only surface loads vary over their shape".into());
                }
                if !(finite2(&from) && finite2(&to)) || (to[0] - from[0]).hypot(to[1] - from[1]) <= 0.0 {
                    return Some("a linear variation needs two different points".into());
                }
            }
            FreeVariation::Radial => {
                if !matches!(self.shape, FreeShape::Circle { .. }) {
                    return Some("only circular loads vary radially".into());
                }
            }
        }
        None
    }

    /// The value of a surface load at plane point `q` (per unit area).
    pub fn value_at(&self, q: P2) -> f64 {
        let [a, b] = self.values;
        match self.variation {
            FreeVariation::Uniform => a,
            FreeVariation::Linear { from, to } => {
                let d = [to[0] - from[0], to[1] - from[1]];
                let l2 = d[0] * d[0] + d[1] * d[1];
                if l2 <= 0.0 {
                    return a;
                }
                let t = ((q[0] - from[0]) * d[0] + (q[1] - from[1]) * d[1]) / l2;
                a + (b - a) * t
            }
            FreeVariation::Radial => match self.shape {
                FreeShape::Circle { centre, radius } if radius > 0.0 => a + (b - a) * (q[0] - centre[0]).hypot(q[1] - centre[1]) / radius,
                _ => a,
            },
        }
    }

    /// The value of a line load at parameter `t` along it (0 at its start).
    pub fn line_value(&self, t: f64) -> f64 {
        self.values[0] + (self.values[1] - self.values[0]) * t
    }

    /// The outline of a surface load (counter-clockwise; a circle as a
    /// polygon of the same area); the corners of a line, the point of a
    /// concentrated load.
    pub fn outline(&self) -> Vec<P2> {
        match &self.shape {
            FreeShape::Point { at } => vec![*at],
            FreeShape::Line { from, to } => vec![*from, *to],
            FreeShape::Rectangle { from, to } => {
                let (u0, u1) = (from[0].min(to[0]), from[0].max(to[0]));
                let (v0, v1) = (from[1].min(to[1]), from[1].max(to[1]));
                let corners = vec![[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
                if self.rotation == 0.0 {
                    return corners;
                }
                let c = [0.5 * (u0 + u1), 0.5 * (v0 + v1)];
                let (s, k) = self.plane_angle().sin_cos();
                corners.into_iter().map(|p| {
                    let d = [p[0] - c[0], p[1] - c[1]];
                    [c[0] + k * d[0] - s * d[1], c[1] + s * d[0] + k * d[1]]
                }).collect()
            }
            FreeShape::Circle { centre, radius } => {
                let n = CIRCLE_SIDES as f64;
                let step = std::f64::consts::TAU / n;
                let r = radius * (std::f64::consts::TAU / (n * step.sin())).sqrt();
                (0..CIRCLE_SIDES).map(|k| {
                    let a = k as f64 * step;
                    [centre[0] + r * a.cos(), centre[1] + r * a.sin()]
                }).collect()
            }
            FreeShape::Polygon { points } => ccw(points),
        }
    }

    /// The rotation as an angle from u towards v (radians): the right-hand
    /// rule about the positive projection axis, whichever way u × v points.
    pub fn plane_angle(&self) -> f64 {
        let sign = match self.plane {
            FreePlane::XY | FreePlane::YZ => 1.0,
            // u × v = X × Z = −Y.
            FreePlane::XZ => -1.0,
        };
        sign * self.rotation.to_radians()
    }

    /// Bounding box of the shape in plane coordinates.
    pub fn bounds(&self) -> (P2, P2) {
        let pts = self.outline();
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for p in pts {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo, hi)
    }

    /// Convex triangles covering a surface load (empty otherwise).
    fn triangles(&self) -> Vec<[P2; 3]> {
        match &self.shape {
            FreeShape::Rectangle { .. } => {
                let o = self.outline();
                vec![[o[0], o[1], o[2]], [o[0], o[2], o[3]]]
            }
            // A fan from the centre: a radial load is linear on each triangle.
            FreeShape::Circle { centre, .. } => {
                let o = self.outline();
                let n = o.len();
                (0..n).map(|k| [*centre, o[k], o[(k + 1) % n]]).collect()
            }
            FreeShape::Polygon { points } => triangulate(points),
            _ => Vec::new(),
        }
    }

    /// Area of a surface load in its plane (0 for points and lines).
    pub fn plane_area(&self) -> f64 {
        self.triangles().iter().map(|t| polygon::signed_area(t)).sum()
    }

    /// Length of a line load in its plane (0 otherwise).
    pub fn plane_length(&self) -> f64 {
        match self.shape {
            FreeShape::Line { from, to } => (to[0] - from[0]).hypot(to[1] - from[1]),
            _ => 0.0,
        }
    }

    /// The load's total in its plane if it all landed on surfaces, per
    /// unit of the plane (N): ∫q dA, ∫q dl or the force.
    pub fn nominal_total(&self) -> f64 {
        match self.shape {
            FreeShape::Point { .. } => self.values[0],
            FreeShape::Line { .. } => 0.5 * (self.values[0] + self.values[1]) * self.plane_length(),
            _ => self.triangles().iter().flat_map(tri_samples).map(|(q, w)| self.value_at(q) * w).sum(),
        }
    }

    /// Quadrature samples (plane point, q·dA in N) of a surface load over
    /// the part of it inside the convex counter-clockwise polygon `piece`,
    /// and the area of that part. Empty for points and lines.
    pub fn surface_samples(&self, piece: &[P2]) -> (Vec<(P2, f64)>, f64) {
        let mut out = Vec::new();
        let mut area = 0.0;
        for t in self.triangles() {
            let c = clip_convex(&t, piece);
            if c.len() < 3 {
                continue;
            }
            for k in 1..c.len() - 1 {
                let tri = [c[0], c[k], c[k + 1]];
                let a = polygon::signed_area(&tri);
                if a <= 0.0 {
                    continue;
                }
                area += a;
                for (q, w) in tri_samples(&tri) {
                    out.push((q, self.value_at(q) * w));
                }
            }
        }
        (out, area)
    }

    /// Quadrature samples (plane point, q·dl in N per projected length) of
    /// a line load between parameters `t0` and `t1` along it.
    pub fn line_samples(&self, t0: f64, t1: f64) -> Vec<(P2, f64)> {
        let FreeShape::Line { from, to } = self.shape else { return Vec::new() };
        let len = (to[0] - from[0]).hypot(to[1] - from[1]) * (t1 - t0);
        LINE_RULE
            .iter()
            .map(|&(s, w)| {
                let t = t0 + (t1 - t0) * s;
                (lerp2(from, to, t), self.line_value(t) * w * len)
            })
            .collect()
    }

    /// The areas the load acts on (the listed ones, or every area), with
    /// their outlines and openings in the load's plane; areas edge-on to
    /// the projection and areas whose outline misses the load's bounding
    /// box are left out.
    pub fn targets(&self, model: &crate::Model) -> Vec<FreeTarget> {
        let (lo, hi) = self.bounds();
        let slack = model.merge_tolerance();
        let ids: Vec<AreaId> = if !self.acts_on_areas() {
            Vec::new()
        } else if self.areas.is_empty() {
            model.areas.ids().collect()
        } else {
            self.areas.iter().copied().filter(|&a| model.areas.contains(a)).collect()
        };
        let mut out = Vec::new();
        let frame = self.frame(model);
        for id in ids {
            let Some(pts) = model.areas[id].joints.iter().map(|&j| model.joints.get(j).map(|x| x.position)).collect::<Option<Vec<_>>>() else { continue };
            let Some(pl) = polygon::PolygonPlane::of_polygon(&pts) else { continue };
            let w = self.plane.axes()[2];
            let cos = frame.local_vector(pl.n)[w].abs();
            if cos < EDGE_ON {
                continue;
            }
            if let Some([r0, r1]) = self.range {
                let (w0, w1) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &p| (a.min(frame.w_of(p)), b.max(frame.w_of(p))));
                if w1 < r0.min(r1) - slack || w0 > r0.max(r1) + slack {
                    continue;
                }
            }
            let outline = ccw(&pts.iter().map(|&p| frame.to2(p)).collect::<Vec<_>>());
            let (mut alo, mut ahi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for p in &outline {
                for k in 0..2 {
                    alo[k] = alo[k].min(p[k]);
                    ahi[k] = ahi[k].max(p[k]);
                }
            }
            if (0..2).any(|k| alo[k] > hi[k] + slack || ahi[k] < lo[k] - slack) {
                continue;
            }
            let holes = model
                .area_openings(id)
                .into_iter()
                .filter_map(|(o, _)| model.opening_points(o))
                .map(|op| ccw(&op.iter().map(|&p| frame.to2(p)).collect::<Vec<_>>()))
                .collect();
            out.push(FreeTarget { area: id, outline, holes, origin: pl.origin, normal: pl.n, cos, frame });
        }
        out
    }

    /// For a concentrated load: the targets that take it (index into
    /// `targets`) at its point. Areas meeting at the point in space (two
    /// panels sharing an edge) take it once; areas at different places
    /// along the projection (stacked floors) each take it.
    pub fn point_hits(&self, targets: &[FreeTarget], tol: f64) -> Vec<usize> {
        let FreeShape::Point { at } = self.shape else { return Vec::new() };
        let mut chosen: Vec<(usize, P3)> = Vec::new();
        for (k, t) in targets.iter().enumerate() {
            if t.contains(at, tol) {
                let p = t.lift(at);
                if chosen.iter().all(|(_, q)| dist3(*q, p) > tol) {
                    chosen.push((k, p));
                }
            }
        }
        chosen.into_iter().map(|(k, _)| k).collect()
    }

    /// For a line load: the pieces (target index, t0, t1) of the line on
    /// each target, parameters along the line. A piece along an edge
    /// shared by two areas goes to one of them; areas at different places
    /// along the projection each take their piece.
    pub fn line_pieces(&self, targets: &[FreeTarget], tol: f64) -> Vec<(usize, f64, f64)> {
        let FreeShape::Line { from, to } = self.shape else { return Vec::new() };
        let len = (to[0] - from[0]).hypot(to[1] - from[1]);
        if len <= 0.0 {
            return Vec::new();
        }
        let mut ts = vec![0.0, 1.0];
        for t in targets {
            for poly in std::iter::once(&t.outline).chain(&t.holes) {
                let n = poly.len();
                for k in 0..n {
                    let (c, d) = (poly[k], poly[(k + 1) % n]);
                    if let Some((s, _)) = polygon::segment_intersection(from, to, c, d) {
                        ts.push(s);
                    }
                    let (dist, s) = polygon::point_segment(c, from, to);
                    if dist <= tol {
                        ts.push(s);
                    }
                }
            }
        }
        ts.sort_by(f64::total_cmp);
        ts.dedup_by(|a, b| (*a - *b) * len <= 1e-9 * len.max(1.0));
        let mut out: Vec<(usize, f64, f64)> = Vec::new();
        for w in ts.windows(2) {
            let (t0, t1) = (w[0], w[1]);
            if (t1 - t0) * len <= 1e-9 * len.max(1.0) {
                continue;
            }
            let m = lerp2(from, to, 0.5 * (t0 + t1));
            let mut chosen: Vec<(usize, P3)> = Vec::new();
            for (k, t) in targets.iter().enumerate() {
                if t.contains(m, tol) {
                    let p = t.lift(m);
                    if chosen.iter().all(|(_, q)| dist3(*q, p) > tol) {
                        chosen.push((k, p));
                    }
                }
            }
            for (k, _) in chosen {
                match out.iter_mut().rev().find(|p| p.0 == k) {
                    Some(p) if (p.2 - t0).abs() <= 1e-12 => p.2 = t1,
                    _ => out.push((k, t0, t1)),
                }
            }
        }
        out
    }

    /// The direction of the force on a surface with unit normal `normal`,
    /// for the load's plane `frame` (its system's X, Y, Z).
    pub fn force_direction(&self, frame: &FreeFrame, normal: P3) -> P3 {
        frame.direction_vector(self.direction).unwrap_or(normal)
    }

    /// The load as point forces (position, force vector) on each area it
    /// acts on, summed over the areas net of their openings, independently
    /// of any mesh (for load totals and their moments).
    pub fn applied_forces(&self, model: &crate::Model) -> Vec<(AreaId, P3, P3)> {
        let tol = model.merge_tolerance();
        let targets = self.targets(model);
        let mut out = Vec::new();
        let mut push = |t: &FreeTarget, q: P2, magnitude: f64| {
            let d = self.force_direction(&t.frame, t.normal);
            out.push((t.area, t.lift(q), d.map(|c| c * magnitude)));
        };
        match &self.shape {
            FreeShape::Point { .. } if self.is_moment() => {}
            FreeShape::Point { at } => {
                for k in self.point_hits(&targets, tol) {
                    push(&targets[k], *at, self.values[0]);
                }
            }
            FreeShape::Line { from, to } => {
                let d = [to[0] - from[0], to[1] - from[1]];
                for (k, t0, t1) in self.line_pieces(&targets, tol) {
                    let t = &targets[k];
                    let factor = if self.projected { 1.0 } else { t.length_factor(d) };
                    for (q, w) in self.line_samples(t0, t1) {
                        push(t, q, w * factor);
                    }
                }
            }
            _ => {
                for t in &targets {
                    let factor = if self.projected { 1.0 } else { 1.0 / t.cos };
                    let holes: Vec<Vec<[P2; 3]>> = t.holes.iter().map(|h| triangulate(h)).collect();
                    for tri in triangulate(&t.outline) {
                        for (q, w) in self.surface_samples(&tri).0 {
                            push(t, q, w * factor);
                        }
                        // Openings: take out the load over their part of the triangle.
                        for h in holes.iter().flatten() {
                            let cut = clip_convex(h, &tri);
                            if cut.len() >= 3 {
                                for (q, w) in self.surface_samples(&cut).0 {
                                    push(t, q, -w * factor);
                                }
                            }
                        }
                    }
                }
            }
        }
        out
    }
}

impl FreeLoad {
    /// A concentrated moment as moment vectors on the areas that take it
    /// (for load totals; empty for other loads).
    pub fn applied_moments(&self, model: &crate::Model) -> Vec<(AreaId, P3)> {
        if !self.is_moment() {
            return Vec::new();
        }
        let targets = self.targets(model);
        self.point_hits(&targets, model.merge_tolerance()).into_iter().map(|k| (targets[k].area, self.moment_vector(&targets[k].frame, targets[k].normal))).collect()
    }

    /// Floor load area `id` projected on the load's plane, when the load
    /// lists it and may reach it (not edge-on, within the acting range).
    /// Its `area` field is a placeholder (`AreaId(u32::MAX)`).
    pub fn load_area_target(&self, model: &crate::Model, id: LoadAreaId) -> Option<FreeTarget> {
        if !self.load_areas.contains(&id) {
            return None;
        }
        let la = model.load_areas.get(id)?;
        let pts = la.joints.iter().map(|&j| model.joints.get(j).map(|x| x.position)).collect::<Option<Vec<_>>>()?;
        let pl = polygon::PolygonPlane::of_polygon(&pts)?;
        let frame = self.frame(model);
        let w = self.plane.axes()[2];
        let cos = frame.local_vector(pl.n)[w].abs();
        if cos < EDGE_ON {
            return None;
        }
        if let Some([r0, r1]) = self.range {
            let slack = model.merge_tolerance();
            let (w0, w1) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &p| (a.min(frame.w_of(p)), b.max(frame.w_of(p))));
            if w1 < r0.min(r1) - slack || w0 > r0.max(r1) + slack {
                return None;
            }
        }
        let outline = ccw(&pts.iter().map(|&p| frame.to2(p)).collect::<Vec<_>>());
        Some(FreeTarget { area: AreaId(u32::MAX), outline, holes: Vec::new(), origin: pl.origin, normal: pl.n, cos, frame })
    }

    /// The load on floor load area `id` as point forces (position, force
    /// vector) at quadrature points, in the same way [`FreeLoad::applied_forces`]
    /// gives them on areas (openings are not taken out here). Empty when the
    /// load does not list the load area, misses it or is a moment.
    pub fn load_area_forces(&self, model: &crate::Model, id: LoadAreaId) -> Vec<(P3, P3)> {
        if self.is_moment() || self.problem().is_some() {
            return Vec::new();
        }
        let Some(t) = self.load_area_target(model, id) else { return Vec::new() };
        let tol = model.merge_tolerance();
        let d = self.force_direction(&t.frame, t.normal);
        let mut out = Vec::new();
        let mut push = |q: P2, magnitude: f64| out.push((t.lift(q), d.map(|c| c * magnitude)));
        let targets = std::slice::from_ref(&t);
        match &self.shape {
            FreeShape::Point { at } => {
                if !self.point_hits(targets, tol).is_empty() {
                    push(*at, self.values[0]);
                }
            }
            FreeShape::Line { from, to } => {
                let dir = [to[0] - from[0], to[1] - from[1]];
                let factor = if self.projected { 1.0 } else { t.length_factor(dir) };
                for (_, t0, t1) in self.line_pieces(targets, tol) {
                    // Pieces short enough that the samples follow the beams' tributary regions.
                    let n = 8;
                    for i in 0..n {
                        let (a, b) = (t0 + (t1 - t0) * i as f64 / n as f64, t0 + (t1 - t0) * (i + 1) as f64 / n as f64);
                        for (q, w) in self.line_samples(a, b) {
                            push(q, w * factor);
                        }
                    }
                }
            }
            _ => {
                let factor = if self.projected { 1.0 } else { 1.0 / t.cos };
                for tri in triangulate(&t.outline) {
                    for piece in subdivide(&tri, 3) {
                        for (q, w) in self.surface_samples(&piece).0 {
                            push(q, w * factor);
                        }
                    }
                }
            }
        }
        out
    }
}

/// Splits a triangle into 4^levels similar triangles (counter-clockwise).
fn subdivide(t: &[P2; 3], levels: u32) -> Vec<Vec<P2>> {
    let mut tris = vec![*t];
    for _ in 0..levels {
        let mut next = Vec::with_capacity(tris.len() * 4);
        for [a, b, c] in tris {
            let (ab, bc, ca) = (lerp2(a, b, 0.5), lerp2(b, c, 0.5), lerp2(c, a, 0.5));
            next.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
        }
        tris = next;
    }
    tris.into_iter().map(|t| t.to_vec()).collect()
}

/// Quadrature samples (point, weight = area share) of a triangle.
fn tri_samples(t: &[P2; 3]) -> impl Iterator<Item = (P2, f64)> + '_ {
    let a = polygon::signed_area(t).abs();
    TRIANGLE_RULE.iter().map(move |&(l, w)| ([l[0] * t[0][0] + l[1] * t[1][0] + l[2] * t[2][0], l[0] * t[0][1] + l[1] * t[1][1] + l[2] * t[2][1]], w * a))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;

    fn slab(m: &mut Model, x: [f64; 2], y: [f64; 2], z: f64) -> AreaId {
        let conc = m.materials.insert(Material::concrete("C", 30e6));
        let sec = m.shell_sections.insert(ShellSection::new("S", conc, ShellKind::Shell, 0.2));
        let j: Vec<JointId> = [[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]].iter().map(|p| m.add_joint([p[0], p[1], z])).collect();
        m.add_area(j, sec)
    }

    fn total(forces: &[(AreaId, P3, P3)]) -> P3 {
        forces.iter().fold([0.0; 3], |s, f| [s[0] + f.2[0], s[1] + f.2[1], s[2] + f.2[2]])
    }

    #[test]
    fn rotated_rectangles_turn_by_the_right_hand_rule() {
        let near = |a: P2, b: P2| (a[0] - b[0]).abs() < 1e-12 && (a[1] - b[1]).abs() < 1e-12;
        // XY: +90° about +Z turns X into Y: the corner (0, 0) of the square about (1, 1) goes to (2, 0).
        let mut l = FreeLoad::new(PatternId(0), FreePlane::XY, FreeShape::Rectangle { from: [0.0, 0.0], to: [2.0, 2.0] }, [1.0, 0.0], LoadDirection::Gravity);
        l.rotation = 90.0;
        assert!(near(l.outline()[0], [2.0, 0.0]), "{:?}", l.outline());
        // XZ (u = X, v = Z): +90° about +Y turns X into −Z: (0, 0) goes to (0, 2).
        l.plane = FreePlane::XZ;
        assert!(near(l.outline()[0], [0.0, 2.0]), "{:?}", l.outline());
        // The area and the total do not change.
        assert!((l.plane_area() - 4.0).abs() < 1e-12 && (l.nominal_total() - 4.0).abs() < 1e-12);
        // A moment is a concentrated load only.
        let mut bad = l.clone();
        bad.moment = true;
        assert!(bad.problem().is_some());
        let mut mo = FreeLoad::new(PatternId(0), FreePlane::XY, FreeShape::Point { at: [0.0, 0.0] }, [1.0, 0.0], LoadDirection::Gravity);
        mo.moment = true;
        assert!(mo.problem().is_some(), "gravity is no axis");
        mo.direction = LoadDirection::Local3;
        assert!(mo.problem().is_none() && mo.type_label() == "Free concentrated moment");
        assert_eq!(mo.moment_vector(&FreeFrame::global(FreePlane::XY), [0.0, 0.0, 1.0]), [0.0, 0.0, 1.0]);
    }

    #[test]
    fn clipping_and_triangulation() {
        let sq = [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
        let c = clip_convex(&sq, &[[1.0, -1.0], [3.0, -1.0], [3.0, 3.0], [1.0, 3.0]]);
        assert!((polygon::signed_area(&c) - 2.0).abs() < 1e-12);
        // An L shape: six corners, four triangles, the right area.
        let l = [[0.0, 0.0], [3.0, 0.0], [3.0, 1.0], [1.0, 1.0], [1.0, 3.0], [0.0, 3.0]];
        let t = triangulate(&l);
        assert_eq!(t.len(), 4);
        let a: f64 = t.iter().map(|t| polygon::signed_area(t)).sum();
        assert!((a - 5.0).abs() < 1e-12);
        // Clockwise input works too.
        let rev: Vec<P2> = l.iter().rev().copied().collect();
        assert!((triangulate(&rev).iter().map(|t| polygon::signed_area(t)).sum::<f64>() - 5.0).abs() < 1e-12);
    }

    #[test]
    fn values_and_totals() {
        let mut l = FreeLoad::new(PatternId(0), FreePlane::XY, FreeShape::Rectangle { from: [0.0, 0.0], to: [4.0, 2.0] }, [1.0, 3.0], LoadDirection::Gravity);
        l.variation = FreeVariation::Linear { from: [0.0, 0.0], to: [4.0, 0.0] };
        assert!((l.value_at([2.0, 1.0]) - 2.0).abs() < 1e-12);
        assert!((l.nominal_total() - 16.0).abs() < 1e-9);
        let c = FreeLoad { variation: FreeVariation::Radial, ..FreeLoad::new(PatternId(0), FreePlane::XY, FreeShape::Circle { centre: [0.0, 0.0], radius: 1.0 }, [3.0, 0.0], LoadDirection::Gravity) };
        // Cone of height 3 over the unit circle: π·r²·h/3 = π.
        assert!((c.nominal_total() - std::f64::consts::PI).abs() < 2e-3, "{}", c.nominal_total());
        let u = FreeLoad { variation: FreeVariation::Uniform, ..c.clone() };
        assert!((u.nominal_total() - 3.0 * std::f64::consts::PI).abs() < 1e-9, "circle polygon keeps the area");
        assert!(l.problem().is_none() && c.problem().is_none());
        let bad = FreeLoad { variation: FreeVariation::Radial, ..l.clone() };
        assert!(bad.problem().is_some());
    }

    #[test]
    fn applied_on_two_panels_and_an_opening() {
        let mut m = Model::new("free");
        let p = m.add_pattern("L", PatternType::Live, 0.0);
        let a = slab(&mut m, [0.0, 4.0], [0.0, 4.0], 3.0);
        let b = slab(&mut m, [4.0, 8.0], [0.0, 4.0], 3.0);
        // A rectangle across the shared edge: 6 m² · 2 kPa.
        let rect = FreeLoad::new(p, FreePlane::XY, FreeShape::Rectangle { from: [3.0, 1.0], to: [6.0, 3.0] }, [2.0e3, 0.0], LoadDirection::Gravity);
        let f = rect.applied_forces(&m);
        assert!((total(&f)[2] + 12.0e3).abs() < 1e-6);
        assert!(f.iter().any(|x| x.0 == a) && f.iter().any(|x| x.0 == b));
        // A point on the shared edge is taken once; a line along it too.
        let pt = FreeLoad::new(p, FreePlane::XY, FreeShape::Point { at: [4.0, 2.0] }, [5.0e3, 0.0], LoadDirection::Gravity);
        assert_eq!(pt.applied_forces(&m).len(), 1);
        let line = FreeLoad::new(p, FreePlane::XY, FreeShape::Line { from: [4.0, -1.0], to: [4.0, 3.0] }, [1.0e3, 1.0e3], LoadDirection::Gravity);
        assert!((total(&line.applied_forces(&m))[2] + 3.0e3).abs() < 1e-6, "3 m of the line on the slabs");
        // An opening in panel a takes out its part.
        let o: Vec<JointId> = [[3.0, 1.5], [3.5, 1.5], [3.5, 2.5], [3.0, 2.5]].iter().map(|q| m.add_joint([q[0], q[1], 3.0])).collect();
        m.add_opening(o);
        assert!((total(&rect.applied_forces(&m))[2] + (12.0e3 - 0.5 * 2.0e3)).abs() < 1e-6);
        // A second floor below takes the point again (stacked areas),
        // unless the acting range leaves it out.
        slab(&mut m, [0.0, 8.0], [0.0, 4.0], 0.0);
        assert_eq!(pt.applied_forces(&m).len(), 2);
        let upper = FreeLoad { range: Some([2.0, 4.0]), ..pt.clone() };
        assert_eq!(upper.applied_forces(&m).len(), 1);
        // Listing the areas limits the load to them.
        let only_b = FreeLoad { areas: vec![b], ..rect.clone() };
        assert!((total(&only_b.applied_forces(&m))[2] + 8.0e3).abs() < 1e-6);
    }

    #[test]
    fn true_area_on_a_pitched_roof() {
        let mut m = Model::new("roof");
        let p = m.add_pattern("S", PatternType::Snow, 0.0);
        let conc = m.materials.insert(Material::concrete("C", 30e6));
        let sec = m.shell_sections.insert(ShellSection::new("S", conc, ShellKind::Shell, 0.2));
        let t = 30f64.to_radians().tan();
        let j: Vec<JointId> = [[0.0, 0.0, 0.0], [6.0, 0.0, 0.0], [6.0, 4.0, 4.0 * t], [0.0, 4.0, 4.0 * t]].iter().map(|&q| m.add_joint(q)).collect();
        m.add_area(j, sec);
        let mut l = FreeLoad::new(p, FreePlane::XY, FreeShape::Rectangle { from: [1.0, 1.0], to: [3.0, 2.0] }, [1.0e3, 0.0], LoadDirection::Gravity);
        l.projected = true;
        assert!((total(&l.applied_forces(&m))[2] + 2.0e3).abs() < 1e-6);
        l.projected = false;
        let c = 30f64.to_radians().cos();
        assert!((total(&l.applied_forces(&m))[2] + 2.0e3 / c).abs() < 1e-6);
        // A line across the slope: per true length.
        let line = FreeLoad::new(p, FreePlane::XY, FreeShape::Line { from: [1.0, 0.0], to: [1.0, 4.0] }, [1.0e3, 1.0e3], LoadDirection::Gravity);
        assert!((total(&line.applied_forces(&m))[2] + 4.0e3 / c).abs() < 1e-6);
        // The lifted point lies on the roof.
        let pt = FreeLoad::new(p, FreePlane::XY, FreeShape::Point { at: [2.0, 2.0] }, [1.0, 0.0], LoadDirection::Gravity);
        let f = pt.applied_forces(&m);
        assert!((f[0].1[2] - 2.0 * t).abs() < 1e-12);
    }
}
