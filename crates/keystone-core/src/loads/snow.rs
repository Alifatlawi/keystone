//! Snow load definitions saved with the model (snow on roofs).
//!
//! These are the inputs only: the code and its site parameters, the roofs
//! (the areas, floor load areas and frames that carry the snow), and the
//! patterns and cases the generator created. The code rules (EN 1991-1-3,
//! ASCE 7-22 Chapter 7) that turn a definition into loads, and the writing
//! of the loads, live in `keystone_loads::snow`.
//!
//! The generated patterns are ordinary [`crate::PatternType::Snow`] patterns
//! (one per load arrangement: undrifted, drifted, balanced, unbalanced,
//! minimum); [`SnowLoads::patterns`] marks them as generated, so running the
//! generator again replaces their loads instead of adding new patterns.
//! Snow acts per horizontal projection: areas get projected area loads,
//! frames projected frame loads. All values are SI (m, Pa).

use crate::ids::{AreaId, CaseId, FrameId, LoadAreaId, PatternId};
use serde::{Deserialize, Serialize};

/// EN 1991-1-3 inputs (Section 5; recommended values unless given).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct En1991Snow {
    /// Characteristic value of the snow load on the ground sk (Pa), from the
    /// National Annex for the site (no maps are built in).
    pub sk: f64,
    /// Exposure coefficient Ce (5.2(7), Table 5.1: windswept 0.8, normal
    /// 1.0, sheltered 1.2 recommended; the National Annex may differ).
    pub ce: f64,
    /// Thermal coefficient Ct (5.2(8)), 1.0 unless justified.
    pub ct: f64,
    /// μ1(0°) of Table 5.2 as amended by A1:2015 (monopitch and flat roofs;
    /// nationally determined, recommended 0.8, at least 0.8).
    pub mu1_0: f64,
    /// Altitude of the site above sea level (m): above 1000 m the snow
    /// combination factors of EN 1990 Table A1.1 are the higher ones.
    pub altitude: f64,
    /// Finland, Iceland, Norway or Sweden (the higher ψ factors at any altitude).
    pub nordic: bool,
    /// Upper value of the shape coefficient μ4 of cylindrical roofs
    /// (5.3.5(1) NOTE 1 as amended by A1:2015: nationally determined,
    /// recommended 2.0).
    pub mu4_max: f64,
    /// The coefficient k of snow overhanging the edge of a roof given by the
    /// National Annex (6.3(2) NOTE); `None`: the recommended k = 3/d ≤ d·γ.
    /// Not written when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overhang_k: Option<f64>,
}

impl Default for En1991Snow {
    fn default() -> Self {
        Self { sk: 1000.0, ce: 1.0, ct: 1.0, mu1_0: 0.8, altitude: 0.0, nordic: false, mu4_max: 2.0, overhang_k: None }
    }
}

impl En1991Snow {
    /// The site class for the combination factors (EN 1990 Table A1.1).
    pub fn site(&self) -> crate::SnowSite {
        if self.nordic || self.altitude > 1000.0 { crate::SnowSite::High } else { crate::SnowSite::Low }
    }
}

/// ASCE 7-22 Chapter 7 inputs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Asce7Snow {
    /// Ground snow load pg (Pa) for the risk category, from the ASCE Hazard
    /// Tool (7.2); strength level, no importance factor. No maps are built in.
    pub pg: f64,
    /// Risk category I to IV (1–4): the cap pm,max of the minimum snow
    /// load (Table 7.3-4) and the rain-on-snow trigger (7.10).
    pub risk_category: u8,
    /// Exposure factor Ce (Table 7.3-1).
    pub ce: f64,
    /// Thermal factor Ct (Tables 7.3-2 and 7.3-3).
    pub ct: f64,
    /// Winter wind parameter W2 (Figure 7.6-1, from the ASCE Hazard Tool):
    /// the share of time the wind is above 10 mph from October to April,
    /// for the drift height of Eq. 7.6-1.
    pub w2: f64,
    /// Generate the minimum snow load of 7.3.3 as its own pattern where it applies.
    pub minimum: bool,
    /// Generate the unbalanced loads of 7.6.1 for gable roofs.
    pub unbalanced: bool,
    /// Add the rain-on-snow surcharge of 7.10 to the balanced load where it applies.
    pub rain_on_snow: bool,
}

impl Default for Asce7Snow {
    fn default() -> Self {
        Self { pg: 1500.0, risk_category: 2, ce: 1.0, ct: 1.0, w2: 0.5, minimum: true, unbalanced: true, rain_on_snow: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SnowCode {
    En1991_1_3(En1991Snow),
    Asce7_22(Asce7Snow),
}

impl SnowCode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::En1991_1_3(_) => "EN 1991-1-3",
            Self::Asce7_22(_) => "ASCE 7-22",
        }
    }
}

/// Plan direction of a roof's ridge and eaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RidgeAxis {
    /// Found from the roof's geometry.
    #[default]
    Auto,
    /// Ridge parallel to global X (the slopes fall towards ±Y).
    X,
    /// Ridge parallel to global Y (the slopes fall towards ±X).
    Y,
}

impl RidgeAxis {
    pub const ALL: [RidgeAxis; 3] = [Self::Auto, Self::X, Self::Y];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::X => "Along X",
            Self::Y => "Along Y",
        }
    }
}

/// One roof: flat, monopitch or duopitch, found from the geometry of the
/// objects that carry its snow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SnowRoof {
    pub name: String,
    /// Shell areas that get area loads (per plan area).
    pub areas: Vec<AreaId>,
    /// Floor load areas that get loads (per plan area) and carry them to their beams.
    pub load_areas: Vec<LoadAreaId>,
    /// Frames (rafters along the slope, purlins along the ridge) that get
    /// line loads of the snow on their tributary width.
    pub frames: Vec<FrameId>,
    /// Tributary width of the frames (m): the spacing of the rafters or purlins.
    pub frame_width: f64,
    pub ridge: RidgeAxis,
    /// Snow fences, snow guards or a parapet at the eaves keep the snow from
    /// sliding off (EN 1991-1-3 5.3.2(2), 5.3.3(3): μ1 not below 0.8;
    /// ASCE 7-22 7.4: the slippery-surface curve does not apply).
    pub obstructed: bool,
    /// Unobstructed slippery surface (metal, slate, glass, membranes with
    /// smooth surfaces; ASCE 7-22 7.4): the slippery-surface curves of
    /// Figure 7.4-1(b), (c) (for Ct above 1.1).
    pub slippery: bool,
    /// ASCE 7-22 7.6.1: simply supported prismatic members span from ridge
    /// to eave (with W ≤ 20 ft the unbalanced load is pg on the leeward side only).
    pub simple_rafters: bool,
    /// The roof abuts a taller construction work along one eave (drift at
    /// an abrupt change of height). Not written when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<RoofStep>,
    /// Parapets along the roof's edges and projections on it (drifts at
    /// obstructions: EN 1991-1-3 6.2, ASCE 7-22 7.8). Not written when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub obstructions: Vec<Obstruction>,
    /// ASCE 7-22 7.5 partial loads on continuous members. Not written when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partial: Option<PartialLoading>,
    /// Edges (eaves) of the roof where snow overhangs it, cantilevered
    /// beyond the walls (EN 1991-1-3 6.3: a line load se at the edge). Not
    /// written when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub overhang: Vec<RoofEdge>,
    /// Snow guards, snow fences or other obstacles that hold sliding snow
    /// (EN 1991-1-3 6.4: a line load Fs at each guard). Not written when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub guards: Vec<SnowGuard>,
    /// Wind directions of the unbalanced loads on a dome (ASCE 7-22 7.6.4),
    /// evenly spaced round the axis starting from +X (1 to 16). Not written
    /// at the default of 4.
    #[serde(skip_serializing_if = "is_default_directions")]
    pub dome_directions: u8,
}

/// The default number of wind directions on a dome.
pub const DOME_DIRECTIONS: u8 = 4;

fn is_default_directions(n: &u8) -> bool {
    *n == DOME_DIRECTIONS
}

/// A snow guard (snow fence or another obstacle on which snow sliding
/// down the roof comes to rest), running parallel to an eave of the roof
/// (EN 1991-1-3 6.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SnowGuard {
    /// The eave (an edge of the roof's plan) the slope with the guard falls to.
    pub edge: RoofEdge,
    /// Plan distance of the guard from that edge (m); 0: at the eave.
    pub offset: f64,
}

impl Default for SnowGuard {
    fn default() -> Self {
        Self { edge: RoofEdge::MinY, offset: 0.0 }
    }
}

/// An edge of a roof's plan rectangle (global axes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RoofEdge {
    #[default]
    MinX,
    MaxX,
    MinY,
    MaxY,
}

impl RoofEdge {
    pub const ALL: [RoofEdge; 4] = [Self::MinX, Self::MaxX, Self::MinY, Self::MaxY];

    pub fn label(self) -> &'static str {
        match self {
            Self::MinX => "−X edge",
            Self::MaxX => "+X edge",
            Self::MinY => "−Y edge",
            Self::MaxY => "+Y edge",
        }
    }

    /// Global plan axis normal to the edge (0 = X, 1 = Y) and whether it is the high end.
    pub fn axis_and_end(self) -> (usize, bool) {
        match self {
            Self::MinX => (0, false),
            Self::MaxX => (0, true),
            Self::MinY => (1, false),
            Self::MaxY => (1, true),
        }
    }
}

/// What obstructs the snow on a roof.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ObstructionKind {
    /// A parapet (or a wall) along an edge of the roof: the drift forms on the roof side.
    Parapet(RoofEdge),
    /// A projection on the roof (a rooftop unit, a penthouse) with its plan
    /// rectangle (opposite corners, global X and Y): drifts form along its sides.
    Projection { from: [f64; 2], to: [f64; 2] },
}

/// A parapet or a projection that makes snow drift on a roof (EN 1991-1-3
/// 6.2, ASCE 7-22 7.8).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Obstruction {
    pub kind: ObstructionKind,
    /// Height of the parapet or projection above the roof surface (m).
    pub h: f64,
}

impl Default for Obstruction {
    fn default() -> Self {
        Self { kind: ObstructionKind::Parapet(RoofEdge::MinX), h: 1.0 }
    }
}

/// ASCE 7-22 7.5 partial loads: continuous members (purlins, beams, slabs
/// continuous over supports) loaded span by span with the balanced load or
/// half of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PartialLoading {
    /// The continuous members run along global X (else along global Y).
    pub along_x: bool,
    /// Lines of supports across the members (the global coordinate along
    /// them) between the roof's ends. Empty: the ends of the roof's frames
    /// that run along the members.
    pub supports: Vec<f64>,
}

impl Default for PartialLoading {
    fn default() -> Self {
        Self { along_x: true, supports: Vec::new() }
    }
}

/// A lower roof abutting a taller part (EN 1991-1-3 5.3.6, ASCE 7-22 7.7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoofStep {
    /// The taller part is at the high end of the coordinate across the
    /// ridge (+X or +Y edge); otherwise at the low end.
    pub at_end: bool,
    /// Height difference h from the lower roof to the top of the taller part (m).
    pub h: f64,
    /// Plan width b1 of the upper roof across the step (m); ASCE 7-22: the
    /// upper roof length lu for the leeward drift.
    pub b1: f64,
    /// Shape coefficient μs of snow sliding off the upper roof at the
    /// step: 0 when the upper roof's pitch is 15° or less (5.3.6(1));
    /// otherwise from 50 % of the upper slope's total load, an input.
    pub mu_s: f64,
    /// The upper roof, when it is another roof of the definition: snow
    /// sliding off it onto this roof (ASCE 7-22 7.9; for EN 1991-1-3 the
    /// load μs is derived from, 5.3.6(1)). Not written when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upper_roof: Option<String>,
}

impl Default for RoofStep {
    fn default() -> Self {
        Self { at_end: false, h: 3.0, b1: 10.0, mu_s: 0.0, upper_roof: None }
    }
}

impl Default for SnowRoof {
    fn default() -> Self {
        Self {
            name: "R1".into(),
            areas: Vec::new(),
            load_areas: Vec::new(),
            frames: Vec::new(),
            frame_width: 1.0,
            ridge: RidgeAxis::Auto,
            obstructed: false,
            slippery: false,
            simple_rafters: false,
            step: None,
            obstructions: Vec::new(),
            partial: None,
            overhang: Vec::new(),
            guards: Vec::new(),
            dome_directions: DOME_DIRECTIONS,
        }
    }
}

impl SnowRoof {
    /// True when the roof has no object to load.
    pub fn is_empty(&self) -> bool {
        self.areas.is_empty() && self.load_areas.is_empty() && self.frames.is_empty()
    }
}

/// An automatic snow load definition and the patterns and cases it made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnowLoads {
    pub code: SnowCode,
    pub roofs: Vec<SnowRoof>,
    /// Start of the generated pattern names ("S" gives S, S-ii, …).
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

impl SnowLoads {
    pub fn new(code: SnowCode) -> Self {
        Self { code, roofs: vec![SnowRoof::default()], prefix: "S".into(), create_cases: true, patterns: Vec::new(), cases: Vec::new() }
    }

    pub fn is_generated_pattern(&self, id: PatternId) -> bool {
        self.patterns.contains(&id)
    }

    pub fn is_generated_case(&self, id: CaseId) -> bool {
        self.cases.contains(&id)
    }

    /// Forgets deleted areas, load areas and frames.
    pub fn retain_objects(&mut self, areas: impl Fn(AreaId) -> bool, load_areas: impl Fn(LoadAreaId) -> bool, frames: impl Fn(FrameId) -> bool) {
        for r in &mut self.roofs {
            r.areas.retain(|&a| areas(a));
            r.load_areas.retain(|&a| load_areas(a));
            r.frames.retain(|&f| frames(f));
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
        assert!(!plain.contains("\"snow\""), "no snow key in files without a definition");
        let (p, c) = m.add_pattern_with_case("S", PatternType::Snow, 0.0);
        let mut s = SnowLoads::new(SnowCode::En1991_1_3(En1991Snow { sk: 850.0, altitude: 1200.0, ..Default::default() }));
        let f = m.frames.first_id().unwrap();
        s.roofs[0].frames = vec![f];
        s.roofs[0].frame_width = 4.5;
        s.roofs[0].step = Some(RoofStep { at_end: true, ..Default::default() });
        s.roofs[0].overhang = vec![RoofEdge::MaxY];
        s.roofs[0].guards = vec![SnowGuard { edge: RoofEdge::MinY, offset: 1.5 }];
        s.patterns = vec![p];
        s.cases = vec![c];
        m.snow = Some(s);
        let text = serde_json::to_string(&m).unwrap();
        let back: Model = serde_json::from_str(&text).unwrap();
        assert_eq!(back, m);
        // New options are left out of files at their defaults.
        let plain_roof = serde_json::to_string(&SnowRoof::default()).unwrap();
        assert!(!plain_roof.contains("overhang") && !plain_roof.contains("guards") && !plain_roof.contains("dome"), "{plain_roof}");
        assert!(!serde_json::to_string(&En1991Snow::default()).unwrap().contains("overhang_k"));
        let old: Model = serde_json::from_str(&plain).unwrap();
        assert!(old.snow.is_none());
        m.delete_case(c);
        m.delete_pattern(p);
        m.delete_frames(&[f].into());
        let s = m.snow.as_ref().unwrap();
        assert!(s.patterns.is_empty() && s.cases.is_empty() && s.roofs[0].frames.is_empty());
        assert_eq!(s.code.label(), "EN 1991-1-3");
        let SnowCode::En1991_1_3(en) = &s.code else { unreachable!() };
        assert_eq!(en.site(), crate::SnowSite::High);
        m.snow = Some(SnowLoads::new(SnowCode::Asce7_22(Asce7Snow { pg: 1436.0, ct: 1.1, ..Default::default() })));
        let back: Model = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(back, m);
    }
}
