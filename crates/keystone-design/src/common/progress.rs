//! Progress and cancellation of whole-model design runs (roadmap U5).
//!
//! [`run_with`] runs a design on a thread pool of its own whose threads know
//! the run's [`DesignProgress`]. The model-wide drivers (steel through
//! [`crate::common::member_sets`], the concrete engines) wrap the design of
//! each member in [`member`], which counts it and, once [`DesignProgress::cancel`]
//! was called, stops the run before the next member: the run unwinds with a
//! [`Cancelled`] payload (without the panic hook, so nothing is printed) and
//! [`run_with`] returns `Err(Cancelled)`. Nothing outside the run is changed,
//! so a cancelled run leaves the caller's previous results as they were.
//!
//! Outside [`run_with`] (designs called directly, tests) [`member`] only runs
//! its closure. Members are independent, so results are bit-identical with or
//! without progress.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Members designed so far, the members to design and the cancel request
/// of one run, shared between the run and whoever watches it.
#[derive(Debug, Default)]
pub struct DesignProgress {
    done: AtomicUsize,
    total: AtomicUsize,
    cancel: AtomicBool,
}

impl DesignProgress {
    pub fn new(total: usize) -> Self {
        Self { done: AtomicUsize::new(0), total: AtomicUsize::new(total), cancel: AtomicBool::new(false) }
    }

    /// Members designed so far.
    pub fn done(&self) -> usize {
        self.done.load(Ordering::Relaxed)
    }

    /// Members the run designs (set when the run starts).
    pub fn total(&self) -> usize {
        self.total.load(Ordering::Relaxed)
    }

    pub fn set_total(&self, total: usize) {
        self.total.store(total, Ordering::Relaxed);
    }

    /// Done over total, between 0 and 1 (0 without members).
    pub fn fraction(&self) -> f32 {
        let total = self.total();
        if total == 0 { 0.0 } else { (self.done() as f32 / total as f32).min(1.0) }
    }

    /// Asks the run to stop before its next member.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// The design run was cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the design was cancelled")
    }
}

impl std::error::Error for Cancelled {}

thread_local! {
    static CURRENT: RefCell<Option<Arc<DesignProgress>>> = const { RefCell::new(None) };
}

fn current() -> Option<Arc<DesignProgress>> {
    CURRENT.with(|c| c.borrow().clone())
}

/// Designs one member inside a run: stops the run if it was cancelled,
/// otherwise runs `f` and counts the member.
pub(crate) fn member<T>(f: impl FnOnce() -> T) -> T {
    let Some(p) = current() else { return f() };
    if p.is_cancelled() {
        std::panic::resume_unwind(Box::new(Cancelled));
    }
    let out = f();
    p.done.fetch_add(1, Ordering::Relaxed);
    out
}

/// Runs `f` (a whole-model design) reporting to `progress`: on a thread pool
/// whose threads count the members [`member`] designs. Returns
/// `Err(Cancelled)` when [`DesignProgress::cancel`] stopped it; any other
/// panic is passed on.
pub fn run_with<T: Send>(progress: Arc<DesignProgress>, f: impl FnOnce() -> T + Send) -> Result<T, Cancelled> {
    if progress.is_cancelled() {
        return Err(Cancelled);
    }
    let for_threads = progress.clone();
    let pool = rayon::ThreadPoolBuilder::new()
        .thread_name(|k| format!("keystone-design-{k}"))
        .start_handler(move |_| CURRENT.with(|c| *c.borrow_mut() = Some(for_threads.clone())))
        .build();
    let run = std::panic::AssertUnwindSafe(|| match &pool {
        Ok(pool) => pool.install(f),
        // Without a pool of its own the run still counts the members designed
        // on this thread and can be cancelled between them.
        Err(_) => {
            CURRENT.with(|c| *c.borrow_mut() = Some(progress.clone()));
            let out = f();
            CURRENT.with(|c| *c.borrow_mut() = None);
            out
        }
    });
    let result = std::panic::catch_unwind(run);
    CURRENT.with(|c| *c.borrow_mut() = None);
    match result {
        Ok(v) if progress.is_cancelled() => {
            // Finished before the request reached a member: still cancelled,
            // so the caller sees one outcome for one request.
            drop(v);
            Err(Cancelled)
        }
        Ok(v) => Ok(v),
        Err(payload) if payload.is::<Cancelled>() => Err(Cancelled),
        Err(payload) => std::panic::resume_unwind(payload),
    }
}
