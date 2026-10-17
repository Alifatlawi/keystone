//! The combination wizard on a model: how each load case enters by default,
//! the saved settings ([`CombinationSettings`]), generating from them and
//! adding, replacing and regenerating the combinations in the model.

use super::*;
use crate::notional;
use keystone_core::{CaseId, ComboId, ComboType, LoadCase, LoadCaseKind, Model, PatternId, ResultSource};
use std::collections::BTreeMap;

/// Converts a category to the nearest one of `code` (live / roof live versus imposed A..H).
pub fn convert_category(code: CombinationCode, c: ActionCategory) -> ActionCategory {
    match (code, c) {
        (CombinationCode::En1990, ActionCategory::Live) => ActionCategory::Imposed(ImposedCategory::B),
        (CombinationCode::En1990, ActionCategory::RoofLive) => ActionCategory::Imposed(ImposedCategory::H),
        (CombinationCode::Asce7, ActionCategory::Imposed(ImposedCategory::H)) => ActionCategory::RoofLive,
        (CombinationCode::Asce7, ActionCategory::Imposed(_)) => ActionCategory::Live,
        (CombinationCode::Asce7, ActionCategory::Snow(_)) => ActionCategory::Snow(SnowSite::Low),
        _ => c,
    }
}

/// The pattern a static case applies when it applies exactly one (with a
/// non-zero factor): its category is the case's.
pub fn single_pattern(case: &LoadCase) -> Option<PatternId> {
    match &case.kind {
        LoadCaseKind::LinearStatic { loads, .. } => {
            let mut it = loads.iter().filter(|l| l.factor != 0.0);
            let first = it.next()?;
            it.all(|l| l.pattern == first.pattern).then_some(first.pattern)
        }
        _ => None,
    }
}

/// The category a case has from its pattern (or its kind), before any
/// conversion to a code. `None` for a modal case.
pub fn case_category(model: &Model, id: CaseId) -> Option<ActionCategory> {
    let case = model.cases.get(id)?;
    Some(match &case.kind {
        LoadCaseKind::LinearStatic { loads, .. } => {
            let pattern = loads.iter().find(|l| l.factor != 0.0).and_then(|l| model.patterns.get(l.pattern));
            // A notional pattern is linked to the case of its gravity pattern.
            if let Some(n) = pattern.and_then(|p| p.notional) {
                if let Some(gravity) = notional::case_of_pattern(model, n.gravity) {
                    return Some(ActionCategory::Notional { gravity: ResultSource::Case(gravity), direction: n.direction });
                }
            }
            pattern.map_or(ActionCategory::Other, |p| p.category())
        }
        LoadCaseKind::ResponseSpectrum { .. } | LoadCaseKind::LinearTimeHistory { .. } => ActionCategory::Seismic,
        LoadCaseKind::Modal { .. } => return None,
    })
}

/// The horizontal direction of a seismic case: a response spectrum or time
/// history case loaded in one horizontal direction only, a case the seismic
/// load generator made, or a static case whose joint loads act in X only or
/// in Y only.
pub fn seismic_direction(model: &Model, id: CaseId) -> Option<PlanDirection> {
    let from_index = |d: usize| match d {
        0 => Some(PlanDirection::X),
        1 => Some(PlanDirection::Y),
        _ => None,
    };
    let one = |dirs: Vec<usize>| -> Option<PlanDirection> {
        let first = *dirs.first()?;
        dirs.iter().all(|&d| d == first).then(|| from_index(first)).flatten()
    };
    let case = model.cases.get(id)?;
    match &case.kind {
        LoadCaseKind::ResponseSpectrum { loads, .. } => one(loads.iter().filter(|l| l.scale != 0.0).map(|l| l.direction).collect()),
        LoadCaseKind::LinearTimeHistory { loads, .. } => one(loads.iter().filter_map(|l| match l.source {
            keystone_core::TimeHistorySource::GroundAcceleration { direction } => Some(direction),
            keystone_core::TimeHistorySource::Pattern(_) => None,
        }).collect()),
        LoadCaseKind::LinearStatic { loads, .. } => {
            let mut f = [0.0f64; 2];
            for pf in loads {
                for jl in model.joint_loads.iter().filter(|j| j.pattern == pf.pattern) {
                    // Loads in joint local axes count by their global components.
                    let v = model.joints.get(jl.joint).map_or(jl.values, |j| jl.global_values(j));
                    f[0] += (pf.factor * v[0]).abs();
                    f[1] += (pf.factor * v[1]).abs();
                }
            }
            let total = f[0] + f[1];
            if total == 0.0 {
                None
            } else if f[1] <= 1e-9 * total {
                Some(PlanDirection::X)
            } else if f[0] <= 1e-9 * total {
                Some(PlanDirection::Y)
            } else {
                None
            }
        }
        LoadCaseKind::Modal { .. } => None,
    }
}

/// How a case enters when the wizard has no entry for it.
pub fn default_case_action(model: &Model, code: CombinationCode, id: CaseId) -> Option<CaseAction> {
    let category = convert_category(code, case_category(model, id)?);
    let spectral = matches!(model.cases[id].kind, LoadCaseKind::ResponseSpectrum { .. });
    Some(CaseAction {
        case: id,
        category,
        // Spectral results are unsigned envelopes: one sign is enough; wind
        // cases with roof pressures must not be reversed.
        both_signs: category.default_both_signs() && !spectral && !crate::wind::one_sign_case(model, id),
        include: true,
        group: snow_group(model, id),
        direction: (category == ActionCategory::Seismic).then(|| seismic_direction(model, id)).flatten(),
    })
}

/// The action group of a generated snow case: the load arrangements
/// (undrifted, drifted, balanced, unbalanced, minimum) are alternatives,
/// so they form one group of alternatives when there are several.
pub fn snow_group(model: &Model, id: CaseId) -> Option<String> {
    let s = model.snow.as_ref()?;
    (s.cases.len() > 1 && s.cases.contains(&id)).then(|| crate::snow::SNOW_GROUP.to_string())
}

/// How the cases of a group act when the settings do not say: the
/// generated snow arrangements are alternatives, other groups act together.
pub fn default_relation(name: &str) -> ActionRelation {
    if name == crate::snow::SNOW_GROUP { ActionRelation::Alternatives } else { ActionRelation::Together }
}

/// One entry per combinable case, in case order: the saved entry where there
/// is one, the default otherwise. A static case that applies one pattern
/// always takes the pattern's category (converted to the code).
pub fn case_actions(model: &Model, settings: &CombinationSettings) -> Vec<CaseAction> {
    model
        .cases
        .iter()
        .filter(|(_, c)| c.is_combinable())
        .filter_map(|(id, case)| {
            let mut a = match settings.action(id) {
                Some(a) => a.clone(),
                None => default_case_action(model, settings.code, id)?,
            };
            if single_pattern(case).is_some() {
                if let Some(c) = case_category(model, id) {
                    a.category = convert_category(settings.code, c);
                }
            } else {
                a.category = convert_category(settings.code, a.category);
            }
            if a.both_signs && crate::wind::one_sign_case(model, id) {
                // Suction on a roof stays suction when the wind turns round.
                a.both_signs = false;
            }
            Some(a)
        })
        .collect()
}

/// The actions the generators get for the included cases.
pub fn actions_of(model: &Model, settings: &CombinationSettings, entries: &[CaseAction]) -> Vec<Action> {
    entries
        .iter()
        .filter(|a| a.include && model.cases.contains(a.case))
        .map(|a| Action {
            name: model.cases.name_of(a.case).to_string(),
            source: ResultSource::Case(a.case),
            category: a.category,
            both_signs: a.both_signs,
            group: a.group.as_ref().map(|g| (g.clone(), settings.group(g).map_or_else(|| default_relation(g), |d| d.relation))),
            direction: a.direction,
        })
        .collect()
}

/// Generates the combinations of the settings' code for the given entries.
pub fn generate_for(model: &Model, settings: &CombinationSettings, entries: &[CaseAction]) -> Generated {
    let actions = actions_of(model, settings, entries);
    match settings.code {
        CombinationCode::En1990 => generate_en1990(&actions, &settings.en1990),
        CombinationCode::Asce7 => generate_asce7(&actions, &settings.asce7),
    }
}

/// Generates the combinations the saved settings describe (nothing without settings).
pub fn generate_from_settings(model: &Model) -> Option<Generated> {
    let settings = model.combination_settings.as_ref()?;
    Some(generate_for(model, settings, &case_actions(model, settings)))
}

const PREFIXES: [&str; 5] = ["ULS ", "SLS ", "LRFD ", "ASD ", "SEISMIC "];

/// True for names the generators produce (prefix and a colon, or an envelope).
pub fn is_generated_name(name: &str) -> bool {
    PREFIXES.iter().any(|p| name.starts_with(p) && (name.contains(": ") || name.ends_with(" ENVELOPE")))
}

/// The combinations the wizard made: those recorded in the settings and,
/// for models saved before the settings existed, those with generated names.
pub fn generated_ids(model: &Model) -> Vec<ComboId> {
    let recorded: Vec<ComboId> = model.combination_settings.as_ref().map(|s| s.generated.clone()).unwrap_or_default();
    model.combos.iter().filter(|(id, c)| recorded.contains(id) || is_generated_name(&c.name)).map(|(id, _)| id).collect()
}

/// Deletes the combinations a generator created earlier; returns how many.
pub fn remove_generated(model: &mut Model) -> usize {
    let ids = generated_ids(model);
    for &id in &ids {
        model.delete_combo(id);
    }
    ids.len()
}

/// Adds the generated combinations (auxiliary ones first), plus one envelope
/// per group when requested. Returns the ids of the added combinations
/// (auxiliary first, envelopes last).
pub fn add_to_model(model: &mut Model, generated: &Generated, envelope: bool) -> Vec<ComboId> {
    let mut added = Vec::new();
    let mut aux_ids: Vec<ComboId> = Vec::new();
    let remap = |items: &mut Vec<keystone_core::ComboItem>, aux_ids: &[ComboId]| {
        for i in items {
            if let ResultSource::Combo(id) = i.source {
                if let Some(k) = id.0.checked_sub(AUX_BASE) {
                    i.source = ResultSource::Combo(aux_ids[k as usize]);
                }
            }
        }
    };
    for a in &generated.aux {
        let mut c = a.clone();
        c.name = model.combos.unique_name(&c.name);
        remap(&mut c.items, &aux_ids);
        let id = model.combos.insert(c);
        aux_ids.push(id);
        added.push(id);
    }
    let mut groups: Vec<(String, Vec<ComboId>)> = Vec::new();
    for g in &generated.combos {
        let mut c = g.combo.clone();
        c.name = model.combos.unique_name(&c.name);
        remap(&mut c.items, &aux_ids);
        let id = model.combos.insert(c);
        added.push(id);
        match groups.iter_mut().find(|(n, _)| *n == g.group) {
            Some((_, ids)) => ids.push(id),
            None => groups.push((g.group.clone(), vec![id])),
        }
    }
    if envelope {
        for (group, ids) in groups.iter().filter(|(_, ids)| ids.len() > 1) {
            let name = model.combos.unique_name(&format!("{group} ENVELOPE"));
            let items: Vec<(ResultSource, f64)> = ids.iter().map(|&id| (ResultSource::Combo(id), 1.0)).collect();
            added.push(model.add_combo(&name, ComboType::Envelope, &items));
        }
    }
    added
}

/// What [`apply`] did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Applied {
    pub removed: usize,
    pub added: usize,
}

/// Saves `settings` with the model and adds the combinations they generate
/// for `entries`: the categories of single-pattern cases are written to their
/// patterns, the entries are saved, the combinations the wizard made before
/// are removed first when `replace` is set, and the new ones are recorded so
/// a later replace or [`regenerate`] finds them.
pub fn apply(model: &mut Model, mut settings: CombinationSettings, entries: Vec<CaseAction>, replace: bool) -> Applied {
    // Categories live on the patterns.
    let mut pattern_category: BTreeMap<PatternId, ActionCategory> = BTreeMap::new();
    for e in &entries {
        let Some(case) = model.cases.get(e.case) else { continue };
        let Some(p) = single_pattern(case) else { continue };
        if matches!(e.category, ActionCategory::Notional { .. }) || model.patterns.get(p).is_some_and(|p| p.notional.is_some()) {
            continue;
        }
        pattern_category.insert(p, e.category);
    }
    for (p, c) in pattern_category {
        let pattern = &mut model.patterns[p];
        // Keep "derived from the type" where it gives the same category for this code.
        let derived = convert_category(settings.code, pattern.category());
        if derived != c || pattern.action.is_some() {
            pattern.action = Some(c);
        }
    }
    let previous = model.combination_settings.as_ref().map(|s| s.generated.clone()).unwrap_or_default();
    settings.actions = entries;
    settings.generated = previous;
    // Groups nobody refers to are dropped.
    let used: Vec<String> = settings.actions.iter().filter_map(|a| a.group.clone()).collect();
    settings.groups.retain(|g| used.contains(&g.name));
    model.combination_settings = Some(settings);
    let removed = if replace { remove_generated(model) } else { 0 };
    let settings = model.combination_settings.as_ref().expect("just set");
    let generated = generate_for(model, settings, &settings.actions);
    let envelope = settings.envelope;
    let ids = add_to_model(model, &generated, envelope);
    let added = ids.len();
    let s = model.combination_settings.as_mut().expect("just set");
    if !replace {
        s.generated.retain(|id| model.combos.contains(*id));
    } else {
        s.generated.clear();
    }
    s.generated.extend(ids);
    Applied { removed, added }
}

/// Replaces the combinations the wizard made with those its saved settings
/// generate now (after cases or patterns changed). `None` without settings.
pub fn regenerate(model: &mut Model) -> Option<Applied> {
    let settings = model.combination_settings.clone()?;
    let entries = case_actions(model, &settings);
    Some(apply(model, settings, entries, true))
}

/// The settings a new US model starts with (the templates' standard): ASCE
/// 7-22 strength design (LRFD); SDS of the vertical seismic effect from the
/// ASCE 7 design spectrum the response spectrum cases use (when they all use
/// one value); separate X and Y seismic cases combined 100 % + 30 %
/// (12.5.1.2: conservative for every seismic design category).
pub fn us_template_settings(model: &Model) -> CombinationSettings {
    let mut s = CombinationSettings::asce7_lrfd();
    let mut sds: Vec<f64> = Vec::new();
    for case in model.cases.values() {
        if let LoadCaseKind::ResponseSpectrum { loads, .. } = &case.kind {
            for l in loads {
                if let Some(keystone_core::SpectrumKind::Asce7(keystone_core::Asce7Spectrum { sds: v, .. })) = model.spectra.get(l.function).map(|f| &f.kind) {
                    if !sds.contains(v) {
                        sds.push(*v);
                    }
                }
            }
        }
    }
    if let [v] = sds[..] {
        s.asce7.sds = v;
    }
    s.asce7.seismic_directions = SeismicDirections::Percent30;
    s
}

/// A new model from a template with its code combinations: without saved
/// settings it gets [`us_template_settings`], then the combinations are
/// generated as the combination wizard does. Every front end that creates a
/// model from `keystone_core::templates` passes it through here (the core
/// holds no code rules).
pub fn with_code_combinations(mut model: Model) -> Model {
    if model.combination_settings.is_none() {
        model.combination_settings = Some(us_template_settings(&model));
    }
    regenerate(&mut model);
    model
}

/// The settings a new model of a project standard starts with: for ASCE
/// 7-22 those of [`us_template_settings`]; for EN 1990 the recommended
/// factors, every design situation, expression 6.10, and separate X and Y
/// seismic cases combined 100 % + 30 % (EN 1998-1 4.3.3.5.1(3)), as the US
/// templates do by ASCE 7-22 12.5.1.2.
pub fn standard_template_settings(model: &Model, code: CombinationCode) -> CombinationSettings {
    match code {
        CombinationCode::Asce7 => us_template_settings(model),
        CombinationCode::En1990 => {
            let mut s = CombinationSettings::new(CombinationCode::En1990);
            s.en1990.seismic_directions = SeismicDirections::Percent30;
            s
        }
    }
}

/// A new model with the code combinations of its project standards
/// ([`keystone_core::Model::standards`]): the combination wizard settings
/// of the standard's combination code ([`standard_template_settings`]),
/// then the combinations. A model whose standards have no combination code
/// (a framework-only region) gets none; a model without standards is
/// passed to [`with_code_combinations`] (ASCE 7-22, as before).
pub fn with_standard_combinations(mut model: Model) -> Model {
    let code = match model.standards.as_ref() {
        None => return with_code_combinations(model),
        Some(s) => s.combination,
    };
    let Some(code) = code else { return model };
    if model.combination_settings.is_none() {
        model.combination_settings = Some(standard_template_settings(&model, code));
    }
    regenerate(&mut model);
    model
}
