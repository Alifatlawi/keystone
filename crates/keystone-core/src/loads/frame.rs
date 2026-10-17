//! Load directions and frame loads.
//!
//! Positions along a frame are fractions of its length (0 = joint i, 1 =
//! joint j) unless the load is marked [`FrameLoad::absolute`]; then they are
//! lengths from joint i (m) and stay where they are when the frame's length
//! changes (SAP2000 "absolute distance from end-I", RFEM "absolute" input).
//! [`FrameLoad::relative_kind`] gives the fractions either way, and every
//! consumer that needs positions (the analysis, the drawing, the review) goes
//! through it.

use crate::ids::{FrameId, JointPatternId, PatternId};
use super::load_area::GeneratedBy;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoadDirection {
    Local1,
    Local2,
    Local3,
    GlobalX,
    GlobalY,
    GlobalZ,
    /// Global -Z; a positive value acts downward.
    Gravity,
}

impl LoadDirection {
    pub const ALL: [LoadDirection; 7] = [
        Self::Gravity,
        Self::GlobalX,
        Self::GlobalY,
        Self::GlobalZ,
        Self::Local1,
        Self::Local2,
        Self::Local3,
    ];

    /// Axes a concentrated moment can turn about (gravity is not an axis).
    pub const MOMENT_AXES: [LoadDirection; 6] = [Self::Local1, Self::Local2, Self::Local3, Self::GlobalX, Self::GlobalY, Self::GlobalZ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Local1 => "Local 1",
            Self::Local2 => "Local 2",
            Self::Local3 => "Local 3",
            Self::GlobalX => "Global X",
            Self::GlobalY => "Global Y",
            Self::GlobalZ => "Global Z",
            Self::Gravity => "Gravity",
        }
    }

    /// True for the global directions (and gravity): those a load can be
    /// given per projected length or area for.
    pub fn is_global(self) -> bool {
        matches!(self, Self::GlobalX | Self::GlobalY | Self::GlobalZ | Self::Gravity)
    }

    /// The unit vector of a global direction (`None` for local ones).
    pub fn global_vector(self) -> Option<[f64; 3]> {
        match self {
            Self::GlobalX => Some([1.0, 0.0, 0.0]),
            Self::GlobalY => Some([0.0, 1.0, 0.0]),
            Self::GlobalZ => Some([0.0, 0.0, 1.0]),
            Self::Gravity => Some([0.0, 0.0, -1.0]),
            _ => None,
        }
    }

    /// The unit vector of a global direction when X, Y and Z are the axes
    /// of a user system (`None`: global); gravity is always global −Z.
    /// `None` for local directions.
    pub fn vector_in(self, axes: Option<&crate::model::Axes3>) -> Option<[f64; 3]> {
        match (self, axes) {
            (Self::GlobalX, Some(a)) => Some(a[0]),
            (Self::GlobalY, Some(a)) => Some(a[1]),
            (Self::GlobalZ, Some(a)) => Some(a[2]),
            _ => self.global_vector(),
        }
    }

    /// The name of the direction in a user system: "X (Wing)"; gravity
    /// and local directions as [`LoadDirection::label`].
    pub fn label_in(self, system: Option<&str>) -> String {
        match (self, system) {
            (Self::GlobalX | Self::GlobalY | Self::GlobalZ, Some(s)) if s != crate::model::GLOBAL_GRID => {
                format!("{} ({s})", &self.label()["Global ".len()..])
            }
            _ => self.label().to_string(),
        }
    }

    /// [`LoadDirection::projected_length_factor`] for X, Y, Z along the
    /// axes of a user system.
    pub fn projected_length_factor_in(self, axis: [f64; 3], axes: Option<&crate::model::Axes3>) -> f64 {
        match (self.vector_in(axes), axes) {
            (Some(d), Some(_)) => {
                let c = [axis[1] * d[2] - axis[2] * d[1], axis[2] * d[0] - axis[0] * d[2], axis[0] * d[1] - axis[1] * d[0]];
                (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt()
            }
            _ => self.projected_length_factor(axis),
        }
    }

    /// [`LoadDirection::projected_area_factor`] for X, Y, Z along the axes
    /// of a user system.
    pub fn projected_area_factor_in(self, normal: [f64; 3], axes: Option<&crate::model::Axes3>) -> f64 {
        match (self.vector_in(axes), axes) {
            (Some(d), Some(_)) => (normal[0] * d[0] + normal[1] * d[1] + normal[2] * d[2]).abs(),
            _ => self.projected_area_factor(normal),
        }
    }

    /// For a member along unit vector `axis`: the ratio of its length
    /// projected on the plane normal to this (global) direction to its true
    /// length, |axis × d| = sin of the angle between them. A load given per
    /// unit of projected length is this factor times the load per unit of
    /// true length: gravity on a rafter at α to the horizontal gives cos α.
    /// Local directions give 1.
    pub fn projected_length_factor(self, axis: [f64; 3]) -> f64 {
        match self.global_vector() {
            Some(d) => {
                let c = [axis[1] * d[2] - axis[2] * d[1], axis[2] * d[0] - axis[0] * d[2], axis[0] * d[1] - axis[1] * d[0]];
                (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt()
            }
            None => 1.0,
        }
    }

    /// For a surface with unit normal `normal`: the ratio of its area
    /// projected on the plane normal to this (global) direction to its true
    /// area, |n·d|. Local directions give 1.
    pub fn projected_area_factor(self, normal: [f64; 3]) -> f64 {
        match self.global_vector() {
            Some(d) => (normal[0] * d[0] + normal[1] * d[1] + normal[2] * d[2]).abs(),
            None => 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FrameLoadKind {
    /// Linearly varying load per unit length between distances `start` and
    /// `end` (fractions of the length, or metres for an absolute load).
    Distributed { direction: LoadDirection, start: f64, end: f64, value_start: f64, value_end: f64 },
    /// Concentrated force at distance `at`.
    Point { direction: LoadDirection, at: f64, value: f64 },
    /// Uniform temperature change along the member.
    Temperature { delta: f64 },
    /// Concentrated moment at distance `at` about the axis `direction`
    /// (right-hand rule: a positive value turns anticlockwise looking down
    /// the axis). `Gravity` is not used.
    PointMoment { direction: LoadDirection, at: f64, value: f64 },
    /// Temperature difference through the section: `delta` = T(+ face) −
    /// T(− face) across the section's depth along local 2 (`Local2`) or its
    /// width along local 3 (`Local3`). Gives the free curvature α·ΔT/h; a
    /// restrained member gets the moment E·I·α·ΔT/h.
    TemperatureGradient { direction: LoadDirection, delta: f64 },
    /// An imposed strain of the whole member (SAP2000 frame strain and
    /// deformation loads; RFEM axial strain, axial displacement and
    /// precamber): see [`FrameStrain`] for the kinds and their signs. A free
    /// member deforms without forces; a restrained one gets the forces of
    /// the opposite sign (N = −E·A·ε, M = −E·I·κ when fully restrained).
    Strain { strain: FrameStrain, value: f64 },
}

/// The kinds of imposed strain on a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FrameStrain {
    /// Axial strain ε (positive lengthens the member).
    Axial,
    /// Change of length Δ (m; positive lengthens; "lack of fit"): the
    /// axial strain Δ/L over the flexible length.
    Elongation,
    /// Curvature κ about local 2 (1/m), with the sign of the curvature a
    /// positive M2 causes.
    Curvature2,
    /// Curvature κ about local 3 (1/m), with the sign of the curvature a
    /// positive M3 causes.
    Curvature3,
}

impl FrameStrain {
    pub const ALL: [FrameStrain; 4] = [Self::Axial, Self::Elongation, Self::Curvature2, Self::Curvature3];

    pub fn label(self) -> &'static str {
        match self {
            Self::Axial => "Axial strain ε",
            Self::Elongation => "Axial displacement Δ",
            Self::Curvature2 => "Curvature κ about 2",
            Self::Curvature3 => "Curvature κ about 3",
        }
    }

    /// Short name of the load type.
    pub fn type_label(self) -> &'static str {
        match self {
            Self::Axial => "Axial strain",
            Self::Elongation => "Axial displacement",
            Self::Curvature2 | Self::Curvature3 => "Curvature strain",
        }
    }
}

impl FrameLoadKind {
    pub fn uniform(direction: LoadDirection, value: f64) -> Self {
        Self::Distributed { direction, start: 0.0, end: 1.0, value_start: value, value_end: value }
    }

    /// Short name of the load type.
    pub fn type_label(&self) -> &'static str {
        match self {
            Self::Distributed { start, end, value_start, value_end, .. } => {
                if value_start == value_end && *start == 0.0 && *end == 1.0 {
                    "Uniform"
                } else {
                    "Trapezoidal"
                }
            }
            Self::Point { .. } => "Point force",
            Self::Temperature { .. } => "Temperature",
            Self::PointMoment { .. } => "Point moment",
            Self::TemperatureGradient { .. } => "Temperature gradient",
            Self::Strain { strain, .. } => strain.type_label(),
        }
    }

    /// Multiplies the distances (positions along the frame) by `s`.
    pub fn scale_distances(&mut self, s: f64) {
        match self {
            Self::Distributed { start, end, .. } => {
                *start *= s;
                *end *= s;
            }
            Self::Point { at, .. } | Self::PointMoment { at, .. } => *at *= s,
            Self::Temperature { .. } | Self::TemperatureGradient { .. } | Self::Strain { .. } => {}
        }
    }

    /// True for the kinds a joint pattern can scale: temperatures,
    /// temperature gradients, axial strains and curvatures (not a change of
    /// length, which is a total for the frame).
    pub fn takes_joint_pattern(&self) -> bool {
        match self {
            Self::Temperature { .. } | Self::TemperatureGradient { .. } => true,
            Self::Strain { strain, .. } => *strain != FrameStrain::Elongation,
            _ => false,
        }
    }

    /// True when the kind has positions along the frame.
    pub fn has_distances(&self) -> bool {
        matches!(self, Self::Distributed { .. } | Self::Point { .. } | Self::PointMoment { .. })
    }
}

/// Distances stored in an absolute load of zero length are kept as they are.
fn length_or_one(length: f64) -> f64 {
    if length > 0.0 && length.is_finite() { length } else { 1.0 }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameLoad {
    pub pattern: PatternId,
    pub frame: FrameId,
    pub kind: FrameLoadKind,
    /// Set on loads a generator wrote (floor load areas); regenerating
    /// replaces them. `None` for the user's own loads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated: Option<GeneratedBy>,
    /// Distances in `kind` are lengths from joint i (m), not fractions of
    /// the frame's length. Not written to files when unset.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub absolute: bool,
    /// A distributed load in a global direction is per unit of the frame's
    /// length projected on the plane normal to the load (snow or roofing on
    /// a rafter per horizontal metre; RFEM "projected length", SAP2000
    /// "projected"): the analysis applies value × |e₁ × d| per true length.
    /// Ignored for local directions and other kinds. Not written when unset.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub projected: bool,
    /// The value is a multiplier of this joint pattern's value along the
    /// frame (temperature, temperature gradient or strain "by joint
    /// pattern", linear between the end joints; see
    /// [`crate::loads::JointPattern`]). Not written to files when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joint_pattern: Option<JointPatternId>,
    /// Loads entered together for a list of frames share this number: the
    /// tables, the properties and the load windows show them as one load
    /// on the list of frames (RFEM's member load on a list of members);
    /// each frame still carries its own copy (the analysis, divide and
    /// join treat them as before). Not written to files when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list: Option<u32>,
    /// Directions X, Y, Z (forces and moments) are the axes of this user
    /// coordinate system (a grid or coordinate system, by name); gravity
    /// and local directions are unchanged. Not written when global.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
}

impl FrameLoad {
    pub fn new(pattern: PatternId, frame: FrameId, kind: FrameLoadKind) -> Self {
        Self { pattern, frame, kind, generated: None, absolute: false, projected: false, joint_pattern: None, list: None, system: None }
    }

    /// The load with its distances as fractions of `length` (the frame's
    /// current length), whichever way it stores them.
    pub fn relative_kind(&self, length: f64) -> FrameLoadKind {
        let mut k = self.kind.clone();
        if self.absolute {
            k.scale_distances(1.0 / length_or_one(length));
        }
        k
    }

    /// Stores the distances as fractions of `length`.
    pub fn make_relative(&mut self, length: f64) {
        if self.absolute {
            self.kind.scale_distances(1.0 / length_or_one(length));
            self.absolute = false;
        }
    }

    /// Stores the distances as lengths from joint i for a frame of `length`.
    pub fn make_absolute(&mut self, length: f64) {
        if !self.absolute && self.kind.has_distances() {
            self.kind.scale_distances(length_or_one(length));
            self.absolute = true;
        }
    }

    /// True when the projected-length option changes this load: a
    /// distributed load in a global direction.
    pub fn uses_projection(&self) -> bool {
        self.projected && matches!(self.kind, FrameLoadKind::Distributed { direction, .. } if direction.is_global())
    }

    /// Factor from the stored intensity to the intensity per true length
    /// for a frame along unit vector `axis` (1 unless projected).
    pub fn intensity_factor(&self, axis: [f64; 3]) -> f64 {
        self.intensity_factor_in(axis, None)
    }

    /// [`FrameLoad::intensity_factor`] with `axes` the axes of the load's
    /// user system (`None`: global).
    pub fn intensity_factor_in(&self, axis: [f64; 3], axes: Option<&crate::model::Axes3>) -> f64 {
        match self.kind {
            FrameLoadKind::Distributed { direction, .. } if self.projected => direction.projected_length_factor_in(axis, axes),
            _ => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_factors() {
        let (s, c) = 30f64.to_radians().sin_cos();
        // A rafter at 30° in the XZ plane: gravity per horizontal metre → cos α per true metre.
        let axis = [c, 0.0, s];
        assert!((LoadDirection::Gravity.projected_length_factor(axis) - c).abs() < 1e-12);
        // Wind in X on the same rafter acts per vertical projection: sin α.
        assert!((LoadDirection::GlobalX.projected_length_factor(axis) - s).abs() < 1e-12);
        assert_eq!(LoadDirection::Local2.projected_length_factor(axis), 1.0);
        // A roof plane at 30°: gravity per plan area → cos α per true area.
        let normal = [-s, 0.0, c];
        assert!((LoadDirection::Gravity.projected_area_factor(normal) - c).abs() < 1e-12);
    }

    #[test]
    fn absolute_and_relative_distances() {
        let mut l = FrameLoad::new(PatternId(0), FrameId(0), FrameLoadKind::Point { direction: LoadDirection::Gravity, at: 2.0, value: 1.0 });
        l.absolute = true;
        assert_eq!(l.relative_kind(8.0), FrameLoadKind::Point { direction: LoadDirection::Gravity, at: 0.25, value: 1.0 });
        l.make_relative(8.0);
        assert!(!l.absolute);
        assert_eq!(l.kind, FrameLoadKind::Point { direction: LoadDirection::Gravity, at: 0.25, value: 1.0 });
        l.make_absolute(4.0);
        assert!(l.absolute);
        assert_eq!(l.kind, FrameLoadKind::Point { direction: LoadDirection::Gravity, at: 1.0, value: 1.0 });
        // Kinds without positions never become absolute.
        let mut t = FrameLoad::new(PatternId(0), FrameId(0), FrameLoadKind::Temperature { delta: 5.0 });
        t.make_absolute(4.0);
        assert!(!t.absolute);
    }
}
