//! Floor load areas: a floor (or roof) modelled without shells whose
//! surface load is carried to the beams around it.
//!
//! A [`LoadArea`] is a closed, planar polygon of joints with a distribution
//! method and loads per pattern in force per area. It has no stiffness and is
//! not an analysis object: `keystone_loads::area_to_frame` turns it into
//! ordinary frame distributed loads on the frames along its edges (and joint
//! loads where an edge has no frame), marked with [`GeneratedBy::LoadArea`].
//! Regenerating replaces exactly the loads carrying that mark, so the load
//! area keeps its id and the user's own loads are never touched.
//!
//! Load areas are for floors modelled without shells: a floor that also has
//! shell areas with the load applied to them counts the load twice (the
//! generator warns about it).

use crate::ids::{JointId, LoadAreaId, Named, PatternId};
use crate::loads::frame::LoadDirection;
use serde::{Deserialize, Serialize};

/// How the surface load is distributed to the supporting edges.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum Distribution {
    /// The floor spans in one direction: strips parallel to the span carry
    /// their load half to each end. `angle` is the span direction in degrees
    /// from the load area's local 1 axis (global X projected onto the plane;
    /// 0 = span along X, 90 = along Y on a level floor). Edges parallel to
    /// the span receive nothing.
    OneWay { angle: f64 },
    /// Two-way (yield-line envelope): every point goes to the nearest edge
    /// line, i.e. the cell is divided by the angle bisectors of its corners
    /// (45° on rectangles). Trapezoids on the long edges, triangles on the
    /// short ones. Needs a convex cell; a concave one is distributed by the
    /// tributary method with a warning.
    #[default]
    TwoWay,
    /// Tributary areas: every point goes to the nearest supporting beam
    /// (Voronoi cells of the beams). For irregular and concave cells and for
    /// cells with edges that have no beam.
    Tributary,
}

impl Distribution {
    pub fn label(&self) -> String {
        match self {
            Self::OneWay { angle } => format!("One-way ({angle}°)"),
            Self::TwoWay => "Two-way".into(),
            Self::Tributary => "Tributary".into(),
        }
    }
}

/// The directions a load area load may have (local 1 and 2 are in the plane
/// and are not offered).
pub const LOAD_AREA_DIRECTIONS: [LoadDirection; 5] =
    [LoadDirection::Gravity, LoadDirection::GlobalX, LoadDirection::GlobalY, LoadDirection::GlobalZ, LoadDirection::Local3];

/// A surface load of one pattern on a load area.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadAreaLoad {
    pub pattern: PatternId,
    /// Force per unit area (N/m²); with [`LoadDirection::Gravity`] a
    /// positive value acts downward.
    pub value: f64,
    /// Gravity, a global direction or `Local3` (normal to the area, the
    /// upward normal for floors).
    pub direction: LoadDirection,
    /// The value is per unit area projected on a plane perpendicular to the
    /// load direction (snow on a roof), not per unit of true area. Ignored
    /// for `Local3`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub projected: bool,
}

/// A floor load area: a closed polygon of joints that distributes its
/// surface loads to the frames on its edges.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadArea {
    pub name: String,
    /// Corners in order around the perimeter (at least three, in one plane).
    pub joints: Vec<JointId>,
    pub distribution: Distribution,
    pub loads: Vec<LoadAreaLoad>,
}

impl Named for LoadArea {
    fn name(&self) -> &str {
        &self.name
    }
}

impl LoadArea {
    pub fn new(name: impl Into<String>, joints: Vec<JointId>, distribution: Distribution, loads: Vec<LoadAreaLoad>) -> Self {
        Self { name: name.into(), joints, distribution, loads }
    }

    /// Checks the definition against the model (references, directions,
    /// values); returns the problems as messages.
    pub fn problems(&self, model: &crate::Model) -> Vec<String> {
        let mut out = Vec::new();
        let n = &self.name;
        let distinct: std::collections::BTreeSet<JointId> = self.joints.iter().copied().collect();
        if distinct.len() < 3 || distinct.len() != self.joints.len() {
            out.push(format!("load area '{n}' needs at least three different corner joints"));
        }
        if self.joints.iter().any(|&j| !model.joints.contains(j)) {
            out.push(format!("load area '{n}' references a missing joint"));
        }
        for l in &self.loads {
            if !model.patterns.contains(l.pattern) {
                out.push(format!("load area '{n}' references a missing pattern"));
            }
            if !LOAD_AREA_DIRECTIONS.contains(&l.direction) {
                out.push(format!("load area '{n}': loads act in gravity, a global direction or local 3"));
            }
            if !l.value.is_finite() {
                out.push(format!("load area '{n}' has a load that is not a number"));
            }
        }
        if let Distribution::OneWay { angle } = self.distribution {
            if !angle.is_finite() {
                out.push(format!("load area '{n}': the span direction is not a number"));
            }
        }
        out
    }
}

/// Marks a load that a generator wrote (and will replace when it runs
/// again). Ordinary loads have none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GeneratedBy {
    /// Distributed from a floor load area.
    LoadArea(LoadAreaId),
}

impl GeneratedBy {
    pub fn load_area(self) -> Option<LoadAreaId> {
        match self {
            Self::LoadArea(id) => Some(id),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FrameLoad, FrameLoadKind, JointLoad, Model, PatternType, templates};

    #[test]
    fn load_areas_follow_deletions_merges_and_files() {
        let mut m = templates::blank(1, 6.0, 1, 5.0, 1, 3.0);
        let plain = serde_json::to_string(&m).unwrap();
        assert!(!plain.contains("load_areas") && !plain.contains("generated"));
        let j: Vec<JointId> = [[0.0, 0.0], [6.0, 0.0], [6.0, 5.0], [0.0, 5.0]].iter().map(|p| m.add_joint([p[0], p[1], 3.0])).collect();
        let p = m.add_pattern("FLOOR", PatternType::Live, 0.0);
        let q = m.add_pattern("OTHER", PatternType::Live, 0.0);
        let load = |pattern| LoadAreaLoad { pattern, value: 1.0, direction: LoadDirection::Gravity, projected: false };
        let id = m.add_load_area(j.clone(), Distribution::OneWay { angle: 0.0 }, vec![load(p), load(q)]);
        assert!(m.validate().iter().all(|i| i.severity != crate::Severity::Error));
        let beam = m.sections.first_id().unwrap();
        let f = m.add_frame(j[0], j[1], beam);
        let mut fl = FrameLoad::new(p, f, FrameLoadKind::uniform(LoadDirection::Gravity, 1.0));
        fl.generated = Some(GeneratedBy::LoadArea(id));
        m.frame_loads.push(fl);
        m.joint_loads.push(JointLoad { generated: Some(GeneratedBy::LoadArea(id)), ..JointLoad::new(p, j[2], [0.0, 0.0, -1.0, 0.0, 0.0, 0.0]) });
        let text = serde_json::to_string(&m).unwrap();
        assert_eq!(serde_json::from_str::<Model>(&text).unwrap(), m);
        // A deleted pattern leaves the load area.
        m.delete_pattern(q);
        assert_eq!(m.load_areas[id].loads.len(), 1);
        // A merged corner is renumbered.
        let dup = m.add_joint([6.0, 5.0, 3.0]);
        m.load_areas[id].joints[2] = dup;
        crate::edit::merge_joints(&mut m, 1e-6);
        assert!(m.load_areas[id].joints.iter().all(|x| m.joints.contains(*x)));
        // Deleting a corner deletes the area and its generated loads.
        m.delete_joints(&[j[3]].into());
        assert!(m.load_areas.is_empty());
        assert!(m.frame_loads.iter().all(|l| l.generated.is_none()) && m.joint_loads.iter().all(|l| l.generated.is_none()));
        // Missing references are definition errors.
        m.add_load_area(vec![j[0], j[1], JointId(999)], Distribution::TwoWay, vec![load(PatternId(999))]);
        let errors: Vec<String> = m.validate().into_iter().map(|i| i.message).collect();
        assert!(errors.iter().any(|e| e.contains("missing joint")) && errors.iter().any(|e| e.contains("missing pattern")), "{errors:?}");
    }
}
