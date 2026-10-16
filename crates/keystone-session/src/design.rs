//! Member design in a session: the design settings saved with the model, the
//! last steel and concrete runs, the background design job and the
//! serviceability (deflection, storey drift) results.
//!
//! A run is valid while the analysis results it used are: it records the
//! session's `results_rev` and [`Session::valid_run`] compares it.

use crate::{Session, next_revision};
use keystone_core::{FrameId, MaterialKind, Model, ResultSource};
use keystone_design::common::member_rows::{MemberRow, concrete_rows, steel_code_label, steel_rows};
use keystone_design::common::serviceability::settings::{DeflectionInputs, DriftInputs, run_deflection_check, run_drift_check};
use keystone_design::common::serviceability::{DriftCheck, MemberDeflection};
use keystone_design::common::trace::CheckTrace;
use keystone_design::{CheckStatus, CodeProfile, ConcreteResults, DesignSettings, SteelCheckResults, Traces};
use keystone_solver::AnalysisResults;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// Steel or concrete frame design.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DesignKind {
    Steel,
    Concrete,
}

impl DesignKind {
    pub const ALL: [DesignKind; 2] = [Self::Steel, Self::Concrete];

    pub fn title(self) -> &'static str {
        match self {
            Self::Steel => "Steel frame design",
            Self::Concrete => "Concrete frame design",
        }
    }

    pub fn noun(self) -> &'static str {
        match self {
            Self::Steel => "steel",
            Self::Concrete => "concrete",
        }
    }

    /// The material this design checks.
    pub fn material(self) -> MaterialKind {
        match self {
            Self::Steel => MaterialKind::Steel,
            Self::Concrete => MaterialKind::Concrete,
        }
    }
}

/// The member checks of one run.
#[derive(Debug, Clone)]
pub enum RunOutput {
    Steel(SteelCheckResults),
    Concrete(ConcreteResults),
}

impl RunOutput {
    /// The kept calculation record of the k-th member.
    fn trace(&self, k: usize) -> Option<&CheckTrace> {
        match self {
            RunOutput::Steel(v) => v.trace(k),
            RunOutput::Concrete(v) => v.trace(k),
        }
    }
}

/// A finished design run.
#[derive(Debug, Clone)]
pub struct DesignRun {
    pub kind: DesignKind,
    /// `Session::results_rev` of the analysis results the run used.
    pub results_rev: u64,
    /// Settings the run used (check sheets re-trace with them).
    pub settings: DesignSettings,
    pub sources: Vec<ResultSource>,
    /// Code and basis, e.g. "AISC 360-16 LRFD".
    pub code: String,
    /// The full standard the run used, as stamped on check sheets and the
    /// design results table: "AISC 360-16 LRFD",
    /// "EN 1993-1-1:2005 + NDPs: recommended".
    pub standard: String,
    /// The member results. A whole-model run ([`run_design`]) keeps no
    /// calculation records ([`Traces::Skip`]); [`DesignRun::trace`] rebuilds
    /// one when it is needed.
    pub output: RunOutput,
    pub rows: Vec<MemberRow>,
    index: HashMap<FrameId, usize>,
    pub elapsed_ms: f64,
    traces: Traces,
}

impl DesignRun {
    /// A run from its parts (indexes the rows by frame).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        kind: DesignKind,
        results_rev: u64,
        settings: DesignSettings,
        sources: Vec<ResultSource>,
        code: String,
        output: RunOutput,
        rows: Vec<MemberRow>,
        elapsed_ms: f64,
    ) -> Self {
        let index = rows.iter().enumerate().map(|(k, r)| (r.frame, k)).collect();
        let standard = match kind {
            DesignKind::Steel => settings.steel_label(),
            DesignKind::Concrete => settings.concrete_label(),
        };
        Self { kind, results_rev, settings, sources, code, standard, output, rows, index, elapsed_ms, traces: Traces::Keep }
    }

    /// Marks the output as made without calculation records ([`Traces::Skip`]).
    pub fn without_traces(mut self) -> Self {
        self.traces = Traces::Skip;
        self
    }

    pub fn row(&self, frame: FrameId) -> Option<&MemberRow> {
        self.index.get(&frame).map(|&k| &self.rows[k])
    }

    /// The calculation record of a member as the engine returned it, or,
    /// when the run did not keep records, the record of designing that member
    /// again with the run's settings and result sources: the same record
    /// ([`Traces`]). `model` and `results` must be those the run used (true
    /// while the run is valid, [`Session::valid_run`]).
    pub fn trace(&self, model: &Model, results: &AnalysisResults, frame: FrameId) -> Option<Cow<'_, CheckTrace>> {
        let k = *self.index.get(&frame)?;
        if let Some(t) = self.output.trace(k) {
            return Some(Cow::Borrowed(t));
        }
        if self.traces.keep() {
            return None;
        }
        let again = match self.kind {
            DesignKind::Steel => {
                RunOutput::Steel(keystone_design::check_steel_frame(model, frame, results, &self.sources, &self.settings.steel))
            }
            DesignKind::Concrete => RunOutput::Concrete(keystone_design::design_concrete_frame(
                model,
                frame,
                results,
                &self.sources,
                self.settings.concrete_edition(),
                &self.settings.concrete,
            )),
        };
        again.trace(0).cloned().map(Cow::Owned)
    }

    /// Section and design actions of a concrete column (interaction diagram).
    pub fn column_interaction(&self, frame: FrameId) -> Option<&keystone_design::concrete::ColumnInteraction> {
        let k = *self.index.get(&frame)?;
        match &self.output {
            RunOutput::Concrete(v) => v.column_interaction(k),
            RunOutput::Steel(_) => None,
        }
    }

    /// Counts of (passed, overstressed, not supported or without results).
    pub fn counts(&self) -> (usize, usize, usize) {
        let pass = self.rows.iter().filter(|r| r.status == CheckStatus::Pass).count();
        let over = self.rows.iter().filter(|r| r.status == CheckStatus::Overstressed).count();
        (pass, over, self.rows.len() - pass - over)
    }

    /// Largest governing ratio of the checked members.
    pub fn max_ratio(&self) -> Option<(f64, FrameId)> {
        self.rows.iter().filter_map(|r| Some((r.color_ratio?, r.frame))).max_by(|a, b| a.0.total_cmp(&b.0))
    }
}

/// Runs a design (on the calling thread; the members are checked in
/// parallel). The run keeps no calculation records: [`DesignRun::trace`]
/// rebuilds the record of a member when it is needed, which saves about
/// 50 kB per member.
pub fn run_design(kind: DesignKind, model: &Model, results: &AnalysisResults, results_rev: u64, settings: &DesignSettings) -> DesignRun {
    let t0 = Instant::now();
    let (sources, code, output, rows) = match kind {
        DesignKind::Steel => {
            let sources = settings.steel_sources(model);
            let checks = keystone_design::check_steel_model_with(model, results, &sources, &settings.steel, Traces::Skip);
            let rows = steel_rows(&checks);
            (sources, steel_code_label(settings), RunOutput::Steel(checks), rows)
        }
        DesignKind::Concrete => {
            let sources = settings.concrete_sources(model);
            let designs = keystone_design::design_concrete_model_with(
                model,
                results,
                &sources,
                settings.concrete_edition(),
                &settings.concrete,
                Traces::Skip,
            );
            let rows = concrete_rows(&designs, settings);
            (sources, settings.concrete_code.label().to_string(), RunOutput::Concrete(designs), rows)
        }
    };
    DesignRun::new(kind, results_rev, settings.clone(), sources, code, output, rows, t0.elapsed().as_secs_f64() * 1e3).without_traces()
}

/// Number of frames whose material is designed by `kind`.
pub fn member_count(model: &Model, kind: DesignKind) -> usize {
    model
        .frames
        .values()
        .filter(|f| model.sections.get(f.section).and_then(|s| model.materials.get(s.material)).is_some_and(|m| m.kind == kind.material()))
        .count()
}

/// Counts and the largest ratio of a set of member rows (first member wins a tie).
#[derive(Debug, Clone, PartialEq)]
pub struct RowSummary {
    /// Members within the implemented scope with results.
    pub checked: usize,
    pub failing: usize,
    /// Members outside the implemented scope or without results.
    pub not_checked: usize,
    /// Largest ratio and the row it belongs to.
    pub max: Option<(f64, usize)>,
}

impl RowSummary {
    pub fn of(rows: &[MemberRow]) -> Self {
        let mut max: Option<(f64, usize)> = None;
        for (k, r) in rows.iter().enumerate() {
            if let Some(v) = r.color_ratio {
                if max.is_none_or(|m| v > m.0) {
                    max = Some((v, k));
                }
            }
        }
        let checked = rows.iter().filter(|r| r.is_checked()).count();
        let failing = rows.iter().filter(|r| r.status == CheckStatus::Overstressed).count();
        Self { checked, failing, not_checked: rows.len() - checked, max }
    }
}

/// Why a design was not run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DesignError {
    #[error("a design is already running")]
    Busy,
    #[error("the model has no frames of this material")]
    NoMembers,
    #[error("the model has not been analysed")]
    NotAnalysed,
    #[error("no design combinations or static cases")]
    NoSources,
}

/// Outcome of [`Session::start_design`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesignStart {
    /// The design runs in the background, checking this many members.
    Started { members: usize },
    /// There were no results: the analysis runs (or was already running) and
    /// the design waits for it ([`Session::design_to_start`]).
    WaitingForAnalysis,
    Refused(DesignError),
}

/// Outcome of [`Session::poll_design`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesignPoll {
    /// No design is running.
    Idle,
    Running,
    /// The run of `kind` arrived and is stored in the session.
    Finished { kind: DesignKind, elapsed: Duration },
    /// The worker stopped without a result.
    Stopped,
}

/// Why a serviceability check was not run.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ServiceError {
    #[error("run the analysis first")]
    NotAnalysed,
    /// The inputs select nothing to check (the message says what to change).
    #[error("{0}")]
    Inputs(String),
}

struct DesignJob {
    kind: DesignKind,
    rx: Receiver<DesignRun>,
    started: Instant,
}

/// Design settings, runs, the running job and serviceability results.
#[derive(Default)]
pub struct DesignSession {
    /// Saved with the model.
    pub settings: DesignSettings,
    pub steel: Option<DesignRun>,
    pub concrete: Option<DesignRun>,
    job: Option<DesignJob>,
    /// Design to start once the analysis started for it has finished.
    queued: Option<DesignKind>,
    /// Changes whenever a run arrives or is cleared.
    pub rev: u64,
    /// Deflection check results with the results revision they belong to.
    pub deflections: Option<(u64, Vec<MemberDeflection>)>,
    /// Storey drift results with the results revision they belong to.
    pub drift: Option<(u64, DriftCheck)>,
}

impl DesignSession {
    pub fn is_running(&self) -> bool {
        self.job.is_some()
    }

    /// The design waiting for the analysis or running now.
    pub fn busy_with(&self) -> Option<DesignKind> {
        self.job.as_ref().map(|j| j.kind).or(self.queued)
    }

    pub fn run_of(&self, kind: DesignKind) -> Option<&DesignRun> {
        match kind {
            DesignKind::Steel => self.steel.as_ref(),
            DesignKind::Concrete => self.concrete.as_ref(),
        }
    }

    pub fn slot(&mut self, kind: DesignKind) -> &mut Option<DesignRun> {
        match kind {
            DesignKind::Steel => &mut self.steel,
            DesignKind::Concrete => &mut self.concrete,
        }
    }

    /// Code and basis the design of `kind` uses, e.g. "AISC 360-16 LRFD".
    pub fn code_label(&self, kind: DesignKind) -> String {
        match kind {
            DesignKind::Steel => steel_code_label(&self.settings),
            DesignKind::Concrete => self.settings.concrete_code.label().to_string(),
        }
    }

    /// Every selected code and edition (for reports) with notes on
    /// superseded editions ([`CodeProfile::warnings`]).
    pub fn code_profile(&self) -> CodeProfile {
        self.settings.code_profile()
    }

    /// The result sources the design of `kind` uses.
    pub fn sources(&self, model: &Model, kind: DesignKind) -> Vec<ResultSource> {
        match kind {
            DesignKind::Steel => self.settings.steel_sources(model),
            DesignKind::Concrete => self.settings.concrete_sources(model),
        }
    }
}

impl Session {
    /// The run of `kind` if it belongs to the current analysis results.
    pub fn valid_run(&self, kind: DesignKind) -> Option<&DesignRun> {
        self.results.as_ref()?;
        self.design.run_of(kind).filter(|r| r.results_rev == self.results_rev)
    }

    /// Valid runs, steel first.
    pub fn valid_runs(&self) -> impl Iterator<Item = &DesignRun> {
        DesignKind::ALL.into_iter().filter_map(|k| self.valid_run(k))
    }

    /// The design row of a frame (steel first, then concrete).
    pub fn row_of(&self, frame: FrameId) -> Option<(&DesignRun, &MemberRow)> {
        self.valid_runs().find_map(|r| r.row(frame).map(|row| (r, row)))
    }

    /// Checks the members of `kind` on the calling thread with the current
    /// results and settings, and keeps the run.
    pub fn run_design(&mut self, kind: DesignKind) -> Result<&DesignRun, DesignError> {
        if member_count(&self.model, kind) == 0 {
            return Err(DesignError::NoMembers);
        }
        let results = self.results.clone().ok_or(DesignError::NotAnalysed)?;
        if self.design.sources(&self.model, kind).is_empty() {
            return Err(DesignError::NoSources);
        }
        let run = run_design(kind, &self.model, &results, self.results_rev, &self.design.settings);
        self.design.rev = next_revision();
        Ok(self.design.slot(kind).insert(run))
    }

    /// Starts the design of `kind` on a worker thread; without results the
    /// analysis starts first and the design waits for it. `notify` runs on
    /// the worker thread when the started job (analysis or design) finishes.
    pub fn start_design(&mut self, kind: DesignKind, notify: impl FnOnce() + Send + 'static) -> DesignStart {
        if self.design.job.is_some() {
            return DesignStart::Refused(DesignError::Busy);
        }
        let members = member_count(&self.model, kind);
        if members == 0 {
            return DesignStart::Refused(DesignError::NoMembers);
        }
        if self.results.is_none() {
            if self.job.is_none() {
                self.start_analysis(notify);
            }
            self.design.queued = Some(kind);
            return DesignStart::WaitingForAnalysis;
        }
        if self.design.sources(&self.model, kind).is_empty() {
            return DesignStart::Refused(DesignError::NoSources);
        }
        let Some(results) = self.results.clone() else { return DesignStart::Refused(DesignError::NotAnalysed) };
        let model = self.model.clone();
        let settings = self.design.settings.clone();
        let rev = self.results_rev;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let run = run_design(kind, &model, &results, rev, &settings);
            let _ = tx.send(run);
            notify();
        });
        self.design.queued = None;
        self.design.job = Some(DesignJob { kind, rx, started: Instant::now() });
        DesignStart::Started { members }
    }

    /// The design waiting for the analysis, once that has finished with
    /// results (start it with [`Session::start_design`]). Forgets it when
    /// the analysis failed.
    pub fn design_to_start(&mut self) -> Option<DesignKind> {
        let kind = self.design.queued?;
        if self.job.is_some() {
            return None;
        }
        if self.results.is_some() {
            return Some(kind);
        }
        // The analysis failed: nothing to design.
        self.design.queued = None;
        None
    }

    /// Picks up a finished background design.
    pub fn poll_design(&mut self) -> DesignPoll {
        let Some(job) = &self.design.job else { return DesignPoll::Idle };
        match job.rx.try_recv() {
            Ok(run) => {
                let (kind, elapsed) = (job.kind, job.started.elapsed());
                self.design.job = None;
                *self.design.slot(kind) = Some(run);
                self.design.rev = next_revision();
                DesignPoll::Finished { kind, elapsed }
            }
            Err(TryRecvError::Empty) => DesignPoll::Running,
            Err(TryRecvError::Disconnected) => {
                self.design.job = None;
                DesignPoll::Stopped
            }
        }
    }

    /// Removes the run of `kind`.
    pub fn clear_design(&mut self, kind: DesignKind) {
        *self.design.slot(kind) = None;
        self.design.rev = next_revision();
    }

    /// Runs the deflection check with `inputs` and keeps the results.
    pub fn check_deflections(&mut self, inputs: &DeflectionInputs) -> Result<&[MemberDeflection], ServiceError> {
        let results = self.results.clone().ok_or(ServiceError::NotAnalysed)?;
        let checks = run_deflection_check(&self.model, &results, inputs).map_err(ServiceError::Inputs)?;
        Ok(&self.design.deflections.insert((self.results_rev, checks)).1)
    }

    /// Runs the storey drift check with `inputs` and keeps the results.
    pub fn check_drift(&mut self, inputs: &DriftInputs) -> Result<&DriftCheck, ServiceError> {
        let results = self.results.clone().ok_or(ServiceError::NotAnalysed)?;
        let check = run_drift_check(&self.model, &results, inputs).map_err(ServiceError::Inputs)?;
        Ok(&self.design.drift.insert((self.results_rev, check)).1)
    }

    /// Deflection results of the current analysis.
    pub fn deflections(&self) -> Option<&[MemberDeflection]> {
        self.results.as_ref()?;
        let (rev, r) = self.design.deflections.as_ref()?;
        (*rev == self.results_rev).then_some(r.as_slice())
    }

    /// Storey drift results of the current analysis.
    pub fn drift_check(&self) -> Option<&DriftCheck> {
        self.results.as_ref()?;
        let (rev, c) = self.design.drift.as_ref()?;
        (*rev == self.results_rev).then_some(c)
    }
}
