//! Writing the snow loads into the model: one Snow pattern per load
//! arrangement with projected area, load area, frame and free loads, and
//! optional linear static cases.
//!
//! Generated patterns and cases are recorded in [`Model::snow`]; running the
//! generator again finds them by name (or position) and replaces their
//! loads, so their ids, and the combinations that use the cases, stay. All
//! loads of a generated pattern belong to the generator: they are replaced
//! as a whole. Floor load areas that got loads are distributed to their
//! beams at once (and again before every analysis when stale).

use super::SnowOutcome;
use keystone_core::snow::{SnowCode, SnowLoads};
use keystone_core::{
    ActionCategory, AreaLoad, CaseId, FrameLoad, FreeLoad, LoadAreaLoad, LoadCase, LoadCaseKind, LoadDirection, LoadPattern, Model, PatternFactor, PatternId,
    PatternType,
};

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
    pub load_area_loads: usize,
    pub frame_loads: usize,
    /// Free rectangular loads (where the load changes inside an area).
    pub free_loads: usize,
    pub notes: Vec<String>,
}

/// The action category of the generated patterns: EN 1990 snow by site;
/// ASCE 7 snow S (the pattern type's default).
fn category(def: &SnowLoads) -> Option<ActionCategory> {
    match &def.code {
        SnowCode::En1991_1_3(p) => Some(ActionCategory::Snow(p.site())),
        SnowCode::Asce7_22(_) => None,
    }
}

/// Writes the outcome into the model as generated Snow patterns (and cases)
/// and stores the definition in [`Model::snow`].
pub fn apply(model: &mut Model, def: &SnowLoads, outcome: &SnowOutcome) -> Applied {
    let mut out = Applied::default();
    let previous = model.snow.clone();
    let old_patterns: Vec<PatternId> =
        previous.as_ref().map(|s| s.patterns.iter().copied().filter(|&p| model.patterns.contains(p)).collect()).unwrap_or_default();
    let old_cases: Vec<CaseId> = previous.as_ref().map(|s| s.cases.iter().copied().filter(|&c| model.cases.contains(c)).collect()).unwrap_or_default();
    let names: Vec<String> = outcome.patterns.iter().map(|p| format!("{}{}", def.prefix, p.suffix)).collect();
    let same_layout = previous.as_ref().is_some_and(|p| {
        std::mem::discriminant(&p.code) == std::mem::discriminant(&def.code) && p.prefix == def.prefix && p.create_cases == def.create_cases
    }) && old_patterns.len() == names.len();
    let action = category(def);

    let mut ids = Vec::new();
    for (k, name) in names.iter().enumerate() {
        let reuse = old_patterns.iter().copied().find(|&p| &model.patterns[p].name == name).or_else(|| same_layout.then(|| old_patterns[k]));
        let id = match reuse.filter(|p| !ids.contains(p)) {
            Some(id) => {
                let p = &mut model.patterns[id];
                p.kind = PatternType::Snow;
                p.self_weight = 0.0;
                p.notional = None;
                p.action = action;
                id
            }
            None => {
                out.new_patterns += 1;
                let unique = model.patterns.unique_name(name);
                model.patterns.insert(LoadPattern { name: unique, kind: PatternType::Snow, self_weight: 0.0, notional: None, action })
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
    for (_, la) in model.load_areas.iter_mut() {
        la.loads.retain(|l| !ids.contains(&l.pattern));
    }
    for (&pattern, loads) in ids.iter().zip(&outcome.loads) {
        for (area, kind) in &loads.areas {
            model.area_loads.push(AreaLoad { projected: true, ..AreaLoad::new(pattern, *area, kind.clone()) });
            out.area_loads += 1;
        }
        for &(la, value) in &loads.load_areas {
            if let Some(a) = model.load_areas.get_mut(la) {
                a.loads.push(LoadAreaLoad { projected: true, ..LoadAreaLoad::uniform(pattern, value, LoadDirection::Gravity) });
                out.load_area_loads += 1;
            }
        }
        for (frame, kind) in &loads.frames {
            model.frame_loads.push(FrameLoad { projected: true, ..FrameLoad::new(pattern, *frame, kind.clone()) });
            out.frame_loads += 1;
        }
        for l in &loads.free {
            model.free_loads.push(FreeLoad { pattern, ..l.clone() });
            out.free_loads += 1;
        }
    }
    out.patterns = ids;
    if !model.load_areas.is_empty() {
        let (generation, _) = crate::area_to_frame::update(model);
        out.notes.extend(generation.messages().into_iter().filter(|m| m.severity == keystone_core::message::Severity::Error).map(|m| m.to_string()));
    }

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
            model.cases[id].description = outcome.patterns[k].title.clone();
            out.cases.push(id);
        }
    }
    for &c in &old_cases {
        if !out.cases.contains(&c) && model.cases.contains(c) {
            model.delete_case(c);
            out.removed_cases += 1;
        }
    }
    out.notes.extend(outcome.notes.iter().cloned());
    out.notes.dedup();
    model.snow = Some(SnowLoads { patterns: out.patterns.clone(), cases: out.cases.clone(), ..def.clone() });
    out
}

/// Deletes the generated patterns and cases (and their loads, also on load
/// areas) and the definition. Returns the numbers of patterns and cases removed.
pub fn remove(model: &mut Model) -> (usize, usize) {
    let Some(def) = model.snow.take() else { return (0, 0) };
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
    model.free_loads.retain(|l| !def.patterns.contains(&l.pattern));
    if had_load_areas {
        crate::area_to_frame::update(model);
    }
    n
}
