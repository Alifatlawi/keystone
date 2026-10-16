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

/// A global axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
pub enum ConstraintAxis {
    X,
    Y,
    #[default]
    Z,
}

impl ConstraintAxis {
    pub const ALL: [ConstraintAxis; 3] = [ConstraintAxis::X, ConstraintAxis::Y, ConstraintAxis::Z];

    /// 0, 1 or 2.
    pub fn index(self) -> usize {
        match self {
            ConstraintAxis::X => 0,
            ConstraintAxis::Y => 1,
            ConstraintAxis::Z => 2,
        }
    }

    pub fn label(self) -> &'static str {
        ["X", "Y", "Z"][self.index()]
    }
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

    /// The default constraint of kind `index` (all DOFs, axis Z, a 1 mm weld).
    pub fn default_of(index: usize) -> Self {
        let all = [true; 6];
        match index {
            0 => Self::Body { dofs: all },
            1 => Self::Diaphragm { axis: ConstraintAxis::Z },
            2 => Self::Plate { axis: ConstraintAxis::Z },
            3 => Self::Rod { axis: ConstraintAxis::X },
            4 => Self::Beam { axis: ConstraintAxis::X },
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
/// three directions, the frame's local 1, 2, 3 axes or global X, Y, Z. It
/// acts along the frame's flexible length (not on rigid end zones), on its
/// centroid line.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct LineSpring {
    /// [k1, k2, k3] (local) or [kX, kY, kZ] (global), N/m per m.
    pub stiffness: [f64; 3],
    /// Directions are global X, Y, Z instead of local 1, 2, 3.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub global: bool,
}

impl LineSpring {
    pub fn is_zero(&self) -> bool {
        self.stiffness.iter().all(|&k| k == 0.0)
    }

    pub fn problem(&self) -> Option<String> {
        (!self.stiffness.iter().all(|&k| k >= 0.0 && k.is_finite())).then(|| "line spring stiffness must be zero or positive".into())
    }

    /// The 3×3 stiffness per unit length in the frame's local axes, given the
    /// frame's rotation (rows: local axes in global components).
    pub fn local_matrix(&self, rot: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
        if !self.global {
            let k = self.stiffness;
            return [[k[0], 0.0, 0.0], [0.0, k[1], 0.0], [0.0, 0.0, k[2]]];
        }
        // R·diag(k)·Rᵀ
        std::array::from_fn(|a| std::array::from_fn(|b| (0..3).map(|g| rot[a][g] * self.stiffness[g] * rot[b][g]).sum()))
    }

    pub fn describe(&self) -> String {
        let names = if self.global { ["X", "Y", "Z"] } else { ["1", "2", "3"] };
        let parts: Vec<String> = (0..3).filter(|&k| self.stiffness[k] != 0.0).map(|k| format!("k{} {:.4e}", names[k], self.stiffness[k])).collect();
        parts.join(", ")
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
    fn global_line_spring_in_local_axes() {
        // A member along global Y (local 1 = Y, 2 = Z, 3 = −X... any rotation):
        // R·diag(k)·Rᵀ keeps the trace and gives kY along local 1.
        let rot = [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]];
        let s = LineSpring { stiffness: [1.0, 2.0, 3.0], global: true };
        let k = s.local_matrix(&rot);
        assert_eq!(k[0][0], 2.0);
        assert_eq!(k[1][1], 3.0);
        assert_eq!(k[2][2], 1.0);
    }
}
