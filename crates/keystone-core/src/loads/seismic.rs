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
    /// How Cs is determined (12.8.1.1): Method 2 from SDS and SD1 (default)
    /// or Method 1 from the multi-period design spectrum Sa(T).
    #[serde(skip_serializing_if = "CsMethod::is_two_period")]
    pub cs_method: CsMethod,
    /// Lateral strength of the seismic force-resisting elements in plan,
    /// for the 75 % strength criterion of the Type 1 torsional irregularity
    /// (Table 12.3-1). Empty: the criterion is not checked (stated in the
    /// trace).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub strength: Vec<LateralStrength>,
}

/// How the seismic response coefficient Cs is found (ASCE 7-22 12.8.1.1).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum CsMethod {
    /// Method 2: Cs = SDS/(R/Ie) (12.8-3), need not exceed 12.8-4/12.8-5.
    #[default]
    TwoPeriod,
    /// Method 1: Cs = Sa/(R/Ie) (12.8-2), Sa from the multi-period design
    /// response spectrum (11.4.5.1) or a site-specific one (Chapter 21) at
    /// the period T; for T below the period of the largest Sa, the largest
    /// Sa. Not permitted where Exception 2 of 11.4.5 applies.
    MultiPeriod(MultiPeriodSpectrum),
}

impl CsMethod {
    pub fn is_two_period(&self) -> bool {
        matches!(self, Self::TwoPeriod)
    }
}

/// A multi-period response spectrum as (T in s, Sa in g) points.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MultiPeriodSpectrum {
    /// (period, spectral acceleration) in increasing period.
    pub points: Vec<[f64; 2]>,
    /// The values are the MCER spectrum: Sa = 2/3 of them (11.4.5.1 item 1).
    /// Otherwise they are the design values Sa.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mcer: bool,
}

/// One vertical element (or line of elements) of the seismic
/// force-resisting system with its lateral strength, for Table 12.3-1
/// Type 1 ("more than 75 % of any story's lateral strength below the
/// diaphragm is provided at or on one side of the center of mass").
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LateralStrength {
    /// The element resists the X (0) or Y (1) direction.
    pub direction: usize,
    /// Its plan coordinate perpendicular to that direction (y for X, x for Y), m.
    pub position: f64,
    /// Its lateral strength in that direction (N).
    pub strength: f64,
    /// The storey (name) it belongs to; `None` for every storey.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storey: Option<String>,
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
            cs_method: CsMethod::TwoPeriod,
            strength: Vec::new(),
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
    /// T1 = 2·√d (4.9), d the lateral elastic displacement of the top of
    /// the building (m) due to the gravity loads applied in the horizontal
    /// direction: given per direction [X, Y], or `None` to find it by a
    /// static analysis with the storey weights (mass source × g) applied
    /// horizontally.
    TopDisplacement { d: Option<[f64; 2]> },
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

/// Equivalent static loads from a base shear coefficient given by the user:
/// V = C·W, distributed over the height as Fx = V·wx·hx^k / Σ wi·hi^k (the
/// form of ASCE 7-22 12.8-12/12.8-13). For codes not built in (SBC 301,
/// ECP 201, UBC 97, …) the engineer works out C and k by hand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserCoefficient {
    /// Base shear coefficient C = V/W for X and Y.
    pub c: [f64; 2],
    /// Height exponent k for X and Y (1: linear, 2: parabolic).
    pub k: [f64; 2],
}

impl Default for UserCoefficient {
    fn default() -> Self {
        Self { c: [0.1, 0.1], k: [1.0, 1.0] }
    }
}

/// Storey forces given by the user, applied at each storey's centre of mass
/// (shared by its joints in proportion to their mass, as the generated
/// equivalent lateral forces are) or at a given plan point.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserStoreyForces {
    pub rows: Vec<UserStoreyForce>,
}

/// The forces of one storey.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserStoreyForce {
    /// Storey name as the generator lists the storeys (model storey or L1, L2, …).
    pub storey: String,
    /// Force in X (applied with the X loads) and in Y (with the Y loads), N.
    pub force: [f64; 2],
    /// Moment about Z applied with the X loads and with the Y loads, N·m.
    pub moment: [f64; 2],
    /// Plan point [x, y] where the forces act (m); `None`: the centre of mass.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub point: Option<[f64; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SeismicCode {
    Asce7_22(Asce7Elf),
    En1998_1(En1998Lf),
    /// V = C·W with a height exponent k (any code applied by hand).
    UserCoefficient(UserCoefficient),
    /// Forces typed per storey (any code applied by hand).
    UserForces(UserStoreyForces),
}

impl SeismicCode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Asce7_22(_) => "ASCE 7-22",
            Self::En1998_1(_) => "EN 1998-1",
            Self::UserCoefficient(_) => "User coefficient",
            Self::UserForces(_) => "User storey forces",
        }
    }
}

/// The base shear of one direction as the generator last wrote it, for
/// response spectrum cases scaled to it or adding its accidental torsion.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneratedDirection {
    /// 0 = X, 1 = Y.
    pub direction: usize,
    /// Base shear V and seismic weight W (N).
    pub base_shear: f64,
    pub weight: f64,
    /// Equation setting the base shear coefficient (ASCE 7-22 "12.8-3" …),
    /// empty where the code has none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub governing: String,
    /// The base shear coefficient is the code's minimum (ASCE 7-22
    /// 12.9.1.4.2 scales drifts only then).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub minimum: bool,
    /// The pattern holding the accidental torsional moments of this direction
    /// alone (moments for +e), when one was generated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub torsion: Option<PatternId>,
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
    /// Also write the accidental torsion of each direction as its own
    /// pattern when the moments are in the lateral patterns, for response
    /// spectrum cases (with separate torsion patterns they exist anyway).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spectrum_torsion: bool,
    /// Base shear per direction of the last generation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub generated: Vec<GeneratedDirection>,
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
            spectrum_torsion: false,
            generated: Vec::new(),
        }
    }

    /// What the last generation wrote for a direction (0 = X, 1 = Y).
    pub fn generated_direction(&self, direction: usize) -> Option<&GeneratedDirection> {
        self.generated.iter().find(|g| g.direction == direction)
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

    #[test]
    fn new_options_are_left_out_at_their_defaults_and_round_trip() {
        let plain = serde_json::to_string(&Asce7Elf::default()).unwrap();
        assert!(!plain.contains("cs_method") && !plain.contains("strength"), "{plain}");
        // A definition written before the options existed reads with the defaults.
        let old: Asce7Elf = serde_json::from_str(r#"{"sds":1.2,"sd1":0.5,"s1":0.4,"tl":8.0,"r":6.0,"cd":5.0,"omega0":2.5,"rho":1.0,"risk":"II","ie":null,"system":"Other","period":"Approximate"}"#).unwrap();
        assert_eq!(old.cs_method, CsMethod::TwoPeriod);
        assert!(old.strength.is_empty());
        let p = Asce7Elf {
            cs_method: CsMethod::MultiPeriod(MultiPeriodSpectrum { points: vec![[0.0, 0.4], [0.2, 1.0], [10.0, 0.02]], mcer: true }),
            strength: vec![LateralStrength { direction: 1, position: 3.0, strength: 1.0e6, storey: Some("2".into()) }],
            ..Default::default()
        };
        let back: Asce7Elf = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back, p);
        let en = En1998Lf { system: En1998PeriodSystem::TopDisplacement { d: Some([0.05, 0.08]) }, ..Default::default() };
        let back: En1998Lf = serde_json::from_str(&serde_json::to_string(&en).unwrap()).unwrap();
        assert_eq!(back, en);
        let en = En1998Lf { system: En1998PeriodSystem::TopDisplacement { d: None }, ..Default::default() };
        let back: En1998Lf = serde_json::from_str(&serde_json::to_string(&en).unwrap()).unwrap();
        assert_eq!(back, en);
    }
}
