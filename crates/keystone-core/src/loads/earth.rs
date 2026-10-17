//! Earth and water pressure definitions saved with the model (lateral
//! pressure on basement walls, retaining walls and tanks).
//!
//! These are the inputs only: sets of walls (areas), each with the side the
//! soil or fluid is on, the soil (unit weights, friction angle, ground
//! slope, earth pressure coefficient, ground level and surcharge) and the
//! water table or fluid level, and the patterns and cases the generator
//! created. The rules (EN 1997-1 9.5, Rankine, Coulomb) that turn a
//! definition into loads, and the writing of the loads, live in
//! `keystone_loads::earth`.
//!
//! Each kind of pressure gets its own pattern, because the load factors
//! differ: soil pressure (`EARTH`), the surcharge on the ground (`EARTH-Q`,
//! a variable action unless put into the soil pattern), groundwater on
//! walls with soil, and fluid in tanks. [`EarthPressureLoads::patterns`]
//! marks the generated patterns, so running the generator again replaces
//! their loads instead of adding new patterns. Soil pressure is applied as
//! [`crate::AreaLoadKind::ZProfile`] loads, water as
//! [`crate::AreaLoadKind::Hydrostatic`] loads, both normal to the walls
//! (local 3) and pointing away from the soil or fluid. All values are SI
//! (m, N/m³, Pa); angles are in degrees.

use crate::ids::{AreaId, CaseId, PatternId};
use crate::loads::ActionCategory;
use serde::{Deserialize, Serialize};

/// The earth pressure coefficient of a soil.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum EarthCoefficient {
    /// At rest: K0 = (1 − sin φ′)·√OCR (EN 1997-1 9.5.2(3), Eq. 9.1; Jaky
    /// for OCR = 1), times (1 + sin β) for ground sloping up from the wall
    /// (9.5.2(4), Eq. 9.2). For walls that do not move (basement walls
    /// propped by the floors).
    AtRest { ocr: f64 },
    /// Active, Rankine: Ka = (1 − sin φ′)/(1 + sin φ′) (smooth vertical
    /// wall, level ground).
    Rankine,
    /// Active, Coulomb, with the wall friction angle δ (degrees) and the
    /// ground slope β of the soil; the pressure normal to the wall is
    /// Ka·cos δ (its tangential part Ka·sin δ is not applied).
    Coulomb { delta: f64 },
    /// A coefficient given by the user (passive pressure, or a value from a
    /// geotechnical report), applied normal to the wall as given.
    Given { k: f64 },
}

impl EarthCoefficient {
    /// Short name (the window's choice buttons).
    pub fn label(self) -> &'static str {
        match self {
            Self::AtRest { .. } => "At rest",
            Self::Rankine => "Rankine",
            Self::Coulomb { .. } => "Coulomb",
            Self::Given { .. } => "Given K",
        }
    }
}

/// The soil behind a set of walls.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Soil {
    /// Unit weight γ above the water table (N/m³).
    pub gamma: f64,
    /// Effective (submerged) unit weight γ′ below the water table (N/m³).
    pub gamma_sub: f64,
    /// Effective angle of shearing resistance φ′ (degrees).
    pub phi: f64,
    /// Slope β of the ground surface rising from the wall (degrees, 0 = level).
    pub beta: f64,
    pub coefficient: EarthCoefficient,
    /// Level (global Z) of the ground surface at the walls (m).
    pub ground: f64,
    /// Uniform surcharge q on the ground surface (Pa); adds K·q at every
    /// depth below the ground.
    pub surcharge: f64,
}

impl Default for Soil {
    fn default() -> Self {
        Self {
            gamma: 18.0e3,
            gamma_sub: 8.0e3,
            phi: 30.0,
            beta: 0.0,
            coefficient: EarthCoefficient::AtRest { ocr: 1.0 },
            ground: 0.0,
            surcharge: 0.0,
        }
    }
}

/// Which side of the walls the soil or fluid is on (the pressure points
/// from that side into the wall).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PressureSide {
    /// Away from the centre of the set's walls (soil around a basement).
    #[default]
    Outside,
    /// Towards the centre of the set's walls (fluid in a tank).
    Inside,
    /// On the +3 side of every wall (local axis 3).
    Positive3,
    /// On the −3 side of every wall.
    Negative3,
}

impl PressureSide {
    pub const ALL: [PressureSide; 4] = [Self::Outside, Self::Inside, Self::Positive3, Self::Negative3];

    pub fn label(self) -> &'static str {
        match self {
            Self::Outside => "Outside",
            Self::Inside => "Inside",
            Self::Positive3 => "+3 side",
            Self::Negative3 => "−3 side",
        }
    }
}

/// A set of walls with the same soil and water levels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WallSet {
    pub name: String,
    pub areas: Vec<AreaId>,
    pub side: PressureSide,
    /// The soil, or `None` for a fluid only (a tank). Missing in a file
    /// means none (not the default soil).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soil: Option<Soil>,
    /// Level (global Z) of the water table (with soil) or of the fluid
    /// surface (without soil); `None`: no water.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub water: Option<f64>,
    /// Unit weight of the water or fluid γw (N/m³).
    pub gamma_w: f64,
}

impl Default for WallSet {
    fn default() -> Self {
        Self { name: "W1".into(), areas: Vec::new(), side: PressureSide::Outside, soil: Some(Soil::default()), water: None, gamma_w: WATER_UNIT_WEIGHT }
    }
}

/// Unit weight of fresh water, ρw·g = 1000 kg/m³ × 9.80665 m/s² (N/m³).
pub const WATER_UNIT_WEIGHT: f64 = 9806.65;

/// The kinds of pressure, each written to its own pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PressureKind {
    /// Effective soil pressure K·σ′v.
    Earth,
    /// K·q from the surcharge on the ground.
    Surcharge,
    /// Water below the water table on walls with soil.
    Groundwater,
    /// Fluid in a tank (walls without soil).
    Fluid,
}

impl PressureKind {
    pub const ALL: [PressureKind; 4] = [Self::Earth, Self::Surcharge, Self::Groundwater, Self::Fluid];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Earth => "Earth pressure",
            Self::Surcharge => "Surcharge",
            Self::Groundwater => "Groundwater",
            Self::Fluid => "Fluid",
        }
    }
}

/// Name and action category of one generated pattern.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PatternSpec {
    pub name: String,
    pub category: ActionCategory,
}

/// An earth and water pressure definition and the patterns and cases it made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EarthPressureLoads {
    pub sets: Vec<WallSet>,
    /// Pattern of each [`PressureKind`] (by its index).
    pub specs: [PatternSpec; 4],
    /// The surcharge gets its own pattern (a variable action); otherwise it
    /// is added to the soil pressure.
    pub surcharge_apart: bool,
    /// Also create one linear static case per generated pattern.
    pub create_cases: bool,
    /// Patterns the generator made (marked as generated).
    pub patterns: Vec<PatternId>,
    /// Cases the generator made.
    pub cases: Vec<CaseId>,
}

impl Default for EarthPressureLoads {
    fn default() -> Self {
        let spec = |name: &str, category| PatternSpec { name: name.into(), category };
        Self {
            sets: vec![WallSet::default()],
            specs: [
                spec("EARTH", ActionCategory::Permanent),
                spec("EARTH-Q", ActionCategory::Live),
                spec("WATER", ActionCategory::Permanent),
                spec("FLUID", ActionCategory::Permanent),
            ],
            surcharge_apart: true,
            create_cases: true,
            patterns: Vec::new(),
            cases: Vec::new(),
        }
    }
}

impl EarthPressureLoads {
    pub fn spec(&self, kind: PressureKind) -> &PatternSpec {
        &self.specs[kind.index()]
    }

    pub fn is_generated_pattern(&self, id: PatternId) -> bool {
        self.patterns.contains(&id)
    }

    pub fn is_generated_case(&self, id: CaseId) -> bool {
        self.cases.contains(&id)
    }

    /// Forgets deleted areas.
    pub fn retain_areas(&mut self, keep: impl Fn(AreaId) -> bool) {
        for s in &mut self.sets {
            s.areas.retain(|&a| keep(a));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Model, PatternType, templates};

    #[test]
    fn deleting_generated_items_unmarks_them_and_files_round_trip() {
        let mut m = templates::space_frame(1, 6.0, 1, 5.0, 1, 3.5);
        let plain = serde_json::to_string(&m).unwrap();
        assert!(!plain.contains("\"earth\""), "no earth key in files without a definition");
        let (p, c) = m.add_pattern_with_case("EARTH", PatternType::Other, 0.0);
        let mut d = EarthPressureLoads::default();
        d.sets[0].water = Some(-1.0);
        d.sets.push(WallSet { name: "T".into(), side: PressureSide::Inside, soil: None, water: Some(3.0), ..Default::default() });
        d.sets[0].soil.as_mut().unwrap().coefficient = EarthCoefficient::Coulomb { delta: 20.0 };
        d.patterns = vec![p];
        d.cases = vec![c];
        m.earth = Some(d);
        let text = serde_json::to_string(&m).unwrap();
        let back: Model = serde_json::from_str(&text).unwrap();
        assert_eq!(back, m);
        let old: Model = serde_json::from_str(&plain).unwrap();
        assert!(old.earth.is_none());
        m.delete_case(c);
        m.delete_pattern(p);
        let d = m.earth.as_ref().unwrap();
        assert!(d.patterns.is_empty() && d.cases.is_empty());
    }
}
