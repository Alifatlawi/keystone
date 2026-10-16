//! Mass and modal checks: the mass against the dead load, the mass source,
//! cumulative mass participation and a torsional first mode.

use super::format::{num, percent, quantity};
use super::loads::{LoadContext, dead_weight, weight};
use super::{Category, ReviewItem, ReviewOptions, Status};
use keystone_core::{JointId, Model, Quantity};
use keystone_solver::{AnalysisResults, CaseResult, Mode};
use std::collections::{BTreeMap, HashMap};

pub(super) fn check(model: &Model, ctx: &LoadContext, results: Option<&AnalysisResults>, opts: &ReviewOptions, out: &mut Vec<ReviewItem>) {
    let cat = Category::MassModal;
    let u = &model.display_units;
    let f = |v: f64| quantity(u, Quantity::Force, v);

    // Mass against the dead load.
    let dead = dead_weight(model, ctx);
    match (ctx.total_mass(), &ctx.masses) {
        (_, Err(e)) => out.push(ReviewItem::new(cat, "modal.mass", Status::Note, "Total mass", format!("Not computed: {e}"))),
        (Some(m), _) => {
            let w = weight(m);
            let mut item = ReviewItem::new(cat, "modal.mass", Status::Note, "Total mass against dead load", String::new())
                .value("Mass × g", w, Quantity::Force)
                .value("Dead + superimposed dead", dead, Quantity::Force);
            if dead <= 0.0 {
                item.message = format!("Mass × g = {}; there is no dead load to compare with.", f(w));
            } else {
                let ratio = w / dead;
                item.values.push(super::ReviewValue::new("Ratio", ratio, Quantity::Dimensionless));
                let (lo, hi) = opts.mass_to_dead;
                item.status = if ratio < lo || ratio > hi { Status::Warn } else { Status::Pass };
                item.message = format!(
                    "Mass × g = {} is {} × the dead and superimposed dead load {} (plausibility range {}–{}, which allows a share of live load in the mass){}",
                    f(w),
                    num(ratio),
                    f(dead),
                    num(lo),
                    num(hi),
                    if ratio < lo {
                        ". Is the superimposed dead load missing from the mass source?"
                    } else if ratio > hi {
                        ". Is the self weight counted twice (element self mass and a dead pattern in the mass source)?"
                    } else {
                        "."
                    }
                );
            }
            out.push(item);
        }
        (None, Ok(_)) => {}
    }
    // Self weight counted twice in the mass source.
    let ms = &model.options.mass_source;
    if ms.element_self_mass {
        let twice: Vec<String> = ms
            .patterns
            .iter()
            .filter(|pf| pf.factor != 0.0 && model.patterns.get(pf.pattern).is_some_and(|p| p.self_weight != 0.0))
            .map(|pf| model.patterns.name_of(pf.pattern).to_string())
            .collect();
        if !twice.is_empty() {
            out.push(ReviewItem::new(
                cat,
                "modal.mass_source",
                Status::Warn,
                "Mass source",
                format!(
                    "The mass source takes the element self mass and pattern(s) {} that include the self weight: the self weight is counted twice.",
                    twice.join(", ")
                ),
            ));
        }
    }

    // Modal cases.
    let modal_cases: Vec<_> = model.cases.iter().filter(|(_, c)| matches!(c.kind, keystone_core::LoadCaseKind::Modal { .. })).collect();
    if modal_cases.is_empty() {
        out.push(ReviewItem::new(cat, "modal.cases", Status::Note, "Modal analysis", "The model has no modal case: mass participation is not checked."));
        return;
    }
    let Some(results) = results else {
        out.push(ReviewItem::new(cat, "modal.cases", Status::Note, "Modal analysis", "Not checked: run the analysis for the modal results."));
        return;
    };
    let target = opts.mass_participation_target;
    let active = model.options.active_dofs;
    for (cid, case) in modal_cases {
        let Some(CaseResult::Modal(m)) = results.cases.get(&cid) else { continue };
        if m.modes.is_empty() {
            out.push(ReviewItem::new(cat, format!("modal.participation.{}", case.name), Status::Warn, format!("Case {}", case.name), "No modes were found (the model has no mass?)."));
            continue;
        }
        let last = m.modes.last().map(|x| x.cumulative_ratio).unwrap_or_default();
        for (d, label) in [(0, "UX"), (1, "UY")] {
            if !active[d] || m.total_mass[d] <= 0.0 {
                continue;
            }
            let needed = m.modes.iter().position(|x| x.cumulative_ratio[d] >= target - 1e-12).map(|k| k + 1);
            let mut item = ReviewItem::new(
                cat,
                format!("modal.participation.{}.{label}", case.name),
                if needed.is_some() { Status::Pass } else { Status::Warn },
                format!("Mass participation {label}, case {}", case.name),
                String::new(),
            )
            .value("Cumulative ratio", last[d], Quantity::Dimensionless)
            .value("Modes", m.modes.len() as f64, Quantity::Dimensionless);
            item.message = match needed {
                Some(n) => format!(
                    "{} modes reach {} (usual practice target {}, reached with {n} mode(s)).",
                    m.modes.len(),
                    percent(last[d]),
                    percent(target)
                ),
                None => format!(
                    "{} modes reach {}, below the usual practice target of {}: increase the number of modes (or add residual-mass modes) before using this case for a response spectrum.",
                    m.modes.len(),
                    percent(last[d]),
                    percent(target)
                ),
            };
            out.push(item);
        }
        // Spot check of the first mode: rotation of the floors.
        if let (Ok(masses), Some(first)) = (&ctx.masses, m.modes.first()) {
            if let Some(share) = torsional_share(model, masses, first) {
                let torsional = share > opts.torsional_share;
                out.push(
                    ReviewItem::new(
                        cat,
                        format!("modal.first_mode.{}", case.name),
                        if torsional { Status::Note } else { Status::Pass },
                        format!("First mode, case {}", case.name),
                        format!(
                            "Mode 1 (T = {} s): floor rotation carries {} of its horizontal kinetic energy{}",
                            num(first.period),
                            percent(share),
                            if torsional {
                                ": the first mode is predominantly torsional, usually a sign of a torsionally flexible layout (lateral stiffness far from the centre of mass)."
                            } else {
                                " (mainly translational)."
                            }
                        ),
                    )
                    .value("Period", first.period, Quantity::Time)
                    .value("Torsional share", share, Quantity::Dimensionless),
                );
            }
        }
    }
}

/// (x, y, mass, ux, uy) of a joint in a mode.
type MassPoint = (f64, f64, f64, f64, f64);

/// Share of a mode's horizontal kinetic energy (Σ m·u², UX and UY) in the
/// rigid rotation of each level about its centre of mass. `None` without
/// horizontal motion or when no level has two or more joints with mass.
pub(super) fn torsional_share(model: &Model, masses: &[(JointId, [f64; 6])], mode: &Mode) -> Option<f64> {
    let disp = &mode.shape.displacements;
    // (x, y, mass, ux, uy) per joint, grouped by level (1 cm bins).
    let mut levels: BTreeMap<i64, Vec<MassPoint>> = BTreeMap::new();
    let pos: HashMap<JointId, [f64; 3]> = masses.iter().filter_map(|(j, _)| model.joints.get(*j).map(|x| (*j, x.position))).collect();
    let mut total = 0.0;
    for (j, m) in masses {
        let (Some(u), Some(p)) = (disp.get(j), pos.get(j)) else { continue };
        let mass = 0.5 * (m[0] + m[1]);
        if mass <= 0.0 {
            continue;
        }
        total += m[0] * u[0] * u[0] + m[1] * u[1] * u[1];
        levels.entry((p[2] * 100.0).round() as i64).or_default().push((p[0], p[1], mass, u[0], u[1]));
    }
    if total <= 0.0 {
        return None;
    }
    let mut rotation = 0.0;
    let mut any = false;
    for pts in levels.values().filter(|p| p.len() >= 2) {
        let m: f64 = pts.iter().map(|p| p.2).sum();
        let cx = pts.iter().map(|p| p.2 * p.0).sum::<f64>() / m;
        let cy = pts.iter().map(|p| p.2 * p.1).sum::<f64>() / m;
        let tx = pts.iter().map(|p| p.2 * p.3).sum::<f64>() / m;
        let ty = pts.iter().map(|p| p.2 * p.4).sum::<f64>() / m;
        let (mut ip, mut h) = (0.0, 0.0);
        for &(x, y, mi, ux, uy) in pts {
            let (rx, ry) = (x - cx, y - cy);
            ip += mi * (rx * rx + ry * ry);
            h += mi * (rx * (uy - ty) - ry * (ux - tx));
        }
        if ip > 0.0 {
            any = true;
            let theta = h / ip;
            rotation += ip * theta * theta;
        }
    }
    any.then(|| (rotation / total).clamp(0.0, 1.0))
}
