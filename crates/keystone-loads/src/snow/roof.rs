//! Roof geometry from the objects that carry a roof's snow (or wind): the
//! plan direction of the ridge, the shape, the pitch of each slope and its
//! horizontal width from eave to ridge.
//!
//! Most roofs have a constant cross-section along the ridge: the roof is
//! then described across the ridge by the plan coordinate `u` (global Y
//! when the ridge runs along X, global X when it runs along Y) as a chain
//! of plane slopes, each level along the ridge. The chain is found from the
//! objects themselves: every area, floor load area and rafter gives a
//! straight piece of the cross-section, purlins give points of it, and
//! pieces on one line join into one slope. The chain is then recognised as
//! * flat (one level slope), monopitch (one slope), duopitch (two slopes
//!   meeting at a ridge);
//! * multi-span: slopes alternating between ridges and valleys, including
//!   sawtooth roofs whose valleys lie at the foot of a vertical step (the
//!   step itself is not part of the roof);
//! * curved: three or more slopes, each flatter than the one before, whose
//!   corners lie on one circle (a cylindrical roof drawn with facets);
//!
//! Other chains are refused (a kink without a ridge or valley, a flat part
//! between slopes, two objects at different heights over the same strip),
//! naming what does not fit.
//!
//! Hipped roofs have no constant cross-section: a rectangle in plan with
//! the eaves at one level all round, a ridge (or apex) inside it, two main
//! slopes falling away from the ridge and two hip ends. They are found when
//! no cross-section fits, from the eave rectangle and the highest points,
//! and every object must lie on one of the four planes.
//!
//! Domes are found last: every point on one sphere centred on a vertical
//! axis (a cap, no more than a hemisphere), the lowest points on one eave
//! ring, points on three levels or more. Their geometry keeps the sphere
//! ([`Dome`]); `u` runs along X through the centre.
//!
//! Every corner of the roof's areas and load areas and every end of its
//! frames must lie on the roof found, which is checked object by object.

use keystone_core::snow::{RidgeAxis, SnowRoof};
use keystone_core::Model;
use serde::Serialize;

/// Plan direction of a ridge (resolved, never `Auto`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Axis {
    X,
    Y,
}

impl Axis {
    /// Index of the plan coordinate across the ridge (`u`).
    pub fn across(self) -> usize {
        match self {
            Self::X => 1,
            Self::Y => 0,
        }
    }

    /// Index of the plan coordinate along the ridge.
    pub fn along(self) -> usize {
        1 - self.across()
    }

    /// Name of the coordinate across the ridge.
    pub fn u_name(self) -> &'static str {
        ["X", "Y"][self.across()]
    }

    /// Name of the coordinate along the ridge.
    pub fn v_name(self) -> &'static str {
        ["X", "Y"][self.along()]
    }
}

/// Roof shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Shape {
    Flat,
    Monopitch,
    Duopitch,
    /// Several spans with valleys between them (duopitch spans, a butterfly
    /// roof, sawtooth roofs).
    MultiSpan,
    /// A cylindrical roof drawn with plane facets.
    Curved,
    /// A hipped roof (four slopes, or a pyramid).
    Hip,
    /// A dome: a spherical cap on a vertical axis, eaves on one level,
    /// drawn with plane facets.
    Dome,
}

impl Shape {
    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "Flat",
            Self::Monopitch => "Monopitch",
            Self::Duopitch => "Duopitch (gable)",
            Self::MultiSpan => "Multi-span (valleys)",
            Self::Curved => "Curved (cylindrical)",
            Self::Hip => "Hipped",
            Self::Dome => "Dome",
        }
    }
}

/// One slope (a flat roof has one slope with pitch 0).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Side {
    /// "−X side", "+Y side", "roof", "slope 2 (falls to +Y)".
    pub name: String,
    /// Plan range across the ridge, `u[0] < u[1]`.
    pub u: [f64; 2],
    /// Pitch α (degrees).
    pub pitch: f64,
    /// Elevation of the low edge (eave or valley) and of the high edge (ridge).
    pub z_eave: f64,
    pub z_ridge: f64,
    /// The high edge is at `u[1]` (else at `u[0]`).
    pub high_at_end: bool,
}

impl Side {
    /// Horizontal distance from eave to ridge (m).
    pub fn width(&self) -> f64 {
        self.u[1] - self.u[0]
    }

    /// Elevation of the slope at `u`.
    pub fn z_at(&self, u: f64) -> f64 {
        let w = self.width();
        if w <= 0.0 {
            return self.z_ridge;
        }
        let t = (u - self.u[0]) / w;
        let (z0, z1) = if self.high_at_end { (self.z_eave, self.z_ridge) } else { (self.z_ridge, self.z_eave) };
        z0 + (z1 - z0) * t
    }

    /// Roof slope as rise over run.
    pub fn slope(&self) -> f64 {
        self.pitch.to_radians().tan()
    }

    /// dz/du (signed: positive when the slope rises towards +u).
    pub fn gradient(&self) -> f64 {
        let w = self.width();
        if w <= 0.0 {
            return 0.0;
        }
        (self.z_ridge - self.z_eave) / w * if self.high_at_end { 1.0 } else { -1.0 }
    }

    /// Elevation at the start (`u[0]`) and the end (`u[1]`).
    pub fn z_ends(&self) -> [f64; 2] {
        if self.high_at_end { [self.z_eave, self.z_ridge] } else { [self.z_ridge, self.z_eave] }
    }

    /// Upward unit normal in global axes for a ridge along `axis`.
    pub fn normal(&self, axis: Axis) -> [f64; 3] {
        let a = self.pitch.to_radians();
        let mut n = [0.0; 3];
        // A slope rising towards +u leans its normal towards −u.
        n[axis.across()] = if self.high_at_end { -a.sin() } else { a.sin() };
        n[2] = a.cos();
        n
    }
}

/// A valley of a multi-span roof: a low point between two slopes, or the
/// foot of a vertical step (sawtooth roof).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Valley {
    /// Plan position across the ridge and elevation of the valley.
    pub u: f64,
    pub z: f64,
    /// The slopes that end in the valley, before and after it (`None`
    /// where the valley lies at the foot of a vertical step).
    pub sides: [Option<usize>; 2],
    /// Plan positions of the high points on either side the valley is
    /// filled from: the far end of each slope, or the top of the step.
    pub ridges: [f64; 2],
    /// Elevations of those high points.
    pub z_ridges: [f64; 2],
}

/// The circle a curved roof's corners lie on, in (u, z).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Arc {
    pub centre: [f64; 2],
    pub radius: f64,
}

impl Arc {
    /// Angle of the tangent to the horizontal at plan position `u` (degrees, 0…90).
    pub fn slope_at(&self, u: f64) -> f64 {
        let x = (u - self.centre[0]).abs().min(self.radius);
        (x / self.radius).asin().to_degrees()
    }

    /// The plan range around the crown where the tangent is at most `beta` degrees.
    pub fn range_within(&self, beta: f64) -> [f64; 2] {
        let half = self.radius * beta.to_radians().sin();
        [self.centre[0] - half, self.centre[0] + half]
    }
}

/// The ridge and ends of a hipped roof (the main slopes are the roof's two sides).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hip {
    /// Plan position of the ridge across it (`u`).
    pub ridge: f64,
    /// Plan range of the ridge along it (`v`); one point for a pyramid.
    pub ridge_v: [f64; 2],
    /// Pitches of the hip ends at the low and the high end along the ridge (degrees).
    pub end_pitch: [f64; 2],
    pub z_eave: f64,
    pub z_ridge: f64,
}

/// A dome: the sphere its facets' corners lie on, centred on a vertical
/// axis, and its eave ring.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Dome {
    /// Plan centre (global X, Y).
    pub centre: [f64; 2],
    /// Plan radius of the eave ring (m).
    pub radius: f64,
    /// Radius of the sphere (m) and the elevation of its centre.
    pub sphere: f64,
    pub z_centre: f64,
    pub z_eave: f64,
    /// Elevation of the highest point of the roof and the plan radius
    /// there (0 at a closed crown; the ring round an opening otherwise).
    pub z_top: f64,
    pub top_radius: f64,
}

impl Dome {
    /// Slope of the tangent to the horizontal at plan radius `r` (degrees).
    pub fn slope_at(&self, r: f64) -> f64 {
        (r / self.sphere).clamp(0.0, 1.0).asin().to_degrees()
    }

    /// Plan radius where the slope is `theta` degrees (at most the eave radius).
    pub fn radius_at(&self, theta: f64) -> f64 {
        (self.sphere * theta.to_radians().sin()).min(self.radius)
    }

    /// Elevation of the crown of the sphere (above an opening too).
    pub fn z_crown(&self) -> f64 {
        self.z_centre + self.sphere
    }

    /// Elevation of the sphere at plan radius `r`.
    pub fn z_at(&self, r: f64) -> f64 {
        self.z_centre + (self.sphere * self.sphere - r * r).max(0.0).sqrt()
    }
}

/// A plane part of a roof in plan, for loads that differ from slope to
/// slope where the slopes are not strips across the ridge (hip ends).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Face {
    pub name: String,
    /// Plan polygon in roof coordinates (u, v).
    pub poly: Vec<[f64; 2]>,
    pub pitch: f64,
    /// Upward unit normal in global axes.
    pub normal: [f64; 3],
    /// The side (strip across the ridge) the face is, if it is one.
    pub side: Option<usize>,
}

/// The geometry of one roof.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RoofGeometry {
    pub axis: Axis,
    pub shape: Shape,
    /// Plan range across the ridge.
    pub u: [f64; 2],
    /// Plan range along the ridge.
    pub along: [f64; 2],
    /// The slopes across the ridge in increasing `u`: one for flat and
    /// monopitch roofs, two for duopitch roofs, more for multi-span and
    /// curved roofs; the two main slopes of a hipped roof.
    pub sides: Vec<Side>,
    /// Geometric tolerance used (m).
    pub tol: f64,
    /// Valleys of a multi-span roof, in increasing `u`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub valleys: Vec<Valley>,
    /// The circle of a curved roof.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arc: Option<Arc>,
    /// The ridge and ends of a hipped roof.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hip: Option<Hip>,
    /// The sphere and eave ring of a dome (its plan is the square round
    /// the eave ring; `u` along X, `v` along Y).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dome: Option<Dome>,
}

impl RoofGeometry {
    /// Plan coordinate across the ridge of a point.
    pub fn u_of(&self, p: [f64; 3]) -> f64 {
        p[self.axis.across()]
    }

    /// Plan coordinate along the ridge of a point.
    pub fn v_of(&self, p: [f64; 3]) -> f64 {
        p[self.axis.along()]
    }

    /// The global plan point (X, Y) of roof coordinates (u, v).
    pub fn plan_point(&self, u: f64, v: f64) -> [f64; 2] {
        let mut q = [0.0; 2];
        q[self.axis.across()] = u;
        q[self.axis.along()] = v;
        q
    }

    /// Elevation of the roof at `u` (the main slopes of a hipped roof; at a
    /// sawtooth step the slope that ends there).
    pub fn z_at(&self, u: f64) -> f64 {
        let s = self.sides.iter().find(|s| u <= s.u[1] + self.tol).unwrap_or(&self.sides[self.sides.len() - 1]);
        s.z_at(u)
    }

    /// Plan coordinate of the ridge of a duopitch roof.
    pub fn ridge(&self) -> Option<f64> {
        (self.shape == Shape::Duopitch).then(|| self.sides[0].u[1])
    }

    /// Plan positions of the ridges between slopes (local high points
    /// inside the roof, the tops of sawtooth steps included).
    pub fn ridges(&self) -> Vec<f64> {
        let mut out = Vec::new();
        for w in self.sides.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            let (za, zb) = (a.z_ends()[1], b.z_ends()[0]);
            let jump = (za - zb).abs() > self.tol;
            if jump || (a.gradient() > 0.0 && b.gradient() < 0.0) {
                out.push(a.u[1]);
            }
        }
        out
    }

    /// Plan area of the roof (m²).
    pub fn plan_area(&self) -> f64 {
        (self.u[1] - self.u[0]) * (self.along[1] - self.along[0])
    }

    /// The plane parts of the roof in plan: one strip per side, or the two
    /// main slopes and the two hip ends of a hipped roof.
    pub fn faces(&self) -> Vec<Face> {
        let (v0, v1) = (self.along[0], self.along[1]);
        let Some(h) = &self.hip else {
            return self
                .sides
                .iter()
                .enumerate()
                .map(|(k, s)| Face {
                    name: s.name.clone(),
                    poly: vec![[s.u[0], v0], [s.u[1], v0], [s.u[1], v1], [s.u[0], v1]],
                    pitch: s.pitch,
                    normal: s.normal(self.axis),
                    side: Some(k),
                })
                .collect();
        };
        let (u0, u1, ur) = (self.u[0], self.u[1], h.ridge);
        let [r0, r1] = h.ridge_v;
        let end = |k: usize| {
            let b = h.end_pitch[k].to_radians();
            let mut n = [0.0; 3];
            // The low end rises towards +v: its normal leans towards −v.
            n[self.axis.along()] = if k == 0 { -b.sin() } else { b.sin() };
            n[2] = b.cos();
            n
        };
        let v_name = self.axis.v_name();
        vec![
            Face { name: self.sides[0].name.clone(), poly: vec![[u0, v0], [ur, r0], [ur, r1], [u0, v1]], pitch: self.sides[0].pitch, normal: self.sides[0].normal(self.axis), side: Some(0) },
            Face { name: self.sides[1].name.clone(), poly: vec![[ur, r0], [u1, v0], [u1, v1], [ur, r1]], pitch: self.sides[1].pitch, normal: self.sides[1].normal(self.axis), side: Some(1) },
            Face { name: format!("−{v_name} hip end"), poly: vec![[u0, v0], [u1, v0], [ur, r0]], pitch: h.end_pitch[0], normal: end(0), side: None },
            Face { name: format!("+{v_name} hip end"), poly: vec![[u1, v1], [u0, v1], [ur, r1]], pitch: h.end_pitch[1], normal: end(1), side: None },
        ]
    }
}

/// One object of a roof with its points.
struct Object {
    name: String,
    pts: Vec<[f64; 3]>,
    /// An area or a load area (a plane surface), not a frame.
    surface: bool,
}

/// The points of a roof's objects, each with the object's name.
pub fn roof_points(model: &Model, roof: &SnowRoof) -> Vec<(String, Vec<[f64; 3]>)> {
    objects(model, roof).into_iter().map(|o| (o.name, o.pts)).collect()
}

fn objects(model: &Model, roof: &SnowRoof) -> Vec<Object> {
    let mut out = Vec::new();
    for &a in &roof.areas {
        if let Some(area) = model.areas.get(a) {
            out.push(Object { name: format!("area '{}'", area.name), pts: model.area_points(a), surface: true });
        }
    }
    for &a in &roof.load_areas {
        if let Some(la) = model.load_areas.get(a) {
            let pts = la.joints.iter().filter_map(|&j| model.joints.get(j)).map(|j| j.position).collect();
            out.push(Object { name: format!("load area '{}'", la.name), pts, surface: true });
        }
    }
    for &f in &roof.frames {
        if let Some(fr) = model.frames.get(f) {
            let pts = [fr.joint_i, fr.joint_j].iter().filter_map(|&j| model.joints.get(j)).map(|j| j.position).collect();
            out.push(Object { name: format!("frame '{}'", fr.name), pts, surface: false });
        }
    }
    out
}

fn side_name(axis: Axis, positive: bool) -> String {
    format!("{}{} side", if positive { "+" } else { "−" }, axis.u_name())
}

fn pitch_of(dz: f64, du: f64) -> f64 {
    (dz / du).atan().to_degrees()
}

/// A straight piece of the cross-section: z linear from `z[0]` at `u[0]` to `z[1]` at `u[1]`.
#[derive(Debug, Clone, Copy)]
struct Piece {
    u: [f64; 2],
    z: [f64; 2],
}

impl Piece {
    fn at(&self, u: f64) -> f64 {
        let w = self.u[1] - self.u[0];
        if w <= 0.0 {
            return self.z[0];
        }
        self.z[0] + (self.z[1] - self.z[0]) * (u - self.u[0]) / w
    }
}

/// The cross-section across a ridge along `axis`: straight pieces in
/// increasing `u` (consecutive pieces may jump at a vertical step).
fn cross_section(objects: &[Object], axis: Axis, tol: f64) -> Result<Vec<Piece>, String> {
    let (a, b) = (axis.across(), axis.along());
    let mut segs: Vec<(Piece, usize)> = Vec::new();
    let mut points: Vec<(f64, f64, usize)> = Vec::new();
    for (k, o) in objects.iter().enumerate() {
        if o.pts.is_empty() {
            continue;
        }
        let (lo, hi) = o.pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| (l.min(p[a]), h.max(p[a])));
        if hi - lo > tol {
            // The heights at the two ends across the ridge must be level along it.
            let end_z = |u: f64| -> Result<f64, String> {
                let zs: Vec<f64> = o.pts.iter().filter(|p| (p[a] - u).abs() <= tol).map(|p| p[2]).collect();
                let (zl, zh) = zs.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &z| (l.min(z), h.max(z)));
                if zh - zl > tol {
                    return Err(format!("{} is not level along {} (a ridge along {} does not fit it)", o.name, ["X", "Y"][b], ["X", "Y"][b]));
                }
                Ok(0.5 * (zl + zh))
            };
            segs.push((Piece { u: [lo, hi], z: [end_z(lo)?, end_z(hi)?] }, k));
        } else if o.surface {
            return Err(format!("{} is vertical or has no extent across a ridge along {}: only roof slopes carry these loads", o.name, ["X", "Y"][b]));
        }
        for p in &o.pts {
            points.push((p[a], p[2], k));
        }
    }
    let mut pieces: Vec<Piece> = Vec::new();
    if segs.is_empty() {
        // Points only (purlins): one height per line along the ridge.
        points.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut clusters: Vec<(f64, f64, usize)> = Vec::new();
        for &(u, z, k) in &points {
            match clusters.last() {
                Some(&(cu, cz, ck)) if (u - cu).abs() <= tol => {
                    if (z - cz).abs() > tol {
                        let (n1, n2) = (&objects[ck].name, &objects[k].name);
                        return Err(if n1 == n2 {
                            format!("{n1} is vertical: only roof slopes carry these loads")
                        } else {
                            format!("{n1} and {n2} are at different heights above the same line along the ridge: not one roof")
                        });
                    }
                }
                _ => clusters.push((u, z, k)),
            }
        }
        if clusters.len() < 2 {
            return Err(format!("the roof has no extent in {} (across a ridge along {})", axis.u_name(), axis.v_name()));
        }
        for w in clusters.windows(2) {
            pieces.push(Piece { u: [w[0].0, w[1].0], z: [w[0].1, w[1].1] });
        }
    } else {
        let mut cuts: Vec<f64> = segs.iter().flat_map(|(s, _)| s.u).collect();
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|x, y| (*x - *y).abs() <= tol);
        for w in cuts.windows(2) {
            let (lo, hi) = (w[0], w[1]);
            let cover: Vec<&(Piece, usize)> = segs.iter().filter(|(s, _)| s.u[0] <= lo + tol && s.u[1] >= hi - tol).collect();
            let Some((first, k0)) = cover.first() else {
                // A gap between objects: the roof runs straight across it.
                pieces.push(Piece { u: [lo, hi], z: [f64::NAN, f64::NAN] });
                continue;
            };
            let (za, zb) = (first.at(lo), first.at(hi));
            for (s, k) in &cover[1..] {
                if (s.at(lo) - za).abs() > tol || (s.at(hi) - zb).abs() > tol {
                    return Err(format!(
                        "{} and {} are at different heights above the same strip of the plan ({} = {:.3}…{:.3} m): not one roof surface; make them separate roofs",
                        objects[*k0].name,
                        objects[*k].name,
                        axis.u_name(),
                        lo,
                        hi
                    ));
                }
            }
            pieces.push(Piece { u: [lo, hi], z: [za, zb] });
        }
        // Fill gaps from the neighbours.
        for i in 0..pieces.len() {
            if pieces[i].z[0].is_nan() {
                let before = (0..i).rev().find(|&j| !pieces[j].z[0].is_nan()).map(|j| pieces[j].z[1]);
                let after = (i + 1..pieces.len()).find(|&j| !pieces[j].z[0].is_nan()).map(|j| pieces[j].z[0]);
                let (za, zb) = (before.or(after).unwrap_or(0.0), after.or(before).unwrap_or(0.0));
                pieces[i].z = [za, zb];
            }
        }
        // Points beyond the surfaces and frames along the ridge.
        let (ulo, uhi) = (pieces[0].u[0], pieces[pieces.len() - 1].u[1]);
        if let Some(&(_, _, k)) = points.iter().find(|p| p.0 < ulo - tol || p.0 > uhi + tol) {
            return Err(format!("{} lies beyond the roof's slopes across the ridge", objects[k].name));
        }
    }
    // Join consecutive pieces on one line.
    let mut out: Vec<Piece> = Vec::new();
    for p in pieces {
        if let Some(last) = out.last_mut() {
            let continuous = (last.z[1] - p.z[0]).abs() <= tol;
            let joined = Piece { u: [last.u[0], p.u[1]], z: [last.z[0], p.z[1]] };
            if continuous && (joined.at(last.u[1]) - last.z[1]).abs() <= tol {
                *last = joined;
                continue;
            }
        }
        out.push(p);
    }
    Ok(out)
}

/// The circle through three points (u, z), if they are not on one line.
fn circle(p: [f64; 2], q: [f64; 2], r: [f64; 2]) -> Option<Arc> {
    let d = 2.0 * (p[0] * (q[1] - r[1]) + q[0] * (r[1] - p[1]) + r[0] * (p[1] - q[1]));
    if d.abs() < 1e-12 {
        return None;
    }
    let s = |a: [f64; 2]| a[0] * a[0] + a[1] * a[1];
    let cu = (s(p) * (q[1] - r[1]) + s(q) * (r[1] - p[1]) + s(r) * (p[1] - q[1])) / d;
    let cz = (s(p) * (r[0] - q[0]) + s(q) * (p[0] - r[0]) + s(r) * (q[0] - p[0])) / d;
    let radius = (p[0] - cu).hypot(p[1] - cz);
    Some(Arc { centre: [cu, cz], radius })
}

/// The geometry of the objects with the ridge along `axis`.
fn fit(objects: &[Object], axis: Axis, tol: f64) -> Result<RoofGeometry, String> {
    let (a, b) = (axis.across(), axis.along());
    let pts: Vec<[f64; 3]> = objects.iter().flat_map(|o| o.pts.iter().copied()).collect();
    let (mut ulo, mut uhi, mut vlo, mut vhi) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for p in &pts {
        ulo = ulo.min(p[a]);
        uhi = uhi.max(p[a]);
        vlo = vlo.min(p[b]);
        vhi = vhi.max(p[b]);
    }
    if uhi - ulo <= tol {
        return Err(format!("the roof has no extent in {} (across a ridge along {})", axis.u_name(), ["X", "Y"][b]));
    }
    let pieces = cross_section(objects, axis, tol)?;
    let side = |name: String, p: &Piece| {
        let rising = p.z[1] >= p.z[0];
        let (ze, zr) = if rising { (p.z[0], p.z[1]) } else { (p.z[1], p.z[0]) };
        Side { name, u: p.u, pitch: pitch_of(zr - ze, p.u[1] - p.u[0]), z_eave: ze, z_ridge: zr, high_at_end: rising }
    };
    let n = pieces.len();
    let gradient = |p: &Piece| (p.z[1] - p.z[0]) / (p.u[1] - p.u[0]);
    let level = |p: &Piece| (p.z[1] - p.z[0]).abs() <= tol;
    let mut valleys = Vec::new();
    let mut arc = None;
    let (shape, sides) = if n == 1 {
        let p = &pieces[0];
        if level(p) {
            let z = p.z[0].max(p.z[1]);
            (Shape::Flat, vec![Side { name: "roof".into(), u: [ulo, uhi], pitch: 0.0, z_eave: z, z_ridge: z, high_at_end: true }])
        } else {
            (Shape::Monopitch, vec![side("roof".into(), p)])
        }
    } else {
        // Classify every joint between slopes.
        #[derive(Debug, PartialEq)]
        enum Joint {
            Ridge,
            Valley,
            StepUp,
            StepDown,
            Kink,
        }
        let mut joints = Vec::new();
        for w in pieces.windows(2) {
            let (p, q) = (&w[0], &w[1]);
            let at = format!("{} = {:.3} m", axis.u_name(), p.u[1]);
            let (gp, gq) = (gradient(p), gradient(q));
            let jump = q.z[0] - p.z[1];
            let j = if jump > tol {
                // A vertical step up: a valley at its foot when the slope before falls into it.
                if gp < 0.0 && !level(p) {
                    Joint::StepUp
                } else {
                    return Err(format!("the roof steps up at {at} after a slope that does not fall towards the step: not a sawtooth roof; make the parts separate roofs"));
                }
            } else if jump < -tol {
                if gq > 0.0 && !level(q) {
                    Joint::StepDown
                } else {
                    return Err(format!("the roof steps down at {at} to a slope that does not rise from the step: not a sawtooth roof; make the parts separate roofs"));
                }
            } else if gp > 0.0 && gq < 0.0 && !level(p) && !level(q) {
                Joint::Ridge
            } else if gp < 0.0 && gq > 0.0 && !level(p) && !level(q) {
                Joint::Valley
            } else {
                Joint::Kink
            };
            joints.push(j);
        }
        let continuous = !joints.iter().any(|j| matches!(j, Joint::StepUp | Joint::StepDown));
        let convex = continuous && pieces.windows(2).all(|w| gradient(&w[1]) < gradient(&w[0]) - 1e-9);
        // A curved roof: three or more facets turning one way, corners on one circle.
        let curved = if n >= 3 && convex {
            let mut corners: Vec<[f64; 2]> = pieces.iter().map(|p| [p.u[0], p.z[0]]).collect();
            corners.push([pieces[n - 1].u[1], pieces[n - 1].z[1]]);
            let c = circle(corners[0], corners[corners.len() / 2], corners[corners.len() - 1]);
            match c {
                Some(c) if corners.iter().all(|p| ((p[0] - c.centre[0]).hypot(p[1] - c.centre[1]) - c.radius).abs() <= tol) && c.centre[1] < pieces.iter().map(|p| p.z[0].min(p.z[1])).fold(f64::INFINITY, f64::min) + c.radius => Some(c),
                _ => {
                    if joints.contains(&Joint::Kink) {
                        return Err(format!(
                            "the slopes turn at {} without a ridge or a valley and their corners are not on one circle: not a recognised roof shape (flat, monopitch, duopitch, multi-span, curved or hipped); make each part its own roof",
                            joints.iter().position(|j| *j == Joint::Kink).map(|k| format!("{} = {:.3} m", axis.u_name(), pieces[k].u[1])).unwrap_or_default()
                        ));
                    }
                    None
                }
            }
        } else {
            None
        };
        if let Some(c) = curved {
            arc = Some(c);
            (Shape::Curved, pieces.iter().enumerate().map(|(k, p)| side(format!("facet {}", k + 1), p)).collect())
        } else if let Some(k) = joints.iter().position(|j| *j == Joint::Kink) {
            return Err(format!(
                "the slope changes at {} = {:.3} m without a ridge or a valley (a broken slope or a flat part between slopes): not a recognised roof shape (flat, monopitch, duopitch, multi-span, curved or hipped); make each part its own roof",
                axis.u_name(),
                pieces[k].u[1]
            ));
        } else if n == 2 && joints[0] == Joint::Ridge {
            (Shape::Duopitch, vec![side(side_name(axis, false), &pieces[0]), side(side_name(axis, true), &pieces[1])])
        } else {
            for (k, j) in joints.iter().enumerate() {
                let (p, q) = (&pieces[k], &pieces[k + 1]);
                let ub = p.u[1];
                match j {
                    Joint::Valley => valleys.push(Valley { u: ub, z: p.z[1], sides: [Some(k), Some(k + 1)], ridges: [p.u[0], q.u[1]], z_ridges: [p.z[0], q.z[1]] }),
                    Joint::StepUp => valleys.push(Valley { u: ub, z: p.z[1], sides: [Some(k), None], ridges: [p.u[0], ub], z_ridges: [p.z[0], q.z[0]] }),
                    Joint::StepDown => valleys.push(Valley { u: ub, z: q.z[0], sides: [None, Some(k + 1)], ridges: [ub, q.u[1]], z_ridges: [p.z[1], q.z[1]] }),
                    _ => {}
                }
            }
            let sides = pieces
                .iter()
                .enumerate()
                .map(|(k, p)| {
                    let falls_to = if p.z[1] >= p.z[0] { "−" } else { "+" };
                    side(format!("slope {} (falls to {falls_to}{})", k + 1, axis.u_name()), p)
                })
                .collect();
            (Shape::MultiSpan, sides)
        }
    };
    let g = RoofGeometry { axis, shape, u: [ulo, uhi], along: [vlo, vhi], sides, tol, valleys, arc, hip: None, dome: None };
    for o in objects {
        let off = |p: &[f64; 3]| {
            g.sides
                .iter()
                .filter(|s| p[a] >= s.u[0] - tol && p[a] <= s.u[1] + tol)
                .map(|s| p[2] - s.z_at(p[a]))
                .fold(f64::INFINITY, |m: f64, d| if d.abs() < m.abs() { d } else { m })
        };
        if let Some(p) = o.pts.iter().find(|p| off(p).abs() > tol) {
            let d = off(p);
            return Err(format!(
                "{} is not on the {} roof found (the point at {:.3}, {:.3}, {:.3} m is {:.3} m off the slope)",
                o.name,
                shape.label().to_lowercase(),
                p[0],
                p[1],
                p[2],
                if d.is_finite() { d } else { p[2] - g.z_at(p[a]) }
            ));
        }
    }
    Ok(g)
}

/// A hipped roof with the ridge along `axis` (or, for `None`, along the
/// longer extent of the highest points): eaves at one level round a plan
/// rectangle, the ridge (or apex) inside it, four plane slopes.
/// `Err((looked_like_a_hip, why))`.
fn fit_hip(objects: &[Object], axis: Option<Axis>, tol: f64) -> Result<RoofGeometry, (bool, String)> {
    let pts: Vec<[f64; 3]> = objects.iter().flat_map(|o| o.pts.iter().copied()).collect();
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in &pts {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    if hi[2] - lo[2] <= tol {
        return Err((false, "the roof is level".into()));
    }
    let top: Vec<&[f64; 3]> = pts.iter().filter(|p| p[2] >= hi[2] - tol).collect();
    let mut tlo = [f64::INFINITY; 2];
    let mut thi = [f64::NEG_INFINITY; 2];
    for p in &top {
        for k in 0..2 {
            tlo[k] = tlo[k].min(p[k]);
            thi[k] = thi[k].max(p[k]);
        }
    }
    let spread = [thi[0] - tlo[0], thi[1] - tlo[1]];
    if spread[0] > tol && spread[1] > tol {
        return Err((false, "the highest points do not lie on one line".into()));
    }
    let axis = axis.unwrap_or(if spread[1] > spread[0] { Axis::Y } else { Axis::X });
    let (a, b) = (axis.across(), axis.along());
    if spread[a] > tol {
        return Err((false, format!("the highest points do not lie on a ridge along {}", axis.v_name())));
    }
    let (u0, u1, v0, v1) = (lo[a], hi[a], lo[b], hi[b]);
    let ur = 0.5 * (tlo[a] + thi[a]);
    let (r0, r1) = (tlo[b], thi[b]);
    if !(ur > u0 + tol && ur < u1 - tol && r0 > v0 + tol && r1 < v1 - tol) {
        return Err((false, "the ridge reaches the edge of the roof (a gable, not a hip)".into()));
    }
    let (ze, zr) = (lo[2], hi[2]);
    let rise = zr - ze;
    let grads = [rise / (ur - u0), rise / (u1 - ur), rise / (r0 - v0), rise / (v1 - r1)];
    let planes = |p: &[f64; 3]| -> [f64; 4] {
        [ze + grads[0] * (p[a] - u0), ze + grads[1] * (u1 - p[a]), ze + grads[2] * (p[b] - v0), ze + grads[3] * (v1 - p[b])]
    };
    let surface = |p: &[f64; 3]| planes(p).iter().copied().fold(f64::INFINITY, f64::min).min(zr);
    let face_names = [side_name(axis, false), side_name(axis, true), format!("−{} hip end", axis.v_name()), format!("+{} hip end", axis.v_name())];
    for o in objects {
        if let Some(p) = o.pts.iter().find(|p| (p[2] - surface(p)).abs() > tol) {
            return Err((
                true,
                format!(
                    "{} is not on the hipped roof found (the point at {:.3}, {:.3}, {:.3} m is {:.3} m off the slopes; eaves at {:.3} m, ridge at {:.3} m)",
                    o.name,
                    p[0],
                    p[1],
                    p[2],
                    p[2] - surface(p),
                    ze,
                    zr
                ),
            ));
        }
        // Every object on one plane.
        if !(0..4).any(|f| o.pts.iter().all(|p| (planes(p)[f] - p[2]).abs() <= tol)) {
            return Err((true, format!("{} crosses a hip line or the ridge of the hipped roof: divide it along the hips so that each part lies on one slope", o.name)));
        }
    }
    let pitch = |g: f64| g.atan().to_degrees();
    let sides = vec![
        Side { name: face_names[0].clone(), u: [u0, ur], pitch: pitch(grads[0]), z_eave: ze, z_ridge: zr, high_at_end: true },
        Side { name: face_names[1].clone(), u: [ur, u1], pitch: pitch(grads[1]), z_eave: ze, z_ridge: zr, high_at_end: false },
    ];
    Ok(RoofGeometry {
        axis,
        shape: Shape::Hip,
        u: [u0, u1],
        along: [v0, v1],
        sides,
        tol,
        valleys: Vec::new(),
        arc: None,
        hip: Some(Hip { ridge: ur, ridge_v: [r0, r1], end_pitch: [pitch(grads[2]), pitch(grads[3])], z_eave: ze, z_ridge: zr }),
        dome: None,
    })
}

/// Solves a small dense linear system by Gaussian elimination with partial pivoting.
fn solve<const N: usize>(mut a: [[f64; N]; N], mut b: [f64; N]) -> Option<[f64; N]> {
    for c in 0..N {
        let p = (c..N).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[p][c].abs() < 1e-12 {
            return None;
        }
        a.swap(c, p);
        b.swap(c, p);
        for r in c + 1..N {
            let f = a[r][c] / a[c][c];
            for k in c..N {
                a[r][k] -= f * a[c][k];
            }
            b[r] -= f * b[c];
        }
    }
    let mut x = [0.0; N];
    for r in (0..N).rev() {
        let s: f64 = (r + 1..N).map(|k| a[r][k] * x[k]).sum();
        x[r] = (b[r] - s) / a[r][r];
    }
    Some(x)
}

/// A dome: every point of the objects on one sphere whose centre is below
/// the lowest points (a cap, not more than a hemisphere), the lowest points
/// on a level ring round the vertical axis, and points on at least three
/// levels (the eave, a ring between and the top: a cone or a pyramid is no
/// dome).
fn fit_dome(objects: &[Object], tol: f64) -> Result<RoofGeometry, String> {
    let mut pts: Vec<[f64; 3]> = Vec::new();
    for p in objects.iter().flat_map(|o| o.pts.iter()) {
        if !pts.iter().any(|q| (0..3).all(|k| (p[k] - q[k]).abs() <= tol)) {
            pts.push(*p);
        }
    }
    if pts.len() < 4 {
        return Err("too few points for a dome".into());
    }
    let n = pts.len() as f64;
    let mean = [0, 1, 2].map(|k| pts.iter().map(|p| p[k]).sum::<f64>() / n);
    // x² + y² + z² = 2a·x + 2b·y + 2c·z + d about the mean point, least squares.
    let mut ata = [[0.0; 4]; 4];
    let mut atb = [0.0; 4];
    for p in &pts {
        let q = [p[0] - mean[0], p[1] - mean[1], p[2] - mean[2]];
        let row = [2.0 * q[0], 2.0 * q[1], 2.0 * q[2], 1.0];
        let rhs = q[0] * q[0] + q[1] * q[1] + q[2] * q[2];
        for i in 0..4 {
            for j in 0..4 {
                ata[i][j] += row[i] * row[j];
            }
            atb[i] += row[i] * rhs;
        }
    }
    let [a, b, c, d] = solve(ata, atb).ok_or("the points lie on one plane")?;
    let radius = (d + a * a + b * b + c * c).max(0.0).sqrt();
    let centre = [a + mean[0], b + mean[1], c + mean[2]];
    for o in objects {
        if let Some(p) = o.pts.iter().find(|p| ((p[0] - centre[0]).hypot(p[1] - centre[1]).hypot(p[2] - centre[2]) - radius).abs() > tol) {
            return Err(format!("{} is not on one sphere with the rest (the point at {:.3}, {:.3}, {:.3} m)", o.name, p[0], p[1], p[2]));
        }
    }
    let r_of = |p: &[f64; 3]| (p[0] - centre[0]).hypot(p[1] - centre[1]);
    let ze = pts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
    let zt = pts.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
    if ze < centre[2] - tol {
        return Err("the dome reaches below its widest circle (more than a hemisphere)".into());
    }
    let mut levels: Vec<f64> = pts.iter().map(|p| p[2]).collect();
    levels.sort_by(f64::total_cmp);
    levels.dedup_by(|x, y| (*x - *y).abs() <= tol);
    if levels.len() < 3 {
        return Err("a dome needs points on three levels or more (the eaves, a ring between and the top)".into());
    }
    let rb = pts.iter().map(r_of).fold(0.0, f64::max);
    if let Some(p) = pts.iter().find(|p| p[2] <= ze + tol && (r_of(p) - rb).abs() > tol) {
        return Err(format!("the lowest points do not form one eave ring round the axis (the point at {:.3}, {:.3}, {:.3} m)", p[0], p[1], p[2]));
    }
    let top_r = pts.iter().filter(|p| p[2] >= zt - tol).map(r_of).fold(0.0, f64::max);
    let dome = Dome { centre: [centre[0], centre[1]], radius: rb, sphere: radius, z_centre: centre[2], z_eave: ze, z_top: zt, top_radius: if top_r <= tol { 0.0 } else { top_r } };
    let rise = dome.z_crown() - ze;
    let secant = (rise / rb).atan().to_degrees();
    let (xc, yc) = (centre[0], centre[1]);
    let sides = vec![
        Side { name: "−X half".into(), u: [xc - rb, xc], pitch: secant, z_eave: ze, z_ridge: dome.z_crown(), high_at_end: true },
        Side { name: "+X half".into(), u: [xc, xc + rb], pitch: secant, z_eave: ze, z_ridge: dome.z_crown(), high_at_end: false },
    ];
    Ok(RoofGeometry {
        axis: Axis::Y,
        shape: Shape::Dome,
        u: [xc - rb, xc + rb],
        along: [yc - rb, yc + rb],
        sides,
        tol,
        valleys: Vec::new(),
        arc: Some(Arc { centre: [xc, centre[2]], radius }),
        hip: None,
        dome: Some(dome),
    })
}

/// Finds the geometry of a roof from its objects.
pub fn geometry(model: &Model, roof: &SnowRoof) -> Result<RoofGeometry, String> {
    let objects = objects(model, roof);
    if objects.is_empty() {
        return Err(format!("roof '{}' has no areas, load areas or frames", roof.name));
    }
    let pts: Vec<[f64; 3]> = objects.iter().flat_map(|o| o.pts.iter().copied()).collect();
    let mut size: f64 = 0.0;
    for k in 0..3 {
        let (lo, hi) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| (l.min(p[k]), h.max(p[k])));
        size = size.max(hi - lo);
    }
    let tol = (1e-4 * size).max(1e-6);
    let wrap = |e: String| format!("roof '{}': {e}", roof.name);
    // A profile along the axis, else a hipped roof with its ridge along it, else a dome.
    let along = |axis: Axis| {
        fit(&objects, axis, tol).or_else(|e| match fit_hip(&objects, Some(axis), tol) {
            Ok(g) => Ok(g),
            Err((looks, eh)) => fit_dome(&objects, tol).map_err(|_| if looks { eh } else { e }),
        })
    };
    match roof.ridge {
        RidgeAxis::X => along(Axis::X).map_err(wrap),
        RidgeAxis::Y => along(Axis::Y).map_err(wrap),
        RidgeAxis::Auto => {
            let x = fit(&objects, Axis::X, tol);
            let y = fit(&objects, Axis::Y, tol);
            match (x, y) {
                (Ok(gx), Ok(gy)) => {
                    // A flat roof fits both: put the ridge along the longer side.
                    if gx.shape != Shape::Flat {
                        Ok(gx)
                    } else if gy.shape != Shape::Flat {
                        Ok(gy)
                    } else if gx.along[1] - gx.along[0] >= gy.along[1] - gy.along[0] {
                        Ok(gx)
                    } else {
                        Ok(gy)
                    }
                }
                (Ok(g), Err(_)) | (Err(_), Ok(g)) => Ok(g),
                (Err(ex), Err(ey)) => match fit_hip(&objects, None, tol) {
                    Ok(g) => Ok(g),
                    Err((looks, eh)) => match fit_dome(&objects, tol) {
                        Ok(g) => Ok(g),
                        Err(_) if looks => Err(wrap(eh)),
                        Err(ed) => Err(wrap(format!("no ridge direction fits (ridge along X: {ex}; along Y: {ey}); not a hipped roof or a dome either ({ed})"))),
                    },
                },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(name: &str, pts: &[[f64; 3]], surface: bool) -> Object {
        Object { name: name.into(), pts: pts.to_vec(), surface }
    }

    /// A rectangle area from (u0, z0) to (u1, z1) across a ridge along X, 0 ≤ x ≤ 6.
    fn strip(name: &str, u0: f64, z0: f64, u1: f64, z1: f64) -> Object {
        obj(name, &[[0.0, u0, z0], [6.0, u0, z0], [6.0, u1, z1], [0.0, u1, z1]], true)
    }

    #[test]
    fn multi_span_and_sawtooth() {
        // Two duopitch spans: eaves at 0 and 20, ridges at 5 and 15, valley at 10.
        let objs = [strip("a", 0.0, 3.0, 5.0, 5.0), strip("b", 5.0, 5.0, 10.0, 3.0), strip("c", 10.0, 3.0, 15.0, 5.0), strip("d", 15.0, 5.0, 20.0, 3.0)];
        let g = fit(&objs, Axis::X, 1e-6).unwrap();
        assert_eq!(g.shape, Shape::MultiSpan);
        assert_eq!(g.sides.len(), 4);
        assert_eq!(g.valleys.len(), 1);
        let v = &g.valleys[0];
        assert_eq!((v.u, v.z, v.sides, v.ridges), (10.0, 3.0, [Some(1), Some(2)], [5.0, 15.0]));
        assert_eq!(g.ridges(), vec![5.0, 15.0]);
        // Sawtooth: each span falls to +Y, a vertical step up between them.
        let objs = [strip("a", 0.0, 6.0, 8.0, 4.0), strip("b", 8.0, 6.0, 16.0, 4.0)];
        let g = fit(&objs, Axis::X, 1e-6).unwrap();
        assert_eq!(g.shape, Shape::MultiSpan);
        assert_eq!(g.valleys, vec![Valley { u: 8.0, z: 4.0, sides: [Some(0), None], ridges: [0.0, 8.0], z_ridges: [6.0, 6.0] }]);
        // A mansard (broken slope) is not recognised.
        let objs = [strip("a", 0.0, 3.0, 2.0, 6.0), strip("b", 2.0, 6.0, 5.0, 7.0), strip("c", 5.0, 7.0, 8.0, 6.0), strip("d", 8.0, 6.0, 10.0, 0.0)];
        let e = fit(&objs, Axis::X, 1e-6).unwrap_err();
        assert!(e.contains("not on one circle"), "{e}");
    }

    #[test]
    fn curved_roof_from_facets() {
        // A barrel of radius 10 centred at (u, z) = (10, 0), facets every 15° from 30° to 150°.
        let pts: Vec<(f64, f64)> = (0..=8).map(|k| (150.0 - 15.0 * k as f64).to_radians()).map(|t| (10.0 + 10.0 * t.cos(), 10.0 * t.sin())).collect();
        let objs: Vec<Object> = pts.windows(2).enumerate().map(|(k, w)| strip(&format!("f{k}"), w[0].0, w[0].1, w[1].0, w[1].1)).collect();
        let g = fit(&objs, Axis::X, 1e-6).unwrap();
        assert_eq!(g.shape, Shape::Curved);
        let c = g.arc.unwrap();
        assert!((c.radius - 10.0).abs() < 1e-9 && (c.centre[0] - 10.0).abs() < 1e-9);
        assert!((c.slope_at(10.0 + 10.0 * 0.5) - 30.0).abs() < 1e-9);
    }

    #[test]
    fn hipped_roof() {
        // 10 × 6 m (x × y), eaves at 3, ridge along X from x = 3 to 7 at y = 3, z = 6: 45° everywhere.
        let (e, r) = (3.0, 6.0);
        let objs = [
            obj("s", &[[0.0, 0.0, e], [10.0, 0.0, e], [7.0, 3.0, r], [3.0, 3.0, r]], true),
            obj("n", &[[10.0, 6.0, e], [0.0, 6.0, e], [3.0, 3.0, r], [7.0, 3.0, r]], true),
            obj("w", &[[0.0, 6.0, e], [0.0, 0.0, e], [3.0, 3.0, r]], true),
            obj("e", &[[10.0, 0.0, e], [10.0, 6.0, e], [7.0, 3.0, r]], true),
        ];
        assert!(fit(&objs, Axis::X, 1e-6).is_err());
        let g = fit_hip(&objs, None, 1e-6).unwrap();
        assert_eq!((g.shape, g.axis), (Shape::Hip, Axis::X));
        let h = g.hip.as_ref().unwrap();
        assert_eq!((h.ridge, h.ridge_v), (3.0, [3.0, 7.0]));
        assert!((h.end_pitch[0] - 45.0).abs() < 1e-9 && (g.sides[1].pitch - 45.0).abs() < 1e-9);
        let faces = g.faces();
        assert_eq!(faces.len(), 4);
        let area: f64 = faces.iter().map(|f| keystone_core::polygon::signed_area(&f.poly).abs()).sum();
        assert!((area - 60.0).abs() < 1e-9);
        // An object across a hip line is refused.
        let bad = [obj("x", &[[0.0, 0.0, e], [10.0, 0.0, e], [10.0, 6.0, e], [0.0, 6.0, e]], true), obj("top", &[[3.0, 3.0, r], [7.0, 3.0, r]], false)];
        assert!(fit_hip(&bad, None, 1e-6).is_err());
    }
}
