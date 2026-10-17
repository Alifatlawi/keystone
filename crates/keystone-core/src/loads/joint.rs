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
    /// The values are components along the axes of this user coordinate
    /// system (a grid or coordinate system, by name; see
    /// [`crate::model::coord_system`]); ignored when `local` is set. Not
    /// written to files when global.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
}

impl JointLoad {
    pub fn new(pattern: PatternId, joint: JointId, values: [f64; 6]) -> Self {
        Self { pattern, joint, values, generated: None, local: false, system: None }
    }

    /// The load in global axes at `joint` when it is global or in the
    /// joint's local axes (see [`crate::Model::joint_load_values`] for
    /// loads in a user system).
    pub fn global_values(&self, joint: &Joint) -> [f64; 6] {
        self.global_values_in(joint, None)
    }

    /// The load in global axes at `joint`, with `system` the axes of its
    /// user coordinate system (`None`: global).
    pub fn global_values_in(&self, joint: &Joint, system: Option<&crate::model::UserAxes>) -> [f64; 6] {
        if self.local {
            return match joint.rotation() {
                Some(r) => to_global(&r, &self.values),
                None => self.values,
            };
        }
        match system {
            Some(s) => to_global(&s.axes, &self.values),
            None => self.values,
        }
    }

    /// The name of the axes the values are given in: "Joint local", the
    /// user system or "Global".
    pub fn axes_label(&self) -> &str {
        if self.local { "Joint local" } else { crate::model::system_label(self.system.as_deref()) }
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

    #[test]
    fn joint_load_in_a_user_system() {
        // P = 10 kN along X′ and a moment 4 kN·m about Z′ of a system turned
        // 30° about Z and 20° about X″: global components by hand.
        let j = Joint::new("1", [0.0; 3]);
        let mut l = JointLoad::new(PatternId(0), JointId(0), [10.0, 0.0, 0.0, 0.0, 0.0, 4.0]);
        l.system = Some("S".into());
        let s = crate::model::CoordSystem::new("S", [5.0, 0.0, 0.0], [30.0, 0.0, 20.0]).user_axes();
        let g = l.global_values_in(&j, Some(&s));
        let (s30, c30) = 30f64.to_radians().sin_cos();
        let (s20, c20) = 20f64.to_radians().sin_cos();
        let want = [10.0 * c30, 10.0 * s30, 0.0, 4.0 * s30 * s20, -4.0 * c30 * s20, 4.0 * c20];
        for k in 0..6 {
            assert!((g[k] - want[k]).abs() < 1e-12, "{g:?} vs {want:?}");
        }
        // Joint local axes win over a system.
        l.local = true;
        assert_eq!(l.global_values_in(&j, Some(&s)), l.values);
    }
}
