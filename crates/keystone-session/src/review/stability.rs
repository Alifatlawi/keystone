//! Stability and conditioning: the analysis error (a mechanism, buckling
//! under the P-Delta loads, no P-Delta convergence) or the solver's warnings,
//! each linked to the joints, frames and areas it names; P-Delta notes.

use super::{Category, ReviewItem, ReviewOptions, Status};
use keystone_core::check::ObjectRef;
use keystone_core::Model;
use keystone_solver::{AnalysisError, AnalysisResults};

pub(super) fn check(model: &Model, results: Option<&AnalysisResults>, error: Option<&AnalysisError>, opts: &ReviewOptions, out: &mut Vec<ReviewItem>) {
    let cat = Category::Stability;
    if let Some(e) = error {
        let (title, what) = match e {
            AnalysisError::Unstable { .. } => ("Mechanism", " (a mechanism)"),
            AnalysisError::Buckled { .. } => ("Buckling under the P-Delta loads", ""),
            AnalysisError::PDeltaNotConverged(_) => ("P-Delta convergence", ""),
            AnalysisError::InvalidModel(_) => ("Model definition", ""),
            _ => ("Analysis", ""),
        };
        // The analysis error as a message: the objects, the likely cause found
        // at the joint and what to do.
        let m = e.message(model);
        out.push(
            ReviewItem::new(cat, "stability.analysis", Status::Fail, title, format!("The analysis failed{what}: {}", m.full_text()))
                .objects(m.objects),
        );
        return;
    }
    let Some(results) = results else {
        out.push(ReviewItem::new(cat, "stability.analysis", Status::Note, "Analysis", "Not analysed yet: run the analysis to see the solver's findings."));
        return;
    };
    let (mut ill, mut other) = (Vec::new(), Vec::new());
    for w in &results.warnings {
        if w.text.starts_with("Ill-conditioning") { ill.push(w) } else { other.push(w) }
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
        let objects: Vec<ObjectRef> = ill.iter().flat_map(|w| w.objects.iter().copied()).collect();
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
                    ill[0].text
                ),
            )
            .objects(seen.into_iter().take(opts.max_items)),
        );
    }
    for (k, w) in other.iter().take(opts.max_items).enumerate() {
        out.push(
            ReviewItem::new(cat, format!("stability.warning.{}", k + 1), Status::Note, "Solver warning", w.full_text())
                .objects(w.objects.iter().copied()),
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
