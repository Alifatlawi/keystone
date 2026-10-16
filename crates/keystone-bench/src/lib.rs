//! Keystone benchmark suite (roadmap item P1).
//!
//! Generates steel frames and concrete slab buildings of about 1k to 500k
//! equations ([`models`]), runs each through model check, analysis, design and
//! `.ksm` save/load ([`run`]), and reports wall time per stage and peak memory
//! ([`measure`], [`report`]). [`report::profile_summary`] is the anonymised
//! profile of the "performance report" (roadmap item U6); it lives in
//! `keystone_session::profile`, shared with the desktop app.
//!
//! Only the public crate-root APIs of the engine crates (and the session's
//! `profile` module) are used, so internal reorganisations of those crates do
//! not affect the suite.

pub mod machine;
pub mod measure;
pub mod models;
pub mod report;
pub mod run;

pub use measure::{Stage, Timings, peak_rss_bytes};
pub use models::{Kind, SPECS, Spec, generate, nominal_equations};
pub use report::{bench_record, profile_summary, table};
pub use run::{RunOptions, SolverInfo, run_model, run_spec};

/// The models a run covers: `quick` keeps the CI set (1k and 10k models), and
/// large models need `large` unless a filter names them exactly. A non-empty
/// `filters` keeps the models whose name contains one of them.
pub fn select(quick: bool, large: bool, filters: &[String]) -> Vec<&'static Spec> {
    SPECS
        .iter()
        .filter(|s| !quick || s.quick)
        .filter(|s| {
            let named = filters.iter().any(|f| f == s.name);
            let matched = filters.is_empty() || filters.iter().any(|f| s.name.contains(f.as_str()));
            matched && (!s.large || large || named)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(specs: Vec<&Spec>) -> Vec<&str> {
        specs.iter().map(|s| s.name).collect()
    }

    #[test]
    fn selection() {
        assert_eq!(
            names(select(true, false, &[])),
            ["frame-1k", "frame-10k", "slab-10k"]
        );
        assert_eq!(
            names(select(false, false, &[])),
            [
                "frame-1k",
                "frame-10k",
                "slab-10k",
                "meshed-10k",
                "frame-100k",
                "slab-100k",
                "meshed-100k"
            ]
        );
        assert!(names(select(false, true, &[])).contains(&"tall-500k"));
        assert_eq!(
            names(select(false, false, &["slab".into()])),
            ["slab-10k", "slab-100k"]
        );
        assert_eq!(
            names(select(false, false, &["tall-500k".into()])),
            ["tall-500k"]
        );
    }
}
