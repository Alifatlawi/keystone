//! Writing the equivalent lateral forces into the model: one Quake pattern
//! per direction and eccentricity sign (or a lateral and a torsion pattern),
//! joint loads at the storey joints, and optional linear static cases.
//!
//! The storey force is shared between the storey's joints in proportion to
//! their mass, so its resultant acts at the centre of mass. The accidental
//! torsional moment is applied as a joint moment at the joint nearest the
//! centre of mass where the storey is one rigid diaphragm (its rotation is
//! the diaphragm's), and otherwise as a couple of forces on the storey joints
//! proportional to mass × distance from the centre (no net force).
//!
//! Generated patterns and cases are recorded in [`Model::seismic`]; running
//! the generator again finds them by name and replaces their loads, so their
//! ids, and the combinations that use the cases, stay.

use super::SeismicOutcome;
use super::common::{Direction, Storey};
use keystone_core::seismic::{GeneratedDirection, SeismicLoads, TorsionMode};
use keystone_core::{CaseId, JointId, JointLoad, LoadCase, LoadCaseKind, LoadPattern, Model, PatternFactor, PatternId, PatternType};
use std::collections::BTreeMap;

/// What one generated pattern holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatternSlot {
    /// Lateral forces in a direction; `sign` of the accidental eccentricity
    /// (+1, −1) whose torsional moments are included, 0 for none.
    Lateral { direction: Direction, sign: i8 },
    /// Torsional moments of a direction for +e only.
    Torsion { direction: Direction },
}

/// Names and contents of the patterns the definition generates.
pub fn pattern_slots(def: &SeismicLoads, directions: &[Direction]) -> Vec<(String, PatternSlot)> {
    let mut out = Vec::new();
    for &d in directions {
        let base = format!("{}{}", def.prefix, d.label());
        match def.torsion {
            TorsionMode::None => out.push((base, PatternSlot::Lateral { direction: d, sign: 0 })),
            TorsionMode::InPatterns => {
                out.push((format!("{base}+e"), PatternSlot::Lateral { direction: d, sign: 1 }));
                out.push((format!("{base}-e"), PatternSlot::Lateral { direction: d, sign: -1 }));
                if def.spectrum_torsion {
                    // The torsion alone, for response spectrum cases (no static case uses it).
                    out.push((format!("{base}-T"), PatternSlot::Torsion { direction: d }));
                }
            }
            TorsionMode::SeparatePatterns => {
                out.push((base.clone(), PatternSlot::Lateral { direction: d, sign: 0 }));
                out.push((format!("{base}-T"), PatternSlot::Torsion { direction: d }));
            }
        }
    }
    out
}

/// A generated case: its name, direction, eccentricity sign (0 without
/// torsion) and its (pattern name, factor) loads.
#[derive(Debug, Clone, PartialEq)]
pub struct CaseSlot {
    pub name: String,
    pub direction: Direction,
    pub sign: i8,
    pub loads: Vec<(String, f64)>,
}

/// The cases the definition generates.
pub fn case_slots(def: &SeismicLoads, directions: &[Direction]) -> Vec<CaseSlot> {
    let mut out = Vec::new();
    for &d in directions {
        let base = format!("{}{}", def.prefix, d.label());
        let slot = |name: String, sign: i8, loads: Vec<(String, f64)>| CaseSlot { name, direction: d, sign, loads };
        match def.torsion {
            TorsionMode::None => out.push(slot(base.clone(), 0, vec![(base, 1.0)])),
            TorsionMode::InPatterns => {
                for (s, sign) in [("+e", 1), ("-e", -1)] {
                    let name = format!("{base}{s}");
                    out.push(slot(name.clone(), sign, vec![(name, 1.0)]));
                }
            }
            TorsionMode::SeparatePatterns => {
                for (s, sign) in [("+e", 1i8), ("-e", -1)] {
                    out.push(slot(format!("{base}{s}"), sign, vec![(base.clone(), 1.0), (format!("{base}-T"), f64::from(sign))]));
                }
            }
        }
    }
    if def.orthogonal && directions.len() == 2 {
        out.extend(orthogonal_slots(def));
    }
    out
}

/// The lateral load of a direction without accidental torsion, as
/// (pattern name, factor): with torsion in the patterns, the mean of the
/// +e and −e patterns.
fn lateral_only(def: &SeismicLoads, d: Direction, factor: f64) -> Vec<(String, f64)> {
    let base = format!("{}{}", def.prefix, d.label());
    match def.torsion {
        TorsionMode::InPatterns => vec![(format!("{base}+e"), 0.5 * factor), (format!("{base}-e"), 0.5 * factor)],
        TorsionMode::None | TorsionMode::SeparatePatterns => vec![(base, factor)],
    }
}

/// The orthogonal combination cases: 100 % of each direction (with its
/// accidental torsion, both signs of e) plus or minus 30 % of the other
/// direction without torsion (ASCE 7-22 12.5.1.2(a); EN 1998-1 4.3.3.5.1(3),
/// expressions 4.18 and 4.19). Each case is one sign of the 30 % part; the
/// sign of the whole case is left to the combinations.
pub fn orthogonal_slots(def: &SeismicLoads) -> Vec<CaseSlot> {
    let mut out = Vec::new();
    for d in Direction::ALL {
        let other = Direction::ALL[d.perpendicular()];
        let base = format!("{}{}", def.prefix, d.label());
        type Loads = Vec<(String, f64)>;
        let primary: Vec<(&str, i8, Loads)> = match def.torsion {
            TorsionMode::None => vec![("", 0, vec![(base.clone(), 1.0)])],
            TorsionMode::InPatterns => vec![("+e", 1, vec![(format!("{base}+e"), 1.0)]), ("-e", -1, vec![(format!("{base}-e"), 1.0)])],
            TorsionMode::SeparatePatterns => vec![
                ("+e", 1, vec![(base.clone(), 1.0), (format!("{base}-T"), 1.0)]),
                ("-e", -1, vec![(base.clone(), 1.0), (format!("{base}-T"), -1.0)]),
            ],
        };
        for (s, sign, loads) in primary {
            for (o, f) in [("+", 0.3), ("-", -0.3)] {
                let mut l = loads.clone();
                l.extend(lateral_only(def, other, f));
                out.push(CaseSlot { name: format!("{base}{s}{o}0.3{}", other.label()), direction: d, sign, loads: l });
            }
        }
    }
    out
}

/// What [`apply`] did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Applied {
    pub patterns: Vec<PatternId>,
    pub cases: Vec<CaseId>,
    pub new_patterns: usize,
    pub new_cases: usize,
    pub removed_patterns: usize,
    pub removed_cases: usize,
    pub joint_loads: usize,
    pub notes: Vec<String>,
}

/// Global moment Mz of the accidental torsion of a storey force: the centre
/// of mass displaced by `sign`·e perpendicular to the force.
fn torsion_moment(d: Direction, force_torsion: f64, sign: f64) -> f64 {
    match d {
        // Force Fx at y + e: Mz = −e·Fx.
        Direction::X => -sign * force_torsion,
        // Force Fy at x + e: Mz = +e·Fy.
        Direction::Y => sign * force_torsion,
    }
}

/// Adds the moment `mz` of one storey to the joint loads `acc`; returns false
/// when it cannot be applied (no rotation or plan spread available).
fn add_moment(model: &Model, st: &Storey, mz: f64, acc: &mut BTreeMap<JointId, [f64; 6]>) -> bool {
    if mz == 0.0 {
        return true;
    }
    let active = model.options.active_dofs;
    let weights: Vec<f64> = st.joints.iter().map(|j| 0.5 * (j.mass[0] + j.mass[1])).collect();
    let total: f64 = weights.iter().sum();
    let centre: [f64; 2] = std::array::from_fn(|c| st.joints.iter().zip(&weights).map(|(j, w)| w * j.position[c]).sum::<f64>() / total);
    let nearest = || {
        st.joints
            .iter()
            .min_by(|a, b| {
                let da = (a.position[0] - centre[0]).hypot(a.position[1] - centre[1]);
                let db = (b.position[0] - centre[0]).hypot(b.position[1] - centre[1]);
                da.total_cmp(&db)
            })
            .map(|j| j.joint)
    };
    let diaphragm_active = active[0] && active[1] && active[5];
    if st.diaphragm.is_some() && diaphragm_active {
        if let Some(j) = nearest() {
            acc.entry(j).or_default()[5] += mz;
            return true;
        }
    }
    let polar: f64 = st
        .joints
        .iter()
        .zip(&weights)
        .map(|(j, w)| w * ((j.position[0] - centre[0]).powi(2) + (j.position[1] - centre[1]).powi(2)))
        .sum();
    let size = st.extent[0].max(st.extent[1]).max(1e-9);
    if active[0] && active[1] && polar > 1e-9 * total * size * size {
        for (j, w) in st.joints.iter().zip(&weights) {
            let (rx, ry) = (j.position[0] - centre[0], j.position[1] - centre[1]);
            let e = acc.entry(j.joint).or_default();
            e[0] += -mz * w * ry / polar;
            e[1] += mz * w * rx / polar;
        }
        return true;
    }
    if active[5] {
        if let Some(j) = nearest() {
            acc.entry(j).or_default()[5] += mz;
            return true;
        }
    }
    false
}

/// Joint loads of one pattern slot.
pub fn slot_loads(model: &Model, outcome: &SeismicOutcome, slot: PatternSlot, notes: &mut Vec<String>) -> BTreeMap<JointId, [f64; 6]> {
    let mut acc: BTreeMap<JointId, [f64; 6]> = BTreeMap::new();
    let (d, lateral, sign) = match slot {
        PatternSlot::Lateral { direction, sign } => (direction, true, f64::from(sign)),
        PatternSlot::Torsion { direction } => (direction, false, 1.0),
    };
    let Some(result) = outcome.directions.iter().find(|r| r.direction == d) else { return acc };
    let i = d.index();
    for f in &result.forces {
        let st = &outcome.storeys.storeys[f.storey];
        if lateral && st.mass[i] > 0.0 {
            for j in &st.joints {
                if j.mass[i] > 0.0 {
                    acc.entry(j.joint).or_default()[i] += f.force * j.mass[i] / st.mass[i];
                }
            }
        }
        if lateral && f.moment != 0.0 && !add_moment(model, st, f.moment, &mut acc) {
            notes.push(format!("Storey {}: the storey moment could not be applied (no rotation or plan spread).", st.name));
        }
        if sign != 0.0 && !add_moment(model, st, torsion_moment(d, f.torsion, sign), &mut acc) {
            notes.push(format!("Storey {}: accidental torsion could not be applied (no rotation or plan spread).", st.name));
        }
    }
    acc.retain(|_, v| v.iter().any(|x| *x != 0.0));
    acc
}

/// Writes the outcome into the model as generated patterns (and cases) and
/// stores the definition in [`Model::seismic`].
pub fn apply(model: &mut Model, def: &SeismicLoads, outcome: &SeismicOutcome) -> Applied {
    let mut out = Applied::default();
    let directions: Vec<Direction> = outcome.directions.iter().map(|r| r.direction).collect();
    let previous = model.seismic.clone();
    let old_patterns: Vec<PatternId> =
        previous.as_ref().map(|s| s.patterns.iter().copied().filter(|&p| model.patterns.contains(p)).collect()).unwrap_or_default();
    let old_cases: Vec<CaseId> = previous.as_ref().map(|s| s.cases.iter().copied().filter(|&c| model.cases.contains(c)).collect()).unwrap_or_default();

    // The same layout as before: generated items are matched by position
    // too, so renamed ones (or ones that got a unique suffix) are reused.
    let same_layout = previous.as_ref().is_some_and(|p| {
        p.torsion == def.torsion
            && p.prefix == def.prefix
            && p.directions == def.directions
            && p.create_cases == def.create_cases
            && p.orthogonal == def.orthogonal
            && p.spectrum_torsion == def.spectrum_torsion
    });
    let slots = pattern_slots(def, &directions);
    let positional = |old: &[PatternId], k: usize| if same_layout && old.len() == slots.len() { old.get(k).copied() } else { None };

    // Patterns: reuse generated ones by name (or position), create the others.
    let mut by_name: BTreeMap<String, PatternId> = BTreeMap::new();
    let mut loads: Vec<(PatternId, BTreeMap<JointId, [f64; 6]>)> = Vec::new();
    for (k, (name, slot)) in slots.iter().cloned().enumerate() {
        let reuse = old_patterns.iter().copied().find(|&p| model.patterns[p].name == name).or_else(|| positional(&old_patterns, k));
        let id = match reuse.filter(|p| !out.patterns.contains(p)) {
            Some(id) => {
                let p = &mut model.patterns[id];
                p.kind = PatternType::Quake;
                p.self_weight = 0.0;
                p.notional = None;
                id
            }
            None => {
                out.new_patterns += 1;
                let unique = model.patterns.unique_name(&name);
                model.patterns.insert(LoadPattern { name: unique, kind: PatternType::Quake, self_weight: 0.0, notional: None, action: None })
            }
        };
        by_name.insert(name, id);
        loads.push((id, slot_loads(model, outcome, slot, &mut out.notes)));
        out.patterns.push(id);
    }
    for &p in &old_patterns {
        if !out.patterns.contains(&p) {
            model.delete_pattern(p);
            out.removed_patterns += 1;
        }
    }
    // Joint loads: replace everything the generated patterns had.
    let ids: Vec<PatternId> = out.patterns.clone();
    model.joint_loads.retain(|l| !ids.contains(&l.pattern));
    model.frame_loads.retain(|l| !ids.contains(&l.pattern));
    model.area_loads.retain(|l| !ids.contains(&l.pattern));
    model.joint_displacements.retain(|l| !ids.contains(&l.pattern));
    for (pattern, acc) in loads {
        for (joint, values) in acc {
            model.joint_loads.push(JointLoad::new(pattern, joint, values));
            out.joint_loads += 1;
        }
    }

    // Cases.
    let use_pdelta = model.options.p_delta.is_some();
    if def.create_cases {
        let slots = case_slots(def, &directions);
        let n_slots = slots.len();
        for (k, CaseSlot { name, loads: items, .. }) in slots.into_iter().enumerate() {
            let loads: Vec<PatternFactor> =
                items.iter().filter_map(|(p, f)| by_name.get(p).map(|&pattern| PatternFactor { pattern, factor: *f })).collect();
            let kind = LoadCaseKind::LinearStatic { loads, use_pdelta };
            let positional = if same_layout && old_cases.len() == n_slots { old_cases.get(k).copied() } else { None };
            let reuse = old_cases.iter().copied().find(|&c| model.cases[c].name == name).or(positional);
            let id = match reuse.filter(|c| !out.cases.contains(c)) {
                Some(id) => {
                    model.cases[id].kind = kind;
                    id
                }
                None => {
                    out.new_cases += 1;
                    let unique = model.cases.unique_name(&name);
                    model.cases.insert(LoadCase::new(unique, kind))
                }
            };
            out.cases.push(id);
        }
    }
    for &c in &old_cases {
        if !out.cases.contains(&c) && model.cases.contains(c) {
            model.delete_case(c);
            out.removed_cases += 1;
        }
    }
    out.notes.dedup();
    // Base shear and torsion pattern per direction, for response spectrum
    // cases scaled to V (ASCE 7-22 12.9.1.4) or adding the accidental torsion.
    let generated = outcome
        .directions
        .iter()
        .map(|r| GeneratedDirection {
            direction: r.direction.index(),
            base_shear: r.base_shear,
            weight: r.weight,
            governing: r.governing.to_string(),
            minimum: r.minimum,
            torsion: slots
                .iter()
                .position(|(_, s)| *s == PatternSlot::Torsion { direction: r.direction })
                .map(|k| out.patterns[k]),
        })
        .collect();
    let mut stored = SeismicLoads { patterns: out.patterns.clone(), cases: out.cases.clone(), generated, ..def.clone() };
    if let keystone_core::seismic::SeismicCode::Asce7_22(p) = &mut stored.code {
        // The Ax the loads were made with (12.8.4.3); empty for Ax = 1.
        p.ax = if p.amplify_torsion { outcome.ax.clone() } else { Vec::new() };
    }
    model.seismic = Some(stored);
    out
}

/// Deletes the generated patterns and cases and the definition. Returns the
/// numbers of patterns and cases removed.
pub fn remove(model: &mut Model) -> (usize, usize) {
    let Some(def) = model.seismic.take() else { return (0, 0) };
    let mut n = (0, 0);
    for c in def.cases {
        if model.cases.contains(c) {
            model.delete_case(c);
            n.1 += 1;
        }
    }
    for p in def.patterns {
        if model.patterns.contains(p) {
            model.delete_pattern(p);
            n.0 += 1;
        }
    }
    n
}
