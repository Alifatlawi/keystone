//! T- and L-beams: the slab flange at the top (+2) face of a concrete beam and
//! its effective width to ACI 318-19 6.3.2 and EN 1992-1-1 5.3.2.1.
//!
//! The flange comes from one of three places:
//!
//! * a **Tee section** (flange at the +2 end): both overhangs are the
//!   section's, ending at free edges;
//! * the **slab areas along the beam** ([`FlangeInput::FromSlab`]): every area
//!   with an edge on the beam line, lying in the plane normal to local 2,
//!   gives the slab thickness on its side (the side of local ±3 where its
//!   centroid lies) and the extent of the slab from the beam axis (its
//!   farthest corner). When a parallel frame lies on the far edge, the
//!   overhang ends at that web (clear distance sw to it); otherwise the slab
//!   edge is taken as a free edge at that distance, which is on the safe side
//!   for a slab divided into several areas (it can only shorten the overhang);
//! * a **given** effective width and flange thickness ([`FlangeInput::Given`]),
//!   used as given.
//!
//! The analysis is not changed: the frame keeps its own section, as in the
//! programs engineers compare with (the flange is a design assumption).

macro_rules! aci {
    ($clause:literal) => {
        concat!("ACI 318-19 ", $clause)
    };
}
macro_rules! ec2 {
    ($clause:literal) => {
        concat!("EN 1992-1-1 ", $clause)
    };
}

use crate::concrete::aci318::trace::Rec;
use crate::common::trace::TraceUnit as U;
use keystone_core::{FrameId, Model, SectionShape};
use serde::{Deserialize, Serialize};

/// Where the flange of a beam comes from (rectangular beams; a Tee section
/// always uses its own flange).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum FlangeInput {
    /// Rectangular beam (no flange).
    #[default]
    None,
    /// From the slab areas along the beam (T- or L-beam).
    FromSlab,
    /// Effective flange width (web included) and flange thickness, m.
    Given { width: f64, thickness: f64 },
}

impl FlangeInput {
    pub fn is_none(&self) -> bool {
        *self == Self::None
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::None => "Rectangular",
            Self::FromSlab => "T/L from the slab",
            Self::Given { .. } => "T with given flange",
        }
    }
}

/// One side of the web.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FlangeSide {
    /// Distance from the face of the web to the next web (clear distance sw)
    /// or to the free edge of the slab, m.
    pub clear: f64,
    /// The distance ends at another web (true) or at a free edge (false).
    pub to_web: bool,
}

impl FlangeSide {
    /// The overhang available to this beam: half the clear distance to the
    /// next web (ACI sw/2, EN bi of Figure 5.3), or the whole overhang to a
    /// free edge.
    pub fn available(&self) -> f64 {
        if self.to_web { 0.5 * self.clear } else { self.clear }
    }
}

/// Where the flange geometry came from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum FlangeSource {
    /// The Tee section of the frame.
    Section,
    /// The named slab areas along the beam.
    Slab(Vec<String>),
    /// Given effective width (used as given).
    Given(f64),
}

/// The flange of a T- or L-beam at its top (+2) face.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SlabFlange {
    /// Flange (slab) thickness hf, m.
    pub thickness: f64,
    /// The sides towards local −3 and +3 (`None`: no flange on that side).
    pub sides: [Option<FlangeSide>; 2],
    pub source: FlangeSource,
    /// Notes about the geometry (different slab thicknesses, …).
    pub notes: Vec<String>,
}

impl SlabFlange {
    /// Flange on one side only (L-beam).
    pub fn one_sided(&self) -> bool {
        self.sides.iter().filter(|s| s.is_some()).count() == 1
    }

    pub fn describe(&self) -> String {
        let kind = if self.one_sided() { "L-beam (flange on one side)" } else { "T-beam (flange on both sides)" };
        match &self.source {
            FlangeSource::Section => format!("{kind}: flange of the Tee section"),
            FlangeSource::Slab(names) => format!("{kind}: flange from slab area(s) {}", names.join(", ")),
            FlangeSource::Given(_) => "T-beam: effective flange width given in the design parameters".into(),
        }
    }

    /// Effective width to ACI 318-19 Table 6.3.2.1 for the web width `bw`
    /// and the clear span `ln`: per side the least of 8h, sw/2 and ℓn/8
    /// (flange on both sides) or 6h, sw/2 and ℓn/12 (one side only); h is
    /// the slab thickness and a free edge limits the overhang to the slab.
    pub fn aci_width(&self, bw: f64, ln: f64) -> f64 {
        self.aci_width_traced(bw, ln, &mut Rec::off())
    }

    pub(crate) fn aci_width_traced(&self, bw: f64, ln: f64, tr: &mut Rec) -> f64 {
        if let FlangeSource::Given(w) = self.source {
            return tr.given(aci!("6.3.2.1"), "Effective flange width (given)", "be", w, U::Length);
        }
        let one = self.one_sided();
        let (k_h, k_l) = if one { (6.0, 12.0) } else { (8.0, 8.0) };
        tr.note(|| {
            if one {
                "Table 6.3.2.1, flange on one side of the web: overhang ≤ 6h, sw/2 and ℓn/12".into()
            } else {
                "Table 6.3.2.1, flange on each side of the web: overhang ≤ 8h, sw/2 and ℓn/8 per side".into()
            }
        });
        let mut total = bw;
        for (k, side) in self.sides.iter().enumerate() {
            let Some(s) = side else { continue };
            let name = if k == 0 { "−3" } else { "+3" };
            let avail = s.available();
            let limit = if s.to_web { "sw/2" } else { "free edge" };
            let sym = format!("bo{name}");
            let o = tr.value(
                aci!("6.3.2.1"),
                &format!("Effective overhang on the {name} side ({limit}: {:.0} mm)", avail * 1e3),
                &sym,
                "min({k}·{h}, {avail}, {ℓn}/{m})",
                &[("k", k_h, U::Dimensionless), ("h", self.thickness, U::Length), ("avail", avail, U::Length), ("ℓn", ln, U::Length), ("m", k_l, U::Dimensionless)],
                (k_h * self.thickness).min(avail).min(ln / k_l).max(0.0),
                U::Length,
            );
            total += o;
        }
        tr.value(aci!("6.3.2.1"), "Effective flange width", "be", "{bw} + Σbo", &[("bw", bw, U::Length), ("Σbo", total - bw, U::Length)], total, U::Length)
    }

    /// Effective width to EN 1992-1-1 5.3.2.1 for the web width `bw` and the
    /// distance between points of zero moment `l0`: beff = bw + Σbeff,i with
    /// beff,i = 0.2·bi + 0.1·l0 ≤ 0.2·l0 and ≤ bi (5.7, 5.7a, 5.7b).
    pub fn ec2_width(&self, bw: f64, l0: Option<f64>) -> f64 {
        self.ec2_width_traced(bw, l0, &mut Rec::off())
    }

    pub(crate) fn ec2_width_traced(&self, bw: f64, l0: Option<f64>, tr: &mut Rec) -> f64 {
        if let FlangeSource::Given(w) = self.source {
            return tr.given(ec2!("5.3.2.1"), "Effective flange width (given)", "beff", w, U::Length);
        }
        let mut total = bw;
        for (k, side) in self.sides.iter().enumerate() {
            let Some(s) = side else { continue };
            let name = if k == 0 { "−3" } else { "+3" };
            let what = if s.to_web { "half the clear distance to the next web" } else { "overhang to the free edge" };
            let bi = tr.given(ec2!("5.3.2.1(3)"), &format!("{name} side: {what} (Figure 5.3)"), &format!("b{name}"), s.available(), U::Length);
            let w = match l0 {
                Some(l0) => tr.value(
                    ec2!("5.3.2.1(3) (5.7a, 5.7b)"),
                    &format!("Effective overhang on the {name} side"),
                    &format!("beff{name}"),
                    "min(0.2·{bi} + 0.1·{l0}, 0.2·{l0}, {bi})",
                    &[("bi", bi, U::Length), ("l0", l0, U::Length)],
                    (0.2 * bi + 0.1 * l0).min(0.2 * l0).min(bi).max(0.0),
                    U::Length,
                ),
                None => tr.given(ec2!("5.3.2.1(3) (5.7b)"), &format!("Effective overhang on the {name} side (upper bound beff,i ≤ bi)"), &format!("beff{name}"), bi, U::Length),
            };
            total += w;
        }
        tr.value(ec2!("5.3.2.1(3) (5.7)"), "Effective flange width", "beff", "{bw} + Σbeff,i", &[("bw", bw, U::Length), ("Σbeff,i", total - bw, U::Length)], total, U::Length)
    }
}

/// Distance between the points of zero moment around station `i` of a
/// moment diagram (the region where M has the sign of `m[i]`), with zero
/// crossings interpolated linearly between stations. The second value says
/// whether the region is closed by zero moment at both ends (it is not when
/// it reaches an end of the member with a moment there).
pub fn zero_moment_length(x: &[f64], m: &[f64], i: usize) -> (f64, bool) {
    let n = x.len().min(m.len());
    if n == 0 || i >= n {
        return (0.0, false);
    }
    let scale = m.iter().fold(0.0f64, |a, v| a.max(v.abs()));
    let tiny = 1e-9 * scale.max(1e-30);
    let sign = m[i].signum();
    let same = |k: usize| m[k] * sign > tiny;
    // Walk left.
    let mut lo = i;
    while lo > 0 && same(lo - 1) {
        lo -= 1;
    }
    let (start, closed_start) = if lo == 0 {
        (x[0], m[0].abs() <= tiny || !same(0))
    } else {
        let (x0, x1, m0, m1) = (x[lo - 1], x[lo], m[lo - 1], m[lo]);
        (if (m1 - m0).abs() > 0.0 { x0 + (x1 - x0) * (-m0) / (m1 - m0) } else { x0 }, true)
    };
    let mut hi = i;
    while hi + 1 < n && same(hi + 1) {
        hi += 1;
    }
    let (end, closed_end) = if hi + 1 == n {
        (x[n - 1], m[n - 1].abs() <= tiny || !same(n - 1))
    } else {
        let (x0, x1, m0, m1) = (x[hi], x[hi + 1], m[hi], m[hi + 1]);
        (if (m1 - m0).abs() > 0.0 { x0 + (x1 - x0) * (-m0) / (m1 - m0) } else { x1 }, true)
    };
    ((end - start).max(0.0), closed_start && closed_end)
}

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Local axes (1, 2, 3) of a frame as unit vectors.
pub(crate) fn frame_axes(model: &Model, frame: FrameId) -> Option<[V3; 3]> {
    let (a, b) = model.frame_endpoints(frame);
    let f = model.frames.get(frame)?;
    let r = keystone_solver::elements::frame::local_axes(a, b, f.local_angle(a, b))?;
    Some([0, 1, 2].map(|k| [r[(k, 0)], r[(k, 1)], r[(k, 2)]]))
}

/// Web width of a frame's section for the clear distance between webs.
fn web_width(model: &Model, frame: FrameId) -> Option<f64> {
    let s = model.sections.get(model.frames.get(frame)?.section)?;
    match *s.shape.design_shape() {
        SectionShape::Rectangle { width, .. } => Some(width),
        SectionShape::Tee { web_thickness, .. } => Some(web_thickness),
        _ => None,
    }
}

/// The flange of beam `frame` (web width `bw`, depth `h`) from the slab
/// areas along it; `Ok(None)` when no area has an edge on the beam.
pub fn slab_flange(model: &Model, frame: FrameId, bw: f64, h: f64) -> Result<Option<SlabFlange>, String> {
    let Some([e1, e2, e3]) = frame_axes(model, frame) else {
        return Err("the frame has zero length".into());
    };
    let (a, b) = model.frame_endpoints(frame);
    let len = dot(sub(b, a), e1);
    let tol = (1e-3 * len).max(1e-3);
    if e2[2] < -1e-6 {
        return Err("local axis 2 of the beam points downwards: the slab flange is taken at the +2 face, so it cannot be found from the slab".into());
    }
    // Per side: thickness, extent from the beam axis, area names.
    let mut found: [Vec<(f64, f64, String)>; 2] = [Vec::new(), Vec::new()];
    for (id, area) in model.areas.iter() {
        let pts = model.area_points(id);
        if pts.len() < 3 {
            continue;
        }
        // The area must lie in the plane through the beam normal to local 2.
        if pts.iter().any(|p| dot(sub(*p, a), e2).abs() > tol) {
            continue;
        }
        let on_line = |p: V3| {
            let r = sub(p, a);
            dot(r, e2).abs() <= tol && dot(r, e3).abs() <= tol
        };
        let mut touches = false;
        for k in 0..pts.len() {
            let (p, q) = (pts[k], pts[(k + 1) % pts.len()]);
            if on_line(p) && on_line(q) {
                let (s0, s1) = (dot(sub(p, a), e1), dot(sub(q, a), e1));
                let overlap = s0.max(s1).min(len) - s0.min(s1).max(0.0);
                if overlap > tol {
                    touches = true;
                    break;
                }
            }
        }
        if !touches {
            continue;
        }
        let side_of = |p: V3| dot(sub(p, a), e3);
        let far = pts.iter().map(|p| side_of(*p)).fold(0.0f64, |m, v| if v.abs() > m.abs() { v } else { m });
        if far.abs() <= tol {
            continue;
        }
        let Some(sec) = model.shell_sections.get(area.section) else { continue };
        let k = usize::from(far > 0.0);
        found[k].push((sec.thickness, far.abs(), area.name.clone()));
    }
    if found.iter().all(|f| f.is_empty()) {
        return Ok(None);
    }
    let mut notes = Vec::new();
    let mut names = Vec::new();
    let mut thickness = f64::INFINITY;
    let mut sides = [None, None];
    for (k, list) in found.iter().enumerate() {
        if list.is_empty() {
            continue;
        }
        let hf = list.iter().map(|v| v.0).fold(f64::INFINITY, f64::min);
        thickness = thickness.min(hf);
        let extent = list.iter().map(|v| v.1).fold(f64::INFINITY, f64::min);
        names.extend(list.iter().map(|v| v.2.clone()));
        // A parallel frame on the far edge is the next web.
        let sign = if k == 0 { -1.0 } else { 1.0 };
        let other = model.frames.iter().find_map(|(fid, _)| {
            if fid == frame {
                return None;
            }
            let (p, q) = model.frame_endpoints(fid);
            let at = |x: V3| {
                let r = sub(x, a);
                dot(r, e2).abs() <= tol && (dot(r, e3) - sign * extent).abs() <= tol
            };
            if !(at(p) && at(q)) {
                return None;
            }
            let (s0, s1) = (dot(sub(p, a), e1), dot(sub(q, a), e1));
            (s0.max(s1).min(len) - s0.min(s1).max(0.0) > tol).then(|| web_width(model, fid).unwrap_or(bw))
        });
        sides[k] = Some(match other {
            Some(bw2) => FlangeSide { clear: (extent - 0.5 * bw - 0.5 * bw2).max(0.0), to_web: true },
            None => FlangeSide { clear: (extent - 0.5 * bw).max(0.0), to_web: false },
        });
    }
    if found.iter().flatten().any(|v| v.0 != thickness) {
        notes.push(format!("the slab areas along the beam have different thicknesses: the smallest, {:.0} mm, is used", thickness * 1e3));
    }
    if !(thickness < h) {
        return Err(format!("the slab ({:.0} mm) is not thinner than the beam ({:.0} mm)", thickness * 1e3, h * 1e3));
    }
    names.sort();
    names.dedup();
    Ok(Some(SlabFlange { thickness, sides, source: FlangeSource::Slab(names), notes }))
}

/// The flange of a Tee section (both overhangs to free edges).
pub fn section_flange(flange_width: f64, flange_thickness: f64, web: f64) -> SlabFlange {
    let o = 0.5 * (flange_width - web).max(0.0);
    let side = FlangeSide { clear: o, to_web: false };
    SlabFlange { thickness: flange_thickness, sides: [Some(side), Some(side)], source: FlangeSource::Section, notes: Vec::new() }
}

/// A given flange: effective width and thickness used as given.
pub fn given_flange(width: f64, thickness: f64, web: f64) -> SlabFlange {
    let o = 0.5 * (width - web).max(0.0);
    let side = FlangeSide { clear: o, to_web: false };
    SlabFlange { thickness, sides: [Some(side), Some(side)], source: FlangeSource::Given(width), notes: Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_moment_regions() {
        // Fixed-end beam under uniform load: M = q·(6·x·L − 6·x² − L²)/12 (sagging +):
        // zeros at x = L·(1/2 ± 1/(2√3)), sagging length L/√3.
        let l = 6.0;
        let x: Vec<f64> = (0..=600).map(|k| k as f64 * l / 600.0).collect();
        let m: Vec<f64> = x.iter().map(|&x| (6.0 * x * l - 6.0 * x * x - l * l) / 12.0).collect();
        let (s, closed) = zero_moment_length(&x, &m, 300);
        assert!((s - l / 3f64.sqrt()).abs() < 1e-3, "{s}");
        assert!(closed);
        // Hogging at the end reaches the support with a moment there: not closed.
        let (h, closed) = zero_moment_length(&x, &m, 0);
        assert!((h - l * (0.5 - 0.5 / 3f64.sqrt())).abs() < 1e-3, "{h}");
        assert!(!closed);
        // Simply supported: zero at both ends, the whole span.
        let m: Vec<f64> = x.iter().map(|&x| x * (l - x)).collect();
        let (s, closed) = zero_moment_length(&x, &m, 300);
        assert!((s - l).abs() < 1e-12 && closed);
    }
}
