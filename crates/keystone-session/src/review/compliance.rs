//! Code compliance: the checks a plan checker redoes first on a seismic
//! analysis, collected as one record with the clause, the code edition, the
//! inputs, the result, the limit and pass / fail of each line
//! (`docs/research/calculation-package.md`).
//!
//! Nothing here is a new code rule: every check reads what the program
//! already computes and compares it with the limit the code states.
//! * [`Topic::Irregularity`]: the torsional (Type 1) and soft-storey
//!   indicators of the generated seismic cases
//!   ([`keystone_loads::seismic::indicators`]) and the 75 % strength
//!   criterion of Type 1 ([`keystone_loads::seismic::asce7::elf::strength_shares`]);
//! * [`Topic::Stability`]: the stability coefficient θ per storey and
//!   direction from the storey results of the seismic cases: ASCE 7-22
//!   12.8.7, θ = Px·Δ·Ie/(Vx·hsx·Cd) (Δ = Cd·Δe/Ie, so θ = Px·Δe/(Vx·hsx))
//!   against 0.10 and θmax = 0.5/(β·Cd) ≤ 0.25; EN 1998-1 4.4.2.2,
//!   θ = Ptot·dr/(Vtot·h) with dr = q·de (4.3.4) against 0.10, 0.20 and 0.30;
//! * [`Topic::Drift`]: the storey drift check (Cd·Δe/Ie against the
//!   allowable ratio the engineer entered from Table 12.12-1) when it was run
//!   with the seismic criterion;
//! * [`Topic::SpectrumScaling`]: the scaling of response spectrum cases to
//!   the static base shear (ASCE 7-22 12.9.1.4) as the analysis applied it;
//! * [`Topic::ModalMass`]: the cumulative effective modal mass of each modal
//!   case against its mass target;
//! * [`Topic::Equilibrium`]: Σ loads = Σ reactions ([`super::balance`]).
//!
//! The storey drift Δ of θ is the largest drift over the storey's column
//! lines, as the drift check takes it (at least the drift at the centre of
//! mass, so θ is on the safe side). Px is the vertical force at the storey's
//! bottom cut of the gravity cases: by default every linear static case
//! whose loads are only dead, superimposed dead and live patterns at a
//! factor of 1.0, each pattern counted once (12.8.7: no load factor above
//! 1.0), or the sources given in [`ComplianceOptions::gravity`].

use super::balance::{BalanceStatus, load_balance};
use super::format::{num, quantity};
use super::{Category, ReviewItem, ReviewValue, Status};
use keystone_core::check::ObjectRef;
use keystone_core::seismic::{Asce7Elf, En1998Lf, SeismicCode, SeismicLoads};
use keystone_loads::seismic::SeismicOutcome;
use keystone_core::{LoadCaseKind, Model, PatternType, Quantity, ResultSource, UnitSystem};
use keystone_design::CheckStatus;
use keystone_design::common::serviceability::{DriftCheck, DriftCriterion};
use keystone_solver::AnalysisResults;
use keystone_solver::post::storeys::StoreyResults;
use std::collections::BTreeSet;

/// The ASCE edition the program implements.
pub const ASCE_7_22: &str = "ASCE 7-22";
/// The Eurocode 8 edition the program implements (with its corrigendum).
pub const EN_1998_1: &str = "EN 1998-1:2004 + AC:2009";
/// Label of checks that are not a code clause (equilibrium, practice targets).
pub const NOT_A_CODE: &str = "Keystone check";

/// What a compliance check is about, in the order of the chapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Topic {
    Equilibrium,
    ModalMass,
    SpectrumScaling,
    Irregularity,
    Stability,
    Drift,
}

impl Topic {
    pub const ALL: [Topic; 6] = [Self::Equilibrium, Self::ModalMass, Self::SpectrumScaling, Self::Irregularity, Self::Stability, Self::Drift];

    pub fn label(self) -> &'static str {
        match self {
            Self::Equilibrium => "Σ loads = Σ reactions",
            Self::ModalMass => "Modal mass participation",
            Self::SpectrumScaling => "Response spectrum scaling",
            Self::Irregularity => "Structural irregularities",
            Self::Stability => "Stability coefficient θ (P-Delta)",
            Self::Drift => "Storey drift",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Equilibrium => "equilibrium",
            Self::ModalMass => "modal_mass",
            Self::SpectrumScaling => "scaling",
            Self::Irregularity => "irregularity",
            Self::Stability => "theta",
            Self::Drift => "drift",
        }
    }
}

/// One line of the compliance record.
#[derive(Debug, Clone, PartialEq)]
pub struct ComplianceCheck {
    /// Stable identifier, e.g. `compliance.theta.L2.X`.
    pub id: String,
    pub topic: Topic,
    /// The code and edition ([`ASCE_7_22`], [`EN_1998_1`]) or [`NOT_A_CODE`].
    pub code: String,
    /// The clause ("12.8.7", "4.4.2.2(2)"); empty for checks that are not
    /// a code clause.
    pub clause: String,
    /// What is checked, e.g. "Storey L2, X".
    pub title: String,
    /// The numbers the result is computed from (SI).
    pub inputs: Vec<ReviewValue>,
    /// The result (SI).
    pub result: Option<ReviewValue>,
    /// The comparison with the limit ("≤", "≥") and the limit (SI).
    pub limit: Option<(&'static str, ReviewValue)>,
    pub status: Status,
    /// The finding in words (what the result means, what to do).
    pub message: String,
    pub objects: Vec<ObjectRef>,
}

impl ComplianceCheck {
    fn new(topic: Topic, id: String, code: &str, clause: &str, title: String) -> Self {
        Self {
            id,
            topic,
            code: code.to_string(),
            clause: clause.to_string(),
            title,
            inputs: Vec::new(),
            result: None,
            limit: None,
            status: Status::Note,
            message: String::new(),
            objects: Vec::new(),
        }
    }

    fn input(mut self, label: &str, value: f64, q: Quantity) -> Self {
        self.inputs.push(ReviewValue::new(label, value, q));
        self
    }

    fn result(mut self, label: &str, value: f64, q: Quantity) -> Self {
        self.result = Some(ReviewValue::new(label, value, q));
        self
    }

    fn limit(mut self, cmp: &'static str, label: &str, value: f64, q: Quantity) -> Self {
        self.limit = Some((cmp, ReviewValue::new(label, value, q)));
        self
    }

    fn status(mut self, status: Status, message: impl Into<String>) -> Self {
        self.status = status;
        self.message = message.into();
        self
    }

    /// "ASCE 7-22 12.8.7" (the code alone when there is no clause).
    pub fn reference(&self) -> String {
        if self.clause.is_empty() { self.code.clone() } else { format!("{} {}", self.code, self.clause) }
    }

    /// The inputs as "label = value unit" in display units.
    pub fn inputs_text(&self, units: &UnitSystem) -> String {
        self.inputs.iter().map(|v| v.display(units)).collect::<Vec<_>>().join(", ")
    }

    /// The result as "label = value unit".
    pub fn result_text(&self, units: &UnitSystem) -> String {
        self.result.as_ref().map_or_else(String::new, |v| v.display(units))
    }

    /// The limit as "≤ 0.1" (with its unit).
    pub fn limit_text(&self, units: &UnitSystem) -> String {
        self.limit.as_ref().map_or_else(String::new, |(c, v)| format!("{c} {}", quantity(units, v.quantity, v.value)))
    }
}

/// Choices of the compliance checks that are not code values.
#[derive(Debug, Clone, PartialEq)]
pub struct ComplianceOptions {
    /// The gravity load Px of θ: these cases and combinations summed (`None`:
    /// the dead, superimposed dead and live cases at 1.0, see the module notes).
    pub gravity: Option<Vec<ResultSource>>,
    /// β of θmax = 0.5/(β·Cd) (ASCE 7-22 12.8.7); 1.0 when the ratio of
    /// shear demand to shear capacity is not computed (the conservative value).
    pub beta: f64,
    /// Mass participation target of modal cases without their own target
    /// (practice: 90 %).
    pub mass_target: f64,
}

impl Default for ComplianceOptions {
    fn default() -> Self {
        Self { gravity: None, beta: 1.0, mass_target: 0.9 }
    }
}

/// The compliance record of a model.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Compliance {
    /// The seismic code of the model's seismic loads ("ASCE 7-22"), when any.
    pub seismic_code: Option<String>,
    pub checks: Vec<ComplianceCheck>,
    /// What could not be checked, and why.
    pub notes: Vec<String>,
    /// The model was analysed.
    pub analysed: bool,
}

impl Compliance {
    pub fn topic(&self, t: Topic) -> impl Iterator<Item = &ComplianceCheck> {
        self.checks.iter().filter(move |c| c.topic == t)
    }

    /// The worst status of a topic (`None` without checks).
    pub fn worst(&self, t: Topic) -> Option<Status> {
        self.topic(t).map(|c| c.status).min()
    }

    pub fn check(&self, id: &str) -> Option<&ComplianceCheck> {
        self.checks.iter().find(|c| c.id == id)
    }

    /// The code editions the checks refer to, in order of appearance.
    pub fn editions(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for c in &self.checks {
            if c.code != NOT_A_CODE && !out.contains(&c.code) {
                out.push(c.code.clone());
            }
        }
        out
    }
}

/// What the checks read besides the model.
#[derive(Clone, Copy, Default)]
pub struct ComplianceInputs<'a> {
    pub results: Option<&'a AnalysisResults>,
    /// The storey drift check run on these results.
    pub drift: Option<&'a DriftCheck>,
    /// Only the seismic topics (the model review checks equilibrium and
    /// modal mass in its own categories).
    pub seismic_only: bool,
}

/// The seismic code of the model with its parameters.
enum Code<'a> {
    Asce(&'a SeismicLoads, &'a Asce7Elf),
    En(&'a SeismicLoads, &'a En1998Lf),
    /// User coefficients or forces: no code rules.
    User,
    None,
}

impl Code<'_> {
    fn of(model: &Model) -> Code<'_> {
        match &model.seismic {
            Some(def) => match &def.code {
                SeismicCode::Asce7_22(p) => Code::Asce(def, p),
                SeismicCode::En1998_1(p) => Code::En(def, p),
                _ => Code::User,
            },
            None => Code::None,
        }
    }

    fn edition(&self) -> Option<&'static str> {
        match self {
            Self::Asce(..) => Some(ASCE_7_22),
            Self::En(..) => Some(EN_1998_1),
            _ => None,
        }
    }
}

/// Ie of an ASCE 7-22 definition (given, else from the risk category, Table 1.5-2).
pub fn importance(p: &Asce7Elf) -> f64 {
    p.ie.unwrap_or_else(|| keystone_loads::seismic::asce7::tables::importance_factor(p.risk))
}

/// The compliance record of `model`.
pub fn compliance(model: &Model, inputs: ComplianceInputs<'_>, opts: &ComplianceOptions) -> Compliance {
    let code = Code::of(model);
    let mut c = Compliance { seismic_code: model.seismic.as_ref().map(|d| d.code.label().to_string()), analysed: inputs.results.is_some(), ..Default::default() };
    if matches!(code, Code::User) {
        c.notes.push("The seismic loads are user coefficients or user storey forces: the code clauses of irregularity, θ and drift are not applied (no code is known).".into());
    }
    let Some(results) = inputs.results else {
        c.notes.push("Not analysed yet: run the analysis to see the compliance checks.".into());
        return c;
    };
    if !inputs.seismic_only {
        equilibrium(model, results, &mut c);
        modal_mass(model, results, &code, opts, &mut c);
    }
    // The seismic loads evaluated on these results (V per direction, storeys).
    let outcome = match &code {
        Code::Asce(def, _) | Code::En(def, _) => Some(keystone_loads::seismic::compute(model, def, Some(results))),
        _ => None,
    };
    let outcome = outcome.as_ref();
    scaling(model, results, &code, outcome.and_then(|o| o.as_ref().ok()), &mut c);
    irregularity(model, results, &code, outcome, &mut c);
    stability(model, results, &code, opts, &mut c);
    drift(inputs.drift, &code, &mut c);
    c
}

fn equilibrium(model: &Model, results: &AnalysisResults, c: &mut Compliance) {
    let rows = load_balance(model, results);
    let compared: Vec<_> = rows.iter().filter(|r| r.status != BalanceStatus::NotApplicable).collect();
    if compared.is_empty() {
        return;
    }
    let off: Vec<_> = compared.iter().filter(|r| r.status == BalanceStatus::Unbalanced).collect();
    let worst = compared.iter().max_by(|a, b| a.difference.unwrap_or(0.0).total_cmp(&b.difference.unwrap_or(0.0))).unwrap();
    let limit = super::balance::BALANCE_LIMIT;
    let check = ComplianceCheck::new(Topic::Equilibrium, "compliance.equilibrium".into(), NOT_A_CODE, "", format!("{} static case(s) and combination(s)", compared.len()))
        .input("Cases and combinations compared", compared.len() as f64, Quantity::Dimensionless)
        .result("Largest difference", worst.difference.unwrap_or(0.0), Quantity::Dimensionless)
        .limit("≤", "Limit", limit, Quantity::Dimensionless);
    let status = if off.is_empty() { Status::Pass } else { Status::Fail };
    let msg = if off.is_empty() {
        format!("Σ applied loads (summed from the load definitions) equal Σ reactions in every case and combination; largest difference {} ({}).", pct(worst.difference.unwrap_or(0.0)), worst.name)
    } else {
        format!("{} case(s) or combination(s) differ by more than {}: {}.", off.len(), pct(limit), off.iter().map(|r| r.name.as_str()).collect::<Vec<_>>().join(", "))
    };
    c.checks.push(check.status(status, msg));
    for r in off {
        c.checks.push(
            ComplianceCheck::new(Topic::Equilibrium, format!("compliance.equilibrium.{}", r.name), NOT_A_CODE, "", format!("Case / combination {}", r.name))
                .result("Difference", r.difference.unwrap_or(0.0), Quantity::Dimensionless)
                .limit("≤", "Limit", limit, Quantity::Dimensionless)
                .status(Status::Fail, r.note.clone()),
        );
    }
}

fn pct(f: f64) -> String {
    super::format::percent(f)
}

fn modal_mass(model: &Model, results: &AnalysisResults, code: &Code, opts: &ComplianceOptions, c: &mut Compliance) {
    let (edition, clause) = match code {
        Code::Asce(..) => (ASCE_7_22, "12.9.1.1"),
        Code::En(..) => (EN_1998_1, "4.3.3.3.1(3)"),
        _ => (NOT_A_CODE, ""),
    };
    for (id, case) in model.cases.iter() {
        let LoadCaseKind::Modal { target, .. } = &case.kind else { continue };
        let Some(m) = results.modal(id) else { continue };
        let Some(last) = m.modes.last() else { continue };
        let ratio = target.map_or(opts.mass_target, |t| t.ratio);
        for (d, dir) in [(0usize, "X"), (1, "Y")] {
            if m.total_mass[d] <= 0.0 {
                continue;
            }
            let got = last.cumulative_ratio[d];
            let ok = got >= ratio - 1e-9;
            let what = if edition == NOT_A_CODE { "the practice target" } else { "the target" };
            let msg = if ok {
                format!("{} mode(s) reach {} of the mass in {dir}, at least {what} {}.", m.modes.len(), pct(got), pct(ratio))
            } else {
                format!("{} mode(s) reach only {} of the mass in {dir}, below {what} {}: raise the number of modes (or use a residual mode where the code allows it).", m.modes.len(), pct(got), pct(ratio))
            };
            c.checks.push(
                ComplianceCheck::new(Topic::ModalMass, format!("compliance.modal_mass.{}.{dir}", case.name), edition, clause, format!("Modal case {}, U{dir}", case.name))
                    .input("Modes", m.modes.len() as f64, Quantity::Dimensionless)
                    .result("Cumulative mass ratio", got, Quantity::Dimensionless)
                    .limit("≥", "Target", ratio, Quantity::Dimensionless)
                    .status(if ok { Status::Pass } else { Status::Warn }, msg),
            );
        }
    }
}

fn scaling(model: &Model, results: &AnalysisResults, code: &Code, outcome: Option<&SeismicOutcome>, c: &mut Compliance) {
    for (id, case) in model.cases.iter() {
        let LoadCaseKind::ResponseSpectrum { rules, .. } = &case.kind else { continue };
        let Some(sr) = results.spectrum(id) else { continue };
        let scaled = rules.scaling.as_ref();
        let applied = sr.rules.as_ref();
        match (scaled, applied) {
            (Some(s), Some(r)) => {
                for d in &r.directions {
                    let dir = ["X", "Y"][d.direction.min(1)];
                    let Some(v) = d.static_base_shear else { continue };
                    if v <= 0.0 {
                        continue;
                    }
                    let reached = d.spectrum_base_shear * d.force_factor / v;
                    let ok = reached >= s.ratio * (1.0 - 1e-9);
                    let msg = if d.force_factor > 1.0 {
                        format!(
                            "Vt = {} of V: the forces were scaled by V/Vt = {} so that the spectrum base shear reaches {} of V; displacements × {}.",
                            pct(d.spectrum_base_shear / v),
                            num(d.force_factor),
                            pct(s.ratio),
                            num(d.displacement_factor)
                        )
                    } else {
                        format!("Vt = {} of V: at least {} without scaling (12.9.1.4.1 scales up only).", pct(d.spectrum_base_shear / v), pct(s.ratio))
                    };
                    c.checks.push(
                        ComplianceCheck::new(
                            Topic::SpectrumScaling,
                            format!("compliance.scaling.{}.{dir}", case.name),
                            ASCE_7_22,
                            "12.9.1.4",
                            format!("Spectrum case {}, {dir}", case.name),
                        )
                        .input("Vt (modal base shear)", d.spectrum_base_shear, Quantity::Force)
                        .input("V (static base shear)", v, Quantity::Force)
                        .input("Force factor", d.force_factor, Quantity::Dimensionless)
                        .input("Displacement factor", d.displacement_factor, Quantity::Dimensionless)
                        .result("Scaled Vt / V", reached, Quantity::Dimensionless)
                        .limit("≥", "Required", s.ratio, Quantity::Dimensionless)
                        .status(if ok { Status::Pass } else { Status::Fail }, msg),
                    );
                }
            }
            (None, _) => match code {
                Code::Asce(def, _) => {
                    let LoadCaseKind::ResponseSpectrum { loads, .. } = &case.kind else { continue };
                    let mut dirs: Vec<usize> = loads.iter().map(|l| l.direction).filter(|d| *d < 2).collect();
                    dirs.dedup();
                    for d in dirs {
                        let dir = ["X", "Y"][d];
                        let id = format!("compliance.scaling.{}.{dir}", case.name);
                        let title = format!("Spectrum case {}, {dir}", case.name);
                        // Vt: the combined base shear of the case (no scaling applied).
                        let vt = sr.max.base_reaction[d].abs();
                        let check = ComplianceCheck::new(Topic::SpectrumScaling, id, ASCE_7_22, "12.9.1.4", title);
                        // V as last generated, else as the seismic loads give it on these results.
                        let v = def
                            .generated_direction(d)
                            .map(|g| g.base_shear)
                            .or_else(|| outcome.and_then(|o| o.directions.iter().find(|r| r.direction.index() == d)).map(|r| r.base_shear))
                            .filter(|v| *v > 0.0);
                        let Some(v) = v else {
                            c.checks.push(check.input("Vt (modal base shear)", vt, Quantity::Force).status(
                                Status::Warn,
                                "Not scaled, and the static base shear V is not known (generate the seismic loads in this direction): 12.9.1.4.1 asks for the forces to be scaled where Vt is below 100 % of V.",
                            ));
                            continue;
                        };
                        let ok = vt >= v * (1.0 - 1e-9);
                        let msg = if ok {
                            format!("Vt = {} of V without scaling: at least 100 %.", pct(vt / v))
                        } else {
                            format!("Vt = {} of V and the case is not scaled: where its forces are used for design, 12.9.1.4.1 asks for them × V/Vt = {}. Switch on the scaling in the case's code rules.", pct(vt / v), num(v / vt.max(1e-30)))
                        };
                        c.checks.push(
                            check
                                .input("Vt (modal base shear)", vt, Quantity::Force)
                                .input("V (static base shear)", v, Quantity::Force)
                                .result("Vt / V", vt / v, Quantity::Dimensionless)
                                .limit("≥", "Required", 1.0, Quantity::Dimensionless)
                                .status(if ok { Status::Pass } else { Status::Warn }, msg),
                        );
                    }
                }
                Code::En(..) => c.notes.push(format!(
                    "Spectrum case {}: EN 1998-1 4.3.3.3 has no rule to scale the modal response to the lateral force method base shear; not scaled.",
                    case.name
                )),
                _ => {}
            },
            (Some(_), None) => c.notes.push(format!("Spectrum case {}: the scaling was asked for but the analysis recorded none (no static base shear known; generate the seismic loads first).", case.name)),
        }
    }
}

fn irregularity(model: &Model, results: &AnalysisResults, code: &Code, outcome: Option<&Result<SeismicOutcome, String>>, c: &mut Compliance) {
    let asce = match code {
        Code::Asce(_, p) => Some(*p),
        Code::En(..) => None,
        _ => return,
    };
    let outcome = match outcome {
        Some(Ok(o)) => o,
        None => return,
        Some(Err(e)) => {
            c.notes.push(format!("Irregularities: the seismic loads could not be evaluated ({e})."));
            return;
        }
    };
    let ind = match keystone_loads::seismic::indicators(model, outcome, results) {
        Ok(i) => i,
        Err(e) => {
            c.notes.push(format!("Irregularities: {e}"));
            return;
        }
    };
    for row in &ind.rows {
        let dir = row.direction.label();
        if let (Some(t), Some(_)) = (row.torsion_ratio, asce) {
            let (status, msg) = if t > 1.2 {
                let graded = if t > 1.6 {
                    " TIR > 1.6: accidental torsion by mass offset in a modal analysis is restricted (12.9.1.5)."
                } else if t > 1.4 {
                    " TIR > 1.4: accidental torsion enters design also in SDC B (12.8.4.2.1); the redundancy and height-limit rules of SDC D–F apply (12.3.4.2, 12.2.5.4)."
                } else {
                    ""
                };
                (Status::Warn, format!("Type 1 torsional irregularity: in SDC C–F accidental torsion is included in design and amplified by Ax (12.8.4.2.1, 12.8.4.3); in SDC D–F 100 % + 30 % orthogonal effects apply (12.5.4).{graded}"))
            } else {
                (Status::Pass, "No Type 1 torsional irregularity by the drift criterion (TIR ≤ 1.2).".to_string())
            };
            c.checks.push(
                ComplianceCheck::new(Topic::Irregularity, format!("compliance.torsion.{}.{dir}", row.storey), ASCE_7_22, "Table 12.3-1 Type 1", format!("Torsion, storey {}, {dir}", row.storey))
                    .input("Δmax/Δavg of the end drifts", t, Quantity::Dimensionless)
                    .result("TIR", t, Quantity::Dimensionless)
                    .limit("≤", "Regular", 1.2, Quantity::Dimensionless)
                    .status(status, msg),
            );
        }
        let ratios = [row.stiffness_to_above.map(|r| (r, 0.7, 0.6, "of the storey above")), row.stiffness_to_three_above.map(|r| (r, 0.8, 0.7, "of the mean of the three storeys above"))];
        if asce.is_some() {
            for (r, soft, extreme, what) in ratios.into_iter().flatten() {
                let key = if soft == 0.7 { "above" } else { "three_above" };
                let (status, msg) = if r < extreme {
                    (Status::Warn, format!("Extreme soft storey (Type 1b): the storey stiffness is {} {what}, below {}.", pct(r), pct(extreme)))
                } else if r < soft {
                    (Status::Warn, format!("Soft storey (Type 1a): the storey stiffness is {} {what}, below {}.", pct(r), pct(soft)))
                } else {
                    (Status::Pass, format!("The storey stiffness is {} {what}: no soft storey by this criterion.", pct(r)))
                };
                c.checks.push(
                    ComplianceCheck::new(
                        Topic::Irregularity,
                        format!("compliance.soft_storey.{}.{dir}.{key}", row.storey),
                        ASCE_7_22,
                        "Table 12.3-2 Type 1a/1b",
                        format!("Stiffness, storey {}, {dir} ({})", row.storey, if soft == 0.7 { "to the storey above" } else { "to the three above" }),
                    )
                    .input("Storey stiffness Vx/Δ", row.stiffness.unwrap_or(0.0), Quantity::TranslationalStiffness)
                    .result("Stiffness ratio", r, Quantity::Dimensionless)
                    .limit("≥", "Regular", soft, Quantity::Dimensionless)
                    .status(status, msg),
                );
            }
        }
    }
    if let Some(p) = asce {
        if p.strength.is_empty() {
            c.notes.push("Table 12.3-1 Type 1, strength criterion (more than 75 % of a storey's lateral strength on one side of the centre of mass): not checked, the lateral strength of the elements is not given in the seismic loads.".into());
        } else {
            match keystone_loads::seismic::asce7::elf::strength_shares(p, &outcome.storeys) {
                Ok(shares) => {
                    for s in shares {
                        let dir = s.direction.label();
                        c.checks.push(
                            ComplianceCheck::new(Topic::Irregularity, format!("compliance.strength.{}.{dir}", s.storey), ASCE_7_22, "Table 12.3-1 Type 1", format!("Lateral strength, storey {}, {dir}", s.storey))
                                .input("Strength on the + side", s.plus, Quantity::Force)
                                .input("Strength on the − side", s.minus, Quantity::Force)
                                .input("Total strength", s.total, Quantity::Force)
                                .result("Largest share on one side", s.share, Quantity::Dimensionless)
                                .limit("≤", "Regular", 0.75, Quantity::Dimensionless)
                                .status(
                                    if s.irregular { Status::Warn } else { Status::Pass },
                                    if s.irregular { "Type 1 torsional irregularity by the strength criterion." } else { "No Type 1 irregularity by the strength criterion." },
                                ),
                        );
                    }
                }
                Err(e) => c.notes.push(format!("Table 12.3-1 Type 1, strength criterion: {e}")),
            }
        }
        c.notes.push("Irregularities not evaluated by the program: Table 12.3-1 Types 2–5 and Table 12.3-2 Types 2–5 (mass, geometry, in-plane and out-of-plane discontinuities, weak storey).".into());
    } else {
        c.notes.push("EN 1998-1 4.2.3 regularity criteria in plan and elevation are not evaluated by the program (the storey stiffness indicators are in the seismic loads window).".into());
    }
}

/// The gravity sources of Px: the given ones, else the dead, superimposed
/// dead and live linear static cases at 1.0, each pattern once.
pub fn gravity_sources(model: &Model, opts: &ComplianceOptions) -> Vec<ResultSource> {
    if let Some(g) = &opts.gravity {
        return g.clone();
    }
    let mut used = BTreeSet::new();
    let mut out = Vec::new();
    for (id, case) in model.cases.iter() {
        let LoadCaseKind::LinearStatic { loads, .. } = &case.kind else { continue };
        if loads.is_empty() {
            continue;
        }
        let gravity = loads.iter().all(|pf| {
            (pf.factor - 1.0).abs() < 1e-9
                && model.patterns.get(pf.pattern).is_some_and(|p| matches!(p.kind, PatternType::Dead | PatternType::SuperDead | PatternType::Live))
        });
        if gravity && loads.iter().all(|pf| !used.contains(&pf.pattern)) {
            used.extend(loads.iter().map(|pf| pf.pattern));
            out.push(ResultSource::Case(id));
        }
    }
    out
}

/// The lateral sources θ is computed for: the static cases the seismic
/// loads generated, else the response spectrum cases.
fn lateral_sources(model: &Model, def: &SeismicLoads, results: &AnalysisResults) -> Vec<ResultSource> {
    let generated: Vec<ResultSource> = def
        .cases
        .iter()
        .filter(|c| model.cases.get(**c).is_some_and(|x| matches!(x.kind, LoadCaseKind::LinearStatic { .. })))
        .map(|c| ResultSource::Case(*c))
        .filter(|s| results.envelope(*s).is_some())
        .collect();
    if !generated.is_empty() {
        return generated;
    }
    model.cases.iter().filter(|(id, c)| matches!(c.kind, LoadCaseKind::ResponseSpectrum { .. }) && results.spectrum(*id).is_some()).map(|(id, _)| ResultSource::Case(id)).collect()
}

/// θ of one storey and direction for one source.
struct Theta {
    source: ResultSource,
    shear: f64,
    drift: f64,
    theta: f64,
}

fn stability(model: &Model, results: &AnalysisResults, code: &Code, opts: &ComplianceOptions, c: &mut Compliance) {
    let def = match code {
        Code::Asce(def, _) | Code::En(def, _) => *def,
        _ => return,
    };
    let edition = code.edition().unwrap_or(NOT_A_CODE);
    if model.storeys.is_empty() {
        c.notes.push("Stability coefficient θ: the model has no storeys (Define › Storeys…), so storey shears and gravity loads cannot be cut.".into());
        return;
    }
    let lateral = lateral_sources(model, def, results);
    if lateral.is_empty() {
        c.notes.push("Stability coefficient θ: no analysed seismic case (generate the seismic loads with load cases and run the analysis).".into());
        return;
    }
    let gravity: Vec<ResultSource> = gravity_sources(model, opts).into_iter().filter(|s| results.envelope(*s).is_some()).collect();
    if gravity.is_empty() {
        c.notes.push("Stability coefficient θ: no analysed gravity case (dead, superimposed dead and live cases at 1.0) for Px.".into());
        return;
    }
    let sr: StoreyResults = keystone_solver::post::storey_results(model, results, None);
    let gravity_names = gravity.iter().map(|s| model.source_name(*s)).collect::<Vec<_>>().join(" + ");
    let pdelta = model.options.p_delta.is_some();
    for (k, info) in sr.storeys.iter().enumerate() {
        // Px: the vertical force at the storey's bottom cut of the gravity cases.
        let mut px = 0.0;
        let mut have = true;
        for g in &gravity {
            match sr.rows_of(*g, "").into_iter().find(|r| r.storey == k).and_then(|r| r.axial) {
                Some(a) => px += a,
                None => have = false,
            }
        }
        if !have {
            c.notes.push(format!("Stability coefficient θ, storey {}: the storey cut has no gravity force ({}).", info.name, info.cut_error.clone().unwrap_or_else(|| "no result".into())));
            continue;
        }
        let px = px.abs();
        for (d, dir) in [(0usize, "X"), (1, "Y")] {
            let mut best: Option<Theta> = None;
            for &src in &lateral {
                let step = if results.is_envelope(src) { "Max" } else { "" };
                let Some(row) = sr.rows_of(src, step).into_iter().find(|r| r.storey == k) else { continue };
                let (Some(v), Some(dr)) = (row.shear, row.drift[d]) else { continue };
                // The direction the case loads (a case in X also shears Y a little).
                if v[d].abs() <= 0.0 || v[d].abs() < 0.5 * v[0].abs().max(v[1].abs()) {
                    continue;
                }
                let h = info.height;
                if !(h > 0.0) || !(dr.max > 0.0) {
                    continue;
                }
                let theta = match code {
                    Code::Asce(..) => px * dr.max / (v[d].abs() * h),
                    Code::En(_, p) => px * p.q * dr.max / (v[d].abs() * h),
                    _ => unreachable!(),
                };
                if best.as_ref().is_none_or(|b| theta > b.theta) {
                    best = Some(Theta { source: src, shear: v[d].abs(), drift: dr.max, theta });
                }
            }
            let Some(b) = best else { continue };
            let title = format!("Storey {}, {dir} ({})", info.name, model.source_name(b.source));
            let id = format!("compliance.theta.{}.{dir}", info.name);
            let check = match code {
                Code::Asce(_, p) => {
                    let ie = importance(p);
                    let theta_max = (0.5 / (opts.beta * p.cd)).min(0.25);
                    let (status, msg) = if b.theta <= 0.10 {
                        (Status::Pass, "θ ≤ 0.10: P-Delta effects need not be considered (12.8.7).".to_string())
                    } else if b.theta <= theta_max {
                        if pdelta {
                            (Status::Pass, format!("0.10 < θ ≤ θmax = {}: P-Delta effects must be considered; the analysis includes P-Delta.", num(theta_max)))
                        } else {
                            (Status::Warn, format!("0.10 < θ ≤ θmax = {}: P-Delta effects must be considered — multiply displacements and member forces by 1/(1 − θ) = {}, or analyse with P-Delta.", num(theta_max), num(1.0 / (1.0 - b.theta))))
                        }
                    } else {
                        (Status::Fail, format!("θ > θmax = {}: the structure is potentially unstable and should be redesigned (12.8.7).", num(theta_max)))
                    };
                    ComplianceCheck::new(Topic::Stability, id, edition, "12.8.7", title)
                        .input("Px", px, Quantity::Force)
                        .input("Δe (elastic drift)", b.drift, Quantity::Displacement)
                        .input("Δ = Cd·Δe/Ie", p.cd * b.drift / ie, Quantity::Displacement)
                        .input("Vx", b.shear, Quantity::Force)
                        .input("hsx", info.height, Quantity::Length)
                        .input("Cd", p.cd, Quantity::Dimensionless)
                        .input("Ie", ie, Quantity::Dimensionless)
                        .input("β", opts.beta, Quantity::Dimensionless)
                        .result("θ = Px·Δ·Ie/(Vx·hsx·Cd)", b.theta, Quantity::Dimensionless)
                        .limit("≤", "θmax = 0.5/(β·Cd) ≤ 0.25", theta_max, Quantity::Dimensionless)
                        .status(status, msg)
                }
                Code::En(_, p) => {
                    let (status, msg) = if b.theta <= 0.10 {
                        (Status::Pass, "θ ≤ 0.10: second-order effects need not be taken into account (4.4.2.2(2)).".to_string())
                    } else if b.theta <= 0.2 {
                        if pdelta {
                            (Status::Pass, "0.1 < θ ≤ 0.2: second-order effects must be taken into account; the analysis includes P-Delta.".to_string())
                        } else {
                            (Status::Warn, format!("0.1 < θ ≤ 0.2: multiply the seismic action effects by 1/(1 − θ) = {} (4.4.2.2(3)), or analyse with P-Delta.", num(1.0 / (1.0 - b.theta))))
                        }
                    } else if b.theta <= 0.3 {
                        (if pdelta { Status::Note } else { Status::Warn }, "0.2 < θ ≤ 0.3: the approximation 1/(1 − θ) of 4.4.2.2(3) does not apply; take second-order effects into account by analysis.".to_string())
                    } else {
                        (Status::Fail, "θ > 0.3: not permitted (4.4.2.2(4)); the structure must be stiffened.".to_string())
                    };
                    ComplianceCheck::new(Topic::Stability, id, edition, "4.4.2.2", title)
                        .input("Ptot", px, Quantity::Force)
                        .input("de (elastic drift)", b.drift, Quantity::Displacement)
                        .input("q", p.q, Quantity::Dimensionless)
                        .input("dr = q·de", p.q * b.drift, Quantity::Displacement)
                        .input("Vtot", b.shear, Quantity::Force)
                        .input("h", info.height, Quantity::Length)
                        .result("θ = Ptot·dr/(Vtot·h)", b.theta, Quantity::Dimensionless)
                        .limit("≤", "Limit (second order not needed)", 0.10, Quantity::Dimensionless)
                        .status(status, msg)
                }
                _ => unreachable!(),
            };
            c.checks.push(check);
        }
    }
    if c.topic(Topic::Stability).next().is_some() {
        c.notes.push(format!(
            "θ: Px from {gravity_names} (vertical force at the storey's bottom cut, load factors 1.0); Δ the largest drift over the storey's column lines (on the safe side of the drift at the centre of mass); the seismic case with the largest θ governs{}.",
            if pdelta { "; the drifts include the P-Delta analysis" } else { "" }
        ));
    }
}

fn drift(check: Option<&DriftCheck>, code: &Code, c: &mut Compliance) {
    let seismic = !matches!(code, Code::None);
    let Some(d) = check else {
        if seismic {
            c.notes.push("Storey drift: not run on these results (Design › Storey drift check…, seismic criterion).".into());
        }
        return;
    };
    let DriftCriterion::Seismic { cd, ie, allowable_ratio } = d.criterion else {
        if seismic {
            c.notes.push("Storey drift: the drift check was run with the wind criterion; run it with the seismic criterion (Cd, Ie, allowable ratio) for the seismic record.".into());
        }
        return;
    };
    let (edition, clause) = match code {
        Code::Asce(..) => (ASCE_7_22, "12.8.6, 12.12.1"),
        _ => (NOT_A_CODE, ""),
    };
    if let Code::Asce(_, p) = code {
        let pie = importance(p);
        if (p.cd - cd).abs() > 1e-9 || (pie - ie).abs() > 1e-9 {
            c.checks.push(
                ComplianceCheck::new(Topic::Drift, "compliance.drift.factors".into(), ASCE_7_22, "12.8.6", "Cd and Ie of the drift check".into())
                    .input("Cd of the drift check", cd, Quantity::Dimensionless)
                    .input("Cd of the seismic loads", p.cd, Quantity::Dimensionless)
                    .input("Ie of the drift check", ie, Quantity::Dimensionless)
                    .input("Ie of the seismic loads", pie, Quantity::Dimensionless)
                    .status(Status::Warn, "The drift check uses other Cd or Ie than the seismic loads: run it again with the values of the seismic force-resisting system."),
            );
        }
    }
    if matches!(code, Code::En(..)) {
        c.notes.push("Storey drift: the check amplifies the elastic drifts by Cd/Ie as entered; the EN 1998-1 4.4.3.2 damage limitation (ν·dr against 0.005h, 0.0075h or 0.010h) is not evaluated as such.".into());
    }
    // One line per storey: the governing source and direction.
    let mut names: Vec<&str> = Vec::new();
    for s in &d.storeys {
        if !names.contains(&s.name.as_str()) {
            names.push(&s.name);
        }
    }
    for name in names {
        let Some(s) = d.storeys.iter().filter(|s| s.name == name && s.status != CheckStatus::NoResults).max_by(|a, b| a.ratio.total_cmp(&b.ratio)) else { continue };
        let (dir, dd) = match (&s.x, &s.y) {
            (Some(x), Some(y)) => {
                if x.utilisation >= y.utilisation { ("X", x) } else { ("Y", y) }
            }
            (Some(x), None) => ("X", x),
            (None, Some(y)) => ("Y", y),
            (None, None) => continue,
        };
        let ok = s.status == CheckStatus::Pass;
        let mut check = ComplianceCheck::new(Topic::Drift, format!("compliance.drift.{name}"), edition, clause, format!("Storey {name}, {dir} ({})", s.source_name))
            .input("Δe (elastic drift)", dd.max_drift * ie / cd, Quantity::Displacement)
            .input("Cd", cd, Quantity::Dimensionless)
            .input("Ie", ie, Quantity::Dimensionless)
            .input("Δ = Cd·Δe/Ie", dd.max_drift, Quantity::Displacement)
            .input("h", s.height, Quantity::Length)
            .result("Δ/h", dd.drift_ratio, Quantity::Dimensionless)
            .limit("≤", "Allowable Δa/h (entered)", allowable_ratio, Quantity::Dimensionless)
            .status(
                if ok { Status::Pass } else { Status::Fail },
                if ok {
                    format!("Utilisation {} on the column line {}–{}.", num(dd.utilisation), dd.lower_name, dd.upper_name)
                } else {
                    format!("Utilisation {} on the column line {}–{}: the drift exceeds the allowable.", num(dd.utilisation), dd.lower_name, dd.upper_name)
                },
            );
        check.objects.extend(dd.lower_joint.into_iter().chain(dd.upper_joint).map(ObjectRef::Joint));
        c.checks.push(check);
    }
}

/// The review items of the compliance record: one per topic and seismic
/// rule (θ, drift, irregularity, spectrum scaling) with its worst line.
/// Equilibrium and modal mass are reviewed in their own categories.
pub(super) fn review_items(c: &Compliance, units: &UnitSystem, out: &mut Vec<ReviewItem>) {
    let cat = Category::Compliance;
    for topic in [Topic::Irregularity, Topic::Stability, Topic::Drift, Topic::SpectrumScaling] {
        let checks: Vec<&ComplianceCheck> = c.topic(topic).collect();
        let Some(worst) = checks.iter().min_by_key(|c| c.status) else { continue };
        // The worst status, then the largest result of that status.
        let governing = checks
            .iter()
            .filter(|x| x.status == worst.status)
            .max_by(|a, b| a.result.as_ref().map_or(0.0, |v| v.value).total_cmp(&b.result.as_ref().map_or(0.0, |v| v.value)))
            .unwrap_or(worst);
        let failing = checks.iter().filter(|x| x.status <= Status::Warn).count();
        let mut msg = format!("{} line(s), {failing} not passing. Governing: {} ({}): ", checks.len(), governing.title, governing.reference());
        let result = governing.result_text(units);
        if !result.is_empty() {
            msg.push_str(&result);
            let limit = governing.limit_text(units);
            if !limit.is_empty() {
                msg.push_str(&format!(" {limit}"));
            }
            msg.push_str(". ");
        }
        msg.push_str(&governing.message);
        let mut item = ReviewItem::new(cat, format!("compliance.{}", topic.key()), governing.status, topic.label(), msg).objects(governing.objects.iter().copied());
        if let Some(r) = &governing.result {
            item = item.value(r.label.clone(), r.value, r.quantity);
        }
        out.push(item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theta_max_follows_cd_and_is_capped() {
        // 0.5/(β·Cd): Cd = 5.5 → 0.0909; Cd = 1.5 → 0.333 capped at 0.25.
        let tm = |cd: f64| (0.5 / (1.0 * cd)).min(0.25);
        assert!((tm(5.5) - 0.090_909).abs() < 1e-6);
        assert_eq!(tm(1.5), 0.25);
    }

    #[test]
    fn check_texts_are_in_display_units() {
        let u = UnitSystem::KN_M_C;
        let c = ComplianceCheck::new(Topic::Stability, "x".into(), ASCE_7_22, "12.8.7", "Storey 1, X".into())
            .input("Px", 1.0e6, Quantity::Force)
            .result("θ", 0.0512, Quantity::Dimensionless)
            .limit("≤", "θmax", 0.0909, Quantity::Dimensionless);
        assert_eq!(c.reference(), "ASCE 7-22 12.8.7");
        assert_eq!(c.inputs_text(&u), "Px = 1000 kN");
        assert_eq!(c.result_text(&u), "θ = 0.0512");
        assert_eq!(c.limit_text(&u), "≤ 0.0909");
    }
}
