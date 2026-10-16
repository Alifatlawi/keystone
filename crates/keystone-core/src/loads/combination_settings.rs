//! Saved settings of the combination wizard (Define › Combination wizard…):
//! the combination standard, its design situations and options, the
//! nationally determined factors, how each load case enters (category,
//! signs, action group, seismic direction) and which combinations the wizard
//! made. With them the wizard reopens as it was left and "Regenerate"
//! reproduces the same combinations (RFEM keeps its combination wizards as
//! saved objects in the same way).
//!
//! Only data lives here; the code rules that turn the settings into
//! combinations are in `keystone_loads::combinations`.

use crate::ids::{CaseId, ComboId};
use crate::loads::ActionCategory;
use crate::loads::ImposedCategory;
use crate::loads::SnowSite;
use serde::{Deserialize, Serialize};

/// The standard the combinations follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CombinationCode {
    #[default]
    En1990,
    Asce7,
}

impl CombinationCode {
    pub fn label(self) -> &'static str {
        match self {
            Self::En1990 => "EN 1990",
            Self::Asce7 => "ASCE 7-22",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Psi {
    pub psi0: f64,
    pub psi1: f64,
    pub psi2: f64,
}

impl Psi {
    pub const fn new(psi0: f64, psi1: f64, psi2: f64) -> Self {
        Self { psi0, psi1, psi2 }
    }
}

/// Partial and combination factors of EN 1990 (recommended values by default).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct En1990Params {
    pub gamma_g_sup: f64,
    pub gamma_g_inf: f64,
    pub gamma_q: f64,
    pub gamma_p: f64,
    pub xi: f64,
    /// Table A1.1 imposed loads A..H.
    pub imposed: [Psi; 8],
    pub snow_low: Psi,
    pub snow_high: Psi,
    pub wind: Psi,
    pub temperature: Psi,
    pub other: Psi,
}

impl Default for En1990Params {
    /// EN 1990:2002+A1:2005 Table A1.1 and Table A1.2(B) recommended values.
    fn default() -> Self {
        Self {
            gamma_g_sup: 1.35,
            gamma_g_inf: 1.0,
            gamma_q: 1.5,
            gamma_p: 1.0,
            xi: 0.85,
            imposed: [
                Psi::new(0.7, 0.5, 0.3),
                Psi::new(0.7, 0.5, 0.3),
                Psi::new(0.7, 0.7, 0.6),
                Psi::new(0.7, 0.7, 0.6),
                Psi::new(1.0, 0.9, 0.8),
                Psi::new(0.7, 0.7, 0.6),
                Psi::new(0.7, 0.5, 0.3),
                Psi::new(0.0, 0.0, 0.0),
            ],
            snow_low: Psi::new(0.5, 0.2, 0.0),
            snow_high: Psi::new(0.7, 0.5, 0.2),
            wind: Psi::new(0.6, 0.2, 0.0),
            temperature: Psi::new(0.6, 0.5, 0.0),
            other: Psi::new(0.7, 0.5, 0.3),
        }
    }
}

impl En1990Params {
    /// The combination factors that apply to a variable action category
    /// (ASCE live is treated as category B, roof live as category H).
    pub fn psi(&self, cat: ActionCategory) -> Psi {
        match cat {
            ActionCategory::Imposed(c) => self.imposed[c.index()],
            ActionCategory::Live => self.imposed[ImposedCategory::B.index()],
            ActionCategory::RoofLive => self.imposed[ImposedCategory::H.index()],
            ActionCategory::Snow(SnowSite::Low) => self.snow_low,
            ActionCategory::Snow(SnowSite::High) => self.snow_high,
            ActionCategory::Wind => self.wind,
            ActionCategory::Temperature => self.temperature,
            _ => self.other,
        }
    }

    /// The editable psi rows, labelled as in Table A1.1.
    pub fn psi_rows_mut(&mut self) -> Vec<(String, &mut Psi)> {
        let mut rows: Vec<(String, &mut Psi)> = Vec::new();
        for (c, p) in ImposedCategory::ALL.iter().zip(self.imposed.iter_mut()) {
            rows.push((format!("Imposed {}", c.description()), p));
        }
        rows.push(("Snow, altitude <= 1000 m".into(), &mut self.snow_low));
        rows.push(("Snow, altitude > 1000 m or Nordic".into(), &mut self.snow_high));
        rows.push(("Wind".into(), &mut self.wind));
        rows.push(("Temperature".into(), &mut self.temperature));
        rows.push(("Other variable".into(), &mut self.other));
        rows
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UlsMethod {
    /// Expression 6.10.
    #[default]
    Eq610,
    /// 6.10a and 6.10b together.
    Eq610ab,
}

/// How separate seismic cases of the two horizontal directions are combined
/// (EN 1998-1 4.3.3.5.1; ASCE 7-22 12.5.1.2, required by 12.5.3 and 12.5.4
/// for the structures they list).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SeismicDirections {
    /// Each direction on its own (one seismic case at a time).
    #[default]
    Alternatives,
    /// 100 % of one direction plus 30 % of the other, both ways
    /// (EN 1998-1 4.3.3.5.1(3), expressions 4.18 and 4.19; ASCE 7-22 12.5.1.2
    /// orthogonal directional combination procedure).
    Percent30,
    /// Square root of the sum of the squares of the two directions
    /// (EN 1998-1 4.3.3.5.1(2); not an ASCE 7 procedure).
    Srss,
}

impl SeismicDirections {
    pub const ALL: [SeismicDirections; 3] = [Self::Alternatives, Self::Percent30, Self::Srss];

    pub fn label(self) -> &'static str {
        match self {
            Self::Alternatives => "Each direction alone",
            Self::Percent30 => "100 % + 30 % of the other direction",
            Self::Srss => "SRSS of the two directions",
        }
    }
}

/// Horizontal direction of a seismic case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PlanDirection {
    X,
    Y,
}

impl PlanDirection {
    pub fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct En1990Options {
    pub params: En1990Params,
    pub uls_method: UlsMethod,
    /// ULS persistent and transient situations (STR).
    pub persistent: bool,
    /// Seismic situation, expression 6.12b.
    pub seismic: bool,
    /// Accidental situation, expression 6.11b.
    pub accidental: bool,
    pub sls_characteristic: bool,
    pub sls_frequent: bool,
    pub sls_quasi_permanent: bool,
    /// Add the favourable permanent action (gamma_G,inf) variants with wind leading.
    pub favourable_permanent: bool,
    /// Use psi_1 (true) or psi_2 for the leading variable action in the accidental situation.
    pub accidental_frequent_leading: bool,
    /// Enumerate every subset of accompanying actions instead of all present.
    pub all_subsets: bool,
    /// Combination of separate seismic cases of the two directions.
    pub seismic_directions: SeismicDirections,
    pub max_combos: usize,
}

impl Default for En1990Options {
    fn default() -> Self {
        Self {
            params: En1990Params::default(),
            uls_method: UlsMethod::Eq610,
            persistent: true,
            seismic: true,
            accidental: true,
            sls_characteristic: true,
            sls_frequent: true,
            sls_quasi_permanent: true,
            favourable_permanent: true,
            accidental_frequent_leading: true,
            all_subsets: false,
            seismic_directions: SeismicDirections::Alternatives,
            max_combos: 500,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Asce7Options {
    /// Strength design (LRFD) combinations, sections 2.3.1 and 2.3.6.
    pub lrfd: bool,
    /// Allowable stress design combinations, sections 2.4.1 and 2.4.5.
    pub asd: bool,
    /// Design spectral acceleration SDS for the vertical seismic effect 0.2 SDS D.
    pub sds: f64,
    /// Redundancy factor rho applied to the seismic action.
    pub rho: f64,
    /// Load factor on L in LRFD combinations 3, 4 and 6 (1.0; 0.5 where permitted).
    pub live_factor: f64,
    pub max_combos: usize,
    /// Add the notional loads to every combination, not only to the
    /// gravity-only ones (AISC 360-16 C2.2b(4): required when the ratio of
    /// second-order to first-order drift exceeds 1.7, and wanted with the
    /// τb = 1 option of C2.3(c)).
    pub notional_in_all: bool,
    /// Overstrength factor Ω0: also generate the seismic combinations with
    /// the seismic load effect including overstrength, Emh = Ω0·QE in place of
    /// ρ·QE (12.4.3), as their own groups ("LRFD Ω0", "ASD Ω0") for the
    /// elements the code requires them for.
    pub overstrength: Option<f64>,
    /// Combination of separate seismic cases of the two directions.
    pub seismic_directions: SeismicDirections,
}

impl Default for Asce7Options {
    fn default() -> Self {
        Self {
            lrfd: true,
            asd: true,
            sds: 0.0,
            rho: 1.0,
            live_factor: 1.0,
            max_combos: 500,
            notional_in_all: false,
            overstrength: None,
            seismic_directions: SeismicDirections::Alternatives,
        }
    }
}

/// How the load cases of one action group act.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ActionRelation {
    /// The cases act together as one action (parts of one live load).
    #[default]
    Together,
    /// Only one of the cases acts at a time (wind directions, live load
    /// arrangements).
    Alternatives,
}

impl ActionRelation {
    pub const ALL: [ActionRelation; 2] = [Self::Together, Self::Alternatives];

    pub fn label(self) -> &'static str {
        match self {
            Self::Together => "act together",
            Self::Alternatives => "alternatives",
        }
    }
}

/// A named group of load cases forming one action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionGroup {
    pub name: String,
    pub relation: ActionRelation,
}

/// How one load case enters the generated combinations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaseAction {
    pub case: CaseId,
    /// The category used for this case. For a static case that applies one
    /// pattern the pattern's category wins (it is the one source of truth);
    /// this value then only records what the wizard last used.
    pub category: ActionCategory,
    /// Generate the case with both signs.
    pub both_signs: bool,
    /// Use the case at all.
    pub include: bool,
    /// Name of the action group (see [`CombinationSettings::groups`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Horizontal direction of a seismic case, for the directional combination.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<PlanDirection>,
}

/// The saved state of the combination wizard.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CombinationSettings {
    pub code: CombinationCode,
    pub en1990: En1990Options,
    pub asce7: Asce7Options,
    /// Add one envelope combination per group (ULS, SLS / LRFD, ASD).
    pub envelope: bool,
    /// Per-case choices, in case order. Cases without an entry take their
    /// defaults (category of their pattern, signs by category, included).
    pub actions: Vec<CaseAction>,
    /// Action groups referred to by [`CaseAction::group`].
    pub groups: Vec<ActionGroup>,
    /// The combinations the wizard added last (replaced by "Regenerate").
    pub generated: Vec<ComboId>,
}

impl Default for CombinationSettings {
    fn default() -> Self {
        Self {
            code: CombinationCode::En1990,
            en1990: En1990Options::default(),
            asce7: Asce7Options::default(),
            envelope: true,
            actions: Vec::new(),
            groups: Vec::new(),
            generated: Vec::new(),
        }
    }
}

impl CombinationSettings {
    pub fn new(code: CombinationCode) -> Self {
        Self { code, ..Default::default() }
    }

    /// ASCE 7-22 strength design (LRFD) only: what the templates use.
    pub fn asce7_lrfd() -> Self {
        Self { code: CombinationCode::Asce7, asce7: Asce7Options { asd: false, ..Default::default() }, ..Default::default() }
    }

    pub fn action(&self, case: CaseId) -> Option<&CaseAction> {
        self.actions.iter().find(|a| a.case == case)
    }

    pub fn group(&self, name: &str) -> Option<&ActionGroup> {
        self.groups.iter().find(|g| g.name == name)
    }

    /// Forgets a deleted case.
    pub fn remove_case(&mut self, case: CaseId) {
        self.actions.retain(|a| a.case != case);
    }

    /// Forgets a deleted combination.
    pub fn remove_combo(&mut self, combo: ComboId) {
        self.generated.retain(|&c| c != combo);
    }

    /// The seismic direction rule of the selected code.
    pub fn seismic_directions(&self) -> SeismicDirections {
        match self.code {
            CombinationCode::En1990 => self.en1990.seismic_directions,
            CombinationCode::Asce7 => self.asce7.seismic_directions,
        }
    }
}
