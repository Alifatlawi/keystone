//! User coordinate systems (RFEM 6 "coordinate systems", SAP2000
//! "coordinate systems/grids").
//!
//! A [`CoordSystem`] is a named origin with three rotation angles, applied
//! as in SAP2000's 3-D orientation: about Z (initially global Z), then about
//! the turned Y′, then about the turned X″, each positive by the right-hand
//! rule about its axis. Every grid system ([`super::GridDef`]) is also a
//! coordinate system with its own origin and orientation.
//!
//! Loads can be entered in a user system ([`crate::loads::JointLoad::system`],
//! `FrameLoad::system`, `AreaLoad::system`, `FreeLoad::system`): their X, Y and
//! Z directions (and joint load components) are the system's axes; gravity
//! stays global −Z and local directions stay the object's. The system is
//! stored by name; [`Model::rename_load_system`] follows renames and
//! [`Model::load_system_users`] tells whether a system may be deleted.

use serde::{Deserialize, Serialize};

/// Three unit axes (rows) in global coordinates.
pub type Axes3 = [[f64; 3]; 3];

/// The global axes.
pub const IDENTITY_AXES: Axes3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// A named user coordinate system: origin and orientation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoordSystem {
    pub name: String,
    /// Origin in global coordinates, m.
    #[serde(default)]
    pub origin: [f64; 3],
    /// Rotations in degrees: about Z, then about the turned Y′, then about
    /// the turned X″ (right-hand rule each).
    #[serde(default)]
    pub angles: [f64; 3],
    /// A note shown in the list and tables. Not written when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
}

impl CoordSystem {
    pub fn new(name: impl Into<String>, origin: [f64; 3], angles: [f64; 3]) -> Self {
        Self { name: name.into(), origin, angles, comment: String::new() }
    }

    /// The system's origin and axes.
    pub fn user_axes(&self) -> UserAxes {
        UserAxes { origin: self.origin, axes: system_rotation(self.angles) }
    }

    /// The system as a grid system without lines (an inclined one when it
    /// turns about more than Z): for the cursor position and typed points.
    pub fn as_grid(&self) -> super::GridDef {
        let mut d = super::GridDef::cartesian(self.name.clone(), &[], &[], &[]);
        d.origin = self.origin;
        d.rotation = self.angles[0];
        d.tilt = [self.angles[1], self.angles[2]];
        d
    }

    /// Checks the inputs (a name, finite numbers).
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("A coordinate system needs a name".into());
        }
        if !self.origin.iter().chain(self.angles.iter()).all(|v| v.is_finite()) {
            return Err(format!("{}: the origin and the angles must be numbers", self.name));
        }
        Ok(())
    }
}

fn scale(v: [f64; 3], s: f64) -> [f64; 3] {
    v.map(|c| c * s)
}

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// The axes (rows X′, Y′, Z′ in global coordinates) of a system turned by
/// `angles` (degrees): about Z, then the turned Y′, then the turned X″,
/// right-hand rule each (R = Rz·Ry·Rx; the rows are R's columns).
pub fn system_rotation(angles: [f64; 3]) -> Axes3 {
    let (sa, ca) = angles[0].to_radians().sin_cos();
    let (sb, cb) = angles[1].to_radians().sin_cos();
    let (sc, cc) = angles[2].to_radians().sin_cos();
    // About Z by the first angle.
    let e1 = [ca, sa, 0.0];
    let e2 = [-sa, ca, 0.0];
    let e3 = [0.0, 0.0, 1.0];
    // About the turned Y′: X′ turns away from Z (right-hand rule about Y′).
    let (e1, e3) = (add(scale(e1, cb), scale(e3, -sb)), add(scale(e3, cb), scale(e1, sb)));
    // About the turned X″: Y″ turns towards Z.
    let (e2, e3) = (add(scale(e2, cc), scale(e3, sc)), add(scale(e3, cc), scale(e2, -sc)));
    [e1, e2, e3]
}

/// An origin and three orthonormal axes (rows) in global coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UserAxes {
    pub origin: [f64; 3],
    pub axes: Axes3,
}

impl UserAxes {
    pub const GLOBAL: UserAxes = UserAxes { origin: [0.0; 3], axes: IDENTITY_AXES };

    /// Global components of a vector given along the axes.
    pub fn vector_to_global(&self, v: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|g| (0..3).map(|k| self.axes[k][g] * v[k]).sum())
    }

    /// Components along the axes of a global vector.
    pub fn vector_to_local(&self, v: [f64; 3]) -> [f64; 3] {
        self.axes.map(|a| a[0] * v[0] + a[1] * v[1] + a[2] * v[2])
    }

    /// Global point of coordinates `l` in the system.
    pub fn point_to_global(&self, l: [f64; 3]) -> [f64; 3] {
        add(self.origin, self.vector_to_global(l))
    }

    /// Coordinates in the system of global point `p`.
    pub fn point_to_local(&self, p: [f64; 3]) -> [f64; 3] {
        self.vector_to_local([p[0] - self.origin[0], p[1] - self.origin[1], p[2] - self.origin[2]])
    }

    /// True when the axes are the global ones (the origin may differ).
    pub fn is_global_orientation(&self) -> bool {
        self.axes == IDENTITY_AXES
    }
}

/// The ways a load's coordinate system is named in tables and windows.
pub fn system_label(system: Option<&str>) -> &str {
    system.unwrap_or(super::GLOBAL_GRID)
}

impl super::Model {
    /// The axes of the user system a load names (`None`: global, also for a
    /// name that no longer exists, which the model check reports).
    pub fn load_axes(&self, system: Option<&str>) -> Option<UserAxes> {
        let name = system?;
        if name == super::GLOBAL_GRID {
            return None;
        }
        self.grid.user_axes(name)
    }

    /// The systems the loads name that do not exist, with how many loads
    /// name each.
    pub fn missing_load_systems(&self) -> Vec<(String, usize)> {
        let mut out: Vec<(String, usize)> = Vec::new();
        for name in self.load_system_names_used() {
            if name != super::GLOBAL_GRID && self.grid.user_axes(name).is_none() {
                match out.iter_mut().find(|(n, _)| n == name) {
                    Some((_, k)) => *k += 1,
                    None => out.push((name.to_string(), 1)),
                }
            }
        }
        out
    }

    fn load_system_names_used(&self) -> impl Iterator<Item = &str> {
        self.joint_loads
            .iter()
            .filter_map(|l| l.system.as_deref())
            .chain(self.frame_loads.iter().filter_map(|l| l.system.as_deref()))
            .chain(self.area_loads.iter().filter_map(|l| l.system.as_deref()))
            .chain(self.free_loads.iter().filter_map(|l| l.system.as_deref()))
    }

    /// How many loads are entered in system `name`.
    pub fn load_system_users(&self, name: &str) -> usize {
        self.load_system_names_used().filter(|n| *n == name).count()
    }

    /// Renames system `old` to `new` in every load that names it; returns
    /// how many loads changed.
    pub fn rename_load_system(&mut self, old: &str, new: &str) -> usize {
        if old == new {
            return 0;
        }
        let mut n = 0;
        let mut fix = |s: &mut Option<String>| {
            if s.as_deref() == Some(old) {
                *s = Some(new.to_string());
                n += 1;
            }
        };
        for l in self.joint_loads.iter_mut() {
            fix(&mut l.system);
        }
        for l in self.frame_loads.iter_mut() {
            fix(&mut l.system);
        }
        for l in self.area_loads.iter_mut() {
            fix(&mut l.system);
        }
        for l in self.free_loads.iter_mut() {
            fix(&mut l.system);
        }
        n
    }

    /// A joint load in global axes: its joint's local axes, its user
    /// system, or global.
    pub fn joint_load_values(&self, l: &crate::loads::JointLoad) -> [f64; 6] {
        match self.joints.get(l.joint) {
            Some(j) => l.global_values_in(j, self.load_axes(l.system.as_deref()).as_ref()),
            None => l.values,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-12)
    }

    #[test]
    fn rotation_order_and_signs() {
        assert_eq!(system_rotation([0.0; 3]), IDENTITY_AXES);
        // 90° about Z: X′ along +Y.
        let r = system_rotation([90.0, 0.0, 0.0]);
        assert!(close(r[0], [0.0, 1.0, 0.0]) && close(r[1], [-1.0, 0.0, 0.0]));
        // 90° about Y (right-hand): X′ along −Z, Z′ along +X.
        let r = system_rotation([0.0, 90.0, 0.0]);
        assert!(close(r[0], [0.0, 0.0, -1.0]) && close(r[2], [1.0, 0.0, 0.0]));
        // 90° about X: Y′ along +Z, Z′ along −Y.
        let r = system_rotation([0.0, 0.0, 90.0]);
        assert!(close(r[1], [0.0, 0.0, 1.0]) && close(r[2], [0.0, -1.0, 0.0]));
        // 30° about Z then 20° about the turned X″, by hand:
        // X′ = (cos 30, sin 30, 0); Y′ = cos 20·(−sin 30, cos 30, 0) + sin 20·Z;
        // Z′ = cos 20·Z − sin 20·(−sin 30, cos 30, 0).
        let r = system_rotation([30.0, 0.0, 20.0]);
        let (s30, c30) = 30f64.to_radians().sin_cos();
        let (s20, c20) = 20f64.to_radians().sin_cos();
        assert!(close(r[0], [c30, s30, 0.0]));
        assert!(close(r[1], [-s30 * c20, c30 * c20, s20]));
        assert!(close(r[2], [s30 * s20, -c30 * s20, c20]));
        // Orthonormal and right-handed for any angles.
        let r = system_rotation([23.0, -41.0, 77.0]);
        let c = [r[0][1] * r[1][2] - r[0][2] * r[1][1], r[0][2] * r[1][0] - r[0][0] * r[1][2], r[0][0] * r[1][1] - r[0][1] * r[1][0]];
        assert!(close(c, r[2]));
    }

    #[test]
    fn points_and_vectors() {
        let s = CoordSystem::new("U", [1.0, 2.0, 3.0], [90.0, 0.0, 0.0]).user_axes();
        assert!(close(s.point_to_global([1.0, 0.0, 0.0]), [1.0, 3.0, 3.0]));
        assert!(close(s.point_to_local([1.0, 3.0, 3.0]), [1.0, 0.0, 0.0]));
        assert!(close(s.vector_to_global([0.0, 2.0, 0.0]), [-2.0, 0.0, 0.0]));
        assert!(close(s.vector_to_local([-2.0, 0.0, 0.0]), [0.0, 2.0, 0.0]));
    }
}
