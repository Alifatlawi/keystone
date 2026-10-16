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
}

impl Session {
    /// True while a background analysis is running.
    pub fn is_analysing(&self) -> bool {
        self.job.is_some()
    }

    /// Analyses the model on the calling thread and keeps the results.
    /// Stale floor loads are regenerated first (an undo step of its own).
    pub fn analyze(&mut self) -> Result<Arc<AnalysisResults>, AnalysisError> {
        self.update_floor_loads_if_stale();
        let results = Arc::new(keystone_solver::analyze(&self.model)?);
        self.set_results(results.clone());
        Ok(results)
    }

    /// Makes `results` the session's analysis results (new results revision).
    pub fn set_results(&mut self, results: Arc<AnalysisResults>) {
        self.results = Some(results);
        self.results_rev = next_revision();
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
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let result = keystone_solver::analyze(&model);
            let _ = tx.send(result);
            notify();
        });
        self.job = Some(AnalysisJob { rx, started: Instant::now() });
        true
    }

    /// Picks up a finished background analysis: `None` while it runs (or when
    /// none was started); otherwise its outcome, with successful results
    /// already stored in the session.
    pub fn poll_analysis(&mut self) -> Option<Result<Arc<AnalysisResults>, AnalysisError>> {
        let job = self.job.as_ref()?;
        let result = job.rx.try_recv().ok()?;
        self.job = None;
        Some(result.map(|r| {
            let r = Arc::new(r);
            self.set_results(r.clone());
            r
        }))
    }
}
