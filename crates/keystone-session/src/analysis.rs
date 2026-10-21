//! Running the analysis: synchronously (command line, iPad) or as a
//! background job polled by an interactive front end.

use crate::{Session, next_revision};
use keystone_solver::{AnalysisError, AnalysisResults};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

/// An analysis running on a worker thread.
pub struct AnalysisJob {
    rx: Receiver<Result<AnalysisResults, AnalysisError>>,
    pub started: Instant,
    /// Model revision being analysed.
    model_rev: u64,
}

impl Session {
    /// True while a background analysis is running.
    pub fn is_analysing(&self) -> bool {
        self.job.is_some()
    }

    /// Analyses the model on the calling thread and keeps the results.
    /// Stale floor loads are regenerated first (an undo step of its own).
    /// The steel design settings supply what the analysis takes from the
    /// code (`SteelDesignSettings::analysis_inputs`: Pns of AISC 360 C2.3).
    pub fn analyze(&mut self) -> Result<Arc<AnalysisResults>, AnalysisError> {
        self.update_floor_loads_if_stale();
        let inputs = self.design.settings.steel.analysis_inputs(&self.model);
        let results = match keystone_solver::analyze_with(&self.model, &inputs) {
            Ok(r) => Arc::new(r),
            Err(e) => {
                self.analysis_error = Some((self.model_rev, e.clone()));
                return Err(e);
            }
        };
        self.set_results(results.clone());
        Ok(results)
    }

    /// The error of the last analysis when it failed on the current model
    /// (`None` after a successful analysis or once the model has changed).
    pub fn analysis_error(&self) -> Option<&AnalysisError> {
        self.analysis_error.as_ref().filter(|(rev, _)| *rev == self.model_rev).map(|(_, e)| e)
    }

    /// Makes `results` the session's analysis results (new results revision).
    pub fn set_results(&mut self, results: Arc<AnalysisResults>) {
        self.analysis_error = None;
        self.results = Some(results);
        self.results_rev = next_revision();
        self.analysed_rev = Some(self.model_rev);
    }

    /// Starts the analysis of the current model on a worker thread; `notify`
    /// runs on that thread when it has finished (e.g. to request a repaint).
    /// Returns false (and does nothing) while an analysis is running.
    /// Stale floor loads are regenerated first (an undo step of its own).
    pub fn start_analysis(&mut self, notify: impl FnOnce() + Send + 'static) -> bool {
        if self.job.is_some() {
            return false;
        }
        self.update_floor_loads_if_stale();
        let model = self.model.clone();
        let inputs = self.design.settings.steel.analysis_inputs(&model);
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let result = keystone_solver::analyze_with(&model, &inputs);
            let _ = tx.send(result);
            notify();
        });
        self.job = Some(AnalysisJob { rx, started: Instant::now(), model_rev: self.model_rev });
        true
    }

    /// Picks up a finished background analysis: `None` while it runs (or when
    /// none was started); otherwise its outcome, with successful results
    /// already stored in the session.
    pub fn poll_analysis(&mut self) -> Option<Result<Arc<AnalysisResults>, AnalysisError>> {
        let job = self.job.as_ref()?;
        let result = job.rx.try_recv().ok()?;
        let rev = job.model_rev;
        self.job = None;
        if let Err(e) = &result {
            self.analysis_error = Some((rev, e.clone()));
        }
        Some(result.map(|r| {
            let r = Arc::new(r);
            self.set_results(r.clone());
            // The model may have changed while the analysis ran.
            self.analysed_rev = Some(rev);
            r
        }))
    }
}
