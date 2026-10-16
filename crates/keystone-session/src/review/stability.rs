//! Stability and conditioning: the analysis error (a mechanism, buckling
//! under the P-Delta loads, no P-Delta convergence) or the solver's warnings,
//! each linked to the joints, frames and areas it names; P-Delta notes.

use super::{Category, ReviewItem, ReviewOptions, Status};
use keystone_core::check::ObjectRef;
use keystone_core::Model;
use keystone_solver::{AnalysisError, AnalysisResults};

/// Objects a message names as `joint 'A'`, `frame 'B'` or `area 'C'`.
pub(super) fn named_objects(model: &Model, text: &str) -> Vec<ObjectRef> {
    let mut out = Vec::new();
    for (word, kind) in [("joint '", 0), ("frame '", 1), ("area '", 2)] {
        let mut rest = text;
        while let Some(k) = rest.find(word) {
            let after = &rest[k + word.len()..];
            let Some(end) = after.find('\'') else { break };
            let name = &after[..end];
            let o = match kind {
                0 => model.joints.find(name).map(ObjectRef::Joint),
                1 => model.frames.find(name).map(ObjectRef::Frame),
                _ => model.areas.find(name).map(ObjectRef::Area),
            };
            if let Some(o) = o.filter(|o| !out.contains(o)) {
                out.push(o);
            }
            rest = &after[end + 1..];
        }
    }
    out
}

pub(super) fn check(model: &Model, results: Option<&AnalysisResults>, error: Option<&AnalysisError>, opts: &ReviewOptions, out: &mut Vec<ReviewItem>) {
    let cat = Category::Stability;
    if let Some(e) = error {
        let (title, hint) = match e {
            AnalysisError::Unstable { .. } => (
                "Mechanism",
                " A mechanism usually means a missing support or restraint, members released at both ends without bracing, \
                 or a part of the structure not connected to the rest. Select the joint and check its supports and the releases around it.",
            ),
            AnalysisError::Buckled { .. } => (
                "Buckling under the P-Delta loads",
                " The P-Delta loads exceed the elastic buckling load: check the P-Delta load factors, member sizes and bracing.",
            ),
            AnalysisError::PDeltaNotConverged(_) => ("P-Delta convergence", " Increase the iterations, or check for a structure close to buckling."),
            AnalysisError::InvalidModel(_) => ("Model definition", " Fix the errors listed by Analyze > Check model…"),
            _ => ("Analysis", ""),
        };
        let text = e.to_string();
        let objects = match e {
            AnalysisError::Unstable { joint, .. } | AnalysisError::Buckled { joint, .. } => {
                model.joints.find(joint).map(ObjectRef::Joint).into_iter().collect()
            }
            _ => named_objects(model, &text),
        };
        out.push(
            ReviewItem::new(cat, "stability.analysis", Status::Fail, title, format!("The analysis failed: {text}.{hint}"))
                .objects(objects),
        );
        return;
    }
    let Some(results) = results else {
        out.push(ReviewItem::new(cat, "stability.analysis", Status::Note, "Analysis", "Not analysed yet: run the analysis to see the solver's findings."));
        return;
    };
    let (mut ill, mut other) = (Vec::new(), Vec::new());
    for w in &results.warnings {
        if w.contains("ill-conditioning") { ill.push(w) } else { other.push(w) }
    }
    if ill.is_empty() {
        out.push(ReviewItem::new(
            cat,
            "stability.conditioning",
            Status::Pass,
            "Conditioning",
            format!(
                "No mechanism and no ill-conditioning: no pivot of the {} equation(s) lost 6 or more digits.",
                results.stats.equations
            ),
        ));
    } else {
        let objects: Vec<ObjectRef> = ill.iter().flat_map(|w| named_objects(model, w)).collect();
        let mut seen = Vec::new();
        for o in objects {
            if !seen.contains(&o) {
                seen.push(o);
            }
        }
        out.push(
            ReviewItem::new(
                cat,
                "stability.conditioning",
                Status::Warn,
                "Ill-conditioning",
                format!(
                    "{} warning(s), e.g. {}. Very stiff members next to very soft ones, nearly unstable parts or tiny members lose precision there; check the stiffness contrast around these joints.",
                    ill.len(),
                    ill[0]
                ),
            )
            .objects(seen.into_iter().take(opts.max_items)),
        );
    }
    for (k, w) in other.iter().take(opts.max_items).enumerate() {
        out.push(
            ReviewItem::new(cat, format!("stability.warning.{}", k + 1), Status::Note, "Solver warning", (*w).clone())
                .objects(named_objects(model, w)),
        );
    }
    if let Some(n) = results.stats.pdelta_iterations {
        let tol = model.options.p_delta.as_ref().map(|p| p.tolerance).unwrap_or_default();
        out.push(ReviewItem::new(
            cat,
            "stability.pdelta",
            Status::Note,
            "P-Delta",
            format!("P-Delta converged in {n} iteration(s) (relative displacement tolerance {}). A buckling analysis is not available yet.", super::format::num(tol)),
        ));
    }
}
