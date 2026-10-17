//! Pattern (skip) live load definitions saved with the model.
//!
//! One definition per source live load pattern: the arrangement rule, the
//! options, and the patterns, cases and envelope combination the generator
//! made (`keystone_loads::pattern_live` holds the rules and writes the
//! loads). The generated patterns are copies of the source pattern's loads
//! on the spans or panels loaded in each arrangement; the envelope
//! combination takes the full case and every arrangement, and replaces the
//! source case in the combinations that used it (recorded in `replaced`, so
//! removing the definition puts them back).

use crate::ids::{CaseId, ComboId, PatternId};
use serde::{Deserialize, Serialize};

/// Which arrangements are generated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PatternRule {
    /// EN 1992-1-1 5.1.3 recommended: alternate spans and any two adjacent spans.
    #[default]
    En1992,
    /// ACI 318-19 6.4.2: the span and alternate spans; adjacent spans only.
    Aci318,
    /// Alternate spans only (with all spans loaded), e.g. the UK National
    /// Annex "load set 2".
    AlternateOnly,
}

impl PatternRule {
    pub const ALL: [PatternRule; 3] = [Self::En1992, Self::Aci318, Self::AlternateOnly];

    pub fn label(self) -> &'static str {
        match self {
            Self::En1992 => "EN 1992-1-1 5.1.3: alternate and adjacent spans",
            Self::Aci318 => "ACI 318-19 6.4.2: alternate and adjacent spans",
            Self::AlternateOnly => "All spans or alternate spans only",
        }
    }

    pub fn adjacent(self) -> bool {
        !matches!(self, Self::AlternateOnly)
    }
}

/// Whether each floor gets its own arrangements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FloorArrangement {
    /// The arrangements are applied to one floor at a time (ACI 318-19 6.4.1:
    /// live load on the level considered only), the other floors unloaded.
    #[default]
    EachFloor,
    /// The same arrangement on every floor at once (fewer cases).
    AllFloors,
}

impl FloorArrangement {
    pub const ALL: [FloorArrangement; 2] = [Self::EachFloor, Self::AllFloors];

    pub fn label(self) -> &'static str {
        match self {
            Self::EachFloor => "Each floor on its own",
            Self::AllFloors => "All floors with the same arrangement",
        }
    }
}

/// Pattern live loads of one source live load pattern.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LivePatternSet {
    /// The live load pattern whose loads are arranged.
    pub source: PatternId,
    #[serde(default)]
    pub rule: PatternRule,
    /// Also load the panels of two-way floors as a checkerboard.
    #[serde(default = "yes")]
    pub checkerboard: bool,
    #[serde(default)]
    pub floors: FloorArrangement,
    /// Factor on the arrangements in the envelope (1.0; 0.75 for two-way
    /// slabs by ACI 318-19 6.4.3.3, the full load on all panels still enveloped).
    #[serde(default = "one")]
    pub factor: f64,
    /// Put the envelope in place of the source case in the combinations.
    #[serde(default = "yes")]
    pub combinations: bool,
    /// Generated patterns, cases and envelope combination.
    #[serde(default)]
    pub patterns: Vec<PatternId>,
    #[serde(default)]
    pub cases: Vec<CaseId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub envelope: Option<ComboId>,
    /// Combinations where the envelope replaced the source case.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaced: Vec<ComboId>,
}

fn yes() -> bool {
    true
}

fn one() -> f64 {
    1.0
}

impl LivePatternSet {
    pub fn new(source: PatternId) -> Self {
        Self {
            source,
            rule: PatternRule::default(),
            checkerboard: true,
            floors: FloorArrangement::default(),
            factor: 1.0,
            combinations: true,
            patterns: Vec::new(),
            cases: Vec::new(),
            envelope: None,
            replaced: Vec::new(),
        }
    }

    /// The inputs only (what the user sets), without the generated ids.
    pub fn inputs(&self) -> Self {
        Self { patterns: Vec::new(), cases: Vec::new(), envelope: None, replaced: Vec::new(), ..self.clone() }
    }

    pub fn is_generated_pattern(&self, p: PatternId) -> bool {
        self.patterns.contains(&p)
    }
}
