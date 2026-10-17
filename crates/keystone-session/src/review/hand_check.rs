//! Hand-check estimates: the generated seismic loads against the generator's
//! V = Cs·W, the seismic irregularity indicators (W5), and the gravity load
//! per column against the most loaded column.

use super::format::{num, percent, quantity};
use super::loads::{LoadContext, endpoints, rel_text, weight};
use super::{Category, ReviewItem, ReviewOptions, Status};
use keystone_core::check::ObjectRef;
use keystone_core::{FrameId, LoadCaseKind, Model, PatternType, Quantity};
use keystone_loads::seismic::generate::{PatternSlot, case_slots, pattern_slots};
use keystone_loads::seismic::{self, Direction};
use keystone_loads::wind;
use keystone_solver::{AnalysisResults, CaseResult};

pub(super) fn check(model: &Model, ctx: &LoadContext, results: Option<&AnalysisResults>, opts: &ReviewOptions, out: &mut Vec<ReviewItem>) {
    seismic_check(model, ctx, results, opts, out);
    wind_check(model, ctx, results, opts, out);
    gravity_check(model, ctx, results, opts, out);
}

fn seismic_check(model: &Model, ctx: &LoadContext, results: Option<&AnalysisResults>, opts: &ReviewOptions, out: &mut Vec<ReviewItem>) {
    let cat = Category::HandCheck;
    let u = &model.display_units;
    let f = |v: f64| quantity(u, Quantity::Force, v);
    let Some(def) = &model.seismic else { return };
    let period = match &def.code {
        keystone_core::seismic::SeismicCode::Asce7_22(p) => p.period,
        keystone_core::seismic::SeismicCode::En1998_1(p) => p.period,
        _ => keystone_core::seismic::PeriodSource::Approximate,
    };
    if results.is_none() && matches!(period, keystone_core::seismic::PeriodSource::Modal { .. }) {
        out.push(ReviewItem::new(cat, "hand.seismic", Status::Note, "Seismic loads", "Not checked: the base shear uses the modal period; run the analysis."));
        return;
    }
    let outcome = match seismic::compute(model, def, results) {
        Ok(o) => o,
        Err(e) => {
            out.push(ReviewItem::new(cat, "hand.seismic", Status::Warn, "Seismic loads", format!("The seismic definition cannot be evaluated: {e}")));
            return;
        }
    };
    let dirs: Vec<Direction> = outcome.directions.iter().map(|d| d.direction).collect();
    let slots = pattern_slots(def, &dirs);
    let generated: Vec<_> = def.patterns.iter().copied().filter(|&p| model.patterns.contains(p)).collect();
    let total_weight = ctx.total_mass().map(weight);
    for r in &outcome.directions {
        let d = r.direction;
        let i = d.index();
        let v = r.base_shear;
        let cw = r.coefficient * r.weight;
        let tol = opts.seismic_tolerance;
        let close = |a: f64, b: f64| (a - b).abs() <= tol * b.abs().max(1e-9);
        let mut msgs = vec![format!(
            "{}: V = {} × W = {} × {} = {}{}",
            outcome.code,
            if matches!(def.code, keystone_core::seismic::SeismicCode::Asce7_22(_)) { "Cs" } else { "V/W" },
            num(r.coefficient),
            f(r.weight),
            f(cw),
            if r.period > 0.0 { format!(" (T = {} s)", num(r.period)) } else { String::new() }
        )];
        let mut status = if close(cw, v) { Status::Pass } else { Status::Warn };
        // Every lateral pattern of this direction applies V.
        for (name, slot) in &slots {
            let PatternSlot::Lateral { direction, .. } = slot else { continue };
            if *direction != d {
                continue;
            }
            let Some(&pid) = generated.iter().find(|&&p| model.patterns[p].name == *name) else {
                msgs.push(format!("pattern {name} is missing: generate the seismic loads again"));
                status = Status::Warn;
                continue;
            };
            let applied = ctx.patterns[&pid].force[i].abs();
            if !close(applied, v) {
                status = Status::Warn;
                msgs.push(format!(
                    "pattern {name} applies {} ({} from V): the loads are out of date or were edited, generate them again",
                    f(applied),
                    rel_text(applied, v)
                ));
            } else {
                msgs.push(format!("pattern {name} applies {}", f(applied)));
            }
        }
        // Base reactions of the generated cases.
        if let Some(results) = results {
            for slot in case_slots(def, &[d]) {
                let Some(cid) = def.cases.iter().copied().find(|&c| model.cases.get(c).is_some_and(|x| x.name == slot.name)) else { continue };
                let Some(CaseResult::Static(s)) = results.cases.get(&cid) else { continue };
                let reaction = s.base_reaction[i].abs();
                if close(reaction, v) {
                    msgs.push(format!("case {} base shear {}", slot.name, f(reaction)));
                } else {
                    status = Status::Warn;
                    msgs.push(format!("case {} base shear {} ({} from V)", slot.name, f(reaction), rel_text(reaction, v)));
                }
            }
        }
        if let Some(wt) = total_weight {
            msgs.push(format!("seismic weight W is {} of the total mass × g {} (mass at or below the base carries no seismic load)", percent(r.weight / wt.max(1e-300)), f(wt)));
        }
        out.push(
            ReviewItem::new(cat, format!("hand.seismic.{}", d.label()), status, format!("Seismic base shear {}", d.label()), format!("{}.", msgs.join("; ")))
                .value("V", v, Quantity::Force)
                .value("Coefficient", r.coefficient, Quantity::Dimensionless)
                .value("W", r.weight, Quantity::Force)
                .value("Period", r.period, Quantity::Time),
        );
    }
    // Irregularity indicators of the generated cases (roadmap W5).
    if let Some(results) = results {
        if let Ok(ind) = seismic::indicators(model, &outcome, results) {
            for (k, note) in ind.notes.iter().enumerate() {
                let flagged = note.starts_with("Indicator:");
                out.push(ReviewItem::new(
                    cat,
                    format!("hand.seismic.indicator.{}", k + 1),
                    Status::Note,
                    if flagged { "Irregularity indicator" } else { "Irregularity indicators" },
                    note.clone(),
                ));
            }
        }
    }
}

/// Generated wind loads against the generator's storey forces, and the
/// average pressure on the windward face as a plausibility number.
fn wind_check(model: &Model, ctx: &LoadContext, results: Option<&AnalysisResults>, opts: &ReviewOptions, out: &mut Vec<ReviewItem>) {
    let cat = Category::HandCheck;
    let u = &model.display_units;
    let f = |v: f64| quantity(u, Quantity::Force, v);
    let Some(def) = &model.wind else { return };
    let outcome = match wind::compute(model, def) {
        Ok(o) => o,
        Err(e) => {
            out.push(ReviewItem::new(cat, "hand.wind", Status::Warn, "Wind loads", format!("The wind definition cannot be evaluated: {e}")));
            return;
        }
    };
    let top = outcome.storeys.storeys.iter().map(|s| s.zone[1]).fold(0.0, f64::max);
    for r in &outcome.directions {
        let face = r.crosswind * top;
        let mut item = ReviewItem::new(
            cat,
            format!("hand.wind.{}", r.direction.label()),
            Status::Note,
            format!("Wind base shear along {}", r.direction.label()),
            format!(
                "{}: V = {} on a windward face B × H = {} × {} gives {} on average (windward plus leeward){}.",
                outcome.code,
                f(r.base_shear),
                quantity(u, Quantity::Length, r.crosswind),
                quantity(u, Quantity::Length, top),
                if face > 0.0 { quantity(u, Quantity::Pressure, r.base_shear / face) } else { "n/a".into() },
                if r.below > 0.0 { format!("; {} on the wall below the lowest storey goes straight into the base", f(r.below)) } else { String::new() }
            ),
        )
        .value("V", r.base_shear, Quantity::Force);
        if face > 0.0 {
            item = item.value("Average pressure", r.base_shear / face, Quantity::Pressure);
        }
        out.push(item);
    }
    let generated: Vec<_> = def.patterns.iter().copied().filter(|&p| model.patterns.contains(p)).collect();
    let tol = opts.seismic_tolerance;
    let (mut ok, mut objects_bad) = (0, Vec::new());
    for wp in &outcome.patterns {
        let name = format!("{}{}", def.prefix, wp.suffix);
        let expected = wind::generate::storey_loads(&outcome, wp).iter().fold([0.0; 2], |a, s| [a[0] + s.force[0], a[1] + s.force[1]]);
        let size = (expected[0].powi(2) + expected[1].powi(2)).sqrt();
        let Some(&pid) = generated.iter().find(|&&p| model.patterns[p].name == name) else {
            objects_bad.push(format!("pattern {name} is missing"));
            continue;
        };
        let a = ctx.patterns[&pid].force;
        let diff = ((a[0] - expected[0]).powi(2) + (a[1] - expected[1]).powi(2)).sqrt();
        if diff > tol * size.max(1e-9) && size > 0.0 {
            objects_bad.push(format!("pattern {name} applies ({}, {}) instead of ({}, {})", f(a[0]), f(a[1]), f(expected[0]), f(expected[1])));
            continue;
        }
        // The generated case of the pattern carries it to the supports.
        if let (Some(results), Some(cid)) = (results, def.cases.iter().copied().find(|&c| model.cases.get(c).is_some_and(|x| x.name == name))) {
            if let Some(CaseResult::Static(s)) = results.cases.get(&cid) {
                let b = s.base_reaction;
                let e = ((a[0] + b[0]).powi(2) + (a[1] + b[1]).powi(2)).sqrt();
                if e > tol * size.max(1e-9) && size > 0.0 {
                    objects_bad.push(format!("case {name} base shear ({}, {}) does not balance it", f(-b[0]), f(-b[1])));
                    continue;
                }
            }
        }
        ok += 1;
    }
    out.push(ReviewItem::new(
        cat,
        "hand.wind.patterns",
        if objects_bad.is_empty() { Status::Pass } else { Status::Warn },
        "Generated wind patterns",
        if objects_bad.is_empty() {
            format!("{ok} generated pattern(s) apply the generator's storey forces{}.", if results.is_some() { " and their cases' base shears balance them" } else { "" })
        } else {
            format!("{}: generate the wind loads again.", objects_bad.join("; "))
        },
    ));
}

/// Columns: vertical frames. Base columns stand on a supported joint.
fn base_columns(model: &Model) -> Vec<(FrameId, bool)> {
    let mut out = Vec::new();
    for (fid, frame) in model.frames.iter() {
        let Some((pi, pj)) = endpoints(model, frame) else { continue };
        let d = [pj[0] - pi[0], pj[1] - pi[1], pj[2] - pi[2]];
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if l <= 0.0 || d[2].abs() / l < 0.99 {
            continue;
        }
        // The lower end, and whether the frame's joint i is it.
        let (bottom, i_is_bottom) = if pi[2] <= pj[2] { (frame.joint_i, true) } else { (frame.joint_j, false) };
        let j = &model.joints[bottom];
        if j.restraint[..3].iter().any(|&r| r) || j.spring[..3].iter().any(|&k| k > 0.0) {
            out.push((fid, i_is_bottom));
        }
    }
    out
}

fn gravity_check(model: &Model, ctx: &LoadContext, results: Option<&AnalysisResults>, opts: &ReviewOptions, out: &mut Vec<ReviewItem>) {
    let cat = Category::HandCheck;
    let u = &model.display_units;
    let f = |v: f64| quantity(u, Quantity::Force, v);
    let gravity_only = |kind: PatternType| matches!(kind, PatternType::Dead | PatternType::SuperDead | PatternType::Live | PatternType::RoofLive | PatternType::Snow);
    // The static case of gravity patterns only with the largest load.
    let case = model
        .cases
        .iter()
        .filter_map(|(id, c)| match &c.kind {
            LoadCaseKind::LinearStatic { loads, .. }
                if !loads.is_empty() && loads.iter().all(|p| model.patterns.get(p.pattern).is_some_and(|x| gravity_only(x.kind))) =>
            {
                Some((id, c, ctx.case(loads).gravity()))
            }
            _ => None,
        })
        .filter(|c| c.2 > 0.0)
        .max_by(|a, b| a.2.total_cmp(&b.2));
    let Some((cid, case, w)) = case else { return };
    let title = format!("Gravity per column, case {}", case.name);
    let columns = base_columns(model);
    let Some(results) = results else {
        out.push(ReviewItem::new(cat, "hand.gravity", Status::Note, title, "Not checked: run the analysis to compare the column forces."));
        return;
    };
    let Some(CaseResult::Static(r)) = results.cases.get(&cid) else { return };
    if columns.len() < 2 {
        // No columns to share the load: compare with the support reactions.
        let n = r.reactions.len();
        if n == 0 {
            return;
        }
        let (best, max) = r.reactions.iter().map(|(j, v)| (*j, v[2])).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((r.reactions.keys().copied().next().unwrap(), 0.0));
        let avg = w / n as f64;
        out.push(
            ReviewItem::new(
                cat,
                "hand.gravity",
                Status::Note,
                format!("Gravity per support, case {}", case.name),
                format!("{} over {n} support(s) gives {} on average; the largest vertical reaction is {} ({} × the average).", f(w), f(avg), f(max), num(max / avg)),
            )
            .value("Average", avg, Quantity::Force)
            .value("Largest", max, Quantity::Force)
            .objects([ObjectRef::Joint(best)]),
        );
        return;
    }
    let avg = w / columns.len() as f64;
    let mut best: Option<(FrameId, f64)> = None;
    for &(fid, i_bottom) in &columns {
        let Some(fr) = r.frames.get(&fid) else { continue };
        let p = if i_bottom { fr.forces.first() } else { fr.forces.last() };
        let compression = p.map_or(0.0, |s| -s[0]);
        if best.is_none_or(|b| compression > b.1) {
            best = Some((fid, compression));
        }
    }
    let Some((fid, max)) = best else { return };
    let ratio = max / avg;
    let status = if ratio > opts.column_ratio_warn { Status::Warn } else { Status::Note };
    out.push(
        ReviewItem::new(
            cat,
            "hand.gravity",
            status,
            title,
            format!(
                "{} over {} base columns gives {} per column on average; the most loaded column, {}, carries {} ({} × the average){}",
                f(w),
                columns.len(),
                f(avg),
                model.frames.name_of(fid),
                f(max),
                num(ratio),
                if ratio > opts.column_ratio_warn {
                    ". Much more than its share: check the load path (transfer members, loads applied twice, a missing column)."
                } else if ratio < 0.8 {
                    ". Below the average: part of the load reaches the supports through walls, braces or other members."
                } else {
                    " (an interior column usually carries more than the average, an edge column less)."
                }
            ),
        )
        .value("Average per column", avg, Quantity::Force)
        .value("Largest column", max, Quantity::Force)
        .objects([ObjectRef::Frame(fid)]),
    );
}
