//! Runs one benchmark model through every stage.
//!
//! The solver exposes a single entry point, `keystone_solver::analyze`, which
//! runs every case of a model. To time the stages separately the model is
//! analysed several times with different case sets (cloning a model is cheap:
//! its storage is shared):
//!
//! | stage        | what is analysed                         | contains                                        |
//! |--------------|------------------------------------------|-------------------------------------------------|
//! | `validate`   | `Model::validate` alone                  | model check                                     |
//! | `prepare`    | no load cases                            | check, DOF map, element properties, frame split |
//! | `static_1`   | the DEAD case only                       | prepare + assembly + ordering + factorisation + one solve and recovery |
//! | `static_all` | every static case and every combination  | as above for all cases, plus combinations       |
//! | `modal`      | the modal case only                      | prepare + assembly + factorisation + eigen solution |
//!
//! `static_1` costs one more factorisation, so by default it only runs for
//! models up to [`SPLIT_LIMIT`] equations, where it shows that the solves,
//! recovery and combinations are small next to the factorisation.
//!
//! Differences give the stages in between (see `derived_ms` in
//! `keystone_session::profile`). Exposing preparation, assembly,
//! ordering, factorisation, solves and recovery as separate solver calls would
//! make these exact; see `bench/README.md`.

use crate::measure::Timings;
pub use keystone_session::profile::frames_of;
use crate::models::{Spec, generate};
use keystone_core::{EquationSolver, LoadCaseKind, MaterialKind, Model, Severity};
use keystone_design::DesignSettings;
use std::path::PathBuf;

/// Options of one run.
#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    /// Directory for the `.ksm` written by the save stage (default: the system temp dir).
    pub out_dir: Option<PathBuf>,
    /// Keep the saved `.ksm` instead of deleting it.
    pub keep_file: bool,
    /// Run the one-case static analysis that separates factorisation from the
    /// other solves. `None`: only for models up to [`SPLIT_LIMIT`] equations,
    /// since it costs one more factorisation.
    pub split: Option<bool>,
    /// Equation solver option set on every model.
    pub solver: EquationSolver,
}

/// Largest model (equations) that gets the `static_1` run by default.
pub const SPLIT_LIMIT: usize = 30_000;

/// The model with only the cases `keep` accepts; combinations only with `combos`.
fn with_cases(m: &Model, keep: impl Fn(usize, &LoadCaseKind) -> bool, combos: bool) -> Model {
    let mut out = m.clone();
    let mut k = 0;
    out.cases.retain(|_, c| {
        let keep = keep(k, &c.kind);
        k += 1;
        keep
    });
    if !combos {
        out.combos.retain(|_, _| false);
    }
    out
}

fn is_static(kind: &LoadCaseKind) -> bool {
    matches!(kind, LoadCaseKind::LinearStatic { .. })
}

/// The equation solver an analysis used and the size of its largest factor
/// (`keystone_solver::AnalysisStats`); not part of the session's `Timings`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SolverInfo {
    /// "skyline" or "sparse".
    pub solver: Option<String>,
    /// Numbers stored by the largest factorisation (8 bytes each).
    pub factor_entries: Option<usize>,
}

impl SolverInfo {
    fn note(&mut self, stats: &keystone_solver::AnalysisStats) {
        if !stats.solver.is_empty() {
            self.solver = Some(stats.solver.to_string());
        }
        self.factor_entries = self.factor_entries.max(Some(stats.factor_entries));
    }
}

/// Builds, analyses, designs, saves and loads the model of `spec`, timing each stage.
pub fn run_spec(spec: &Spec, options: &RunOptions) -> Result<(Model, Timings, SolverInfo), String> {
    let mut t = Timings::default();
    let mut model = t.time("build", || generate(spec));
    model.options.equation_solver = options.solver;
    let solver = run_model(&model, spec.name, options, &mut t)?;
    Ok((model, t, solver))
}

/// Runs every stage after the build on `model`; returns the solver the analyses used.
pub fn run_model(
    model: &Model,
    name: &str,
    options: &RunOptions,
    t: &mut Timings,
) -> Result<SolverInfo, String> {
    let mut solver = SolverInfo::default();
    let errors = t.time("validate", || {
        model
            .validate()
            .into_iter()
            .filter(|i| i.severity == Severity::Error)
            .count()
    });
    if errors > 0 {
        return Err(format!("{name}: the model check found {errors} errors"));
    }
    let fail = |stage: &str, e: keystone_solver::AnalysisError| format!("{name}: {stage}: {e}");

    let bare = with_cases(model, |_, _| false, false);
    let prepared = t
        .time("prepare", || keystone_solver::analyze(&bare))
        .map_err(|e| fail("prepare", e))?;
    t.equations = Some(prepared.stats.equations);
    t.frame_elements = Some(prepared.stats.frame_elements);
    drop(prepared);
    drop(bare);

    if options.split.unwrap_or(t.equations <= Some(SPLIT_LIMIT)) {
        let first = model.cases.values().position(|c| is_static(&c.kind));
        let one = with_cases(model, |k, _| Some(k) == first, false);
        let r = t
            .time("static_1", || keystone_solver::analyze(&one))
            .map_err(|e| fail("static_1", e))?;
        t.profile = Some(r.stats.profile);
        solver.note(&r.stats);
        drop(r);
        drop(one);
    }

    let statics = with_cases(model, |_, kind| is_static(kind), true);
    let results = t
        .time("static_all", || keystone_solver::analyze(&statics))
        .map_err(|e| fail("static_all", e))?;
    t.profile = t.profile.max(Some(results.stats.profile));
    solver.note(&results.stats);

    let settings = DesignSettings::default();
    let steel = frames_of(&statics, MaterialKind::Steel) > 0;
    let concrete = frames_of(&statics, MaterialKind::Concrete) > 0;
    if steel || concrete {
        let members = t.time("design", || {
            let mut members = 0;
            if steel {
                let sources = settings.steel_sources(&statics);
                members += keystone_design::check_steel_model(
                    &statics,
                    &results,
                    &sources,
                    &settings.steel,
                )
                .len();
            }
            if concrete {
                let sources = settings.concrete_sources(&statics);
                members += keystone_design::design_concrete_model(
                    &statics,
                    &results,
                    &sources,
                    settings.concrete_code,
                    &settings.concrete,
                )
                .len();
            }
            members
        });
        t.design_members = Some(members);
    }
    drop(results);
    drop(statics);

    if model
        .cases
        .values()
        .any(|c| matches!(c.kind, LoadCaseKind::Modal { .. }))
    {
        let modal_only = with_cases(
            model,
            |_, kind| matches!(kind, LoadCaseKind::Modal { .. }),
            false,
        );
        let r = t
            .time("modal", || keystone_solver::analyze(&modal_only))
            .map_err(|e| fail("modal", e))?;
        solver.note(&r.stats);
        t.modes = r
            .cases
            .keys()
            .find_map(|&id| r.modal(id))
            .map(|m| m.modes.len());
    }

    let dir = options.out_dir.clone().unwrap_or_else(std::env::temp_dir);
    let path = dir.join(format!("keystone-bench-{name}-{}.ksm", std::process::id()));
    t.time("save", || keystone_io::save_model(&path, model))
        .map_err(|e| format!("{name}: save: {e}"))?;
    t.file_bytes = std::fs::metadata(&path).ok().map(|m| m.len());
    let loaded = t
        .time("load", || keystone_io::load_model(&path))
        .map_err(|e| format!("{name}: load: {e}"))?;
    if !options.keep_file {
        let _ = std::fs::remove_file(&path);
    }
    if loaded.joints.len() != model.joints.len() || loaded.frames.len() != model.frames.len() {
        return Err(format!(
            "{name}: the loaded model differs from the saved one"
        ));
    }
    Ok(solver)
}
