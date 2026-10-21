//! Model review (roadmap W1): the checks a checking engineer makes first on
//! an analysis model, as a checklist of items that pass, carry a note, warn
//! or fail, each with its numbers and the objects involved.
//!
//! The spec is the "detailed design checks on models" of the IStructE
//! checking regime (independently verify the inputs — geometry, loads,
//! boundary conditions, combinations — and the outputs against simplified
//! models; confirm stability; confirm materials are consistent) and the
//! reviewer tasks of the Massachusetts independent structural engineering
//! review guide (check design loads, criteria and assumptions, and that the
//! structure is conceptually correct), see `docs/research/verified-facts.md`
//! §4. The categories:
//!
//! * [`Category::Equilibrium`]: per static load case, the applied loads summed
//!   independently from the model's load definitions (joint, frame, area,
//!   floor-load-generated, self weight, generated seismic and notional loads)
//!   against the sum of the support and spring reactions, forces and moments
//!   about a reference point ([`equilibrium`]);
//! * [`Category::Loads`]: load intensity per floor area against plausibility
//!   ranges, patterns without load, loads without a load path, self-weight
//!   multipliers ([`loads`]);
//! * [`Category::MassModal`]: mass against the dead load, cumulative mass
//!   participation, torsional first modes ([`modal`]);
//! * [`Category::Stability`]: the analysis error or the solver's warnings
//!   (mechanisms, ill-conditioning) with the joints named, P-Delta
//!   ([`stability`]);
//! * [`Category::HandCheck`]: seismic base shear against Cs·W, gravity per
//!   column against the most loaded column ([`hand_check`]);
//! * [`Category::Hygiene`]: the model check summarised, material and section
//!   plausibility, pinned joints, very short or long members, supports
//!   ([`hygiene`]);
//! * [`Category::Serviceability`]: the deflection and storey drift checks when
//!   they have been run ([`service`]);
//! * [`Category::Compliance`]: the seismic code checks of the compliance
//!   record (irregularities, θ, drift with Cd/Ie, spectrum scaling), one item
//!   per topic with its governing line ([`compliance`]; the full record is the
//!   report's "Code compliance" chapter).
//!
//! Thresholds live in [`ReviewOptions`]. Ranges that are not code values
//! (load intensities, material constants, mass ratios, the 90 % modal mass
//! target) are labelled as plausibility ranges or practice targets in every
//! message. [`basis`] builds the "Design criteria and assumptions" record
//! that starts the calculation package (W2).

pub mod balance;
pub mod basis;
pub mod compliance;
mod equilibrium;
mod format;
mod hand_check;
mod hygiene;
mod loads;
mod modal;
mod service;
mod stability;

pub use basis::DesignBasis;

use crate::Session;
use keystone_core::check::ObjectRef;
use keystone_design::common::serviceability::{DriftCheck, MemberDeflection};
use keystone_design::steel::aisc360::sidesway::{SideswayOptions, SideswayReport, storey_amplification};
use keystone_core::{MaterialKind, Model, PatternType, Quantity, UnitSystem};
use keystone_solver::{AnalysisError, AnalysisResults};

/// Outcome of one review item, worst first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Status {
    Fail,
    Warn,
    /// Information the reviewer should read (not a problem by itself), or a
    /// check that could not be made (with the reason).
    Note,
    Pass,
}

impl Status {
    pub const ALL: [Status; 4] = [Self::Fail, Self::Warn, Self::Note, Self::Pass];

    pub fn label(self) -> &'static str {
        match self {
            Self::Fail => "Fail",
            Self::Warn => "Warning",
            Self::Note => "Note",
            Self::Pass => "Pass",
        }
    }

    /// Short upper-case tag for text and Markdown output.
    pub fn tag(self) -> &'static str {
        match self {
            Self::Fail => "FAIL",
            Self::Warn => "WARN",
            Self::Note => "NOTE",
            Self::Pass => "PASS",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Fail => "fail",
            Self::Warn => "warn",
            Self::Note => "note",
            Self::Pass => "pass",
        }
    }
}

/// Group of review items, in reading order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    Equilibrium,
    Loads,
    MassModal,
    Stability,
    HandCheck,
    Hygiene,
    Serviceability,
    Compliance,
}

impl Category {
    pub const ALL: [Category; 8] =
        [Self::Equilibrium, Self::Loads, Self::MassModal, Self::Stability, Self::HandCheck, Self::Hygiene, Self::Serviceability, Self::Compliance];

    pub fn label(self) -> &'static str {
        match self {
            Self::Equilibrium => "Equilibrium per load case",
            Self::Loads => "Load sanity",
            Self::MassModal => "Mass and modal",
            Self::Stability => "Stability and conditioning",
            Self::HandCheck => "Hand-check estimates",
            Self::Hygiene => "Model hygiene",
            Self::Serviceability => "Drift and deflection",
            Self::Compliance => "Seismic code checks",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Equilibrium => "equilibrium",
            Self::Loads => "loads",
            Self::MassModal => "mass_modal",
            Self::Stability => "stability",
            Self::HandCheck => "hand_check",
            Self::Hygiene => "hygiene",
            Self::Serviceability => "serviceability",
            Self::Compliance => "compliance",
        }
    }
}

/// A number behind an item, stored in SI and shown in the model's units.
#[derive(Debug, Clone, PartialEq)]
pub struct ReviewValue {
    pub label: String,
    /// SI value (N, m, Pa, kg, s; ratios as fractions).
    pub value: f64,
    pub quantity: Quantity,
}

impl ReviewValue {
    pub fn new(label: impl Into<String>, value: f64, quantity: Quantity) -> Self {
        Self { label: label.into(), value, quantity }
    }

    /// "label = value unit" in display units.
    pub fn display(&self, units: &UnitSystem) -> String {
        format!("{} = {}", self.label, format::quantity(units, self.quantity, self.value))
    }
}

/// One line of the checklist.
#[derive(Debug, Clone, PartialEq)]
pub struct ReviewItem {
    /// Stable identifier, e.g. `equilibrium.case.DEAD` or `hygiene.supports`.
    pub id: String,
    pub category: Category,
    pub status: Status,
    /// What was checked, e.g. "Case DEAD" or "Mass participation, case MODAL".
    pub title: String,
    /// The finding, with numbers in the model's display units.
    pub message: String,
    pub values: Vec<ReviewValue>,
    /// Objects to select and frame when the item is clicked.
    pub objects: Vec<ObjectRef>,
}

impl ReviewItem {
    pub fn new(category: Category, id: impl Into<String>, status: Status, title: impl Into<String>, message: impl Into<String>) -> Self {
        Self { id: id.into(), category, status, title: title.into(), message: message.into(), values: Vec::new(), objects: Vec::new() }
    }

    pub fn value(mut self, label: impl Into<String>, value: f64, quantity: Quantity) -> Self {
        self.values.push(ReviewValue::new(label, value, quantity));
        self
    }

    pub fn objects(mut self, objects: impl IntoIterator<Item = ObjectRef>) -> Self {
        self.objects.extend(objects);
        self
    }
}

/// A plausibility range of the gravity load per floor area of one pattern
/// type (Pa). Typical practice values, not code values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoadRange {
    pub kind: PatternType,
    pub min: f64,
    pub max: f64,
}

/// Plausibility ranges of a material kind (SI). Not code values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaterialRange {
    pub kind: MaterialKind,
    /// Modulus of elasticity, Pa.
    pub e: (f64, f64),
    /// Mass per volume, kg/m³.
    pub density: (f64, f64),
}

/// Thresholds of the review. Every range here is a plausibility range or a
/// practice target, not a code requirement, and is labelled so in messages.
#[derive(Debug, Clone, PartialEq)]
pub struct ReviewOptions {
    /// Relative equilibrium error up to which a case passes.
    pub equilibrium_pass: f64,
    /// Relative equilibrium error above which a case fails (warning between).
    pub equilibrium_fail: f64,
    /// Gravity load per floor area by pattern type.
    pub load_ranges: Vec<LoadRange>,
    pub material_ranges: Vec<MaterialRange>,
    /// Range of (mass × g) / (dead + superimposed dead load) that passes.
    pub mass_to_dead: (f64, f64),
    /// Cumulative effective modal mass per horizontal direction (usual practice: 90 %).
    pub mass_participation_target: f64,
    /// Share of mode 1's kinetic energy in floor rotation above which the
    /// mode is called torsional.
    pub torsional_share: f64,
    /// Members shorter than this fraction of the median frame length are listed.
    pub short_member_ratio: f64,
    /// Members longer than this multiple of the median frame length are listed.
    pub long_member_ratio: f64,
    /// Most loaded column over the average per column above which the
    /// gravity hand check warns.
    pub column_ratio_warn: f64,
    /// Relative difference allowed between the generated seismic loads and the
    /// generator's base shear.
    pub seismic_tolerance: f64,
    /// At most this many items of one kind are listed one by one.
    pub max_items: usize,
    /// Choices of the compliance checks (gravity cases of θ, β).
    pub compliance: compliance::ComplianceOptions,
}

impl Default for ReviewOptions {
    fn default() -> Self {
        const KPA: f64 = 1.0e3;
        const GPA: f64 = 1.0e9;
        Self {
            equilibrium_pass: 1.0e-4,
            equilibrium_fail: 1.0e-2,
            load_ranges: vec![
                LoadRange { kind: PatternType::Dead, min: 3.0 * KPA, max: 15.0 * KPA },
                LoadRange { kind: PatternType::SuperDead, min: 0.5 * KPA, max: 6.0 * KPA },
                LoadRange { kind: PatternType::Live, min: 1.5 * KPA, max: 10.0 * KPA },
            ],
            material_ranges: vec![
                MaterialRange { kind: MaterialKind::Steel, e: (190.0 * GPA, 215.0 * GPA), density: (7_700.0, 8_100.0) },
                MaterialRange { kind: MaterialKind::Rebar, e: (190.0 * GPA, 215.0 * GPA), density: (7_700.0, 8_100.0) },
                MaterialRange { kind: MaterialKind::Concrete, e: (15.0 * GPA, 55.0 * GPA), density: (1_400.0, 2_800.0) },
                MaterialRange { kind: MaterialKind::Aluminum, e: (60.0 * GPA, 80.0 * GPA), density: (2_500.0, 2_900.0) },
            ],
            mass_to_dead: (0.95, 1.5),
            mass_participation_target: 0.9,
            torsional_share: 0.5,
            short_member_ratio: 0.05,
            long_member_ratio: 8.0,
            column_ratio_warn: 4.0,
            seismic_tolerance: 5.0e-3,
            max_items: 50,
            compliance: compliance::ComplianceOptions::default(),
        }
    }
}

/// What the review looks at besides the model.
#[derive(Clone, Copy, Default)]
pub struct ReviewInputs<'a> {
    pub results: Option<&'a AnalysisResults>,
    /// The error of the last analysis of this model, when it failed.
    pub analysis_error: Option<&'a AnalysisError>,
    pub deflections: Option<&'a [MemberDeflection]>,
    pub drift: Option<&'a DriftCheck>,
    /// Storey sidesway amplification of an AISC 360 steel design (C2.2b(d),
    /// Appendix 7.2.1(b)), when computed.
    pub sidesway: Option<&'a SideswayReport>,
}

/// The review of a model: items in category order, worst first within each.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelReview {
    pub title: String,
    pub units: UnitSystem,
    /// Analysis results were available.
    pub analysed: bool,
    pub items: Vec<ReviewItem>,
}

/// Note shown with the review (text, Markdown).
pub const RANGES_NOTE: &str = "Ranges marked \"plausibility range\" or \"practice target\" are typical values from common practice, \
not code requirements; they flag numbers worth a second look. Thresholds are set in the review options.";

impl ModelReview {
    /// Number of items per status, in [`Status::ALL`] order.
    pub fn counts(&self) -> [usize; 4] {
        Status::ALL.map(|s| self.items.iter().filter(|i| i.status == s).count())
    }

    /// The worst status of all items (`Pass` when there are none).
    pub fn worst(&self) -> Status {
        self.items.iter().map(|i| i.status).min().unwrap_or(Status::Pass)
    }

    /// Items of one category.
    pub fn category(&self, c: Category) -> impl Iterator<Item = &ReviewItem> {
        self.items.iter().filter(move |i| i.category == c)
    }

    pub fn item(&self, id: &str) -> Option<&ReviewItem> {
        self.items.iter().find(|i| i.id == id)
    }

    /// "3 fail, 2 warnings, 5 notes, 20 pass".
    pub fn summary(&self) -> String {
        let [f, w, n, p] = self.counts();
        let s = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        format!("{}, {}, {}, {}", s(f, "fail", "fail"), s(w, "warning", "warnings"), s(n, "note", "notes"), s(p, "pass", "pass"))
    }

    /// The review as Markdown (for the calculation package).
    pub fn to_markdown(&self, model: &Model) -> String {
        format::markdown(self, model)
    }

    /// The review as plain text (command line).
    pub fn to_text(&self, model: &Model) -> String {
        format::text(self, model)
    }

    /// The review as JSON: values in SI with their unit, objects by name.
    pub fn to_json(&self, model: &Model) -> serde_json::Value {
        format::json(self, model)
    }
}

/// Reviews `model` with what `inputs` supplies.
pub fn review(model: &Model, inputs: ReviewInputs<'_>, opts: &ReviewOptions) -> ModelReview {
    let mut items = Vec::new();
    let ctx = loads::LoadContext::new(model);
    equilibrium::check(model, &ctx, inputs.results, opts, &mut items);
    loads::check(model, &ctx, opts, &mut items);
    modal::check(model, &ctx, inputs.results, opts, &mut items);
    stability::check(model, inputs.results, inputs.analysis_error, opts, &mut items);
    stability::sidesway(inputs.sidesway, &mut items);
    hand_check::check(model, &ctx, inputs.results, opts, &mut items);
    hygiene::check(model, opts, &mut items);
    service::check(model, inputs.deflections, inputs.drift, &mut items);
    let record = compliance::compliance(model, compliance::ComplianceInputs { results: inputs.results, drift: inputs.drift, seismic_only: true }, &opts.compliance);
    compliance::review_items(&record, &model.display_units, &mut items);
    // Stable: category order, then worst first, then the order of the checks.
    items.sort_by_key(|i| (i.category, i.status));
    ModelReview { title: model.title.clone(), units: model.display_units, analysed: inputs.results.is_some(), items }
}

impl Session {
    /// Reviews the open model with the current analysis results (if any),
    /// the error of the last analysis (if it failed) and the deflection and
    /// drift checks run on these results.
    pub fn model_review(&self) -> ModelReview {
        self.model_review_with(&ReviewOptions::default())
    }

    /// [`Session::model_review`] with other thresholds.
    pub fn model_review_with(&self, opts: &ReviewOptions) -> ModelReview {
        let sidesway = self.sidesway_report();
        let inputs = ReviewInputs {
            results: self.results.as_deref(),
            analysis_error: self.analysis_error(),
            deflections: self.deflections(),
            drift: self.drift_check(),
            sidesway: sidesway.as_ref(),
        };
        review(&self.model, inputs, opts)
    }

    /// The storey ratio Δ2nd/Δ1st of AISC 360 (C2.2b(d), Appendix 7.2.1(b))
    /// for the steel design combinations, when the steel code is AISC 360,
    /// the model has storeys and analysis results. α = 1.6 when the steel
    /// design defaults to ASD; RM = 0.85 (A-8-8 lower bound).
    pub fn sidesway_report(&self) -> Option<SideswayReport> {
        let results = self.results.as_deref()?;
        let settings = &self.design.settings;
        if settings.steel.code != keystone_design::DesignCode::Aisc360_16 || self.model.storeys.is_empty() {
            return None;
        }
        let has_steel = self.model.frames.iter().any(|(_, f)| {
            self.model.sections.get(f.section).and_then(|s| self.model.materials.get(s.material)).is_some_and(|m| m.kind == MaterialKind::Steel)
        });
        if !has_steel {
            return None;
        }
        let sources = self.design.sources(&self.model, crate::DesignKind::Steel);
        let alpha = if settings.steel.defaults.method == keystone_design::DesignMethod::Asd { 1.6 } else { 1.0 };
        Some(storey_amplification(&self.model, results, &sources, SideswayOptions { alpha, ..Default::default() }))
    }

    /// Analyses the model when it has no results (a failed analysis is
    /// reported in the review), then reviews it.
    pub fn analyze_and_review(&mut self) -> ModelReview {
        if self.results.is_none() {
            let _ = self.analyze();
        }
        self.model_review()
    }

    /// The code compliance record of the open model (the report's "Code
    /// compliance" chapter) with the current results and drift check.
    pub fn compliance(&self) -> compliance::Compliance {
        self.compliance_with(&compliance::ComplianceOptions::default())
    }

    /// [`Session::compliance`] with other choices.
    pub fn compliance_with(&self, opts: &compliance::ComplianceOptions) -> compliance::Compliance {
        compliance::compliance(&self.model, compliance::ComplianceInputs { results: self.results.as_deref(), drift: self.drift_check(), seismic_only: false }, opts)
    }

    /// The "Design criteria and assumptions" record of the open model.
    pub fn design_basis(&self) -> DesignBasis {
        basis::build(self)
    }
}

#[cfg(test)]
mod tests;
