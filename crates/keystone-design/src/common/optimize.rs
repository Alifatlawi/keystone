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
//! The frames of a member set ([`keystone_core::MemberSet`]) are designed as
//! one member and always receive one section, chosen from the list of the
//! first of them that has one.
//!
//! [`OptimizeReport::results`] holds the analysis of the final sections, so
//! the analysis and design sections match when the run converged.
//! [`compare_sections`] runs the selection step alone on given results: the
//! "analysis section against design section" comparison.
//!
//! Weight per length is area × unit weight of the section's material (property
//! modifiers are ignored). Everything is ordered by id, so runs are
//! deterministic.

use crate::common::status::CheckStatus;
use crate::common::settings::SteelDesignSettings;
use keystone_core::{
    FrameId, MaterialKind, MemberSetId, Model, ResultSource, SectionId, SectionListId,
};
use keystone_solver::AnalysisResults;
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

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

/// Two reports are equal when everything but [`OptimizeReport::results`]
/// (which carries analysis timings) is.
#[derive(Debug, Clone, Serialize)]
pub struct OptimizeReport {
    /// The input model with the chosen sections applied.
    #[serde(skip)]
    pub model: Model,
    /// Analysis results of `model` (the sections chosen), from the final
    /// analysis; `None` when nothing was optimised.
    #[serde(skip)]
    pub results: Option<std::sync::Arc<AnalysisResults>>,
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

impl PartialEq for OptimizeReport {
    fn eq(&self, o: &Self) -> bool {
        self.model == o.model
            && self.changes == o.changes
            && self.iterations == o.iterations
            && self.end == o.end
            && self.weight_before == o.weight_before
            && self.weight_after == o.weight_after
            && self.final_max_ratio == o.final_max_ratio
            && self.members == o.members
            && self.failed == o.failed
            && self.notes == o.notes
            && self.results.is_some() == o.results.is_some()
    }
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
    Some(s.shape.weight_area() * m.unit_weight)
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
            let w = per_section.get(&f.section)?;
            let l = model.frame_length(id);
            // A tapered member weighs its mean area.
            Some(match model.sections.get(f.section).filter(|s| s.is_tapered()) {
                Some(s) => model.materials.get(s.material).map_or(0.0, |m| m.unit_weight) * s.area_integral(l),
                None => w * l,
            })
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

/// Governing ratio and status of one frame with the code of `settings`. A
/// frame of a member set is checked with its whole set (see
/// [`crate::common::member_sets`]).
pub fn check_ratio(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    combos: &[ResultSource],
    settings: &SteelDesignSettings,
) -> (CheckStatus, f64) {
    crate::common::member_sets::steel_ratio(model, frame, results, combos, settings)
}

fn within(status: &CheckStatus, ratio: f64, target: f64) -> bool {
    matches!(status, CheckStatus::Pass | CheckStatus::Overstressed) && ratio <= target
}

/// The auto-select members of a model, their candidate sections and the
/// groups that receive one section each.
struct Members {
    /// (frame, list), by frame id.
    list: Vec<(FrameId, SectionListId)>,
    /// Candidates of each list, lightest first.
    lists: BTreeMap<SectionListId, Vec<(SectionId, f64)>>,
    /// Frames that get one section: a member set, every member of a list
    /// (with [`OptimizeOptions::group_by_list`]), or a single frame.
    groups: Vec<Vec<FrameId>>,
    notes: Vec<String>,
}

impl Members {
    /// Every frame with an auto-select list. The frames of a member set form
    /// one group with the list of the first of them that has one.
    fn of(model: &Model, options: &OptimizeOptions) -> Self {
        let mut notes = Vec::new();
        let set_of = model.member_set_index();
        let mut set_list: BTreeMap<MemberSetId, SectionListId> = BTreeMap::new();
        for (id, s) in model.member_sets.iter() {
            let list = s
                .frames
                .iter()
                .filter_map(|&f| model.frames.get(f)?.auto_select)
                .find(|&l| model.section_lists.contains(l));
            if let Some(l) = list {
                set_list.insert(id, l);
            }
        }
        let mut lists: BTreeMap<SectionListId, Vec<(SectionId, f64)>> = BTreeMap::new();
        let mut list = Vec::new();
        for (id, f) in model.frames.iter() {
            let chosen = set_of.get(&id).and_then(|s| set_list.get(s).copied());
            let l = match (chosen, f.auto_select) {
                (Some(l), _) => l,
                (None, Some(l)) if model.section_lists.contains(l) => l,
                (None, Some(_)) => {
                    notes.push(format!(
                        "frame '{}': its auto-select list no longer exists",
                        f.name
                    ));
                    continue;
                }
                (None, None) => continue,
            };
            let cands = lists
                .entry(l)
                .or_insert_with(|| sections_by_weight(model, l));
            if !cands.is_empty() {
                list.push((id, l));
            }
        }
        for (id, l) in model.section_lists.iter() {
            if lists.get(&id).is_some_and(|c| c.is_empty()) {
                notes.push(format!(
                    "section list '{}' has no sections; its frames were skipped",
                    l.name
                ));
            }
        }
        // Union of the frames that must share a section.
        fn root(p: &mut [usize], mut x: usize) -> usize {
            while p[x] != x {
                p[x] = p[p[x]];
                x = p[x];
            }
            x
        }
        let n = list.len();
        let mut parent: Vec<usize> = (0..n).collect();
        let mut first_of: BTreeMap<(u8, u32), usize> = BTreeMap::new();
        for (k, &(f, l)) in list.iter().enumerate() {
            let mut keys = Vec::new();
            if let Some(s) = set_of.get(&f) {
                keys.push((0u8, s.0));
            }
            if options.group_by_list {
                keys.push((1u8, l.0));
            }
            for key in keys {
                let other = *first_of.entry(key).or_insert(k);
                let (a, b) = (root(&mut parent, k), root(&mut parent, other));
                parent[a.max(b)] = a.min(b);
            }
        }
        let mut by_root: BTreeMap<usize, Vec<FrameId>> = BTreeMap::new();
        for k in 0..n {
            let r = root(&mut parent, k);
            by_root.entry(r).or_default().push(list[k].0);
        }
        Self {
            list,
            lists,
            groups: by_root.into_values().collect(),
            notes,
        }
    }

    fn list_of(&self, frame: FrameId) -> SectionListId {
        self.list
            .iter()
            .find(|m| m.0 == frame)
            .expect("auto-select member")
            .1
    }

    /// Status and ratio of every member (a member set is checked once, from
    /// its first frame in the list). Members are checked in parallel.
    fn ratios(
        &self,
        model: &Model,
        results: &AnalysisResults,
        combos: &[ResultSource],
        settings: &SteelDesignSettings,
    ) -> BTreeMap<FrameId, (CheckStatus, f64)> {
        let sets: Vec<Option<MemberSetId>> = self.list.par_iter().map(|&(f, _)| designed_set(model, f)).collect();
        // The frames to check: every frame outside a set and the first of each set.
        let mut seen = BTreeSet::new();
        let checked: Vec<usize> =
            (0..self.list.len()).filter(|&k| sets[k].is_none_or(|s| seen.insert(s))).collect();
        let ratios: Vec<(CheckStatus, f64)> =
            checked.par_iter().map(|&k| check_ratio(model, self.list[k].0, results, combos, settings)).collect();
        let mut of_set: BTreeMap<MemberSetId, (CheckStatus, f64)> = BTreeMap::new();
        let mut of_frame: BTreeMap<usize, (CheckStatus, f64)> = BTreeMap::new();
        for (&k, r) in checked.iter().zip(ratios) {
            match sets[k] {
                Some(s) => {
                    of_set.insert(s, r);
                }
                None => {
                    of_frame.insert(k, r);
                }
            }
        }
        self.list
            .iter()
            .enumerate()
            .map(|(k, &(f, _))| {
                let r = match sets[k] {
                    Some(s) => of_set[&s].clone(),
                    None => of_frame.remove(&k).expect("checked"),
                };
                (f, r)
            })
            .collect()
    }

    /// The lightest passing section of each group with the forces of
    /// `results` (the heaviest of the list when none passes, and those groups'
    /// frames in the second value). Groups are disjoint and each is tried on
    /// `current` with only its own sections changed, so they are selected in
    /// parallel.
    fn select(
        &self,
        current: &Model,
        results: &AnalysisResults,
        combos: &[ResultSource],
        settings: &SteelDesignSettings,
        target: f64,
    ) -> (BTreeMap<FrameId, SectionId>, Vec<FrameId>) {
        let picks: Vec<(SectionId, bool)> = self
            .groups
            .par_iter()
            .map(|group| {
                let mut trial = current.clone();
                let cands = &self.lists[&self.list_of(group[0])];
                let pick = cands.iter().map(|c| c.0).find(|&s| {
                    for &f in group {
                        trial.frames[f].section = s;
                    }
                    let mut checked = BTreeSet::new();
                    group.iter().all(|&f| {
                        if let Some(set) = designed_set(&trial, f) {
                            if !checked.insert(set) {
                                return true;
                            }
                        }
                        let (status, ratio) = check_ratio(&trial, f, results, combos, settings);
                        within(&status, ratio, target)
                    })
                });
                match pick {
                    Some(s) => (s, true),
                    None => (cands.last().expect("non-empty list").0, false),
                }
            })
            .collect();
        let mut chosen = BTreeMap::new();
        let mut no_passing = Vec::new();
        for (group, (pick, passed)) in self.groups.iter().zip(picks) {
            if !passed {
                no_passing.extend(group.iter().copied());
            }
            for &f in group {
                chosen.insert(f, pick);
            }
        }
        (chosen, no_passing)
    }
}

/// The member set a frame is designed with, when it is designed as part of one.
fn designed_set(model: &Model, frame: FrameId) -> Option<MemberSetId> {
    let set = model.member_set_of(frame)?;
    crate::common::member_sets::SetMember::new(model, set)
        .is_ok()
        .then_some(set)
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
    let all = Members::of(model, options);
    let mut notes = all.notes.clone();
    let members = &all.list;

    let weight_before = total_steel_weight(model);
    let mut current = model.clone();
    if members.is_empty() {
        return Ok(OptimizeReport {
            model: current,
            results: None,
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
        let results = keystone_solver::analyze_with(&current, &settings.analysis_inputs(&current))
            .map_err(|e| format!("analysis failed in iteration {iteration}: {e}"))?;
        let max_ratio = all
            .ratios(&current, &results, combos, settings)
            .values()
            .filter(|r| matches!(r.0, CheckStatus::Pass | CheckStatus::Overstressed))
            .fold(0.0f64, |m, r| m.max(r.1));

        // Choose sections with the forces of this analysis.
        let (chosen, no_passing) =
            all.select(&current, &results, combos, settings, options.target_ratio);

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
            let heavier =
                |a: SectionId, b: SectionId| weight(a).total_cmp(&weight(b)).then(a.cmp(&b));
            let mut cycling = Vec::new();
            for (k, &(f, _)) in members.iter().enumerate() {
                let seen: Vec<SectionId> = history[first..].iter().map(|h| h[k]).collect();
                let heaviest = seen
                    .iter()
                    .copied()
                    .max_by(|&a, &b| heavier(a, b))
                    .expect("cycle has states");
                if seen.iter().any(|&s| s != seen[0]) {
                    cycling.push(current.frames[f].name.clone());
                }
                current.frames[f].section = heaviest;
            }
            // The frames of a group keep one section.
            for group in &all.groups {
                let heaviest = group
                    .iter()
                    .map(|&f| current.frames[f].section)
                    .max_by(|&a, &b| heavier(a, b))
                    .expect("non-empty group");
                for &f in group {
                    current.frames[f].section = heaviest;
                }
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
            keystone_solver::analyze_with(&current, &settings.analysis_inputs(&current)).map_err(|e| format!("final analysis failed: {e}"))?
        }
    };
    let mut outcomes = Vec::new();
    let mut failed = Vec::new();
    let mut final_max_ratio: f64 = 0.0;
    let ratios = all.ratios(&current, &results, combos, settings);
    for &(f, list) in members {
        let (status, ratio) = ratios[&f].clone();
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
        results: Some(std::sync::Arc::new(results)),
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

/// Analysis sections against design sections: what one design pass would
/// choose with the given analysis results (no re-analysis).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SectionComparison {
    /// Auto-select members compared.
    pub members: usize,
    /// Members whose design section differs from the section analysed, by frame id.
    pub differences: Vec<SectionChange>,
    /// Members for which no section of the list passes (the heaviest is taken).
    pub no_passing: Vec<FrameId>,
    pub notes: Vec<String>,
}

impl SectionComparison {
    /// True when every design section equals its analysis section.
    pub fn matches(&self) -> bool {
        self.differences.is_empty()
    }
}

/// Compares the analysis section of every auto-select member (its section in
/// `model`, which `results` must belong to) with the section the design picks
/// from its list using those results, as one iteration of
/// [`optimize_steel`] does.
pub fn compare_sections(
    model: &Model,
    settings: &SteelDesignSettings,
    combos: &[ResultSource],
    results: &AnalysisResults,
    options: &OptimizeOptions,
) -> Result<SectionComparison, String> {
    if combos.is_empty() {
        return Err("no design combinations selected".into());
    }
    let all = Members::of(model, options);
    let (chosen, no_passing) = all.select(model, results, combos, settings, options.target_ratio);
    let differences = chosen
        .iter()
        .filter(|&(&f, &s)| model.frames[f].section != s)
        .map(|(&f, &s)| change(model, f, model.frames[f].section, s))
        .collect();
    Ok(SectionComparison {
        members: all.list.len(),
        differences,
        no_passing,
        notes: all.notes,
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
