//! Σ loads = Σ reactions: the equilibrium line of the results view and the
//! check columns of the "Base reactions" table (RFEM's "sum of loads / sum
//! of support forces" in the results summary).
//!
//! For every linear static case and every linear-add combination of them the
//! applied loads are summed from the model's load definitions (the same
//! independent sums as the model review, see [`super::loads`]) and compared
//! with the sum of the support reactions (restraints, joint, line and area
//! springs, edges of meshed areas, plus the net force of joint constraints
//! that do not balance), forces and moments about the global origin.
//!
//! The difference is |Σ loads + Σ reactions| over the force scale (the
//! largest of the applied resultant, the sum of the applied load magnitudes
//! and the sum of the reaction magnitudes); moments over the force scale
//! times the model size, compared about the centre of the plan at the lowest
//! joint. P-Delta cases compare forces only (their reaction moments include
//! the P-Δ moments). Response spectrum and time history cases and envelope,
//! absolute or SRSS combinations have no signed resultant to compare.

use super::equilibrium::constraint_net;
use super::loads::{Resultant, connected_joints, joint_bounds, lost_joint_loads, norm, pattern_resultant};
use keystone_core::{ComboType, LoadCaseKind, Model, PatternId, ResultSource};
use keystone_solver::{AnalysisResults, CaseResult, StaticResult};
use std::collections::{BTreeMap, BTreeSet};

/// Differences above this fraction (0.1 %) are flagged.
pub const BALANCE_LIMIT: f64 = 1e-3;

/// Outcome of the comparison for one case or combination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BalanceStatus {
    /// Σ loads and Σ reactions agree within [`BALANCE_LIMIT`].
    Balanced,
    /// They differ by more than [`BALANCE_LIMIT`]: see the note.
    Unbalanced,
    /// No signed resultant to compare (spectrum, time history, envelopes).
    NotApplicable,
}

/// Σ loads against Σ reactions for one static case or combination.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadBalance {
    pub source: ResultSource,
    pub name: String,
    /// Σ applied loads [FX, FY, FZ, MX, MY, MZ], moments about the global
    /// origin (`None` when not applicable).
    pub loads: Option<[f64; 6]>,
    /// Σ reactions [FX, FY, FZ, MX, MY, MZ] about the global origin (the
    /// result's base reaction, with the net of unbalanced joint constraints);
    /// for envelopes the maximum side.
    pub reactions: [f64; 6],
    /// Relative difference (a fraction: 0.001 is 0.1 %), `None` when not applicable.
    pub difference: Option<f64>,
    /// Only forces were compared (P-Delta).
    pub forces_only: bool,
    pub status: BalanceStatus,
    /// Why the check does not apply, or the likely cause and what to do.
    pub note: String,
}

impl LoadBalance {
    /// Σ loads + Σ reactions (zero when in equilibrium); `None` when not applicable.
    pub fn residual(&self) -> Option<[f64; 6]> {
        self.loads.map(|l| std::array::from_fn(|k| l[k] + self.reactions[k]))
    }
}

/// Loads of a case or combination: resultant and whether a P-Delta case is in it.
type Loads = Result<(Resultant, bool), String>;

struct Context<'a> {
    model: &'a Model,
    patterns: BTreeMap<PatternId, Resultant>,
}

impl Context<'_> {
    fn pattern(&mut self, p: PatternId) -> Resultant {
        let model = self.model;
        *self.patterns.entry(p).or_insert_with(|| pattern_resultant(model, p))
    }

    fn source(&mut self, src: ResultSource, depth: usize) -> Loads {
        let m = self.model;
        match src {
            ResultSource::Case(id) => {
                let Some(case) = m.cases.get(id) else { return Err("the case no longer exists".into()) };
                match &case.kind {
                    LoadCaseKind::LinearStatic { loads, use_pdelta } => {
                        let mut r = Resultant::default();
                        for pf in loads {
                            let p = self.pattern(pf.pattern);
                            r.add(&p, pf.factor);
                        }
                        Ok((r, *use_pdelta))
                    }
                    LoadCaseKind::ResponseSpectrum { .. } => Err("response spectrum results are peak values without sign: no resultant to compare".into()),
                    LoadCaseKind::LinearTimeHistory { .. } => Err("time history results are an envelope over time: no resultant to compare".into()),
                    _ => Err(format!("{} case: no applied loads", case.type_label())),
                }
            }
            ResultSource::Combo(id) => {
                let Some(combo) = m.combos.get(id) else { return Err("the combination no longer exists".into()) };
                if combo.kind != ComboType::LinearAdd {
                    return Err(format!("{} combination: each value comes from a different case, so its sides are not in equilibrium with one load set", combo.kind.label().to_lowercase()));
                }
                if depth > 16 {
                    return Err("the combination refers to itself".into());
                }
                let mut r = Resultant::default();
                let mut pdelta = false;
                for item in &combo.items {
                    let (part, p) = self.source(item.source, depth + 1).map_err(|e| format!("includes {}: {e}", m.source_name(item.source)))?;
                    r.add(&part, item.factor);
                    pdelta |= p;
                }
                Ok((r, pdelta))
            }
        }
    }
}

/// Σ reactions of a result about the origin, with the net of joint
/// constraints whose forces do not balance, and the sum of the reaction
/// magnitudes (a scale).
fn reactions(model: &Model, r: &StaticResult) -> ([f64; 6], f64) {
    let b = r.base_reaction;
    let (cf, cm) = constraint_net(model, r);
    let gross = r.reactions.values().chain(r.generated_reactions.values()).map(|v| norm([v[0], v[1], v[2]])).sum();
    ([b[0] + cf[0], b[1] + cf[1], b[2] + cf[2], b[3] + cm[0], b[4] + cm[1], b[5] + cm[2]], gross)
}

/// The Σ loads = Σ reactions check of every case and combination that has
/// static results, in the order of the results tables (cases, then combinations).
pub fn load_balance(model: &Model, results: &AnalysisResults) -> Vec<LoadBalance> {
    let mut ctx = Context { model, patterns: BTreeMap::new() };
    let (lo, hi) = joint_bounds(model);
    let size = norm([hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]).max(1.0);
    let reference = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, lo[2]];
    let mut lost: Option<Vec<(PatternId, keystone_core::JointId, &'static str)>> = None;
    let cases = model.cases.iter().filter(|(id, _)| results.envelope(ResultSource::Case(*id)).is_some()).map(|(id, c)| (ResultSource::Case(id), c.name.clone()));
    let combos = model.combos.iter().filter(|(id, _)| results.combos.contains_key(id)).map(|(id, c)| (ResultSource::Combo(id), c.name.clone()));
    let sources: Vec<(ResultSource, String)> = cases.chain(combos).collect();
    let mut out = Vec::with_capacity(sources.len());
    for (source, name) in sources {
        let Some((max, _)) = results.envelope(source) else { continue };
        if matches!(source, ResultSource::Case(id) if matches!(results.cases.get(&id), Some(CaseResult::Modal(_)))) {
            continue;
        }
        let (reaction, reaction_gross) = reactions(model, max);
        let mut row = LoadBalance { source, name, loads: None, reactions: reaction, difference: None, forces_only: false, status: BalanceStatus::NotApplicable, note: String::new() };
        let (applied, pdelta) = match ctx.source(source, 0) {
            Ok(x) => x,
            Err(e) => {
                row.note = e;
                out.push(row);
                continue;
            }
        };
        row.loads = Some([applied.force[0], applied.force[1], applied.force[2], applied.moment[0], applied.moment[1], applied.moment[2]]);
        row.forces_only = pdelta;
        let ef = norm([applied.force[0] + reaction[0], applied.force[1] + reaction[1], applied.force[2] + reaction[2]]);
        // Moment residual about the reference point (the origin's moment arm
        // would magnify any force residual).
        let rm = applied.moment_about(reference);
        let rf = [reaction[0], reaction[1], reaction[2]];
        let c = reference;
        let rr = [
            reaction[3] - (c[1] * rf[2] - c[2] * rf[1]),
            reaction[4] - (c[2] * rf[0] - c[0] * rf[2]),
            reaction[5] - (c[0] * rf[1] - c[1] * rf[0]),
        ];
        let em = norm([rm[0] + rr[0], rm[1] + rr[1], rm[2] + rr[2]]);
        let scale = norm(applied.force).max(applied.gross).max(reaction_gross);
        if scale == 0.0 {
            row.difference = Some(0.0);
            row.status = BalanceStatus::Balanced;
            row.note = "No load and no reactions.".into();
            out.push(row);
            continue;
        }
        let rel_f = ef / scale;
        let rel = if pdelta { rel_f } else { rel_f.max(em / (scale * size)) };
        row.difference = Some(rel);
        if rel <= BALANCE_LIMIT {
            row.status = BalanceStatus::Balanced;
            if pdelta {
                row.note = "P-Delta: forces compared (the reaction moments include the P-Δ moments).".into();
            }
        } else {
            row.status = BalanceStatus::Unbalanced;
            let patterns: BTreeSet<PatternId> = patterns_of(model, source);
            let lost = lost.get_or_insert_with(|| lost_joint_loads(model, &connected_joints(model)));
            let joints: BTreeSet<_> = lost.iter().filter(|l| patterns.contains(&l.0)).map(|l| l.1).collect();
            row.note = if joints.is_empty() {
                "Part of the load does not reach the supports. Look for loads on directions without stiffness (moments at pinned \
                 joints, out-of-plane loads on membranes), parts of the model that are not connected, or joint constraints \
                 that pass forces to nothing; springs (joint, line and area) already count as supports. Run Analyze › Model \
                 review for details."
                    .into()
            } else {
                let names: Vec<&str> = joints.iter().take(5).map(|j| model.joints.name_of(*j)).collect();
                format!(
                    "{} loaded joint(s) have no load path (not connected to an element or support, or loaded in a direction \
                     the analysis does not include): {}{}. Connect or support them, or remove those loads.",
                    joints.len(),
                    names.join(", "),
                    if joints.len() > names.len() { ", …" } else { "" }
                )
            };
        }
        out.push(row);
    }
    out
}

/// The load patterns a case or combination uses.
fn patterns_of(model: &Model, src: ResultSource) -> BTreeSet<PatternId> {
    let mut out = BTreeSet::new();
    let mut stack = vec![(src, 0usize)];
    while let Some((s, depth)) = stack.pop() {
        match s {
            ResultSource::Case(id) => {
                if let Some(LoadCaseKind::LinearStatic { loads, .. }) = model.cases.get(id).map(|c| &c.kind) {
                    out.extend(loads.iter().map(|p| p.pattern));
                }
            }
            ResultSource::Combo(id) if depth < 16 => {
                if let Some(c) = model.combos.get(id) {
                    stack.extend(c.items.iter().map(|i| (i.source, depth + 1)));
                }
            }
            ResultSource::Combo(_) => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::*;

    fn rel(a: f64, b: f64) -> f64 {
        (a - b).abs() / (1.0 + a.abs().max(b.abs()))
    }

    /// The slab building (frames, meshed slabs, self weight, area loads):
    /// Σ loads and Σ reactions agree to round-off in every case and linear
    /// combination, and a combination's loads are the factored sum of its cases'.
    #[test]
    fn building_loads_equal_reactions() {
        let m = templates::slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2);
        let r = keystone_solver::analyze(&m).unwrap();
        let rows = load_balance(&m, &r);
        assert!(!rows.is_empty());
        let mut checked = 0;
        for row in &rows {
            if row.status == BalanceStatus::NotApplicable {
                continue;
            }
            assert_eq!(row.status, BalanceStatus::Balanced, "{}: {:?}", row.name, row.difference);
            assert!(row.difference.unwrap() <= 1e-9, "{}: difference {:e}", row.name, row.difference.unwrap());
            let loads = row.loads.unwrap();
            for k in 0..3 {
                assert!(rel(loads[k], -row.reactions[k]) <= 1e-9, "{} component {k}: {} vs {}", row.name, loads[k], row.reactions[k]);
            }
            checked += 1;
        }
        assert!(checked >= 2, "only {checked} rows checked");
        // Gravity reaches the supports.
        let first = rows.iter().find(|x| x.loads.is_some_and(|l| l[2] < 0.0)).expect("a gravity case");
        assert!(first.reactions[2] > 0.0);
        // A combination's loads are the factored sum of its cases' loads.
        for (cid, combo) in m.combos.iter().filter(|(_, c)| c.kind == ComboType::LinearAdd) {
            let Some(row) = rows.iter().find(|x| x.source == ResultSource::Combo(cid)) else { continue };
            let Some(loads) = row.loads else { continue };
            let mut sum = [0.0; 6];
            for item in &combo.items {
                let part = rows.iter().find(|x| x.source == item.source).and_then(|x| x.loads).unwrap();
                for k in 0..6 {
                    sum[k] += item.factor * part[k];
                }
            }
            for k in 0..6 {
                assert!(rel(loads[k], sum[k]) <= 1e-12, "{} {k}", combo.name);
            }
        }
    }

    /// The mixed steel–concrete building template (braced steel frames on a
    /// concrete podium, meshed slabs and walls, gravity and lateral patterns,
    /// linear combinations): Σ loads = Σ reactions to round-off.
    #[test]
    fn mixed_building_loads_equal_reactions() {
        let m = templates::mixed_building(&templates::MixedBuilding::default());
        let r = keystone_solver::analyze(&m).unwrap();
        let rows = load_balance(&m, &r);
        let checked: Vec<_> = rows.iter().filter(|x| x.status != BalanceStatus::NotApplicable).collect();
        assert!(checked.len() >= 3, "{} rows", checked.len());
        for row in checked {
            assert!(row.difference.unwrap() <= 1e-9, "{}: difference {:e} ({})", row.name, row.difference.unwrap(), row.note);
        }
    }

    /// A portal frame 6 m × 3.5 m: H at the top left joint and P at the top
    /// right joint. By hand, about the origin (base of the left column):
    /// Σ loads M = r × F: H at (0, 0, h) gives My = h·H; P downward at
    /// (L, 0, h) gives My = L·P. The reactions balance them: base MY = −(h·H + L·P).
    #[test]
    fn base_reaction_moments_about_the_origin_match_hand() {
        let (l, h) = (6.0, 3.5);
        let mut m = templates::portal_frame_2d(1, l, 1, h);
        // Only these loads: a new pattern and case.
        m.frame_loads.clear();
        m.joint_loads.clear();
        let p = m.add_pattern("HP", PatternType::Other, 0.0);
        let top_left = m.joints.iter().find(|(_, j)| j.position == [0.0, 0.0, h]).map(|(id, _)| id).unwrap();
        let top_right = m.joints.iter().find(|(_, j)| j.position == [l, 0.0, h]).map(|(id, _)| id).unwrap();
        let (hf, pf) = (10e3, 40e3);
        m.joint_loads.push(JointLoad::new(p, top_left, [hf, 0.0, 0.0, 0.0, 0.0, 0.0]));
        m.joint_loads.push(JointLoad::new(p, top_right, [0.0, 0.0, -pf, 0.0, 0.0, 0.0]));
        let case = m.cases.insert(LoadCase::new("HP", LoadCaseKind::LinearStatic { loads: vec![PatternFactor { pattern: p, factor: 1.0 }], use_pdelta: false }));
        let r = keystone_solver::analyze(&m).unwrap();
        let row = load_balance(&m, &r).into_iter().find(|x| x.source == ResultSource::Case(case)).unwrap();
        let loads = row.loads.unwrap();
        let my = h * hf + l * pf;
        assert!(rel(loads[0], hf) < 1e-12 && rel(loads[2], -pf) < 1e-12);
        assert!(rel(loads[4], my) < 1e-12, "Σ loads MY {} vs {my}", loads[4]);
        assert!(rel(row.reactions[0], -hf) < 1e-9 && rel(row.reactions[2], pf) < 1e-9);
        assert!(rel(row.reactions[4], -my) < 1e-9, "base MY {} vs {}", row.reactions[4], -my);
        assert!(row.reactions[3].abs() < 1e-6 && row.reactions[5].abs() < 1e-6);
        assert_eq!(row.status, BalanceStatus::Balanced);
        // The table's base reaction is the same moment about the origin.
        let base = r.envelope(ResultSource::Case(case)).unwrap().0.base_reaction;
        assert!(rel(base[4], -my) < 1e-9);
    }

    /// A load on a joint that nothing connects: flagged, with the joint named.
    #[test]
    fn lost_loads_are_flagged_with_their_joints() {
        let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
        let p = m.patterns.first_id().unwrap();
        let loose = m.add_joint([20.0, 0.0, 3.0]);
        m.joint_loads.push(JointLoad::new(p, loose, [0.0, 0.0, -50e3, 0.0, 0.0, 0.0]));
        let r = keystone_solver::analyze(&m).unwrap();
        let rows = load_balance(&m, &r);
        let bad: Vec<_> = rows.iter().filter(|x| x.status == BalanceStatus::Unbalanced).collect();
        assert!(!bad.is_empty());
        assert!(bad.iter().all(|x| x.note.contains(m.joints.name_of(loose)) && x.difference.unwrap() > BALANCE_LIMIT));
    }
}
