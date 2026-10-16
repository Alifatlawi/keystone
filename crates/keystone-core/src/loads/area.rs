//! Area loads.

use crate::ids::{PatternId, AreaId};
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
}

impl AreaLoadKind {
    /// Short name of the load type.
    pub fn type_label(&self) -> &'static str {
        match self {
            Self::Uniform { .. } => "Uniform",
            Self::Temperature { .. } => "Temperature",
            Self::Linear { .. } => "Linear",
            Self::Hydrostatic { .. } => "Hydrostatic",
        }
    }

    /// The direction of a force load (`None` for temperature).
    pub fn direction(&self) -> Option<LoadDirection> {
        match self {
            Self::Uniform { direction, .. } | Self::Linear { direction, .. } | Self::Hydrostatic { direction, .. } => Some(*direction),
            Self::Temperature { .. } => None,
        }
    }

    /// Load per unit area at point `p` for the force kinds (`None` for
    /// temperature, or a linear load whose three points are in a line).
    pub fn value_at(&self, p: [f64; 3]) -> Option<f64> {
        match self {
            Self::Uniform { value, .. } => Some(*value),
            Self::Temperature { .. } => None,
            Self::Linear { points, values, .. } => {
                let g = linear_gradient(points, values)?;
                let d = [p[0] - points[0][0], p[1] - points[0][1], p[2] - points[0][2]];
                Some(values[0] + g[0] * d[0] + g[1] * d[1] + g[2] * d[2])
            }
            Self::Hydrostatic { level, unit_weight, .. } => Some(unit_weight * (level - p[2]).max(0.0)),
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
}

impl AreaLoad {
    pub fn new(pattern: PatternId, area: AreaId, kind: AreaLoadKind) -> Self {
        Self { pattern, area, kind, projected: false }
    }

    /// Factor from the stored intensity to the intensity per true area for
    /// a surface with unit normal `normal` (1 unless projected).
    pub fn intensity_factor(&self, normal: [f64; 3]) -> f64 {
        match self.kind.direction() {
            Some(d) if self.projected => d.projected_area_factor(normal),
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
}
