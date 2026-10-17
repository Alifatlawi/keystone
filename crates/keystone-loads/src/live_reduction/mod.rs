//! Live load reduction per member (ASCE 7-22 4.7 and 4.8, EN 1991-1-1
//! 6.3.1.2(10)/(11)), as a factor on the member forces of the live load
//! cases in design. The analysis is not changed.
//!
//! [`compute`] finds, for every column and beam of the model:
//! * the tributary floor area it carries, from the floor load areas and the
//!   shell areas that carry reducible live loads ([`tributary`]): beams take
//!   what the load areas send them for a unit pressure (the same one-way,
//!   two-way or tributary method that distributes the loads; shell slabs as
//!   two-way panels), columns the part of each floor nearer to them than to
//!   any other column, wall or support (plan Voronoi cells), summed over the
//!   floors from the column's top upwards along its column line;
//! * the number of floors it supports and the largest live load on them;
//! * the reduction factor of the chosen code, with its calculation trace.
//!
//! Per member, the engineer can give the area, the number of floors, KLL or
//! the factor itself ([`MemberInput`]). The cases whose forces are reduced
//! are the linear static cases made only of reducible live patterns
//! ([`CaseUse`]); cases that mix them with other loads are left unreduced
//! (with a note), since the share of the live load in their results is not
//! known.

pub mod asce7;
pub mod en1991_1_1;
mod tributary;

#[cfg(test)]
mod tests;

use crate::trace::{TraceSection, TraceUnit};
use keystone_core::{ActionCategory, CaseId, FrameId, ImposedCategory, LoadCaseKind, Model, PatternId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use tributary::{MemberRole, Tributary, tributaries};

/// The code whose reduction rules apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReductionCode {
    /// ASCE 7-22 4.7 (floors) and 4.8.2 (ordinary roofs).
    #[default]
    Asce7_22,
    /// EN 1991-1-1 6.3.1.2(10) αA and 6.3.1.2(11) αn (recommended values).
    En1991_1_1,
}

impl ReductionCode {
    pub const ALL: [ReductionCode; 2] = [Self::Asce7_22, Self::En1991_1_1];

    pub fn label(self) -> &'static str {
        match self {
            Self::Asce7_22 => "ASCE 7-22 4.7 / 4.8",
            Self::En1991_1_1 => "EN 1991-1-1 6.3.1.2",
        }
    }
}

/// Which forces of a column are reduced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ColumnForces {
    /// Every force and moment of the live load cases.
    All,
    /// The axial force only (moments from live loads unreduced; the usual
    /// default of building programs, conservative for the moments).
    #[default]
    AxialOnly,
}

impl ColumnForces {
    pub const ALL: [ColumnForces; 2] = [Self::AxialOnly, Self::All];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All forces and moments",
            Self::AxialOnly => "Axial force only",
        }
    }
}

/// Which EN 1991-1-1 factor columns take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EnColumnRule {
    /// αn by the number of storeys (6.3.1.2(11)).
    #[default]
    Storeys,
    /// αA by the loaded area (6.3.1.2(10)), where the National Annex allows it for columns.
    Area,
}

impl EnColumnRule {
    pub const ALL: [EnColumnRule; 2] = [Self::Storeys, Self::Area];

    pub fn label(self) -> &'static str {
        match self {
            Self::Storeys => "αn (number of storeys)",
            Self::Area => "αA (loaded area)",
        }
    }
}

/// Values given for one member instead of those found in the model.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MemberInput {
    /// Tributary (loaded) area, m².
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area: Option<f64>,
    /// Number of floors (storeys) supported.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub floors: Option<u32>,
    /// KLL of ASCE 7-22 Table 4.7-1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kll: Option<f64>,
    /// The reduction factor itself (applies to every reducible case of the member).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub factor: Option<f64>,
}

impl MemberInput {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Live load reduction settings, saved with the design settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LiveReduction {
    pub code: ReductionCode,
    /// Reduce the live load forces of columns.
    pub columns: bool,
    /// Reduce the live load forces of beams.
    pub beams: bool,
    /// Which column forces are reduced.
    pub column_forces: ColumnForces,
    /// The EN factor of columns.
    pub en_columns: EnColumnRule,
    /// ASCE 7-22 4.8.2: reduce roof live loads (Lr) too.
    pub roof: bool,
    /// Live patterns that are not reduced (assembly uses, garages, …).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub excluded: Vec<PatternId>,
    /// Values given per member.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub members: BTreeMap<FrameId, MemberInput>,
}

impl Default for LiveReduction {
    fn default() -> Self {
        Self {
            code: ReductionCode::Asce7_22,
            columns: true,
            beams: true,
            column_forces: ColumnForces::AxialOnly,
            en_columns: EnColumnRule::Storeys,
            roof: true,
            excluded: Vec::new(),
            members: BTreeMap::new(),
        }
    }
}

impl LiveReduction {
    /// Settings for a code with the defaults.
    pub fn for_code(code: ReductionCode) -> Self {
        Self { code, ..Self::default() }
    }

    /// Forgets members and patterns that no longer exist.
    pub fn prune(&mut self, model: &Model) -> bool {
        let before = (self.excluded.len(), self.members.len());
        self.excluded.retain(|&p| model.patterns.contains(p));
        self.members.retain(|&f, i| model.frames.contains(f) && !i.is_empty());
        before != (self.excluded.len(), self.members.len())
    }

    /// How a pattern's load is reduced under these settings.
    pub fn pattern_use(&self, model: &Model, p: PatternId) -> Option<PatternUse> {
        let pat = model.patterns.get(p)?;
        if self.excluded.contains(&p) || pat.self_weight != 0.0 || pat.notional.is_some() {
            return None;
        }
        let cat = pat.category();
        match self.code {
            ReductionCode::Asce7_22 => match cat {
                ActionCategory::Live => Some(PatternUse::Floor),
                ActionCategory::Imposed(ImposedCategory::H) | ActionCategory::RoofLive => self.roof.then_some(PatternUse::Roof),
                // Congregation areas are assembly uses (4.7.5): not reduced.
                ActionCategory::Imposed(ImposedCategory::C) => None,
                // Traffic areas: passenger vehicle garages (4.7.4).
                ActionCategory::Imposed(ImposedCategory::F | ImposedCategory::G) => Some(PatternUse::Garage),
                ActionCategory::Imposed(_) => Some(PatternUse::Floor),
                _ => None,
            },
            ReductionCode::En1991_1_1 => match cat {
                ActionCategory::Live => Some(PatternUse::Floor),
                ActionCategory::Imposed(c) if en1991_1_1::reducible(c) => Some(PatternUse::Floor),
                _ => None,
            },
        }
    }
}

/// How the live load of a pattern (or a case) is reduced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PatternUse {
    /// Floor live load (ASCE 4.7.2; EN categories A–D).
    Floor,
    /// ASCE 4.7.4 passenger vehicle garages (and 4.7.3 heavy loads): only
    /// members supporting two or more floors, by 20 % at most.
    Garage,
    /// ASCE 4.8.2 roof live load.
    Roof,
}

impl PatternUse {
    pub fn label(self) -> &'static str {
        match self {
            Self::Floor => "floor live",
            Self::Garage => "garage / heavy live",
            Self::Roof => "roof live",
        }
    }
}

/// The reduction of one member.
#[derive(Debug, Clone, PartialEq)]
pub struct MemberReduction {
    pub frame: FrameId,
    pub role: MemberRole,
    /// Tributary floor area (ASCE AT summed over the floors; EN A), m².
    pub area: f64,
    /// Floors (storeys) supported.
    pub floors: u32,
    /// Largest unreduced live load on the tributary area, Pa.
    pub l0: f64,
    /// ASCE KLL.
    pub kll: Option<f64>,
    /// EN ψ0 used (the largest of the categories carried).
    pub psi0: Option<f64>,
    /// Factor of the floor live load cases.
    pub floor: f64,
    /// Factor of the garage / heavy live load cases (ASCE).
    pub garage: f64,
    /// Factor of the roof live load cases (ASCE 4.8.2) and the roof area.
    pub roof: Option<f64>,
    pub roof_area: f64,
    /// Values given by the engineer were used.
    pub given: bool,
    /// The calculation.
    pub trace: TraceSection,
}

impl MemberReduction {
    /// The factor of a case of the given use.
    pub fn factor(&self, use_: PatternUse) -> f64 {
        match use_ {
            PatternUse::Floor => self.floor,
            PatternUse::Garage => self.garage,
            PatternUse::Roof => self.roof.unwrap_or(1.0),
        }
    }

    /// The smallest factor of the member (for tables).
    pub fn smallest(&self) -> f64 {
        self.floor.min(self.garage).min(self.roof.unwrap_or(1.0))
    }
}

/// The reductions of a model.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Reductions {
    pub members: BTreeMap<FrameId, MemberReduction>,
    /// The cases whose member forces are reduced, and how.
    pub cases: BTreeMap<CaseId, PatternUse>,
    /// Which forces of columns are reduced.
    pub column_forces: ColumnForces,
    /// Notes for the engineer (cases left unreduced, members without area…).
    pub notes: Vec<String>,
    /// The code of the reductions ("ASCE 7-22", "EN 1991-1-1").
    pub code: &'static str,
}

impl Reductions {
    /// The factor on the forces of `frame` in `case` (1 when not reduced).
    pub fn factor(&self, frame: FrameId, case: CaseId) -> f64 {
        match (self.members.get(&frame), self.cases.get(&case)) {
            (Some(m), Some(&u)) => m.factor(u),
            _ => 1.0,
        }
    }

    /// True when some member has a factor below 1 for some case.
    pub fn reduces_anything(&self) -> bool {
        !self.cases.is_empty() && self.members.values().any(|m| self.cases.values().any(|&u| m.factor(u) < 1.0))
    }
}

/// How a case's results are reduced: `Some(use)` when it is a linear static
/// case of reducible live patterns of one use only.
fn case_use(model: &Model, s: &LiveReduction, case: CaseId) -> Result<Option<PatternUse>, String> {
    let Some(c) = model.cases.get(case) else { return Ok(None) };
    let LoadCaseKind::LinearStatic { loads, .. } = &c.kind else { return Ok(None) };
    let loads: Vec<_> = loads.iter().filter(|l| l.factor != 0.0 && model.patterns.contains(l.pattern)).collect();
    if loads.is_empty() {
        return Ok(None);
    }
    let uses: Vec<Option<PatternUse>> = loads.iter().map(|l| s.pattern_use(model, l.pattern)).collect();
    if uses.iter().all(Option::is_none) {
        return Ok(None);
    }
    let first = uses[0];
    if uses.iter().all(|u| *u == first) {
        return Ok(first);
    }
    Err(format!("case {} mixes reducible live loads with other loads: its results are not reduced (give the live loads a case of their own)", c.name))
}

/// The reductions of every column and beam of `model` under `settings`.
pub fn compute(model: &Model, settings: &LiveReduction) -> Reductions {
    let mut out = Reductions {
        column_forces: settings.column_forces,
        code: match settings.code {
            ReductionCode::Asce7_22 => "ASCE 7-22",
            ReductionCode::En1991_1_1 => "EN 1991-1-1",
        },
        ..Reductions::default()
    };
    for id in model.cases.ids() {
        match case_use(model, settings, id) {
            Ok(Some(u)) => {
                out.cases.insert(id, u);
            }
            Ok(None) => {}
            Err(note) => out.notes.push(note),
        }
    }
    let psi = model.combination_settings.as_ref().map(|c| c.en1990.params.clone()).unwrap_or_default();
    let (tribs, notes) = tributaries(model, settings);
    out.notes.extend(notes);
    for (&frame, t) in &tribs {
        let wanted = match t.role {
            MemberRole::Column => settings.columns,
            MemberRole::Beam => settings.beams,
        };
        if !wanted {
            continue;
        }
        let input = settings.members.get(&frame).copied().unwrap_or_default();
        let r = member(model, settings, &psi, frame, t, &input);
        out.members.insert(frame, r);
    }
    // Members with given values but no tributary area found.
    for (&frame, input) in &settings.members {
        if out.members.contains_key(&frame) || input.is_empty() {
            continue;
        }
        let Some(role) = tributary::role(model, frame) else { continue };
        let wanted = match role {
            MemberRole::Column => settings.columns,
            MemberRole::Beam => settings.beams,
        };
        if wanted {
            let t = Tributary::empty(role);
            out.members.insert(frame, member(model, settings, &psi, frame, &t, input));
        }
    }
    out
}

/// The reduction of one member from its tributary data and given values.
fn member(model: &Model, s: &LiveReduction, psi: &keystone_core::combination_settings::En1990Params, frame: FrameId, t: &Tributary, input: &MemberInput) -> MemberReduction {
    let name = model.frames.get(frame).map_or("?", |f| f.name.as_str());
    let mut trace = TraceSection::new(format!("Live load reduction of {} {name}", t.role.label()));
    let area = input.area.unwrap_or(t.area);
    let floors = input.floors.unwrap_or(t.floors);
    let given = !input.is_empty();
    if input.area.is_some() {
        trace.input("", "Tributary area (given)", "AT", area, TraceUnit::Area);
    } else {
        trace.input("", "Tributary area (from the floor areas)", "AT", area, TraceUnit::Area);
    }
    if input.floors.is_some() {
        trace.input("", "Floors supported (given)", "n", floors as f64, TraceUnit::Dimensionless);
    } else {
        trace.input("", "Floors supported", "n", floors as f64, TraceUnit::Dimensionless);
    }
    if t.l0 > 0.0 {
        trace.input("", "Largest live load on the tributary area", "L0", t.l0, TraceUnit::Pressure);
    }
    let mut out = MemberReduction {
        frame,
        role: t.role,
        area,
        floors,
        l0: t.l0,
        kll: None,
        psi0: None,
        floor: 1.0,
        garage: 1.0,
        roof: None,
        roof_area: t.roof_area,
        given,
        trace: TraceSection::default(),
    };
    match s.code {
        ReductionCode::Asce7_22 => {
            let kll = input.kll.unwrap_or(t.kind.kll());
            if input.kll.is_some() {
                trace.input("Table 4.7-1", "Live load element factor (given)", "KLL", kll, TraceUnit::Dimensionless);
            } else {
                trace.note(format!("Table 4.7-1: {}", t.kind.label()));
                trace.input("Table 4.7-1", "Live load element factor", "KLL", kll, TraceUnit::Dimensionless);
            }
            out.kll = Some(kll);
            if area > 0.0 {
                out.floor = asce7::floor_factor(kll, area, floors.max(1), t.l0, asce7::FloorUse::Ordinary, &mut trace);
                if t.has_garage {
                    trace.note("Garage / heavy live loads (4.7.3, 4.7.4):");
                    out.garage = asce7::floor_factor(kll, area, floors.max(1), t.l0, asce7::FloorUse::HeavyOrGarage, &mut trace);
                }
            }
            if s.roof && t.roof_area > 0.0 {
                trace.note("Roof live load (4.8.2):");
                out.roof = Some(asce7::roof_factor(t.roof_area, t.roof_rise, t.roof_l0, &mut trace));
            }
        }
        ReductionCode::En1991_1_1 => {
            let psi0 = t.categories.iter().map(|&c| psi.psi(c).psi0).fold(0.0_f64, f64::max);
            let psi0 = if t.categories.is_empty() { psi.psi(ActionCategory::Live).psi0 } else { psi0 };
            out.psi0 = Some(psi0);
            let c_or_d = t.categories.iter().any(|c| matches!(c, ActionCategory::Imposed(ImposedCategory::C | ImposedCategory::D)));
            let use_n = t.role == MemberRole::Column && s.en_columns == EnColumnRule::Storeys;
            if use_n {
                out.floor = en1991_1_1::alpha_n(psi0, floors, &mut trace);
            } else if area > 0.0 {
                out.floor = en1991_1_1::alpha_a(psi0, area, c_or_d, &mut trace);
            }
            out.garage = out.floor;
        }
    }
    if let Some(f) = input.factor {
        trace.input("", "Reduction factor (given)", "R", f, TraceUnit::Dimensionless);
        out.floor = f;
        out.garage = f;
        if out.roof.is_some() {
            out.roof = Some(f);
        }
    }
    out.trace = trace;
    out
}
