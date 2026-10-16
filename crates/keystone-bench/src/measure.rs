//! Wall-clock timing per stage and the process's peak resident memory.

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
    /// Stored entries a skyline of the equation numbering needs (8 bytes each),
    /// whichever solver ran.
    pub profile: Option<usize>,
    /// Equation solver the analysis used ("skyline" or "sparse").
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
}

impl Timings {
    /// Runs `f`, recording its wall time under `name`.
    pub fn time<T>(&mut self, name: &'static str, f: impl FnOnce() -> T) -> T {
        let start = Instant::now();
        let out = f();
        let ms = start.elapsed().as_secs_f64() * 1e3;
        self.stages.push(Stage {
            name,
            ms,
            peak_rss_after: peak_rss_bytes(),
        });
        out
    }

    pub fn ms(&self, name: &str) -> Option<f64> {
        self.stages.iter().find(|s| s.name == name).map(|s| s.ms)
    }

    /// Highest peak memory seen after any stage.
    pub fn peak_rss(&self) -> Option<u64> {
        self.stages.iter().filter_map(|s| s.peak_rss_after).max()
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
    if cfg!(any(target_os = "macos", target_os = "ios")) {
        Some(raw)
    } else {
        Some(raw * 1024)
    }
}

/// Not measured on this platform.
#[cfg(not(unix))]
pub fn peak_rss_bytes() -> Option<u64> {
    None
}

pub fn mb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}
