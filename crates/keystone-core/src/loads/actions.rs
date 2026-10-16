//! Action categories: what kind of action a load pattern (or load case)
//! represents for the load combinations, by EN 1990 (G, P, Q of imposed
//! categories A–H, snow, wind, temperature, seismic, accidental) and ASCE 7
//! (D, L, Lr, S, R, W, E).
//!
//! A pattern stores its category in [`crate::LoadPattern::action`]; without
//! one, the category follows from the pattern type
//! ([`ActionCategory::default_for`]). The combination factors (ψ) that belong
//! to a category are code data and live with the generators in
//! `keystone-loads`; the category itself is model data, saved with the model.

use crate::loads::{NotionalDirection, PatternType, ResultSource};
use serde::{Deserialize, Serialize};

/// EN 1990 Table A1.1 category of an imposed (live) load (EN 1991-1-1 6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ImposedCategory {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
}

impl ImposedCategory {
    pub const ALL: [ImposedCategory; 8] = [Self::A, Self::B, Self::C, Self::D, Self::E, Self::F, Self::G, Self::H];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn letter(self) -> &'static str {
        ["A", "B", "C", "D", "E", "F", "G", "H"][self.index()]
    }

    pub fn description(self) -> &'static str {
        [
            "A residential",
            "B offices",
            "C congregation areas",
            "D shopping areas",
            "E storage",
            "F traffic, vehicles <= 30 kN",
            "G traffic, vehicles 30-160 kN",
            "H roofs",
        ][self.index()]
    }
}

/// Site class for the snow combination factors of EN 1990 Table A1.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SnowSite {
    /// Altitude of 1000 m a.s.l. or less (CEN member states other than the
    /// Nordic ones).
    Low,
    /// Altitude above 1000 m a.s.l., or Finland, Iceland, Norway and Sweden
    /// (the same recommended factors).
    High,
}

/// The kind of action a pattern or case represents in load combinations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ActionCategory {
    /// Dead load (EN G, ASCE D).
    Permanent,
    Prestress,
    /// Imposed load of an EN 1990 category (ASCE: roof category H is Lr, others L).
    Imposed(ImposedCategory),
    /// ASCE live load L (EN 1990: treated as category B).
    Live,
    /// ASCE roof live load Lr (EN 1990: treated as category H).
    RoofLive,
    Snow(SnowSite),
    Wind,
    Temperature,
    /// Seismic action (static case or response spectrum / time history case).
    Seismic,
    /// Accidental design action (EN 1990 only).
    Accidental,
    /// Other variable action (EN 1990: own factors; ASCE: rain R).
    Other,
    /// Notional load (AISC 360-16 C2.2b) derived from the gravity action
    /// `gravity`, acting in `direction`. In ASCE combinations it takes the
    /// factor of its gravity action, in both signs; EN 1990 leaves it out.
    /// Derived from the notional pattern definition, never stored on a pattern.
    Notional { gravity: ResultSource, direction: NotionalDirection },
}

impl ActionCategory {
    /// Whether the action is normally applied in both directions.
    pub fn default_both_signs(self) -> bool {
        matches!(self, Self::Wind | Self::Seismic | Self::Temperature | Self::Notional { .. })
    }

    pub fn label(self) -> String {
        match self {
            Self::Permanent => "Permanent (G)".into(),
            Self::Prestress => "Prestress (P)".into(),
            Self::Imposed(c) => format!("Imposed {}", c.description()),
            Self::Live => "Live (L)".into(),
            Self::RoofLive => "Roof live (Lr)".into(),
            Self::Snow(SnowSite::Low) => "Snow (<= 1000 m)".into(),
            Self::Snow(SnowSite::High) => "Snow (> 1000 m, Nordic)".into(),
            Self::Wind => "Wind (W)".into(),
            Self::Temperature => "Temperature (T)".into(),
            Self::Seismic => "Seismic (E)".into(),
            Self::Accidental => "Accidental (A)".into(),
            Self::Other => "Other variable".into(),
            Self::Notional { direction, .. } => format!("Notional (N{})", direction.label()),
        }
    }

    /// Every category offered in a picker.
    pub fn all() -> Vec<ActionCategory> {
        let mut v = vec![Self::Permanent, Self::Prestress];
        v.extend(ImposedCategory::ALL.map(Self::Imposed));
        v.extend([
            Self::Live,
            Self::RoofLive,
            Self::Snow(SnowSite::Low),
            Self::Snow(SnowSite::High),
            Self::Wind,
            Self::Temperature,
            Self::Seismic,
            Self::Accidental,
            Self::Other,
        ]);
        v
    }

    /// Actions of these kinds never act together with another of the same
    /// kind unless grouped otherwise: the cases are alternatives (wind
    /// directions, seismic directions, temperature cases, accidents).
    pub fn is_alternative_kind(self) -> bool {
        matches!(self, Self::Wind | Self::Temperature | Self::Seismic | Self::Accidental)
    }

    /// Permanent actions (all act together, never leading).
    pub fn is_permanent(self) -> bool {
        matches!(self, Self::Permanent | Self::Prestress)
    }

    /// The category a pattern of type `kind` has unless one is chosen: live
    /// is ASCE L (EN 1990 category B), roof live ASCE Lr (EN category H),
    /// snow at an altitude of 1000 m or less.
    pub fn default_for(kind: PatternType) -> ActionCategory {
        match kind {
            PatternType::Dead | PatternType::SuperDead => Self::Permanent,
            PatternType::Live => Self::Live,
            PatternType::RoofLive => Self::RoofLive,
            PatternType::Snow => Self::Snow(SnowSite::Low),
            PatternType::Wind => Self::Wind,
            PatternType::Quake => Self::Seismic,
            PatternType::Temperature => Self::Temperature,
            PatternType::Other | PatternType::Notional => Self::Other,
        }
    }

    /// The categories that fit a pattern type (the first is the default).
    pub fn for_type(kind: PatternType) -> Vec<ActionCategory> {
        let d = Self::default_for(kind);
        let mut v = vec![d];
        let more: Vec<ActionCategory> = match kind {
            PatternType::Dead | PatternType::SuperDead => vec![Self::Prestress],
            PatternType::Live => ImposedCategory::ALL.iter().filter(|c| **c != ImposedCategory::H).map(|&c| Self::Imposed(c)).collect(),
            PatternType::RoofLive => vec![Self::Imposed(ImposedCategory::H)],
            PatternType::Snow => vec![Self::Snow(SnowSite::High)],
            PatternType::Wind | PatternType::Quake | PatternType::Temperature => vec![],
            PatternType::Other | PatternType::Notional => {
                vec![Self::Permanent, Self::Prestress, Self::Accidental, Self::Temperature, Self::Seismic, Self::Wind]
            }
        };
        v.extend(more.into_iter().filter(|c| *c != d));
        v
    }
}
