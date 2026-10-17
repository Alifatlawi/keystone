//! Joints, restraints and rigid diaphragms.

use crate::ids::*;
use serde::{Deserialize, Serialize};

/// Upper limit on the number of steps of a time history case.
pub const MAX_TIME_STEPS: usize = 1_000_000;

pub const DOF_LABELS: [&str; 6] = ["UX", "UY", "UZ", "RX", "RY", "RZ"];

pub mod restraint {
    pub const FREE: [bool; 6] = [false; 6];
    pub const FIXED: [bool; 6] = [true; 6];
    pub const PINNED: [bool; 6] = [true, true, true, false, false, false];
    pub const ROLLER_Z: [bool; 6] = [false, false, true, false, false, false];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub name: String,
    pub position: [f64; 3],
    #[serde(default)]
    pub restraint: [bool; 6],
    /// Grounded spring stiffness per global DOF (N/m, N·m/rad).
    #[serde(default)]
    pub spring: [f64; 6],
    /// Additional lumped mass per global DOF (kg, kg·m²).
    #[serde(default)]
    pub mass: [f64; 6],
    /// Rigid floor diaphragm this joint belongs to.
    #[serde(default)]
    pub diaphragm: Option<DiaphragmId>,
    /// Joint local axes as angles [A, B, C] in degrees (see
    /// [`super::axes::joint_rotation`]); restraints and springs then act in
    /// these axes (an inclined support). Not written to files when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_axes: Option<[f64; 3]>,
    /// Joint constraints this joint belongs to (see
    /// [`super::constraints`]). Not written to files when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<ConstraintId>,
    /// The named support type the restraints, springs and local axes came
    /// from (see [`crate::properties::supports`]); `restraint`, `spring` and
    /// `local_axes` are what the analysis uses. Not written when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<SupportTypeId>,
}

impl Named for Joint {
    fn name(&self) -> &str {
        &self.name
    }
}

impl Joint {
    pub fn new(name: impl Into<String>, position: [f64; 3]) -> Self {
        Self {
            name: name.into(),
            position,
            restraint: [false; 6],
            spring: [0.0; 6],
            mass: [0.0; 6],
            diaphragm: None,
            local_axes: None,
            constraints: Vec::new(),
            support: None,
        }
    }

    /// Rows are the joint's local axes 1, 2, 3 in global coordinates; `None`
    /// when the joint has no local axes or all its angles are zero (then
    /// restraints and springs are global).
    pub fn rotation(&self) -> Option<[[f64; 3]; 3]> {
        self.local_axes.filter(|a| a.iter().any(|&v| v != 0.0)).map(super::axes::joint_rotation)
    }

    /// Forces and moments `v` (global X, Y, Z components) in this joint's
    /// local axes 1, 2, 3 (`R·F`, `R·M` with the rows of [`Joint::rotation`]);
    /// unchanged without local axes. SAP2000 reports reactions F1–M3 in the
    /// joint local system (CSI API, JointReact); Keystone reports them in
    /// global axes unless asked.
    pub fn to_local6(&self, v: &[f64; 6]) -> [f64; 6] {
        let Some(r) = self.rotation() else { return *v };
        let rot = |a: [f64; 3]| std::array::from_fn::<f64, 3, _>(|k| r[k][0] * a[0] + r[k][1] * a[1] + r[k][2] * a[2]);
        let (f, m) = (rot([v[0], v[1], v[2]]), rot([v[3], v[4], v[5]]));
        [f[0], f[1], f[2], m[0], m[1], m[2]]
    }

    pub fn is_supported(&self) -> bool {
        self.restraint.iter().any(|&r| r) || self.spring.iter().any(|&k| k > 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A = 30° about 3: local 1 = (cos 30°, sin 30°, 0), local 2 =
    /// (−sin 30°, cos 30°, 0), local 3 = Z. F = (10, 0, 5), M = (0, 4, 2)
    /// by hand: F1 = 10 cos 30°, F2 = −10 sin 30°, F3 = 5; M1 = 4 sin 30°,
    /// M2 = 4 cos 30°, M3 = 2.
    #[test]
    fn forces_in_joint_local_axes_by_hand() {
        let mut j = Joint::new("1", [0.0; 3]);
        let v = [10.0, 0.0, 5.0, 0.0, 4.0, 2.0];
        assert_eq!(j.to_local6(&v), v, "no local axes: global");
        j.local_axes = Some([30.0, 0.0, 0.0]);
        let (s, c) = 30f64.to_radians().sin_cos();
        let want = [10.0 * c, -10.0 * s, 5.0, 4.0 * s, 4.0 * c, 2.0];
        let got = j.to_local6(&v);
        for k in 0..6 {
            assert!((got[k] - want[k]).abs() < 1e-12, "{k}: {got:?} vs {want:?}");
        }
    }
}

/// A rigid in-plane (XY) diaphragm. Joints opt in through `Joint::diaphragm`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Diaphragm {
    pub name: String,
}

impl Named for Diaphragm {
    fn name(&self) -> &str {
        &self.name
    }
}
