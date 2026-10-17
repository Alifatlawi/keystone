//! The analysis mesh of meshed area objects and its element quality.

use keystone_core::{AreaId, JointId};
use serde::Serialize;
use std::collections::BTreeMap;

/// A node of the analysis mesh: a model joint or a joint the mesher made
/// (an index into [`AnalysisMesh::generated`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum MeshNodeId {
    Joint(JointId),
    Generated(u32),
}

impl MeshNodeId {
    /// Display name: the joint's name, or "~n" for a generated joint (numbered from 1).
    pub fn name(&self, model: &keystone_core::Model) -> String {
        match *self {
            Self::Joint(j) => model.joints.get(j).map_or_else(|| "?".into(), |x| x.name.clone()),
            Self::Generated(k) => format!("~{}", k + 1),
        }
    }
}

/// Shape measures of one shell element.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ElementQuality {
    /// Aspect ratio (1 = square or equilateral): for a quadrilateral the
    /// ratio of the lines joining the midpoints of opposite edges; for a
    /// triangle longest edge × perimeter / (4√3 × area).
    pub aspect: f64,
    /// Equiangle skewness, 0 (right angles, or 60° in a triangle) to 1 (a
    /// corner angle of 0° or 180°).
    pub skew: f64,
    /// Warping, degrees: the largest angle between the normals of the two
    /// triangles a quadrilateral splits into (either diagonal); 0 for triangles.
    pub warp: f64,
    /// Jacobian ratio: smallest over largest determinant of the bilinear map
    /// at the corners (1 for a parallelogram; 0 or less is a degenerate or
    /// inverted element). 1 for triangles.
    pub jacobian: f64,
}

/// Quality band of an element (see [`ElementQuality::band`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum QualityBand {
    Good,
    Fair,
    Poor,
    Invalid,
}

impl QualityBand {
    pub const ALL: [QualityBand; 4] = [Self::Good, Self::Fair, Self::Poor, Self::Invalid];

    pub fn label(self) -> &'static str {
        match self {
            Self::Good => "good",
            Self::Fair => "fair",
            Self::Poor => "poor",
            Self::Invalid => "invalid",
        }
    }

    /// The limits, for legends and documentation.
    pub fn rule(self) -> &'static str {
        match self {
            Self::Good => "aspect ≤ 4, skew ≤ 0.5, warp ≤ 3°, Jacobian ratio ≥ 0.5",
            Self::Fair => "aspect ≤ 10, skew ≤ 0.8, warp ≤ 10°, Jacobian ratio ≥ 0.2",
            Self::Poor => "worse than fair",
            Self::Invalid => "inverted or degenerate",
        }
    }
}

impl ElementQuality {
    pub fn band(&self) -> QualityBand {
        if !(self.jacobian > 1e-9) || !self.aspect.is_finite() {
            QualityBand::Invalid
        } else if self.aspect > 10.0 || self.skew > 0.8 || self.warp > 10.0 || self.jacobian < 0.2 {
            QualityBand::Poor
        } else if self.aspect > 4.0 || self.skew > 0.5 || self.warp > 3.0 || self.jacobian < 0.5 {
            QualityBand::Fair
        } else {
            QualityBand::Good
        }
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// Quality of a shell element with 3 or 4 corners (counter-clockwise).
pub fn element_quality(points: &[[f64; 3]]) -> ElementQuality {
    let n = points.len();
    let p = points;
    // Normal of the element (Newell) for signed corner measures.
    let mut nrm = [0.0; 3];
    for k in 0..n {
        let c = cross(p[k], p[(k + 1) % n]);
        nrm = [nrm[0] + c[0], nrm[1] + c[1], nrm[2] + c[2]];
    }
    let nl = len(nrm);
    if !(nl > 0.0) {
        return ElementQuality { aspect: f64::INFINITY, skew: 1.0, warp: 0.0, jacobian: 0.0 };
    }
    let nrm = [nrm[0] / nl, nrm[1] / nl, nrm[2] / nl];
    let ideal = if n == 3 { 60.0f64 } else { 90.0 };
    let mut skew = 0.0f64;
    let mut dets = Vec::with_capacity(n);
    for k in 0..n {
        let (a, b, c) = (p[(k + n - 1) % n], p[k], p[(k + 1) % n]);
        let (u, v) = (sub(c, b), sub(a, b));
        let det = dot(cross(u, v), nrm);
        dets.push(det);
        let angle = det.atan2(dot(u, v)).to_degrees();
        let angle = if angle < 0.0 { angle + 360.0 } else { angle };
        skew = skew.max(((angle - ideal) / (180.0 - ideal)).max((ideal - angle) / ideal));
    }
    if n == 3 {
        let e: Vec<f64> = (0..3).map(|k| len(sub(p[(k + 1) % 3], p[k]))).collect();
        let area = 0.5 * dets[0];
        let aspect = if area > 0.0 { e.iter().cloned().fold(0.0, f64::max) * e.iter().sum::<f64>() / (4.0 * 3f64.sqrt() * area) } else { f64::INFINITY };
        return ElementQuality { aspect, skew: skew.min(1.0), warp: 0.0, jacobian: if area > 0.0 { 1.0 } else { 0.0 } };
    }
    let mid = |a: usize, b: usize| [(p[a][0] + p[b][0]) / 2.0, (p[a][1] + p[b][1]) / 2.0, (p[a][2] + p[b][2]) / 2.0];
    let l1 = len(sub(mid(1, 2), mid(3, 0)));
    let l2 = len(sub(mid(2, 3), mid(0, 1)));
    let aspect = if l1.min(l2) > 0.0 { l1.max(l2) / l1.min(l2) } else { f64::INFINITY };
    let tri_normal = |a: usize, b: usize, c: usize| {
        let v = cross(sub(p[b], p[a]), sub(p[c], p[a]));
        let l = len(v);
        if l > 0.0 { [v[0] / l, v[1] / l, v[2] / l] } else { [0.0; 3] }
    };
    let angle = |x: [f64; 3], y: [f64; 3]| dot(x, y).clamp(-1.0, 1.0).acos().to_degrees();
    let warp = angle(tri_normal(0, 1, 2), tri_normal(0, 2, 3)).max(angle(tri_normal(1, 2, 3), tri_normal(1, 3, 0)));
    let max = dets.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let min = dets.iter().cloned().fold(f64::INFINITY, f64::min);
    let jacobian = if max > 0.0 { min / max } else { -1.0 };
    ElementQuality { aspect, skew: skew.min(1.0), warp, jacobian }
}

/// The analysis mesh of one area object.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MeshedArea {
    /// Nodes of the mesh, in the order the elements first use them.
    pub nodes: Vec<MeshNodeId>,
    pub positions: Vec<[f64; 3]>,
    /// Elements as indices into `nodes`, counter-clockwise like the area;
    /// triangles repeat their last node.
    pub elements: Vec<[u32; 4]>,
    pub quality: Vec<ElementQuality>,
    /// "mapped" or "free" for each region the area was cut into (for messages).
    pub method: String,
}

impl MeshedArea {
    pub fn is_triangle(&self, e: usize) -> bool {
        self.elements[e][3] == self.elements[e][2]
    }

    /// Corner positions of element `e` (3 or 4).
    pub fn element_points(&self, e: usize) -> Vec<[f64; 3]> {
        let el = self.elements[e];
        let n = if self.is_triangle(e) { 3 } else { 4 };
        el[..n].iter().map(|&k| self.positions[k as usize]).collect()
    }
}

/// Element counts of a mesh by quality band.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct MeshSummary {
    pub areas: usize,
    pub elements: usize,
    pub triangles: usize,
    pub generated_joints: usize,
    pub edge_constraints: usize,
    /// Elements per band: good, fair, poor, invalid.
    pub bands: [usize; 4],
}

impl MeshSummary {
    /// One line for the analysis messages.
    pub fn message(&self) -> String {
        let tri = if self.triangles > 0 { format!(" ({} triangles)", self.triangles) } else { String::new() };
        let constraints = if self.edge_constraints > 0 { format!(", {} joints tied to unmeshed edges", self.edge_constraints) } else { String::new() };
        format!(
            "Area mesh: {} areas meshed into {} elements{tri}, {} joints added{constraints}; quality: {} good, {} fair, {} poor, {} invalid",
            self.areas, self.elements, self.generated_joints, self.bands[0], self.bands[1], self.bands[2], self.bands[3]
        )
    }
}

/// The analysis-time mesh of the meshed area objects of a model.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AnalysisMesh {
    pub areas: BTreeMap<AreaId, MeshedArea>,
    /// Positions of the generated joints ([`MeshNodeId::Generated`] indices).
    pub generated: Vec<[f64; 3]>,
    /// Generated joints that joined joint constraints (every corner of their
    /// area is in them): (index into `generated`, constraints), ascending.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub generated_constraints: Vec<(u32, Vec<keystone_core::ConstraintId>)>,
    pub summary: MeshSummary,
}

impl AnalysisMesh {
    pub fn is_empty(&self) -> bool {
        self.areas.is_empty()
    }

    /// Number of mesh elements of every meshed area.
    pub fn element_count(&self) -> usize {
        self.areas.values().map(|a| a.elements.len()).sum()
    }

    /// The area and element index of mesh element number `n`. Elements are
    /// numbered from 1 over the meshed areas in the order of their ids,
    /// each area's elements in its order (like the generated joints "~n",
    /// the numbers change when the mesh is made again).
    pub fn element_by_number(&self, n: usize) -> Option<(AreaId, usize)> {
        let mut k = n.checked_sub(1)?;
        for (&id, a) in &self.areas {
            if k < a.elements.len() {
                return Some((id, k));
            }
            k -= a.elements.len();
        }
        None
    }

    /// The number of element `e` of area `area` (see [`AnalysisMesh::element_by_number`]).
    pub fn element_number(&self, area: AreaId, e: usize) -> Option<usize> {
        let mut first = 1;
        for (&id, a) in &self.areas {
            if id == area {
                return (e < a.elements.len()).then_some(first + e);
            }
            first += a.elements.len();
        }
        None
    }

    /// The meshed area that uses generated joint `k` (index into
    /// [`AnalysisMesh::generated`]), if any.
    pub fn area_of_generated(&self, k: u32) -> Option<AreaId> {
        self.areas.iter().find(|(_, a)| a.nodes.contains(&MeshNodeId::Generated(k))).map(|(&id, _)| id)
    }
}

/// Results of a meshed area for one case.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MeshedAreaResult {
    /// Displacements of the mesh nodes (global axes), in the order of
    /// [`MeshedArea::nodes`].
    pub displacements: Vec<[f64; 6]>,
    /// Stress resultants [F11, F22, F12, M11, M22, M12, V13, V23] at the four
    /// corners of every element (element k: entries 4k..4k+4; a triangle
    /// repeats its centroid value), in the element's local axes.
    pub forces: Vec<[f64; 8]>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mesh_elements_are_numbered_over_the_areas() {
        let area = |n: usize| MeshedArea {
            nodes: Vec::new(),
            positions: Vec::new(),
            elements: vec![[0, 1, 2, 3]; n],
            quality: Vec::new(),
            method: String::new(),
        };
        let mut mesh = AnalysisMesh::default();
        mesh.areas.insert(AreaId(7), area(3));
        mesh.areas.insert(AreaId(2), area(4));
        assert_eq!(mesh.element_count(), 7);
        // Area 2 first (id order): elements 1–4, then area 7: 5–7.
        assert_eq!(mesh.element_by_number(1), Some((AreaId(2), 0)));
        assert_eq!(mesh.element_by_number(4), Some((AreaId(2), 3)));
        assert_eq!(mesh.element_by_number(5), Some((AreaId(7), 0)));
        assert_eq!(mesh.element_by_number(7), Some((AreaId(7), 2)));
        assert_eq!((mesh.element_by_number(0), mesh.element_by_number(8)), (None, None));
        for n in 1..=7 {
            let (a, e) = mesh.element_by_number(n).unwrap();
            assert_eq!(mesh.element_number(a, e), Some(n));
        }
        assert_eq!(mesh.element_number(AreaId(7), 3), None);
    }

    #[test]
    fn quality_of_known_shapes() {
        let square = element_quality(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]]);
        assert!((square.aspect - 1.0).abs() < 1e-12 && square.skew.abs() < 1e-12 && square.warp < 1e-9 && (square.jacobian - 1.0).abs() < 1e-12);
        assert_eq!(square.band(), QualityBand::Good);
        // 4 × 1 rectangle: aspect 4.
        let rect = element_quality(&[[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 1.0, 0.0], [0.0, 1.0, 0.0]]);
        assert!((rect.aspect - 4.0).abs() < 1e-12 && (rect.jacobian - 1.0).abs() < 1e-12);
        // Rhombus with 60° and 120° corners: skew 1/3, Jacobian ratio 1 (a parallelogram).
        let s = 3f64.sqrt() / 2.0;
        let rh = element_quality(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.5, s, 0.0], [0.5, s, 0.0]]);
        assert!((rh.skew - 1.0 / 3.0).abs() < 1e-12, "{rh:?}");
        assert!((rh.jacobian - 1.0).abs() < 1e-12);
        // Trapezoid: Jacobian ratio = short side / long side for this one.
        let tz = element_quality(&[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [1.5, 1.0, 0.0], [0.5, 1.0, 0.0]]);
        assert!((tz.jacobian - 0.5).abs() < 1e-12, "{tz:?}");
        // Warped: one corner lifted.
        let w = element_quality(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.2], [0.0, 1.0, 0.0]]);
        assert!(w.warp > 10.0 && w.warp < 20.0, "{w:?}");
        assert_eq!(w.band(), QualityBand::Poor);
        // Non-convex quadrilateral: invalid.
        let nc = element_quality(&[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.5, 0.5, 0.0], [0.0, 2.0, 0.0]]);
        assert!(nc.jacobian < 0.0);
        assert_eq!(nc.band(), QualityBand::Invalid);
        // Equilateral triangle.
        let t = element_quality(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.5, s, 0.0]]);
        assert!((t.aspect - 1.0).abs() < 1e-12 && t.skew < 1e-12);
    }
}
