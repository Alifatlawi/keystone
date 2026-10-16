//! Wind load definitions saved with the model (automatic storey forces on the
//! main wind force resisting system of a building).
//!
//! These are the inputs only: site and building parameters, how storeys are
//! found, which load cases are wanted, and which patterns and cases the
//! generator created. The code rules that turn a definition into storey forces
//! (ASCE 7-22 Chapters 26–27 directional procedure, EN 1991-1-4 Section 7.2.2)
//! and write them into the model live in `keystone_loads::wind`.
//!
//! The generated patterns are ordinary [`crate::PatternType::Wind`] patterns
//! with joint loads; [`WindLoads::patterns`] marks them as generated, so
//! running the generator again replaces their loads instead of adding new
//! patterns. All values are SI (m/s, m, Pa).

use crate::ids::{CaseId, PatternId};
use crate::loads::seismic::LevelSource;
use serde::{Deserialize, Serialize};

/// ASCE 7-22 exposure category (26.7.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Exposure {
    B,
    #[default]
    C,
    D,
}

impl Exposure {
    pub const ALL: [Exposure; 3] = [Self::B, Self::C, Self::D];

    pub fn label(self) -> &'static str {
        match self {
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
        }
    }
}

/// Enclosure classification (26.2, 26.12) for the internal pressure
/// coefficient GCpi (Table 26.13-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Enclosure {
    #[default]
    Enclosed,
    PartiallyEnclosed,
    PartiallyOpen,
}

impl Enclosure {
    pub const ALL: [Enclosure; 3] = [Self::Enclosed, Self::PartiallyEnclosed, Self::PartiallyOpen];

    pub fn label(self) -> &'static str {
        match self {
            Self::Enclosed => "Enclosed",
            Self::PartiallyEnclosed => "Partially enclosed",
            Self::PartiallyOpen => "Partially open",
        }
    }
}

/// Gust-effect factor (26.11).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum Asce7Gust {
    /// Rigid building: G = 0.85 (26.11.1).
    #[default]
    Rigid,
    /// Rigid building, G calculated by 26.11.4 (from the turbulence
    /// intensity and the background response).
    RigidCalculated,
    /// A user value (e.g. G of 26.11.4 calculated elsewhere).
    Given(f64),
    /// Flexible building (26.11.5): natural frequencies n1 in X and Y (Hz)
    /// and the damping ratio β.
    Flexible { n1: [f64; 2], damping: f64 },
}

/// ASCE 7-22 directional procedure (Chapters 26 and 27, Part 1) inputs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Asce7Wind {
    /// Basic wind speed V (m/s), from the ASCE Hazard Tool (26.5).
    pub v: f64,
    pub exposure: Exposure,
    /// Topographic factor Kzt (26.8), 1 on flat terrain.
    pub kzt: f64,
    /// Wind directionality factor Kd (Table 26.6-1), 0.85 for the MWFRS of buildings.
    pub kd: f64,
    /// Ground elevation above sea level (m) for the ground elevation factor Ke (26.9).
    pub ground_elevation: f64,
    /// Ke given (e.g. 1.0, always permitted); `None` computes it from the ground elevation.
    pub ke: Option<f64>,
    pub enclosure: Enclosure,
    pub gust: Asce7Gust,
    /// Design wind load cases 1 to 4 of Figure 27.3-8 to generate.
    pub cases: [bool; 4],
    /// Also generate the minimum design wind load of 27.1.5 as its own patterns.
    pub minimum: bool,
}

impl Default for Asce7Wind {
    fn default() -> Self {
        Self {
            v: 50.0,
            exposure: Exposure::C,
            kzt: 1.0,
            kd: 0.85,
            ground_elevation: 0.0,
            ke: None,
            enclosure: Enclosure::Enclosed,
            gust: Asce7Gust::Rigid,
            cases: [true; 4],
            minimum: true,
        }
    }
}

/// EN 1991-1-4 terrain category (Table 4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TerrainCategory {
    Zero,
    I,
    #[default]
    II,
    III,
    IV,
}

impl TerrainCategory {
    pub const ALL: [TerrainCategory; 5] = [Self::Zero, Self::I, Self::II, Self::III, Self::IV];

    pub fn label(self) -> &'static str {
        match self {
            Self::Zero => "0",
            Self::I => "I",
            Self::II => "II",
            Self::III => "III",
            Self::IV => "IV",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Zero => "Sea or coastal area exposed to the open sea",
            Self::I => "Lakes or flat land without obstacles",
            Self::II => "Low vegetation, isolated obstacles",
            Self::III => "Regular vegetation or buildings, suburbs",
            Self::IV => "At least 15 % covered with buildings over 15 m",
        }
    }
}

/// EN 1991-1-4 inputs (Sections 4 and 7.2.2, recommended values unless given).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct En1991Wind {
    /// Fundamental value of the basic wind velocity vb,0 (m/s), National Annex map.
    pub vb0: f64,
    /// Directional factor cdir (4.2(2)P, recommended 1.0).
    pub cdir: f64,
    /// Season factor cseason (recommended 1.0).
    pub cseason: f64,
    pub terrain: TerrainCategory,
    /// Orography factor co(z) (4.3.3), taken constant over the height.
    pub co: f64,
    /// Air density ρ (kg/m³, recommended 1.25).
    pub rho: f64,
    /// Turbulence factor kI (4.4(1), recommended 1.0).
    pub ki: f64,
    /// Structural factor cs·cd (6.2, 6.3).
    pub structural: StructuralFactor,
    /// Apply the lack-of-correlation factor of 7.2.2(3) to the windward + leeward force.
    pub correlation: bool,
    /// Apply the force with the eccentricity e = ±b/10 of 7.1.2 (two patterns per direction).
    pub torsion: bool,
}

impl Default for En1991Wind {
    fn default() -> Self {
        Self {
            vb0: 26.0,
            cdir: 1.0,
            cseason: 1.0,
            terrain: TerrainCategory::II,
            co: 1.0,
            rho: 1.25,
            ki: 1.0,
            structural: StructuralFactor::Given(1.0),
            correlation: true,
            torsion: true,
        }
    }
}

/// EN 1991-1-4 structural factor cs·cd.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum StructuralFactor {
    /// A given value: 1 for buildings below 15 m and the other cases of 6.2(1).
    Given(f64),
    /// The detailed procedure of 6.3.1 with Annex B: fundamental along-wind
    /// frequencies n1 for wind along X and along Y (Hz) and the logarithmic
    /// decrements of damping δ (structural + aerodynamic + devices).
    Detailed { n1: [f64; 2], delta: [f64; 2] },
}

impl Default for StructuralFactor {
    fn default() -> Self {
        Self::Given(1.0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WindCode {
    Asce7_22(Asce7Wind),
    En1991_1_4(En1991Wind),
}

impl WindCode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Asce7_22(_) => "ASCE 7-22",
            Self::En1991_1_4(_) => "EN 1991-1-4",
        }
    }
}

/// An automatic wind load definition and the patterns and cases it made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindLoads {
    pub code: WindCode,
    /// Generate loads for wind along X and along Y.
    pub directions: [bool; 2],
    #[serde(default)]
    pub levels: LevelSource,
    /// Elevation of the ground (base); `None` takes the lowest supported joint.
    #[serde(default)]
    pub base_elevation: Option<f64>,
    /// Plan dimensions [Lx, Ly] of the building (m); `None` takes the plan
    /// extent of each storey's joints. Give them for planar frames (the
    /// loaded width) or to override the geometry.
    #[serde(default)]
    pub plan: Option<[f64; 2]>,
    /// Start of the generated pattern names ("W" gives WX, WX+e, …).
    pub prefix: String,
    /// Also create one linear static case per generated pattern.
    pub create_cases: bool,
    /// Patterns the generator made (marked as generated).
    #[serde(default)]
    pub patterns: Vec<PatternId>,
    /// Cases the generator made.
    #[serde(default)]
    pub cases: Vec<CaseId>,
}

impl WindLoads {
    pub fn new(code: WindCode) -> Self {
        Self {
            code,
            directions: [true, true],
            levels: LevelSource::Auto,
            base_elevation: None,
            plan: None,
            prefix: "W".into(),
            create_cases: true,
            patterns: Vec::new(),
            cases: Vec::new(),
        }
    }

    pub fn is_generated_pattern(&self, id: PatternId) -> bool {
        self.patterns.contains(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Model, PatternType, templates};

    #[test]
    fn deleting_generated_items_unmarks_them_and_files_round_trip() {
        let mut m = templates::space_frame(1, 6.0, 1, 5.0, 2, 3.5);
        let plain = serde_json::to_string(&m).unwrap();
        assert!(!plain.contains("\"wind\""), "no wind key in files without a definition");
        let (p, c) = m.add_pattern_with_case("WX", PatternType::Wind, 0.0);
        let mut w = WindLoads::new(WindCode::Asce7_22(Asce7Wind { gust: Asce7Gust::Flexible { n1: [0.8, 0.9], damping: 0.02 }, ..Default::default() }));
        w.patterns = vec![p];
        w.cases = vec![c];
        w.plan = Some([20.0, 30.0]);
        m.wind = Some(w);
        let text = serde_json::to_string(&m).unwrap();
        let back: Model = serde_json::from_str(&text).unwrap();
        assert_eq!(back, m);
        let old: Model = serde_json::from_str(&plain).unwrap();
        assert!(old.wind.is_none());
        m.delete_case(c);
        m.delete_pattern(p);
        let w = m.wind.as_ref().unwrap();
        assert!(w.patterns.is_empty() && w.cases.is_empty());
        // EN definition round trip.
        m.wind = Some(WindLoads::new(WindCode::En1991_1_4(En1991Wind {
            terrain: TerrainCategory::IV,
            structural: StructuralFactor::Detailed { n1: [0.9, 3.1], delta: [0.076, 0.05] },
            ..Default::default()
        })));
        let back: Model = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(back, m);
    }
}
