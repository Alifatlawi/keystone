//! Local axes of frames and joints, and frame insertion points (cardinal
//! points and joint offsets): the geometry that the solver, the renderer and
//! the editing operations share, so they cannot disagree.
//!
//! Conventions
//! * Frame local 1 runs from end i to end j. For non-vertical members local 2
//!   lies in the vertical plane through local 1 with an upward component; for
//!   vertical members (within 1e-3) local 2 is global +X. The angle rotates
//!   axes 2 and 3 about axis 1 (right-hand rule).
//! * An [`AxesReference`] ("advanced" orientation) replaces the default
//!   orientation: the 1-2 (or 1-3) plane contains a reference vector or the
//!   direction from the member's midpoint to a reference point. The angle is
//!   then an additional rotation about axis 1. When the reference is parallel
//!   to the member the default orientation is used.
//! * Joint local axes ([`joint_rotation`]) start from the global axes and are
//!   rotated by angle A about local 3, then B about −2, then C about local 1
//!   (degrees). Restraints and springs of a joint with local axes act in its
//!   local axes; loads, masses and reported reactions stay global.

use serde::{Deserialize, Serialize};

pub type V3 = [f64; 3];

/// Rows are local axes 1, 2, 3 in global coordinates.
pub type Axes = [V3; 3];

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

/// Default (angle 0) local axes of a member from `pi` to `pj`; `None` for a
/// zero or non-finite length. The arithmetic is the solver's, operation for
/// operation, so results do not move by a bit.
pub fn frame_default_axes(pi: V3, pj: V3) -> Option<Axes> {
    let d = sub(pj, pi);
    let len = norm(d);
    if len <= 0.0 || !len.is_finite() {
        return None;
    }
    let e1 = [d[0] / len, d[1] / len, d[2] / len];
    let horizontal = (e1[0] * e1[0] + e1[1] * e1[1]).sqrt();
    let reference = if horizontal < 1.0e-3 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let c = cross(e1, reference);
    let n = norm(c);
    let e3 = [c[0] / n, c[1] / n, c[2] / n];
    Some([e1, cross(e3, e1), e3])
}

/// Local axes of a member rotated by `angle_deg` about axis 1.
pub fn frame_axes(pi: V3, pj: V3, angle_deg: f64) -> Option<Axes> {
    let [e1, d2, d3] = frame_default_axes(pi, pj)?;
    let (s, c) = angle_deg.to_radians().sin_cos();
    Some([e1, add(scale(d2, c), scale(d3, s)), add(scale(d2, -s), scale(d3, c))])
}

/// The angle (degrees) that turns local axis 2 of member `pi → pj` towards
/// `v` (its component normal to the member); `None` when `v` is parallel to
/// the member or the member has no length.
pub fn angle_for_axis2(pi: V3, pj: V3, v: V3) -> Option<f64> {
    let [e1, d2, d3] = frame_default_axes(pi, pj)?;
    let perp = sub(v, scale(e1, dot(v, e1)));
    if norm(perp) <= 1e-9 * norm(v).max(f64::MIN_POSITIVE) {
        return None;
    }
    Some(dot(perp, d3).atan2(dot(perp, d2)).to_degrees())
}

/// Which local plane of a frame contains the reference direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AxesPlane {
    /// The 1-2 plane: local 2 points towards the reference.
    #[default]
    Plane12,
    /// The 1-3 plane: local 3 points towards the reference.
    Plane13,
}

/// The reference direction of an advanced frame orientation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum AxesTarget {
    /// A global direction.
    Vector(V3),
    /// A point: the direction from the member's midpoint to it.
    Point(V3),
}

/// "Advanced" frame local axes: the 1-2 or 1-3 plane is set by a reference
/// vector or point instead of the default vertical plane.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AxesReference {
    pub plane: AxesPlane,
    pub target: AxesTarget,
}

impl AxesReference {
    /// Rotation angle (degrees) about axis 1 that realises the reference for
    /// member `pi → pj`; `None` when the reference is parallel to the member.
    pub fn angle(&self, pi: V3, pj: V3) -> Option<f64> {
        let v = match self.target {
            AxesTarget::Vector(v) => v,
            AxesTarget::Point(p) => sub(p, scale(add(pi, pj), 0.5)),
        };
        let a2 = angle_for_axis2(pi, pj, v)?;
        // Local 3 towards v means local 2 is 90° behind it.
        Some(match self.plane {
            AxesPlane::Plane12 => a2,
            AxesPlane::Plane13 => a2 - 90.0,
        })
    }
}

/// Local axes of a joint from its angles `[A, B, C]` in degrees (see the
/// module documentation); rows are local axes 1, 2, 3 in global coordinates.
pub fn joint_rotation(angles: [f64; 3]) -> Axes {
    let (sa, ca) = angles[0].to_radians().sin_cos();
    let (sb, cb) = angles[1].to_radians().sin_cos();
    let (sc, cc) = angles[2].to_radians().sin_cos();
    // About 3 by A.
    let e1 = [ca, sa, 0.0];
    let e2 = [-sa, ca, 0.0];
    let e3 = [0.0, 0.0, 1.0];
    // About −2 by B: axis 1 turns towards +3.
    let (e1, e3) = (add(scale(e1, cb), scale(e3, sb)), sub(scale(e3, cb), scale(e1, sb)));
    // About 1 by C: axis 2 turns towards +3.
    let (e2, e3) = (add(scale(e2, cc), scale(e3, sc)), sub(scale(e3, cc), scale(e2, sc)));
    [e1, e2, e3]
}

/// Labels of joint-local degrees of freedom.
pub const LOCAL_DOF_LABELS: [&str; 6] = ["U1", "U2", "U3", "R1", "R2", "R3"];

/// SAP2000-style cardinal points of a frame section: the point of the cross
/// section that lies on the line between the joints. Bottom/top are the −2/+2
/// faces of the section's bounding box and left/right its −3/+3 sides (seen
/// looking along +1, from end i towards end j, with +2 up, +3 points right).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CardinalPoint {
    BottomLeft,
    BottomCenter,
    BottomRight,
    MiddleLeft,
    MiddleCenter,
    MiddleRight,
    TopLeft,
    TopCenter,
    TopRight,
    #[default]
    Centroid,
    ShearCenter,
}

impl CardinalPoint {
    pub const ALL: [CardinalPoint; 11] = [
        Self::BottomLeft,
        Self::BottomCenter,
        Self::BottomRight,
        Self::MiddleLeft,
        Self::MiddleCenter,
        Self::MiddleRight,
        Self::TopLeft,
        Self::TopCenter,
        Self::TopRight,
        Self::Centroid,
        Self::ShearCenter,
    ];

    /// SAP2000 number (1–11).
    pub fn number(self) -> u8 {
        Self::ALL.iter().position(|&c| c == self).unwrap_or(9) as u8 + 1
    }

    pub fn from_number(n: u8) -> Option<Self> {
        Self::ALL.get((n as usize).checked_sub(1)?).copied()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::BottomLeft => "Bottom left",
            Self::BottomCenter => "Bottom centre",
            Self::BottomRight => "Bottom right",
            Self::MiddleLeft => "Middle left",
            Self::MiddleCenter => "Middle centre",
            Self::MiddleRight => "Middle right",
            Self::TopLeft => "Top left",
            Self::TopCenter => "Top centre",
            Self::TopRight => "Top right",
            Self::Centroid => "Centroid",
            Self::ShearCenter => "Shear centre",
        }
    }

    /// Position on the bounding box: (−1, 0, +1) along local 2 and local 3,
    /// `None` for the centroid and the shear centre.
    pub fn box_position(self) -> Option<(i8, i8)> {
        let n = self.number();
        if n > 9 {
            return None;
        }
        let row = (n - 1) / 3; // 0 bottom, 1 middle, 2 top
        let col = (n - 1) % 3; // 0 left, 1 centre, 2 right
        Some((row as i8 - 1, col as i8 - 1))
    }
}

/// Where a frame's section sits relative to the line between its joints.
///
/// The cardinal point lies on the joint line, displaced by the joint offsets.
/// The analysis connects the element (whose axis is the section centroid) to
/// the joints through rigid links, so an eccentric beam couples axial force
/// and bending. With `transform_stiffness` off the offsets only move the
/// drawing and the analysis uses the joint line (SAP2000's "do not transform
/// frame stiffness for offsets from centroid").
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct InsertionPoint {
    #[serde(default)]
    pub cardinal: CardinalPoint,
    /// Offset of end i from joint i (and of end j from joint j): global
    /// components, or local 1-2-3 components when `local` is set (local axes of
    /// the member between the joints).
    #[serde(default)]
    pub offset_i: V3,
    #[serde(default)]
    pub offset_j: V3,
    #[serde(default)]
    pub local: bool,
    #[serde(default = "yes")]
    pub transform_stiffness: bool,
}

fn yes() -> bool {
    true
}

impl Default for InsertionPoint {
    fn default() -> Self {
        Self { cardinal: CardinalPoint::Centroid, offset_i: [0.0; 3], offset_j: [0.0; 3], local: false, transform_stiffness: true }
    }
}

impl InsertionPoint {
    /// True for the default: centroid on the joint line, no joint offsets.
    pub fn is_default(&self) -> bool {
        self.cardinal == CardinalPoint::Centroid && self.offset_i == [0.0; 3] && self.offset_j == [0.0; 3]
    }

    /// True when the section does not sit on the joint line.
    pub fn is_eccentric(&self) -> bool {
        !self.is_default()
    }
}

/// The geometry of an eccentric frame: global vectors from each joint to the
/// end of the section's centroid line, and that line's local axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameEccentricity {
    pub offset_i: V3,
    pub offset_j: V3,
    pub axes: Axes,
}

/// Offsets from joints `pi`, `pj` to the centroid line of a frame with
/// insertion `ins`, rotation `angle` (or advanced axes `reference`), and
/// section centroid at `centroid_from_cardinal` (local 2, 3) from the
/// cardinal point. `None` when the member has no length.
pub fn frame_eccentricity(
    pi: V3,
    pj: V3,
    angle: f64,
    reference: Option<&AxesReference>,
    ins: &InsertionPoint,
    centroid_from_cardinal: [[f64; 2]; 2],
) -> Option<FrameEccentricity> {
    let (oi, oj) = if ins.local {
        let [e1, e2, e3] = frame_axes(pi, pj, effective_angle(pi, pj, angle, reference))?;
        let g = |o: V3| add(add(scale(e1, o[0]), scale(e2, o[1])), scale(e3, o[2]));
        (g(ins.offset_i), g(ins.offset_j))
    } else {
        (ins.offset_i, ins.offset_j)
    };
    let (qi, qj) = (add(pi, oi), add(pj, oj));
    let axes = frame_axes(qi, qj, effective_angle(qi, qj, angle, reference))?;
    let c = centroid_from_cardinal.map(|c| add(scale(axes[1], c[0]), scale(axes[2], c[1])));
    Some(FrameEccentricity { offset_i: add(oi, c[0]), offset_j: add(oj, c[1]), axes })
}

/// The rotation angle about axis 1 of member `pi → pj`: `angle` alone, or
/// the advanced reference's angle plus `angle`.
pub fn effective_angle(pi: V3, pj: V3, angle: f64, reference: Option<&AxesReference>) -> f64 {
    match reference.and_then(|r| r.angle(pi, pj)) {
        Some(a) => a + angle,
        None => angle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: V3, b: V3) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-12)
    }

    #[test]
    fn default_axes_follow_the_solver_convention() {
        let [e1, e2, e3] = frame_axes([0.0; 3], [5.0, 0.0, 0.0], 0.0).unwrap();
        assert!(close(e1, [1.0, 0.0, 0.0]) && close(e2, [0.0, 0.0, 1.0]) && close(e3, [0.0, -1.0, 0.0]));
        let [_, e2, _] = frame_axes([0.0; 3], [0.0, 0.0, 3.0], 0.0).unwrap();
        assert!(close(e2, [1.0, 0.0, 0.0]));
    }

    #[test]
    fn reference_vector_sets_the_plane() {
        // A beam along X: 1-2 plane through +Y turns local 2 to +Y (angle -90).
        let r = AxesReference { plane: AxesPlane::Plane12, target: AxesTarget::Vector([0.0, 1.0, 0.0]) };
        let a = r.angle([0.0; 3], [4.0, 0.0, 0.0]).unwrap();
        let [_, e2, _] = frame_axes([0.0; 3], [4.0, 0.0, 0.0], a).unwrap();
        assert!(close(e2, [0.0, 1.0, 0.0]), "{e2:?}");
        // 1-3 plane through +Y: local 3 is +Y.
        let r = AxesReference { plane: AxesPlane::Plane13, target: AxesTarget::Vector([0.0, 1.0, 0.0]) };
        let a = r.angle([0.0; 3], [4.0, 0.0, 0.0]).unwrap();
        let [_, _, e3] = frame_axes([0.0; 3], [4.0, 0.0, 0.0], a).unwrap();
        assert!(close(e3, [0.0, 1.0, 0.0]), "{e3:?}");
        // A point above the midpoint of a diagonal brace: local 2 points to it.
        let (pi, pj) = ([0.0; 3], [3.0, 0.0, 4.0]);
        let r = AxesReference { plane: AxesPlane::Plane12, target: AxesTarget::Point([1.5, 5.0, 2.0]) };
        let [_, e2, _] = frame_axes(pi, pj, r.angle(pi, pj).unwrap()).unwrap();
        assert!(close(e2, [0.0, 1.0, 0.0]), "{e2:?}");
        // Parallel to the member: no angle (the default orientation is used).
        let r = AxesReference { plane: AxesPlane::Plane12, target: AxesTarget::Vector([2.0, 0.0, 0.0]) };
        assert!(r.angle([0.0; 3], [4.0, 0.0, 0.0]).is_none());
        assert_eq!(effective_angle([0.0; 3], [4.0, 0.0, 0.0], 15.0, Some(&r)), 15.0);
    }

    #[test]
    fn joint_rotation_angles() {
        let r = joint_rotation([0.0; 3]);
        assert!(close(r[0], [1.0, 0.0, 0.0]) && close(r[1], [0.0, 1.0, 0.0]) && close(r[2], [0.0, 0.0, 1.0]));
        // A = 90: local 1 along +Y.
        let r = joint_rotation([90.0, 0.0, 0.0]);
        assert!(close(r[0], [0.0, 1.0, 0.0]) && close(r[1], [-1.0, 0.0, 0.0]));
        // B = 30: local 1 tilts up out of the XY plane, local 3 leans back.
        let r = joint_rotation([0.0, 30.0, 0.0]);
        let (s, c) = 30f64.to_radians().sin_cos();
        assert!(close(r[0], [c, 0.0, s]) && close(r[2], [-s, 0.0, c]));
        // C = 90: local 2 along +Z.
        let r = joint_rotation([0.0, 0.0, 90.0]);
        assert!(close(r[1], [0.0, 0.0, 1.0]) && close(r[2], [0.0, -1.0, 0.0]));
        // Always orthonormal and right-handed.
        let r = joint_rotation([23.0, -41.0, 77.0]);
        assert!(close(cross(r[0], r[1]), r[2]));
    }

    #[test]
    fn cardinal_numbers() {
        for (k, c) in CardinalPoint::ALL.iter().enumerate() {
            assert_eq!(c.number() as usize, k + 1);
            assert_eq!(CardinalPoint::from_number(k as u8 + 1), Some(*c));
        }
        assert_eq!(CardinalPoint::default().number(), 10);
        assert_eq!(CardinalPoint::TopCenter.box_position(), Some((1, 0)));
        assert_eq!(CardinalPoint::BottomLeft.box_position(), Some((-1, -1)));
    }

    #[test]
    fn eccentricity_of_a_top_of_steel_beam() {
        // Beam along X, local 2 = +Z: top centre on the joint line puts the
        // centroid half a depth (0.2) below it.
        let ins = InsertionPoint { cardinal: CardinalPoint::TopCenter, ..Default::default() };
        let e = frame_eccentricity([0.0; 3], [6.0, 0.0, 0.0], 0.0, None, &ins, [[-0.2, 0.0]; 2]).unwrap();
        assert!(close(e.offset_i, [0.0, 0.0, -0.2]) && close(e.offset_j, [0.0, 0.0, -0.2]));
        // Local joint offsets: 0.1 along local 1 at i and 0.3 along local 2 at j.
        let ins = InsertionPoint { offset_i: [0.1, 0.0, 0.0], offset_j: [0.0, 0.3, 0.0], local: true, ..Default::default() };
        let e = frame_eccentricity([0.0; 3], [6.0, 0.0, 0.0], 0.0, None, &ins, [[0.0, 0.0]; 2]).unwrap();
        assert!(close(e.offset_i, [0.1, 0.0, 0.0]) && close(e.offset_j, [0.0, 0.0, 0.3]));
    }
}
