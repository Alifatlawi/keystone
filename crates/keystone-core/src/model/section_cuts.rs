//! Section cut definitions (SAP2000 section cuts, RFEM result sections).
//!
//! A section cut sums the internal forces that cross a cut through the model
//! into one resultant force and moment, for every load case and combination
//! (computed from the results in `keystone_solver::post::section_cuts`). The
//! resultant is the force the *chosen side* exerts on the rest of the model
//! through the cut: for a horizontal cut with the part above as its side, the
//! horizontal force is the storey shear (equal to the lateral loads above the
//! cut), the vertical force the weight above.
//!
//! A cut is defined
//! * by a group: the group's joints are the cut, and the forces of the
//!   group's frames and areas at those joints are summed (SAP2000's
//!   definition); `reverse` reports the opposite sign (the force the rest
//!   exerts on the group's objects);
//! * by a plane: the objects the plane crosses are cut, and the side in the
//!   direction of the normal (or the other side) is summed; an optional
//!   segment in the plane limits the cut to the objects crossing within it
//!   (a cut drawn as a line in a plan or elevation view).
//!
//! The resultant's moments are about the cut's reference point (the centroid
//! of the cut points, or a given point) and its components are in global
//! axes or in axes turned about global Z.

use crate::ids::*;
use serde::{Deserialize, Serialize};

/// Which objects a cut passes through and which side it sums.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CutDefinition {
    /// The group's joints are the cut; its frames and areas are the side.
    Group {
        group: GroupId,
        /// Report the force the rest exerts on the group's objects instead.
        #[serde(default)]
        reverse: bool,
    },
    /// A plane through `point` with normal `normal`; the side summed lies in
    /// the direction of the normal unless `negative` is set.
    Plane {
        point: [f64; 3],
        normal: [f64; 3],
        #[serde(default)]
        negative: bool,
        /// Only objects crossing the plane between these two points (along
        /// the segment's direction; unlimited across it) are cut.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<[[f64; 3]; 2]>,
    },
}

/// Point the resultant moments are taken about.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum CutOrigin {
    /// Centroid of the cut points (frame cut points and the middles of the
    /// area segments).
    #[default]
    Centroid,
    Point([f64; 3]),
}

/// Axes of the resultant's components.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum CutAxes {
    #[default]
    Global,
    /// Global axes turned about Z by this angle (degrees): 1 and 2
    /// horizontal, 3 = Z.
    AngleZ(f64),
}

impl CutAxes {
    /// Rows: the cut's axes 1, 2, 3 in global components.
    pub fn rows(self) -> [[f64; 3]; 3] {
        match self {
            Self::Global => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            Self::AngleZ(deg) => {
                let (s, c) = deg.to_radians().sin_cos();
                [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]]
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionCut {
    pub name: String,
    pub definition: CutDefinition,
    #[serde(default)]
    pub origin: CutOrigin,
    #[serde(default)]
    pub axes: CutAxes,
}

impl Named for SectionCut {
    fn name(&self) -> &str {
        &self.name
    }
}

impl SectionCut {
    /// A horizontal cut at elevation `z` summing the part above (a storey cut).
    pub fn horizontal(name: impl Into<String>, z: f64) -> Self {
        Self {
            name: name.into(),
            definition: CutDefinition::Plane { point: [0.0, 0.0, z], normal: [0.0, 0.0, 1.0], negative: false, limit: None },
            origin: CutOrigin::Centroid,
            axes: CutAxes::Global,
        }
    }

    /// A cut by group `group` (its joints are the cut, its objects the side).
    pub fn by_group(name: impl Into<String>, group: GroupId) -> Self {
        Self { name: name.into(), definition: CutDefinition::Group { group, reverse: false }, origin: CutOrigin::Centroid, axes: CutAxes::Global }
    }

    /// A vertical cut through the plan line `a`–`b` (Draw › Section cut in a
    /// plan view), limited to that segment; the side summed is to the left
    /// of a → b seen from above.
    pub fn vertical_through(name: impl Into<String>, a: [f64; 3], b: [f64; 3]) -> Self {
        Self::through_line(name, a, b, [0.0, 0.0, 1.0])
    }

    /// The cut through the line `a`–`b` drawn in a view looking along
    /// −`view` (`view` points towards the viewer): the plane holds the line
    /// and the view direction, the cut is limited to the line, and the side
    /// summed is to the left of a → b as seen.
    pub fn through_line(name: impl Into<String>, a: [f64; 3], b: [f64; 3], view: [f64; 3]) -> Self {
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let n = [view[1] * d[2] - view[2] * d[1], view[2] * d[0] - view[0] * d[2], view[0] * d[1] - view[1] * d[0]];
        Self {
            name: name.into(),
            definition: CutDefinition::Plane { point: a, normal: n, negative: false, limit: Some([a, b]) },
            origin: CutOrigin::Centroid,
            axes: CutAxes::Global,
        }
    }

    /// Short description of the definition, e.g. "Group G1" or "Plane Z = 3.5".
    pub fn describe(&self, model: &crate::Model) -> String {
        match &self.definition {
            CutDefinition::Group { group, reverse } => {
                let name = model.groups.get(*group).map_or("(deleted)", |g| g.name.as_str());
                if *reverse { format!("Group {name}, reversed") } else { format!("Group {name}") }
            }
            CutDefinition::Plane { point, normal, negative, limit } => {
                let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
                let side = |component: f64| if (component < 0.0) != *negative { "-" } else { "+" };
                let mut s = if len > 0.0 && normal[0].abs() < 1e-9 * len && normal[1].abs() < 1e-9 * len {
                    format!("Plane Z = {}, side {}Z", fmt(point[2]), side(normal[2]))
                } else if len > 0.0 && normal[2].abs() < 1e-9 * len && (normal[0].abs() < 1e-9 * len || normal[1].abs() < 1e-9 * len) {
                    let (axis, c, n) = if normal[0].abs() > normal[1].abs() { ("X", point[0], normal[0]) } else { ("Y", point[1], normal[1]) };
                    format!("Plane {axis} = {}, side {}{axis}", fmt(c), side(n))
                } else {
                    format!("Plane through ({}, {}, {})", fmt(point[0]), fmt(point[1]), fmt(point[2]))
                };
                if limit.is_some() {
                    s.push_str(", limited");
                }
                s
            }
        }
    }
}

fn fmt(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates;

    #[test]
    fn cuts_round_trip_and_describe() {
        let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
        let plain = serde_json::to_string(&m).unwrap();
        assert!(!plain.contains("section_cuts"));
        let g = m.add_group("Columns", &Default::default());
        m.section_cuts.insert(SectionCut::horizontal("Base", 1.75));
        m.section_cuts.insert(SectionCut::by_group("G", g));
        let v = m.section_cuts.insert(SectionCut::vertical_through("V", [3.0, -1.0, 0.0], [3.0, 1.0, 0.0]));
        let text = serde_json::to_string(&m).unwrap();
        let back: crate::Model = serde_json::from_str(&text).unwrap();
        assert_eq!(back, m);
        let d: Vec<String> = m.section_cuts.values().map(|c| c.describe(&m)).collect();
        assert_eq!(d, ["Plane Z = 1.75, side +Z", "Group Columns", "Plane X = 3, side -X, limited"]);
        let CutDefinition::Plane { normal, .. } = m.section_cuts[v].definition else { panic!() };
        assert_eq!(normal, [-2.0, 0.0, 0.0]);
        let r = CutAxes::AngleZ(90.0).rows();
        assert!((r[0][1] - 1.0).abs() < 1e-12 && (r[1][0] + 1.0).abs() < 1e-12);
    }
}
