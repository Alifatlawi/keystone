//! Storey sidesway amplification, the ratio of maximum second-order to
//! maximum first-order storey drift that AISC 360 limits (360-16 and 360-22
//! alike):
//!
//! * C2.2b(d): with the direct analysis method, notional loads may be applied
//!   in gravity-only combinations only when the ratio is ≤ 1.7 in all storeys
//!   (LRFD combinations or 1.6 × ASD, stiffness reduced as in C2.3); the same
//!   limit appears in C2.1(b) (P-δ may be neglected) and C2.2a;
//! * Appendix 7.2.1(b): the effective length method needs ≤ 1.5 (nominal
//!   stiffness); 7.2.3(b) allows K = 1 for all columns when it is ≤ 1.1.
//!
//! Two ways, chosen per result source with what the analysis has:
//!
//! * **Two runs**: a source built from P-Delta cases each of which has a
//!   first-order twin (a linear static case with the same loads and without
//!   P-Delta) gives Δ2nd/Δ1st directly, with the drifts on the storey's
//!   column lines (the largest |Δ| of each). Keystone's first-order cases use
//!   the nominal stiffness; with the direct analysis method the second-order
//!   drift has the reduced stiffness, so Δ1st is smaller than with reduced
//!   stiffness and the ratio is overstated (conservative) against 1.7.
//! * **B2**: a first-order source gives B2 = 1/(1 − α·Pstory/Pe,story) ≥ 1
//!   (A-8-6), which the Appendix 7.2.1(b) user note allows for the ratio,
//!   with Pe,story = RM·H·L/ΔH (A-8-7), Pstory the storey's vertical load in
//!   the source, ΔH the largest drift (permitted alternative to the
//!   load-weighted mean) and H/ΔH the storey stiffness of a lateral loading
//!   ("any lateral loading that provides a representative value", user note
//!   to A-8-7): H/ΔH of the first-order source with the largest storey
//!   shear in that direction (at least 1 % of its vertical load). These analyses use
//!   the nominal stiffness, so B2 is compared with 1.5 (the Commentary to
//!   C2.2b and to Appendix 7 states 1.7 with reduced or 1.5 with unreduced
//!   stiffness). RM = 1 − 0.15·Pmf/Pstory (A-8-8) is an input: 0.85, the
//!   lower bound of the user note, unless the storey has no moment frames (1.0).

use crate::common::trace::{CheckTrace, TraceUnit};
use crate::steel::aisc360::Tr;
use keystone_core::{CaseId, ComboType, JointId, LoadCaseKind, Model, ResultSource};
use keystone_solver::AnalysisResults;
use serde::Serialize;
use std::collections::BTreeMap;

use TraceUnit as U;

/// How a storey's ratio was obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum RatioMethod {
    /// Δ2nd/Δ1st from a P-Delta run and its first-order twin.
    TwoRuns,
    /// B2 of Appendix 8 from first-order results.
    B2,
}

impl RatioMethod {
    pub fn label(self) -> &'static str {
        match self {
            Self::TwoRuns => "Δ2nd/Δ1st (P-Delta and first-order runs)",
            Self::B2 => "B2 (A-8-6, first-order run)",
        }
    }
}

/// Inputs of the storey ratio.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SideswayOptions {
    /// α = 1.0 (LRFD combinations) or 1.6 (ASD combinations).
    pub alpha: f64,
    /// RM of A-8-8 (0.85: storeys with moment frames, lower bound; 1.0: braced).
    pub rm: f64,
}

impl Default for SideswayOptions {
    fn default() -> Self {
        Self { alpha: 1.0, rm: 0.85 }
    }
}

/// The ratio of one storey, direction and result source.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoreyRatio {
    pub storey: String,
    /// Index of the storey, bottom up.
    pub index: usize,
    pub source: ResultSource,
    /// "" for a case, "Max" / "Min" for a combination.
    pub step: &'static str,
    /// 0 = X, 1 = Y.
    pub direction: usize,
    pub method: RatioMethod,
    /// Storey height L.
    pub height: f64,
    /// Largest first-order drift Δ1st (two runs) or ΔH of the stiffness (B2).
    pub drift_first: f64,
    /// Largest second-order drift (two runs).
    pub drift_second: Option<f64>,
    /// B2: storey vertical load, storey stiffness H/ΔH and Pe,story.
    pub p_story: Option<f64>,
    pub stiffness: Option<f64>,
    pub pe_story: Option<f64>,
    pub ratio: f64,
    pub limit: f64,
}

impl StoreyRatio {
    pub fn passes(&self) -> bool {
        self.ratio <= self.limit
    }

    /// ratio/limit, the utilisation of the limit.
    pub fn utilisation(&self) -> f64 {
        self.ratio / self.limit
    }
}

/// Storey ratios of a model and what they allow.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SideswayReport {
    /// The model uses the direct analysis method (limit 1.7 for two runs).
    pub direct_analysis: bool,
    pub options: SideswayOptions,
    pub rows: Vec<StoreyRatio>,
    /// The row with the largest ratio over its limit.
    pub governing: Option<StoreyRatio>,
    /// Sources that could not be evaluated, and other remarks.
    pub notes: Vec<String>,
    pub trace: CheckTrace,
}

impl SideswayReport {
    /// `None` when no ratio could be computed; otherwise whether every storey
    /// is within its limit.
    pub fn passes(&self) -> Option<bool> {
        self.governing.as_ref().map(|g| g.passes())
    }

    /// The largest ratio.
    pub fn max_ratio(&self) -> Option<f64> {
        self.rows.iter().map(|r| r.ratio).reduce(f64::max)
    }

    /// What the result means for the design (C2.2b(d) or Appendix 7.2).
    pub fn conclusion(&self) -> String {
        let Some(g) = &self.governing else {
            return "No storey ratio could be computed.".into();
        };
        let r = self.max_ratio().unwrap_or(g.ratio);
        if self.direct_analysis {
            if g.passes() {
                format!(
                    "Largest ratio {r:.3}: within the limit in every storey, so the notional loads may be applied in the \
                     gravity-only combinations alone (C2.2b(d)), and P-δ may be neglected in the analysis response \
                     where C2.1(b) allows it."
                )
            } else {
                format!(
                    "Ratio {:.3} in {} ({}) exceeds {:.1}: the notional loads must be applied in all combinations, \
                     also those with lateral loads (C2.2b(d)).",
                    g.ratio,
                    g.storey,
                    ["X", "Y"][g.direction],
                    g.limit
                )
            }
        } else if g.passes() {
            format!(
                "Largest ratio {r:.3} ≤ 1.5: the effective length method may be used (Appendix 7.2.1(b)){}.",
                if r <= 1.1 { "; ≤ 1.1, so K = 1 may be used for all columns (7.2.3(b) exception)" } else { "" }
            )
        } else {
            format!(
                "Ratio {:.3} in {} ({}) exceeds 1.5: the effective length method is not permitted (Appendix \
                 7.2.1(b)); use the direct analysis method of Chapter C.",
                g.ratio,
                g.storey,
                ["X", "Y"][g.direction]
            )
        }
    }
}

/// First-order twin of every P-Delta linear static case: a linear static
/// case without P-Delta with the same pattern factors.
pub fn first_order_twins(model: &Model) -> BTreeMap<CaseId, CaseId> {
    let mut out = BTreeMap::new();
    for (id, c) in model.cases.iter() {
        let LoadCaseKind::LinearStatic { loads, use_pdelta: true } = &c.kind else { continue };
        let twin = model.cases.iter().find_map(|(t, tc)| match &tc.kind {
            LoadCaseKind::LinearStatic { loads: l, use_pdelta: false } if l == loads => Some(t),
            _ => None,
        });
        if let Some(t) = twin {
            out.insert(id, t);
        }
    }
    out
}

/// Whether `src` involves a P-Delta case (Some(true)), only first-order
/// linear static cases (Some(false)), or something else (None).
fn second_order(model: &Model, src: ResultSource, depth: usize) -> Option<bool> {
    if depth > 16 {
        return None;
    }
    match src {
        ResultSource::Case(c) => match &model.cases.get(c)?.kind {
            LoadCaseKind::LinearStatic { use_pdelta, .. } => Some(*use_pdelta),
            _ => None,
        },
        ResultSource::Combo(k) => {
            let combo = model.combos.get(k)?;
            if combo.kind != ComboType::LinearAdd {
                return None;
            }
            let mut any = false;
            for item in &combo.items {
                any |= second_order(model, item.source, depth + 1)?;
            }
            Some(any)
        }
    }
}

type Disp = BTreeMap<JointId, [f64; 6]>;

/// Displacements of `src` with every P-Delta case replaced by its twin.
fn first_order_displacements(model: &Model, results: &AnalysisResults, twins: &BTreeMap<CaseId, CaseId>, src: ResultSource, depth: usize) -> Option<Disp> {
    if depth > 16 {
        return None;
    }
    match src {
        ResultSource::Case(c) => {
            let LoadCaseKind::LinearStatic { use_pdelta, .. } = &model.cases.get(c)?.kind else { return None };
            let case = if *use_pdelta { *twins.get(&c)? } else { c };
            Some(results.envelope(ResultSource::Case(case))?.0.displacements.clone())
        }
        ResultSource::Combo(k) => {
            let combo = model.combos.get(k)?;
            if combo.kind != ComboType::LinearAdd {
                return None;
            }
            let mut sum: Disp = BTreeMap::new();
            for item in &combo.items {
                let d = first_order_displacements(model, results, twins, item.source, depth + 1)?;
                for (j, u) in d {
                    let e = sum.entry(j).or_insert([0.0; 6]);
                    for (a, b) in e.iter_mut().zip(u) {
                        *a += item.factor * b;
                    }
                }
            }
            Some(sum)
        }
    }
}

/// Largest |Δ| in direction `d` over the column lines.
fn max_drift(disp: &Disp, lines: &[(JointId, JointId)], d: usize) -> Option<f64> {
    lines.iter().filter_map(|&(l, u)| Some((disp.get(&u)?[d] - disp.get(&l)?[d]).abs())).reduce(f64::max)
}

/// The storey ratios of `model` for the result `sources`.
pub fn storey_amplification(model: &Model, results: &AnalysisResults, sources: &[ResultSource], opts: SideswayOptions) -> SideswayReport {
    use keystone_solver::post::storeys::{column_lines, storey_results};
    let dam = model.options.direct_analysis().is_some();
    let mut notes = Vec::new();
    let mut trace = CheckTrace::new("Storey sidesway amplification Δ2nd/Δ1st (AISC 360 C2.2b(d), Appendix 7.2.1(b))");
    let twins = first_order_twins(model);
    let mut rows: Vec<StoreyRatio> = Vec::new();
    if model.storeys.is_empty() {
        notes.push("The model has no storeys: define storeys to compute the storey drift ratios.".into());
    }
    let sr = storey_results(model, results, None);
    let tol = model.merge_tolerance();
    // Storey stiffness H/ΔH per storey and direction for B2, from the
    // first-order source with the largest lateral storey shear in that
    // direction (at least 1 % of its vertical load). A source loaded mainly in
    // the other direction has a small shear here but drifts by torsion or
    // coupling, which would give a near-zero stiffness.
    let mut stiffness: Vec<[Option<(f64, f64, f64)>; 2]> = vec![[None, None]; sr.storeys.len()]; // (H/ΔH, H, ΔH)
    for row in &sr.rows {
        if second_order(model, row.source, 0) != Some(false) {
            continue;
        }
        let (Some(v), Some(p)) = (row.shear, row.axial) else { continue };
        for d in 0..2 {
            let Some(dr) = row.drift[d] else { continue };
            if v[d].abs() >= 0.01 * p.abs() && v[d].abs() > 0.0 && dr.max > 0.0 {
                let k = v[d].abs() / dr.max;
                let slot = &mut stiffness[row.storey][d];
                if slot.is_none_or(|s| v[d].abs() > s.1) {
                    *slot = Some((k, v[d].abs(), dr.max));
                }
            }
        }
    }
    for &src in sources {
        let name = model.source_name(src).to_string();
        let order = second_order(model, src, 0);
        let first = match order {
            Some(true) => match first_order_displacements(model, results, &twins, src, 0) {
                Some(d) => Some(d),
                None => {
                    notes.push(format!(
                        "{name}: P-Delta result without a first-order twin of every P-Delta case (a linear static case with the \
                         same loads and no P-Delta); not evaluated."
                    ));
                    continue;
                }
            },
            Some(false) => None,
            None => {
                notes.push(format!("{name}: not a linear static result; not evaluated."));
                continue;
            }
        };
        for (k, info) in sr.storeys.iter().enumerate() {
            if !(info.height > 0.0) || info.lines == 0 {
                continue;
            }
            for row in sr.rows.iter().filter(|r| r.storey == k && r.source == src) {
                for d in 0..2 {
                    if !model.options.active_dofs[d] {
                        continue;
                    }
                    let base = StoreyRatio {
                        storey: info.name.clone(),
                        index: k,
                        source: src,
                        step: row.step,
                        direction: d,
                        method: RatioMethod::B2,
                        height: info.height,
                        drift_first: 0.0,
                        drift_second: None,
                        p_story: None,
                        stiffness: None,
                        pe_story: None,
                        ratio: 1.0,
                        limit: 1.5,
                    };
                    if let Some(disp) = &first {
                        let lines = column_lines(model, info.bottom, info.elevation, tol);
                        let (Some(d1), Some(d2)) = (max_drift(disp, &lines, d), row.drift[d].map(|s| s.max)) else { continue };
                        if !(d1 > 1e-12 * info.height) {
                            continue;
                        }
                        rows.push(StoreyRatio {
                            method: RatioMethod::TwoRuns,
                            drift_first: d1,
                            drift_second: Some(d2),
                            ratio: d2 / d1,
                            limit: if dam { 1.7 } else { 1.5 },
                            ..base
                        });
                    } else {
                        let (Some(p), Some((kh, _, dh))) = (row.axial, stiffness[k][d]) else { continue };
                        let pe = opts.rm * kh * info.height;
                        let ap = opts.alpha * p.abs();
                        let b2 = if ap < pe { (1.0 / (1.0 - ap / pe)).max(1.0) } else { f64::INFINITY };
                        rows.push(StoreyRatio { drift_first: dh, p_story: Some(p.abs()), stiffness: Some(kh), pe_story: Some(pe), ratio: b2, ..base });
                    }
                }
            }
        }
    }
    let governing = rows.iter().max_by(|a, b| a.utilisation().total_cmp(&b.utilisation())).cloned();

    // Trace: the basis, then the governing source of every storey and direction.
    {
        let mut tr = Tr::on(trace.section("Basis"));
        tr.note(|| {
            if dam {
                "Direct analysis method: C2.2b(d) permits the notional loads in the gravity-only combinations alone when \
                 Δ2nd/Δ1st ≤ 1.7 in all storeys with the stiffness of C2.3; with the nominal stiffness of first-order \
                 analyses the equivalent limit is 1.5 (Commentary C2.2b)."
                    .into()
            } else {
                "No direct analysis method: Appendix 7.2.1(b) limits Δ2nd/Δ1st to 1.5 in all storeys for the effective \
                 length method (nominal stiffness); the ratio may be taken as B2 (user note)."
                    .into()
            }
        });
        tr.note(|| {
            "Drifts are the largest differences of the horizontal displacements of the joints on the storey's column \
             lines (a joint at the floor above one at the storey bottom)."
                .into()
        });
        if !twins.is_empty() {
            tr.note(|| {
                format!(
                    "{} P-Delta case(s) have a first-order twin: their results give Δ2nd/Δ1st from the two runs{}.",
                    twins.len(),
                    if dam { " (the twin uses the nominal stiffness: the ratio is overstated, which is conservative)" } else { "" }
                )
            });
        }
        tr.given("α (1.0 LRFD, 1.6 ASD)", "α", opts.alpha, U::Dimensionless);
        tr.given("RM of A-8-8 (0.85 with moment frames, 1.0 braced)", "RM", opts.rm, U::Dimensionless);
        for n in &notes {
            tr.note(|| n.clone());
        }
    }
    for (k, info) in sr.storeys.iter().enumerate() {
        for d in 0..2 {
            let Some(g) = rows.iter().filter(|r| r.index == k && r.direction == d).max_by(|a, b| a.utilisation().total_cmp(&b.utilisation())) else {
                continue;
            };
            let mut tr = Tr::on(trace.section(format!("{} — {} ({}{})", info.name, ["X", "Y"][d], model.source_name(g.source), if g.step.is_empty() { String::new() } else { format!(" {}", g.step) })));
            tr.given("Storey height", "L", g.height, U::Length);
            match g.method {
                RatioMethod::TwoRuns => {
                    let d2 = tr.given("Largest second-order storey drift (P-Delta run)", "Δ2nd", g.drift_second.unwrap_or(0.0), U::Length);
                    let d1 = tr.given("Largest first-order storey drift (first-order twin)", "Δ1st", g.drift_first, U::Length);
                    tr.value("C2.2b(d)", "Sidesway amplification", "Δ2nd/Δ1st", "{Δ2nd}/{Δ1st}", &[("Δ2nd", d2, U::Length), ("Δ1st", d1, U::Length)], g.ratio, U::Dimensionless);
                }
                RatioMethod::B2 => {
                    let p = tr.given("Total vertical load of the storey", "Pstory", g.p_story.unwrap_or(0.0), U::Force);
                    let (_, h, dh) = stiffness[k][d].unwrap_or((0.0, 0.0, 0.0));
                    let hh = tr.given("Storey shear of the lateral loading", "H", h, U::Force);
                    let dd = tr.given("Largest first-order drift under H", "ΔH", dh, U::Length);
                    let pe = tr.value(
                        "A-8-7",
                        "Elastic critical buckling strength of the storey",
                        "Pe,story",
                        "{RM}·{H}·{L}/{ΔH}",
                        &[("RM", opts.rm, U::Dimensionless), ("H", hh, U::Force), ("L", g.height, U::Length), ("ΔH", dd, U::Length)],
                        g.pe_story.unwrap_or(0.0),
                        U::Force,
                    );
                    tr.value(
                        "A-8-6",
                        "B2 multiplier (ratio of second- to first-order drift)",
                        "B2",
                        "max(1/(1 − {α}·{Pstory}/{Pe,story}), 1)",
                        &[("α", opts.alpha, U::Dimensionless), ("Pstory", p, U::Force), ("Pe,story", pe, U::Force)],
                        g.ratio,
                        U::Dimensionless,
                    );
                    if g.ratio.is_infinite() {
                        tr.note(|| "α·Pstory reaches Pe,story: the storey is unstable under this vertical load.".into());
                    }
                }
            }
            tr.check(if dam { "C2.2b(d)" } else { "App. 7.2.1(b)" }, "Sidesway amplification within the limit", "ratio", g.ratio, g.limit);
        }
    }
    let conclusion = SideswayReport { direct_analysis: dam, options: opts, rows: Vec::new(), governing: governing.clone(), notes: Vec::new(), trace: CheckTrace::new("") }.conclusion();
    let mut tr = Tr::on(trace.section("Conclusion"));
    tr.note(|| conclusion);
    SideswayReport { direct_analysis: dam, options: opts, rows, governing, notes, trace }
}
