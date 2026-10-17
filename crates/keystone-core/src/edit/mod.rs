//! Model-editing operations: move, replicate (linear / radial / mirror), divide,
//! join, merge, extrude, delete and floor editing (storey heights, insert and
//! delete storeys, copy a storey). Everything is SI and operates on [`Model`] in place.
//!
//! Conventions
//! * Replication skips a frame (or area) when an identical one already exists
//!   between the same joints, so wrapping a radial pattern around 360° or
//!   replicating a portal bay by bay never produces duplicate members.
//! * Joints created by an operation reuse existing coincident joints
//!   ([`Model::merge_tolerance`]).
//! * Frame local axes follow the solver convention (local 1 from i to j; local 2
//!   in the vertical plane pointing up; `angle` rotates 2 and 3 about 1). The
//!   convention is reproduced here in [`default_axes`]; keep the two in sync.

use crate::ids::*;
use crate::loads::{FrameLoadKind, FrameStrain, JointDisplacement, JointLoad, LoadDirection};
use crate::model::{Model, distance, polygon_area};
use crate::AreaLoadKind;
use std::collections::{BTreeMap, BTreeSet};

pub mod mesh;
pub mod quick_draw;
mod align;
mod area_edge;
mod connect;
mod curved;
mod delete;
mod labels;
mod trim;
mod divide;
mod extrude;
mod floors;
mod join;
mod merge;
mod move_objects;
mod replicate;
mod similar;

pub use align::*;
pub use area_edge::*;
pub use connect::*;
pub use curved::*;
pub use delete::*;
pub use labels::*;
pub use trim::*;
pub use divide::*;
pub use extrude::*;
pub use floors::*;
pub use join::*;
pub use merge::*;
pub use move_objects::*;
pub use replicate::*;
pub use similar::*;

type V3 = [f64; 3];
type M3 = [[f64; 3]; 3];

/// A set of model objects. Frames and areas implicitly include their joints.
/// Floor load areas are copied by replication
/// ([`ReplicateOptions::copy_load_areas`]); they do not add their corners to
/// [`Selection::all_joints`], so moving a selection never moves joints only
/// because a selected load area uses them. Openings include their corners:
/// a selected opening moves and is copied on its own (into whatever areas it
/// then overlaps); [`Selection::with_area_openings`] adds the openings that
/// travel with the selected areas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    pub joints: BTreeSet<JointId>,
    pub frames: BTreeSet<FrameId>,
    pub areas: BTreeSet<AreaId>,
    pub load_areas: BTreeSet<LoadAreaId>,
    pub openings: BTreeSet<OpeningId>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.joints.is_empty() && self.frames.is_empty() && self.areas.is_empty() && self.load_areas.is_empty() && self.openings.is_empty()
    }

    /// The selection with the openings of its areas added: with `any`, every
    /// opening that cuts a selected area (copies: the copied area keeps its
    /// holes, even those shared with an area left behind); otherwise only
    /// openings all of whose areas are selected (moves: an area left behind
    /// keeps its hole).
    pub fn with_area_openings(&self, model: &Model, any: bool) -> Selection {
        let mut out = self.clone();
        if model.openings.is_empty() || self.areas.is_empty() {
            return out;
        }
        for (id, _) in model.openings.iter() {
            if out.openings.contains(&id) {
                continue;
            }
            let cut = model.opening_areas(id);
            let travels = if any { cut.iter().any(|a| self.areas.contains(a)) } else { !cut.is_empty() && cut.iter().all(|a| self.areas.contains(a)) };
            if travels {
                out.openings.insert(id);
            }
        }
        out
    }

    /// Every joint selected directly or used by a selected frame, area or opening.
    pub fn all_joints(&self, model: &Model) -> BTreeSet<JointId> {
        let mut out = self.joints.clone();
        for o in self.openings.iter().filter_map(|&o| model.openings.get(o)) {
            out.extend(o.joints.iter().copied());
        }
        for f in &self.frames {
            if let Some(f) = model.frames.get(*f) {
                out.insert(f.joint_i);
                out.insert(f.joint_j);
            }
        }
        for a in &self.areas {
            if let Some(a) = model.areas.get(*a) {
                out.extend(a.joints.iter().copied());
            }
        }
        out
    }
}

/// Rotation axis for radial replication.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Axis {
    X,
    Y,
    #[default]
    Z,
}

/// A mirror plane through `point` with the given (not necessarily unit) `normal`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MirrorPlane {
    pub point: V3,
    pub normal: V3,
}

/// What replication copies besides geometry and section/offset/release data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplicateOptions {
    /// Restraints, springs, masses and diaphragm of explicitly selected joints.
    pub copy_joint_assignments: bool,
    /// Joint (explicitly selected joints only), frame and area loads, all patterns.
    pub copy_loads: bool,
    /// The copies join the groups of their originals (explicitly selected
    /// joints, frames and areas). Off by default: CSI's programs leave group
    /// membership to the user, and a group such as "Core walls of level 3"
    /// should not grow with every copy.
    pub copy_groups: bool,
    /// Selected floor load areas are copied with their loads. On by default:
    /// replicating a floor's beams brings its floor loads, as replication
    /// copies "all loads" in SAP2000 and RFEM copies "including loading".
    /// Their frame loads are generated again by the caller
    /// (`keystone_loads::area_to_frame::update`).
    pub copy_load_areas: bool,
}

impl Default for ReplicateOptions {
    fn default() -> Self {
        Self { copy_joint_assignments: true, copy_loads: true, copy_groups: false, copy_load_areas: true }
    }
}

// ---- small vector helpers -----------------------------------------------------

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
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
fn unit(a: V3) -> V3 {
    scale(a, 1.0 / norm(a))
}
fn lerp(a: V3, b: V3, t: f64) -> V3 {
    add(a, scale(sub(b, a), t))
}

/// Default (angle 0) local axes of a member, matching the solver convention.
fn default_axes(pi: V3, pj: V3) -> Option<(V3, V3, V3)> {
    let d = sub(pj, pi);
    let len = norm(d);
    if !(len > 0.0 && len.is_finite()) {
        return None;
    }
    let e1 = scale(d, 1.0 / len);
    let horizontal = (e1[0] * e1[0] + e1[1] * e1[1]).sqrt();
    let reference = if horizontal < 1.0e-3 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let e3 = unit(cross(e1, reference));
    let e2 = cross(e3, e1);
    Some((e1, e2, e3))
}

/// Local axes (1, 2, 3) of a member with the given rotation angle in degrees.
fn axes(pi: V3, pj: V3, angle_deg: f64) -> Option<(V3, V3, V3)> {
    let (e1, d2, d3) = default_axes(pi, pj)?;
    let (s, c) = angle_deg.to_radians().sin_cos();
    Some((e1, add(scale(d2, c), scale(d3, s)), add(scale(d2, -s), scale(d3, c))))
}

/// The angle that makes local axis 2 of member `pi → pj` point along `e2`.
fn angle_for_e2(pi: V3, pj: V3, e2: V3) -> Option<f64> {
    let (_, d2, d3) = default_axes(pi, pj)?;
    Some(dot(e2, d3).atan2(dot(e2, d2)).to_degrees())
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tools_tests;
#[cfg(test)]
mod opening_tests;

#[cfg(test)]
mod load_copy_tests;
