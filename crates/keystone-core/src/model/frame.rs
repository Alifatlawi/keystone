//! Frame objects: end releases, end offsets, and section lists for design.

use super::axes::{AxesReference, InsertionPoint};
use crate::ids::*;
use crate::properties::PropertyModifiers;
use serde::{Deserialize, Serialize};

/// End releases in local member axes: [P, V2, V3, T, M2, M3] at each end,
/// with optional partial fixity: a released component whose spring is
/// positive is connected to the joint by that spring (N/m for P, V2, V3;
/// N·m/rad for T, M2, M3) instead of being free (SAP2000's "partial
/// fixity", RFEM's hinge spring constant). A spring on a component that is
/// not released has no effect.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Releases {
    pub i: [bool; 6],
    pub j: [bool; 6],
    /// Partial-fixity springs at end i (not written to files while zero).
    #[serde(default, skip_serializing_if = "all_zero")]
    pub spring_i: [f64; 6],
    /// Partial-fixity springs at end j (not written to files while zero).
    #[serde(default, skip_serializing_if = "all_zero")]
    pub spring_j: [f64; 6],
}

fn all_zero(v: &[f64; 6]) -> bool {
    v.iter().all(|&k| k == 0.0)
}

/// Components of [`Releases`] at one end, in order.
pub const RELEASE_LABELS: [&str; 6] = ["P", "V2", "V3", "T", "M2", "M3"];

impl Releases {
    pub const NONE: Self = Self::new([false; 6], [false; 6]);
    /// Moment releases about both bending axes at both ends (a pin-ended member).
    pub const PINNED: Self = Self::new([false, false, false, false, true, true], [false, false, false, false, true, true]);

    /// Releases without partial fixity.
    pub const fn new(i: [bool; 6], j: [bool; 6]) -> Self {
        Self { i, j, spring_i: [0.0; 6], spring_j: [0.0; 6] }
    }

    pub fn any(&self) -> bool {
        self.i.iter().chain(self.j.iter()).any(|&r| r)
    }

    /// Released components and their springs of end i (`end_j` false) or j.
    pub fn end(&self, end_j: bool) -> (&[bool; 6], &[f64; 6]) {
        if end_j { (&self.j, &self.spring_j) } else { (&self.i, &self.spring_i) }
    }

    /// Component `dof` of one end is released with no spring: it carries no force.
    pub fn is_free(&self, end_j: bool, dof: usize) -> bool {
        let (r, k) = self.end(end_j);
        r[dof] && k[dof] <= 0.0
    }

    /// Component `dof` of one end is released with a positive spring.
    pub fn is_partial(&self, end_j: bool, dof: usize) -> bool {
        let (r, k) = self.end(end_j);
        r[dof] && k[dof] > 0.0
    }

    /// Any released component has a partial-fixity spring.
    pub fn has_partial_fixity(&self) -> bool {
        (0..6).any(|d| self.is_partial(false, d) || self.is_partial(true, d))
    }

    /// The partial-fixity springs of the 12 element components (end i, then
    /// end j); zero where the component is free or not released.
    pub fn element_springs(&self) -> [f64; 12] {
        std::array::from_fn(|c| {
            let (end_j, d) = (c >= 6, c % 6);
            if self.is_partial(end_j, d) { self.end(end_j).1[d] } else { 0.0 }
        })
    }

    /// The same releases with the springs of components that are not
    /// released set to zero (so no stale value is kept or written).
    pub fn normalised(mut self) -> Self {
        for d in 0..6 {
            if !self.i[d] {
                self.spring_i[d] = 0.0;
            }
            if !self.j[d] {
                self.spring_j[d] = 0.0;
            }
        }
        self
    }

    /// Copies one end (flags and springs) from `other`'s same end.
    pub fn set_end_from(&mut self, end_j: bool, other: &Releases) {
        if end_j {
            self.j = other.j;
            self.spring_j = other.spring_j;
        } else {
            self.i = other.i;
            self.spring_i = other.spring_i;
        }
    }

    /// Every spring finite and not negative.
    pub fn validate(&self) -> Result<(), String> {
        for (end, k) in [("i", &self.spring_i), ("j", &self.spring_j)] {
            for (d, v) in k.iter().enumerate() {
                if !(v.is_finite() && *v >= 0.0) {
                    return Err(format!("the partial-fixity spring {} at end {end} must be zero or positive", RELEASE_LABELS[d]));
                }
            }
        }
        Ok(())
    }

    /// Release patterns that make the member itself a mechanism. The rules
    /// are those of 3D frame elements in general (CSI lists the same ones as
    /// unstable release assignments): a component free at both ends (P, V2,
    /// V3, T), or both moments of a bending plane free together with that
    /// plane's shear at either end (M3 with V2, M2 with V3). A component
    /// with a partial-fixity spring counts as held.
    pub fn instabilities(&self) -> Vec<ReleaseProblem> {
        let both = |d: usize| self.is_free(false, d) && self.is_free(true, d);
        let either = |d: usize| self.is_free(false, d) || self.is_free(true, d);
        let mut out = Vec::new();
        let names = ["axial force", "shear V2", "shear V3", "torsion"];
        for (d, name) in names.iter().enumerate() {
            if !both(d) {
                continue;
            }
            out.push(if d == 3 {
                ReleaseProblem {
                    text: "torsion T is released at both ends".into(),
                    cause: "the member then has no torsional stiffness: a torque along it has nowhere to go and the member can spin about its own axis".into(),
                    help: "Keep T at one end (a truss bar releases T at end i only), or give one end a partial-fixity spring.".into(),
                }
            } else {
                ReleaseProblem {
                    text: format!("{} is released at both ends", RELEASE_LABELS[d]),
                    cause: format!("the member then cannot pass its {name} to either joint, so a load along it has nowhere to go and the member can slide"),
                    help: format!("Keep {} at one end, or give one end a partial-fixity spring.", RELEASE_LABELS[d]),
                }
            });
        }
        for (m, v) in [(5usize, 1usize), (4, 2)] {
            if both(m) && either(v) {
                out.push(ReleaseProblem {
                    text: format!("{} is released at both ends and {} at one end", RELEASE_LABELS[m], RELEASE_LABELS[v]),
                    cause: format!(
                        "without {m} at either end the member holds its bending plane only through the {v} shear at both ends; with one shear released it can rotate freely in that plane",
                        m = RELEASE_LABELS[m],
                        v = RELEASE_LABELS[v]
                    ),
                    help: format!(
                        "Keep {} at both ends (a pin-ended member releases only the moments), or keep {} at one end.",
                        RELEASE_LABELS[v], RELEASE_LABELS[m]
                    ),
                });
            }
        }
        out
    }
}

/// An unstable release pattern (see [`Releases::instabilities`]): what, the
/// cause and the fix, as the user should read them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseProblem {
    pub text: String,
    pub cause: String,
    pub help: String,
}

/// Rigid end zones measured along the member from each joint.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EndOffsets {
    pub i: f64,
    pub j: f64,
    /// Fraction (0..=1) of each offset that is treated as rigid.
    pub rigid_factor: f64,
}

impl Default for EndOffsets {
    fn default() -> Self {
        Self { i: 0.0, j: 0.0, rigid_factor: 1.0 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub name: String,
    pub joint_i: JointId,
    pub joint_j: JointId,
    pub section: SectionId,
    /// Rotation of local axes 2 and 3 about local 1, degrees.
    #[serde(default)]
    pub angle: f64,
    #[serde(default)]
    pub releases: Releases,
    #[serde(default)]
    pub offsets: EndOffsets,
    /// Auto-select section list: design optimisation picks this frame's
    /// section from the list (the current section stays the analysis section).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_select: Option<SectionListId>,
    /// Cardinal point and joint offsets (default: centroid on the joint line;
    /// not written to files while default).
    #[serde(default, skip_serializing_if = "InsertionPoint::is_default")]
    pub insertion: InsertionPoint,
    /// Property modifiers assigned to this frame, multiplied with the
    /// section's modifiers (see [`Frame::effective_modifiers`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifiers: Option<PropertyModifiers>,
    /// Advanced local axes: the 1-2 or 1-3 plane through a reference vector
    /// or point; `angle` is then an additional rotation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axes_reference: Option<AxesReference>,
    /// Elastic foundation along the frame (stiffness per unit length). Not
    /// written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_spring: Option<super::constraints::LineSpring>,
    /// The named release (member hinge) type the releases came from (see
    /// [`crate::properties::hinges`]); the frame's `releases` are what the
    /// analysis uses. Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_type: Option<ReleaseTypeId>,
    /// The named frame modifier set the modifiers came from (see
    /// [`crate::properties::named_sets`]). Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifier_set: Option<FrameModifierSetId>,
    /// A circular arc between the joints (see [`super::curve`]); `None` for
    /// a straight frame. Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<super::curve::FrameCurve>,
}

impl Frame {
    /// A frame with default releases, offsets, insertion and axes.
    pub fn new(name: impl Into<String>, joint_i: JointId, joint_j: JointId, section: SectionId) -> Self {
        Self {
            name: name.into(),
            joint_i,
            joint_j,
            section,
            angle: 0.0,
            releases: Releases::NONE,
            offsets: EndOffsets::default(),
            auto_select: None,
            insertion: InsertionPoint::default(),
            modifiers: None,
            axes_reference: None,
            line_spring: None,
            release_type: None,
            modifier_set: None,
            curve: None,
        }
    }

    /// The section's modifiers times this frame's assigned modifiers.
    pub fn effective_modifiers(&self, section: &PropertyModifiers) -> PropertyModifiers {
        match &self.modifiers {
            Some(m) => section.times(m),
            None => *section,
        }
    }

    /// Rotation about local 1 (degrees) for a member from `pi` to `pj`: the
    /// angle, plus the advanced reference's angle when there is one.
    pub fn local_angle(&self, pi: [f64; 3], pj: [f64; 3]) -> f64 {
        super::axes::effective_angle(pi, pj, self.angle, self.axes_reference.as_ref())
    }

    /// The properties that change the member's behaviour other than its
    /// section and end conditions are the same (for joining and member sets).
    pub fn same_assignments(&self, other: &Frame) -> bool {
        self.modifiers == other.modifiers
            && self.line_spring == other.line_spring
            && self.axes_reference == other.axes_reference
            && self.insertion.cardinal == other.insertion.cardinal
            && self.insertion.local == other.insertion.local
            && self.insertion.transform_stiffness == other.insertion.transform_stiffness
            && self.curve.is_none()
            && other.curve.is_none()
    }
}

impl Named for Frame {
    fn name(&self) -> &str {
        &self.name
    }
}

/// A named list of frame sections that design optimisation chooses from
/// (an "auto-select list"). Order is the user's; optimisation sorts by weight.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SectionList {
    pub name: String,
    pub sections: Vec<SectionId>,
}

impl Named for SectionList {
    fn name(&self) -> &str {
        &self.name
    }
}
