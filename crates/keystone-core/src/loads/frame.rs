//! Load directions and frame loads.

use crate::ids::{FrameId, PatternId};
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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FrameLoadKind {
    /// Linearly varying load per unit length between relative distances
    /// `start` and `end` (0 = joint i, 1 = joint j).
    Distributed { direction: LoadDirection, start: f64, end: f64, value_start: f64, value_end: f64 },
    /// Concentrated force at relative distance `at`.
    Point { direction: LoadDirection, at: f64, value: f64 },
    /// Uniform temperature change along the member.
    Temperature { delta: f64 },
}

impl FrameLoadKind {
    pub fn uniform(direction: LoadDirection, value: f64) -> Self {
        Self::Distributed { direction, start: 0.0, end: 1.0, value_start: value, value_end: value }
    }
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
}

impl FrameLoad {
    pub fn new(pattern: PatternId, frame: FrameId, kind: FrameLoadKind) -> Self {
        Self { pattern, frame, kind, generated: None }
    }
}
