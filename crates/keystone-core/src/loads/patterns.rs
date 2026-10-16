//! Load patterns.

use crate::ids::{Named, PatternId};
use crate::loads::ActionCategory;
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
    /// Notional lateral load derived from a gravity pattern (AISC 360-16 C2.2b).
    Notional,
}

impl PatternType {
    pub const ALL: [PatternType; 10] = [
        Self::Dead,
        Self::SuperDead,
        Self::Live,
        Self::RoofLive,
        Self::Snow,
        Self::Wind,
        Self::Quake,
        Self::Temperature,
        Self::Other,
        Self::Notional,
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
            Self::Notional => "Notional",
        }
    }
}

/// Horizontal global direction of a notional load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum NotionalDirection {
    X,
    Y,
}

impl NotionalDirection {
    pub const ALL: [NotionalDirection; 2] = [Self::X, Self::Y];

    pub fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
        }
    }

    /// Index of the global force component (0 = X, 1 = Y).
    pub fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
        }
    }
}

/// Definition of a notional load pattern (AISC 360-16 C2.2b): at analysis
/// time every joint receives a horizontal force `ratio · Yi` in `direction`,
/// where `Yi` is the gravity load the `gravity` pattern puts on that joint
/// (its joint loads plus the equivalent joint loads of its member and area
/// loads and self weight, acting in −Z). The pattern's own loads, if any, are
/// applied as well.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NotionalLoad {
    pub gravity: PatternId,
    pub direction: NotionalDirection,
    /// Ni / Yi, 0.002 by C2.2b (0.003 when the 0.001·Yi of C2.3(c) is added).
    pub ratio: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadPattern {
    pub name: String,
    pub kind: PatternType,
    /// Multiplier on member self-weight (acting in -Z). Usually 1 for the dead pattern.
    #[serde(default)]
    pub self_weight: f64,
    /// Notional loads generated at analysis time from a gravity pattern.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notional: Option<NotionalLoad>,
    /// Action category for the load combinations (EN 1990 imposed category,
    /// snow site, …); `None` takes the default of the type
    /// ([`ActionCategory::default_for`]). Left out of the file when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<ActionCategory>,
}

impl LoadPattern {
    pub fn new(name: impl Into<String>, kind: PatternType, self_weight: f64) -> Self {
        Self { name: name.into(), kind, self_weight, notional: None, action: None }
    }

    /// The action category of the pattern: the chosen one or the default of its type.
    pub fn category(&self) -> ActionCategory {
        self.action.unwrap_or(ActionCategory::default_for(self.kind))
    }
}

impl Named for LoadPattern {
    fn name(&self) -> &str {
        &self.name
    }
}
