//! Joint loads and imposed joint displacements.

use crate::ids::{JointId, PatternId};
use crate::model::Joint;
use super::load_area::GeneratedBy;
use serde::{Deserialize, Serialize};

/// Forces and moments on a joint: [Fx, Fy, Fz, Mx, My, Mz] in global axes,
/// or [F1, F2, F3, M1, M2, M3] in the joint's local axes when `local` is set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointLoad {
    pub pattern: PatternId,
    pub joint: JointId,
    pub values: [f64; 6],
    /// Set on loads a generator wrote (floor load areas: the load of an
    /// edge without a frame); regenerating replaces them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated: Option<GeneratedBy>,
    /// The values are in the joint's local axes (Assign › Joint local
    /// axes…); a joint without local axes uses the global ones. Not written
    /// to files when unset.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub local: bool,
}

impl JointLoad {
    pub fn new(pattern: PatternId, joint: JointId, values: [f64; 6]) -> Self {
        Self { pattern, joint, values, generated: None, local: false }
    }

    /// The load in global axes at `joint`.
    pub fn global_values(&self, joint: &Joint) -> [f64; 6] {
        match joint.rotation().filter(|_| self.local) {
            Some(r) => to_global(&r, &self.values),
            None => self.values,
        }
    }
}

/// A 6-vector [force; moment] from the axes with rows `r` (local axes in
/// global coordinates) to global: v_g = rᵀ·v_l.
pub fn to_global(r: &[[f64; 3]; 3], v: &[f64; 6]) -> [f64; 6] {
    let mut out = [0.0; 6];
    for base in [0, 3] {
        for g in 0..3 {
            out[base + g] = (0..3).map(|l| r[l][g] * v[base + l]).sum();
        }
    }
    out
}

/// Imposed displacement of a restrained joint (support settlement): global
/// axes, or the joint's local axes when it has them (like its restraints).
/// Only the DOFs the joint is restrained in take part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointDisplacement {
    pub pattern: PatternId,
    pub joint: JointId,
    pub values: [f64; 6],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_joint_load_to_global() {
        let mut j = Joint::new("1", [0.0; 3]);
        // Local axes turned 30° about Z.
        j.local_axes = Some([30.0, 0.0, 0.0]);
        let mut l = JointLoad::new(PatternId(0), JointId(0), [10.0, 0.0, 0.0, 0.0, 0.0, 4.0]);
        assert_eq!(l.global_values(&j), l.values);
        l.local = true;
        let g = l.global_values(&j);
        let (s, c) = 30f64.to_radians().sin_cos();
        assert!((g[0] - 10.0 * c).abs() < 1e-12 && (g[1] - 10.0 * s).abs() < 1e-12 && g[2].abs() < 1e-12, "{g:?}");
        assert!((g[5] - 4.0).abs() < 1e-12);
    }
}
