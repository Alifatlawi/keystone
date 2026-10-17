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

/// The storey sidesway amplification of AISC 360 (C2.2b(d) with the direct
/// analysis method, Appendix 7.2.1(b) otherwise), when it was computed.
pub(super) fn sidesway(report: Option<&keystone_design::steel::aisc360::sidesway::SideswayReport>, out: &mut Vec<ReviewItem>) {
    let Some(r) = report else { return };
    let cat = Category::Stability;
    let title = "Storey Δ2nd/Δ1st (AISC 360)";
    let Some(g) = &r.governing else {
        let why = r.notes.first().cloned().unwrap_or_else(|| "no storey with column lines and a lateral drift".into());
        out.push(ReviewItem::new(cat, "stability.sidesway", Status::Note, title, format!("Not computed: {why}")));
        return;
    };
    let status = if g.passes() { Status::Pass } else { Status::Fail };
    let mut item = ReviewItem::new(
        cat,
        "stability.sidesway",
        status,
        title,
        format!("{} Governing: {} ({}), {}.", r.conclusion(), g.storey, ["X", "Y"][g.direction], g.method.label()),
    )
    .value("Largest ratio", r.max_ratio().unwrap_or(g.ratio), keystone_core::Quantity::Dimensionless)
    .value("Limit", g.limit, keystone_core::Quantity::Dimensionless);
    if !r.notes.is_empty() {
        item.message.push_str(&format!(" {} result(s) not evaluated (no first-order twin or not linear static).", r.notes.len()));
    }
    out.push(item);
}
