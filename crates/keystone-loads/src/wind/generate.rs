//! Writing the wind storey forces into the model: one Wind pattern per load
//! case of the code (Figure 27.3-8 cases, Figure 7.1 torsion, minimum load), joint loads at
//! the storey joints, and optional linear static cases.
//!
//! A storey force is shared equally between the storey's joints; a joint
//! moment (rigid diaphragm) or a couple of joint forces (no net force) moves
//! its resultant to the middle of the loaded face and adds the torsional
//! moment of the eccentric cases, so the resultant of every storey load is
//! exactly the code's force at the code's position.
//!
//! Generated patterns and cases are recorded in [`Model::wind`]; running the
//! generator again finds them by name (or position) and replaces their
//! loads, so their ids, and the combinations that use the cases, stay.

use super::WindOutcome;
use super::common::{ForceSet, WindPattern, WindStorey};
use keystone_core::wind::WindLoads;
use keystone_core::{AreaLoad, CaseId, FrameLoad, JointId, JointLoad, LoadAreaLoad, LoadCase, LoadCaseKind, LoadDirection, LoadPattern, Model, PatternFactor, PatternId, PatternType};
use std::collections::BTreeMap;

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
    /// Roof pressure loads written on areas, floor load areas and frames.
    pub roof_loads: usize,
    pub notes: Vec<String>,
}

/// Resultant of one storey's load in a pattern: forces [Fx, Fy] at the
/// middle of the faces and the torsional moment Mt (N, N·m).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StoreyLoad {
    pub force: [f64; 2],
    pub torsion: f64,
}

/// The storey loads of a pattern, bottom-up.
pub fn storey_loads(outcome: &WindOutcome, pattern: &WindPattern) -> Vec<StoreyLoad> {
    let mut out = vec![StoreyLoad::default(); outcome.storeys.storeys.len()];
    for &(d, factor) in &pattern.forces {
        let Some(r) = outcome.direction(d) else { continue };
        for f in &r.forces {
            let v = match pattern.set {
                ForceSet::Design => f.force,
                ForceSet::Minimum => f.minimum,
                ForceSet::Torsional | ForceSet::EnvelopeTorsional => f.torsional_force,
            };
            out[f.storey].force[d.index()] += factor * v;
        }
    }
    for &(d, factor) in &pattern.torsion {
        let Some(r) = outcome.direction(d) else { continue };
        for f in &r.forces {
            out[f.storey].torsion += factor * if pattern.set == ForceSet::EnvelopeTorsional { f.envelope_torsion } else { f.torsion };
        }
    }
    out
}

/// Adds the moment `mz` about the vertical axis to the storey's joints;
/// false when it cannot be applied (no rotation or plan spread available).
fn add_moment(model: &Model, st: &WindStorey, mz: f64, acc: &mut BTreeMap<JointId, [f64; 6]>) -> bool {
    if mz.abs() < 1e-9 {
        return true;
    }
    let active = model.options.active_dofs;
    let n = st.joints.len() as f64;
    let c: [f64; 2] = std::array::from_fn(|k| st.joints.iter().map(|j| j.1[k]).sum::<f64>() / n);
    let nearest = || {
        st.joints
            .iter()
            .min_by(|a, b| (a.1[0] - c[0]).hypot(a.1[1] - c[1]).total_cmp(&(b.1[0] - c[0]).hypot(b.1[1] - c[1])))
            .map(|j| j.0)
    };
    if st.diaphragm.is_some() && active[0] && active[1] && active[5] {
        if let Some(j) = nearest() {
            acc.entry(j).or_default()[5] += mz;
            return true;
        }
    }
    let polar: f64 = st.joints.iter().map(|j| (j.1[0] - c[0]).powi(2) + (j.1[1] - c[1]).powi(2)).sum();
    let size = (st.hi[0] - st.lo[0]).max(st.hi[1] - st.lo[1]).max(1e-9);
    if active[0] && active[1] && polar > 1e-9 * n * size * size {
        for j in &st.joints {
            let (rx, ry) = (j.1[0] - c[0], j.1[1] - c[1]);
            let e = acc.entry(j.0).or_default();
            e[0] += -mz * ry / polar;
            e[1] += mz * rx / polar;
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

/// Joint loads of one pattern.
pub fn pattern_loads(model: &Model, outcome: &WindOutcome, pattern: &WindPattern, notes: &mut Vec<String>) -> BTreeMap<JointId, [f64; 6]> {
    let mut acc: BTreeMap<JointId, [f64; 6]> = BTreeMap::new();
    let active = model.options.active_dofs;
    for (st, load) in outcome.storeys.storeys.iter().zip(storey_loads(outcome, pattern)) {
        let n = st.joints.len() as f64;
        let c: [f64; 2] = std::array::from_fn(|k| st.joints.iter().map(|j| j.1[k]).sum::<f64>() / n);
        for (i, &f) in load.force.iter().enumerate() {
            if f != 0.0 && active[i] {
                for j in &st.joints {
                    acc.entry(j.0).or_default()[i] += f / n;
                }
            }
        }
        // Equal shares act at the joints' centroid c; the code's resultant
        // acts at the middle of the faces (st.centre), plus the torsion.
        let [fx, fy] = load.force;
        let mz = (st.centre[0] - c[0]) * fy - (st.centre[1] - c[1]) * fx + load.torsion;
        if !add_moment(model, st, mz, &mut acc) {
            notes.push(format!("Storey {}: the torsional moment could not be applied (no rotation or plan spread).", st.name));
        }
    }
    acc.retain(|_, v| v.iter().any(|x| *x != 0.0));
    acc
}

/// Writes the outcome into the model as generated Wind patterns (and cases)
/// and stores the definition in [`Model::wind`].
pub fn apply(model: &mut Model, def: &WindLoads, outcome: &WindOutcome) -> Applied {
    let mut out = Applied::default();
    let previous = model.wind.clone();
    let old_patterns: Vec<PatternId> =
        previous.as_ref().map(|s| s.patterns.iter().copied().filter(|&p| model.patterns.contains(p)).collect()).unwrap_or_default();
    let old_cases: Vec<CaseId> = previous.as_ref().map(|s| s.cases.iter().copied().filter(|&c| model.cases.contains(c)).collect()).unwrap_or_default();
    let names: Vec<String> = outcome.patterns.iter().map(|p| format!("{}{}", def.prefix, p.suffix)).collect();
    // With the same layout as before, generated items are matched by
    // position too, so renamed ones are reused.
    let same_layout = previous.as_ref().is_some_and(|p| {
        std::mem::discriminant(&p.code) == std::mem::discriminant(&def.code) && p.prefix == def.prefix && p.directions == def.directions && p.create_cases == def.create_cases && p.roofs.is_empty() == def.roofs.is_empty()
    }) && old_patterns.len() == names.len();

    let mut ids = Vec::new();
    let mut loads = Vec::new();
    for (k, (name, pattern)) in names.iter().zip(&outcome.patterns).enumerate() {
        let reuse = old_patterns.iter().copied().find(|&p| &model.patterns[p].name == name).or_else(|| same_layout.then(|| old_patterns[k]));
        let id = match reuse.filter(|p| !ids.contains(p)) {
            Some(id) => {
                let p = &mut model.patterns[id];
                p.kind = PatternType::Wind;
                p.self_weight = 0.0;
                p.notional = None;
                id
            }
            None => {
                out.new_patterns += 1;
                let unique = model.patterns.unique_name(name);
                model.patterns.insert(LoadPattern { name: unique, kind: PatternType::Wind, self_weight: 0.0, notional: None, action: None })
            }
        };
        ids.push(id);
        loads.push((id, pattern_loads(model, outcome, pattern, &mut out.notes)));
    }
    for &p in &old_patterns {
        if !ids.contains(&p) {
            model.delete_pattern(p);
            out.removed_patterns += 1;
        }
    }
    model.joint_loads.retain(|l| !ids.contains(&l.pattern));
    model.frame_loads.retain(|l| !ids.contains(&l.pattern));
    model.area_loads.retain(|l| !ids.contains(&l.pattern));
    model.joint_displacements.retain(|l| !ids.contains(&l.pattern));
    let had_load_areas = model.load_areas.values().any(|a| a.loads.iter().any(|l| ids.contains(&l.pattern)));
    for (_, la) in model.load_areas.iter_mut() {
        la.loads.retain(|l| !ids.contains(&l.pattern));
    }
    for (pattern, acc) in loads {
        for (joint, values) in acc {
            model.joint_loads.push(JointLoad::new(pattern, joint, values));
            out.joint_loads += 1;
        }
    }
    // Roof pressures: normal to the surfaces, per true area or length.
    for (&pattern, roof) in ids.iter().zip(&outcome.roof_loads) {
        for (area, kind) in &roof.areas {
            model.area_loads.push(AreaLoad::new(pattern, *area, kind.clone()));
            out.roof_loads += 1;
        }
        for &(la, value) in &roof.load_areas {
            if let Some(a) = model.load_areas.get_mut(la) {
                a.loads.push(LoadAreaLoad { pattern, value, direction: LoadDirection::Local3, projected: false });
                out.roof_loads += 1;
            }
        }
        for &(la, direction, value) in &roof.load_areas_global {
            if let Some(a) = model.load_areas.get_mut(la) {
                a.loads.push(LoadAreaLoad { pattern, value, direction, projected: false });
                out.roof_loads += 1;
            }
        }
        for (frame, kind) in &roof.frames {
            model.frame_loads.push(FrameLoad::new(pattern, *frame, kind.clone()));
            out.roof_loads += 1;
        }
    }
    if had_load_areas || outcome.roof_loads.iter().any(|r| !r.load_areas.is_empty() || !r.load_areas_global.is_empty()) {
        let (generation, _) = crate::area_to_frame::update(model);
        out.notes.extend(generation.messages().into_iter().filter(|m| m.severity == keystone_core::message::Severity::Error).map(|m| m.to_string()));
    }
    out.patterns = ids;

    let use_pdelta = model.options.p_delta.is_some();
    if def.create_cases {
        let same_cases = same_layout && old_cases.len() == names.len();
        for (k, (name, &pattern)) in names.iter().zip(&out.patterns).enumerate() {
            let kind = LoadCaseKind::LinearStatic { loads: vec![PatternFactor { pattern, factor: 1.0 }], use_pdelta };
            let reuse = old_cases.iter().copied().find(|&c| &model.cases[c].name == name).or_else(|| same_cases.then(|| old_cases[k]));
            let id = match reuse.filter(|c| !out.cases.contains(c)) {
                Some(id) => {
                    model.cases[id].kind = kind;
                    id
                }
                None => {
                    out.new_cases += 1;
                    let unique = model.cases.unique_name(name);
                    model.cases.insert(LoadCase::new(unique, kind))
                }
            };
            if outcome.patterns[k].roof.is_some() {
                model.cases[id].description = outcome.patterns[k].case.clone();
            }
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
    model.wind = Some(WindLoads { patterns: out.patterns.clone(), cases: out.cases.clone(), ..def.clone() });
    out
}

/// Deletes the generated patterns and cases and the definition. Returns the
/// numbers of patterns and cases removed.
pub fn remove(model: &mut Model) -> (usize, usize) {
    let Some(def) = model.wind.take() else { return (0, 0) };
    let mut n = (0, 0);
    for c in def.cases {
        if model.cases.contains(c) {
            model.delete_case(c);
            n.1 += 1;
        }
    }
    let had_load_areas = model.load_areas.values().any(|a| a.loads.iter().any(|l| def.patterns.contains(&l.pattern)));
    for &p in &def.patterns {
        if model.patterns.contains(p) {
            model.delete_pattern(p);
            n.0 += 1;
        }
    }
    model.joint_loads.retain(|l| !def.patterns.contains(&l.pattern));
    model.frame_loads.retain(|l| !def.patterns.contains(&l.pattern));
    model.area_loads.retain(|l| !def.patterns.contains(&l.pattern));
    if had_load_areas {
        for (_, la) in model.load_areas.iter_mut() {
            la.loads.retain(|l| !def.patterns.contains(&l.pattern));
        }
        crate::area_to_frame::update(model);
    }
    n
}
