//! Writing the earth and water pressures into the model: one pattern per
//! kind of pressure with the area loads, and optional linear static cases.
//!
//! Generated patterns and cases are recorded in [`Model::earth`]; running
//! the generator again finds them by name (the new name, or the name the
//! kind had before) and replaces their loads, so their ids, and the
//! combinations that use the cases, stay. All loads of a generated pattern
//! belong to the generator: they are replaced as a whole.

use super::EarthOutcome;
use keystone_core::earth::{EarthPressureLoads, PressureKind};
use keystone_core::{ActionCategory, AreaLoad, CaseId, ImposedCategory, LoadCase, LoadCaseKind, LoadPattern, Model, PatternFactor, PatternId, PatternType};

/// What [`apply`] did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Applied {
    pub patterns: Vec<PatternId>,
    pub cases: Vec<CaseId>,
    pub new_patterns: usize,
    pub new_cases: usize,
    pub removed_patterns: usize,
    pub removed_cases: usize,
    pub area_loads: usize,
}

/// The pattern type that goes with an action category (the category itself
/// is stored on the pattern).
pub fn pattern_type(category: ActionCategory) -> PatternType {
    match category {
        ActionCategory::Live | ActionCategory::Imposed(_) if category != ActionCategory::Imposed(ImposedCategory::H) => PatternType::Live,
        ActionCategory::RoofLive | ActionCategory::Imposed(_) => PatternType::RoofLive,
        ActionCategory::Snow(_) => PatternType::Snow,
        ActionCategory::Wind => PatternType::Wind,
        ActionCategory::Seismic => PatternType::Quake,
        ActionCategory::Temperature => PatternType::Temperature,
        _ => PatternType::Other,
    }
}

/// Writes the outcome into the model as generated patterns (and cases) and
/// stores the definition in [`Model::earth`].
pub fn apply(model: &mut Model, def: &EarthPressureLoads, outcome: &EarthOutcome) -> Applied {
    let mut out = Applied::default();
    let previous = model.earth.clone();
    let old_patterns: Vec<PatternId> =
        previous.as_ref().map(|s| s.patterns.iter().copied().filter(|&p| model.patterns.contains(p)).collect()).unwrap_or_default();
    let old_cases: Vec<CaseId> = previous.as_ref().map(|s| s.cases.iter().copied().filter(|&c| model.cases.contains(c)).collect()).unwrap_or_default();
    // The name a kind had in the previous definition.
    let old_name = |k: PressureKind| previous.as_ref().map(|p| p.spec(k).name.trim().to_string());

    let mut ids: Vec<PatternId> = Vec::new();
    for p in &outcome.patterns {
        let category = def.spec(p.kind).category;
        let kind = pattern_type(category);
        let reuse = old_patterns
            .iter()
            .copied()
            .find(|&id| model.patterns[id].name == p.name)
            .or_else(|| old_name(p.kind).and_then(|n| old_patterns.iter().copied().find(|&id| model.patterns[id].name == n)));
        let id = match reuse.filter(|id| !ids.contains(id)) {
            Some(id) => {
                let free = model.patterns.find(&p.name).is_none_or(|other| other == id);
                let pat = &mut model.patterns[id];
                if free {
                    pat.name = p.name.clone();
                }
                pat.kind = kind;
                pat.self_weight = 0.0;
                pat.notional = None;
                pat.action = Some(category);
                id
            }
            None => {
                out.new_patterns += 1;
                let unique = model.patterns.unique_name(&p.name);
                model.patterns.insert(LoadPattern { name: unique, kind, self_weight: 0.0, notional: None, action: Some(category) })
            }
        };
        ids.push(id);
    }
    for &p in &old_patterns {
        if !ids.contains(&p) {
            model.delete_pattern(p);
            out.removed_patterns += 1;
        }
    }
    // The generated patterns' loads are replaced as a whole.
    model.joint_loads.retain(|l| !ids.contains(&l.pattern));
    model.frame_loads.retain(|l| !ids.contains(&l.pattern));
    model.area_loads.retain(|l| !ids.contains(&l.pattern));
    model.free_loads.retain(|l| !ids.contains(&l.pattern));
    model.joint_displacements.retain(|l| !ids.contains(&l.pattern));
    for (&pattern, p) in ids.iter().zip(&outcome.patterns) {
        for (area, kind) in &p.loads {
            model.area_loads.push(AreaLoad::new(pattern, *area, kind.clone()));
            out.area_loads += 1;
        }
    }
    out.patterns = ids;

    let use_pdelta = model.options.p_delta.is_some();
    if def.create_cases {
        for (&pattern, p) in out.patterns.clone().iter().zip(&outcome.patterns) {
            let name = model.patterns[pattern].name.clone();
            let kind = LoadCaseKind::LinearStatic { loads: vec![PatternFactor { pattern, factor: 1.0 }], use_pdelta };
            // The case that ran this pattern before, else one of its name.
            let reuse = old_cases
                .iter()
                .copied()
                .find(|&c| matches!(&model.cases[c].kind, LoadCaseKind::LinearStatic { loads, .. } if loads.len() == 1 && loads[0].pattern == pattern))
                .or_else(|| old_cases.iter().copied().find(|&c| model.cases[c].name == name));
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
            model.cases[id].description = p.kind.label().to_string();
            out.cases.push(id);
        }
    }
    for &c in &old_cases {
        if !out.cases.contains(&c) && model.cases.contains(c) {
            model.delete_case(c);
            out.removed_cases += 1;
        }
    }
    model.earth = Some(EarthPressureLoads { patterns: out.patterns.clone(), cases: out.cases.clone(), ..def.clone() });
    out
}

/// Deletes the generated patterns and cases (and their loads) and the
/// definition. Returns the numbers of patterns and cases removed.
pub fn remove(model: &mut Model) -> (usize, usize) {
    let Some(def) = model.earth.take() else { return (0, 0) };
    let mut n = (0, 0);
    for c in def.cases {
        if model.cases.contains(c) {
            model.delete_case(c);
            n.1 += 1;
        }
    }
    for &p in &def.patterns {
        if model.patterns.contains(p) {
            model.delete_pattern(p);
            n.0 += 1;
        }
    }
    model.joint_loads.retain(|l| !def.patterns.contains(&l.pattern));
    model.frame_loads.retain(|l| !def.patterns.contains(&l.pattern));
    model.area_loads.retain(|l| !def.patterns.contains(&l.pattern));
    model.free_loads.retain(|l| !def.patterns.contains(&l.pattern));
    n
}
