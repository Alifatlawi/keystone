//! Area objects (shells, membranes and plates).

use crate::ids::*;
use crate::properties::shell::ShellModifiers;
use crate::model::AreaMesh;
use serde::{Deserialize, Serialize};

/// An area object. Joints are listed around the perimeter; the local 3 axis
/// follows the right-hand rule (counter-clockwise seen from +3). Without
/// meshing an area is one shell element and has 3 or 4 joints; a meshed area
/// may be any simple polygon (convex or not) and may be cut by openings
/// ([`crate::Opening`], objects of their own that subtract from every area
/// they overlap).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub name: String,
    pub joints: Vec<JointId>,
    pub section: ShellSectionId,
    /// Stiffness, mass and weight modifiers assigned to this area, applied on
    /// top of the shell section's membrane and bending modifiers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifiers: Option<ShellModifiers>,
    /// Analysis-time meshing of this area; `None` uses the model default
    /// ([`crate::AnalysisOptions::area_mesh`]). Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<AreaMesh>,
    /// Elastic foundation under the area (stiffness per unit area). Not
    /// written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub springs: Option<super::constraints::AreaSpring>,
    /// The named area modifier set the modifiers came from (see
    /// [`crate::properties::named_sets`]). Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifier_set: Option<AreaModifierSetId>,
    /// Line supports and line hinges on edges of the area (see
    /// [`crate::model::area_edges`]). Not written when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<super::area_edges::AreaEdge>,
}

impl Named for Area {
    fn name(&self) -> &str {
        &self.name
    }
}
