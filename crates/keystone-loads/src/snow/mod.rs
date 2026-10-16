//! Automatic snow loads on roofs.
//!
//! * [`roof`]: the geometry of each roof (ridge direction, flat, monopitch or
//!   duopitch, pitch and width of each slope) from the areas, floor load areas
//!   and frames that carry its snow;
//! * [`profile`]: the load across a roof as a piecewise linear function of
//!   the plan coordinate across the ridge;
//! * [`en1991_1_3`]: EN 1991-1-3 shape coefficients and load arrangements;
//! * [`asce7`]: ASCE 7-22 Chapter 7 flat, sloped, minimum and unbalanced loads;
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
//! divided. Floor load areas carry uniform loads only and are still
//! refused there, with the position.
//!
//! [`compute`] evaluates a [`SnowLoads`] definition without changing the
//! model (the dialog's preview); [`generate()`] computes and writes it.

pub mod asce7;
pub mod en1991_1_3;
pub mod generate;
pub mod profile;
pub mod roof;

pub use crate::trace::{TraceSection, TraceStep, TraceUnit};
pub use generate::{Applied, apply, remove};
pub use keystone_core::snow::*;
pub use profile::{Piece, Profile};
pub use roof::{Axis, RoofGeometry, Shape, Side};

use keystone_core::{AreaId, AreaLoadKind, FrameId, FrameLoadKind, FreeLoad, FreePlane, FreeShape, FreeVariation, LoadAreaId, LoadDirection, Model, PatternId};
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
    pub load_areas: Vec<(LoadAreaId, f64)>,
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
        self.patterns[k].profiles.iter().zip(&self.roofs).map(|(p, r)| p.resultant() * (r.geometry.along[1] - r.geometry.along[0])).sum()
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
    let pairs: Vec<(&SnowRoof, &RoofGeometry)> = def.roofs.iter().zip(&geos).collect();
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
    for p in &patterns {
        let mut out = PatternLoads::default();
        for ((roof, g), profile) in pairs.iter().zip(&p.profiles) {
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

fn fmt_m(v: f64) -> String {
    crate::trace::fmt_sig(v)
}

/// Puts one roof's profile onto its objects.
fn place(model: &Model, roof: &SnowRoof, g: &RoofGeometry, profile: &Profile, out: &mut PatternLoads) -> Result<(), String> {
    let tol = g.tol;
    let ridge_note = |u: f64| match g.ridge() {
        Some(r) => format!(" ({} m from the ridge)", fmt_m((u - r).abs())),
        None => String::new(),
    };
    let range = |pts: &[[f64; 3]]| pts.iter().map(|&p| g.u_of(p)).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), u| (l.min(u), h.max(u)));
    for &a in &roof.areas {
        let Some(area) = model.areas.get(a) else { continue };
        let pts = model.area_points(a);
        let (ua, ub) = range(&pts);
        let Ok((qa, qb)) = profile.linear_over(ua, ub, tol) else {
            // The load changes inside the area: one free rectangle per
            // piece of the profile over it, on this area only.
            let (va, vb) = pts.iter().map(|p| p[g.axis.along()]).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
            let at = |u: f64, v: f64| {
                let mut q = [0.0; 2];
                q[g.axis.across()] = u;
                q[g.axis.along()] = v;
                q
            };
            for p in profile.pieces_in(ua, ub, tol) {
                let (lo, hi) = (p.u[0].max(ua), p.u[1].min(ub));
                let (qa, qb) = (p.at(lo), p.at(hi));
                if qa == 0.0 && qb == 0.0 {
                    continue;
                }
                let mut l = FreeLoad::new(PatternId(0), FreePlane::XY, FreeShape::Rectangle { from: at(lo, va), to: at(hi, vb) }, [qa, qb], LoadDirection::Gravity);
                if (qa - qb).abs() > 1e-9 * qa.abs().max(qb.abs()) {
                    l.variation = FreeVariation::Linear { from: at(lo, va), to: at(hi, va) };
                }
                l.projected = true;
                l.areas = vec![a];
                l.comment = p.what.clone();
                out.free.push(l);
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
        let at = |u: f64| format!("{} = {} m{}", g.axis.u_name(), fmt_m(u), ridge_note(u));
        let (qa, qb) = profile
            .linear_over(ua, ub, tol)
            .map_err(|u| format!("the snow load changes inside load area '{}' at {}; divide the load area there", la.name, at(u)))?;
        if (qa - qb).abs() > 1e-9 * qa.abs().max(qb.abs()) {
            return Err(format!("the snow load varies across load area '{}' and load areas carry uniform loads only; use areas or frames for this roof", la.name));
        }
        if qa != 0.0 {
            out.load_areas.push((a, qa));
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
