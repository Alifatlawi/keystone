//! Design input for reinforced-concrete frame members (ACI 318-19).

use keystone_core::{FrameId, Material, MaterialId, MaterialKind, Model};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Ultimate concrete compressive strain, ACI 318-19 22.2.2.1.
pub const EPS_CU: f64 = 0.003;
/// Modulus of elasticity of nonprestressed reinforcement, ACI 318-19 20.2.2.2, Pa.
pub const ES: f64 = 200.0e9;
/// Strength reduction factor for shear and torsion, ACI 318-19 Table 21.2.1.
pub const PHI_SHEAR: f64 = 0.75;
/// Strength reduction factor for tension-controlled sections, Table 21.2.2.
pub const PHI_TENSION: f64 = 0.90;

/// How the member is designed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ConcreteMemberType {
    /// Vertical members are columns, all others beams.
    #[default]
    Auto,
    Beam,
    Column,
}

impl ConcreteMemberType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Beam => "Beam",
            Self::Column => "Column",
        }
    }
}

/// Transverse reinforcement of a column; selects the φ factors of
/// ACI 318-19 Table 21.2.2 and the axial limit of 22.4.2.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Confinement {
    #[default]
    Tied,
    Spiral,
}

impl Confinement {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tied => "Tied",
            Self::Spiral => "Spiral",
        }
    }

    /// φ for compression-controlled sections.
    pub fn phi_compression(self) -> f64 {
        match self {
            Self::Tied => 0.65,
            Self::Spiral => 0.75,
        }
    }

    /// Fraction of Po available as the maximum nominal axial strength (22.4.2.1).
    pub fn pn_max_factor(self) -> f64 {
        match self {
            Self::Tied => 0.80,
            Self::Spiral => 0.85,
        }
    }
}

/// Column reinforcement layout. Bar positions are fixed by the layout and
/// the cover; the bar size comes from the longitudinal bar diameter (check)
/// or from the required steel ratio (design).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColumnLayout {
    /// Rectangular section: number of bars along each face parallel to local 3
    /// (the two faces normal to local 2, i.e. across the width) and along each
    /// face parallel to local 2 (across the depth). Corner bars are counted on
    /// both faces, so the total is 2·n3 + 2·n2 − 4.
    Rectangular {
        bars_along_3: usize,
        bars_along_2: usize,
    },
    /// Circular section: bars equally spaced on one circle.
    Circular { bars: usize },
}

/// Column reinforcement mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ColumnMode {
    /// Find the smallest longitudinal steel ratio between 1 % and 8 % of the
    /// gross area that satisfies every combination (the layout is scaled).
    #[default]
    Design,
    /// Check the given layout with bars of the longitudinal bar diameter.
    Check,
}

/// Beam reinforcement mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BeamMode {
    /// Report the required top / bottom steel and stirrups at every station.
    #[default]
    Design,
    /// Check the provided bars ([`BeamBars`]): demand/capacity ratios for
    /// flexure, shear and torsion stirrups (the required steel is still reported).
    Check,
}

impl BeamMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Design => "Design",
            Self::Check => "Check",
        }
    }
}

/// Reinforcement provided in a beam (used in [`BeamMode::Check`]): straight
/// bars along the top and bottom faces over the full length and stirrups of
/// the stirrup diameter of [`ConcreteDesignParams`] at a constant spacing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BeamBars {
    pub top_count: u32,
    pub top_diameter: f64,
    pub bottom_count: u32,
    pub bottom_diameter: f64,
    /// Vertical stirrup legs crossing a shear crack (2 for one closed stirrup).
    pub stirrup_legs: u32,
    /// Stirrup spacing along the beam, m.
    pub stirrup_spacing: f64,
}

impl Default for BeamBars {
    fn default() -> Self {
        Self {
            top_count: 3,
            top_diameter: 0.020,
            bottom_count: 3,
            bottom_diameter: 0.020,
            stirrup_legs: 2,
            stirrup_spacing: 0.150,
        }
    }
}

impl BeamBars {
    fn bar_area(diameter: f64) -> f64 {
        std::f64::consts::PI * diameter * diameter / 4.0
    }

    /// Area of the top bars, m².
    pub fn as_top(&self) -> f64 {
        self.top_count as f64 * Self::bar_area(self.top_diameter)
    }

    /// Area of the bottom bars, m².
    pub fn as_bottom(&self) -> f64 {
        self.bottom_count as f64 * Self::bar_area(self.bottom_diameter)
    }

    /// Stirrup area per unit length (all legs), m²/m, for stirrups of diameter `ds`.
    pub fn av_s(&self, ds: f64) -> f64 {
        self.stirrup_legs as f64 * self.one_leg_s(ds)
    }

    /// One stirrup leg per unit length, m²/m (the closed outer stirrup in torsion).
    pub fn one_leg_s(&self, ds: f64) -> f64 {
        if self.stirrup_spacing > 0.0 {
            Self::bar_area(ds) / self.stirrup_spacing
        } else {
            0.0
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let ok = |v: f64| v > 0.0 && v.is_finite();
        if !ok(self.top_diameter) || !ok(self.bottom_diameter) {
            return Err("beam bar diameters must be positive".into());
        }
        if !ok(self.stirrup_spacing) {
            return Err("stirrup spacing must be positive".into());
        }
        if self.stirrup_legs == 0 {
            return Err("a beam needs at least one stirrup leg".into());
        }
        Ok(())
    }
}

/// Per-member reinforced-concrete design parameters. Lengths in m, stresses in Pa.
///
/// The same parameters serve ACI 318-19 and EN 1992-1-1 (`fy` and `fyt` are
/// the characteristic strengths fyk and fywk there); fields used by one code
/// only say so.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConcreteDesignParams {
    pub member_type: ConcreteMemberType,
    /// Nominal cover to the links per face (see [`NominalCover`]). When
    /// given, the three axis distances below are derived from it, the link
    /// diameter and the bar diameters ([`Self::axis_distances`]). `None` is
    /// the input of files written before the nominal cover existed: the axis
    /// distances are then used as given, so old settings keep their results
    /// exactly. In files ([`ConcreteDesignSettings`]) a missing field reads
    /// as `None`, except for the former default axis distances (60 mm with
    /// Ø10 links and Ø20 bars), which read as the equivalent default nominal
    /// cover of 40 mm and are written in the old form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nominal_cover: Option<NominalCover>,
    /// Axis distance from the top face (local +2) to the centre of the top
    /// bars. Derived from the nominal cover when it is given.
    pub cover_top: f64,
    /// Axis distance from the bottom face (local −2) to the centre of the
    /// bottom bars. Derived from the nominal cover when it is given.
    pub cover_bottom: f64,
    /// Axis distance from the side faces to the centre of the longitudinal
    /// bars; used on every face of a column. Derived from the nominal cover
    /// when it is given.
    pub cover_side: f64,
    /// Longitudinal bar diameter (column bars, beam bars in design mode, axis
    /// distances, torsion geometry).
    pub bar_diameter: f64,
    /// Stirrup / tie / link diameter (axis distances, torsion geometry).
    pub stirrup_diameter: f64,
    /// Yield strength of the longitudinal reinforcement; used when no rebar
    /// grade is referenced (or the referenced material cannot be used).
    pub fy: f64,
    /// Yield strength of the transverse reinforcement; used when no rebar
    /// grade is referenced for the links.
    pub fyt: f64,
    /// Rebar grade of the longitudinal bars: a model material of kind Rebar
    /// whose fy replaces [`Self::fy`] in the design.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rebar_material: Option<MaterialId>,
    /// Rebar grade of the links (transverse bars); its fy replaces [`Self::fyt`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_material: Option<MaterialId>,
    /// Lightweight-concrete modification factor λ (1.0 for normal weight).
    pub lambda: f64,
    /// Apply ACI 318-19 9.6.1.3: the beam minimum need not exceed 4/3 of
    /// the steel required by analysis.
    pub four_thirds_rule: bool,
    /// Largest total tension steel ratio As/(b·d) accepted for a beam before
    /// the section is reported as too small (a practical limit, not a code clause).
    pub beam_rho_max: f64,
    pub column_layout: Option<ColumnLayout>,
    pub column_mode: ColumnMode,
    pub confinement: Confinement,
    /// Effective length factors for buckling about local 3 and local 2.
    pub k33: f64,
    pub k22: f64,
    /// Unsupported lengths as fractions of the member length.
    pub unsupported_ratio_33: f64,
    pub unsupported_ratio_22: f64,
    /// The member belongs to a storey that is not braced against sidesway.
    pub sway: bool,
    /// Sustained-load ratio βdns for EI of non-sway columns (6.6.4.4.4).
    pub beta_dns: f64,
    /// Beams: design the steel or check the provided bars.
    pub beam_mode: BeamMode,
    /// Beams: the provided bars (check mode).
    pub beam_bars: BeamBars,
    /// EN 1992-1-1 only: effective creep ratio φef of columns (5.8.4), used
    /// for λlim (5.8.3.1) and for Kφ of the nominal-curvature method (5.8.8.3).
    pub creep_ratio: f64,
    /// Beams: T- or L-beam flange (rectangular by default; a Tee section
    /// always uses its own flange). Not written while rectangular.
    #[serde(default, skip_serializing_if = "FlangeInput::is_none")]
    pub flange: FlangeInput,
    /// ACI 318-19 9.6.1.2: the beam is statically determinate (a cantilever),
    /// so with the flange in tension As,min uses min(bf, 2·bw) instead of bw.
    #[serde(default, skip_serializing_if = "is_false")]
    pub statically_determinate: bool,
    /// ACI 318-19 only: moment magnification of sway columns (6.6.4.6).
    /// `Off` (the default) uses the analysis moments as they are.
    #[serde(default, skip_serializing_if = "SwayMagnification::is_off")]
    pub sway_magnification: SwayMagnification,
    /// ACI 318-19 only: βds of sway columns, the ratio of the sustained to the
    /// total factored storey shear (6.6.4.6.2, 6.6.3.1.1); 0 for wind and
    /// seismic. Not written while 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub beta_ds: f64,
    /// EN 1992-1-1 only: second-order method of slender columns (5.8.5).
    #[serde(default, skip_serializing_if = "SecondOrderMethod::is_default")]
    pub second_order: SecondOrderMethod,
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// ACI 318-19 6.6.4.6: how the sway moments of columns in sway storeys
/// (`sway`) are magnified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SwayMagnification {
    /// The analysis moments are used as they are (they must come from a
    /// second-order analysis); only a note is given. The behaviour before
    /// sway magnification existed.
    #[default]
    Off,
    /// δs = 1/(1 − Q) from the storey stability index (6.6.4.6.2 (a)); when
    /// it exceeds 1.5, the ΣPc form (b) is used instead.
    StabilityIndex,
    /// δs = 1/(1 − ΣPu/(0.75·ΣPc)) over the storey (6.6.4.6.2 (b)).
    SumPc,
}

impl SwayMagnification {
    pub const ALL: [Self; 3] = [Self::Off, Self::StabilityIndex, Self::SumPc];

    pub fn is_off(&self) -> bool {
        *self == Self::Off
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off (second-order analysis moments)",
            Self::StabilityIndex => "δs from Q (6.6.4.6.2 a)",
            Self::SumPc => "δs from ΣPc (6.6.4.6.2 b)",
        }
    }
}

pub use crate::concrete::en1992::params::SecondOrderMethod;
pub use crate::concrete::flange::FlangeInput;

impl Default for ConcreteDesignParams {
    fn default() -> Self {
        Self {
            member_type: ConcreteMemberType::Auto,
            // cnom = 40 mm with 10 mm links and 20 mm bars: axis distance
            // 40 + (10 + 20/2) = 60 mm on every face, bit for bit the axis
            // distance of the defaults before the nominal cover existed.
            nominal_cover: Some(NominalCover::uniform(0.04)),
            cover_top: 0.06,
            cover_bottom: 0.06,
            cover_side: 0.06,
            bar_diameter: 0.020,
            stirrup_diameter: 0.010,
            fy: 420.0e6,
            fyt: 420.0e6,
            rebar_material: None,
            link_material: None,
            lambda: 1.0,
            four_thirds_rule: true,
            beam_rho_max: 0.04,
            column_layout: None,
            column_mode: ColumnMode::Design,
            confinement: Confinement::Tied,
            k33: 1.0,
            k22: 1.0,
            unsupported_ratio_33: 1.0,
            unsupported_ratio_22: 1.0,
            sway: false,
            beta_dns: 0.6,
            beam_mode: BeamMode::Design,
            beam_bars: BeamBars::default(),
            // An assumed typical value (long-term loads, indoor exposure);
            // set it from the creep coefficient and the load ratio (5.8.4).
            creep_ratio: 2.0,
            flange: FlangeInput::None,
            statically_determinate: false,
            sway_magnification: SwayMagnification::Off,
            beta_ds: 0.0,
            second_order: SecondOrderMethod::NominalCurvature,
        }
    }
}

impl ConcreteDesignParams {
    pub fn validate(&self) -> Result<(), String> {
        let positive = |v: f64, what: &str| {
            if v > 0.0 && v.is_finite() {
                Ok(())
            } else {
                Err(format!("{what} must be positive"))
            }
        };
        match self.nominal_cover {
            Some(c) => {
                positive(c.top, "nominal top cover")?;
                positive(c.bottom, "nominal bottom cover")?;
                positive(c.side, "nominal side cover")?;
            }
            None => {
                positive(self.cover_top, "top cover")?;
                positive(self.cover_bottom, "bottom cover")?;
                positive(self.cover_side, "side cover")?;
            }
        }
        positive(self.bar_diameter, "bar diameter")?;
        positive(self.stirrup_diameter, "stirrup diameter")?;
        positive(self.fy, "fy")?;
        positive(self.fyt, "fyt")?;
        positive(self.k33, "k33")?;
        positive(self.k22, "k22")?;
        positive(self.unsupported_ratio_33, "unsupported length ratio (33)")?;
        positive(self.unsupported_ratio_22, "unsupported length ratio (22)")?;
        positive(self.beam_rho_max, "maximum beam steel ratio")?;
        if !(self.lambda > 0.0 && self.lambda <= 1.0) {
            return Err("λ must be in (0, 1]".into());
        }
        if !(self.beta_dns >= 0.0 && self.beta_dns.is_finite()) {
            return Err("βdns must be zero or positive".into());
        }
        if !(self.creep_ratio >= 0.0 && self.creep_ratio.is_finite()) {
            return Err("φef must be zero or positive".into());
        }
        if self.beam_mode == BeamMode::Check {
            self.beam_bars.validate()?;
        }
        if let FlangeInput::Given { width, thickness } = self.flange {
            positive(width, "effective flange width")?;
            positive(thickness, "flange thickness")?;
        }
        if !(self.beta_ds >= 0.0 && self.beta_ds < 1.0) {
            return Err("βds must be in [0, 1)".into());
        }
        if self.fy / ES > EPS_CU {
            // fy > 600 MPa: the pure-compression point would no longer
            // reach yield at εcu; such grades are outside 20.2.2.4 anyway.
            return Err("fy above 600 MPa is not supported".into());
        }
        match self.column_layout {
            Some(ColumnLayout::Rectangular {
                bars_along_3,
                bars_along_2,
            }) if bars_along_3 < 2 || bars_along_2 < 2 => {
                return Err("a rectangular layout needs at least 2 bars per face".into());
            }
            Some(ColumnLayout::Circular { bars }) if bars < 4 => {
                return Err("a circular layout needs at least 4 bars".into());
            }
            _ => {}
        }
        Ok(())
    }
}

/// Nominal concrete cover per face: the distance from the concrete surface to
/// the surface of the outermost reinforcement, the links (cnom of
/// EN 1992-1-1 4.4.1.1 and Eq. (4.1); the specified cover of ACI 318-19
/// 20.5.1.3, measured to the stirrups, ties or spirals). Lengths in m.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NominalCover {
    /// Top face (local +2).
    pub top: f64,
    /// Bottom face (local −2).
    pub bottom: f64,
    /// Side faces (local ±3); every face of a column.
    pub side: f64,
}

impl NominalCover {
    /// The same cover on every face.
    pub fn uniform(c: f64) -> Self {
        Self { top: c, bottom: c, side: c }
    }
}

/// Where a reinforcement yield strength comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum RebarStrength<'a> {
    /// The numeric value of the parameters (no grade referenced).
    Value(f64),
    /// The fy of the referenced rebar material.
    Grade(&'a Material, f64),
    /// A grade is referenced but cannot be used (missing material, not rebar,
    /// no fy): the numeric value is used; the text says why.
    Fallback(f64, String),
}

impl RebarStrength<'_> {
    pub fn value(&self) -> f64 {
        match self {
            Self::Value(v) | Self::Grade(_, v) | Self::Fallback(v, _) => *v,
        }
    }
}

impl ConcreteDesignParams {
    /// Axis distance a = cnom + Øw + Ø/2 from a face to the centre of a bar of
    /// diameter `bar` inside links of the link diameter (summed as
    /// cnom + (Øw + Ø/2)).
    pub fn axis_distance(&self, cnom: f64, bar: f64) -> f64 {
        cnom + (self.stirrup_diameter + 0.5 * bar)
    }

    /// Diameter of the top bars that sets the top axis distance: the provided
    /// top bars of a beam in check mode, otherwise the bar diameter.
    pub fn top_bar_diameter(&self) -> f64 {
        if self.beam_mode == BeamMode::Check { self.beam_bars.top_diameter } else { self.bar_diameter }
    }

    /// As [`Self::top_bar_diameter`] for the bottom bars.
    pub fn bottom_bar_diameter(&self) -> f64 {
        if self.beam_mode == BeamMode::Check { self.beam_bars.bottom_diameter } else { self.bar_diameter }
    }

    /// Axis distances (top, bottom, side) used by the design: derived from
    /// the nominal cover when it is given, otherwise the stored values.
    pub fn axis_distances(&self) -> [f64; 3] {
        match self.nominal_cover {
            Some(c) => [
                self.axis_distance(c.top, self.top_bar_diameter()),
                self.axis_distance(c.bottom, self.bottom_bar_diameter()),
                self.axis_distance(c.side, self.bar_diameter),
            ],
            None => [self.cover_top, self.cover_bottom, self.cover_side],
        }
    }

    /// The nominal cover equivalent to the current axis distances
    /// (cnom = a − Øw − Ø/2 per face), for converting old settings. A face
    /// comes out zero or negative when its axis distance was smaller than a
    /// link plus half a bar.
    pub fn equivalent_nominal_cover(&self) -> NominalCover {
        let [t, b, s] = self.axis_distances();
        NominalCover {
            top: t - (self.stirrup_diameter + 0.5 * self.top_bar_diameter()),
            bottom: b - (self.stirrup_diameter + 0.5 * self.bottom_bar_diameter()),
            side: s - (self.stirrup_diameter + 0.5 * self.bar_diameter),
        }
    }

    /// Stores the derived axis distances in the three cover fields (so that
    /// files show the values the design uses); call after editing the
    /// nominal cover or a diameter.
    pub fn sync_axis_distances(&mut self) {
        [self.cover_top, self.cover_bottom, self.cover_side] = self.axis_distances();
    }

    /// Effective depths (of the bottom steel, of the top steel) of a beam of
    /// depth `h`: d = h − a, which is h − cnom − Øw − Ø/2 with a nominal cover.
    pub fn effective_depths(&self, h: f64) -> (f64, f64) {
        let [t, b, _] = self.axis_distances();
        (h - b, h - t)
    }

    fn strength(model: &Model, grade: Option<MaterialId>, value: f64) -> RebarStrength<'_> {
        let Some(id) = grade else { return RebarStrength::Value(value) };
        match model.materials.get(id) {
            None => RebarStrength::Fallback(value, "the referenced rebar material no longer exists".into()),
            Some(m) if m.kind != MaterialKind::Rebar => RebarStrength::Fallback(value, format!("material '{}' is not a rebar material", m.name)),
            Some(m) if !(m.fy > 0.0 && m.fy.is_finite()) => RebarStrength::Fallback(value, format!("rebar material '{}' has no yield strength", m.name)),
            Some(m) => RebarStrength::Grade(m, m.fy),
        }
    }

    /// Yield strength of the longitudinal bars and where it comes from.
    pub fn longitudinal_strength<'a>(&self, model: &'a Model) -> RebarStrength<'a> {
        Self::strength(model, self.rebar_material, self.fy)
    }

    /// Yield strength of the links and where it comes from.
    pub fn link_strength<'a>(&self, model: &'a Model) -> RebarStrength<'a> {
        Self::strength(model, self.link_material, self.fyt)
    }

    /// The parameters as the design uses them: axis distances derived from
    /// the nominal cover, fy and fyt from the referenced rebar grades. For
    /// settings without nominal cover and grades this is an exact copy.
    pub fn resolved(&self, model: &Model) -> Self {
        let mut p = *self;
        p.sync_axis_distances();
        p.fy = self.longitudinal_strength(model).value();
        p.fyt = self.link_strength(model).value();
        p
    }

    /// Notes for the design results about the input: a referenced rebar
    /// grade that could not be used.
    pub fn input_notes(&self, model: &Model) -> Vec<String> {
        [("longitudinal bars", self.longitudinal_strength(model)), ("links", self.link_strength(model))]
            .into_iter()
            .filter_map(|(what, s)| match s {
                RebarStrength::Fallback(v, why) => {
                    Some(format!("rebar grade of the {what}: {why}; the value {:.0} MPa of the design parameters is used", v / 1e6))
                }
                _ => None,
            })
            .collect()
    }
}

/// Nominal cover of the defaults (40 mm on every face).
const DEFAULT_NOMINAL_COVER: f64 = 0.04;
/// Axis distance of the defaults before the nominal cover existed (60 mm).
const FORMER_DEFAULT_AXIS: f64 = 0.06;

impl ConcreteDesignParams {
    /// Whether the stored axis distances are the former default (60 mm on
    /// every face) and the default nominal cover of 40 mm gives exactly
    /// them with these diameters. Such parameters mean the same in both
    /// forms, so files keep writing them in the old form.
    fn has_former_default_cover(&self) -> bool {
        let nominal = Self { nominal_cover: Some(NominalCover::uniform(DEFAULT_NOMINAL_COVER)), ..*self };
        [self.cover_top, self.cover_bottom, self.cover_side] == [FORMER_DEFAULT_AXIS; 3] && nominal.axis_distances() == [FORMER_DEFAULT_AXIS; 3]
    }

    /// Reading a file: parameters without a nominal cover keep their axis
    /// distances, except the former defaults, which become the (exactly
    /// equivalent) default nominal cover.
    fn read_from_file(mut self) -> Self {
        if self.nominal_cover.is_none() && self.has_former_default_cover() {
            self.nominal_cover = Some(NominalCover::uniform(DEFAULT_NOMINAL_COVER));
        }
        self
    }

    /// Writing a file: the default nominal cover with the former default
    /// axis distances is written in the old form (no `nominal_cover`), so
    /// files of unchanged models stay as they were.
    fn written_to_file(mut self) -> Self {
        if self.nominal_cover == Some(NominalCover::uniform(DEFAULT_NOMINAL_COVER)) && self.has_former_default_cover() {
            self.nominal_cover = None;
        }
        self
    }
}

/// Model-wide defaults plus per-frame overrides.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(from = "ConcreteDesignSettingsFile", into = "ConcreteDesignSettingsFile")]
pub struct ConcreteDesignSettings {
    pub defaults: ConcreteDesignParams,
    pub overrides: BTreeMap<FrameId, ConcreteDesignParams>,
    /// EN 1992-1-1 Nationally Determined Parameters (model-wide).
    pub ec2: crate::concrete::en1992::Ec2Ndp,
}

/// [`ConcreteDesignSettings`] as stored in files (see
/// [`ConcreteDesignParams::nominal_cover`] for the old form of the cover).
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct ConcreteDesignSettingsFile {
    defaults: ConcreteDesignParams,
    overrides: BTreeMap<FrameId, ConcreteDesignParams>,
    ec2: Ec2NdpInFile,
}

/// [`Ec2Ndp`](crate::concrete::en1992::Ec2Ndp) as stored in model files:
/// γcE (added after the first files were written) is left out while it has
/// its recommended value, so files of unchanged models stay as they were; a
/// missing value reads as the recommended one. NDP set files list every
/// field (see [`crate::common::ndp`]).
#[derive(Default)]
struct Ec2NdpInFile(crate::concrete::en1992::Ec2Ndp);

impl Serialize for Ec2NdpInFile {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let n = &self.0;
        let skip = n.gamma_ce == crate::concrete::en1992::Ec2Ndp::default().gamma_ce;
        let mut s = serializer.serialize_struct("Ec2Ndp", if skip { 20 } else { 21 })?;
        s.serialize_field("gamma_c", &n.gamma_c)?;
        s.serialize_field("gamma_s", &n.gamma_s)?;
        s.serialize_field("alpha_cc", &n.alpha_cc)?;
        s.serialize_field("alpha_ct", &n.alpha_ct)?;
        s.serialize_field("crd_c", &n.crd_c)?;
        s.serialize_field("k1", &n.k1)?;
        s.serialize_field("cot_theta_min", &n.cot_theta_min)?;
        s.serialize_field("cot_theta_max", &n.cot_theta_max)?;
        s.serialize_field("nu_coefficient", &n.nu_coefficient)?;
        s.serialize_field("rho_w_min", &n.rho_w_min)?;
        s.serialize_field("as_min_fctm", &n.as_min_fctm)?;
        s.serialize_field("as_min_floor", &n.as_min_floor)?;
        s.serialize_field("as_max", &n.as_max)?;
        s.serialize_field("col_as_min_axial", &n.col_as_min_axial)?;
        s.serialize_field("col_as_min_floor", &n.col_as_min_floor)?;
        s.serialize_field("col_as_max", &n.col_as_max)?;
        s.serialize_field("theta_0", &n.theta_0)?;
        s.serialize_field("lambda_lim", &n.lambda_lim)?;
        s.serialize_field("xu_d_max", &n.xu_d_max)?;
        s.serialize_field("xu_d_max_high", &n.xu_d_max_high)?;
        if skip {
            s.skip_field("gamma_ce")?;
        } else {
            s.serialize_field("gamma_ce", &n.gamma_ce)?;
        }
        s.end()
    }
}

impl<'de> Deserialize<'de> for Ec2NdpInFile {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        crate::concrete::en1992::Ec2Ndp::deserialize(d).map(Self)
    }
}

impl From<ConcreteDesignSettingsFile> for ConcreteDesignSettings {
    fn from(f: ConcreteDesignSettingsFile) -> Self {
        Self {
            defaults: f.defaults.read_from_file(),
            overrides: f.overrides.into_iter().map(|(k, p)| (k, p.read_from_file())).collect(),
            ec2: f.ec2.0,
        }
    }
}

impl From<ConcreteDesignSettings> for ConcreteDesignSettingsFile {
    fn from(s: ConcreteDesignSettings) -> Self {
        Self {
            defaults: s.defaults.written_to_file(),
            overrides: s.overrides.into_iter().map(|(k, p)| (k, p.written_to_file())).collect(),
            ec2: Ec2NdpInFile(s.ec2),
        }
    }
}

impl ConcreteDesignSettings {
    pub fn params_for(&self, frame: FrameId) -> &ConcreteDesignParams {
        self.overrides.get(&frame).unwrap_or(&self.defaults)
    }
}

/// Material constants used by the design equations (SI).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ConcreteMaterial {
    /// Specified compressive strength f'c, Pa.
    pub fc: f64,
    /// Concrete modulus Ec (from the model material), Pa.
    pub ec: f64,
    pub fy: f64,
    pub fyt: f64,
    pub lambda: f64,
    /// Stress-block depth factor β1.
    pub beta1: f64,
}

impl ConcreteMaterial {
    pub fn new(fc: f64, ec: f64, fy: f64, fyt: f64, lambda: f64) -> Self {
        Self {
            fc,
            ec,
            fy,
            fyt,
            lambda,
            beta1: beta1(fc),
        }
    }

    /// Yield strain of the longitudinal steel, εty = fy/Es.
    pub fn eps_ty(&self) -> f64 {
        self.fy / ES
    }

    /// √f'c in MPa, capped at 8.3 MPa for shear and torsion (22.5.3.1, 22.7.2.1).
    pub fn sqrt_fc_mpa_shear(&self) -> f64 {
        (self.fc / 1.0e6).sqrt().min(8.3)
    }

    /// Transverse yield strength limited to 420 MPa for shear and torsion (20.2.2.4).
    pub fn fyt_shear(&self) -> f64 {
        self.fyt.min(420.0e6)
    }
}

/// Stress-block depth factor β1 (ACI 318-19 22.2.2.4.3): 0.85 up to
/// 28 MPa, reduced by 0.05 per 7 MPa above that, not below 0.65.
pub fn beta1(fc: f64) -> f64 {
    let mpa = fc / 1.0e6;
    (0.85 - 0.05 * (mpa - 28.0) / 7.0).clamp(0.65, 0.85)
}

/// Strength reduction factor from the net tensile strain εt (ACI 318-19
/// Table 21.2.2): compression-controlled up to εty, tension-controlled from
/// εty + 0.003, linear in between.
pub fn phi_from_strain(eps_t: f64, eps_ty: f64, confinement: Confinement) -> f64 {
    let phi_c = confinement.phi_compression();
    if eps_t <= eps_ty {
        phi_c
    } else if eps_t >= eps_ty + 0.003 {
        PHI_TENSION
    } else {
        phi_c + (PHI_TENSION - phi_c) * (eps_t - eps_ty) / 0.003
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::concrete::en1992::Ec2Ndp;

    #[test]
    fn ec2_ndps_in_files_list_every_field() {
        // With a changed γcE the file form is the NDP type's own form ...
        let n = Ec2Ndp { gamma_ce: 1.35, gamma_c: 1.45, ..Ec2Ndp::default() };
        assert_eq!(serde_json::to_string(&Ec2NdpInFile(n)).unwrap(), serde_json::to_string(&n).unwrap());
        // ... and with the recommended γcE the same less that field.
        let d = Ec2Ndp::default();
        let full = serde_json::to_string(&d).unwrap();
        assert_eq!(serde_json::to_string(&Ec2NdpInFile(d)).unwrap(), full.replace(",\"gamma_ce\":1.2", ""));
        let back: Ec2NdpInFile = serde_json::from_str(&serde_json::to_string(&Ec2NdpInFile(d)).unwrap()).unwrap();
        assert_eq!(back.0, d);
    }
}
