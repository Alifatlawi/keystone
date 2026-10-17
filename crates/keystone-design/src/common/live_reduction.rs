//! Live load reduction in design: the member forces of the reducible live
//! load cases multiplied by each member's factor
//! ([`keystone_loads::live_reduction`]), and the combinations evaluated again
//! from them. The analysis results stay as they are; the design runs on a
//! reduced copy ([`ReducedBasis`]), as building programs do ("design
//! forces" differ from the analysis forces by the factor).
//!
//! Only frames with a factor below 1 change; their deflections are not
//! reduced. Columns reduce the axial force only or every force, as chosen.

use crate::common::trace::{CheckTrace, TraceSection, TraceStep, TraceUnit, TraceValue};
use keystone_core::{CaseId, FrameId, Model};
use keystone_loads::live_reduction::{self, ColumnForces, LiveReduction, MemberRole, Reductions};
use keystone_solver::{AnalysisResults, CaseResult, FrameResult, SpectrumResult, StaticResult, TimeHistoryResult, evaluate_combinations};
use std::collections::BTreeMap;

/// The results a design with live load reduction runs on, and the factors.
#[derive(Debug, Clone)]
pub struct ReducedBasis {
    pub results: AnalysisResults,
    pub reductions: Reductions,
}

fn only_frames(frames: BTreeMap<FrameId, FrameResult>) -> StaticResult {
    StaticResult {
        displacements: BTreeMap::new(),
        reactions: BTreeMap::new(),
        frames,
        areas: BTreeMap::new(),
        generated_reactions: BTreeMap::new(),
        constraint_forces: BTreeMap::new(),
        frame_nodes: Vec::new(),
        diaphragm_forces: BTreeMap::new(),
        generated_constraint_forces: BTreeMap::new(),
        line_springs: BTreeMap::new(),
        area_springs: BTreeMap::new(),
        base_reaction: [0.0; 6],
    }
}

fn pick(s: &StaticResult, frames: &[FrameId]) -> BTreeMap<FrameId, FrameResult> {
    frames.iter().filter_map(|f| s.frames.get(f).map(|r| (*f, r.clone()))).collect()
}

/// `results` with the forces of the reducible live load cases of every
/// reduced frame multiplied by its factor, and every combination's results
/// of those frames evaluated again. Other values are unchanged (bit for bit).
pub fn reduced_results(model: &Model, results: &AnalysisResults, r: &Reductions) -> AnalysisResults {
    let mut out = results.clone();
    let frames: Vec<FrameId> = r.members.iter().filter(|(_, m)| r.cases.values().any(|&u| m.factor(u) < 1.0)).map(|(f, _)| *f).collect();
    if frames.is_empty() || r.cases.is_empty() {
        return out;
    }
    let scale = |f: FrameId, case: CaseId, fr: &mut FrameResult| {
        let k = r.factor(f, case);
        if k == 1.0 {
            return;
        }
        let axial_only = r.column_forces == ColumnForces::AxialOnly && r.members.get(&f).is_some_and(|m| m.role == MemberRole::Column);
        for v in &mut fr.forces {
            if axial_only {
                v[0] *= k;
            } else {
                for x in v.iter_mut() {
                    *x *= k;
                }
            }
        }
    };
    // The cases with only the reduced frames.
    let mut cases: BTreeMap<CaseId, CaseResult> = BTreeMap::new();
    for (&id, c) in &results.cases {
        let small = match c {
            CaseResult::Static(s) => {
                let mut fr = pick(s, &frames);
                for (&f, x) in fr.iter_mut() {
                    scale(f, id, x);
                }
                CaseResult::Static(only_frames(fr))
            }
            CaseResult::Spectrum(s) => CaseResult::Spectrum(SpectrumResult {
                max: only_frames(pick(&s.max, &frames)),
                min: only_frames(pick(&s.min, &frames)),
                modes: Vec::new(),
                rules: None,
            }),
            CaseResult::TimeHistory(t) => CaseResult::TimeHistory(TimeHistoryResult {
                max: only_frames(pick(&t.max, &frames)),
                min: only_frames(pick(&t.min, &frames)),
                times: Vec::new(),
                joint_histories: BTreeMap::new(),
                base_reaction_history: Vec::new(),
            }),
            CaseResult::Modal(_) => continue,
        };
        cases.insert(id, small);
    }
    // The reduced case results themselves.
    for (&id, c) in out.cases.iter_mut() {
        if !r.cases.contains_key(&id) {
            continue;
        }
        if let (CaseResult::Static(s), Some(CaseResult::Static(small))) = (c, cases.get(&id)) {
            for (f, x) in &small.frames {
                s.frames.insert(*f, x.clone());
            }
        }
    }
    // Combinations from them (the analysis evaluated the same ones without error).
    if let Ok(combos) = evaluate_combinations(model, &cases) {
        for (id, c) in combos {
            if let Some(o) = out.combos.get_mut(&id) {
                for (f, x) in c.max.frames {
                    o.max.frames.insert(f, x);
                }
                for (f, x) in c.min.frames {
                    o.min.frames.insert(f, x);
                }
            }
        }
    }
    out
}

/// The reductions and reduced results of `settings` (`None` when live load
/// reduction is off).
pub fn live_reduction_basis(model: &Model, results: &AnalysisResults, settings: Option<&LiveReduction>) -> Option<ReducedBasis> {
    let s = settings?;
    let reductions = live_reduction::compute(model, s);
    Some(ReducedBasis { results: reduced_results(model, results, &reductions), reductions })
}

fn unit(u: keystone_loads::trace::TraceUnit) -> TraceUnit {
    use keystone_loads::trace::TraceUnit as L;
    match u {
        L::Area => TraceUnit::Area,
        L::Pressure => TraceUnit::Stress,
        L::Length => TraceUnit::Length,
        L::Force => TraceUnit::Force,
        L::Moment => TraceUnit::Moment,
        L::LineLoad => TraceUnit::ForcePerLength,
        _ => TraceUnit::Dimensionless,
    }
}

/// The member's reduction as a check-sheet section (clauses in the titles,
/// so the design code's edition does not qualify them).
pub fn trace_section(r: &Reductions, frame: FrameId) -> Option<TraceSection> {
    let m = r.members.get(&frame)?;
    let mut sec = TraceSection { heading: format!("Live load reduction ({})", r.code), steps: Vec::new() };
    for step in &m.trace.steps {
        sec.steps.push(match step {
            keystone_loads::trace::TraceStep::Note(t) => TraceStep::Note(t.clone()),
            keystone_loads::trace::TraceStep::Value { clause, title, symbol, expression, inputs, value, unit: u } => TraceStep::Value {
                clause: String::new(),
                title: if clause.is_empty() { title.clone() } else { format!("{title} ({} {clause})", r.code) },
                symbol: symbol.clone(),
                expression: expression.clone(),
                inputs: inputs.iter().map(|i| TraceValue { symbol: i.symbol.clone(), value: i.value, unit: unit(i.unit) }).collect(),
                value: *value,
                unit: unit(*u),
            },
        });
    }
    let what = match (m.role, r.column_forces) {
        (MemberRole::Column, ColumnForces::AxialOnly) => "the axial force",
        _ => "the forces and moments",
    };
    if r.cases.values().any(|&u| m.factor(u) < 1.0) {
        sec.steps.push(TraceStep::Note(format!("Design uses {what} of the live load cases multiplied by the factor (the analysis results are not reduced).")));
    }
    Some(sec)
}

/// Puts the member's reduction section first in a check trace.
pub fn add_to_trace(trace: &mut CheckTrace, r: &Reductions, frame: FrameId) {
    if let Some(sec) = trace_section(r, frame) {
        trace.sections.insert(0, sec);
    }
}
