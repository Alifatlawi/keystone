//! Result lines (RFEM "result sections"): a line drawn on or across areas
//! along which a shell result is shown as a diagram, with its integral.
//!
//! The line runs from `start` to `end`; the plane through it and the
//! projection axis (Z for a line drawn in plan) cuts the areas, and the
//! result is read along each intersection between the end points (measured
//! across the projection axis). The diagrams are computed from the results
//! in `keystone_solver::post::result_lines`; the line changes nothing in the
//! analysis.
//!
//! On each crossed area the line has a direction t (from `start` towards
//! `end`) and a normal n in the area's plane: n = t × local 3, to the right
//! of the line seen from the area's top side. The section quantities are
//! those on the section with normal n: the normal force n·N·n, the bending
//! moment n·M·n (about the line), the twisting moment t·M·n and the shear
//! V·n, each per unit length; their integral along the line is the resultant
//! force or moment the section carries (for a line across a one-way slab at
//! midspan, ∫ mn ds = q·b·L²/8).

use crate::ids::*;
use serde::{Deserialize, Serialize};

/// Global axis the line is projected along.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ProjectionAxis {
    X,
    Y,
    #[default]
    Z,
}

impl ProjectionAxis {
    pub const ALL: [Self; 3] = [Self::X, Self::Y, Self::Z];

    pub fn vector(self) -> [f64; 3] {
        match self {
            Self::X => [1.0, 0.0, 0.0],
            Self::Y => [0.0, 1.0, 0.0],
            Self::Z => [0.0, 0.0, 1.0],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
        }
    }
}

/// The result a line shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LineQuantity {
    /// Membrane forces in the area's local axes (per unit length).
    F11,
    F22,
    F12,
    /// Moments in the area's local axes (per unit length).
    M11,
    M22,
    M12,
    /// Transverse shears in the area's local axes (per unit length).
    V13,
    V23,
    /// Normal force on the section, n·N·n.
    Nn,
    /// Bending moment on the section (about the line), n·M·n.
    #[default]
    Mn,
    /// Twisting moment on the section, t·M·n.
    Mnt,
    /// Transverse shear on the section, V·n.
    Vn,
    /// Global displacements.
    Ux,
    Uy,
    Uz,
}

/// What a quantity measures (for units).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineQuantityKind {
    /// Force per unit length (its integral is a force).
    ForcePerLength,
    /// Moment per unit length (its integral is a moment).
    MomentPerLength,
    /// Displacement (its integral is length²; the mean is shown instead).
    Displacement,
}

impl LineQuantity {
    pub const ALL: [Self; 15] = [
        Self::Mn,
        Self::Mnt,
        Self::Vn,
        Self::Nn,
        Self::M11,
        Self::M22,
        Self::M12,
        Self::V13,
        Self::V23,
        Self::F11,
        Self::F22,
        Self::F12,
        Self::Ux,
        Self::Uy,
        Self::Uz,
    ];

    /// Short name as in the tables (SAP-style local names).
    pub fn label(self) -> &'static str {
        match self {
            Self::F11 => "F11",
            Self::F22 => "F22",
            Self::F12 => "F12",
            Self::M11 => "M11",
            Self::M22 => "M22",
            Self::M12 => "M12",
            Self::V13 => "V13",
            Self::V23 => "V23",
            Self::Nn => "Nn",
            Self::Mn => "Mn",
            Self::Mnt => "Mnt",
            Self::Vn => "Vn",
            Self::Ux => "UX",
            Self::Uy => "UY",
            Self::Uz => "UZ",
        }
    }

    /// Longer description for lists.
    pub fn describe(self) -> &'static str {
        match self {
            Self::Nn => "Nn: normal force on the section",
            Self::Mn => "Mn: bending moment on the section",
            Self::Mnt => "Mnt: twisting moment on the section",
            Self::Vn => "Vn: shear force on the section",
            Self::F11 => "F11: membrane force, local 1",
            Self::F22 => "F22: membrane force, local 2",
            Self::F12 => "F12: membrane shear",
            Self::M11 => "M11: moment, local 1",
            Self::M22 => "M22: moment, local 2",
            Self::M12 => "M12: twisting moment",
            Self::V13 => "V13: transverse shear, local 1",
            Self::V23 => "V23: transverse shear, local 2",
            Self::Ux => "UX: displacement X",
            Self::Uy => "UY: displacement Y",
            Self::Uz => "UZ: displacement Z",
        }
    }

    pub fn kind(self) -> LineQuantityKind {
        match self {
            Self::F11 | Self::F22 | Self::F12 | Self::V13 | Self::V23 | Self::Nn | Self::Vn => LineQuantityKind::ForcePerLength,
            Self::M11 | Self::M22 | Self::M12 | Self::Mn | Self::Mnt => LineQuantityKind::MomentPerLength,
            Self::Ux | Self::Uy | Self::Uz => LineQuantityKind::Displacement,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResultLine {
    pub name: String,
    pub start: [f64; 3],
    pub end: [f64; 3],
    /// The plane through the line along this axis cuts the areas.
    #[serde(default)]
    pub projection: ProjectionAxis,
    /// Only these areas (empty: every area the plane crosses).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub areas: Vec<AreaId>,
    #[serde(default)]
    pub quantity: LineQuantity,
}

impl Named for ResultLine {
    fn name(&self) -> &str {
        &self.name
    }
}

impl ResultLine {
    /// A line from `start` to `end` projected along `projection`, showing Mn
    /// on every area it crosses.
    pub fn new(name: impl Into<String>, start: [f64; 3], end: [f64; 3], projection: ProjectionAxis) -> Self {
        Self { name: name.into(), start, end, projection, areas: Vec::new(), quantity: LineQuantity::default() }
    }

    /// Length of the line across the projection axis (m).
    pub fn length(&self) -> f64 {
        let a = self.projection.vector();
        let d: [f64; 3] = std::array::from_fn(|k| self.end[k] - self.start[k]);
        let along = d[0] * a[0] + d[1] * a[1] + d[2] * a[2];
        let p: [f64; 3] = std::array::from_fn(|k| d[k] - along * a[k]);
        (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates;

    #[test]
    fn result_lines_round_trip() {
        let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
        let plain = serde_json::to_string(&m).unwrap();
        assert!(!plain.contains("result_lines") && !plain.contains("storey_stiffness"));
        let mut l = ResultLine::new("RL1", [0.0, 1.0, 3.5], [6.0, 1.0, 3.5], ProjectionAxis::Z);
        assert!((l.length() - 6.0).abs() < 1e-12);
        l.quantity = LineQuantity::M22;
        m.result_lines.insert(l);
        m.storey_stiffness = crate::model::storeys::StoreyStiffnessBasis::CentreOfMassDrift;
        let text = serde_json::to_string(&m).unwrap();
        assert!(text.contains("result_lines") && text.contains("CentreOfMassDrift"));
        let back: crate::Model = serde_json::from_str(&text).unwrap();
        assert_eq!(back, m);
        // Inclined in the projection direction: the length across it.
        let tilted = ResultLine::new("T", [0.0, 0.0, 0.0], [3.0, 4.0, 2.0], ProjectionAxis::Z);
        assert!((tilted.length() - 5.0).abs() < 1e-12);
    }
}
