//! Opening loads: a pressure over an opening carried to the opening's edges.
//!
//! A hatch, skylight or grating covering an opening loads the slab or wall
//! around it, not the hole. An [`OpeningLoad`] is a uniform pressure over the
//! opening (per true or projected area) that the analysis applies as line
//! loads along the opening's edges, on the mesh nodes there (an area with an
//! opening is always meshed). Two distributions:
//!
//! - [`OpeningDistribution::Tributary`] (default): every point of the opening
//!   goes to the nearest edge, the angle-bisector (roof-line) split of a
//!   two-way slab. On a convex opening the depth of an edge's region at a
//!   point of the edge is min over the other edges j of dⱼ/(1 − nⱼ·nₖ) (dⱼ the
//!   distance to edge line j, n the inward normals), a concave piecewise
//!   linear function: a rectangle a × b (a ≥ b) puts trapezoids of height
//!   q·b/2 on the long sides and triangles of height q·b/2 on the short ones.
//!   Concave openings use the constant rule (with a warning in the analysis).
//! - [`OpeningDistribution::Constant`]: the same line load q·A/P on every
//!   edge (A the opening's area, P its perimeter).
//!
//! Either way the edge loads add up to q·A (Σ edge loads = q·A_opening).

use crate::ids::*;
use crate::loads::LoadDirection;
use crate::model::Model;
use crate::polygon::{P2, PolygonPlane, signed_area};
use serde::{Deserialize, Serialize};

/// How an opening load is shared between the opening's edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum OpeningDistribution {
    /// Each part of the opening to its nearest edge (angle bisectors).
    #[default]
    Tributary,
    /// The same load per length on every edge.
    Constant,
}

impl OpeningDistribution {
    pub const ALL: [OpeningDistribution; 2] = [Self::Tributary, Self::Constant];

    pub fn label(self) -> &'static str {
        match self {
            Self::Tributary => "Tributary (bisectors)",
            Self::Constant => "Constant along the edges",
        }
    }

    fn is_default(&self) -> bool {
        *self == Self::Tributary
    }
}

/// A uniform pressure over an opening, applied to its edges.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpeningLoad {
    pub pattern: PatternId,
    pub opening: OpeningId,
    /// Gravity, a global direction, or local 3 (the opening's normal by the
    /// right-hand rule along its corners).
    pub direction: LoadDirection,
    /// Pressure (N/m²).
    pub value: f64,
    /// The pressure is per area projected on the plane normal to a global
    /// direction (|n·d| per true area).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub projected: bool,
    #[serde(default, skip_serializing_if = "OpeningDistribution::is_default")]
    pub distribution: OpeningDistribution,
}

/// The directions an opening load may have.
pub const OPENING_LOAD_DIRECTIONS: [LoadDirection; 5] =
    [LoadDirection::Gravity, LoadDirection::GlobalX, LoadDirection::GlobalY, LoadDirection::GlobalZ, LoadDirection::Local3];

/// A line load along one edge piece: from `a` to `b`, `wa` and `wb` N/m
/// (linear in between), acting along `dir` (a unit vector).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeLoad {
    /// The edge of the opening (from corner `edge` to the next).
    pub edge: usize,
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub wa: f64,
    pub wb: f64,
    pub dir: [f64; 3],
}

impl EdgeLoad {
    pub fn length(&self) -> f64 {
        crate::model::distance(self.a, self.b)
    }

    /// ∫ w ds (N).
    pub fn total(&self) -> f64 {
        0.5 * (self.wa + self.wb) * self.length()
    }
}

/// The edge loads of an opening load and whether the tributary rule had to
/// fall back to the constant rule (a concave opening).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OpeningEdgeLoads {
    pub pieces: Vec<EdgeLoad>,
    pub fell_back: bool,
    /// The opening's area (m²) and the pressure per true area (N/m²).
    pub area: f64,
    pub pressure: f64,
}

impl OpeningLoad {
    /// Why the load cannot be applied (`None` when it can).
    pub fn problem(&self, model: &Model) -> Option<String> {
        if !self.value.is_finite() {
            return Some("the value is not a number".into());
        }
        if !OPENING_LOAD_DIRECTIONS.contains(&self.direction) {
            return Some(format!("an opening load acts along gravity, a global axis or local 3, not {}", self.direction.label()));
        }
        match model.opening_points(self.opening) {
            None => Some("its opening no longer exists".into()),
            Some(p) if PolygonPlane::of_polygon(&p).is_none() => Some("its opening has no area".into()),
            Some(_) => None,
        }
    }

    /// The line loads along the opening's edges (empty when the load cannot
    /// be applied). The values carry the load's value and direction; a
    /// factor (pattern scale) multiplies them later.
    pub fn edge_loads(&self, model: &Model) -> OpeningEdgeLoads {
        if self.problem(model).is_some() {
            return OpeningEdgeLoads::default();
        }
        let pts = model.opening_points(self.opening).expect("checked");
        let plane = PolygonPlane::of_polygon(&pts).expect("checked");
        let dir = match self.direction {
            LoadDirection::Local3 => plane.n,
            d => d.global_vector().expect("a global direction"),
        };
        let factor = if self.projected { self.direction.projected_area_factor(plane.n) } else { 1.0 };
        let q = self.value * factor;
        let poly: Vec<P2> = pts.iter().map(|&p| plane.to2(p)).collect();
        let area = signed_area(&poly).abs();
        let (depths, fell_back) = match self.distribution {
            OpeningDistribution::Tributary => match tributary_depths(&poly) {
                Some(d) => (d, false),
                None => (constant_depths(&poly), true),
            },
            OpeningDistribution::Constant => (constant_depths(&poly), false),
        };
        let n = pts.len();
        let mut pieces = Vec::new();
        for (k, prof) in depths.into_iter().enumerate() {
            let (a, b) = (pts[k], pts[(k + 1) % n]);
            for w in prof.windows(2) {
                let ((s0, d0), (s1, d1)) = (w[0], w[1]);
                if s1 - s0 <= 0.0 {
                    continue;
                }
                let at = |s: f64| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * s);
                pieces.push(EdgeLoad { edge: k, a: at(s0), b: at(s1), wa: q * d0, wb: q * d1, dir });
            }
        }
        OpeningEdgeLoads { pieces, fell_back, area, pressure: q }
    }
}

/// Per edge, the load depth (m) at breakpoints (s relative 0…1, depth):
/// A/P everywhere.
fn constant_depths(poly: &[P2]) -> Vec<Vec<(f64, f64)>> {
    let n = poly.len();
    let perimeter: f64 = (0..n).map(|k| dist2(poly[k], poly[(k + 1) % n])).sum();
    let d = signed_area(poly).abs() / perimeter;
    (0..n).map(|_| vec![(0.0, d), (1.0, d)]).collect()
}

fn dist2(a: P2, b: P2) -> f64 {
    ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt()
}

/// The tributary depths of a convex polygon (`None` when it is not convex):
/// at a point p of edge k the region of the points nearer to edge k than to
/// any other edge reaches depth t(p) = min over j ≠ k of dⱼ(p) / (1 − nⱼ·nₖ),
/// dⱼ(p) the inward distance from p to the line of edge j. Each depth is the
/// lower envelope of linear functions of s, evaluated exactly at its kinks.
fn tributary_depths(poly: &[P2]) -> Option<Vec<Vec<(f64, f64)>>> {
    let n = poly.len();
    let sign = if signed_area(poly) >= 0.0 { 1.0 } else { -1.0 };
    // Inward unit normals and the lines (point, normal).
    let mut normals = Vec::with_capacity(n);
    for k in 0..n {
        let (a, b) = (poly[k], poly[(k + 1) % n]);
        let l = dist2(a, b);
        if l <= 0.0 {
            return None;
        }
        // Counter-clockwise polygon: the interior is to the left.
        normals.push([-(b[1] - a[1]) / l * sign, (b[0] - a[0]) / l * sign]);
    }
    let dist = |j: usize, p: P2| (p[0] - poly[j][0]) * normals[j][0] + (p[1] - poly[j][1]) * normals[j][1];
    // Convex: every corner on the inner side of every edge line.
    let size = (0..n).map(|k| dist2(poly[0], poly[k])).fold(0.0, f64::max);
    if (0..n).any(|j| (0..n).any(|i| dist(j, poly[i]) < -1e-9 * size)) {
        return None;
    }
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        let (a, b) = (poly[k], poly[(k + 1) % n]);
        let at = |s: f64| [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s];
        // Each other edge j bounds the depth by c0 + c1·s (linear in s).
        let mut lines: Vec<(f64, f64)> = Vec::new();
        for j in (0..n).filter(|&j| j != k) {
            let c = normals[j][0] * normals[k][0] + normals[j][1] * normals[k][1];
            if c >= 1.0 - 1e-12 {
                continue; // a collinear edge in the same direction: no bound
            }
            let (d0, d1) = (dist(j, at(0.0)), dist(j, at(1.0)));
            lines.push((d0 / (1.0 - c), (d1 - d0) / (1.0 - c)));
        }
        let depth = |s: f64| lines.iter().map(|(c0, c1)| c0 + c1 * s).fold(f64::INFINITY, f64::min).max(0.0);
        let mut ss = vec![0.0, 1.0];
        for (i, l1) in lines.iter().enumerate() {
            for l2 in &lines[i + 1..] {
                let dc = l1.1 - l2.1;
                if dc.abs() > 1e-15 {
                    let s = (l2.0 - l1.0) / dc;
                    if s > 0.0 && s < 1.0 {
                        ss.push(s);
                    }
                }
            }
        }
        ss.sort_by(f64::total_cmp);
        ss.dedup_by(|x, y| (*x - *y).abs() < 1e-12);
        // Keep only the kinks of the envelope.
        let mut prof: Vec<(f64, f64)> = ss.iter().map(|&s| (s, depth(s))).collect();
        let mut k2 = 1;
        while k2 + 1 < prof.len() {
            let (p, c, nx) = (prof[k2 - 1], prof[k2], prof[k2 + 1]);
            let mid = p.1 + (nx.1 - p.1) * (c.0 - p.0) / (nx.0 - p.0);
            if (mid - c.1).abs() <= 1e-12 * size.max(1.0) {
                prof.remove(k2);
            } else {
                k2 += 1;
            }
        }
        out.push(prof);
    }
    Some(out)
}

impl Model {
    /// Deletes the opening loads of the openings in `ids`.
    pub(crate) fn drop_opening_loads(&mut self, ids: &std::collections::BTreeSet<OpeningId>) {
        if self.opening_loads.iter().any(|l| ids.contains(&l.opening)) {
            self.opening_loads.retain(|l| !ids.contains(&l.opening));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loads::PatternType;

    fn with_opening(corners: &[[f64; 3]]) -> (Model, PatternId, OpeningId) {
        let mut m = Model::new("t");
        let p = m.add_pattern("HATCH", PatternType::Dead, 0.0);
        let js = corners.iter().map(|&c| m.add_joint(c)).collect();
        let o = m.add_opening(js);
        (m, p, o)
    }

    fn load(p: PatternId, o: OpeningId, value: f64, distribution: OpeningDistribution) -> OpeningLoad {
        OpeningLoad { pattern: p, opening: o, direction: LoadDirection::Gravity, value, projected: false, distribution }
    }

    fn edge_totals(e: &OpeningEdgeLoads, edges: usize) -> Vec<f64> {
        let mut t = vec![0.0; edges];
        for p in &e.pieces {
            t[p.edge] += p.total();
        }
        t
    }

    /// Hand case: a 2 × 1 m opening under q = 5 kPa (A = 2 m², q·A = 10 kN).
    /// Bisectors at 45° from the corners: the long sides carry trapezoids
    /// 2 m long at the edge, 1 m at the ridge, 0.5 m deep:
    /// q·0.5·(2 + 1)/2 = 3.75 kN each; the short sides triangles 1 m wide,
    /// 0.5 m deep: q·0.5·1/2 = 1.25 kN each. Peak line load q·b/2 = 2.5 kN/m.
    #[test]
    fn a_rectangle_takes_trapezoids_and_triangles() {
        let (m, p, o) = with_opening(&[[0.0, 0.0, 3.0], [2.0, 0.0, 3.0], [2.0, 1.0, 3.0], [0.0, 1.0, 3.0]]);
        let e = load(p, o, 5e3, OpeningDistribution::Tributary).edge_loads(&m);
        assert!(!e.fell_back);
        let t = edge_totals(&e, 4);
        for (got, want) in t.iter().zip([3750.0, 1250.0, 3750.0, 1250.0]) {
            assert!((got - want).abs() < 1e-9, "{t:?}");
        }
        assert!((t.iter().sum::<f64>() - 5e3 * 2.0).abs() < 1e-9, "Σ edge loads = q·A");
        let peak = e.pieces.iter().map(|p| p.wa.max(p.wb)).fold(0.0, f64::max);
        assert!((peak - 2500.0).abs() < 1e-9);
        // Long edge: rises over 0.5 m, flat 1 m, falls 0.5 m.
        let long: Vec<&EdgeLoad> = e.pieces.iter().filter(|x| x.edge == 0).collect();
        assert_eq!(long.len(), 3, "{long:?}");
        assert!((long[0].length() - 0.5).abs() < 1e-12 && long[0].wa.abs() < 1e-9 && (long[0].wb - 2500.0).abs() < 1e-9);
        assert!(e.pieces.iter().all(|x| x.dir == [0.0, 0.0, -1.0]));
        // Constant: q·A/P = 10 kN / 6 m on every edge.
        let c = load(p, o, 5e3, OpeningDistribution::Constant).edge_loads(&m);
        assert!(c.pieces.iter().all(|x| (x.wa - 1e4 / 6.0).abs() < 1e-9 && (x.wb - 1e4 / 6.0).abs() < 1e-9));
        assert!((edge_totals(&c, 4).iter().sum::<f64>() - 1e4).abs() < 1e-9);
    }

    /// Equilibrium on less regular shapes: a triangle (its incentre splits
    /// it, each side taking r·side/2), a regular 24-gon and a skewed quadrilateral.
    #[test]
    fn edge_loads_add_up_to_the_pressure_times_the_area() {
        // Right triangle 3-4-5: inradius r = (3 + 4 − 5)/2 = 1, side shares q·r·side/2.
        let (m, p, o) = with_opening(&[[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [0.0, 3.0, 0.0]]);
        let t = edge_totals(&load(p, o, 2.0, OpeningDistribution::Tributary).edge_loads(&m), 3);
        for (got, side) in t.iter().zip([4.0, 5.0, 3.0]) {
            assert!((got - 2.0 * 1.0 * side / 2.0).abs() < 1e-9, "{t:?}");
        }
        let ring: Vec<[f64; 3]> = (0..24).map(|k| {
            let a = std::f64::consts::TAU * k as f64 / 24.0;
            [1.5 * a.cos(), 1.5 * a.sin(), 0.0]
        }).collect();
        let quad = [[0.0, 0.0, 0.0], [5.0, 0.5, 0.0], [4.0, 3.0, 0.0], [0.5, 2.0, 0.0]];
        for shape in [ring.as_slice(), quad.as_slice()] {
            let (m, p, o) = with_opening(shape);
            let e = load(p, o, 3.0, OpeningDistribution::Tributary).edge_loads(&m);
            let sum: f64 = e.pieces.iter().map(|x| x.total()).sum();
            assert!((sum - 3.0 * e.area).abs() < 1e-9 * e.area, "{sum} vs {}", 3.0 * e.area);
            assert!(e.pieces.iter().all(|x| x.wa >= -1e-12 && x.wb >= -1e-12));
        }
    }

    #[test]
    fn concave_openings_use_the_constant_rule_and_directions_follow_the_plane() {
        // An L-shaped opening: concave, falls back.
        let (m, p, o) = with_opening(&[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 1.0, 0.0], [1.0, 1.0, 0.0], [1.0, 2.0, 0.0], [0.0, 2.0, 0.0]]);
        let e = load(p, o, 1.0, OpeningDistribution::Tributary).edge_loads(&m);
        assert!(e.fell_back);
        assert!((e.pieces.iter().map(|x| x.total()).sum::<f64>() - 3.0).abs() < 1e-12);
        // A wall opening in the XZ plane with a load along local 3 and a
        // projected gravity load (|n·d| = 0 for a vertical opening).
        let (m, p, o) = with_opening(&[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 0.0, 1.0], [0.0, 0.0, 1.0]]);
        let mut l = load(p, o, 1.0, OpeningDistribution::Tributary);
        l.direction = LoadDirection::Local3;
        let e = l.edge_loads(&m);
        assert!(e.pieces.iter().all(|x| (x.dir[1].abs() - 1.0).abs() < 1e-12));
        l.direction = LoadDirection::Gravity;
        l.projected = true;
        assert!(l.edge_loads(&m).pieces.iter().all(|x| x.total().abs() < 1e-12));
        // Missing opening; deleting the opening deletes its loads.
        let mut gone = m.clone();
        gone.delete_openings(&[o].into());
        assert!(l.problem(&gone).is_some());
        let mut m = m;
        assert!(!serde_json::to_string(&m).unwrap().contains("opening_loads"), "left out of files when empty");
        m.assign_opening_loads(&[o].into(), &l, crate::AssignMode::Add);
        let text = serde_json::to_string(&m).unwrap();
        assert!(!text.contains("distribution"), "the default distribution is not written: {text}");
        let back: Model = serde_json::from_str(&text).unwrap();
        assert_eq!(back.opening_loads, m.opening_loads);
        m.delete_openings(&[o].into());
        assert!(m.opening_loads.is_empty());
    }
}
