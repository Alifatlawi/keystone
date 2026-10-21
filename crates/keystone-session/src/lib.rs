//! A Keystone editing session: everything a front end (the desktop app, the
//! command line, the iPad bridge, later Python) holds about an open model
//! that is not a screen.
//!
//! A [`Session`] owns
//! * the [`Model`], its file path and the unsaved-changes flag;
//! * the undo history (structurally shared model snapshots with
//!   descriptions, capped at [`Session::history_limit`]);
//! * the selection, as object ids ([`Selection`]);
//! * the analysis results and the background analysis job ([`analysis`]);
//! * the design settings saved with the model, the design runs, the design
//!   job and the serviceability results ([`design`]);
//! * autosave to a recovery file and crash recovery ([`recovery`], off
//!   unless a front end enables it: the desktop app does, the CLI does not).
//!
//! [`review`] reviews the model as a checking engineer would (equilibrium,
//! load sanity, mass and modes, stability, hand checks, hygiene) and builds
//! the design criteria and assumptions record ([`Session::model_review`],
//! [`Session::design_basis`]).
//!
//! [`openings`] adds polygon areas (any number of corners, checked and
//! meshed automatically) and openings ([`Session::add_opening`],
//! [`Session::add_opening_in_areas`]).
//!
//! [`profile`] builds the anonymised performance report of the open model
//! (counts and timings of the last analysis and design runs).
//!
//! Every change to the model goes through the session: [`Session::edit`]
//! applies a closure as one undoable step with a description, and the named
//! commands in [`commands`] (delete, assign, join, member sets, …) and the
//! seismic, wind and snow load commands ([`Session::generate_seismic_loads`],
//! [`Session::generate_wind_loads`], [`Session::generate_snow_loads`]) and the floor load area commands
//! ([`Session::add_load_areas`], updated automatically before an analysis
//! when stale) are built on it, as are the group and saved-selection
//! commands ([`Session::create_group`], [`Session::save_selection_rule`], …;
//! selecting by a group or a rule changes only the selection, which is not
//! an undo step). Undo and redo ([`Session::undo`],
//! [`Session::redo`], [`Session::jump_to`]) restore snapshots. Each returns a [`Changed`] that
//! says what happened, so every front end reports, invalidates and marks the
//! model dirty the same way.
//!
//! The session never depends on a UI toolkit: background jobs take a plain
//! `notify` callback (the desktop passes "repaint"), and it builds for iOS.

pub mod analysis;
mod area_edges;
pub mod commands;
pub mod constraints;
pub mod definitions;
pub mod demo;
pub mod design;
mod earth;
mod floor_loads;
pub mod freshness;
mod groups;
mod history;
pub mod modelling;
mod named_sets;
pub mod openings;
mod pattern_live;
mod project;
pub mod profile;
pub mod recovery;
pub mod review;
mod seismic;
mod result_lines;
mod selection;
mod snow;
mod storeys;
pub mod supports;
mod wind;

pub use analysis::AnalysisJob;
pub use commands::{CommandError, CommandResult};
pub use constraints::ConstraintAssign;
pub use definitions::CopyOptions;
pub use design::{DesignKind, DesignRun, DesignSession, RunOutput};
pub use earth::EarthGenerated;
pub use floor_loads::FloorLoadsUpdated;
pub use groups::SelectMode;
pub use history::{Changed, HistoryInfo};
pub use modelling::LabelTargets;
pub use openings::OpeningShape;
pub use pattern_live::PatternLiveGenerated;
pub use recovery::{Autosave, AutosaveEvent, Recovery, RecoveryCheck};
pub use review::{DesignBasis, ModelReview, ReviewItem, ReviewOptions};
pub use seismic::SeismicGenerated;
pub use selection::Selection;
pub use snow::SnowGenerated;
pub use storeys::ObjectMark;
pub use supports::ReleaseCommand;
pub use wind::WindGenerated;
/// New models from templates get their code combinations here (see
/// `keystone_core::templates`).
pub use keystone_loads::combinations::with_code_combinations;

use keystone_core::{Model, UnitSystem};
use keystone_design::DesignSettings;
use keystone_io::IoError;
use keystone_solver::AnalysisResults;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Default number of undo steps kept (see [`Session::history_limit`]).
pub const DEFAULT_HISTORY_LIMIT: usize = 1000;

static REVISION: AtomicU64 = AtomicU64::new(1);

/// A process-wide unique revision number (for change tracking by views and caches).
pub fn next_revision() -> u64 {
    REVISION.fetch_add(1, Ordering::Relaxed)
}

/// An open model with its history, selection, results and design state.
pub struct Session {
    pub model: Model,
    /// File the model was opened from or last saved to.
    pub path: Option<PathBuf>,
    /// Unsaved changes.
    pub dirty: bool,
    /// Undo history: states before `position` can be undone to, states after
    /// it redone. Never empty.
    history: std::collections::VecDeque<history::Snapshot>,
    position: usize,
    /// Maximum number of undo steps kept; older ones are dropped
    /// (`usize::MAX` keeps everything).
    pub history_limit: usize,
    pub selection: Selection,
    /// Results of the last analysis; cleared by any edit.
    pub results: Option<Arc<AnalysisResults>>,
    /// The analysis running in the background.
    pub job: Option<AnalysisJob>,
    /// Error of the last analysis with the model revision it ran on (see
    /// [`Session::analysis_error`]).
    analysis_error: Option<(u64, keystone_solver::AnalysisError)>,
    /// Changes whenever the model is replaced or edited.
    pub model_rev: u64,
    /// Changes whenever new analysis results arrive.
    pub results_rev: u64,
    /// The model revision the last analysis results describe (kept when an
    /// edit discards them, so front ends can say the results are out of
    /// date; see [`freshness`]).
    analysed_rev: Option<u64>,
    /// Changes whenever the whole model is replaced (new / open).
    pub generation: u64,
    /// Design settings (saved with the model), runs, job and serviceability results.
    pub design: DesignSession,
    /// Recovery-file settings and the background writer (see [`recovery`]).
    pub autosave: Autosave,
    /// The front end's workspace saved with the model (the desktop app:
    /// saved views, guide lines, the work plane), opaque to the engine;
    /// `None` writes nothing, so files without one are unchanged. Set it
    /// with [`Session::set_workspace`].
    pub workspace: Option<serde_json::Value>,
    /// The group that new drawn objects join (RFEM's current layer); `None`
    /// adds them to no group. Not saved with the model. See
    /// [`Session::set_current_group`].
    pub current_group: Option<keystone_core::GroupId>,
    /// The last edit refused because it would change objects of a locked
    /// group (see [`Session::take_lock_refusal`]).
    lock_refusal: Option<keystone_core::groups::LockViolation>,
}

impl Session {
    /// A session on `model` (not yet saved to a file).
    pub fn new(model: Model) -> Self {
        Self {
            model: model.clone(),
            path: None,
            dirty: false,
            history: std::collections::VecDeque::from([history::Snapshot { description: "Initial model".into(), model }]),
            position: 0,
            history_limit: DEFAULT_HISTORY_LIMIT,
            selection: Selection::default(),
            results: None,
            job: None,
            analysis_error: None,
            model_rev: next_revision(),
            results_rev: next_revision(),
            analysed_rev: None,
            generation: next_revision(),
            design: DesignSession::default(),
            autosave: Autosave::default(),
            workspace: None,
            current_group: None,
            lock_refusal: None,
        }
    }

    /// A session on a model file and the design settings saved in it.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, IoError> {
        let path = path.as_ref();
        let doc = keystone_io::load_document(path)?;
        let mut s = Self::new(Model::default());
        s.replace_model(doc.model, Some(path.to_path_buf()));
        s.design.settings = doc.design;
        s.workspace = doc.workspace;
        Ok(s)
    }

    /// A session on a model read from `.ksm` text (with its design settings
    /// and workspace).
    pub fn from_document_str(text: &str) -> Result<Self, IoError> {
        let doc = keystone_io::document_from_str(text)?;
        let mut s = Self::with_design(doc.model, doc.design);
        s.workspace = doc.workspace;
        Ok(s)
    }

    /// Replaces the front end's workspace; a change is an unsaved change of
    /// the model file (not an undo step). Returns true when it changed.
    pub fn set_workspace(&mut self, workspace: Option<serde_json::Value>) -> bool {
        if self.workspace == workspace {
            return false;
        }
        self.workspace = workspace;
        self.dirty = true;
        true
    }

    /// A session on `model` with the given design settings.
    pub fn with_design(model: Model, settings: DesignSettings) -> Self {
        let mut s = Self::new(model);
        s.design.settings = settings;
        s
    }

    /// Replaces the whole model (new / open): history, selection, results and
    /// design state start afresh; the history limit and autosave settings are
    /// kept. A new model (`path` is `None`) keeps the current display units.
    /// With autosave on, the old model's recovery file is deleted (its
    /// changes were saved or discarded).
    pub fn replace_model(&mut self, model: Model, path: Option<PathBuf>) {
        let autosave = self.autosave_for_replace();
        self.reset(model, path);
        self.autosave = autosave;
    }

    /// [`Session::replace_model`] without touching recovery files.
    fn reset(&mut self, model: Model, path: Option<PathBuf>) {
        let limit = self.history_limit;
        // The new model keeps its own display units (the New model window sets them).
        *self = Self::new(model);
        self.history_limit = limit;
        self.history[0].description = match path.as_ref().and_then(|p| p.file_name()) {
            Some(name) => format!("Opened {}", name.to_string_lossy()),
            None => "New model".into(),
        };
        self.path = path;
    }

    /// Saves the model and its design settings to `path` (which becomes the
    /// session's path) and clears the dirty flag. With autosave on, the
    /// recovery files of the old and the new path are deleted.
    pub fn save_as(&mut self, path: impl AsRef<Path>) -> Result<(), IoError> {
        let path = path.as_ref();
        self.design.settings.prune(&self.model);
        keystone_io::save_document_with(path, &self.model, &self.design.settings, self.workspace.as_ref())?;
        let old = self.recovery_path();
        self.path = Some(path.to_path_buf());
        self.dirty = false;
        self.recovery_after_save(old);
        Ok(())
    }

    /// The model as `.ksm` text, with its design settings.
    pub fn to_document_string(&self) -> Result<String, IoError> {
        keystone_io::document_to_string_with(&self.model, &self.design.settings, self.workspace.as_ref())
    }

    /// File name of the model, or its title when it has no file yet.
    pub fn display_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.model.title.clone())
    }

    pub fn units(&self) -> UnitSystem {
        self.model.display_units
    }

    /// Changes display units without touching undo history or results.
    pub fn set_units(&mut self, units: UnitSystem) {
        if self.model.display_units != units {
            self.model.display_units = units;
            self.dirty = true;
        }
    }

    /// The selection as the core editing operations take it.
    pub fn edit_selection(&self) -> keystone_core::edit::Selection {
        self.selection.to_edit()
    }
}
