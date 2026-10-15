//! Iterative steel member optimisation with auto-select section lists.
//!
//! Every frame with an auto-select list ([`keystone_core::Frame::auto_select`])
//! gets the lightest section of its list that passes the steel check of the
//! code selected in the settings. One iteration
//!
//! 1. analyses the model with the current sections,
//! 2. for every auto-select member (or every list, with
//!    [`OptimizeOptions::group_by_list`]) checks the list's sections in
//!    ascending weight order with the forces of this analysis (no re-analysis
//!    per candidate) and takes the first whose ratio is at most the target;
//!    when none passes the heaviest is taken and the member is flagged,
//! 3. applies the choices.
//!
//! Iterations repeat until no section changes (converged), the iteration limit
//! is reached, or the assignment returns to an earlier one (oscillation, e.g.
//! A → B → A when a stiffer section attracts more force than it can carry):
//! then the heaviest section each member had within the cycle is kept. A final
//! analysis checks the result whenever the last iteration changed something.
//!
//! Weight per length is area × unit weight of the section's material (property
//! modifiers are ignored). Everything is ordered by id, so runs are
//! deterministic.

use crate::check::CheckStatus;
use crate::params::{DesignCode, SteelDesignSettings};
use keystone_core::{FrameId, MaterialKind, Model, ResultSource, SectionId, SectionListId};
use keystone_solver::AnalysisResults;
use serde::Serialize;
use std::collections::BTreeMap;

/// Settings of [`optimize_steel`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct OptimizeOptions {
    /// Analysis/selection cycles at most (each cycle analyses once).
    pub max_iterations: usize,
    /// A candidate passes when its governing ratio is at most this value.
    pub target_ratio: f64,
    /// Give every member of a list the same section (the lightest one that
    /// passes for all of them) instead of choosing per member.
    pub group_by_list: bool,
}

impl Default for OptimizeOptions {
    fn default() -> Self {
        Self {
            max_iterations: 10,
            target_ratio: 1.0,
            group_by_list: false,
        }
    }
}

/// One section change of one member.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SectionChange {
    pub frame: FrameId,
    pub frame_name: String,
    pub from: SectionId,
    pub to: SectionId,
    pub from_name: String,
    pub to_name: String,
}

/// What one iteration found and did.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IterationSummary {
    /// 1-based.
    pub iteration: usize,
    /// Largest ratio of the auto-select members with the sections analysed
    /// in this iteration.
    pub max_ratio: f64,
    /// Total steel weight (N) of the sections analysed in this iteration.
    pub total_weight: f64,
    /// Sections changed at the end of this iteration (empty when converged).
    pub changes: Vec<SectionChange>,
    /// Auto-select members for which no section of the list passed.
    pub no_passing: Vec<FrameId>,
}

/// Final state of one auto-select member.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemberOutcome {
    pub frame: FrameId,
    pub frame_name: String,
    pub list: SectionListId,
    pub section: SectionId,
    pub section_name: String,
    /// Governing ratio with the final analysis (0 when not checked).
    pub ratio: f64,
    pub status: CheckStatus,
    /// Ratio within the target with the final forces.
    pub passes: bool,
}

/// How the iterations ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum OptimizeEnd {
    /// An iteration changed no section.
    Converged,
    /// The assignment returned to an earlier one.
    Oscillation,
    /// [`OptimizeOptions::max_iterations`] was reached with sections still changing.
    IterationLimit,
    /// The progress callback asked to stop.
    Cancelled,
    /// No frame has a usable auto-select list.
    NothingToDo,
}

impl OptimizeEnd {
    pub fn label(self) -> &'static str {
        match self {
            Self::Converged => "converged",
            Self::Oscillation => "stopped: sections oscillate",
            Self::IterationLimit => "stopped at the iteration limit",
            Self::Cancelled => "cancelled",
            Self::NothingToDo => "no frame has an auto-select list",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OptimizeReport {
    /// The input model with the chosen sections applied.
    #[serde(skip)]
    pub model: Model,
    /// Net section changes from the input to the final model, by frame id.
    pub changes: Vec<SectionChange>,
    pub iterations: Vec<IterationSummary>,
    pub end: OptimizeEnd,
    /// Total steel weight (N) before and after.
    pub weight_before: f64,
    pub weight_after: f64,
    /// Largest auto-select member ratio with the final sections and forces.
    pub final_max_ratio: f64,
    /// Every auto-select member, by frame id.
    pub members: Vec<MemberOutcome>,
    /// Auto-select members whose final section does not pass (the heaviest of
    /// the list was kept, or the check is not supported).
    pub failed: Vec<FrameId>,
    pub notes: Vec<String>,
}

impl OptimizeReport {
    pub fn converged(&self) -> bool {
        self.end == OptimizeEnd::Converged
    }
}

/// Weight per unit length (N/m) of a section: area × unit weight of its material.
pub fn section_weight_per_length(model: &Model, section: SectionId) -> Option<f64> {
    let s = model.sections.get(section)?;
    let m = model.materials.get(s.material)?;
    Some(s.properties().area * m.unit_weight)
}

/// Total weight (N) of every frame whose section material is steel.
pub fn total_steel_weight(model: &Model) -> f64 {
    let mut per_section: BTreeMap<SectionId, f64> = BTreeMap::new();
    for (id, s) in model.sections.iter() {
        if model
            .materials
            .get(s.material)
            .is_some_and(|m| m.kind == MaterialKind::Steel)
        {
            per_section.insert(id, section_weight_per_length(model, id).unwrap_or(0.0));
        }
    }
    model
        .frames
        .iter()
        .filter_map(|(id, f)| {
            per_section
                .get(&f.section)
                .map(|w| w * model.frame_length(id))
        })
        .sum()
}

/// The sections of a list that exist, lightest first (ties by id).
pub fn sections_by_weight(model: &Model, list: SectionListId) -> Vec<(SectionId, f64)> {
    let Some(l) = model.section_lists.get(list) else {
        return Vec::new();
    };
    let mut v: Vec<(SectionId, f64)> = l
        .sections
        .iter()
        .filter_map(|&s| section_weight_per_length(model, s).map(|w| (s, w)))
        .collect();
    v.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    v.dedup_by_key(|x| x.0);
    v
}

/// Governing ratio and status of one frame with the code of `settings`.
pub fn check_ratio(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    combos: &[ResultSource],
    settings: &SteelDesignSettings,
) -> (CheckStatus, f64) {
    match settings.code {
        DesignCode::Aisc360_16 => {
            let c = crate::check::check_frame(
                model,
                frame,
                results,
                combos,
                settings.params_for(frame),
            );
            (c.status, c.ratio)
        }
        DesignCode::En1993_1_1 => {
            let c = crate::ec3::check::check_frame(
                model,
                frame,
                results,
                combos,
                settings.ec3.params_for(frame),
            );
            (c.status, c.ratio)
        }
    }
}

fn within(status: &CheckStatus, ratio: f64, target: f64) -> bool {
    matches!(status, CheckStatus::Pass | CheckStatus::Overstressed) && ratio <= target
}

/// Runs [`optimize_steel_with_progress`] without progress reports.
pub fn optimize_steel(
    model: &Model,
    settings: &SteelDesignSettings,
    combos: &[ResultSource],
    options: &OptimizeOptions,
) -> Result<OptimizeReport, String> {
    optimize_steel_with_progress(model, settings, combos, options, |_| true)
}

/// Optimises the sections of every frame with an auto-select list (see the
/// module documentation). `progress` is called after every iteration; it
/// returns `false` to stop early (the report then ends with
/// [`OptimizeEnd::Cancelled`] and holds the sections reached so far).
pub fn optimize_steel_with_progress(
    model: &Model,
    settings: &SteelDesignSettings,
    combos: &[ResultSource],
    options: &OptimizeOptions,
    mut progress: impl FnMut(&IterationSummary) -> bool,
) -> Result<OptimizeReport, String> {
    if combos.is_empty() {
        return Err("no design combinations selected".into());
    }
    if !(options.target_ratio > 0.0 && options.target_ratio.is_finite()) {
        return Err("the target ratio must be positive".into());
    }
    let max_iterations = options.max_iterations.max(1);
    let mut notes = Vec::new();

    // Auto-select members and their candidate lists (lightest first).
    let mut lists: BTreeMap<SectionListId, Vec<(SectionId, f64)>> = BTreeMap::new();
    let mut members: Vec<(FrameId, SectionListId)> = Vec::new();
    for (id, f) in model.frames.iter() {
        let Some(list) = f.auto_select else { continue };
        if !model.section_lists.contains(list) {
            notes.push(format!(
                "frame '{}': its auto-select list no longer exists",
                f.name
            ));
            continue;
        }
        let cands = lists
            .entry(list)
            .or_insert_with(|| sections_by_weight(model, list));
        if cands.is_empty() {
            continue;
        }
        members.push((id, list));
    }
    for (id, l) in model.section_lists.iter() {
        if lists.get(&id).is_some_and(|c| c.is_empty()) {
            notes.push(format!(
                "section list '{}' has no sections; its frames were skipped",
                l.name
            ));
        }
    }

    let weight_before = total_steel_weight(model);
    let mut current = model.clone();
    if members.is_empty() {
        return Ok(OptimizeReport {
            model: current,
            changes: Vec::new(),
            iterations: Vec::new(),
            end: OptimizeEnd::NothingToDo,
            weight_before,
            weight_after: weight_before,
            final_max_ratio: 0.0,
            members: Vec::new(),
            failed: Vec::new(),
            notes,
        });
    }

    let assignment = |m: &Model| -> Vec<SectionId> {
        members.iter().map(|&(f, _)| m.frames[f].section).collect()
    };
    let mut history: Vec<Vec<SectionId>> = vec![assignment(&current)];
    let mut iterations = Vec::new();
    let mut end = OptimizeEnd::IterationLimit;
    // Analysis results of the current sections, when known.
    let mut last: Option<AnalysisResults> = None;

    for iteration in 1..=max_iterations {
        let results = keystone_solver::analyze(&current)
            .map_err(|e| format!("analysis failed in iteration {iteration}: {e}"))?;
        let mut max_ratio: f64 = 0.0;
        for &(f, _) in &members {
            let (status, ratio) = check_ratio(&current, f, &results, combos, settings);
            if matches!(status, CheckStatus::Pass | CheckStatus::Overstressed) {
                max_ratio = max_ratio.max(ratio);
            }
        }

        // Choose sections with the forces of this analysis.
        let mut trial = current.clone();
        let mut chosen: BTreeMap<FrameId, SectionId> = BTreeMap::new();
        let mut no_passing = Vec::new();
        let passes = |frames: &[FrameId], s: SectionId, trial: &mut Model| {
            frames.iter().all(|&f| {
                trial.frames[f].section = s;
                let (status, ratio) = check_ratio(trial, f, &results, combos, settings);
                within(&status, ratio, options.target_ratio)
            })
        };
        let groups: Vec<Vec<FrameId>> = if options.group_by_list {
            let mut by_list: BTreeMap<SectionListId, Vec<FrameId>> = BTreeMap::new();
            for &(f, l) in &members {
                by_list.entry(l).or_default().push(f);
            }
            by_list.into_values().collect()
        } else {
            members.iter().map(|&(f, _)| vec![f]).collect()
        };
        for group in &groups {
            let list = current.frames[group[0]]
                .auto_select
                .expect("auto-select member");
            let cands = &lists[&list];
            let pick = cands
                .iter()
                .map(|c| c.0)
                .find(|&s| passes(group, s, &mut trial));
            let pick = pick.unwrap_or_else(|| {
                no_passing.extend(group.iter().copied());
                cands.last().expect("non-empty list").0
            });
            for &f in group {
                trial.frames[f].section = current.frames[f].section;
                chosen.insert(f, pick);
            }
        }

        let changes: Vec<SectionChange> = chosen
            .iter()
            .filter(|&(&f, &s)| current.frames[f].section != s)
            .map(|(&f, &s)| change(&current, f, current.frames[f].section, s))
            .collect();
        let summary = IterationSummary {
            iteration,
            max_ratio,
            total_weight: total_steel_weight(&current),
            changes,
            no_passing,
        };
        let keep_going = progress(&summary);
        let changed = !summary.changes.is_empty();
        let applied: Vec<(FrameId, SectionId)> =
            summary.changes.iter().map(|c| (c.frame, c.to)).collect();
        iterations.push(summary);
        if !changed {
            end = OptimizeEnd::Converged;
            last = Some(results);
            break;
        }
        for (f, s) in applied {
            current.frames[f].section = s;
        }
        let state = assignment(&current);
        if let Some(first) = history.iter().position(|h| *h == state) {
            // Back to the state analysed in iteration `first + 1`: keep, per
            // member, the heaviest section seen within the cycle.
            let weight = |s: SectionId| section_weight_per_length(model, s).unwrap_or(0.0);
            let mut cycling = Vec::new();
            for (k, &(f, _)) in members.iter().enumerate() {
                let seen: Vec<SectionId> = history[first..].iter().map(|h| h[k]).collect();
                let heaviest = seen
                    .iter()
                    .copied()
                    .max_by(|&a, &b| weight(a).total_cmp(&weight(b)).then(a.cmp(&b)))
                    .expect("cycle has states");
                if seen.iter().any(|&s| s != seen[0]) {
                    cycling.push(current.frames[f].name.clone());
                }
                current.frames[f].section = heaviest;
            }
            notes.push(format!(
                "sections oscillate (the assignment of iteration {} returned to that of iteration {}); \
                 the heavier section was kept for {}",
                iteration + 1,
                first + 1,
                name_list(&cycling)
            ));
            end = OptimizeEnd::Oscillation;
            break;
        }
        history.push(state);
        if !keep_going {
            end = OptimizeEnd::Cancelled;
            break;
        }
    }
    if end == OptimizeEnd::IterationLimit {
        notes.push(format!(
            "sections were still changing after {max_iterations} iterations"
        ));
    }

    // Final check of the chosen sections.
    let results = match last {
        Some(r) => r,
        None => {
            keystone_solver::analyze(&current).map_err(|e| format!("final analysis failed: {e}"))?
        }
    };
    let mut outcomes = Vec::new();
    let mut failed = Vec::new();
    let mut final_max_ratio: f64 = 0.0;
    for &(f, list) in &members {
        let (status, ratio) = check_ratio(&current, f, &results, combos, settings);
        let ok = within(&status, ratio, options.target_ratio);
        if matches!(status, CheckStatus::Pass | CheckStatus::Overstressed) {
            final_max_ratio = final_max_ratio.max(ratio);
        }
        if !ok {
            failed.push(f);
        }
        if status == CheckStatus::NoResults {
            notes.push(format!(
                "frame '{}': no results for the design combinations; its section was not checked",
                current.frames[f].name
            ));
        }
        let fr = &current.frames[f];
        outcomes.push(MemberOutcome {
            frame: f,
            frame_name: fr.name.clone(),
            list,
            section: fr.section,
            section_name: current.sections.name_of(fr.section).to_string(),
            ratio,
            status,
            passes: ok,
        });
    }
    if !failed.is_empty() {
        let names: Vec<String> = failed
            .iter()
            .map(|&f| current.frames[f].name.clone())
            .collect();
        notes.push(format!(
            "{} member(s) have no passing section in their list: {}",
            failed.len(),
            name_list(&names)
        ));
    }
    let changes = members
        .iter()
        .filter(|&&(f, _)| model.frames[f].section != current.frames[f].section)
        .map(|&(f, _)| {
            change(
                &current,
                f,
                model.frames[f].section,
                current.frames[f].section,
            )
        })
        .collect();
    Ok(OptimizeReport {
        weight_after: total_steel_weight(&current),
        model: current,
        changes,
        iterations,
        end,
        weight_before,
        final_max_ratio,
        members: outcomes,
        failed,
        notes,
    })
}

fn change(model: &Model, frame: FrameId, from: SectionId, to: SectionId) -> SectionChange {
    SectionChange {
        frame,
        frame_name: model.frames[frame].name.clone(),
        from,
        to,
        from_name: model.sections.name_of(from).to_string(),
        to_name: model.sections.name_of(to).to_string(),
    }
}

/// "a, b, c" or "a, b, c and 7 more".
fn name_list(names: &[String]) -> String {
    const SHOWN: usize = 8;
    let head = names
        .iter()
        .take(SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if names.len() > SHOWN {
        format!("{head} and {} more", names.len() - SHOWN)
    } else {
        head
    }
}
