//! Keystone engine for Swift (iPad / iOS), exported with UniFFI.
//!
//! The model, its design settings and its analysis results stay inside Rust
//! in a [`KeystoneModel`] object, which wraps a
//! [`keystone_session::Session`] (the same session the desktop app and the
//! command line use); Swift receives small summaries ([`ModelSummary`],
//! [`AnalysisSummary`], [`DesignSummary`]) and, for comparisons, the full
//! results as JSON. All values are SI (N, m, s).
//!
//! Nothing here is Apple-specific: the crate builds and is tested on every
//! platform as part of the workspace; `apps/ipad/build-engine.sh` builds it
//! as a static library for the iOS device and simulator.

use keystone_core::{Model, templates};
use keystone_design::DesignSettings;
use keystone_session::Session;
use keystone_session::design::{DesignError, DesignKind, RowSummary};
use keystone_solver::{AnalysisError, AnalysisResults};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

uniffi::setup_scaffolding!();

/// Errors returned to Swift (as `EngineError` with a message).
#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum EngineError {
    /// The model text could not be read.
    #[error("{0}")]
    InvalidModel(String),
    /// Unknown template name.
    #[error("unknown template '{0}'")]
    UnknownTemplate(String),
    /// The analysis failed (unstable model, bad input, ...).
    #[error("{0}")]
    Analysis(String),
    /// Results were requested before an analysis was run.
    #[error("the model has not been analysed")]
    NotAnalysed,
}

/// Counts describing a model.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ModelSummary {
    pub title: String,
    pub joints: u64,
    pub frames: u64,
    pub areas: u64,
    pub load_cases: u64,
    pub combinations: u64,
    pub materials: u64,
    pub frame_sections: u64,
}

/// Global base reaction of one static result source (N).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BaseReaction {
    /// Case or combination name ("Max"/"Min" appended for envelopes).
    pub source: String,
    pub fx: f64,
    pub fy: f64,
    pub fz: f64,
}

/// Summary of one linear analysis run.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AnalysisSummary {
    pub equations: u64,
    /// Largest joint translation (vector length, m) over every static source.
    pub max_displacement: f64,
    pub max_displacement_joint: String,
    pub max_displacement_source: String,
    pub base_reactions: Vec<BaseReaction>,
    /// First periods (s) of the first modal case, at most six.
    pub periods: Vec<f64>,
    pub warnings: Vec<String>,
    /// Solver time reported by the engine (assembly, factorisation, recovery), ms.
    pub solver_ms: f64,
    /// Wall time of the whole call, ms.
    pub total_ms: f64,
}

/// Summary of the steel and concrete member design with the saved settings.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DesignSummary {
    /// Steel code label, `None` when the model has no steel members.
    pub steel_code: Option<String>,
    /// Concrete code label, `None` when the model has no concrete members.
    pub concrete_code: Option<String>,
    pub members_checked: u64,
    pub failing: u64,
    /// Members outside the implemented scope or without results.
    pub not_checked: u64,
    pub max_ratio: Option<f64>,
    pub max_ratio_member: Option<String>,
    /// Time of the analysis run first because there were no results (0 when reused), ms.
    pub analysis_ms: f64,
    /// Time of the design checks, ms.
    pub design_ms: f64,
}

/// A model with its design settings and (after `run_analysis`) its results.
#[derive(uniffi::Object)]
pub struct KeystoneModel {
    session: Mutex<Session>,
}

/// Names accepted by [`model_from_template`].
#[uniffi::export]
pub fn template_names() -> Vec<String> {
    ["beam", "portal", "truss", "building", "slab"]
        .map(String::from)
        .to_vec()
}

/// Version of the engine crates.
#[uniffi::export]
pub fn engine_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Reads a `.ksm` model file's text (with its saved design settings).
#[uniffi::export]
pub fn load_model(json: String) -> Result<Arc<KeystoneModel>, EngineError> {
    let session =
        Session::from_document_str(&json).map_err(|e| EngineError::InvalidModel(e.to_string()))?;
    Ok(KeystoneModel::new(session))
}

/// Builds a model from a template, with the same dimensions as `keystone new`.
#[uniffi::export]
pub fn model_from_template(name: String) -> Result<Arc<KeystoneModel>, EngineError> {
    let model = template(&name).ok_or(EngineError::UnknownTemplate(name))?;
    Ok(KeystoneModel::new(Session::with_design(
        model,
        DesignSettings::default(),
    )))
}

/// The template models of the command line `keystone new <template>`.
pub fn template(name: &str) -> Option<Model> {
    Some(keystone_session::with_code_combinations(match name {
        "beam" => templates::continuous_beam(&[6.0, 8.0, 6.0]),
        "portal" => templates::portal_frame_2d(3, 6.0, 4, 3.5),
        "truss" => templates::pratt_truss_2d(8, 3.0, 3.0),
        "slab" => templates::slab_building(3, 6.0, 2, 5.0, 3, 3.5, 4),
        "building" => templates::space_frame(3, 6.0, 3, 6.0, 5, 3.5),
        _ => return None,
    }))
}

impl KeystoneModel {
    fn new(session: Session) -> Arc<Self> {
        Arc::new(Self {
            session: Mutex::new(session),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Session> {
        // A panic while holding the lock leaves consistent data (results are replaced whole).
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The analysis error with its likely cause and what to do, as one paragraph.
fn analysis_error(model: &keystone_core::Model, e: AnalysisError) -> EngineError {
    EngineError::Analysis(e.message(model).full_text())
}

fn ms_since(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

#[uniffi::export]
impl KeystoneModel {
    /// Counts of joints, frames, areas, cases, ...
    pub fn summary(&self) -> ModelSummary {
        let s = self.lock();
        let m = &s.model;
        ModelSummary {
            title: m.title.clone(),
            joints: m.joints.len() as u64,
            frames: m.frames.len() as u64,
            areas: m.areas.len() as u64,
            load_cases: m.cases.len() as u64,
            combinations: m.combos.len() as u64,
            materials: m.materials.len() as u64,
            frame_sections: m.sections.len() as u64,
        }
    }

    /// Runs every load case and combination; the results stay in the model object.
    pub fn run_analysis(&self) -> Result<AnalysisSummary, EngineError> {
        let start = Instant::now();
        let mut s = self.lock();
        let results = match s.analyze() {
            Ok(r) => r,
            Err(e) => return Err(analysis_error(&s.model, e)),
        };
        let mut summary = analysis_summary(&s.model, &results);
        summary.total_ms = ms_since(start);
        Ok(summary)
    }

    /// Steel and concrete member design with the design settings saved in the
    /// model file (defaults when it has none). Analyses first if needed.
    pub fn run_design(&self) -> Result<DesignSummary, EngineError> {
        let mut s = self.lock();
        let mut analysis_ms = 0.0;
        if s.results.is_none() {
            let t = Instant::now();
            if let Err(e) = s.analyze() {
                return Err(analysis_error(&s.model, e));
            }
            analysis_ms = ms_since(t);
        }
        let t = Instant::now();
        let mut summary = design_summary(&mut s);
        summary.analysis_ms = analysis_ms;
        summary.design_ms = ms_since(t);
        Ok(summary)
    }

    /// The full analysis results as JSON (SI units), the same document as
    /// `keystone run --json` writes.
    pub fn results_json(&self) -> Result<String, EngineError> {
        let s = self.lock();
        let r = s.results.as_ref().ok_or(EngineError::NotAnalysed)?;
        serde_json::to_string(&**r).map_err(|e| EngineError::Analysis(e.to_string()))
    }
}

fn analysis_summary(m: &Model, r: &AnalysisResults) -> AnalysisSummary {
    let mut max_displacement = 0.0;
    let mut joint = String::new();
    let mut source = String::new();
    let mut base_reactions = Vec::new();
    for (src, name) in keystone_io::tables::results::static_sources(m, r) {
        let Some((max, min)) = r.envelope(src) else {
            continue;
        };
        let sides: &[(&str, _)] = if r.is_envelope(src) {
            &[(" Max", max), (" Min", min)]
        } else {
            &[("", max)]
        };
        for (suffix, res) in sides {
            let label = format!("{name}{suffix}");
            for (id, d) in &res.displacements {
                let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                if len > max_displacement {
                    max_displacement = len;
                    joint = m.joints.name_of(*id).to_string();
                    source = label.clone();
                }
            }
            let b = res.base_reaction;
            base_reactions.push(BaseReaction {
                source: label,
                fx: b[0],
                fy: b[1],
                fz: b[2],
            });
        }
    }
    let periods = m
        .cases
        .ids()
        .find_map(|id| r.modal(id))
        .map(|modal| modal.modes.iter().take(6).map(|mode| mode.period).collect())
        .unwrap_or_default();
    AnalysisSummary {
        equations: r.stats.equations as u64,
        max_displacement,
        max_displacement_joint: joint,
        max_displacement_source: source,
        base_reactions,
        periods,
        warnings: r.warnings.iter().map(|w| w.full_text()).collect(),
        solver_ms: r.stats.elapsed_ms,
        total_ms: 0.0,
    }
}

/// Steel then concrete design with the session's settings and results.
fn design_summary(s: &mut Session) -> DesignSummary {
    let mut out = DesignSummary {
        steel_code: None,
        concrete_code: None,
        members_checked: 0,
        failing: 0,
        not_checked: 0,
        max_ratio: None,
        max_ratio_member: None,
        analysis_ms: 0.0,
        design_ms: 0.0,
    };
    for kind in DesignKind::ALL {
        let code = match s.run_design(kind) {
            Ok(run) => {
                let sum = RowSummary::of(&run.rows);
                out.members_checked += sum.checked as u64;
                out.not_checked += sum.not_checked as u64;
                out.failing += sum.failing as u64;
                if let Some((v, k)) = sum.max {
                    if out.max_ratio.is_none_or(|best| v > best) {
                        out.max_ratio = Some(v);
                        out.max_ratio_member = Some(run.rows[k].frame_name.clone());
                    }
                }
                Some(run.code.clone())
            }
            // Members but nothing to check them for: the code is still reported.
            Err(DesignError::NoSources) => Some(s.design.code_label(kind)),
            Err(_) => None,
        };
        match kind {
            DesignKind::Steel => out.steel_code = code,
            DesignKind::Concrete => out.concrete_code = code,
        }
    }
    out
}
