//! Anonymised performance profile (roadmap item U6): counts and timings only,
//! never names, coordinates, section sizes or loads, so a user can send it
//! without sharing the model.
//!
//! The benchmark suite (`keystone-bench`) times its stages with [`Timings`]
//! and writes [`profile_summary`] for every benchmark model; the desktop app
//! shows the same summary for the open model through
//! [`Session::performance_report`] (Tools > Performance report…), filled from
//! the last analysis and design runs.

use crate::Session;
use keystone_core::{LoadCaseKind, MaterialKind, Model};
use keystone_solver::{AnalysisStats, CaseResult};
use serde_json::{Map, Value, json};
use std::time::Instant;

/// One timed stage.
#[derive(Debug, Clone, PartialEq)]
pub struct Stage {
    pub name: &'static str,
    pub ms: f64,
    /// Peak resident memory of the process after the stage (bytes), when known.
    /// The peak never decreases, so a stage that raises it is the one that
    /// needed the memory.
    pub peak_rss_after: Option<u64>,
}

/// Stage timings plus the size figures the analysis reports.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Timings {
    pub stages: Vec<Stage>,
    /// Equations of the analysis.
    pub equations: Option<usize>,
    /// Stored entries of the skyline matrix (its memory is 8 bytes each).
    pub profile: Option<usize>,
    /// Equation solver the analysis used: "skyline" or "sparse".
    pub solver: Option<String>,
    /// Numbers stored by the largest factorisation (8 bytes each).
    pub factor_entries: Option<usize>,
    /// Frame elements after the analysis split frame objects at interior joints.
    pub frame_elements: Option<usize>,
    /// Modes found by the modal case.
    pub modes: Option<usize>,
    /// Members designed.
    pub design_members: Option<usize>,
    /// Size of the saved `.ksm` file (bytes).
    pub file_bytes: Option<u64>,
    /// Peak resident memory of the whole process when the profile was taken
    /// (bytes), for profiles whose stages ran earlier (the desktop app).
    pub process_peak_rss: Option<u64>,
}

impl Timings {
    /// Runs `f`, recording its wall time under `name`.
    pub fn time<T>(&mut self, name: &'static str, f: impl FnOnce() -> T) -> T {
        let start = Instant::now();
        let out = f();
        let ms = start.elapsed().as_secs_f64() * 1e3;
        self.stages.push(Stage { name, ms, peak_rss_after: peak_rss_bytes() });
        out
    }

    /// Records a stage timed elsewhere (no memory figure).
    pub fn push(&mut self, name: &'static str, ms: f64) {
        self.stages.push(Stage { name, ms, peak_rss_after: None });
    }

    pub fn ms(&self, name: &str) -> Option<f64> {
        self.stages.iter().find(|s| s.name == name).map(|s| s.ms)
    }

    /// Notes the equation solver and factor size an analysis reported (the
    /// largest factor of several analyses).
    pub fn note_solver(&mut self, stats: &AnalysisStats) {
        if !stats.solver.is_empty() {
            self.solver = Some(stats.solver.to_string());
        }
        self.factor_entries = self.factor_entries.max(Some(stats.factor_entries));
    }

    /// Highest peak memory seen after any stage (or of the whole process).
    pub fn peak_rss(&self) -> Option<u64> {
        self.stages.iter().filter_map(|s| s.peak_rss_after).chain(self.process_peak_rss).max()
    }
}

/// Peak resident set size of this process in bytes (`getrusage`, RUSAGE_SELF).
#[cfg(unix)]
pub fn peak_rss_bytes() -> Option<u64> {
    // SAFETY: `getrusage` only writes into the zero-initialised struct we pass.
    let usage = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        if libc::getrusage(libc::RUSAGE_SELF, &mut usage) != 0 {
            return None;
        }
        usage
    };
    let raw = u64::try_from(usage.ru_maxrss).ok()?;
    // macOS reports bytes, Linux and the BSDs kilobytes.
    if cfg!(any(target_os = "macos", target_os = "ios")) { Some(raw) } else { Some(raw * 1024) }
}

/// Not measured on this platform.
#[cfg(not(unix))]
pub fn peak_rss_bytes() -> Option<u64> {
    None
}

pub fn mb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

/// Logical processors available to the program.
pub fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

/// Frames whose material is of `kind`.
pub fn frames_of(m: &Model, kind: MaterialKind) -> usize {
    m.frames
        .values()
        .filter(|f| m.sections.get(f.section).and_then(|s| m.materials.get(s.material)).is_some_and(|mat| mat.kind == kind))
        .count()
}

fn round(x: f64, digits: i32) -> f64 {
    let s = 10f64.powi(digits);
    (x * s).round() / s
}

/// Differences between the benchmark's analysis runs that isolate the stages
/// in between (see `keystone-bench`'s `run` module); a stage is left out when
/// one of its runs is missing.
pub fn derived_ms(t: &Timings) -> Map<String, Value> {
    let mut out = Map::new();
    let mut put = |key: &str, a: &str, b: &str| {
        if let (Some(a), Some(b)) = (t.ms(a), t.ms(b)) {
            out.insert(key.into(), json!(round((a - b).max(0.0), 2)));
        }
    };
    // DOF map, element properties and frame splitting (prepare less the model check).
    put("dofmap_elements", "prepare", "validate");
    // Stiffness assembly, ordering, factorisation and one solve with recovery.
    put("assemble_factor", "static_1", "prepare");
    // The remaining static solves, recovery and the combinations.
    put("solves_recovery_combos", "static_all", "static_1");
    // Mass assembly and the eigen solution (modal less a one-case static run).
    put("eigen", "modal", "static_1");
    // Without the one-case run: assembly, factorisation and every static solve.
    if t.ms("static_1").is_none() {
        put("assemble_factor_solves", "static_all", "prepare");
        put("eigen_and_factor", "modal", "prepare");
    }
    out
}

/// Anonymised performance profile of a model: counts and timings only, never
/// names, coordinates, section sizes or loads, so a user can send it without
/// sharing the model. This is the "performance report" (roadmap item U6).
pub fn profile_summary(model: &Model, timings: &Timings) -> Value {
    let cases = |f: fn(&LoadCaseKind) -> bool| model.cases.values().filter(|c| f(&c.kind)).count();
    let counts = json!({
        "joints": model.joints.len(),
        "restrained_joints": model.joints.values().filter(|j| j.restraint.iter().any(|&r| r)).count(),
        "frames": model.frames.len(),
        "frames_steel": frames_of(model, MaterialKind::Steel),
        "frames_concrete": frames_of(model, MaterialKind::Concrete),
        "areas": model.areas.len(),
        "diaphragms": model.diaphragms.len(),
        "materials": model.materials.len(),
        "frame_sections": model.sections.len(),
        "shell_sections": model.shell_sections.len(),
        "load_patterns": model.patterns.len(),
        "load_cases": {
            "static": cases(|k| matches!(k, LoadCaseKind::LinearStatic { .. })),
            "modal": cases(|k| matches!(k, LoadCaseKind::Modal { .. })),
            "response_spectrum": cases(|k| matches!(k, LoadCaseKind::ResponseSpectrum { .. })),
            "time_history": cases(|k| matches!(k, LoadCaseKind::LinearTimeHistory { .. })),
        },
        "combinations": model.combos.len(),
        "joint_loads": model.joint_loads.len(),
        "frame_loads": model.frame_loads.len(),
        "area_loads": model.area_loads.len(),
        "active_dofs": model.options.active_dofs.iter().filter(|&&d| d).count(),
        "p_delta": model.options.p_delta.is_some(),
        "auto_mesh_frames": model.options.auto_mesh_frames,
    });
    let skyline_mb = timings.profile.map(|p| round(mb(p as u64 * 8), 1));
    let column_height = match (timings.profile, timings.equations) {
        (Some(p), Some(n)) if n > 0 => Some(round(p as f64 / n as f64, 1)),
        _ => None,
    };
    let stages: Map<String, Value> = timings.stages.iter().map(|s| (s.name.to_string(), json!(round(s.ms, 2)))).collect();
    let memory: Map<String, Value> =
        timings.stages.iter().filter_map(|s| Some((s.name.to_string(), json!(round(mb(s.peak_rss_after?), 1))))).collect();
    json!({
        "report": "keystone-performance-report",
        "version": 1,
        "program_version": env!("CARGO_PKG_VERSION"),
        "platform": {
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "cores": cores(),
        },
        "model": counts,
        "analysis": {
            "equations": timings.equations,
            "profile": timings.profile,
            "skyline_mb": skyline_mb,
            "mean_column_height": column_height,
            "frame_elements": timings.frame_elements,
            "modes": timings.modes,
            "solver": timings.solver,
            "factor_entries": timings.factor_entries,
            "factor_mb": timings.factor_entries.map(|e| round(mb(e as u64 * 8), 1)),
        },
        "design_members": timings.design_members,
        "stages_ms": stages,
        "derived_ms": derived_ms(timings),
        "peak_rss_after_mb": if memory.is_empty() { Value::Null } else { Value::Object(memory) },
        "peak_rss_mb": timings.peak_rss().map(|b| round(mb(b), 1)),
        "file_mb": timings.file_bytes.map(|b| round(mb(b), 2)),
    })
}

impl Session {
    /// Timings of the session's last analysis and design runs: stage
    /// `analysis` (the solver's own time) and `design_steel` /
    /// `design_concrete` for design runs still valid, with the analysis size
    /// figures and the process's peak memory so far.
    pub fn performance_timings(&self) -> Timings {
        let mut t = Timings { process_peak_rss: peak_rss_bytes(), ..Default::default() };
        if let Some(r) = &self.results {
            let s = &r.stats;
            t.push("analysis", s.elapsed_ms);
            t.equations = Some(s.equations);
            t.profile = Some(s.profile);
            t.frame_elements = Some(s.frame_elements);
            t.note_solver(s);
            let modes: usize = r.cases.values().map(|c| if let CaseResult::Modal(m) = c { m.modes.len() } else { 0 }).sum();
            let modal = r.cases.values().any(|c| matches!(c, CaseResult::Modal(_)));
            t.modes = modal.then_some(modes);
        }
        let mut members = None;
        for run in self.valid_runs() {
            let name = match run.kind {
                crate::DesignKind::Steel => "design_steel",
                crate::DesignKind::Concrete => "design_concrete",
            };
            t.push(name, run.elapsed_ms);
            *members.get_or_insert(0) += run.rows.len();
        }
        t.design_members = members;
        if let Some(meta) = self.path.as_ref().and_then(|p| std::fs::metadata(p).ok()) {
            t.file_bytes = Some(meta.len());
        }
        t
    }

    /// The anonymised performance report of the open model (see
    /// [`profile_summary`]), with what the last analysis reported besides
    /// timings: P-Delta iterations and the number of warnings.
    pub fn performance_report(&self) -> Value {
        let mut v = profile_summary(&self.model, &self.performance_timings());
        if let (Some(r), Some(a)) = (&self.results, v.get_mut("analysis").and_then(Value::as_object_mut)) {
            a.insert("pdelta_iterations".into(), json!(r.stats.pdelta_iterations));
            a.insert("warnings".into(), json!(r.warnings.len()));
        }
        v
    }
}
