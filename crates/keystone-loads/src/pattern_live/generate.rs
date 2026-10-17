//! Writing the arrangements into the model: one live pattern and one linear
//! static case per arrangement (copies of the source pattern's loads on the
//! loaded units, plus its loads without a span), an envelope combination of
//! the source case and the arrangement cases, and the envelope in place of
//! the source case in the combinations that used it.
//!
//! Running the generator again first undoes what it did (the combinations
//! get the source case back; the old patterns and cases are deleted), so the
//! result depends on the inputs only. The envelope combination keeps its id.

use super::{Plan, UnitKind, source_case};
use keystone_core::{
    CaseId, ComboId, ComboItem, ComboType, Combination, FreeLoad, LivePatternSet, LoadCase, LoadCaseKind, LoadPattern, Model, PatternFactor, PatternId,
    ResultSource,
};

/// What [`apply`] did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Applied {
    pub patterns: Vec<PatternId>,
    pub cases: Vec<CaseId>,
    pub envelope: Option<ComboId>,
    /// Combinations that now use the envelope instead of the source case.
    pub replaced: Vec<ComboId>,
    pub notes: Vec<String>,
}

/// Puts the source case back where the envelope replaced it.
fn restore(model: &mut Model, set: &LivePatternSet) {
    let (Some(env), Some(case)) = (set.envelope, source_case(model, set.source)) else { return };
    for &c in &set.replaced {
        if let Some(combo) = model.combos.get_mut(c) {
            for it in &mut combo.items {
                if it.source == ResultSource::Combo(env) {
                    it.source = ResultSource::Case(case);
                }
            }
        }
    }
}

/// Deletes the generated patterns (with their loads) and cases.
fn clear(model: &mut Model, set: &LivePatternSet) {
    for &c in &set.cases {
        if model.cases.contains(c) {
            model.delete_case(c);
        }
    }
    for &p in &set.patterns {
        if model.patterns.contains(p) {
            model.delete_pattern(p);
        }
    }
}

/// Generates the arrangements of `set` and stores the definition in
/// [`Model::live_patterns`]. What an earlier run made is undone first and
/// the plan is computed on the model without it (the model is unchanged
/// when it is refused).
pub fn apply(model: &mut Model, set: &LivePatternSet) -> Result<(Plan, Applied), String> {
    let previous = model.live_patterns.iter().position(|s| s.source == set.source);
    let old = previous.map(|k| model.live_patterns[k].clone());
    let mut work = model.clone();
    if let Some(old) = &old {
        restore(&mut work, old);
        clear(&mut work, old);
    }
    let plan = super::compute(&work, set)?;
    *model = work;
    let out = write(model, set, &plan, previous, old.as_ref());
    Ok((plan, out))
}

fn write(model: &mut Model, set: &LivePatternSet, plan: &Plan, previous: Option<usize>, old: Option<&LivePatternSet>) -> Applied {
    let mut out = Applied { notes: plan.notes.clone(), ..Applied::default() };
    let src = model.patterns[plan.source].clone();
    let src_case = plan.source_case;
    let use_pdelta = match src_case.and_then(|c| model.cases.get(c)).map(|c| &c.kind) {
        Some(LoadCaseKind::LinearStatic { use_pdelta, .. }) => *use_pdelta,
        _ => model.options.p_delta.is_some(),
    };
    // Loads without a span, copied into every arrangement.
    let joint_loads: Vec<_> = model.joint_loads.iter().filter(|l| l.pattern == plan.source && l.generated.is_none()).cloned().collect();
    let displacements: Vec<_> = model.joint_displacements.iter().filter(|l| l.pattern == plan.source).cloned().collect();
    let free: Vec<FreeLoad> = model.free_loads.iter().filter(|l| l.pattern == plan.source).cloned().collect();
    let mut any_load_area = false;
    for a in &plan.arrangements {
        let name = model.patterns.unique_name(&format!("{} {}", src.name, a.suffix));
        let p = model.patterns.insert(LoadPattern { name: name.clone(), kind: src.kind, self_weight: 0.0, notional: None, action: src.action });
        for &k in &a.loaded {
            match plan.units[k].kind {
                UnitKind::LoadArea { area, index } => {
                    if let Some(la) = model.load_areas.get_mut(area) {
                        if let Some(l) = la.loads.get(index).cloned() {
                            la.loads.push(keystone_core::LoadAreaLoad { pattern: p, ..l });
                            any_load_area = true;
                        }
                    }
                }
                UnitKind::AreaLoad(i) => {
                    if let Some(l) = model.area_loads.get(i).cloned() {
                        model.area_loads.push(keystone_core::AreaLoad { pattern: p, ..l });
                    }
                }
                UnitKind::FrameLoad(i) => {
                    if let Some(l) = model.frame_loads.get(i).cloned() {
                        model.frame_loads.push(keystone_core::FrameLoad { pattern: p, list: None, ..l });
                    }
                }
            }
        }
        for l in &joint_loads {
            model.joint_loads.push(keystone_core::JointLoad { pattern: p, ..l.clone() });
        }
        for l in &displacements {
            model.joint_displacements.push(keystone_core::JointDisplacement { pattern: p, ..l.clone() });
        }
        for l in &free {
            model.free_loads.push(FreeLoad { pattern: p, ..l.clone() });
        }
        let case_name = model.cases.unique_name(&name);
        let mut case = LoadCase::new(case_name, LoadCaseKind::LinearStatic { loads: vec![PatternFactor { pattern: p, factor: 1.0 }], use_pdelta });
        case.description = a.title.clone();
        let c = model.cases.insert(case);
        out.patterns.push(p);
        out.cases.push(c);
    }
    if any_load_area || old.is_some_and(|o| !o.patterns.is_empty()) {
        let (generation, _) = crate::area_to_frame::update(model);
        out.notes.extend(generation.messages().into_iter().filter(|m| m.severity == keystone_core::message::Severity::Error).map(|m| m.to_string()));
    }
    // The envelope: the fully loaded case and every arrangement.
    let mut items: Vec<ComboItem> = Vec::new();
    if let Some(c) = src_case {
        items.push(ComboItem { source: ResultSource::Case(c), factor: 1.0 });
    }
    items.extend(out.cases.iter().map(|&c| ComboItem { source: ResultSource::Case(c), factor: set.factor }));
    let env = if out.cases.is_empty() {
        if let Some(e) = old.and_then(|o| o.envelope).filter(|&e| model.combos.contains(e)) {
            model.delete_combo(e);
        }
        None
    } else {
        let reuse = old.and_then(|o| o.envelope).filter(|&e| model.combos.contains(e));
        Some(match reuse {
            Some(e) => {
                model.combos[e].kind = ComboType::Envelope;
                model.combos[e].items = items;
                e
            }
            None => {
                let name = model.combos.unique_name(&format!("{} patterns", src.name));
                model.combos.insert(Combination { name, kind: ComboType::Envelope, items })
            }
        })
    };
    out.envelope = env;
    // The envelope in place of the source case in the combinations.
    if let (true, Some(env), Some(case)) = (set.combinations, env, src_case) {
        let ids: Vec<ComboId> = model.combos.ids().filter(|&c| c != env).collect();
        for c in ids {
            let combo = &mut model.combos[c];
            let mut hit = false;
            for it in &mut combo.items {
                if it.source == ResultSource::Case(case) {
                    it.source = ResultSource::Combo(env);
                    hit = true;
                }
            }
            if hit {
                out.replaced.push(c);
            }
        }
    }
    let stored = LivePatternSet { patterns: out.patterns.clone(), cases: out.cases.clone(), envelope: out.envelope, replaced: out.replaced.clone(), ..set.inputs() };
    match previous {
        Some(k) => model.live_patterns[k] = stored,
        None => model.live_patterns.push(stored),
    }
    out
}

/// Removes the pattern live loads of `source`: the combinations get the
/// source case back, the envelope, generated cases and patterns (with their
/// loads) are deleted, and so is the definition. Returns (patterns, cases) removed.
pub fn remove(model: &mut Model, source: PatternId) -> (usize, usize) {
    let Some(k) = model.live_patterns.iter().position(|s| s.source == source) else { return (0, 0) };
    let set = model.live_patterns.remove(k);
    restore(model, &set);
    if let Some(e) = set.envelope.filter(|&e| model.combos.contains(e)) {
        model.delete_combo(e);
    }
    let n = (set.patterns.iter().filter(|&&p| model.patterns.contains(p)).count(), set.cases.iter().filter(|&&c| model.cases.contains(c)).count());
    let had_load_areas = model.load_areas.values().any(|a| a.loads.iter().any(|l| set.patterns.contains(&l.pattern)));
    clear(model, &set);
    if had_load_areas {
        crate::area_to_frame::update(model);
    }
    n
}
