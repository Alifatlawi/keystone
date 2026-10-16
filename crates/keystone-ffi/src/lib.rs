//! Keystone engine for Swift (iPad / iOS), exported with UniFFI.
//!
//! The model and its analysis results stay inside Rust in a [`KeystoneModel`]
//! object; Swift receives small summaries ([`ModelSummary`],
//! [`AnalysisSummary`], [`DesignSummary`]) and, for comparisons, the full
//! results as JSON. All values are SI (N, m, s).
//!
//! Nothing here is Apple-specific: the crate builds and is tested on every
//! platform as part of the workspace; `apps/ipad/build-engine.sh` builds it
//! as a static library for the iOS device and simulator.

use keystone_core::{MaterialKind, Model, ResultSource, templates};
use keystone_design::common::member_rows::{MemberRow, concrete_rows, steel_code_label, steel_rows};
use keystone_design::{CheckStatus, DesignSettings};
use keystone_solver::AnalysisResults;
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

struct State {
    model: Model,
    design: DesignSettings,
    results: Option<AnalysisResults>,
}

/// A model with its design settings and (after `run_analysis`) its results.
#[derive(uniffi::Object)]
pub struct KeystoneModel {
    state: Mutex<State>,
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
    let doc = keystone_io::document_from_str(&json)
        .map_err(|e| EngineError::InvalidModel(e.to_string()))?;
    Ok(KeystoneModel::new(doc.model, doc.design))
}

/// Builds a model from a template, with the same dimensions as `keystone new`.
#[uniffi::export]
pub fn model_from_template(name: String) -> Result<Arc<KeystoneModel>, EngineError> {
    let model = template(&name).ok_or(EngineError::UnknownTemplate(name))?;
    Ok(KeystoneModel::new(model, DesignSettings::default()))
}

/// The template models of the command line `keystone new <template>`.
pub fn template(name: &str) -> Option<Model> {
    Some(match name {
        "beam" => templates::continuous_beam(&[6.0, 8.0, 6.0]),
        "portal" => templates::portal_frame_2d(3, 6.0, 4, 3.5),
        "truss" => templates::pratt_truss_2d(8, 3.0, 3.0),
        "slab" => templates::slab_building(3, 6.0, 2, 5.0, 3, 3.5, 4),
        "building" => templates::space_frame(3, 6.0, 3, 6.0, 5, 3.5),
        _ => return None,
    })
}

impl KeystoneModel {
    fn new(model: Model, design: DesignSettings) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                model,
                design,
                results: None,
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A panic while holding the lock leaves consistent data (results are replaced whole).
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn analyse(model: &Model) -> Result<AnalysisResults, EngineError> {
    keystone_solver::analyze(model).map_err(|e| EngineError::Analysis(e.to_string()))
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
        let results = analyse(&s.model)?;
        let mut summary = analysis_summary(&s.model, &results);
        s.results = Some(results);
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
            s.results = Some(analyse(&s.model)?);
            analysis_ms = ms_since(t);
        }
        let t = Instant::now();
        let State {
            model,
            design,
            results,
        } = &*s;
        let mut summary = design_summary(model, design, results.as_ref().expect("analysed above"));
        summary.analysis_ms = analysis_ms;
        summary.design_ms = ms_since(t);
        Ok(summary)
    }

    /// The full analysis results as JSON (SI units), the same document as
    /// `keystone run --json` writes.
    pub fn results_json(&self) -> Result<String, EngineError> {
        let s = self.lock();
        let r = s.results.as_ref().ok_or(EngineError::NotAnalysed)?;
        serde_json::to_string(r).map_err(|e| EngineError::Analysis(e.to_string()))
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
        warnings: r.warnings.clone(),
        solver_ms: r.stats.elapsed_ms,
        total_ms: 0.0,
    }
}

fn has_members(m: &Model, kind: MaterialKind) -> bool {
    m.frames.values().any(|f| {
        m.sections
            .get(f.section)
            .and_then(|s| m.materials.get(s.material))
            .is_some_and(|mat| mat.kind == kind)
    })
}

fn design_summary(m: &Model, settings: &DesignSettings, r: &AnalysisResults) -> DesignSummary {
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
    let mut add = |rows: &[MemberRow]| {
        for row in rows {
            if row.is_checked() {
                out.members_checked += 1;
            } else {
                out.not_checked += 1;
            }
            if row.status == CheckStatus::Overstressed {
                out.failing += 1;
            }
            if let Some(v) = row.color_ratio {
                if out.max_ratio.is_none_or(|best| v > best) {
                    out.max_ratio = Some(v);
                    out.max_ratio_member = Some(row.frame_name.clone());
                }
            }
        }
    };
    let mut steel_code = None;
    let mut concrete_code = None;
    if has_members(m, MaterialKind::Steel) {
        steel_code = Some(steel_code_label(settings));
        let sources: Vec<ResultSource> = settings.steel_sources(m);
        if !sources.is_empty() {
            let checks = keystone_design::check_steel_model(m, r, &sources, &settings.steel);
            add(&steel_rows(&checks));
        }
    }
    if has_members(m, MaterialKind::Concrete) {
        concrete_code = Some(settings.concrete_code.label().to_string());
        let sources = settings.concrete_sources(m);
        if !sources.is_empty() {
            let designs = keystone_design::design_concrete_model(
                m,
                r,
                &sources,
                settings.concrete_code,
                &settings.concrete,
            );
            add(&concrete_rows(&designs, settings));
        }
    }
    out.steel_code = steel_code;
    out.concrete_code = concrete_code;
    out
}
