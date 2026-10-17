//! Joint constraints and distributed (line and area) springs.
//!
//! A **joint constraint** ties degrees of freedom of its joints together so
//! they move as one: the analysis keeps one set of unknowns (the constraint's
//! *master* DOFs) and expresses the constrained DOFs of every joint through
//! them. Joints join a constraint through [`super::Joint::constraints`]; a
//! joint may belong to several constraints as long as they constrain
//! different DOFs (the first constraint that claims a DOF keeps it).
//!
//! Kinds (axes and DOFs are global unless stated):
//! * **Body**: the joints move as one rigid body in the chosen DOFs
//!   (translations follow u = u₀ + θ₀ × r, rotations are equal).
//! * **Diaphragm**: rigid in the plane normal to the axis: the two in-plane
//!   translations and the rotation about the axis (the floor diaphragms of
//!   [`super::Diaphragm`] are this kind with axis Z).
//! * **Plate**: rigid against bending out of the plane normal to the axis:
//!   the translation along the axis and the two in-plane rotations.
//! * **Rod**: rigid along the axis: equal translation along it.
//! * **Beam**: a straight rigid beam along the axis: the two transverse
//!   translations follow the rotations about the transverse axes (axial
//!   translation and twist are free).
//! * **Equal**: the chosen DOFs are equal (no lever arms).
//! * **Local**: like Equal, in each joint's own local axes
//!   ([`super::Joint::local_axes`]): joints with rotated axes stay equal
//!   along their own directions.
//! * **Weld**: joints of the constraint lying within `tolerance` of each
//!   other (chains included) are joined by a Body constraint in the chosen
//!   DOFs at analysis time; the geometry is not edited.
//!
//! A restraint on a constrained DOF governs: that DOF of that joint is left
//! out of the constraint (and the analysis warns).
//!
//! **Line springs** ([`LineSpring`]) are elastic foundations along frames
//! (stiffness per unit length, in frame local or global directions);
//! **area springs** ([`AreaSpring`]) along areas (stiffness per unit area,
//! normal to the area and in its plane).

use crate::ids::Named;
use serde::{Deserialize, Serialize};

/// A global axis, or `Auto`: found at analysis time from the positions of
/// the constraint's joints ([`ConstraintKind::resolve`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
pub enum ConstraintAxis {
    X,
    Y,
    #[default]
    Z,
    Auto,
}

impl ConstraintAxis {
    /// The global axes.
    pub const ALL: [ConstraintAxis; 3] = [ConstraintAxis::X, ConstraintAxis::Y, ConstraintAxis::Z];
    /// What a constraint's axis can be set to (Auto first, as offered).
    pub const CHOICES: [ConstraintAxis; 4] = [ConstraintAxis::Auto, ConstraintAxis::X, ConstraintAxis::Y, ConstraintAxis::Z];

    /// 0, 1 or 2 (an unresolved `Auto` counts as Z, the fallback of
    /// [`ConstraintKind::resolve`]).
    pub fn index(self) -> usize {
        match self {
            ConstraintAxis::X => 0,
            ConstraintAxis::Y => 1,
            ConstraintAxis::Z | ConstraintAxis::Auto => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ConstraintAxis::Auto => "Auto",
            _ => ["X", "Y", "Z"][self.index()],
        }
    }
}

/// How an `Auto` axis was resolved.
#[derive(Debug, Clone, PartialEq)]
pub struct AutoAxis {
    /// The global axis the constraint uses.
    pub axis: ConstraintAxis,
    /// Why the geometry did not give the axis exactly (no unique plane or
    /// line, or one that is not normal to / along a global axis); `None`
    /// when it did.
    pub note: Option<String>,
}

/// The principal second moments of points about their centroid, ascending,
/// with their directions (unit vectors).
fn principal_second_moments(points: &[[f64; 3]]) -> ([f64; 3], [[f64; 3]; 3]) {
    let n = points.len().max(1) as f64;
    let c: [f64; 3] = std::array::from_fn(|k| points.iter().map(|p| p[k]).sum::<f64>() / n);
    let mut a = [[0.0; 3]; 3];
    for p in points {
        let r = [p[0] - c[0], p[1] - c[1], p[2] - c[2]];
        for i in 0..3 {
            for j in 0..3 {
                a[i][j] += r[i] * r[j];
            }
        }
    }
    // Cyclic Jacobi rotations (exact to round-off for a 3×3 matrix).
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..50 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off <= 1e-15 * (a[0][0].abs() + a[1][1].abs() + a[2][2].abs()) || off == 0.0 {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q] == 0.0 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let t = if theta == 0.0 { 1.0 } else { t };
            let (cs, sn) = (1.0 / (t * t + 1.0).sqrt(), t / (t * t + 1.0).sqrt());
            for k in 0..3 {
                let (akp, akq) = (a[k][p], a[k][q]);
                a[k][p] = cs * akp - sn * akq;
                a[k][q] = sn * akp + cs * akq;
            }
            for k in 0..3 {
                let (apk, aqk) = (a[p][k], a[q][k]);
                a[p][k] = cs * apk - sn * aqk;
                a[q][k] = sn * apk + cs * aqk;
            }
            for row in v.iter_mut() {
                let (vp, vq) = (row[p], row[q]);
                row[p] = cs * vp - sn * vq;
                row[q] = sn * vp + cs * vq;
            }
        }
    }
    let mut order = [0, 1, 2];
    order.sort_by(|&x, &y| a[x][x].total_cmp(&a[y][y]));
    (order.map(|k| a[k][k].max(0.0)), order.map(|k| [v[0][k], v[1][k], v[2][k]]))
}

/// What a joint constraint ties together (see the module documentation).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstraintKind {
    Body { dofs: [bool; 6] },
    Diaphragm { axis: ConstraintAxis },
    Plate { axis: ConstraintAxis },
    Rod { axis: ConstraintAxis },
    Beam { axis: ConstraintAxis },
    Equal { dofs: [bool; 6] },
    Local { dofs: [bool; 6] },
    Weld { dofs: [bool; 6], tolerance: f64 },
}

impl ConstraintKind {
    pub const NAMES: [&'static str; 8] = ["Body", "Diaphragm", "Plate", "Rod", "Beam", "Equal", "Local", "Weld"];

    /// Index into [`Self::NAMES`].
    pub fn index(&self) -> usize {
        match self {
            Self::Body { .. } => 0,
            Self::Diaphragm { .. } => 1,
            Self::Plate { .. } => 2,
            Self::Rod { .. } => 3,
            Self::Beam { .. } => 4,
            Self::Equal { .. } => 5,
            Self::Local { .. } => 6,
            Self::Weld { .. } => 7,
        }
    }

    /// The default constraint of kind `index` (all DOFs, the axis found
    /// from the joints, a 1 mm weld).
    pub fn default_of(index: usize) -> Self {
        let all = [true; 6];
        match index {
            0 => Self::Body { dofs: all },
            1 => Self::Diaphragm { axis: ConstraintAxis::Auto },
            2 => Self::Plate { axis: ConstraintAxis::Auto },
            3 => Self::Rod { axis: ConstraintAxis::Auto },
            4 => Self::Beam { axis: ConstraintAxis::Auto },
            5 => Self::Equal { dofs: all },
            6 => Self::Local { dofs: all },
            _ => Self::Weld { dofs: all, tolerance: 0.001 },
        }
    }

    pub fn name(&self) -> &'static str {
        Self::NAMES[self.index()]
    }

    /// The axis of an axis-based kind.
    pub fn axis(&self) -> Option<ConstraintAxis> {
        match *self {
            Self::Diaphragm { axis } | Self::Plate { axis } | Self::Rod { axis } | Self::Beam { axis } => Some(axis),
            _ => None,
        }
    }

    /// Whether the axis is found from the joints' positions.
    pub fn is_auto(&self) -> bool {
        self.axis() == Some(ConstraintAxis::Auto)
    }

    /// The kind with an `Auto` axis replaced by a global axis found from the
    /// joints' `points` (other kinds are returned as they are), and a note
    /// when the geometry does not give that axis exactly.
    ///
    /// As the reference programs do: the principal second moments of the
    /// joints about their centroid; a diaphragm or plate takes the
    /// direction of the smallest (normal to the plane of the joints), a rod
    /// or beam the direction of the largest (along their line). When no
    /// unique direction exists (one joint, coincident joints, collinear
    /// joints for a plane, joints spread in a plane or in space for a line)
    /// the axis is Z. Constraints in Keystone act about global axes, so a
    /// direction is then taken to the nearest global axis; a plane or line
    /// that is turned out of the global axes by more than `tol` (a length:
    /// the largest offset of a joint from the plane or line through the
    /// centroid along that axis) gets a note.
    pub fn resolve(&self, points: &[[f64; 3]], tol: f64) -> (ConstraintKind, Option<String>) {
        let Some(ConstraintAxis::Auto) = self.axis() else { return (*self, None) };
        let auto = Self::auto_axis(matches!(self, Self::Diaphragm { .. } | Self::Plate { .. }), points, tol);
        let kind = match *self {
            Self::Diaphragm { .. } => Self::Diaphragm { axis: auto.axis },
            Self::Plate { .. } => Self::Plate { axis: auto.axis },
            Self::Rod { .. } => Self::Rod { axis: auto.axis },
            Self::Beam { .. } => Self::Beam { axis: auto.axis },
            other => other,
        };
        (kind, auto.note)
    }

    /// The automatic axis of a plane (`plane`: diaphragm, plate) or a line
    /// (rod, beam) through `points` (see [`Self::resolve`]).
    pub fn auto_axis(plane: bool, points: &[[f64; 3]], tol: f64) -> AutoAxis {
        let (values, dirs) = principal_second_moments(points);
        let [small, mid, large] = values;
        // A unique direction: the smallest moment clearly below the middle
        // one (plane), or the largest clearly above the middle one (line).
        // "Clearly": the spread of the joints across it, √(λ/n), above the
        // tolerance and below 1/10 of the spread along the others.
        let n = points.len().max(1) as f64;
        let spread = |l: f64| (l / n).sqrt();
        let unique = if plane {
            spread(mid) > tol && spread(small) <= 0.1 * spread(mid)
        } else {
            spread(large) > tol && spread(mid) <= 0.1 * spread(large)
        };
        if !unique {
            let what = if plane { "plane" } else { "line" };
            let note = format!("the joints do not define a unique {what}, so the axis is Z");
            return AutoAxis { axis: ConstraintAxis::Z, note: Some(note) };
        }
        let d = if plane { dirs[0] } else { dirs[2] };
        let k = (0..3).max_by(|&a, &b| d[a].abs().total_cmp(&d[b].abs())).unwrap_or(2);
        let axis = ConstraintAxis::ALL[k];
        // Offsets of the joints from the plane normal to the axis (or the
        // line along it) through their centroid.
        let c: [f64; 3] = std::array::from_fn(|i| points.iter().map(|p| p[i]).sum::<f64>() / n);
        let off = points
            .iter()
            .map(|p| {
                let r = [p[0] - c[0], p[1] - c[1], p[2] - c[2]];
                if plane { r[k].abs() } else { ((0..3).filter(|&i| i != k).map(|i| r[i] * r[i]).sum::<f64>()).sqrt() }
            })
            .fold(0.0, f64::max);
        let note = (off > tol).then(|| {
            if plane {
                format!("the joints lie in a plane turned out of the global planes; the plane normal to {} is used (joints up to {} mm out of it)", axis.label(), trim(off * 1000.0))
            } else {
                format!("the joints lie on a line turned out of the global axes; the axis {} is used (joints up to {} mm off it)", axis.label(), trim(off * 1000.0))
            }
        });
        AutoAxis { axis, note }
    }

    /// The DOF selection of a DOF-based kind.
    pub fn dofs(&self) -> Option<[bool; 6]> {
        match *self {
            Self::Body { dofs } | Self::Equal { dofs } | Self::Local { dofs } | Self::Weld { dofs, .. } => Some(dofs),
            _ => None,
        }
    }

    /// The (global, or joint-local for [`Self::Local`]) DOFs each joint has
    /// constrained: [UX, UY, UZ, RX, RY, RZ].
    pub fn constrained(&self) -> [bool; 6] {
        let mut out = [false; 6];
        match *self {
            Self::Body { dofs } | Self::Equal { dofs } | Self::Local { dofs } | Self::Weld { dofs, .. } => out = dofs,
            Self::Diaphragm { axis } => {
                let (a, b, c) = cyclic(axis);
                out[b] = true;
                out[c] = true;
                out[3 + a] = true;
            }
            Self::Plate { axis } => {
                let (a, b, c) = cyclic(axis);
                out[a] = true;
                out[3 + b] = true;
                out[3 + c] = true;
            }
            Self::Rod { axis } => out[axis.index()] = true,
            Self::Beam { axis } => {
                let (_, b, c) = cyclic(axis);
                out[b] = true;
                out[c] = true;
                out[3 + b] = true;
                out[3 + c] = true;
            }
        }
        out
    }

    /// How constrained DOF `d` of a joint at `r` from the constraint's master
    /// point follows the master: (master DOF, coefficient) pairs, so that
    /// u_d = Σ c·m_k. Rigid kinds use u = u₀ + θ₀ × r restricted to their
    /// DOFs (a Weld is a Body); Rod, Equal and Local make u_d = m_d.
    pub fn terms(&self, d: usize, r: [f64; 3]) -> Vec<(usize, f64)> {
        let rot = |a: usize| 3 + a;
        match *self {
            Self::Body { .. } | Self::Weld { .. } => {
                if d < 3 {
                    // (θ × r)_d = θ_{d+1}·r_{d+2} − θ_{d+2}·r_{d+1}
                    let (b, c) = ((d + 1) % 3, (d + 2) % 3);
                    vec![(d, 1.0), (rot(b), r[c]), (rot(c), -r[b])]
                } else {
                    vec![(d, 1.0)]
                }
            }
            Self::Diaphragm { axis } => {
                let (a, b, c) = cyclic(axis);
                match d {
                    _ if d == b => vec![(b, 1.0), (rot(a), -r[c])],
                    _ if d == c => vec![(c, 1.0), (rot(a), r[b])],
                    _ => vec![(d, 1.0)],
                }
            }
            Self::Plate { axis } => {
                let (a, b, c) = cyclic(axis);
                if d == a { vec![(a, 1.0), (rot(b), r[c]), (rot(c), -r[b])] } else { vec![(d, 1.0)] }
            }
            Self::Beam { axis } => {
                let (a, b, c) = cyclic(axis);
                match d {
                    _ if d == b => vec![(b, 1.0), (rot(c), r[a])],
                    _ if d == c => vec![(c, 1.0), (rot(b), -r[a])],
                    _ => vec![(d, 1.0)],
                }
            }
            Self::Rod { .. } | Self::Equal { .. } | Self::Local { .. } => vec![(d, 1.0)],
        }
    }

    /// How far the forces a constraint exerts on its joints are from
    /// balancing: for each master DOF k, Σ over the joints and their
    /// constrained DOFs of c·F (the virtual work of a unit master motion),
    /// as the largest |·| over k. `joints` are (position, force in the
    /// constrained axes: global, or the joint's local axes for Local).
    /// Independent of the reference point when the forces balance.
    pub fn imbalance(&self, joints: &[([f64; 3], [f64; 6])]) -> f64 {
        self.imbalance_work(joints).iter().fold(0.0, |m, v| m.max(v.abs()))
    }

    /// [`Self::imbalance`] per master DOF: forces for k < 3, moments above.
    pub fn imbalance_work(&self, joints: &[([f64; 3], [f64; 6])]) -> [f64; 6] {
        if joints.is_empty() {
            return [0.0; 6];
        }
        let n = joints.len() as f64;
        let c: [f64; 3] = std::array::from_fn(|k| joints.iter().map(|j| j.0[k]).sum::<f64>() / n);
        let constrained = self.constrained();
        let mut work = [0.0; 6];
        for (p, f) in joints {
            let r = [p[0] - c[0], p[1] - c[1], p[2] - c[2]];
            for d in (0..6).filter(|&d| constrained[d]) {
                for (k, coef) in self.terms(d, r) {
                    work[k] += coef * f[d];
                }
            }
        }
        work
    }

    /// Short description for tables and the properties panel ("Body: UX UY RZ",
    /// "Diaphragm ⊥ Z", "Weld 1 mm: all").
    pub fn describe(&self) -> String {
        let dofs = |d: [bool; 6], labels: &[&str; 6]| {
            if d.iter().all(|&v| v) {
                "all DOFs".to_string()
            } else {
                let l: Vec<&str> = (0..6).filter(|&k| d[k]).map(|k| labels[k]).collect();
                if l.is_empty() { "no DOFs".into() } else { l.join(" ") }
            }
        };
        const G: [&str; 6] = ["UX", "UY", "UZ", "RX", "RY", "RZ"];
        const L: [&str; 6] = ["U1", "U2", "U3", "R1", "R2", "R3"];
        match *self {
            Self::Body { dofs: d } => format!("Body, {}", dofs(d, &G)),
            Self::Diaphragm { axis: ConstraintAxis::Auto } => "Diaphragm, normal from the joints".into(),
            Self::Plate { axis: ConstraintAxis::Auto } => "Plate, normal from the joints".into(),
            Self::Rod { axis: ConstraintAxis::Auto } => "Rod, axis from the joints".into(),
            Self::Beam { axis: ConstraintAxis::Auto } => "Beam, axis from the joints".into(),
            Self::Diaphragm { axis } => format!("Diaphragm, normal {}", axis.label()),
            Self::Plate { axis } => format!("Plate, normal {}", axis.label()),
            Self::Rod { axis } => format!("Rod along {}", axis.label()),
            Self::Beam { axis } => format!("Beam along {}", axis.label()),
            Self::Equal { dofs: d } => format!("Equal, {}", dofs(d, &G)),
            Self::Local { dofs: d } => format!("Local, {}", dofs(d, &L)),
            Self::Weld { dofs: d, tolerance } => format!("Weld within {} mm, {}", trim(tolerance * 1000.0), dofs(d, &G)),
        }
    }

    /// Problems that make the constraint unusable (no DOF, bad tolerance).
    pub fn problem(&self) -> Option<String> {
        if !self.constrained().iter().any(|&v| v) {
            return Some("it constrains no degree of freedom".into());
        }
        match *self {
            Self::Weld { tolerance, .. } if !(tolerance > 0.0 && tolerance.is_finite()) => Some("its weld tolerance must be positive".into()),
            _ => None,
        }
    }
}

/// (axis, next, next-but-one): the axis and the two others in cyclic order
/// (Z → (2, 0, 1), X → (0, 1, 2), Y → (1, 2, 0)).
pub fn cyclic(axis: ConstraintAxis) -> (usize, usize, usize) {
    let a = axis.index();
    (a, (a + 1) % 3, (a + 2) % 3)
}

fn trim(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A named joint constraint. Its joints list it in [`super::Joint::constraints`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointConstraint {
    pub name: String,
    pub kind: ConstraintKind,
}

impl Named for JointConstraint {
    fn name(&self) -> &str {
        &self.name
    }
}

/// An elastic foundation along a frame: stiffness per unit length (N/m²) in
/// three directions, the frame's local 1, 2, 3 axes or global X, Y, Z, and
/// rotational stiffness per unit length (N·m/rad per m) about the same three
/// axes (about local 1: a torsional foundation, e.g. a beam restrained by a
/// slab or a sheeting against twist). It acts along the frame's flexible
/// length (not on rigid end zones), on its centroid line.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct LineSpring {
    /// [k1, k2, k3] (local) or [kX, kY, kZ] (global), N/m per m.
    pub stiffness: [f64; 3],
    /// Directions are global X, Y, Z instead of local 1, 2, 3 (for the
    /// translational and the rotational stiffness alike).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub global: bool,
    /// [kr1, kr2, kr3] (about local 1, 2, 3) or [krX, krY, krZ] (about
    /// global X, Y, Z), N·m/rad per m. Not written to files while zero.
    #[serde(default, skip_serializing_if = "is_zero3")]
    pub rotation: [f64; 3],
}

fn is_zero3(v: &[f64; 3]) -> bool {
    v.iter().all(|&x| x == 0.0)
}

impl LineSpring {
    /// Translational springs in local (or, with `global`, global) directions.
    pub fn new(stiffness: [f64; 3], global: bool) -> Self {
        Self { stiffness, global, rotation: [0.0; 3] }
    }

    pub fn is_zero(&self) -> bool {
        is_zero3(&self.stiffness) && is_zero3(&self.rotation)
    }

    pub fn problem(&self) -> Option<String> {
        (!self.stiffness.iter().chain(&self.rotation).all(|&k| k >= 0.0 && k.is_finite())).then(|| "line spring stiffness must be zero or positive".into())
    }

    /// The 3×3 stiffness per unit length in the frame's local axes, given the
    /// frame's rotation (rows: local axes in global components).
    pub fn local_matrix(&self, rot: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
        self.in_member_axes(&self.stiffness, rot)
    }

    /// The 3×3 rotational stiffness per unit length in the frame's local
    /// axes (as [`Self::local_matrix`]).
    pub fn local_rotation_matrix(&self, rot: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
        self.in_member_axes(&self.rotation, rot)
    }

    fn in_member_axes(&self, k: &[f64; 3], rot: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
        if !self.global {
            return [[k[0], 0.0, 0.0], [0.0, k[1], 0.0], [0.0, 0.0, k[2]]];
        }
        // R·diag(k)·Rᵀ
        std::array::from_fn(|a| std::array::from_fn(|b| (0..3).map(|g| rot[a][g] * k[g] * rot[b][g]).sum()))
    }

    pub fn describe(&self) -> String {
        let names = if self.global { ["X", "Y", "Z"] } else { ["1", "2", "3"] };
        let parts = (0..3)
            .filter(|&k| self.stiffness[k] != 0.0)
            .map(|k| format!("k{} {:.4e}", names[k], self.stiffness[k]))
            .chain((0..3).filter(|&k| self.rotation[k] != 0.0).map(|k| format!("kr{} {:.4e}", names[k], self.rotation[k])));
        parts.collect::<Vec<_>>().join(", ")
    }
}

/// An elastic foundation under an area: stiffness per unit area (N/m³)
/// normal to the area (its local 3) and in its plane (both in-plane
/// directions alike). Lumped to the corners of every analysis element by the
/// element's shape-function integrals, like an area pressure.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct AreaSpring {
    /// Normal (local 3) stiffness per unit area, N/m³ (a subgrade modulus).
    pub normal: f64,
    /// In-plane stiffness per unit area, N/m³ (both local 1 and 2).
    #[serde(default)]
    pub in_plane: f64,
}

impl AreaSpring {
    pub fn is_zero(&self) -> bool {
        self.normal == 0.0 && self.in_plane == 0.0
    }

    pub fn problem(&self) -> Option<String> {
        let ok = |k: f64| k >= 0.0 && k.is_finite();
        (!(ok(self.normal) && ok(self.in_plane))).then(|| "area spring stiffness must be zero or positive".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constrained_dofs_of_each_kind() {
        assert_eq!(ConstraintKind::Diaphragm { axis: ConstraintAxis::Z }.constrained(), [true, true, false, false, false, true]);
        assert_eq!(ConstraintKind::Diaphragm { axis: ConstraintAxis::X }.constrained(), [false, true, true, true, false, false]);
        assert_eq!(ConstraintKind::Plate { axis: ConstraintAxis::Z }.constrained(), [false, false, true, true, true, false]);
        assert_eq!(ConstraintKind::Rod { axis: ConstraintAxis::Y }.constrained(), [false, true, false, false, false, false]);
        assert_eq!(ConstraintKind::Beam { axis: ConstraintAxis::X }.constrained(), [false, true, true, false, true, true]);
        for k in 0..8 {
            let c = ConstraintKind::default_of(k);
            assert_eq!(c.index(), k);
            assert!(c.problem().is_none(), "{c:?}");
        }
        assert!(ConstraintKind::Equal { dofs: [false; 6] }.problem().is_some());
        assert!(ConstraintKind::Weld { dofs: [true; 6], tolerance: 0.0 }.problem().is_some());
    }

    #[test]
    fn auto_axes_from_the_joints() {
        let tol = 0.001;
        let floor = [[0.0, 0.0, 3.0], [6.0, 0.0, 3.0], [6.0, 4.0, 3.0], [0.0, 4.0, 3.0], [2.0, 1.0, 3.0]];
        let wall = [[2.0, 0.0, 0.0], [2.0, 5.0, 0.0], [2.0, 5.0, 3.0], [2.0, 0.0, 3.0]];
        let line = [[1.0, 0.0, 2.0], [1.0, 3.0, 2.0], [1.0, 7.5, 2.0]];
        let auto = |plane: bool, pts: &[[f64; 3]]| ConstraintKind::auto_axis(plane, pts, tol);
        assert_eq!(auto(true, &floor), AutoAxis { axis: ConstraintAxis::Z, note: None });
        assert_eq!(auto(true, &wall), AutoAxis { axis: ConstraintAxis::X, note: None });
        assert_eq!(auto(false, &line), AutoAxis { axis: ConstraintAxis::Y, note: None });
        // A floor turned about Z keeps Z exactly.
        let turned: Vec<[f64; 3]> = floor.iter().map(|p| [0.6 * p[0] - 0.8 * p[1], 0.8 * p[0] + 0.6 * p[1], p[2]]).collect();
        assert_eq!(auto(true, &turned), AutoAxis { axis: ConstraintAxis::Z, note: None });
        // A roof at 30°: the nearest global axis, with a note.
        let (s, c) = 30f64.to_radians().sin_cos();
        let roof: Vec<[f64; 3]> = [[0.0, 0.0], [6.0, 0.0], [6.0, 4.0], [0.0, 4.0]].iter().map(|p| [p[0], c * p[1], 3.0 + s * p[1]]).collect();
        let a = auto(true, &roof);
        assert_eq!(a.axis, ConstraintAxis::Z);
        assert!(a.note.as_deref().is_some_and(|n| n.contains("turned") && n.contains("1000 mm")), "{a:?}");
        // No unique plane or line: Z with a note.
        for (plane, pts) in [(true, &line[..]), (true, &floor[..1]), (false, &floor[..]), (false, &[[1.0, 1.0, 1.0], [1.0, 1.0, 1.0]][..])] {
            let a = auto(plane, pts);
            assert_eq!(a.axis, ConstraintAxis::Z, "{pts:?}");
            assert!(a.note.as_deref().is_some_and(|n| n.contains("unique")), "{a:?}");
        }
        // Resolving a kind keeps everything else.
        let (k, note) = ConstraintKind::Beam { axis: ConstraintAxis::Auto }.resolve(&line, tol);
        assert_eq!((k, note), (ConstraintKind::Beam { axis: ConstraintAxis::Y }, None));
        let body = ConstraintKind::Body { dofs: [true; 6] };
        assert_eq!(body.resolve(&line, tol), (body, None));
        assert_eq!(ConstraintKind::default_of(1).describe(), "Diaphragm, normal from the joints");
    }

    #[test]
    fn global_line_spring_in_local_axes() {
        // A member along global Y (local 1 = Y, 2 = Z, 3 = −X... any rotation):
        // R·diag(k)·Rᵀ keeps the trace and gives kY along local 1.
        let rot = [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]];
        let s = LineSpring::new([1.0, 2.0, 3.0], true);
        let k = s.local_matrix(&rot);
        assert_eq!(k[0][0], 2.0);
        assert_eq!(k[1][1], 3.0);
        assert_eq!(k[2][2], 1.0);
    }
}
