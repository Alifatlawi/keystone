//! Seismic load definitions saved with the model (automatic equivalent
//! lateral forces).
//!
//! These are the inputs only: site and building parameters, how storeys are
//! found, how accidental torsion is applied, and which patterns and cases the
//! generator created. The code rules that turn a definition into storey forces
//! (ASCE 7-22 12.8, EN 1998-1 4.3.3.2) and write them into the model live in
//! `keystone_loads::seismic`.
//!
//! The generated patterns are ordinary [`crate::PatternType::Quake`] patterns
//! with joint loads; [`SeismicLoads::patterns`] marks them as generated, so
//! running the generator again replaces their loads instead of adding new
//! patterns.

use crate::ids::{CaseId, PatternId};
use crate::loads::spectrum::SoilClass;
use serde::{Deserialize, Serialize};

/// ASCE 7-22 risk category (Table 1.5-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RiskCategory {
    I,
    #[default]
    II,
    III,
    IV,
}

impl RiskCategory {
    pub const ALL: [RiskCategory; 4] = [Self::I, Self::II, Self::III, Self::IV];

    pub fn label(self) -> &'static str {
        match self {
            Self::I => "I",
            Self::II => "II",
            Self::III => "III",
            Self::IV => "IV",
        }
    }
}

/// Structure type for the approximate period Ta = Ct·hn^x (ASCE 7-22 Table 12.8-2).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum Asce7PeriodSystem {
    /// Steel moment-resisting frames.
    SteelMomentFrame,
    /// Concrete moment-resisting frames.
    ConcreteMomentFrame,
    /// Steel eccentrically braced frames and buckling-restrained braced frames.
    SteelEbfBrbf,
    /// All other structural systems.
    #[default]
    Other,
    /// User coefficients for hn in metres.
    User { ct: f64, x: f64 },
    /// Ta = 0.1·N (12.8-9): structures of at most 12 storeys above the base
    /// whose seismic force-resisting system consists entirely of concrete or
    /// steel moment-resisting frames, with an average storey height of at
    /// least 10 ft (3.05 m).
    StoreyCount,
    /// Masonry or concrete shear wall structures not over 120 ft (36.6 m):
    /// Ta = Cq·hn/√Cw (12.8-10, Cq = 0.0019 for hn in ft) with Cw of 12.8-11
    /// from [`Asce7Elf::walls`].
    ShearWalls,
}

/// Where the fundamental period comes from.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum PeriodSource {
    /// The code's approximate formula only.
    #[default]
    Approximate,
    /// The mode of this modal case with the largest effective mass in the
    /// direction (needs analysis results; bounded by the code's limits).
    Modal { case: CaseId },
    /// User periods for X and Y, in seconds.
    User { tx: f64, ty: f64 },
}

/// ASCE 7-22 equivalent lateral force procedure (12.8) inputs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Asce7Elf {
    /// Design spectral accelerations SDS and SD1, and the mapped MCE value S1, in g.
    pub sds: f64,
    pub sd1: f64,
    pub s1: f64,
    /// Long-period transition period TL, s.
    pub tl: f64,
    /// Response modification coefficient R, deflection amplification Cd,
    /// overstrength Ω0 and redundancy ρ of the seismic force-resisting system.
    pub r: f64,
    pub cd: f64,
    pub omega0: f64,
    pub rho: f64,
    pub risk: RiskCategory,
    /// Importance factor Ie; `None` takes it from the risk category.
    pub ie: Option<f64>,
    pub system: Asce7PeriodSystem,
    pub period: PeriodSource,
    /// Shear walls for Cw (12.8-11) with [`Asce7PeriodSystem::ShearWalls`].
    #[serde(skip_serializing_if = "ShearWalls::is_empty")]
    pub walls: ShearWalls,
    /// Use the capped SDS of 12.8.1.3 for Cs (regular structures of at most
    /// five storeys with T ≤ 0.5 s). The user confirms the conditions the
    /// model cannot show (no irregularities, site class); the generator
    /// checks the others and refuses when they fail.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sds_cap: bool,
    /// Amplify the accidental torsional moments by Ax (12.8.4.3), from the
    /// displacements of the generated cases analysed with Ax = 1.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub amplify_torsion: bool,
    /// Ax per storey (bottom-up) and direction [X, Y] used by the last
    /// generation (from an analysis with Ax = 1). Empty when not amplified.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ax: Vec<[f64; 2]>,
}

/// One shear wall effective in the direction considered (ASCE 7-22 12.8-11).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct ShearWall {
    /// Web area of the wall Ai (m²).
    pub area: f64,
    /// Length of the wall Di (m).
    pub length: f64,
    /// The wall resists the X (index 0) or Y (index 1) direction.
    pub direction: usize,
}

/// The shear walls and the base area of the structure for Cw.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ShearWalls {
    /// Area of the base of the structure AB (m²).
    pub base_area: f64,
    pub walls: Vec<ShearWall>,
}

impl ShearWalls {
    pub fn is_empty(&self) -> bool {
        self.walls.is_empty() && self.base_area == 0.0
    }
}

impl Default for Asce7Elf {
    fn default() -> Self {
        Self {
            sds: 1.0,
            sd1: 0.6,
            s1: 0.6,
            tl: 8.0,
            r: 8.0,
            cd: 5.5,
            omega0: 3.0,
            rho: 1.0,
            risk: RiskCategory::II,
            ie: None,
            system: Asce7PeriodSystem::Other,
            period: PeriodSource::Approximate,
            walls: ShearWalls::default(),
            sds_cap: false,
            amplify_torsion: false,
            ax: Vec::new(),
        }
    }
}

/// Structure type for T1 = Ct·H^(3/4) (EN 1998-1 4.3.3.2.2(3)).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum En1998PeriodSystem {
    /// Moment-resisting space steel frames.
    SteelMomentFrame,
    /// Moment-resisting space concrete frames and eccentrically braced steel frames.
    ConcreteFrameOrSteelEbf,
    /// All other structures.
    #[default]
    Other,
    /// User coefficient for H in metres.
    User { ct: f64 },
    /// Concrete or masonry shear walls: Ct = 0.075/√Ac (4.7) with Ac of 4.8 (AC:2009)
    /// from [`En1998Lf::walls`].
    ShearWalls,
}

/// One shear wall of the first storey (EN 1998-1 4.3.3.2.2(4)).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct En1998Wall {
    /// Cross-section area Ai (m²).
    pub area: f64,
    /// Length lwi parallel to the applied forces (m).
    pub length: f64,
    /// The wall resists the X (index 0) or Y (index 1) direction.
    pub direction: usize,
}

/// Accidental torsion by the δ factor of EN 1998-1 4.3.3.2.4 instead of
/// torsional moments: the lateral forces are multiplied by
/// δ = 1 + k·x/Le (4.12), for the element (a planar frame) at distance x
/// from the centre of mass, Le apart from the outermost elements.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DeltaFactor {
    /// Distance x of the element from the centre of mass in plan,
    /// perpendicular to the seismic action, for X and Y (m).
    pub x: [f64; 2],
    /// Distance Le between the two outermost lateral load resisting elements,
    /// perpendicular to the seismic action, for X and Y (m).
    pub le: [f64; 2],
    /// Analysis with two planar models: k = 1.2 (4.3.3.2.4(2)); otherwise
    /// k = 0.6 (4.3.3.2.4(1)).
    pub planar: bool,
}

impl Default for DeltaFactor {
    fn default() -> Self {
        Self { x: [0.0, 0.0], le: [1.0, 1.0], planar: true }
    }
}

/// Distribution of the base shear over the height (EN 1998-1 4.3.3.2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum En1998Distribution {
    /// Fundamental mode approximated by horizontal displacements increasing
    /// linearly with height.
    #[default]
    Heights,
    /// Displacements of the masses in the fundamental mode (needs a modal case).
    ModeShape { case: CaseId },
}

/// EN 1998-1 lateral force method (4.3.3.2) inputs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct En1998Lf {
    /// Reference peak ground acceleration on type A ground agR, in g.
    pub agr: f64,
    /// Importance factor γI.
    pub gamma_i: f64,
    pub soil: SoilClass,
    /// Spectrum type 1 or 2.
    pub spectrum_type: u8,
    /// Behaviour factor q.
    pub q: f64,
    pub system: En1998PeriodSystem,
    pub period: PeriodSource,
    pub distribution: En1998Distribution,
    /// Walls for Ac (4.8) with [`En1998PeriodSystem::ShearWalls`].
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub walls: Vec<En1998Wall>,
    /// Accidental torsion by the δ factor (4.3.3.2.4) instead of moments.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delta: Option<DeltaFactor>,
}

impl Default for En1998Lf {
    fn default() -> Self {
        Self {
            agr: 0.25,
            gamma_i: 1.0,
            soil: SoilClass::B,
            spectrum_type: 1,
            q: 3.0,
            system: En1998PeriodSystem::Other,
            period: PeriodSource::Approximate,
            distribution: En1998Distribution::Heights,
            walls: Vec::new(),
            delta: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SeismicCode {
    Asce7_22(Asce7Elf),
    En1998_1(En1998Lf),
}

impl SeismicCode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Asce7_22(_) => "ASCE 7-22",
            Self::En1998_1(_) => "EN 1998-1",
        }
    }
}

/// How accidental torsion is applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TorsionMode {
    /// No accidental torsion.
    None,
    /// The torsional moments are part of the lateral patterns: one pattern
    /// per direction and sign of the eccentricity (EQX+e, EQX−e, …).
    #[default]
    InPatterns,
    /// Lateral patterns without torsion plus one torsion pattern per
    /// direction (moments for +e); the cases add or subtract it.
    SeparatePatterns,
}

impl TorsionMode {
    pub const ALL: [TorsionMode; 3] = [Self::InPatterns, Self::SeparatePatterns, Self::None];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::InPatterns => "Moments in the lateral patterns (±e)",
            Self::SeparatePatterns => "Separate torsion patterns",
        }
    }
}

/// Where the storey levels come from.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum LevelSource {
    /// Diaphragm elevations when joints are assigned to diaphragms, otherwise
    /// the distinct elevations of joints that carry mass.
    #[default]
    Auto,
    /// The Z grid lines above the base.
    GridZ,
    /// User elevations (m).
    User(Vec<f64>),
}

/// An automatic seismic load definition and the patterns and cases it made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeismicLoads {
    pub code: SeismicCode,
    /// Generate loads in X and in Y.
    pub directions: [bool; 2],
    #[serde(default)]
    pub torsion: TorsionMode,
    /// Accidental eccentricity as a fraction of the plan dimension
    /// perpendicular to the forces (0.05).
    pub eccentricity: f64,
    #[serde(default)]
    pub levels: LevelSource,
    /// Elevation of the base (top of a rigid basement); `None` takes the
    /// lowest supported joint.
    #[serde(default)]
    pub base_elevation: Option<f64>,
    /// Start of the generated pattern names ("EQ" gives EQX, EQX+e, …).
    pub prefix: String,
    /// Also create one linear static case per lateral load (with torsion).
    pub create_cases: bool,
    /// Also create the orthogonal combination cases: 100 % of one direction
    /// plus 30 % of the other with both signs (ASCE 7-22 12.5.1.2(a), EN 1998-1
    /// 4.3.3.5.1(3) expressions 4.18, 4.19). The 30 % part carries no
    /// accidental torsion. Needs both directions and the cases.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub orthogonal: bool,
    /// Patterns the generator made (marked as generated).
    #[serde(default)]
    pub patterns: Vec<PatternId>,
    /// Cases the generator made.
    #[serde(default)]
    pub cases: Vec<CaseId>,
}

impl SeismicLoads {
    pub fn new(code: SeismicCode) -> Self {
        Self {
            code,
            directions: [true, true],
            torsion: TorsionMode::InPatterns,
            eccentricity: 0.05,
            levels: LevelSource::Auto,
            base_elevation: None,
            prefix: "EQ".into(),
            create_cases: true,
            orthogonal: false,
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
        assert!(!plain.contains("seismic"), "no seismic key in files without a definition");
        let (p, c) = m.add_pattern_with_case("EQX", PatternType::Quake, 0.0);
        let mut s = SeismicLoads::new(SeismicCode::En1998_1(En1998Lf::default()));
        s.patterns = vec![p];
        s.cases = vec![c];
        m.seismic = Some(s);
        let text = serde_json::to_string(&m).unwrap();
        let back: Model = serde_json::from_str(&text).unwrap();
        assert_eq!(back, m);
        let old: Model = serde_json::from_str(&plain).unwrap();
        assert!(old.seismic.is_none());
        m.delete_case(c);
        m.delete_pattern(p);
        let s = m.seismic.as_ref().unwrap();
        assert!(s.patterns.is_empty() && s.cases.is_empty());
    }
}
