//! Roof geometry from the objects that carry a roof's snow: the plan
//! direction of the ridge, the shape (flat, monopitch, duopitch), the pitch
//! of each slope and its horizontal width from eave to ridge.
//!
//! The roof is described across the ridge by the plan coordinate `u` (global
//! Y when the ridge runs along X, global X when it runs along Y); each slope
//! is a plane that is level along the ridge. Every corner of the roof's areas
//! and load areas and every end of its frames must lie on the slopes, which
//! is checked object by object.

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
}

/// Roof shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Shape {
    Flat,
    Monopitch,
    Duopitch,
}

impl Shape {
    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "Flat",
            Self::Monopitch => "Monopitch",
            Self::Duopitch => "Duopitch (gable)",
        }
    }
}

/// One slope (a flat roof has one slope with pitch 0).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Side {
    /// "−X side", "+Y side" or "roof".
    pub name: String,
    /// Plan range across the ridge, `u[0] < u[1]`.
    pub u: [f64; 2],
    /// Pitch α (degrees).
    pub pitch: f64,
    /// Elevation of the eave and of the high edge (ridge).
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
    /// One side for flat and monopitch roofs, two (low `u` first) for duopitch roofs.
    pub sides: Vec<Side>,
    /// Geometric tolerance used (m).
    pub tol: f64,
}

impl RoofGeometry {
    /// Plan coordinate across the ridge of a point.
    pub fn u_of(&self, p: [f64; 3]) -> f64 {
        p[self.axis.across()]
    }

    /// Elevation of the roof at `u`.
    pub fn z_at(&self, u: f64) -> f64 {
        let s = self.sides.iter().find(|s| u <= s.u[1] + self.tol).unwrap_or(&self.sides[self.sides.len() - 1]);
        s.z_at(u)
    }

    /// Plan coordinate of the ridge of a duopitch roof.
    pub fn ridge(&self) -> Option<f64> {
        (self.shape == Shape::Duopitch).then(|| self.sides[0].u[1])
    }

    /// Plan area of the roof (m²).
    pub fn plan_area(&self) -> f64 {
        (self.u[1] - self.u[0]) * (self.along[1] - self.along[0])
    }
}

/// The points of a roof's objects, each with the object's name.
pub fn roof_points(model: &Model, roof: &SnowRoof) -> Vec<(String, Vec<[f64; 3]>)> {
    let mut out = Vec::new();
    for &a in &roof.areas {
        if let Some(area) = model.areas.get(a) {
            out.push((format!("area '{}'", area.name), model.area_points(a)));
        }
    }
    for &a in &roof.load_areas {
        if let Some(la) = model.load_areas.get(a) {
            let pts = la.joints.iter().filter_map(|&j| model.joints.get(j)).map(|j| j.position).collect();
            out.push((format!("load area '{}'", la.name), pts));
        }
    }
    for &f in &roof.frames {
        if let Some(fr) = model.frames.get(f) {
            let pts = [fr.joint_i, fr.joint_j].iter().filter_map(|&j| model.joints.get(j)).map(|j| j.position).collect();
            out.push((format!("frame '{}'", fr.name), pts));
        }
    }
    out
}

fn side_name(axis: Axis, positive: bool) -> String {
    format!("{}{} side", if positive { "+" } else { "−" }, axis.u_name())
}

/// The geometry of the points with the ridge along `axis`.
fn fit(objects: &[(String, Vec<[f64; 3]>)], axis: Axis, tol: f64) -> Result<RoofGeometry, String> {
    let (a, b) = (axis.across(), axis.along());
    let pts: Vec<[f64; 3]> = objects.iter().flat_map(|o| o.1.iter().copied()).collect();
    let (mut ulo, mut uhi, mut vlo, mut vhi, mut zlo, mut zhi) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for p in &pts {
        ulo = ulo.min(p[a]);
        uhi = uhi.max(p[a]);
        vlo = vlo.min(p[b]);
        vhi = vhi.max(p[b]);
        zlo = zlo.min(p[2]);
        zhi = zhi.max(p[2]);
    }
    if uhi - ulo <= tol {
        return Err(format!("the roof has no extent in {} (across a ridge along {})", axis.u_name(), ["X", "Y"][b]));
    }
    let flat = |name: String| Side { name, u: [ulo, uhi], pitch: 0.0, z_eave: zhi, z_ridge: zhi, high_at_end: true };
    let (shape, sides) = if zhi - zlo <= tol {
        (Shape::Flat, vec![flat("roof".into())])
    } else {
        let top: Vec<f64> = pts.iter().filter(|p| p[2] >= zhi - tol).map(|p| p[a]).collect();
        let (tlo, thi) = top.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &u| (l.min(u), h.max(u)));
        if thi - tlo > tol {
            return Err(format!("the highest points spread {:.3} m across the ridge: not a monopitch or duopitch roof", thi - tlo));
        }
        let ridge = 0.5 * (tlo + thi);
        // The eave elevation at each end of the u range.
        let z_end = |u_end: f64| pts.iter().filter(|p| (p[a] - u_end).abs() <= tol).map(|p| p[2]).fold(f64::INFINITY, f64::min);
        let pitch = |dz: f64, du: f64| (dz / du).atan().to_degrees();
        if ridge <= ulo + tol {
            let ze = z_end(uhi);
            (Shape::Monopitch, vec![Side { name: "roof".into(), u: [ulo, uhi], pitch: pitch(zhi - ze, uhi - ulo), z_eave: ze, z_ridge: zhi, high_at_end: false }])
        } else if ridge >= uhi - tol {
            let ze = z_end(ulo);
            (Shape::Monopitch, vec![Side { name: "roof".into(), u: [ulo, uhi], pitch: pitch(zhi - ze, uhi - ulo), z_eave: ze, z_ridge: zhi, high_at_end: true }])
        } else {
            let (z0, z1) = (z_end(ulo), z_end(uhi));
            (
                Shape::Duopitch,
                vec![
                    Side { name: side_name(axis, false), u: [ulo, ridge], pitch: pitch(zhi - z0, ridge - ulo), z_eave: z0, z_ridge: zhi, high_at_end: true },
                    Side { name: side_name(axis, true), u: [ridge, uhi], pitch: pitch(zhi - z1, uhi - ridge), z_eave: z1, z_ridge: zhi, high_at_end: false },
                ],
            )
        }
    };
    let g = RoofGeometry { axis, shape, u: [ulo, uhi], along: [vlo, vhi], sides, tol };
    for (name, ps) in objects {
        if let Some(p) = ps.iter().find(|p| (p[2] - g.z_at(p[a])).abs() > tol) {
            return Err(format!(
                "{name} is not on the {} roof found (the point at {:.3}, {:.3}, {:.3} m is {:.3} m off the slope)",
                shape.label().to_lowercase(),
                p[0],
                p[1],
                p[2],
                p[2] - g.z_at(p[a])
            ));
        }
    }
    Ok(g)
}

/// Finds the geometry of a roof from its objects.
pub fn geometry(model: &Model, roof: &SnowRoof) -> Result<RoofGeometry, String> {
    let objects = roof_points(model, roof);
    if objects.is_empty() {
        return Err(format!("roof '{}' has no areas, load areas or frames", roof.name));
    }
    let pts: Vec<[f64; 3]> = objects.iter().flat_map(|o| o.1.iter().copied()).collect();
    let mut size: f64 = 0.0;
    for k in 0..3 {
        let (lo, hi) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| (l.min(p[k]), h.max(p[k])));
        size = size.max(hi - lo);
    }
    let tol = (1e-4 * size).max(1e-6);
    let wrap = |e: String| format!("roof '{}': {e}", roof.name);
    match roof.ridge {
        RidgeAxis::X => fit(&objects, Axis::X, tol).map_err(wrap),
        RidgeAxis::Y => fit(&objects, Axis::Y, tol).map_err(wrap),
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
                (Err(ex), Err(ey)) => Err(wrap(format!("no ridge direction fits (ridge along X: {ex}; along Y: {ey})"))),
            }
        }
    }
}
