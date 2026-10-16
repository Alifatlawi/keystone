//! Time history envelopes and histories.

use keystone_core::JointId;
use serde::Serialize;
use std::collections::BTreeMap;

use super::static_result::StaticResult;

/// Linear time history results: the envelope of every quantity over all time
/// steps (including the initial state at t = 0) and selected histories.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TimeHistoryResult {
    /// Largest value of each quantity over the record.
    pub max: StaticResult,
    /// Smallest value of each quantity over the record.
    pub min: StaticResult,
    /// Output times, `steps + 1` values starting at 0.
    pub times: Vec<f64>,
    /// Global displacement history [UX, UY, UZ, RX, RY, RZ] at each output time.
    /// Every joint is kept unless joints × times exceeds
    /// [`TimeHistoryResult::HISTORY_BUDGET`]; then joints with assigned mass or
    /// joint loads come first and the rest are dropped (with a warning).
    pub joint_histories: BTreeMap<JointId, Vec<[f64; 6]>>,
    /// Base reaction [Fx, Fy, Fz, Mx, My, Mz] at each output time.
    pub base_reaction_history: Vec<[f64; 6]>,
}

impl TimeHistoryResult {
    /// Maximum number of (joint, time) displacement records kept.
    pub const HISTORY_BUDGET: usize = 1_000_000;
}
