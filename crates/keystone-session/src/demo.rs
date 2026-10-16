//! Demonstration models built through the session, the way a user would
//! build them in the app: a template, generated loads and combinations,
//! design settings, analysis, steel optimisation, design and the checks.
//!
//! [`build_mixed_building`] turns the mixed steel–concrete template
//! ([`keystone_core::templates::mixed_building`]) into a finished model:
//!
//! 1. analysis for the modal periods;
//! 2. ASCE 7-22 seismic loads by the equivalent lateral force procedure
//!    (SDS = 0.8, SD1 = 0.4, S1 = 0.35, TL = 8 s, risk category II, special
//!    concentrically braced steel frame R = 6, Ω0 = 2, Cd = 5, ρ = 1.0,
//!    Ta from "all other systems", T from the modal analysis capped at
//!    Cu·Ta, accidental torsion ±5 % in the patterns) and ASCE 7-22 wind
//!    loads (directional procedure, V = 50 m/s, exposure C, Kd = 0.85,
//!    flexible-building gust factor with the modal frequencies and 1.5 %
//!    damping, load cases 1–4 and the 27.1.5 minimum);
//! 3. the ASCE 7-22 LRFD combinations from the combination generator
//!    (with 0.2·SDS·D and ρ) and the seismic combinations with overstrength
//!    Ω0·QE (12.4.3), each set with its envelope, replacing the template's
//!    gravity combinations, with the wizard settings saved in the model
//!    (`combination_settings`), and one service combination D + L + Lr for
//!    the deflection check;
//! 4. design settings: AISC 360-16 LRFD on the basic LRFD combinations;
//!    ACI 318-19 on those and the overstrength combinations (the podium
//!    columns support the braced frames that stop at level 2, 12.3.3.3;
//!    applying them to the podium beams too is conservative); girders braced at mid-span by the secondary beams
//!    (Lb = L/2), other beams braced by the slab (Lb = L/4); columns braced
//!    at every floor (L/2 for two-storey member sets); concrete columns with
//!    their clear height (storey height less the 0.7 m beam depth) as the
//!    unsupported length; the storey drift (seismic, Cd·δ/Ie ≤ 0.020·h on
//!    the ELF cases) and deflection (LIVE and LROOF L/360, D + L + Lr L/240)
//!    inputs saved with the model;
//! 5. rounds of steel optimisation with the auto-select lists (target ratio
//!    0.9 by default) and regeneration of the seismic and wind loads with the
//!    new masses and periods, until neither changes;
//! 6. the final analysis, steel and concrete design, drift and deflection
//!    checks and the model review.

use crate::design::{DesignKind, RowSummary};
use crate::{CommandError, Session};
use keystone_core::seismic::{Asce7Elf, Asce7PeriodSystem, PeriodSource, RiskCategory, SeismicCode, SeismicLoads};
use keystone_core::templates::{MixedBuilding, mixed_building, mixed_groups};
use keystone_core::wind::{Asce7Gust, Asce7Wind, WindCode, WindLoads};
use keystone_core::{CaseId, ComboType, FrameId, Model, ResultSource, UnitSystem};
use keystone_design::common::member_rows::RowKind;
use keystone_design::common::serviceability::DeflectionKind;
use keystone_design::common::serviceability::settings::{DeflectionInputs, DriftInputs};
use keystone_design::concrete::aci318::ConcreteDesignParams;
use keystone_design::{OptimizeOptions, SteelDesignParams, optimize_steel, total_steel_weight};
use keystone_core::loads::combination_settings::CombinationSettings;
use keystone_loads::combinations::{self as cg, ActionCategory, Asce7Options};
use keystone_solver::{AnalysisResults, CaseResult};
use std::collections::BTreeSet;

/// Inputs of [`build_mixed_building`].
#[derive(Debug, Clone, PartialEq)]
pub struct MixedBuildOptions {
    pub building: MixedBuilding,
    /// Target ratio of the steel optimisation.
    pub target_ratio: f64,
    /// Rounds of optimisation and load regeneration at most.
    pub max_rounds: usize,
}

impl Default for MixedBuildOptions {
    fn default() -> Self {
        Self { building: MixedBuilding::default(), target_ratio: 0.9, max_rounds: 6 }
    }
}

/// Seismic design parameters of the demo building (ASCE 7-22).
pub fn mixed_seismic(modal: CaseId) -> SeismicLoads {
    SeismicLoads::new(SeismicCode::Asce7_22(Asce7Elf {
        sds: 0.8,
        sd1: 0.4,
        s1: 0.35,
        tl: 8.0,
        r: 6.0,
        cd: 5.0,
        omega0: 2.0,
        rho: 1.0,
        risk: RiskCategory::II,
        ie: None,
        system: Asce7PeriodSystem::Other,
        period: PeriodSource::Modal { case: modal },
        ..Default::default()
    }))
}

/// Wind parameters of the demo building (ASCE 7-22), with the fundamental
/// frequencies for wind along X and along Y.
pub fn mixed_wind(n1: [f64; 2]) -> WindLoads {
    WindLoads::new(WindCode::Asce7_22(Asce7Wind { v: 50.0, gust: Asce7Gust::Flexible { n1, damping: 0.015 }, ..Default::default() }))
}

/// Key numbers of the finished model.
#[derive(Debug, Clone, PartialEq)]
pub struct MixedBuildReport {
    /// Optimisation and regeneration rounds made.
    pub rounds: usize,
    /// Whether the last round changed nothing.
    pub converged: bool,
    /// First three periods (s) and the cumulative modal mass in X and Y.
    pub periods: Vec<f64>,
    pub participation: [f64; 2],
    /// Seismic (period used, Cs, W, V) per direction X, Y.
    pub seismic: Vec<(f64, f64, f64, f64)>,
    /// Wind base shear (case 1) per direction X, Y (N).
    pub wind: Vec<f64>,
    pub combinations: usize,
    /// Total steel weight (N).
    pub steel_weight: f64,
    pub steel: RowSummary,
    pub concrete: RowSummary,
    /// Largest steel ratio and the frame.
    pub steel_max: Option<(f64, String)>,
    /// Concrete columns: largest required reinforcement ratio ρ and the frame
    /// (ACI 318-19 limits 1 %–8 %; a designed column above 1 % has a ratio
    /// of 1 by construction).
    pub column_rho: Option<(f64, String)>,
    /// Concrete beams: largest required over maximum longitudinal steel and the frame.
    pub beam_steel_use: Option<(f64, String)>,
    /// Largest storey drift utilisation and drift ratio (amplified Δ/h).
    pub drift_utilisation: f64,
    pub drift_ratio: f64,
    /// Largest deflection ratio (deflection over limit) and members over the limit.
    pub deflection_ratio: f64,
    pub deflections_over: usize,
    /// Review summary and the ids of failing and warning items.
    pub review: String,
    pub review_fails: Vec<String>,
    pub review_warnings: Vec<String>,
    /// What each round did.
    pub log: Vec<String>,
}

impl MixedBuildReport {
    /// The report as text lines (SI values converted to kN, m, s).
    pub fn lines(&self) -> Vec<String> {
        let kn = |v: f64| v / 1e3;
        let mut out = self.log.clone();
        out.push(format!(
            "periods T1..T3 = {} s; modal mass X {:.1} %, Y {:.1} %",
            self.periods.iter().map(|t| format!("{t:.3}")).collect::<Vec<_>>().join(", "),
            100.0 * self.participation[0],
            100.0 * self.participation[1]
        ));
        for (d, (t, cs, w, v)) in ["X", "Y"].iter().zip(&self.seismic) {
            out.push(format!("seismic {d}: T = {t:.3} s, Cs = {cs:.4}, W = {:.0} kN, V = {:.0} kN", kn(*w), kn(*v)));
        }
        for (d, v) in ["X", "Y"].iter().zip(&self.wind) {
            out.push(format!("wind along {d} (case 1): {:.0} kN", kn(*v)));
        }
        out.push(format!("{} LRFD combinations; steel weight {:.0} kN", self.combinations, kn(self.steel_weight)));
        let max = |m: &Option<(f64, String)>| m.as_ref().map(|(r, f)| format!("{r:.3} (frame {f})")).unwrap_or_else(|| "-".into());
        out.push(format!(
            "steel: {} checked, {} failing, {} not checked, max ratio {}",
            self.steel.checked,
            self.steel.failing,
            self.steel.not_checked,
            max(&self.steel_max)
        ));
        out.push(format!(
            "concrete: {} designed, {} failing, {} not designed; columns max ρ {}; beams max As,req/As,max {}",
            self.concrete.checked,
            self.concrete.failing,
            self.concrete.not_checked,
            self.column_rho.as_ref().map(|(r, f)| format!("{:.2} % (frame {f})", 100.0 * r)).unwrap_or_else(|| "-".into()),
            max(&self.beam_steel_use)
        ));
        out.push(format!(
            "storey drift: max Cd·Δ/(Ie·h) = {:.4} (utilisation {:.3} of 0.020)",
            self.drift_ratio, self.drift_utilisation
        ));
        out.push(format!("deflection: largest ratio {:.3}, {} member(s) over the limit", self.deflection_ratio, self.deflections_over));
        out.push(format!("model review: {}", self.review));
        for id in &self.review_fails {
            out.push(format!("  FAIL {id}"));
        }
        for id in &self.review_warnings {
            out.push(format!("  WARN {id}"));
        }
        out
    }
}

/// Frames of a template group.
fn group_frames(m: &Model, name: &str) -> BTreeSet<FrameId> {
    m.groups.find(name).map(|g| m.groups[g].objects.frames.clone()).unwrap_or_default()
}

/// Mode with the largest effective mass in each horizontal direction: its frequency (Hz).
fn frequencies(model: &Model, results: &AnalysisResults) -> Option<[f64; 2]> {
    let modal = model.cases.find("MODAL")?;
    let Some(CaseResult::Modal(r)) = results.cases.get(&modal) else { return None };
    let f = |d: usize| r.modes.iter().max_by(|a, b| a.mass_ratio[d].total_cmp(&b.mass_ratio[d])).map(|m| m.frequency);
    Some([f(0)?, f(1)?])
}

/// The design settings of the demo building (see the module documentation).
fn design_settings(s: &mut Session, building: &MixedBuilding) {
    let m = &s.model;
    let set = &mut s.design.settings;
    for f in group_frames(m, mixed_groups::GIRDERS) {
        set.steel.overrides.insert(f, SteelDesignParams { unbraced_length_ratio_ltb: 0.5, ..Default::default() });
    }
    for name in [mixed_groups::BEAMS, mixed_groups::SECONDARY] {
        for f in group_frames(m, name) {
            set.steel.overrides.insert(f, SteelDesignParams { unbraced_length_ratio_ltb: 0.25, ..Default::default() });
        }
    }
    // Columns in two-storey member sets: braced at the floor between.
    for f in group_frames(m, mixed_groups::STEEL_COLUMNS) {
        if m.member_set_of(f).is_some() {
            let half = SteelDesignParams {
                unbraced_length_ratio_major: 0.5,
                unbraced_length_ratio_minor: 0.5,
                unbraced_length_ratio_ltb: 0.5,
                ..Default::default()
            };
            set.steel.overrides.insert(f, half);
        }
    }
    for f in group_frames(m, mixed_groups::CONCRETE_COLUMNS) {
        let h = m.frame_length(f);
        let clear = ((h - building.podium_beam[1]) / h).clamp(0.5, 1.0);
        set.concrete.overrides.insert(
            f,
            ConcreteDesignParams { unsupported_ratio_33: clear, unsupported_ratio_22: clear, ..Default::default() },
        );
    }
}

/// The basic LRFD combinations (`overstrength` false) or the seismic ones
/// with overstrength Ω0·QE (true); not the envelopes.
fn lrfd_combos(m: &Model, overstrength: bool) -> Vec<ResultSource> {
    m.combos
        .iter()
        .filter(|(_, c)| c.kind == ComboType::LinearAdd && c.name.starts_with("LRFD ") && c.name.contains('Ω') == overstrength)
        .map(|(id, _)| ResultSource::Combo(id))
        .collect()
}

/// Sets the design combinations: the basic LRFD set for the steel design;
/// for the concrete design also the overstrength combinations, since the
/// podium columns support the discontinued braced frames (ASCE 7-22
/// 12.3.3.3) and the podium is sized for stiffness anyway.
fn set_design_sources(s: &mut Session) -> Vec<ResultSource> {
    let basic = lrfd_combos(&s.model, false);
    let mut concrete = basic.clone();
    concrete.extend(lrfd_combos(&s.model, true));
    s.design.settings.steel_combos = Some(basic.clone());
    s.design.settings.concrete_combos = Some(concrete);
    basic
}

/// Replaces the template's combinations with the ASCE 7-22 LRFD set and a
/// service combination; returns the number of LRFD combinations. The set is
/// made by the combination wizard's engine from saved settings
/// (`Model::combination_settings`: ASCE 7-22 LRFD with 0.2·SDS·D, ρ and the
/// Ω0 combinations, the seismic cases as alternatives; the gravity cases and
/// the generated seismic and wind cases included, the response spectrum
/// cases left out), so the wizard reopens with them and "Regenerate"
/// reproduces the combinations.
fn combinations(s: &mut Session) -> Result<usize, CommandError> {
    let m = &s.model;
    let generated: BTreeSet<CaseId> = m.seismic.iter().flat_map(|d| d.cases.iter().copied()).chain(m.wind.iter().flat_map(|w| w.cases.iter().copied())).collect();
    let case = |name: &str| m.cases.find(name).ok_or_else(|| CommandError(format!("no case {name}")));
    let (dead, live, roof) = (case("DEAD")?, case("LIVE")?, case("LROOF")?);
    let (sds, rho, omega0) = keystone_loads::seismic::combination_hint(m).ok_or_else(|| CommandError("no ASCE 7 seismic definition".into()))?;
    let mut settings = CombinationSettings::asce7_lrfd();
    settings.asce7 = Asce7Options { lrfd: true, asd: false, sds, rho, overstrength: Some(omega0), ..Default::default() };
    let mut entries = cg::case_actions(m, &settings);
    for e in &mut entries {
        e.include = e.case == dead || e.case == live || e.case == roof || generated.contains(&e.case);
        if e.case == dead {
            e.category = ActionCategory::Permanent;
        } else if e.case == live {
            e.category = ActionCategory::Live;
        } else if e.case == roof {
            e.category = ActionCategory::RoofLive;
        }
    }
    let combos = cg::generate_for(m, &settings, &entries);
    if combos.combos.is_empty() {
        return Err(CommandError(format!("no combinations generated: {}", combos.warnings.join("; "))));
    }
    let n = combos.count_in("LRFD");
    s.edit("Generated ASCE 7-22 LRFD combinations (with Ω0)", |m| {
        let old: Vec<_> = m.combos.ids().collect();
        for id in old {
            m.delete_combo(id);
        }
        cg::apply(m, settings, entries, true);
        let items = [(ResultSource::Case(dead), 1.0), (ResultSource::Case(live), 1.0), (ResultSource::Case(roof), 1.0)];
        m.add_combo("D+L+Lr (service)", ComboType::LinearAdd, &items);
    });
    Ok(n)
}

/// Seismic and wind loads from the current results; true when they changed.
fn generate_loads(s: &mut Session) -> Result<bool, CommandError> {
    let modal = s.model.cases.find("MODAL").ok_or_else(|| CommandError("no MODAL case".into()))?;
    let n1 = s.results.as_deref().and_then(|r| frequencies(&s.model, r)).ok_or_else(|| CommandError("no modal results".into()))?;
    let mut seismic = mixed_seismic(modal);
    if let Some(old) = &s.model.seismic {
        seismic.patterns = old.patterns.clone();
        seismic.cases = old.cases.clone();
    }
    let a = s.generate_seismic_loads(&seismic)?.changed.is_some();
    let mut wind = mixed_wind(n1);
    if let Some(old) = &s.model.wind {
        wind.patterns = old.patterns.clone();
        wind.cases = old.cases.clone();
    }
    let b = s.generate_wind_loads(&wind)?.changed.is_some();
    Ok(a || b)
}

fn analyse(s: &mut Session) -> Result<(), CommandError> {
    s.analyze().map(|_| ()).map_err(|e| CommandError(format!("analysis failed: {e}")))
}

/// Builds, analyses, optimises and designs the mixed steel–concrete
/// building (see the module documentation). The session holds the finished
/// model with its design settings, analysis results, design runs, drift and
/// deflection checks.
pub fn build_mixed_building(opts: &MixedBuildOptions) -> Result<(Session, MixedBuildReport), CommandError> {
    let mut model = mixed_building(&opts.building);
    model.display_units = UnitSystem::KN_M_C;
    let mut s = Session::new(model);
    design_settings(&mut s, &opts.building);
    let mut log = Vec::new();
    let mut rounds = 0;
    let mut converged = false;
    let mut combos_made = false;
    let mut n_combos = 0;
    while rounds < opts.max_rounds {
        rounds += 1;
        analyse(&mut s)?;
        let loads_changed = generate_loads(&mut s)?;
        if !combos_made {
            n_combos = combinations(&mut s)?;
            combos_made = true;
        }
        let sources = set_design_sources(&mut s);
        let options = OptimizeOptions { max_iterations: 10, target_ratio: opts.target_ratio, group_by_list: false };
        let report = optimize_steel(&s.model, &s.design.settings.steel, &sources, &options).map_err(CommandError)?;
        log.push(format!(
            "round {rounds}: loads {}, optimisation {} after {} iteration(s), {} section change(s), steel {:.0} → {:.0} kN, max ratio {:.3}",
            if loads_changed { "regenerated" } else { "unchanged" },
            report.end.label(),
            report.iterations.len(),
            report.changes.len(),
            report.weight_before / 1e3,
            report.weight_after / 1e3,
            report.final_max_ratio
        ));
        // The loads of this round come from the analysis of these sections:
        // without section changes, sections and loads agree.
        if report.changes.is_empty() {
            converged = true;
            break;
        }
        let changes: Vec<(FrameId, keystone_core::SectionId)> = report.changes.iter().map(|c| (c.frame, c.to)).collect();
        s.edit(&format!("Optimised steel sections ({} change(s))", changes.len()), |m| {
            for (f, sec) in changes {
                m.frames[f].section = sec;
            }
        });
    }

    // Final analysis, design and checks.
    analyse(&mut s)?;
    set_design_sources(&mut s);
    let seismic_cases: Vec<CaseId> = s.model.seismic.as_ref().map(|d| d.cases.clone()).unwrap_or_default();
    let mut drift = DriftInputs { seismic: true, cd: 5.0, ie: 1.0, allowable: 0.020, ..DriftInputs::for_model(&s.model) };
    for (src, on) in drift.sources.iter_mut() {
        *on = matches!(src, ResultSource::Case(c) if seismic_cases.contains(c));
    }
    let names = |m: &Model, n: &str| m.cases.find(n).map(ResultSource::Case).or_else(|| m.combos.find(n).map(ResultSource::Combo));
    let mut deflection = DeflectionInputs::for_model(&s.model);
    for (src, kind) in deflection.sources.iter_mut() {
        *kind = None;
        if Some(*src) == names(&s.model, "LIVE") || Some(*src) == names(&s.model, "LROOF") {
            *kind = Some(DeflectionKind::Live);
        } else if Some(*src) == names(&s.model, "D+L+Lr (service)") {
            *kind = Some(DeflectionKind::Total);
        }
    }
    s.design.settings.service.drift = Some(drift.clone());
    s.design.settings.service.deflection = Some(deflection.clone());
    let steel = s.run_design(DesignKind::Steel).map_err(|e| CommandError(format!("steel design: {e}")))?;
    let steel_sum = RowSummary::of(&steel.rows);
    let steel_max = steel_sum.max.map(|(r, k)| (r, steel.rows[k].frame_name.clone()));
    let concrete = s.run_design(DesignKind::Concrete).map_err(|e| CommandError(format!("concrete design: {e}")))?;
    let concrete_sum = RowSummary::of(&concrete.rows);
    let largest = |kind: RowKind, value: &dyn Fn(&keystone_design::common::member_rows::MemberRow) -> Option<f64>| {
        concrete.rows.iter().filter(|r| r.kind == kind).filter_map(|r| Some((value(r)?, r.frame_name.clone()))).max_by(|a, b| a.0.total_cmp(&b.0))
    };
    let column_rho = largest(RowKind::ConcreteColumn, &|r| r.rho);
    let beam_steel_use = largest(RowKind::ConcreteBeam, &|r| r.color_ratio);
    let d = s.check_drift(&drift).map_err(|e| CommandError(format!("drift check: {e}")))?;
    let drift_utilisation = d.storeys.iter().map(|x| x.ratio).fold(0.0, f64::max);
    let drift_ratio = d.storeys.iter().flat_map(|x| [x.x.as_ref(), x.y.as_ref()]).flatten().map(|x| x.drift_ratio).fold(0.0, f64::max);
    let rows = s.check_deflections(&deflection).map_err(|e| CommandError(format!("deflection check: {e}")))?;
    let deflection_ratio = rows.iter().filter(|r| r.source.is_some()).map(|r| r.ratio).fold(0.0, f64::max);
    let deflections_over = rows.iter().filter(|r| r.status == keystone_design::CheckStatus::Overstressed).count();

    let results = s.results.clone().ok_or_else(|| CommandError("no results".into()))?;
    let modal = s.model.cases.find("MODAL").and_then(|c| match results.cases.get(&c) {
        Some(CaseResult::Modal(r)) => Some(r.clone()),
        _ => None,
    });
    let periods = modal.as_ref().map(|r| r.modes.iter().take(3).map(|m| m.period).collect()).unwrap_or_default();
    let participation = modal.as_ref().and_then(|r| r.modes.last()).map(|m| [m.cumulative_ratio[0], m.cumulative_ratio[1]]).unwrap_or_default();
    let def = s.model.seismic.clone().ok_or_else(|| CommandError("no seismic definition".into()))?;
    let outcome = s.preview_seismic_loads(&def)?;
    let seismic = outcome.directions.iter().map(|d| (d.period, d.coefficient, d.weight, d.base_shear)).collect();
    let wdef = s.model.wind.clone().ok_or_else(|| CommandError("no wind definition".into()))?;
    let wind = s.preview_wind_loads(&wdef)?.directions.iter().map(|d| d.base_shear).collect();
    let review = s.model_review();
    let ids = |st: crate::review::Status| review.items.iter().filter(|i| i.status == st).map(|i| i.id.clone()).collect::<Vec<_>>();
    let report = MixedBuildReport {
        rounds,
        converged,
        periods,
        participation,
        seismic,
        wind,
        combinations: n_combos,
        steel_weight: total_steel_weight(&s.model),
        steel: steel_sum,
        concrete: concrete_sum,
        steel_max,
        column_rho,
        beam_steel_use,
        drift_utilisation,
        drift_ratio,
        deflection_ratio,
        deflections_over,
        review: review.summary(),
        review_fails: ids(crate::review::Status::Fail),
        review_warnings: ids(crate::review::Status::Warn),
        log,
    };
    Ok((s, report))
}
