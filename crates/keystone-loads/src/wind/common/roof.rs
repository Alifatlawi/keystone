//! Roof pressures on a roof's objects, shared by the wind codes.
//!
//! A code describes the pressure on a roof for one wind direction as
//! rectangular zones in plan (zones F, G, H, … of EN 1991-1-4, the distance
//! bands of ASCE 7-22 Figure 27.3-1, or one zone per slope), each with a
//! net pressure p (positive towards the surface). The roof's geometry (ridge,
//! slopes, pitches) is found exactly as for snow
//! ([`crate::snow::roof::geometry`]).
//!
//! The pressure acts normal to the surface on its true area, so each object
//! gets the force per unit area −p·n (n the upward unit normal of its
//! plane) as global X/Y/Z components, which needs no assumption about the
//! object's local axes:
//! * shell areas: uniform area loads per true area;
//! * floor load areas: a uniform load normal to the area (local 3, the
//!   upward normal of a load area) carried to its beams;
//! * frames: rafters (across the ridge) get piecewise uniform line loads
//!   along their length, the integral of the pressure across their
//!   tributary width; purlins (along the ridge) likewise along the ridge,
//!   with the tributary width measured in plan and converted to the true
//!   width of each slope (÷ cos α).
//!
//! Friction zones (EN 1991-1-4 7.5) give a force per unit of true surface
//! area in the wind direction: global area loads on shell areas, global
//! loads on load areas (carried to their beams), and on rafters and purlins
//! the force over their tributary width (true width), as line loads.
//!
//! An area or a load area carries one uniform pressure. Where a zone edge
//! with a change of pressure crosses it, [`ZoneFit`] decides: refuse with
//! the coordinate where to divide it (default), take the pressure of largest
//! magnitude, or the area-weighted mean (same resultant on the object).

use crate::snow::roof::{Axis, RoofGeometry, Side};
use keystone_core::polygon::{PolygonPlane, overlap_moments};
use keystone_core::wind::{WindRoof, ZoneFit};
use keystone_core::{AreaId, AreaLoadKind, FrameId, FrameLoadKind, LoadAreaId, LoadDirection, Model};
use serde::Serialize;

/// One zone of a roof in a pattern: a plan rectangle in roof coordinates
/// (`u` across the ridge, `v` along it) — or a polygon (the zones of a
/// hipped roof) — the external coefficient and the net pressure; or a
/// friction zone with a tangential force per area along the wind.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Zone {
    /// "F", "G", "windward slope", "0 to h/2", …
    pub name: String,
    /// Plan range (the bounding box of the polygon when there is one).
    pub u: [f64; 2],
    pub v: [f64; 2],
    /// External pressure coefficient (Cp or cpe,10; cfr for friction).
    pub cp: f64,
    /// Net design pressure, positive towards the surface (Pa).
    pub p: f64,
    /// Plan polygon in roof coordinates (u, v), when the zone is no rectangle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poly: Option<Vec<[f64; 2]>>,
    /// Friction: force per unit area of the surface (Pa) in the global
    /// horizontal direction `wind` (a unit vector); 0 for a pressure zone.
    pub friction: f64,
    pub wind: [f64; 3],
}

impl Zone {
    /// A rectangular pressure zone.
    pub fn rect(name: impl Into<String>, u: [f64; 2], v: [f64; 2], cp: f64, p: f64) -> Self {
        Self { name: name.into(), u, v, cp, p, ..Default::default() }
    }

    /// A pressure zone on a plan polygon (u, v).
    pub fn polygon(name: impl Into<String>, poly: Vec<[f64; 2]>, cp: f64, p: f64) -> Self {
        let (ul, uh) = poly.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), q| (l.min(q[0]), h.max(q[0])));
        let (vl, vh) = poly.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), q| (l.min(q[1]), h.max(q[1])));
        Self { name: name.into(), u: [ul, uh], v: [vl, vh], cp, p, poly: Some(poly), ..Default::default() }
    }

    /// The zone's plan polygon (u, v).
    pub fn outline(&self) -> Vec<[f64; 2]> {
        match &self.poly {
            Some(p) => p.clone(),
            None => vec![[self.u[0], self.v[0]], [self.u[1], self.v[0]], [self.u[1], self.v[1]], [self.u[0], self.v[1]]],
        }
    }

    /// Plan area (m²).
    pub fn area(&self) -> f64 {
        keystone_core::polygon::signed_area(&self.outline()).abs()
    }

    pub fn is_friction(&self) -> bool {
        self.friction != 0.0
    }

    fn contains(&self, u: f64, v: f64, tol: f64) -> bool {
        match &self.poly {
            Some(p) => keystone_core::polygon::inside([u, v], p) || keystone_core::polygon::boundary_distance([u, v], p) <= tol,
            None => u >= self.u[0] - tol && u <= self.u[1] + tol && v >= self.v[0] - tol && v <= self.v[1] + tol,
        }
    }
}

/// The part of a convex polygon where a·x + b·y ≤ c (Sutherland–Hodgman).
pub fn clip(poly: &[[f64; 2]], a: f64, b: f64, c: f64) -> Vec<[f64; 2]> {
    let n = poly.len();
    let mut out = Vec::new();
    let f = |p: [f64; 2]| a * p[0] + b * p[1] - c;
    for k in 0..n {
        let (p, q) = (poly[k], poly[(k + 1) % n]);
        let (fp, fq) = (f(p), f(q));
        if fp <= 0.0 {
            out.push(p);
        }
        if (fp < 0.0 && fq > 0.0) || (fp > 0.0 && fq < 0.0) {
            let t = fp / (fp - fq);
            out.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]);
        }
    }
    out
}

/// The loads of one pattern on the roofs' objects (global components per
/// true area or length; load areas normal to their plane).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct RoofLoads {
    pub areas: Vec<(AreaId, AreaLoadKind)>,
    pub load_areas: Vec<(LoadAreaId, f64)>,
    pub frames: Vec<(FrameId, FrameLoadKind)>,
    /// Loads on load areas in a global direction per true area (friction,
    /// EN 1991-1-4 7.5), carried to the beams like the normal pressures.
    pub load_areas_global: Vec<(LoadAreaId, LoadDirection, f64)>,
}

impl RoofLoads {
    pub fn is_empty(&self) -> bool {
        self.areas.is_empty() && self.load_areas.is_empty() && self.frames.is_empty() && self.load_areas_global.is_empty()
    }

    pub fn extend(&mut self, other: RoofLoads) {
        self.areas.extend(other.areas);
        self.load_areas.extend(other.load_areas);
        self.frames.extend(other.frames);
        self.load_areas_global.extend(other.load_areas_global);
    }
}

/// A snow roof with the wind roof's objects, for the shared geometry.
pub fn as_snow_roof(r: &WindRoof) -> keystone_core::snow::SnowRoof {
    keystone_core::snow::SnowRoof {
        name: r.name.clone(),
        areas: r.areas.clone(),
        load_areas: r.load_areas.clone(),
        frames: r.frames.clone(),
        frame_width: r.frame_width,
        ridge: r.ridge,
        ..Default::default()
    }
}

/// The geometry of a wind roof (ridge, shape, slopes).
pub fn geometry(model: &Model, r: &WindRoof) -> Result<RoofGeometry, String> {
    crate::snow::roof::geometry(model, &as_snow_roof(r))
}

/// Upward unit normal of a slope in global axes.
pub fn side_normal(axis: Axis, side: &Side) -> [f64; 3] {
    let a = side.pitch.to_radians();
    let mut n = [0.0; 3];
    // A slope rising towards +u leans its normal towards −u.
    n[axis.across()] = if side.high_at_end { -a.sin() } else { a.sin() };
    n[2] = a.cos();
    n
}

fn side_at(g: &RoofGeometry, u: f64) -> &Side {
    g.sides.iter().find(|s| u <= s.u[1] + g.tol).unwrap_or(&g.sides[g.sides.len() - 1])
}

const COMPONENTS: [LoadDirection; 3] = [LoadDirection::GlobalX, LoadDirection::GlobalY, LoadDirection::GlobalZ];

/// The force per unit area of a pressure p on a surface with upward normal n: −p·n.
fn force(p: f64, n: [f64; 3]) -> [f64; 3] {
    n.map(|c| -p * c)
}

fn fmt_m(v: f64) -> String {
    crate::trace::fmt_sig(v)
}

/// Overlap length of two intervals.
fn overlap(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[1].min(b[1]) - a[0].max(b[0])).max(0.0)
}

/// The single pressure an area-like object (plan polygon in roof
/// coordinates) carries, or the place where it has to be divided.
fn fit_pressure(zones: &[Zone], poly: &[[f64; 2]], fit: ZoneFit, tol: f64) -> Result<f64, (f64, bool, String)> {
    fit_value(zones, poly, fit, tol, &|z: &Zone| z.p)
}

/// As [`fit_pressure`] for any value of the zones.
fn fit_value(zones: &[Zone], poly: &[[f64; 2]], fit: ZoneFit, tol: f64, value: &dyn Fn(&Zone) -> f64) -> Result<f64, (f64, bool, String)> {
    let total = keystone_core::polygon::signed_area(poly).abs();
    let mut parts: Vec<(f64, f64, usize)> = Vec::new();
    for (k, z) in zones.iter().enumerate() {
        let rect = z.outline();
        let (a, _, _) = overlap_moments(poly, &rect, tol);
        if a > 1e-9 * total.max(tol * tol) {
            parts.push((value(z), a, k));
        }
    }
    if parts.is_empty() {
        return Ok(0.0);
    }
    let p0 = parts[0].0;
    let same = parts.iter().all(|(p, _, _)| (p - p0).abs() <= 1e-9 * p0.abs().max(1.0));
    if same {
        return Ok(p0);
    }
    match fit {
        ZoneFit::Governing => Ok(parts.iter().map(|x| x.0).fold(0.0, |m: f64, p| if p.abs() > m.abs() { p } else { m })),
        ZoneFit::Average => {
            let a: f64 = parts.iter().map(|x| x.1).sum();
            Ok(parts.iter().map(|x| x.0 * x.1).sum::<f64>() / a)
        }
        ZoneFit::Divide => {
            // A zone edge inside the polygon between zones of different pressure.
            let (ulo, uhi) = poly.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| (l.min(p[0]), h.max(p[0])));
            let (vlo, vhi) = poly.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| (l.min(p[1]), h.max(p[1])));
            for &(p, _, k) in &parts {
                if (p - p0).abs() <= 1e-9 * p0.abs().max(1.0) {
                    continue;
                }
                let z = &zones[k];
                let names = format!("{} / {}", zones[parts[0].2].name, z.name);
                for c in z.u {
                    if c > ulo + tol && c < uhi - tol {
                        return Err((c, true, names));
                    }
                }
                for c in z.v {
                    if c > vlo + tol && c < vhi - tol {
                        return Err((c, false, names));
                    }
                }
            }
            Err((ulo, true, "zones".into()))
        }
    }
}

/// Puts the zones of one pattern on one roof's objects.
pub fn place(model: &Model, roof: &WindRoof, g: &RoofGeometry, zones: &[Zone], fit: ZoneFit, out: &mut RoofLoads) -> Result<(), String> {
    let tol = g.tol;
    let friction: Vec<Zone> = zones.iter().filter(|z| z.is_friction()).cloned().collect();
    let pressures: Vec<Zone> = zones.iter().filter(|z| !z.is_friction()).cloned().collect();
    let zones = &pressures[..];
    if zones.iter().any(|z| z.poly.is_some()) && !roof.frames.is_empty() {
        return Err("the zones of a hipped roof are not strips across or along the ridge: model the roof with areas or floor load areas, not frames".into());
    }
    // Friction (EN 1991-1-4 7.5): a force per unit of the true surface area
    // in the wind direction; one zone (one value) per pattern.
    let fwind = friction.first().map_or([0.0; 3], |z| z.wind);
    for &a in &roof.areas {
        if friction.is_empty() {
            break;
        }
        let Some(area) = model.areas.get(a) else { continue };
        let poly: Vec<[f64; 2]> = model.area_points(a).iter().map(|p| [p[g.axis.across()], p[g.axis.along()]]).collect();
        let t = fit_value(&friction, &poly, fit, tol, &|z: &Zone| z.friction).map_err(|(c, _, _)| {
            format!("the friction zone (7.5) begins inside area '{}' at {} m from its edge; divide it there, or choose another option for zones inside an object", area.name, fmt_m(c))
        })?;
        if t != 0.0 {
            let w = friction[0].wind;
            for (d, f) in COMPONENTS.iter().zip(w.map(|c| t * c)) {
                if f.abs() > 1e-12 * t.abs() {
                    out.areas.push((a, AreaLoadKind::Uniform { direction: *d, value: f }));
                }
            }
        }
    }
    let (a_ix, v_ix) = (g.axis.across(), g.axis.along());
    let names = ["X", "Y"];
    let divide = |what: &str, name: &str, (c, across, zn): (f64, bool, String)| {
        format!(
            "the roof pressure changes inside {what} '{name}' at {} = {} m (edge between {zn}); divide it there, or choose another option for zones inside an object",
            if across { names[a_ix] } else { names[v_ix] },
            fmt_m(c)
        )
    };
    let upward = |pts: &[[f64; 3]]| -> Option<[f64; 3]> {
        let n = PolygonPlane::of_polygon(pts)?.n;
        Some(if n[2] < 0.0 { n.map(|c| -c) } else { n })
    };
    for &a in &roof.areas {
        let Some(area) = model.areas.get(a) else { continue };
        let pts = model.area_points(a);
        let n = upward(&pts).ok_or_else(|| format!("area '{}' has no plane", area.name))?;
        if n[2] < 0.1 {
            return Err(format!("area '{}' is steeper than a roof slope (its normal is nearly horizontal)", area.name));
        }
        let poly: Vec<[f64; 2]> = pts.iter().map(|p| [p[a_ix], p[v_ix]]).collect();
        let p = fit_pressure(zones, &poly, fit, tol).map_err(|e| divide("area", &area.name, e))?;
        if p == 0.0 {
            continue;
        }
        for (d, f) in COMPONENTS.iter().zip(force(p, n)) {
            if f.abs() > 1e-12 * p.abs() {
                out.areas.push((a, AreaLoadKind::Uniform { direction: *d, value: f }));
            }
        }
    }
    for &a in &roof.load_areas {
        let Some(la) = model.load_areas.get(a) else { continue };
        let pts: Vec<[f64; 3]> = la.joints.iter().filter_map(|&j| model.joints.get(j)).map(|j| j.position).collect();
        let n = upward(&pts).ok_or_else(|| format!("load area '{}' has no plane", la.name))?;
        if n[2] < 0.1 {
            return Err(format!("load area '{}' is steeper than a roof slope", la.name));
        }
        let poly: Vec<[f64; 2]> = pts.iter().map(|p| [p[a_ix], p[v_ix]]).collect();
        let p = fit_pressure(zones, &poly, fit, tol).map_err(|e| divide("load area", &la.name, e))?;
        if p != 0.0 {
            // Local 3 of a load area is its upward normal: −p along it.
            out.load_areas.push((a, -p));
        }
        if !friction.is_empty() {
            let t = fit_value(&friction, &poly, fit, tol, &|z: &Zone| z.friction).map_err(|(c, _, _)| {
                format!("the friction zone (7.5) begins inside load area '{}' at {} m from its edge; divide it there, or choose another option for zones inside an object", la.name, fmt_m(c))
            })?;
            for (d, f) in COMPONENTS.iter().zip(fwind.map(|c| t * c)) {
                if t != 0.0 && f.abs() > 1e-12 * t.abs() {
                    out.load_areas_global.push((a, *d, f));
                }
            }
        }
    }
    let width = roof.frame_width;
    for &f in &roof.frames {
        let Some(fr) = model.frames.get(f) else { continue };
        let (pi, pj) = (model.joints[fr.joint_i].position, model.joints[fr.joint_j].position);
        let (ui, uj) = (pi[a_ix], pj[a_ix]);
        let (vi, vj) = (pi[v_ix], pj[v_ix]);
        let (du, dv) = (uj - ui, vj - vi);
        if du.abs() <= tol && dv.abs() <= tol {
            return Err(format!("frame '{}' is vertical: only rafters and purlins carry roof pressures", fr.name));
        }
        // (start, end) along the frame as fractions, and the force per unit length.
        let mut pieces: Vec<(f64, f64, [f64; 3])> = Vec::new();
        if dv.abs() <= 1e-3 * du.abs() {
            // Rafter across the ridge: piecewise along u, the strip across v.
            let strip = [(vi - 0.5 * width).max(g.along[0]), (vi + 0.5 * width).min(g.along[1])];
            let mut cuts: Vec<f64> = vec![ui.min(uj), ui.max(uj)];
            for z in zones.iter().chain(&friction) {
                cuts.extend(z.u);
            }
            cuts.extend(g.ridge());
            cuts.retain(|&c| c >= ui.min(uj) - tol && c <= ui.max(uj) + tol);
            cuts.sort_by(f64::total_cmp);
            cuts.dedup_by(|a, b| (*a - *b).abs() <= tol);
            for w in cuts.windows(2) {
                let um = 0.5 * (w[0] + w[1]);
                let q: f64 = zones.iter().filter(|z| um >= z.u[0] - tol && um <= z.u[1] + tol).map(|z| z.p * overlap(strip, z.v)).sum();
                // Friction per unit length of the rafter: the strip is its true width.
                let qf: f64 = friction.iter().filter(|z| um >= z.u[0] - tol && um <= z.u[1] + tol).map(|z| z.friction * overlap(strip, z.v)).sum();
                if q == 0.0 && qf == 0.0 {
                    continue;
                }
                let n = side_normal(g.axis, side_at(g, um));
                let (ta, tb) = ((w[0] - ui) / du, (w[1] - ui) / du);
                let mut fv = force(q, n);
                for c in 0..3 {
                    fv[c] += qf * fwind[c];
                }
                pieces.push((ta.min(tb), ta.max(tb), fv));
            }
        } else if du.abs() <= 1e-3 * dv.abs() {
            // Purlin along the ridge: piecewise along v, the strip across u on each slope.
            let strip = [(ui - 0.5 * width).max(g.u[0]), (ui + 0.5 * width).min(g.u[1])];
            let mut cuts: Vec<f64> = vec![vi.min(vj), vi.max(vj)];
            for z in zones.iter().chain(&friction) {
                cuts.extend(z.v);
            }
            cuts.retain(|&c| c >= vi.min(vj) - tol && c <= vi.max(vj) + tol);
            cuts.sort_by(f64::total_cmp);
            cuts.dedup_by(|a, b| (*a - *b).abs() <= tol);
            for w in cuts.windows(2) {
                let vm = 0.5 * (w[0] + w[1]);
                let mut total = [0.0; 3];
                for side in &g.sides {
                    let part = [strip[0].max(side.u[0]), strip[1].min(side.u[1])];
                    if part[1] - part[0] <= tol {
                        continue;
                    }
                    let q: f64 = zones.iter().filter(|z| vm >= z.v[0] - tol && vm <= z.v[1] + tol).map(|z| z.p * overlap(part, z.u)).sum();
                    let qf: f64 = friction.iter().filter(|z| vm >= z.v[0] - tol && vm <= z.v[1] + tol).map(|z| z.friction * overlap(part, z.u)).sum();
                    let cos = side.pitch.to_radians().cos();
                    let fv = force(q / cos, side_normal(g.axis, side));
                    for c in 0..3 {
                        // Plan width / cos α is the true width of the slope.
                        total[c] += fv[c] + qf / cos * fwind[c];
                    }
                }
                if total.iter().all(|c| *c == 0.0) {
                    continue;
                }
                let (ta, tb) = ((w[0] - vi) / dv, (w[1] - vi) / dv);
                pieces.push((ta.min(tb), ta.max(tb), total));
            }
        } else {
            return Err(format!("frame '{}' runs neither along nor across the ridge: only rafters and purlins carry roof pressures", fr.name));
        }
        for (a, b, fv) in pieces {
            let scale = fv.iter().fold(0.0f64, |m, c| m.max(c.abs()));
            for (d, w) in COMPONENTS.iter().zip(fv) {
                if w.abs() > 1e-12 * scale {
                    let kind = FrameLoadKind::Distributed { direction: *d, start: a.clamp(0.0, 1.0), end: b.clamp(0.0, 1.0), value_start: w, value_end: w };
                    out.frames.push((f, kind));
                }
            }
        }
    }
    Ok(())
}

/// A pressure coefficient interpolated by the rule of ASCE 7-22 Figure
/// 27.3-1 and EN 1991-1-4 Tables 7.3–7.4 (only between values of the same
/// sign; a side without a value of that sign counts as 0.0): its negative
/// and positive parts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Signed {
    pub neg: Option<f64>,
    pub pos: Option<f64>,
}

impl Signed {
    pub fn of(v: f64) -> Self {
        Self { neg: (v <= 0.0).then_some(v), pos: (v >= 0.0).then_some(v) }
    }

    /// Interpolation between `a` (t = 0) and `b` (t = 1) for each sign; a
    /// side without a value of that sign counts as 0.0.
    pub fn lerp(a: Self, b: Self, t: f64) -> Self {
        let one = |x: Option<f64>, y: Option<f64>| match (x, y) {
            (None, None) => None,
            (x, y) => {
                let (x, y) = (x.unwrap_or(0.0), y.unwrap_or(0.0));
                Some(x + (y - x) * t)
            }
        };
        Self { neg: one(a.neg, b.neg), pos: one(a.pos, b.pos) }
    }

    pub fn values(self) -> impl Iterator<Item = f64> {
        self.neg.into_iter().chain(self.pos)
    }
}

/// Position of `x` in the ascending grid: (lower index, fraction), clamped.
pub fn locate(grid: &[f64], x: f64) -> (usize, f64) {
    if x <= grid[0] {
        return (0, 0.0);
    }
    let last = grid.len() - 1;
    if x >= grid[last] {
        return (last, 0.0);
    }
    let i = grid.windows(2).position(|w| x <= w[1]).unwrap_or(last - 1);
    (i, (x - grid[i]) / (grid[i + 1] - grid[i]))
}

/// The net pressure at a plan point of a roof (0 outside every zone).
pub fn pressure_at(zones: &[Zone], u: f64, v: f64, tol: f64) -> f64 {
    zones.iter().find(|z| z.contains(u, v, tol)).map_or(0.0, |z| z.p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone(name: &str, u: [f64; 2], v: [f64; 2], p: f64) -> Zone {
        Zone::rect(name, u, v, 0.0, p)
    }

    #[test]
    fn one_pressure_per_object() {
        let zones = [zone("F", [0.0, 1.0], [0.0, 2.0], -1800.0), zone("H", [1.0, 5.0], [0.0, 2.0], -700.0)];
        let inside = [[1.0, 0.0], [5.0, 0.0], [5.0, 2.0], [1.0, 2.0]];
        assert_eq!(fit_pressure(&zones, &inside, ZoneFit::Divide, 1e-6), Ok(-700.0));
        let across = [[0.0, 0.0], [4.0, 0.0], [4.0, 2.0], [0.0, 2.0]];
        let e = fit_pressure(&zones, &across, ZoneFit::Divide, 1e-6).unwrap_err();
        assert_eq!((e.0, e.1), (1.0, true));
        assert_eq!(fit_pressure(&zones, &across, ZoneFit::Governing, 1e-6), Ok(-1800.0));
        let avg = fit_pressure(&zones, &across, ZoneFit::Average, 1e-6).unwrap();
        assert!((avg - (-1800.0 * 1.0 - 700.0 * 3.0) / 4.0).abs() < 1e-9);
    }
}
