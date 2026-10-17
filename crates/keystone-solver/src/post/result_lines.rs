//! Result lines: a shell result along a line across areas, as a diagram,
//! with its integral (definitions in [`keystone_core::model::result_lines`]).
//!
//! A line is first resolved against the model and the analysis mesh into
//! *segments* ([`LineGeometry`]): where the plane through the line and its
//! projection axis crosses an analysis element (an area, or an element of a
//! meshed area), between the line's end points. Along a segment the result
//! is interpolated from the element's corner values (bilinear, the element's
//! own values: not smoothed across elements). Where the line runs exactly
//! along an element edge, the two elements beside it share the segment and
//! their values are averaged (the smoothed value at the edge).
//!
//! The integral uses three Gauss points per segment (exact for the bilinear
//! interpolation of a straight segment). Static cases and linear
//! combinations are evaluated directly; the integral of response spectrum
//! cases is combined mode by mode, and that of combinations by their rules
//! ([`super::section_cuts::linear_response`]); the diagrams of envelopes
//! (Max and Min) come from the envelopes of the stress resultants.

use super::section_cuts::{self, CutForces, area_weights};
use crate::elements::shell::shell_axes;
use crate::results::{AnalysisMesh, AnalysisResults, StaticResult};
use keystone_core::model::storeys::levels::level_tolerance;
use keystone_core::*;
use serde::Serialize;

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn lerp(a: V3, b: V3, t: f64) -> V3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// One analysis element a segment reads its values from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Part {
    pub area: AreaId,
    /// Mesh element of a meshed area (`None`: the area is one element).
    pub element: Option<usize>,
    pub corners: Vec<V3>,
    /// Each corner's index into the area's joints (one element) or into the
    /// meshed area's nodes (for displacements).
    pub nodes: Vec<usize>,
    /// Share of the value (1, or ½ for each element beside an edge the line
    /// runs along).
    pub weight: f64,
    /// Local axes 1, 2, 3 of the element (rows, global components).
    pub axes: [V3; 3],
}

/// A straight piece of the line on one element (or along an edge between two).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Segment {
    pub parts: Vec<Part>,
    pub a: V3,
    pub b: V3,
    /// Distances of `a` and `b` along the line from its start (a < b).
    pub s: [f64; 2],
    /// Direction of the line on the element (from start towards end).
    pub t: V3,
}

/// A result line resolved against the model.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LineGeometry {
    pub segments: Vec<Segment>,
    /// Length of the line between its end points (across the projection axis).
    pub length: f64,
    /// Length of the line over areas (the sum of the segments).
    pub covered: f64,
    pub notes: Vec<String>,
}

/// The analysis elements of an area with their corner node indices.
fn elements(model: &Model, mesh: &AnalysisMesh, area: AreaId) -> Vec<(Option<usize>, Vec<V3>, Vec<usize>)> {
    match mesh.areas.get(&area) {
        None => {
            let n = model.areas[area].joints.len();
            vec![(None, model.area_points(area), (0..n).collect())]
        }
        Some(m) => (0..m.elements.len())
            .map(|e| {
                let n = if m.is_triangle(e) { 3 } else { 4 };
                (Some(e), m.element_points(e), m.elements[e][..n].iter().map(|&k| k as usize).collect())
            })
            .collect(),
    }
}

/// Resolves `line` against `model` and the analysis mesh of its meshed areas.
pub fn prepare(model: &Model, mesh: &AnalysisMesh, line: &ResultLine) -> Result<LineGeometry, String> {
    let axis = line.projection.vector();
    let d = sub(line.end, line.start);
    let across = sub(d, scale(axis, dot(d, axis)));
    let length = norm(across);
    let tol = level_tolerance(model);
    if length <= tol {
        return Err(format!("The line is shorter than the tolerance across the projection axis {}.", line.projection.label()));
    }
    let dir = scale(across, 1.0 / length);
    // Plane through the line and the axis.
    let normal = cross(dir, axis);
    let dist = |p: V3| dot(sub(p, line.start), normal);
    let along = |p: V3| dot(sub(p, line.start), dir);
    let areas: Vec<AreaId> = if line.areas.is_empty() { model.areas.ids().collect() } else { line.areas.iter().copied().filter(|&a| model.areas.contains(a)).collect() };
    if areas.is_empty() {
        return Err(if line.areas.is_empty() { "The model has no areas.".into() } else { "The line's areas were deleted.".into() });
    }
    let mut segments: Vec<Segment> = Vec::new();
    let mut on_edges: Vec<Segment> = Vec::new();
    for a in areas {
        for (element, pts, nodes) in elements(model, mesh, a) {
            let dv: Vec<f64> = pts.iter().map(|&p| dist(p)).collect();
            let n = pts.len();
            let zero: Vec<usize> = (0..n).filter(|&k| dv[k].abs() <= tol).collect();
            if dv.iter().all(|&v| v > tol) || dv.iter().all(|&v| v < -tol) || zero.len() == n {
                continue;
            }
            // Edge on the plane, the rest on one side: half of the edge's value.
            let edge = zero.len() == 2 && (dv.iter().all(|&v| v >= -tol) || dv.iter().all(|&v| v <= tol));
            let mut cuts: Vec<V3> = zero.iter().map(|&k| pts[k]).collect();
            for k in 0..n {
                let (d0, d1) = (dv[k], dv[(k + 1) % n]);
                if d0.abs() > tol && d1.abs() > tol && (d0 < 0.0) != (d1 < 0.0) {
                    cuts.push(lerp(pts[k], pts[(k + 1) % n], d0 / (d0 - d1)));
                }
            }
            let mut best: Option<(V3, V3, f64)> = None;
            for (i, &p) in cuts.iter().enumerate() {
                for &q in &cuts[i + 1..] {
                    let l = norm(sub(q, p));
                    if best.is_none_or(|b| l > b.2) {
                        best = Some((p, q, l));
                    }
                }
            }
            let Some((mut pa, mut pb, _)) = best.filter(|b| b.2 > tol) else { continue };
            let (mut sa, mut sb) = (along(pa), along(pb));
            if sa > sb {
                std::mem::swap(&mut pa, &mut pb);
                std::mem::swap(&mut sa, &mut sb);
            }
            // Clip to the line's end points.
            if sb < 0.0 || sa > length || sb - sa <= tol {
                continue;
            }
            let clip = |s: f64| ((s - sa) / (sb - sa)).clamp(0.0, 1.0);
            let (t0, t1) = (clip(0.0), clip(length));
            let (qa, qb) = (lerp(pa, pb, t0), lerp(pa, pb, t1));
            if norm(sub(qb, qa)) <= tol {
                continue;
            }
            let Some(rot) = shell_axes(&pts) else { continue };
            let row = |k: usize| -> V3 { [rot[(k, 0)], rot[(k, 1)], rot[(k, 2)]] };
            let t = scale(sub(qb, qa), 1.0 / norm(sub(qb, qa)));
            let part = Part { area: a, element, corners: pts.clone(), nodes, weight: if edge { 0.5 } else { 1.0 }, axes: [row(0), row(1), row(2)] };
            let seg = Segment { parts: vec![part], a: qa, b: qb, s: [along(qa), along(qb)], t };
            if edge { on_edges.push(seg) } else { segments.push(seg) }
        }
    }
    // Elements on both sides of an edge share one segment.
    let mut lone = 0;
    while let Some(mut seg) = on_edges.pop() {
        if let Some(k) = on_edges.iter().position(|o| norm(sub(o.a, seg.a)) <= tol && norm(sub(o.b, seg.b)) <= tol) {
            let other = on_edges.remove(k);
            seg.parts.extend(other.parts);
        } else {
            // An edge of the model's boundary: the one element there.
            seg.parts[0].weight = 1.0;
            lone += 1;
        }
        segments.push(seg);
    }
    segments.sort_by(|x, y| x.s[0].total_cmp(&y.s[0]));
    let covered: f64 = segments.iter().map(|s| s.s[1] - s.s[0]).sum();
    let mut notes = Vec::new();
    if lone > 0 {
        notes.push("Parts of the line run along the edge of an area: the values of the element beside it.".into());
    }
    if covered < length - tol {
        notes.push(format!("The line crosses areas over {covered:.3} m of its {length:.3} m."));
    }
    if segments.is_empty() {
        return Err("The line crosses no area.".into());
    }
    Ok(LineGeometry { segments, length, covered, notes })
}

/// Section quantity of stress resultants `v` = [F11, F22, F12, M11, M22,
/// M12, V13, V23] on a section with normal `n` and direction `t` (local
/// components: n1, n2 and t1, t2).
fn section_value(q: LineQuantity, v: &[f64; 8], n: [f64; 2], t: [f64; 2]) -> f64 {
    let [f11, f22, f12, m11, m22, m12, v13, v23] = *v;
    match q {
        LineQuantity::F11 => f11,
        LineQuantity::F22 => f22,
        LineQuantity::F12 => f12,
        LineQuantity::M11 => m11,
        LineQuantity::M22 => m22,
        LineQuantity::M12 => m12,
        LineQuantity::V13 => v13,
        LineQuantity::V23 => v23,
        LineQuantity::Nn => f11 * n[0] * n[0] + 2.0 * f12 * n[0] * n[1] + f22 * n[1] * n[1],
        LineQuantity::Mn => m11 * n[0] * n[0] + 2.0 * m12 * n[0] * n[1] + m22 * n[1] * n[1],
        LineQuantity::Mnt => m11 * t[0] * n[0] + m12 * (t[0] * n[1] + t[1] * n[0]) + m22 * t[1] * n[1],
        LineQuantity::Vn => v13 * n[0] + v23 * n[1],
        LineQuantity::Ux | LineQuantity::Uy | LineQuantity::Uz => 0.0,
    }
}

/// One point of a diagram.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Sample {
    /// Distance along the line from its start (m).
    pub s: f64,
    pub point: V3,
    pub value: f64,
}

impl Part {
    /// The value of `q` at `p` (on the element) for the line direction `t`.
    fn value(&self, model: &Model, r: &StaticResult, q: LineQuantity, p: V3, t: V3) -> Option<f64> {
        let ar = r.areas.get(&self.area)?;
        let [x, y, z] = self.axes;
        let rot = nalgebra::Matrix3::new(x[0], x[1], x[2], y[0], y[1], y[2], z[0], z[1], z[2]);
        let w = area_weights(&self.corners, &rot, p);
        if let Some(d) = match q {
            LineQuantity::Ux => Some(0),
            LineQuantity::Uy => Some(1),
            LineQuantity::Uz => Some(2),
            _ => None,
        } {
            let mut u = 0.0;
            for (k, &node) in self.nodes.iter().enumerate() {
                let disp = match self.element {
                    None => r.displacements.get(model.areas[self.area].joints.get(node)?)?[d],
                    Some(_) => ar.mesh.as_ref()?.displacements.get(node)?[d],
                };
                u += w[k] * disp;
            }
            return Some(u);
        }
        let values: &[[f64; 8]] = match self.element {
            None => &ar.forces[..],
            Some(e) => ar.mesh.as_ref()?.forces.get(4 * e..4 * e + 4)?,
        };
        if values.len() < self.corners.len() {
            return None;
        }
        let v: [f64; 8] = std::array::from_fn(|c| w.iter().zip(values).map(|(w, f)| w * f[c]).sum());
        let [e1, e2, e3] = self.axes;
        // In the element's plane: t, and n = t × e3.
        let tt = sub(t, scale(e3, dot(t, e3)));
        let tl = norm(tt);
        if tl <= 0.0 {
            return None;
        }
        let tt = scale(tt, 1.0 / tl);
        let n = cross(tt, e3);
        Some(section_value(q, &v, [dot(n, e1), dot(n, e2)], [dot(tt, e1), dot(tt, e2)]))
    }
}

impl Segment {
    fn value(&self, model: &Model, r: &StaticResult, q: LineQuantity, x: f64) -> Option<f64> {
        let p = lerp(self.a, self.b, x);
        let mut v = 0.0;
        for part in &self.parts {
            v += part.weight * part.value(model, r, q, p, self.t)?;
        }
        Some(v)
    }

    /// Normal of the diagram: the first element's local 3.
    pub fn up(&self) -> V3 {
        self.parts[0].axes[2]
    }

    /// The in-plane normal of the section (n = t × local 3).
    pub fn normal(&self) -> V3 {
        cross(self.t, self.up())
    }
}

impl LineGeometry {
    /// Samples of `q` along each segment (five per segment: ends, quarters).
    pub fn samples(&self, model: &Model, r: &StaticResult, q: LineQuantity) -> Vec<Vec<Sample>> {
        self.segments
            .iter()
            .map(|seg| {
                (0..=4)
                    .filter_map(|k| {
                        let x = k as f64 / 4.0;
                        let value = seg.value(model, r, q, x)?;
                        Some(Sample { s: seg.s[0] + x * (seg.s[1] - seg.s[0]), point: lerp(seg.a, seg.b, x), value })
                    })
                    .collect()
            })
            .collect()
    }

    /// ∫ q ds along the line (three Gauss points per segment).
    pub fn integral(&self, model: &Model, r: &StaticResult, q: LineQuantity) -> f64 {
        let g = 0.5 * 0.6f64.sqrt();
        let gauss = [(0.5 - g, 5.0 / 18.0), (0.5, 8.0 / 18.0), (0.5 + g, 5.0 / 18.0)];
        self.segments
            .iter()
            .map(|seg| {
                let len = seg.s[1] - seg.s[0];
                gauss.iter().map(|&(x, w)| w * len * seg.value(model, r, q, x).unwrap_or(0.0)).sum::<f64>()
            })
            .sum()
    }
}

/// The diagram of one source and step ("" for a static case, "Max" or "Min").
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LineDiagram {
    pub source: ResultSource,
    pub step: &'static str,
    /// Samples per segment.
    pub samples: Vec<Vec<Sample>>,
    /// ∫ q ds over the line (`None`: not available, e.g. time history).
    pub integral: Option<f64>,
    /// Largest and smallest sampled value.
    pub max: f64,
    pub min: f64,
}

impl LineDiagram {
    /// The sample with the largest |value|.
    pub fn extreme(&self) -> Option<Sample> {
        self.samples.iter().flatten().copied().max_by(|a, b| a.value.abs().total_cmp(&b.value.abs()))
    }
}

/// The diagrams of one result line for every source.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LineResult {
    pub line: ResultLineId,
    pub name: String,
    pub quantity: LineQuantity,
    pub geometry: Result<LineGeometry, String>,
    pub diagrams: Vec<LineDiagram>,
}

impl LineResult {
    pub fn diagrams_of(&self, src: ResultSource) -> Vec<&LineDiagram> {
        self.diagrams.iter().filter(|d| d.source == src).collect()
    }
}

/// The diagram of `line` (resolved as `g`) for `source`.
pub fn line_diagrams(model: &Model, results: &AnalysisResults, g: &LineGeometry, q: LineQuantity, source: ResultSource) -> Vec<LineDiagram> {
    let integral: Option<CutForces> = section_cuts::linear_response(model, results, &|r: &StaticResult| [g.integral(model, r, q), 0.0, 0.0, 0.0, 0.0, 0.0], source);
    super::storeys::sides(results, source)
        .into_iter()
        .map(|(step, r)| {
            let samples = g.samples(model, r, q);
            let (max, min) = samples.iter().flatten().fold((f64::NEG_INFINITY, f64::INFINITY), |(hi, lo), s| (hi.max(s.value), lo.min(s.value)));
            LineDiagram {
                source,
                step,
                samples,
                integral: integral.map(|c| if step == "Min" { c.min[0] } else { c.max[0] }),
                max: if max.is_finite() { max } else { 0.0 },
                min: if min.is_finite() { min } else { 0.0 },
            }
        })
        .collect()
}

/// Diagrams of every result line of the model for every static case and
/// combination with results.
pub fn result_line_results(model: &Model, results: &AnalysisResults) -> Vec<LineResult> {
    let sources = section_cuts::result_sources(model, results);
    let mesh = crate::analysis_mesh(model).unwrap_or_default();
    model
        .result_lines
        .iter()
        .map(|(id, line)| {
            let geometry = prepare(model, &mesh, line);
            let diagrams = match &geometry {
                Ok(g) => sources.iter().flat_map(|&s| line_diagrams(model, results, g, line.quantity, s)).collect(),
                Err(_) => Vec::new(),
            };
            LineResult { line: id, name: line.name.clone(), quantity: line.quantity, geometry, diagrams }
        })
        .collect()
}
