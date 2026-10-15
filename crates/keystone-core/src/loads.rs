//! Load patterns, applied loads, load cases and combinations.

use crate::ids::{CaseId, ComboId, FrameId, JointId, Named, PatternId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatternType {
    Dead,
    SuperDead,
    Live,
    RoofLive,
    Snow,
    Wind,
    Quake,
    Temperature,
    Other,
}

impl PatternType {
    pub const ALL: [PatternType; 9] = [
        Self::Dead,
        Self::SuperDead,
        Self::Live,
        Self::RoofLive,
        Self::Snow,
        Self::Wind,
        Self::Quake,
        Self::Temperature,
        Self::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dead => "Dead",
            Self::SuperDead => "Superimposed dead",
            Self::Live => "Live",
            Self::RoofLive => "Roof live",
            Self::Snow => "Snow",
            Self::Wind => "Wind",
            Self::Quake => "Seismic",
            Self::Temperature => "Temperature",
            Self::Other => "Other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadPattern {
    pub name: String,
    pub kind: PatternType,
    /// Multiplier on member self-weight (acting in -Z). Usually 1 for the dead pattern.
    #[serde(default)]
    pub self_weight: f64,
}

impl Named for LoadPattern {
    fn name(&self) -> &str {
        &self.name
    }
}

/// Forces and moments on a joint, in global axes: [Fx, Fy, Fz, Mx, My, Mz].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointLoad {
    pub pattern: PatternId,
    pub joint: JointId,
    pub values: [f64; 6],
}

/// Imposed displacement of a restrained joint (support settlement), global axes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JointDisplacement {
    pub pattern: PatternId,
    pub joint: JointId,
    pub values: [f64; 6],
}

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
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PatternFactor {
    pub pattern: PatternId,
    pub factor: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LoadCaseKind {
    LinearStatic {
        loads: Vec<PatternFactor>,
        /// Use the stiffness from the P-Delta analysis instead of the unstressed stiffness.
        #[serde(default)]
        use_pdelta: bool,
    },
    Modal {
        modes: usize,
        #[serde(default)]
        use_pdelta: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadCase {
    pub name: String,
    pub kind: LoadCaseKind,
}

impl Named for LoadCase {
    fn name(&self) -> &str {
        &self.name
    }
}

impl LoadCase {
    pub fn is_static(&self) -> bool {
        matches!(self.kind, LoadCaseKind::LinearStatic { .. })
    }

    pub fn type_label(&self) -> &'static str {
        match self.kind {
            LoadCaseKind::LinearStatic { .. } => "Linear static",
            LoadCaseKind::Modal { .. } => "Modal",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComboType {
    LinearAdd,
    Envelope,
    AbsAdd,
    Srss,
}

impl ComboType {
    pub const ALL: [ComboType; 4] = [Self::LinearAdd, Self::Envelope, Self::AbsAdd, Self::Srss];

    pub fn label(self) -> &'static str {
        match self {
            Self::LinearAdd => "Linear add",
            Self::Envelope => "Envelope",
            Self::AbsAdd => "Absolute add",
            Self::Srss => "SRSS",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ResultSource {
    Case(CaseId),
    Combo(ComboId),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ComboItem {
    pub source: ResultSource,
    pub factor: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Combination {
    pub name: String,
    pub kind: ComboType,
    pub items: Vec<ComboItem>,
}

impl Named for Combination {
    fn name(&self) -> &str {
        &self.name
    }
}
