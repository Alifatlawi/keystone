//! Line supports and line hinges on the edges of areas (RFEM's line
//! supports and line hinges, assigned per area edge).
//!
//! An [`AreaEdge`] names a straight piece of an area's boundary by two of
//! its joints and carries:
//! * a [`LineSupport`]: per degree of freedom free, fixed or a spring per
//!   unit length (N/m per m for translations, N·m/rad per m for rotations),
//!   in global axes or in the edge axes; the analysis applies it to every
//!   analysis node along the edge (springs by the node's tributary length,
//!   ∫Nᵢ ds of the element edges, so a uniform line spring is exact);
//! * a [`LineHinge`]: how the area is connected to whatever else lies on the
//!   edge (other areas, walls, beams): per edge-axis translation u1, u2, u3
//!   and rotation φ1 about the edge, fixed (connected), released or a spring
//!   per unit length. The analysis gives the area its own nodes along the
//!   edge and ties their connected degrees of freedom to the line's nodes.
//!
//! Edge axes: 1 along the edge (from its first joint to its second), 3 the
//! area's normal (local 3), 2 = 3 × 1 in the area's plane.
//!
//! The analysis finds the nodes geometrically (every node of the area lying
//! on the segment between the two joints), so an edge keeps its assignment
//! when points are added to it, and a reversed area keeps it too. Everything
//! here is left out of files while unset, so older models are unchanged.

use crate::ids::*;
use crate::model::Model;
use crate::properties::supports::DofSupport;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The axes a line support's degrees of freedom refer to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EdgeAxes {
    /// Global X, Y, Z.
    #[default]
    Global,
    /// The edge axes: 1 along the edge, 2 in the area's plane, 3 normal.
    Edge,
}

impl EdgeAxes {
    pub fn label(self) -> &'static str {
        match self {
            Self::Global => "Global",
            Self::Edge => "Edge axes",
        }
    }

    /// Labels of the six degrees of freedom.
    pub fn dof_labels(self) -> [&'static str; 6] {
        match self {
            Self::Global => ["UX", "UY", "UZ", "RX", "RY", "RZ"],
            Self::Edge => ["U1", "U2", "U3", "R1", "R2", "R3"],
        }
    }
}

/// A support along an area edge.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LineSupport {
    /// [U, U, U, R, R, R] in `axes`: free, fixed or a spring per unit length.
    pub dofs: [DofSupport; 6],
    #[serde(default)]
    pub axes: EdgeAxes,
}

/// Common line supports, offered as quick buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineSupportPreset {
    /// All translations held, rotations free (a slab resting on a wall).
    Hinged,
    /// All translations and rotations held.
    Fixed,
    /// Only the translation normal to the area held (edge axes U3).
    Roller,
}

impl LineSupportPreset {
    pub const ALL: [Self; 3] = [Self::Hinged, Self::Fixed, Self::Roller];

    pub fn label(self) -> &'static str {
        match self {
            Self::Hinged => "Hinged",
            Self::Fixed => "Fixed (clamped)",
            Self::Roller => "Roller (normal only)",
        }
    }

    pub fn support(self) -> LineSupport {
        use DofSupport::{Fixed, Free};
        match self {
            Self::Hinged => LineSupport { dofs: [Fixed, Fixed, Fixed, Free, Free, Free], axes: EdgeAxes::Global },
            Self::Fixed => LineSupport { dofs: [Fixed; 6], axes: EdgeAxes::Global },
            Self::Roller => LineSupport { dofs: [Free, Free, Fixed, Free, Free, Free], axes: EdgeAxes::Edge },
        }
    }
}

impl LineSupport {
    pub fn is_empty(&self) -> bool {
        self.dofs.iter().all(|d| matches!(d, DofSupport::Free | DofSupport::Spring(0.0)))
    }

    pub fn validate(&self) -> Result<(), String> {
        for d in &self.dofs {
            if let DofSupport::Spring(k) = d {
                if !(k.is_finite() && *k >= 0.0) {
                    return Err("line spring stiffness must be zero or positive".into());
                }
            }
        }
        Ok(())
    }

    /// The preset it equals, if any.
    pub fn preset(&self) -> Option<LineSupportPreset> {
        LineSupportPreset::ALL.into_iter().find(|p| p.support() == *self)
    }

    /// "Hinged", or e.g. "UX UY UZ fixed, RX spring" in its axes.
    pub fn describe(&self) -> String {
        if let Some(p) = self.preset() {
            return p.label().to_string();
        }
        let labels = self.axes.dof_labels();
        let pick = |f: &dyn Fn(&DofSupport) -> bool| -> Vec<&str> { (0..6).filter(|&d| f(&self.dofs[d])).map(|d| labels[d]).collect() };
        let fixed = pick(&|d| d.is_fixed());
        let springs = pick(&|d| d.spring() > 0.0);
        let mut parts = Vec::new();
        if !fixed.is_empty() {
            parts.push(format!("{} fixed", fixed.join(" ")));
        }
        if !springs.is_empty() {
            parts.push(format!("{} spring", springs.join(" ")));
        }
        if parts.is_empty() { "free".into() } else { parts.join(", ") }
    }
}

/// A line hinge: how an area is connected along one of its edges, in the
/// edge axes [u1, u2, u3, φ1]: fixed = connected, free = released, or a
/// spring per unit length.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LineHinge {
    pub dofs: [DofSupport; 4],
}

/// Common line hinges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineHingePreset {
    /// Rotation about the edge released: no bending moment across the edge.
    Moment,
    /// Only the shear normal to the area passes: u1, u2 and φ1 released (a
    /// joint that slides in the area's plane).
    Sliding,
}

impl LineHingePreset {
    pub const ALL: [Self; 2] = [Self::Moment, Self::Sliding];

    pub fn label(self) -> &'static str {
        match self {
            Self::Moment => "Moment hinge (rotation about the edge free)",
            Self::Sliding => "Sliding joint (only normal shear passes)",
        }
    }

    pub fn hinge(self) -> LineHinge {
        use DofSupport::{Fixed, Free};
        match self {
            Self::Moment => LineHinge { dofs: [Fixed, Fixed, Fixed, Free] },
            Self::Sliding => LineHinge { dofs: [Free, Free, Fixed, Free] },
        }
    }
}

impl LineHinge {
    pub const LABELS: [&'static str; 4] = ["u1", "u2", "u3", "φ1"];

    /// Releases nothing (every degree of freedom connected).
    pub fn is_rigid(&self) -> bool {
        self.dofs.iter().all(|d| d.is_fixed())
    }

    pub fn validate(&self) -> Result<(), String> {
        for d in &self.dofs {
            if let DofSupport::Spring(k) = d {
                if !(k.is_finite() && *k >= 0.0) {
                    return Err("hinge spring stiffness must be zero or positive".into());
                }
            }
        }
        Ok(())
    }

    pub fn describe(&self) -> String {
        if let Some(p) = LineHingePreset::ALL.into_iter().find(|p| p.hinge() == *self) {
            return match p {
                LineHingePreset::Moment => "moment hinge".into(),
                LineHingePreset::Sliding => "sliding joint".into(),
            };
        }
        let free: Vec<&str> = (0..4).filter(|&d| self.dofs[d] == DofSupport::Free).map(|d| Self::LABELS[d]).collect();
        let springs: Vec<&str> = (0..4).filter(|&d| self.dofs[d].spring() > 0.0).map(|d| Self::LABELS[d]).collect();
        let mut parts = Vec::new();
        if !free.is_empty() {
            parts.push(format!("{} released", free.join(" ")));
        }
        if !springs.is_empty() {
            parts.push(format!("{} spring", springs.join(" ")));
        }
        if parts.is_empty() { "rigid".into() } else { parts.join(", ") }
    }
}

/// A support and/or hinge on the edge of an area between two of its joints.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AreaEdge {
    pub joints: [JointId; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<LineSupport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hinge: Option<LineHinge>,
}

impl AreaEdge {
    pub fn is_empty(&self) -> bool {
        self.support.is_none() && self.hinge.is_none()
    }

    /// Whether it names the edge between `a` and `b` (either order).
    pub fn is(&self, a: JointId, b: JointId) -> bool {
        self.joints == [a, b] || self.joints == [b, a]
    }

    /// "1–2: Hinged, moment hinge".
    pub fn summary(&self, m: &Model) -> String {
        let mut what = Vec::new();
        if let Some(s) = &self.support {
            what.push(format!("support {}", s.describe()));
        }
        if let Some(h) = &self.hinge {
            what.push(h.describe());
        }
        format!("{}–{}: {}", m.joints.name_of(self.joints[0]), m.joints.name_of(self.joints[1]), what.join(", "))
    }
}

/// What to set on an edge: a change to its support, its hinge, or both.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EdgeChange {
    Support(Option<LineSupport>),
    Hinge(Option<LineHinge>),
}

impl Model {
    /// The edges (consecutive joint pairs) of area `id`, in order.
    pub fn area_edge_joints(&self, id: AreaId) -> Vec<[JointId; 2]> {
        let Some(a) = self.areas.get(id) else { return Vec::new() };
        let n = a.joints.len();
        (0..n).map(|k| [a.joints[k], a.joints[(k + 1) % n]]).collect()
    }

    /// The assignment on edge `a`–`b` of area `id`, if any.
    pub fn area_edge(&self, id: AreaId, a: JointId, b: JointId) -> Option<&AreaEdge> {
        self.areas.get(id)?.edges.iter().find(|e| e.is(a, b))
    }

    /// Sets the support or hinge of edge `a`–`b` of area `id` (`None` removes
    /// it; an edge with neither is dropped).
    pub fn set_area_edge(&mut self, id: AreaId, joints: [JointId; 2], change: EdgeChange) {
        let Some(area) = self.areas.get_mut(id) else { return };
        let k = match area.edges.iter().position(|e| e.is(joints[0], joints[1])) {
            Some(k) => k,
            None => {
                area.edges.push(AreaEdge { joints, support: None, hinge: None });
                area.edges.len() - 1
            }
        };
        match change {
            EdgeChange::Support(s) => area.edges[k].support = s,
            EdgeChange::Hinge(h) => area.edges[k].hinge = h,
        }
        area.edges.retain(|e| !e.is_empty());
    }

    /// The edges of `areas` to assign to: with `joints` given, the edges
    /// whose two joints are both among them (pick the edge's ends), else
    /// every edge of the areas.
    pub fn edge_targets(&self, areas: &std::collections::BTreeSet<AreaId>, joints: &std::collections::BTreeSet<JointId>) -> Vec<(AreaId, [JointId; 2])> {
        let mut out = Vec::new();
        for &a in areas {
            for e in self.area_edge_joints(a) {
                if joints.is_empty() || (joints.contains(&e[0]) && joints.contains(&e[1])) {
                    out.push((a, e));
                }
            }
        }
        out
    }

    /// Whether any area has a line support or line hinge.
    pub fn has_area_edges(&self) -> bool {
        self.areas.values().any(|a| !a.edges.is_empty())
    }

    /// Joints at the ends of supported area edges.
    pub fn line_supported_joints(&self) -> Vec<JointId> {
        self.areas.values().flat_map(|a| a.edges.iter().filter(|e| e.support.is_some_and(|s| !s.is_empty())).flat_map(|e| e.joints)).collect()
    }
}

/// Distance from `p` to segment `a`–`b`.
fn segment_distance(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let d: [f64; 3] = std::array::from_fn(|k| b[k] - a[k]);
    let l2: f64 = d.iter().map(|v| v * v).sum();
    let t = if l2 > 0.0 { ((0..3).map(|k| (p[k] - a[k]) * d[k]).sum::<f64>() / l2).clamp(0.0, 1.0) } else { 0.0 };
    (0..3).map(|k| (p[k] - a[k] - t * d[k]).powi(2)).sum::<f64>().sqrt()
}

impl Model {
    /// Gives the edges of `areas` that lie on one of `edges` (segments given
    /// by their end positions, e.g. of an area that was divided into them)
    /// that edge's support and hinge.
    pub fn inherit_area_edges(&mut self, edges: &[([[f64; 3]; 2], AreaEdge)], areas: &[AreaId]) {
        if edges.is_empty() {
            return;
        }
        let tol = self.merge_tolerance();
        for &a in areas {
            for [p, q] in self.area_edge_joints(a) {
                let (pp, pq) = (self.joints[p].position, self.joints[q].position);
                if let Some((_, e)) = edges.iter().find(|(s, _)| segment_distance(pp, s[0], s[1]) <= tol && segment_distance(pq, s[0], s[1]) <= tol) {
                    let e = AreaEdge { joints: [p, q], ..*e };
                    self.areas[a].edges.push(e);
                }
            }
        }
    }

    /// The edges of area `id` with the positions of their ends (for
    /// [`Model::inherit_area_edges`]).
    pub fn area_edge_segments(&self, id: AreaId) -> Vec<([[f64; 3]; 2], AreaEdge)> {
        self.areas.get(id).map_or_else(Vec::new, |a| {
            a.edges
                .iter()
                .filter_map(|e| Some(([self.joints.get(e.joints[0])?.position, self.joints.get(e.joints[1])?.position], *e)))
                .collect()
        })
    }
}

impl crate::model::Area {
    /// Repoints edge assignments after joints were merged or split
    /// (`map[old] = new`); edges that collapse to one joint are dropped.
    pub fn remap_edge_joints(&mut self, map: &BTreeMap<JointId, JointId>) {
        if self.edges.is_empty() {
            return;
        }
        for e in &mut self.edges {
            for j in &mut e.joints {
                if let Some(&n) = map.get(j) {
                    *j = n;
                }
            }
        }
        self.edges.retain(|e| e.joints[0] != e.joints[1]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates;

    #[test]
    fn edges_are_set_found_and_dropped() {
        let mut m = templates::slab_building(1, 6.0, 1, 6.0, 1, 3.0, 1);
        let a = m.areas.ids().next().unwrap();
        let [j0, j1] = m.area_edge_joints(a)[0];
        assert!(m.area_edge(a, j0, j1).is_none());
        m.set_area_edge(a, [j0, j1], EdgeChange::Support(Some(LineSupportPreset::Hinged.support())));
        assert_eq!(m.area_edge(a, j1, j0).unwrap().support.unwrap().describe(), "Hinged");
        m.set_area_edge(a, [j1, j0], EdgeChange::Hinge(Some(LineHingePreset::Moment.hinge())));
        assert_eq!(m.areas[a].edges.len(), 1);
        assert_eq!(m.area_edge(a, j0, j1).unwrap().hinge.unwrap().describe(), "moment hinge");
        m.set_area_edge(a, [j0, j1], EdgeChange::Support(None));
        m.set_area_edge(a, [j0, j1], EdgeChange::Hinge(None));
        assert!(m.areas[a].edges.is_empty());
        let s = LineSupport { dofs: [DofSupport::Fixed, DofSupport::Free, DofSupport::Spring(1e6), DofSupport::Free, DofSupport::Free, DofSupport::Free], axes: EdgeAxes::Edge };
        assert_eq!(s.describe(), "U1 fixed, U3 spring");
    }

    /// Divide areas, replicate and merge keep the assignments on the right edges.
    #[test]
    fn edges_follow_edits() {
        use crate::edit::mesh::divide_area;
        use crate::edit::{ReplicateOptions, Selection, merge_joints, replicate_linear};
        let mut m = templates::slab_building(1, 6.0, 1, 6.0, 1, 3.0, 1);
        let a = m.areas.ids().next().unwrap();
        let [j0, j1] = m.area_edge_joints(a)[0];
        m.set_area_edge(a, [j0, j1], EdgeChange::Support(Some(LineSupportPreset::Hinged.support())));
        // Replicated: the copy has the edge between the copied joints.
        let sel = Selection { areas: [a].into(), ..Default::default() };
        let out = replicate_linear(&mut m, &sel, [0.0, 0.0, 3.0], 1, &ReplicateOptions::default());
        let copy = *out.areas.iter().next().unwrap();
        let e = m.areas[copy].edges[0];
        assert_eq!(m.joints[e.joints[0]].position[2], m.joints[j0].position[2] + 3.0);
        assert!(m.area_edge_joints(copy).iter().any(|x| e.is(x[0], x[1])));
        // Divided 3 × 2: the three pieces along the edge get it, the others not.
        let pieces = divide_area(&mut m, a, 3, 2);
        assert_eq!(pieces.len(), 6);
        assert_eq!(pieces.iter().filter(|p| !m.areas[**p].edges.is_empty()).count(), 3);
        assert!(pieces.iter().all(|p| m.areas[*p].edges.iter().all(|e| m.area_edge_joints(*p).iter().any(|x| e.is(x[0], x[1])))));
        // A duplicate joint merged into an edge joint is repointed.
        let mut map = BTreeMap::new();
        let dup = m.add_joint(m.joints[j0].position);
        map.insert(j0, dup);
        let p = pieces.iter().copied().find(|p| m.areas[*p].edges.iter().any(|e| e.joints.contains(&j0))).unwrap();
        for j in m.areas[p].joints.iter_mut().filter(|j| **j == j0) {
            *j = dup;
        }
        m.areas[p].remap_edge_joints(&map);
        assert!(m.areas[p].edges.iter().any(|e| e.joints.contains(&dup)));
        assert!(merge_joints(&mut m, 1e-6) >= 1);
        assert!(m.areas.values().all(|ar| ar.edges.iter().all(|e| ar.joints.contains(&e.joints[0]) && ar.joints.contains(&e.joints[1]))));
    }
}
