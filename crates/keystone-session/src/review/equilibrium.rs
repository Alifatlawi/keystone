//! Equilibrium per static load case: the applied loads summed from the
//! model's load definitions against the sum of the support and spring
//! reactions, forces and moments about a reference point.
//!
//! The relative error is the larger of the force error over the force scale
//! and the moment error over the force scale times the model size. The force
//! scale is the largest of the applied resultant, the sum of the applied
//! load magnitudes and the sum of the reaction magnitudes, so loads that
//! cancel each other (or self-equilibrated reactions under temperature or
//! imposed displacements) are judged against what actually acts. P-Delta
//! cases are judged on forces only: their reaction moments include the
//! second-order (P-Δ) moments, which the undeformed loads do not.

use super::format::{num, percent, quantity};
use super::loads::{LoadContext, norm};
use super::{Category, ReviewItem, ReviewOptions, Status};
use keystone_core::check::ObjectRef;
use keystone_core::{LoadCaseKind, Model, Quantity};
use keystone_solver::{AnalysisResults, CaseResult};
use std::collections::BTreeSet;

pub(super) fn check(model: &Model, ctx: &LoadContext, results: Option<&AnalysisResults>, opts: &ReviewOptions, out: &mut Vec<ReviewItem>) {
    let cat = Category::Equilibrium;
    let u = &model.display_units;
    let statics: Vec<_> = model.cases.iter().filter(|(_, c)| c.is_static()).collect();
    if statics.is_empty() {
        out.push(ReviewItem::new(cat, "equilibrium", Status::Note, "Static load cases", "The model has no linear static load case: nothing to compare."));
        return;
    }
    let Some(results) = results else {
        out.push(ReviewItem::new(
            cat,
            "equilibrium",
            Status::Note,
            "Applied loads against reactions",
            "Not checked: run the analysis to compare the applied loads of each static case with its reactions.",
        ));
        return;
    };
    let lost = ctx.lost_joint_loads(model);
    let c = ctx.reference;
    let f = |v: f64| quantity(u, Quantity::Force, v);
    let fv = |v: [f64; 3]| format!("({}, {}, {}) {}", num(u.to_display(Quantity::Force, v[0])), num(u.to_display(Quantity::Force, v[1])), num(u.to_display(Quantity::Force, v[2])), u.label(Quantity::Force));
    for (cid, case) in statics {
        let LoadCaseKind::LinearStatic { loads, use_pdelta } = &case.kind else { continue };
        let title = format!("Case {}", case.name);
        let id = format!("equilibrium.case.{}", case.name);
        let Some(CaseResult::Static(r)) = results.cases.get(&cid) else {
            out.push(ReviewItem::new(cat, id, Status::Note, title, "No results for this case."));
            continue;
        };
        let applied = ctx.case(loads);
        let b = r.base_reaction;
        // Joint constraints act on their joints like supports when their
        // forces do not balance (Equal, Rod or Local constraints between
        // joints that are not coincident carry no moment): their net force
        // and moment count with the reactions.
        let (cf, cm) = constraint_net(model, r);
        let reaction_f = [b[0] + cf[0], b[1] + cf[1], b[2] + cf[2]];
        let reaction_m = [b[3] + cm[0], b[4] + cm[1], b[5] + cm[2]];
        // Moments about the reference point.
        let rm_c = {
            let m = [reaction_m[0], reaction_m[1], reaction_m[2]];
            let cf = [c[1] * reaction_f[2] - c[2] * reaction_f[1], c[2] * reaction_f[0] - c[0] * reaction_f[2], c[0] * reaction_f[1] - c[1] * reaction_f[0]];
            [m[0] - cf[0], m[1] - cf[1], m[2] - cf[2]]
        };
        let am_c = applied.moment_about(c);
        let ef = norm([applied.force[0] + reaction_f[0], applied.force[1] + reaction_f[1], applied.force[2] + reaction_f[2]]);
        let em = norm([am_c[0] + rm_c[0], am_c[1] + rm_c[1], am_c[2] + rm_c[2]]);
        let reaction_gross: f64 = r.reactions.values().map(|v| norm([v[0], v[1], v[2]])).sum();
        let scale = norm(applied.force).max(applied.gross).max(reaction_gross);
        // Round-off of the solver (1e-13 of the loads) is shown as 0, not as
        // 0.0000000000004657: what is printed are forces against `scale` and
        // moments against `scale` times the model size.
        let force = |v: f64| round_off(v, scale);
        let moment = |v: f64| round_off(v, scale * ctx.size);
        let (applied_f, reaction_f, ef, em) = (applied.force.map(force), reaction_f.map(force), force(ef), moment(em));
        let mut item = ReviewItem::new(cat, id, Status::Pass, title, String::new())
            .value("Applied Fx", applied_f[0], Quantity::Force)
            .value("Applied Fy", applied_f[1], Quantity::Force)
            .value("Applied Fz", applied_f[2], Quantity::Force)
            .value("Reaction Fx", reaction_f[0], Quantity::Force)
            .value("Reaction Fy", reaction_f[1], Quantity::Force)
            .value("Reaction Fz", reaction_f[2], Quantity::Force)
            .value("Force error", ef, Quantity::Force)
            .value("Moment error", em, Quantity::Moment);
        if scale == 0.0 {
            item.status = Status::Note;
            item.message = "No load and no reactions.".into();
            out.push(item);
            continue;
        }
        let rel_f = ef / scale;
        let rel_m = em / (scale * ctx.size);
        let rel = if *use_pdelta { rel_f } else { rel_f.max(rel_m) };
        item.values.push(super::ReviewValue::new("Relative error", rel, Quantity::Dimensionless));
        item.status = if rel <= opts.equilibrium_pass {
            Status::Pass
        } else if rel <= opts.equilibrium_fail {
            Status::Warn
        } else {
            Status::Fail
        };
        let pdelta = if *use_pdelta { " (P-Delta case: forces compared; reaction moments include the P-Δ moments)" } else { "" };
        let unbalanced = norm(cf) > 1e-9 * scale || norm(cm) > 1e-9 * scale * ctx.size;
        let pdelta = if unbalanced {
            format!("{pdelta} (reactions include the net force and moment of joint constraints that do not balance)")
        } else {
            pdelta.to_string()
        };
        item.message = format!(
            "Applied {} against reactions {}; relative error {} (forces {}, moments about ({}, {}, {}) {}){pdelta}.",
            fv(applied_f),
            fv(reaction_f),
            percent(rel),
            f(ef),
            num(u.to_display(Quantity::Length, c[0])),
            num(u.to_display(Quantity::Length, c[1])),
            num(u.to_display(Quantity::Length, c[2])),
            quantity(u, Quantity::Moment, em),
        );
        if item.status != Status::Pass {
            // Point at the likely missing load paths among this case's patterns.
            let patterns: BTreeSet<_> = loads.iter().map(|p| p.pattern).collect();
            let joints: BTreeSet<_> = lost.iter().filter(|l| patterns.contains(&l.0)).map(|l| l.1).collect();
            if joints.is_empty() {
                item.message.push_str(
                    " Part of the load does not reach the supports: look for loads on degrees of freedom without stiffness \
                     (moments at pinned joints, loads on membranes out of plane) or a mechanism the solver could not resolve.",
                );
            } else {
                item.message.push_str(&format!(
                    " {} loaded joint(s) of this case have no load path (unconnected joints or inactive directions).",
                    joints.len()
                ));
                item = item.objects(joints.into_iter().take(opts.max_items).map(ObjectRef::Joint));
            }
        }
        out.push(item);
    }
    constraint_balance(model, results, opts, out);
    let others = model.cases.values().filter(|c| !c.is_static()).count();
    if others > 0 {
        out.push(ReviewItem::new(
            cat,
            "equilibrium.dynamic",
            Status::Note,
            "Modal, spectrum and time history cases",
            format!("{others} case(s) are not static: equilibrium is checked on the static cases only (combinations follow from them)."),
        ));
    }
}

/// `v` as 0 when it is round-off against `scale` (|v| ≤ 1e-9 · scale).
pub(super) fn round_off(v: f64, scale: f64) -> f64 {
    if v.abs() <= 1e-9 * scale.abs() { 0.0 } else { v }
}

/// The joint constraint forces of each static case balance per constraint
/// (they are internal: what a rigid constraint passes between its joints).
/// The largest imbalance (virtual work of a unit master motion) is judged
/// against the sum of the constraint force magnitudes.
fn constraint_balance(model: &Model, results: &AnalysisResults, opts: &ReviewOptions, out: &mut Vec<ReviewItem>) {
    if model.constraints.is_empty() {
        return;
    }
    let members: Vec<(keystone_core::ConstraintId, Vec<keystone_core::JointId>)> =
        model.constraints.ids().map(|id| (id, model.constraint_joints(id))).collect();
    for (cid, case) in model.cases.iter().filter(|(_, c)| c.is_static()) {
        let Some(CaseResult::Static(r)) = results.cases.get(&cid) else { continue };
        if r.constraint_forces.is_empty() && r.generated_constraint_forces.is_empty() {
            continue;
        }
        let (mut worst, mut gross, mut name) = ([0.0f64; 2], 0.0f64, String::new());
        for (id, joints) in &members {
            let c = &model.constraints[*id];
            let local = matches!(c.kind, keystone_core::ConstraintKind::Local { .. });
            // Joints the area mesh generated in the constraint count too.
            let generated = results.mesh.generated_constraints.iter().filter(|(_, cs)| cs.contains(id)).filter_map(|(k, _)| {
                let f = *r.generated_constraint_forces.get(k)?;
                gross += norm([f[0], f[1], f[2]]);
                Some((*results.mesh.generated.get(*k as usize)?, f))
            }).collect::<Vec<_>>();
            let forces: Vec<([f64; 3], [f64; 6])> = joints
                .iter()
                .filter_map(|j| {
                    let f = *r.constraint_forces.get(j)?;
                    let jt = &model.joints[*j];
                    gross += norm([f[0], f[1], f[2]]);
                    let f = match (local, jt.rotation()) {
                        (true, Some(rot)) => {
                            let turn = |v: [f64; 3]| -> [f64; 3] { std::array::from_fn(|a| (0..3).map(|b| rot[a][b] * v[b]).sum()) };
                            let (t, m) = (turn([f[0], f[1], f[2]]), turn([f[3], f[4], f[5]]));
                            [t[0], t[1], t[2], m[0], m[1], m[2]]
                        }
                        _ => f,
                    };
                    Some((jt.position, f))
                })
                .collect::<Vec<_>>()
                .into_iter()
                .chain(generated)
                .collect();
            // Weld groups balance one by one, and so all together.
            let work = model.resolved_constraint_kind(*id).0.imbalance_work(&forces);
            let part = |r: std::ops::Range<usize>| work[r].iter().fold(0.0f64, |m, v| m.max(v.abs()));
            let (f, m) = (part(0..3), part(3..6));
            if f > worst[0] || m > worst[1] {
                name = c.name.clone();
            }
            worst = [worst[0].max(f), worst[1].max(m)];
        }
        let scale = gross.max(f64::MIN_POSITIVE);
        let rel = (worst[0] / scale).max(worst[1] / (scale * ctx_size(model)));
        let status = if rel <= opts.equilibrium_pass { Status::Pass } else if rel <= opts.equilibrium_fail { Status::Warn } else { Status::Fail };
        let message = if status == Status::Pass {
            format!("The joint constraint forces balance per constraint (relative error {}).", percent(rel))
        } else {
            format!("Constraint {name}: its forces do not balance (relative error {}); check the constraint and its joints.", percent(rel))
        };
        let mut item = ReviewItem::new(Category::Equilibrium, format!("equilibrium.constraints.{}", case.name), status, format!("Joint constraints, case {}", case.name), message);
        item.values.push(super::ReviewValue::new("Relative error", rel, Quantity::Dimensionless));
        out.push(item);
    }
}

/// The model's size (largest extent) for moment errors, at least 1.
fn ctx_size(model: &Model) -> f64 {
    let (lo, hi) = model.bounds();
    (0..3).map(|k| hi[k] - lo[k]).fold(1.0, f64::max)
}

/// Net force and moment (about the origin) of the joint constraint forces of
/// a result: zero for constraints whose forces balance.
pub(super) fn constraint_net(model: &Model, r: &keystone_solver::StaticResult) -> ([f64; 3], [f64; 3]) {
    let (mut f, mut m) = ([0.0; 3], [0.0; 3]);
    for (j, c) in &r.constraint_forces {
        let Some(jt) = model.joints.get(*j) else { continue };
        let p = jt.position;
        let arm = [p[1] * c[2] - p[2] * c[1], p[2] * c[0] - p[0] * c[2], p[0] * c[1] - p[1] * c[0]];
        for k in 0..3 {
            f[k] += c[k];
            m[k] += c[3 + k] + arm[k];
        }
    }
    (f, m)
}
