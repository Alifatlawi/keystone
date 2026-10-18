//! Area loads.

use crate::ids::{AreaId, JointPatternId, PatternId};
use serde::{Deserialize, Serialize};
use super::frame::LoadDirection;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AreaLoadKind {
    /// Uniform load per unit area. `Local3` acts normal to the area.
    Uniform { direction: LoadDirection, value: f64 },
    /// Uniform temperature change (membrane expansion).
    Temperature { delta: f64 },
    /// Load per unit area varying linearly in space: the plane through the
    /// three `points` with the load `values` there (RFEM "linear", by three
    /// nodes; the points need not lie on the area). Outside the triangle the
    /// plane is extended.
    Linear { direction: LoadDirection, points: [[f64; 3]; 3], values: [f64; 3] },
    /// Fluid or soil pressure γ·(level − Z) below the elevation `level`, zero
    /// above it (water in a tank, earth on a basement wall). `unit_weight`
    /// is γ (N/m³, times K₀ for soil); positive pressure acts along
    /// `direction` (normally `Local3`).
    Hydrostatic { direction: LoadDirection, level: f64, unit_weight: f64 },
    /// Temperature difference through the thickness: `delta` = T(+3 face)
    /// − T(−3 face). The free curvature α·ΔT/t about both in-plane axes
    /// (the hotter +3 face lengthens); a restrained plate gets the moments
    /// −D·(1 + ν)·α·ΔT/t (SAP2000 shell temperature gradient, RFEM
    /// surface temperature ΔT).
    TemperatureGradient { delta: f64 },
    /// An imposed strain in the area's local axes (SAP2000 shell strain
    /// loads, RFEM axial strain and precamber of surfaces): see
    /// [`ShellStrain`] for the components and their signs. A free plate
    /// deforms without forces; a restrained one gets the stresses of the
    /// opposite sign (σ = −E·ε/(1 − ν) under equal strains both ways).
    Strain { strain: ShellStrain, value: f64 },
    /// Load per unit area varying with the global Z coordinate along a
    /// piecewise linear profile: `points` are (Z, value) pairs from the top
    /// down (Z never increasing). Between two points the value is linear in
    /// Z; above the first point and below the last it keeps the end value.
    /// Two points at the same Z make a step (a point exactly at the step
    /// takes the lower part's value). Earth pressure on a basement wall: a
    /// kink at the water table and the surcharge starting at ground level.
    ZProfile { direction: LoadDirection, points: Vec<[f64; 2]> },
}

/// The value of a [`AreaLoadKind::ZProfile`] profile at height `z` (at a
/// step: the value just below it).
pub fn z_profile_value(points: &[[f64; 2]], z: f64) -> f64 {
    let Some(first) = points.first() else { return 0.0 };
    if z > first[0] {
        return first[1];
    }
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        if z > b[0] && z <= a[0] {
            return a[1] + (b[1] - a[1]) * (a[0] - z) / (a[0] - b[0]);
        }
    }
    points.last().map_or(0.0, |p| p[1])
}

/// The value of a profile just above height `z` (equal to
/// [`z_profile_value`] except at a step). The analysis takes it at the
/// corners of elements that lie above the corner, so a step at a mesh line
/// is loaded exactly.
pub fn z_profile_value_above(points: &[[f64; 2]], z: f64) -> f64 {
    let Some(first) = points.first() else { return 0.0 };
    if z >= first[0] {
        return first[1];
    }
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        if z >= b[0] && z < a[0] {
            return a[1] + (b[1] - a[1]) * (a[0] - z) / (a[0] - b[0]);
        }
    }
    points.last().map_or(0.0, |p| p[1])
}

/// True when the profile's heights are finite and never increase.
pub fn z_profile_is_valid(points: &[[f64; 2]]) -> bool {
    !points.is_empty() && points.iter().all(|p| p[0].is_finite() && p[1].is_finite()) && points.windows(2).all(|w| w[1][0] <= w[0][0])
}

/// The components of an imposed strain on an area (local axes 1, 2 in the
/// plane, 3 normal).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShellStrain {
    /// Membrane strain ε11 (positive lengthens along local 1).
    E11,
    /// Membrane strain ε22.
    E22,
    /// Membrane shear strain γ12 (engineering shear, the change of the right
    /// angle between local 1 and 2).
    G12,
    /// Curvature κ11 (1/m) with the sign of the curvature a positive M11
    /// causes (the +3 face lengthens along 1).
    K11,
    /// Curvature κ22 (1/m), likewise with M22.
    K22,
    /// Twist κ12 (1/m, engineering: the curvature a positive M12 causes).
    K12,
}

impl ShellStrain {
    pub const ALL: [ShellStrain; 6] = [Self::E11, Self::E22, Self::G12, Self::K11, Self::K22, Self::K12];

    /// Index in the vector [ε11, ε22, γ12, κ11, κ22, κ12].
    pub fn index(self) -> usize {
        match self {
            Self::E11 => 0,
            Self::E22 => 1,
            Self::G12 => 2,
            Self::K11 => 3,
            Self::K22 => 4,
            Self::K12 => 5,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::E11 => "Strain ε11",
            Self::E22 => "Strain ε22",
            Self::G12 => "Shear strain γ12",
            Self::K11 => "Curvature κ11",
            Self::K22 => "Curvature κ22",
            Self::K12 => "Twist κ12",
        }
    }

    /// Short symbol for tables and labels.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::E11 => "ε11",
            Self::E22 => "ε22",
            Self::G12 => "γ12",
            Self::K11 => "κ11",
            Self::K22 => "κ22",
            Self::K12 => "κ12",
        }
    }

    /// True for the curvatures (1/m); false for the dimensionless strains.
    pub fn is_curvature(self) -> bool {
        matches!(self, Self::K11 | Self::K22 | Self::K12)
    }
}

impl AreaLoadKind {
    /// Short name of the load type.
    pub fn type_label(&self) -> &'static str {
        match self {
            Self::Uniform { .. } => "Uniform",
            Self::Temperature { .. } => "Temperature",
            Self::Linear { .. } => "Linear",
            Self::Hydrostatic { .. } => "Hydrostatic",
            Self::ZProfile { .. } => "Profile in Z",
            Self::TemperatureGradient { .. } => "Temperature gradient",
            Self::Strain { strain, .. } => {
                if strain.is_curvature() {
                    "Curvature strain"
                } else {
                    "Membrane strain"
                }
            }
        }
    }

    /// True for the kinds a joint pattern can scale: uniform pressures,
    /// temperatures, temperature gradients and strains.
    pub fn takes_joint_pattern(&self) -> bool {
        matches!(self, Self::Uniform { .. } | Self::Temperature { .. } | Self::TemperatureGradient { .. } | Self::Strain { .. })
    }

    /// The direction of a force load (`None` for temperature).
    pub fn direction(&self) -> Option<LoadDirection> {
        match self {
            Self::Uniform { direction, .. } | Self::Linear { direction, .. } | Self::Hydrostatic { direction, .. } | Self::ZProfile { direction, .. } => {
                Some(*direction)
            }
            Self::Temperature { .. } | Self::TemperatureGradient { .. } | Self::Strain { .. } => None,
        }
    }

    /// Load per unit area at point `p` for the force kinds (`None` for
    /// temperature, or a linear load whose three points are in a line).
    pub fn value_at(&self, p: [f64; 3]) -> Option<f64> {
        match self {
            Self::Uniform { value, .. } => Some(*value),
            Self::Temperature { .. } | Self::TemperatureGradient { .. } | Self::Strain { .. } => None,
            Self::Linear { points, values, .. } => {
                let g = linear_gradient(points, values)?;
                let d = [p[0] - points[0][0], p[1] - points[0][1], p[2] - points[0][2]];
                Some(values[0] + g[0] * d[0] + g[1] * d[1] + g[2] * d[2])
            }
            Self::Hydrostatic { level, unit_weight, .. } => Some(unit_weight * (level - p[2]).max(0.0)),
            Self::ZProfile { points, .. } => Some(z_profile_value(points, p[2])),
        }
    }
}

/// Gradient (in the plane of the points) of the linear field through three
/// points with three values; `None` when the points are (nearly) collinear.
pub fn linear_gradient(points: &[[f64; 3]; 3], values: &[f64; 3]) -> Option<[f64; 3]> {
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (e1, e2) = (sub(points[1], points[0]), sub(points[2], points[0]));
    let (a11, a12, a22) = (dot(e1, e1), dot(e1, e2), dot(e2, e2));
    let det = a11 * a22 - a12 * a12;
    if !(det > 1e-12 * (a11 * a22).max(f64::MIN_POSITIVE)) {
        return None;
    }
    // g = a·e1 + b·e2 with g·e1 = v1 − v0, g·e2 = v2 − v0.
    let (r1, r2) = (values[1] - values[0], values[2] - values[0]);
    let a = (r1 * a22 - r2 * a12) / det;
    let b = (r2 * a11 - r1 * a12) / det;
    Some([a * e1[0] + b * e2[0], a * e1[1] + b * e2[1], a * e1[2] + b * e2[2]])
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AreaLoad {
    pub pattern: PatternId,
    pub area: AreaId,
    pub kind: AreaLoadKind,
    /// A force load in a global direction is per unit of the area projected
    /// on the plane normal to the load (snow per plan area of a pitched
    /// roof): the analysis applies value × |n·d| per true area. Ignored for
    /// local directions and temperature. Not written to files when unset.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub projected: bool,
    /// The value is a multiplier of this joint pattern's value at each
    /// point (pressure, temperature or strain "by joint pattern"; see
    /// [`crate::loads::JointPattern`]). Not written to files when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joint_pattern: Option<JointPatternId>,
    /// Directions X, Y, Z are the axes of this user coordinate system (a
    /// grid or coordinate system, by name); gravity and local directions
    /// are unchanged, and the points and levels of linear and hydrostatic
    /// loads stay global. Not written when global.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
}

impl AreaLoad {
    pub fn new(pattern: PatternId, area: AreaId, kind: AreaLoadKind) -> Self {
        Self { pattern, area, kind, projected: false, joint_pattern: None, system: None }
    }

    /// Factor from the stored intensity to the intensity per true area for
    /// a surface with unit normal `normal` (1 unless projected).
    pub fn intensity_factor(&self, normal: [f64; 3]) -> f64 {
        self.intensity_factor_in(normal, None)
    }

    /// [`AreaLoad::intensity_factor`] with `axes` the axes of the load's
    /// user system (`None`: global).
    pub fn intensity_factor_in(&self, normal: [f64; 3], axes: Option<&crate::model::Axes3>) -> f64 {
        match self.kind.direction() {
            Some(d) if self.projected => d.projected_area_factor_in(normal, axes),
            _ => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_and_hydrostatic_values() {
        let k = AreaLoadKind::Linear {
            direction: LoadDirection::Local3,
            points: [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [0.0, 0.0, 3.0]],
            values: [30.0, 30.0, 0.0],
        };
        // Varies with Z only: 30 at the bottom, 0 at Z = 3, extended above.
        assert!((k.value_at([2.0, 0.0, 1.5]).unwrap() - 15.0).abs() < 1e-12);
        assert!((k.value_at([9.0, 0.0, 6.0]).unwrap() + 30.0).abs() < 1e-12);
        let collinear = AreaLoadKind::Linear { direction: LoadDirection::Local3, points: [[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]], values: [1.0, 2.0, 3.0] };
        assert_eq!(collinear.value_at([0.0; 3]), None);
        let h = AreaLoadKind::Hydrostatic { direction: LoadDirection::Local3, level: 3.0, unit_weight: 10.0e3 };
        assert!((h.value_at([0.0, 0.0, 1.0]).unwrap() - 20.0e3).abs() < 1e-9);
        assert_eq!(h.value_at([0.0, 0.0, 4.0]), Some(0.0));
    }

    #[test]
    fn z_profile_values() {
        // Ground at 3 with a 10 kPa step, a kink at 2, the base at 0.
        let pts = vec![[3.0, 0.0], [3.0, 10.0], [2.0, 16.0], [0.0, 30.0]];
        assert!(z_profile_is_valid(&pts));
        let k = AreaLoadKind::ZProfile { direction: LoadDirection::Local3, points: pts.clone() };
        let at = |z: f64| k.value_at([5.0, -1.0, z]).unwrap();
        assert_eq!(at(4.0), 0.0, "above the ground");
        assert_eq!(at(3.0), 10.0, "the step takes the lower value");
        assert!((at(2.5) - 13.0).abs() < 1e-12);
        assert!((at(1.0) - 23.0).abs() < 1e-12);
        assert_eq!(at(-2.0), 30.0, "held below the last point");
        assert_eq!(k.type_label(), "Profile in Z");
        assert!(!z_profile_is_valid(&[[0.0, 1.0], [1.0, 2.0]]) && !z_profile_is_valid(&[]));
        assert_eq!(z_profile_value(&[], 1.0), 0.0);
        assert_eq!(z_profile_value_above(&pts, 3.0), 0.0, "just above the step");
        assert_eq!(z_profile_value_above(&pts, 2.0), 16.0, "a kink is continuous");
        for z in [-1.0, 0.0, 0.5, 2.5, 3.5] {
            assert_eq!(z_profile_value_above(&pts, z), z_profile_value(&pts, z), "z = {z}");
        }
    }
}
