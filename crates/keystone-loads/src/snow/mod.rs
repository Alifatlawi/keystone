//! Automatic snow loads on roofs.
//!
//! * [`roof`]: the geometry of each roof (ridge direction, flat, monopitch or
//!   duopitch, pitch and width of each slope) from the areas, floor load areas
//!   and frames that carry its snow;
//! * [`profile`]: the load across a roof as a piecewise linear function of
//!   the plan coordinate across the ridge;
//! * [`en1991_1_3`]: EN 1991-1-3 shape coefficients and load arrangements;
//! * [`asce7`]: ASCE 7-22 Chapter 7 flat, sloped, minimum and unbalanced
//!   loads (domes: radial profiles placed facet by facet, `place_radial`);
//! * [`edges`]: EN 1991-1-3 overhanging snow and snow guards (line loads);
//! * [`generate`]: writes one Snow pattern per load arrangement (and cases).
//!
//! Snow acts per horizontal projection. Areas get area loads per plan area
//! (uniform, or linear where the load varies across the area), floor load
//! areas a uniform load per plan area (carried to their beams), frames a load
//! per horizontal length of their tributary width: rafters (across the
//! ridge) follow the profile exactly, purlins (along the ridge) take the
//! integral of the profile over their tributary width. Where the load
//! changes inside a shell area (a step at the ridge of an area that spans
//! it, an ASCE surcharge edge, the end of a drift), the area gets free
//! rectangular loads instead (`keystone_core::FreeLoad`, plane XY, per plan
//! area, listed on that area only): one per piece of the profile over the
//! area, uniform or linear across the ridge, so the area need not be
//! divided. Floor load areas get a uniform load, a linear pressure where
//! the load varies linearly over them (exact), and free rectangular loads
//! listing them where the load changes inside them (carried to their beams
//! with their distribution; totals and first moments exact).
//!
//! [`compute`] evaluates a [`SnowLoads`] definition without changing the
//! model (the dialog's preview); [`generate()`] computes and writes it.

pub mod asce7;
pub mod edges;
pub mod en1991_1_3;
pub mod generate;
pub mod profile;
pub mod roof;

pub use crate::trace::{TraceSection, TraceStep, TraceUnit};
pub use generate::{Applied, apply, remove};
pub use keystone_core::snow::*;
pub use profile::{EdgeLoad, Patch, Piece, Profile};
pub use roof::{Axis, RoofGeometry, Shape, Side};

use keystone_core::{AreaId, AreaLoadKind, FrameId, FrameLoadKind, FreeLoad, FreePlane, FreeShape, FreeVariation, LinearPressure, LoadAreaId, LoadAreaLoad, LoadDirection, Model, PatternId};
use serde::Serialize;

/// Name of the action group the generated snow cases form in the
/// combination wizard: only one load arrangement acts at a time.
pub const SNOW_GROUP: &str = "Snow arrangements";

/// One load arrangement (one generated pattern).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SnowPattern {
    /// Appended to the prefix: "" (the balanced or undrifted load), "-ii", …
    pub suffix: String,
    /// "Undrifted", "Unbalanced, wind from −X", …
    pub title: String,
    pub clause: String,
    /// The load across each roof, in the definition's roof order.
    pub profiles: Vec<Profile>,
}

/// The loads of one pattern on the model's objects (per plan area or
/// horizontal length; all projected, gravity).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct PatternLoads {
    pub areas: Vec<(AreaId, AreaLoadKind)>,
    /// Loads per plan area on floor load areas (pattern set when written):
    /// uniform, or a linear pressure where the load varies across the area.
    pub load_areas: Vec<(LoadAreaId, LoadAreaLoad)>,
    pub frames: Vec<(FrameId, FrameLoadKind)>,
    /// Free rectangular loads on areas inside which the load changes (their
    /// pattern is set when they are written).
    pub free: Vec<FreeLoad>,
}

/// One roof of the outcome.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RoofOutcome {
    pub name: String,
    pub geometry: RoofGeometry,
    pub trace: TraceSection,
}

/// Roofs, parameters and the load arrangements of a definition.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SnowOutcome {
    /// "EN 1991-1-3" or "ASCE 7-22".
    pub code: &'static str,
    pub parameters: TraceSection,
    pub roofs: Vec<RoofOutcome>,
    pub patterns: Vec<SnowPattern>,
    /// The loads of each pattern (same order as `patterns`).
    pub loads: Vec<PatternLoads>,
    /// Warnings (double counting, ignored objects).
    pub notes: Vec<String>,
}

impl SnowOutcome {
    /// Every trace section in reading order.
    pub fn trace(&self) -> Vec<&TraceSection> {
        let mut v = vec![&self.parameters];
        v.extend(self.roofs.iter().map(|r| &r.trace));
        v
    }

    /// The trace as text lines (SI units).
    pub fn trace_lines(&self) -> Vec<String> {
        let sections: Vec<TraceSection> = self.trace().into_iter().cloned().collect();
        crate::trace::render_lines(&sections, &crate::trace::fmt_si)
    }

    /// Total vertical load of a pattern on the roofs (N), from the profiles
    /// over each roof's plan length along the ridge.
    pub fn pattern_total(&self, k: usize) -> f64 {
        self.patterns[k].profiles.iter().zip(&self.roofs).map(|(p, r)| p.total(r.geometry.along[1] - r.geometry.along[0])).sum()
    }
}

/// Evaluates a definition on the model: the roofs' geometry, the code's
/// load arrangements with traces, and the loads on the roofs' objects.
pub fn compute(model: &Model, def: &SnowLoads) -> Result<SnowOutcome, String> {
    if def.roofs.is_empty() {
        return Err("Add a roof: select its areas, floor load areas or frames.".into());
    }
    let mut geos = Vec::new();
    for r in &def.roofs {
        if r.is_empty() {
            return Err(format!("Roof '{}' has nothing to load: add its areas, floor load areas or frames.", r.name));
        }
        if !r.frames.is_empty() && !(r.frame_width > 0.0) {
            return Err(format!("Roof '{}': the tributary width of the frames must be positive.", r.name));
        }
        geos.push(roof::geometry(model, r)?);
    }
    let names: std::collections::BTreeSet<&str> = def.roofs.iter().map(|r| r.name.as_str()).collect();
    if names.len() != def.roofs.len() {
        return Err("Every roof needs its own name.".into());
    }
    // Partial loads without support lines: the ends of the roof's frames along the members.
    let resolved: Vec<SnowRoof> = def.roofs.iter().map(|r| with_supports(model, r)).collect();
    let pairs: Vec<(&SnowRoof, &RoofGeometry)> = resolved.iter().zip(&geos).collect();
    let (parameters, traces, patterns) = match &def.code {
        SnowCode::En1991_1_3(p) => {
            if !(p.sk > 0.0 && p.ce > 0.0 && p.ct > 0.0) {
                return Err("sk, Ce and Ct must be positive.".into());
            }
            en1991_1_3::compute(p, &pairs)?
        }
        SnowCode::Asce7_22(p) => {
            if !(p.pg > 0.0 && p.ce > 0.0 && p.ct > 0.0) {
                return Err("pg, Ce and Ct must be positive.".into());
            }
            asce7::compute(p, &pairs)?
        }
    };
    let mut notes = Vec::new();
    for r in &def.roofs {
        if !r.frames.is_empty() && !(r.areas.is_empty() && r.load_areas.is_empty()) {
            notes.push(format!("Roof '{}' loads both frames and areas: make sure the frames do not carry the same snow again.", r.name));
        }
    }
    let mut loads = Vec::new();
    let mut patterns = patterns;
    for p in &mut patterns {
        let mut out = PatternLoads::default();
        for ((roof, g), profile) in pairs.iter().zip(&mut p.profiles) {
            if profile.radial.is_some() {
                let total = place_radial(model, roof, profile, &mut out).map_err(|e| format!("{}{}: {e}", def.prefix, p.suffix))?;
                if let Some(rad) = &mut profile.radial {
                    rad.on_plan = total;
                }
                continue;
            }
            place(model, roof, g, profile, &mut out).map_err(|e| format!("{}{}: {e}", def.prefix, p.suffix))?;
        }
        loads.push(out);
    }
    let roofs = def.roofs.iter().zip(geos).zip(traces).map(|((r, g), t)| RoofOutcome { name: r.name.clone(), geometry: g, trace: t }).collect();
    Ok(SnowOutcome { code: def.code.label(), parameters, roofs, patterns, loads, notes })
}

/// Computes the definition and writes it into the model.
pub fn generate(model: &mut Model, def: &SnowLoads) -> Result<(SnowOutcome, Applied), String> {
    let outcome = compute(model, def)?;
    let applied = apply(model, def, &outcome);
    Ok((outcome, applied))
}

/// The roof with the support lines of its partial loads filled in from
/// the ends of its frames that run along the continuous members (ASCE 7-22
/// 7.5), when none are given.
fn with_supports(model: &Model, roof: &SnowRoof) -> SnowRoof {
    let mut r = roof.clone();
    if let Some(pl) = &mut r.partial {
        if pl.supports.is_empty() {
            let k = if pl.along_x { 0 } else { 1 };
            for &f in &roof.frames {
                let Some(fr) = model.frames.get(f) else { continue };
                let (a, b) = (model.joints[fr.joint_i].position, model.joints[fr.joint_j].position);
                let along = (b[k] - a[k]).abs();
                if along > 0.0 && (b[1 - k] - a[1 - k]).abs() <= 1e-6 * along {
                    pl.supports.extend([a[k], b[k]]);
                }
            }
            pl.supports.sort_by(f64::total_cmp);
            pl.supports.dedup_by(|x, y| (*x - *y).abs() <= 1e-6);
        }
    }
    r
}

/// Free rectangular loads (plane XY, per plan area, no target yet), one per
/// piece of the profile over the plan range `u` × `v`: uniform, or linear
/// across the ridge.
fn piece_rectangles(g: &RoofGeometry, profile: &Profile, u: [f64; 2], v: [f64; 2]) -> Vec<FreeLoad> {
    let at = |u: f64, v: f64| g.plan_point(u, v);
    let mut out = Vec::new();
    for p in profile.pieces_in(u[0], u[1], g.tol) {
        let (lo, hi) = (p.u[0].max(u[0]), p.u[1].min(u[1]));
        let (qa, qb) = (p.at(lo), p.at(hi));
        if qa == 0.0 && qb == 0.0 {
            continue;
        }
        let mut l = FreeLoad::new(PatternId(0), FreePlane::XY, FreeShape::Rectangle { from: at(lo, v[0]), to: at(hi, v[1]) }, [qa, qb], LoadDirection::Gravity);
        if (qa - qb).abs() > 1e-9 * qa.abs().max(qb.abs()) {
            l.variation = FreeVariation::Linear { from: at(lo, v[0]), to: at(hi, v[0]) };
        }
        l.projected = true;
        l.comment = p.what.clone();
        out.push(l);
    }
    out
}

/// Puts one roof's profile onto its objects.
fn place(model: &Model, roof: &SnowRoof, g: &RoofGeometry, profile: &Profile, out: &mut PatternLoads) -> Result<(), String> {
    let tol = g.tol;
    let range = |pts: &[[f64; 3]]| pts.iter().map(|&p| g.u_of(p)).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), u| (l.min(u), h.max(u)));
    for &a in &roof.areas {
        let Some(area) = model.areas.get(a) else { continue };
        let pts = model.area_points(a);
        let (ua, ub) = range(&pts);
        let Ok((qa, qb)) = profile.linear_over(ua, ub, tol) else {
            // The load changes inside the area: one free rectangle per
            // piece of the profile over it, on this area only.
            let (va, vb) = pts.iter().map(|p| p[g.axis.along()]).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
            for l in piece_rectangles(g, profile, [ua, ub], [va, vb]) {
                out.free.push(FreeLoad { areas: vec![a], ..l });
            }
            continue;
        };
        if qa == 0.0 && qb == 0.0 {
            continue;
        }
        let kind = if (qa - qb).abs() <= 1e-9 * qa.abs().max(qb.abs()) || ub - ua <= tol {
            AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: qa }
        } else {
            let three = three_corners(&pts).ok_or_else(|| format!("area '{}' has no three corners that span a plane", area.name))?;
            let q = |p: [f64; 3]| qa + (qb - qa) * (g.u_of(p) - ua) / (ub - ua);
            AreaLoadKind::Linear { direction: LoadDirection::Gravity, points: three, values: three.map(q) }
        };
        out.areas.push((a, kind));
    }
    for &a in &roof.load_areas {
        let Some(la) = model.load_areas.get(a) else { continue };
        let pts: Vec<[f64; 3]> = la.joints.iter().filter_map(|&j| model.joints.get(j)).map(|j| j.position).collect();
        let (ua, ub) = range(&pts);
        match profile.linear_over(ua, ub, tol) {
            Ok((qa, qb)) => {
                if qa == 0.0 && qb == 0.0 {
                    continue;
                }
                if (qa - qb).abs() <= 1e-9 * qa.abs().max(qb.abs()) || ub - ua <= tol {
                    out.load_areas.push((a, LoadAreaLoad::uniform(PatternId(0), qa, LoadDirection::Gravity)));
                } else {
                    // Linear across the ridge: the load area's linear pressure (exact).
                    let field = LinearPressure::along_axis(g.axis.across(), ua, qa, ub, qb);
                    out.load_areas.push((a, LoadAreaLoad::varying(PatternId(0), field, LoadDirection::Gravity)));
                }
            }
            Err(_) => {
                // The load changes inside the load area: one free rectangle
                // per piece of the profile over it, carried to its beams.
                let (va, vb) = pts.iter().map(|p| p[g.axis.along()]).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
                for l in piece_rectangles(g, profile, [ua, ub], [va, vb]) {
                    out.free.push(FreeLoad { load_areas: vec![a], ..l });
                }
            }
        }
    }
    let width = roof.frame_width;
    for &f in &roof.frames {
        let Some(fr) = model.frames.get(f) else { continue };
        let (pi, pj) = (model.joints[fr.joint_i].position, model.joints[fr.joint_j].position);
        let (ui, uj) = (g.u_of(pi), g.u_of(pj));
        let (along_i, along_j) = (pi[g.axis.along()], pj[g.axis.along()]);
        let du = uj - ui;
        let dv = along_j - along_i;
        if du.abs() <= tol && dv.abs() <= tol {
            return Err(format!("frame '{}' is vertical: only rafters and purlins carry snow", fr.name));
        }
        if du.abs() <= tol {
            // Purlin along the ridge: the snow on its tributary width.
            let lo = (ui - 0.5 * width).max(g.u[0]);
            let hi = (ui + 0.5 * width).min(g.u[1]);
            let w = profile.integral(lo, hi);
            if w != 0.0 {
                out.frames.push((f, FrameLoadKind::uniform(LoadDirection::Gravity, w)));
            }
        } else if dv.abs() <= 1e-3 * du.abs() {
            // Rafter across the ridge: the profile along it, times the width.
            let (lo, hi) = (ui.min(uj), ui.max(uj));
            for p in profile.pieces_in(lo, hi, tol) {
                let a = p.u[0].max(lo);
                let b = p.u[1].min(hi);
                let (wa, wb) = (p.at(a) * width, p.at(b) * width);
                if wa == 0.0 && wb == 0.0 {
                    continue;
                }
                let (ta, tb) = ((a - ui) / du, (b - ui) / du);
                let kind = if ta <= tb {
                    FrameLoadKind::Distributed { direction: LoadDirection::Gravity, start: ta.clamp(0.0, 1.0), end: tb.clamp(0.0, 1.0), value_start: wa, value_end: wb }
                } else {
                    FrameLoadKind::Distributed { direction: LoadDirection::Gravity, start: tb.clamp(0.0, 1.0), end: ta.clamp(0.0, 1.0), value_start: wb, value_end: wa }
                };
                out.frames.push((f, kind));
            }
        } else {
            return Err(format!("frame '{}' runs neither along nor across the ridge: only rafters and purlins carry snow", fr.name));
        }
    }
    for patch in &profile.patches {
        place_patch(model, roof, g, patch, out)?;
    }
    for line in &profile.lines {
        place_line(model, roof, g, line, out)?;
    }
    Ok(())
}

/// Integrals of a plan load over a convex plan polygon: (∫q, ∫q·x, ∫q·y)
/// and the polygon's (A, ∫x, ∫y, ∫x², ∫x·y, ∫y²), all about `o`, by the
/// edge-midpoint rule (exact to degree 2) on 256 sub-triangles of each
/// triangle of a fan.
fn plan_moments(poly: &[[f64; 2]], o: [f64; 2], q: &dyn Fn(f64, f64) -> f64) -> ([f64; 3], [f64; 6]) {
    let mut load = [0.0; 3];
    let mut geo = [0.0; 6];
    let mid = |a: [f64; 2], b: [f64; 2]| [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
    for k in 1..poly.len().saturating_sub(1) {
        let mut tris = vec![[poly[0], poly[k], poly[k + 1]]];
        for _ in 0..4 {
            tris = tris
                .into_iter()
                .flat_map(|[a, b, c]| {
                    let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
                    [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]
                })
                .collect();
        }
        for [a, b, c] in tris {
            let area = 0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs();
            for p in [mid(a, b), mid(b, c), mid(c, a)] {
                let w = area / 3.0;
                let (x, y) = (p[0] - o[0], p[1] - o[1]);
                let v = q(p[0], p[1]) * w;
                load[0] += v;
                load[1] += v * x;
                load[2] += v * y;
                geo[0] += w;
                geo[1] += w * x;
                geo[2] += w * y;
                geo[3] += w * x * x;
                geo[4] += w * x * y;
                geo[5] += w * y * y;
            }
        }
    }
    (load, geo)
}

/// Puts a radial (dome) profile onto the roof's areas and load areas:
/// each gets the linear load (per plan area) with the same total and the
/// same first moments over its plan as the code's load (the load turns
/// about the axis and is not linear inside a facet; the resultant of each
/// facet and its position are kept). Returns the total placed.
fn place_radial(model: &Model, roof: &SnowRoof, profile: &Profile, out: &mut PatternLoads) -> Result<f64, String> {
    let rad = profile.radial.as_ref().expect("a radial profile");
    if !roof.frames.is_empty() {
        return Err(format!(
            "roof '{}' is a dome: its snow goes on areas or floor load areas (the cladding facets); rafters and rings would need tributary widths that change round the dome",
            roof.name
        ));
    }
    let q = |x: f64, y: f64| {
        let r = (x - rad.centre[0]).hypot(y - rad.centre[1]);
        profile.radial_at(r) * rad.factor(x, y)
    };
    // The linear field c + a·(x − ox) + b·(y − oy) with the facet's moments, at three corners.
    let fit = |pts: &[[f64; 3]]| -> Option<([[f64; 3]; 3], [f64; 3], f64)> {
        let plan: Vec<[f64; 2]> = pts.iter().map(|p| [p[0], p[1]]).collect();
        let n = plan.len() as f64;
        let o = [plan.iter().map(|p| p[0]).sum::<f64>() / n, plan.iter().map(|p| p[1]).sum::<f64>() / n];
        let (l, gm) = plan_moments(&plan, o, &q);
        if l[0].abs() <= 1e-12 * gm[0].max(1e-12) && l[1] == 0.0 && l[2] == 0.0 {
            return None;
        }
        let m = [[gm[0], gm[1], gm[2]], [gm[1], gm[3], gm[4]], [gm[2], gm[4], gm[5]]];
        let [c, a, b] = solve3(m, l)?;
        let three = three_corners(pts)?;
        Some((three, three.map(|p| c + a * (p[0] - o[0]) + b * (p[1] - o[1])), l[0]))
    };
    let mut total = 0.0;
    for &a in &roof.areas {
        if model.areas.get(a).is_none() {
            continue;
        }
        let pts = model.area_points(a);
        let Some((points, values, t)) = fit(&pts) else { continue };
        let uniform = values.iter().all(|v| (v - values[0]).abs() <= 1e-9 * values[0].abs().max(1.0));
        let kind = if uniform { AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: values[0] } } else { AreaLoadKind::Linear { direction: LoadDirection::Gravity, points, values } };
        out.areas.push((a, kind));
        total += t;
    }
    for &a in &roof.load_areas {
        let Some(la) = model.load_areas.get(a) else { continue };
        let pts: Vec<[f64; 3]> = la.joints.iter().filter_map(|&j| model.joints.get(j)).map(|j| j.position).collect();
        let Some((points, values, t)) = fit(&pts) else { continue };
        let uniform = values.iter().all(|v| (v - values[0]).abs() <= 1e-9 * values[0].abs().max(1.0));
        let l = if uniform { LoadAreaLoad::uniform(PatternId(0), values[0], LoadDirection::Gravity) } else { LoadAreaLoad::varying(PatternId(0), LinearPressure { points, values }, LoadDirection::Gravity) };
        out.load_areas.push((a, l));
        total += t;
    }
    Ok(total)
}

/// Solves a 3 × 3 linear system (Cramer's rule).
fn solve3(m: [[f64; 3]; 3], r: [f64; 3]) -> Option<[f64; 3]> {
    let det = |m: [[f64; 3]; 3]| m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let d = det(m);
    if d.abs() <= 1e-300 {
        return None;
    }
    let col = |k: usize| {
        let mut c = m;
        for i in 0..3 {
            c[i][k] = r[i];
        }
        det(c) / d
    };
    Some([col(0), col(1), col(2)])
}

/// The pieces of the segment `from`–`to` (plan) that lie on the polygons:
/// (polygon index, t0, t1) with 0 ≤ t ≤ 1 along the segment; each piece goes
/// to the first polygon that holds it (boundaries included), so a line on
/// an edge shared by two polygons is counted once.
pub fn line_cover(from: [f64; 2], to: [f64; 2], polys: &[Vec<[f64; 2]>], tol: f64) -> Vec<(usize, f64, f64)> {
    use keystone_core::polygon::{boundary_distance, inside, point_segment, segment_intersection};
    let len = (to[0] - from[0]).hypot(to[1] - from[1]);
    if len <= tol {
        return Vec::new();
    }
    let mut ts = vec![0.0, 1.0];
    for poly in polys {
        let n = poly.len();
        for k in 0..n {
            let (c, d) = (poly[k], poly[(k + 1) % n]);
            if let Some((t, _)) = segment_intersection(from, to, c, d) {
                ts.push(t);
            }
            let (dist, t) = point_segment(c, from, to);
            if dist <= tol {
                ts.push(t);
            }
        }
    }
    ts.retain(|t| (0.0..=1.0).contains(t));
    ts.sort_by(f64::total_cmp);
    ts.dedup_by(|a, b| (*a - *b) * len <= 1e-9 * len.max(1.0));
    let mut out: Vec<(usize, f64, f64)> = Vec::new();
    for w in ts.windows(2) {
        let (t0, t1) = (w[0], w[1]);
        if (t1 - t0) * len <= 1e-9 * len.max(1.0) {
            continue;
        }
        let tm = 0.5 * (t0 + t1);
        let m = [from[0] + (to[0] - from[0]) * tm, from[1] + (to[1] - from[1]) * tm];
        let Some(k) = polys.iter().position(|p| inside(m, p) || boundary_distance(m, p) <= tol) else { continue };
        match out.last_mut() {
            Some(last) if last.0 == k && (last.2 - t0).abs() * len <= 1e-9 * len.max(1.0) => last.2 = t1,
            _ => out.push((k, t0, t1)),
        }
    }
    out
}

/// Puts a line load (overhanging snow, a snow guard) onto the roof's
/// objects: free line loads on the areas and load areas it lies on (each
/// piece on one of them), and on frames the load of their tributary width:
/// a uniform load on the frames that run along the line and whose
/// tributary strip holds it (shared equally where it falls on the border
/// of two strips), a point load on the frames it crosses.
fn place_line(model: &Model, roof: &SnowRoof, g: &RoofGeometry, line: &EdgeLoad, out: &mut PatternLoads) -> Result<(), String> {
    let tol = g.tol;
    // Components (direction, value per length, per plan length).
    let mut hg = [0.0; 2];
    hg[g.axis.across()] += line.h[0];
    hg[g.axis.along()] += line.h[1];
    let comps: Vec<(LoadDirection, f64, bool)> = [(LoadDirection::Gravity, line.q, true), (LoadDirection::GlobalX, hg[0], false), (LoadDirection::GlobalY, hg[1], false)]
        .into_iter()
        .filter(|c| c.1 != 0.0)
        .collect();
    if comps.is_empty() {
        return Ok(());
    }
    let (gf, gt) = (g.plan_point(line.from[0], line.from[1]), g.plan_point(line.to[0], line.to[1]));
    let len = line.length();
    let at_text = || {
        let run = line.axis();
        let (name, c) = if run == 0 { (g.axis.v_name(), line.from[1]) } else { (g.axis.u_name(), line.from[0]) };
        format!("{} = {} m", name, crate::trace::fmt_sig(c))
    };
    let plan = |pts: &[[f64; 3]]| pts.iter().map(|p| [p[0], p[1]]).collect::<Vec<[f64; 2]>>();
    enum Target {
        Area(AreaId),
        LoadArea(LoadAreaId),
    }
    let mut targets: Vec<(Target, Vec<[f64; 2]>)> = Vec::new();
    for &a in &roof.areas {
        if model.areas.get(a).is_some() {
            targets.push((Target::Area(a), plan(&model.area_points(a))));
        }
    }
    for &a in &roof.load_areas {
        if let Some(la) = model.load_areas.get(a) {
            let pts: Vec<[f64; 3]> = la.joints.iter().filter_map(|&j| model.joints.get(j)).map(|j| j.position).collect();
            targets.push((Target::LoadArea(a), plan(&pts)));
        }
    }
    if !targets.is_empty() {
        let polys: Vec<Vec<[f64; 2]>> = targets.iter().map(|t| t.1.clone()).collect();
        let cover = line_cover(gf, gt, &polys, tol);
        let covered: f64 = cover.iter().map(|c| (c.2 - c.1) * len).sum();
        if covered < len - 10.0 * tol {
            return Err(format!("the {} at {} is not on the roof's areas or load areas over its whole length", line.what, at_text()));
        }
        let lerp = |t: f64| [gf[0] + (gt[0] - gf[0]) * t, gf[1] + (gt[1] - gf[1]) * t];
        for (k, t0, t1) in cover {
            for &(dir, v, projected) in &comps {
                let mut l = FreeLoad::new(PatternId(0), FreePlane::XY, FreeShape::Line { from: lerp(t0), to: lerp(t1) }, [v, v], dir);
                l.projected = projected;
                l.comment = line.what.clone();
                match targets[k].0 {
                    Target::Area(a) => l.areas = vec![a],
                    Target::LoadArea(a) => l.load_areas = vec![a],
                }
                out.free.push(l);
            }
        }
    }
    if roof.frames.is_empty() {
        return Ok(());
    }
    let width = roof.frame_width;
    let run = line.axis();
    let at = if run == 0 { line.from[1] } else { line.from[0] };
    let span = [line.from[run].min(line.to[run]), line.from[run].max(line.to[run])];
    let mut parallel: Vec<(FrameId, f64, [f64; 2], [f64; 2])> = Vec::new();
    let mut hits = 0;
    for &f in &roof.frames {
        let Some(fr) = model.frames.get(f) else { continue };
        let (pi, pj) = (model.joints[fr.joint_i].position, model.joints[fr.joint_j].position);
        let (ui, uj, vi, vj) = (g.u_of(pi), g.u_of(pj), g.v_of(pi), g.v_of(pj));
        let (du, dv) = (uj - ui, vj - vi);
        // Running axis of the frame (0 = u: rafter, 1 = v: purlin), its coordinate across, and its ends.
        let (fr_axis, across, ends) = if dv.abs() <= 1e-3 * du.abs() { (0, vi, [ui, uj]) } else { (1, ui, [vi, vj]) };
        if fr_axis == run {
            let limits = if fr_axis == 0 { g.along } else { g.u };
            let strip = [(across - 0.5 * width).max(limits[0]), (across + 0.5 * width).min(limits[1])];
            if at >= strip[0] - tol && at <= strip[1] + tol {
                parallel.push((f, across, ends, span));
            }
        } else {
            // The frame crosses the line where its coordinate along the frame equals `at`.
            let (lo, hi) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
            if at < lo - tol || at > hi + tol || across < span[0] - tol || across > span[1] + tol {
                continue;
            }
            let t = ((at - ends[0]) / (ends[1] - ends[0])).clamp(0.0, 1.0);
            for &(dir, v, _) in &comps {
                out.frames.push((f, FrameLoadKind::Point { direction: dir, at: t, value: v * width }));
            }
            hits += 1;
        }
    }
    let mut distinct: Vec<f64> = parallel.iter().map(|p| p.1).collect();
    distinct.sort_by(f64::total_cmp);
    distinct.dedup_by(|a, b| (*a - *b).abs() <= tol);
    let share = 1.0 / distinct.len().max(1) as f64;
    for (f, _, ends, span) in parallel {
        let d = ends[1] - ends[0];
        let (lo, hi) = (span[0].max(ends[0].min(ends[1])), span[1].min(ends[0].max(ends[1])));
        if hi - lo <= tol {
            continue;
        }
        let (ta, tb) = (((lo - ends[0]) / d).clamp(0.0, 1.0), ((hi - ends[0]) / d).clamp(0.0, 1.0));
        let (start, end) = (ta.min(tb), ta.max(tb));
        for &(dir, v, _) in &comps {
            out.frames.push((f, FrameLoadKind::Distributed { direction: dir, start, end, value_start: v * share, value_end: v * share }));
        }
        hits += 1;
    }
    if hits == 0 {
        return Err(format!("no rafter or purlin of the roof carries the {} at {}; add a frame there or model the roof with areas", line.what, at_text()));
    }
    Ok(())
}

/// One face of a parapet or projection that snow drifts against, in roof
/// coordinates: the drift runs along `axis` (0 = u, 1 = v) from the face at
/// `at` in the direction `dir` (±1) over at most `room` (the roof beyond
/// the face), and across the face over `span`.
#[derive(Debug, Clone, PartialEq)]
pub struct DriftFace {
    pub name: String,
    pub axis: usize,
    pub at: f64,
    pub dir: f64,
    pub room: f64,
    pub span: [f64; 2],
}

impl DriftFace {
    /// The patch of a drift `len` long from the face, `q[0]` at the face and `q[1]` at its end.
    pub fn patch(&self, len: f64, q: [f64; 2], coef: [f64; 2], what: impl Into<String>, clause: impl Into<String>) -> Patch {
        let end = self.at + self.dir * len;
        let run = [self.at.min(end), self.at.max(end)];
        let (u, v) = if self.axis == 0 { (run, self.span) } else { (self.span, run) };
        Patch { poly: vec![[u[0], v[0]], [u[1], v[0]], [u[1], v[1]], [u[0], v[1]]], q, at: [self.at, end], axis: self.axis, coef, what: what.into(), clause: clause.into() }
    }
}

/// The drifts an obstruction makes, grouped by pattern: (suffix tag,
/// title, faces). A parapet gives one drift on the roof side; a projection
/// two patterns (wind along X: the drifts at its two faces normal to X;
/// wind along Y likewise), each face with its own drift.
pub fn drift_faces(g: &RoofGeometry, k: usize, ob: &Obstruction) -> Result<Vec<(String, String, Vec<DriftFace>)>, String> {
    let tol = g.tol;
    let roof_axis = |global: usize| if global == g.axis.across() { 0 } else { 1 };
    let range = |axis: usize| if axis == 0 { g.u } else { g.along };
    let xy = ["X", "Y"];
    match &ob.kind {
        ObstructionKind::Parapet(edge) => {
            let (gk, high) = edge.axis_and_end();
            let axis = roof_axis(gk);
            let r = range(axis);
            let (at, dir) = if high { (r[1], -1.0) } else { (r[0], 1.0) };
            let face = DriftFace { name: format!("parapet on the {}", edge.label()), axis, at, dir, room: r[1] - r[0], span: range(1 - axis) };
            Ok(vec![(format!("par{}{}", if high { "+" } else { "-" }, xy[gk]), format!("Drift at the parapet on the {}", edge.label()), vec![face])])
        }
        ObstructionKind::Projection { from, to } => {
            let lo = [from[0].min(to[0]), from[1].min(to[1])];
            let hi = [from[0].max(to[0]), from[1].max(to[1])];
            let plan = [g.plan_point(g.u[0], g.along[0]), g.plan_point(g.u[1], g.along[1])];
            for c in 0..2 {
                let (rl, rh) = (plan[0][c].min(plan[1][c]), plan[0][c].max(plan[1][c]));
                if !(lo[c] >= rl - tol && hi[c] <= rh + tol && hi[c] - lo[c] > tol) {
                    return Err(format!("projection {} ({}…{} m in {}) is not inside the roof's plan ({}…{} m)", k + 1, lo[c], hi[c], xy[c], rl, rh));
                }
            }
            let mut out = Vec::new();
            for gk in 0..2 {
                let axis = roof_axis(gk);
                let r = range(axis);
                let other = 1 - gk;
                let span = [lo[other], hi[other]];
                let faces: Vec<DriftFace> = [(lo[gk], -1.0, "−"), (hi[gk], 1.0, "+")]
                    .into_iter()
                    .map(|(at, dir, s)| DriftFace {
                        name: format!("{s}{} face of projection {}", xy[gk], k + 1),
                        axis,
                        at,
                        dir,
                        room: if dir < 0.0 { at - r[0] } else { r[1] - at },
                        span,
                    })
                    .filter(|f| f.room > tol)
                    .collect();
                if !faces.is_empty() {
                    out.push((format!("proj{}{}", k + 1, xy[gk]), format!("Drifts at projection {} (its faces normal to {})", k + 1, xy[gk]), faces));
                }
            }
            Ok(out)
        }
    }
}

/// Puts one patch (a load on part of the roof in plan) onto the roof's
/// objects, added to what they carry already: areas inside it get area
/// loads, areas it covers in part free loads restricted to them, load
/// areas inside it a uniform or linear load and load areas it covers in
/// part a free load on them (carried to their beams), and rafters and
/// purlins the load on their tributary strip (rectangular patches only).
fn place_patch(model: &Model, roof: &SnowRoof, g: &RoofGeometry, patch: &Patch, out: &mut PatternLoads) -> Result<(), String> {
    use keystone_core::polygon::{overlap_moments, signed_area};
    let tol = g.tol;
    let uv = |p: [f64; 3]| [g.u_of(p), g.v_of(p)];
    let plan_area = |poly: &[[f64; 2]]| signed_area(poly).abs();
    let covered = |poly: &[[f64; 2]]| {
        let a = plan_area(poly);
        let (o, _, _) = overlap_moments(poly, &patch.poly, tol);
        (o, a)
    };
    let global = |p: [f64; 2]| g.plan_point(p[0], p[1]);
    // The free load of the patch (its targets set by the caller).
    let free_patch = || {
        let shape = match patch.as_rect() {
            Some((u, v)) => {
                let (p, q) = (global([u[0], v[0]]), global([u[1], v[1]]));
                FreeShape::Rectangle { from: [p[0].min(q[0]), p[1].min(q[1])], to: [p[0].max(q[0]), p[1].max(q[1])] }
            }
            None => FreeShape::Polygon { points: patch.poly.iter().map(|&p| global(p)).collect() },
        };
        let mut l = FreeLoad::new(PatternId(0), FreePlane::XY, shape, patch.q, LoadDirection::Gravity);
        if !patch.is_uniform() {
            let point = |x: f64| if patch.axis == 0 { global([x, 0.0]) } else { global([0.0, x]) };
            l.variation = FreeVariation::Linear { from: point(patch.at[0]), to: point(patch.at[1]) };
        } else {
            l.values = [patch.q[0], patch.q[0]];
        }
        l.projected = true;
        l.comment = patch.what.clone();
        l
    };
    for &a in &roof.areas {
        let Some(area) = model.areas.get(a) else { continue };
        let pts = model.area_points(a);
        let poly: Vec<[f64; 2]> = pts.iter().map(|&p| uv(p)).collect();
        let (o, total) = covered(&poly);
        if o <= 1e-9 * total.max(tol * tol) || (patch.q[0] == 0.0 && patch.q[1] == 0.0) {
            continue;
        }
        if o >= total * (1.0 - 1e-9) {
            let kind = if patch.is_uniform() {
                AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: patch.q[0] }
            } else {
                let three = three_corners(&pts).ok_or_else(|| format!("area '{}' has no three corners that span a plane", area.name))?;
                AreaLoadKind::Linear { direction: LoadDirection::Gravity, points: three, values: three.map(|p| patch.at_point(g.u_of(p), g.v_of(p))) }
            };
            out.areas.push((a, kind));
        } else {
            out.free.push(FreeLoad { areas: vec![a], ..free_patch() });
        }
    }
    for &a in &roof.load_areas {
        let Some(la) = model.load_areas.get(a) else { continue };
        let poly: Vec<[f64; 2]> = la.joints.iter().filter_map(|&j| model.joints.get(j)).map(|j| uv(j.position)).collect();
        let (o, total) = covered(&poly);
        if o <= 1e-9 * total.max(tol * tol) || (patch.q[0] == 0.0 && patch.q[1] == 0.0) {
            continue;
        }
        if o < total * (1.0 - 1e-9) {
            // Partly under the patch: a free load on this load area, carried to its beams.
            out.free.push(FreeLoad { load_areas: vec![a], ..free_patch() });
        } else if patch.is_uniform() {
            out.load_areas.push((a, LoadAreaLoad::uniform(PatternId(0), patch.q[0], LoadDirection::Gravity)));
        } else {
            // Linear along u or v: the load area's linear pressure (exact).
            let k = if patch.axis == 0 { g.axis.across() } else { g.axis.along() };
            let field = LinearPressure::along_axis(k, patch.at[0], patch.q[0], patch.at[1], patch.q[1]);
            out.load_areas.push((a, LoadAreaLoad::varying(PatternId(0), field, LoadDirection::Gravity)));
        }
    }
    if roof.frames.is_empty() {
        return Ok(());
    }
    let Some((pu, pv)) = patch.as_rect() else {
        return Err(format!("frames cannot carry the {} ({}): it is not a strip across or along the ridge; model the roof with areas or load areas", patch.what, patch.clause));
    };
    let width = roof.frame_width;
    let overlap = |a: [f64; 2], b: [f64; 2]| [a[0].max(b[0]), a[1].min(b[1])];
    // ∫ q over [a, b] along `axis` (exact for the linear load).
    let integral = |axis: usize, r: [f64; 2]| {
        let mid = 0.5 * (r[0] + r[1]);
        let q = if axis == patch.axis { patch.at_point(if axis == 0 { mid } else { 0.0 }, if axis == 1 { mid } else { 0.0 }) } else { patch.q[0] };
        q * (r[1] - r[0])
    };
    for &f in &roof.frames {
        let Some(fr) = model.frames.get(f) else { continue };
        let (pi, pj) = (model.joints[fr.joint_i].position, model.joints[fr.joint_j].position);
        let (ui, uj, vi, vj) = (g.u_of(pi), g.u_of(pj), g.v_of(pi), g.v_of(pj));
        let (du, dv) = (uj - ui, vj - vi);
        // Running axis of the frame (0 = u: rafter, 1 = v: purlin), its coordinate across, and its ends.
        let (run, across, ends, d) = if dv.abs() <= 1e-3 * du.abs() { (0, vi, [ui, uj], du) } else { (1, ui, [vi, vj], dv) };
        let (run_range, across_range) = if run == 0 { (pu, pv) } else { (pv, pu) };
        let limits = if run == 0 { g.along } else { g.u };
        let strip = overlap([(across - 0.5 * width).max(limits[0]), (across + 0.5 * width).min(limits[1])], across_range);
        if strip[1] - strip[0] <= tol {
            continue;
        }
        let span = overlap([ends[0].min(ends[1]), ends[0].max(ends[1])], run_range);
        if span[1] - span[0] <= tol {
            continue;
        }
        let across_axis = 1 - run;
        let (wa, wb) = if patch.axis == run {
            let w = strip[1] - strip[0];
            let at = |x: f64| if run == 0 { patch.at_point(x, 0.0) } else { patch.at_point(0.0, x) };
            (at(span[0]) * w, at(span[1]) * w)
        } else {
            let w = integral(across_axis, strip);
            (w, w)
        };
        if wa == 0.0 && wb == 0.0 {
            continue;
        }
        let (ta, tb) = ((span[0] - ends[0]) / d, (span[1] - ends[0]) / d);
        let kind = if ta <= tb {
            FrameLoadKind::Distributed { direction: LoadDirection::Gravity, start: ta.clamp(0.0, 1.0), end: tb.clamp(0.0, 1.0), value_start: wa, value_end: wb }
        } else {
            FrameLoadKind::Distributed { direction: LoadDirection::Gravity, start: tb.clamp(0.0, 1.0), end: ta.clamp(0.0, 1.0), value_start: wb, value_end: wa }
        };
        out.frames.push((f, kind));
    }
    Ok(())
}

/// Three corners of a polygon spanning the largest triangle (for a linear load).
fn three_corners(pts: &[[f64; 3]]) -> Option<[[f64; 3]; 3]> {
    let n = pts.len();
    if n < 3 {
        return None;
    }
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let mut best = (0.0, [0, 1, 2]);
    for i in 0..n {
        for j in i + 1..n {
            for k in j + 1..n {
                let (e1, e2) = (sub(pts[j], pts[i]), sub(pts[k], pts[i]));
                let c = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
                let a = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
                if a > best.0 {
                    best = (a, [i, j, k]);
                }
            }
        }
    }
    (best.0 > 0.0).then(|| best.1.map(|i| pts[i]))
}
