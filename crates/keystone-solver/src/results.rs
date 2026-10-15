//! Analysis result containers.

use keystone_core::{AreaId, CaseId, ComboId, FrameId, JointId, ResultSource};
use serde::Serialize;
use std::collections::BTreeMap;

pub const FORCE_LABELS: [&str; 6] = ["P", "V2", "V3", "T", "M2", "M3"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FrameResult {
    /// Station positions measured from joint i (not combined; identical for every result).
    pub stations: Vec<f64>,
    /// [P, V2, V3, T, M2, M3] at each station.
    pub forces: Vec<[f64; 6]>,
    /// Global translations at each station (for drawing the deflected shape).
    pub deflections: Vec<[f64; 3]>,
}

/// Shell stress resultants per unit length at each joint of an area, local axes:
/// [F11, F22, F12, M11, M22, M12, V13, V23].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AreaResult {
    pub forces: Vec<[f64; 8]>,
}

/// Results of one static load case, one mode shape, or one side of a combination envelope.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StaticResult {
    pub displacements: BTreeMap<JointId, [f64; 6]>,
    /// Support reactions (restraints and springs), global axes.
    pub reactions: BTreeMap<JointId, [f64; 6]>,
    pub frames: BTreeMap<FrameId, FrameResult>,
    pub areas: BTreeMap<AreaId, AreaResult>,
    /// Sum of reactions [Fx, Fy, Fz, Mx, My, Mz] about the global origin.
    pub base_reaction: [f64; 6],
}

impl StaticResult {
    /// All combinable values in a fixed order.
    pub fn flatten(&self) -> Vec<f64> {
        let mut v = Vec::new();
        for d in self.displacements.values() {
            v.extend_from_slice(d);
        }
        for r in self.reactions.values() {
            v.extend_from_slice(r);
        }
        for f in self.frames.values() {
            for s in &f.forces {
                v.extend_from_slice(s);
            }
            for d in &f.deflections {
                v.extend_from_slice(d);
            }
        }
        for a in self.areas.values() {
            for f in &a.forces {
                v.extend_from_slice(f);
            }
        }
        v.extend_from_slice(&self.base_reaction);
        v
    }

    /// Same structure as `self` with values taken from `values` (inverse of [`flatten`]).
    pub fn with_values(&self, values: &[f64]) -> Self {
        let mut out = self.clone();
        let mut it = values.iter().copied();
        let mut fill = |slot: &mut [f64]| {
            for x in slot {
                *x = it.next().expect("value count mismatch");
            }
        };
        for d in out.displacements.values_mut() {
            fill(d);
        }
        for r in out.reactions.values_mut() {
            fill(r);
        }
        for f in out.frames.values_mut() {
            for s in &mut f.forces {
                fill(s);
            }
            for d in &mut f.deflections {
                fill(d);
            }
        }
        for a in out.areas.values_mut() {
            for f in &mut a.forces {
                fill(f);
            }
        }
        fill(&mut out.base_reaction);
        out
    }

    /// Zeroes values that are pure round-off: smaller than `relative` times the
    /// largest value of the same kind (translations, rotations, forces, moments).
    pub fn clean_roundoff(&mut self, relative: f64) {
        let chop = |values: &mut dyn Iterator<Item = &mut f64>| {
            let mut v: Vec<&mut f64> = values.collect();
            let max = v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
            for x in v.iter_mut() {
                if x.abs() <= relative * max {
                    **x = 0.0;
                }
            }
        };
        chop(&mut self.displacements.values_mut().flat_map(|d| d[..3].iter_mut()));
        chop(&mut self.displacements.values_mut().flat_map(|d| d[3..].iter_mut()));
        chop(&mut self.reactions.values_mut().flat_map(|r| r[..3].iter_mut()).chain(self.base_reaction[..3].iter_mut()));
        chop(&mut self.reactions.values_mut().flat_map(|r| r[3..].iter_mut()).chain(self.base_reaction[3..].iter_mut()));
        chop(&mut self.frames.values_mut().flat_map(|f| f.forces.iter_mut().flat_map(|s| s[..3].iter_mut())));
        chop(&mut self.frames.values_mut().flat_map(|f| f.forces.iter_mut().flat_map(|s| s[3..].iter_mut())));
        chop(&mut self.frames.values_mut().flat_map(|f| f.deflections.iter_mut().flat_map(|d| d.iter_mut())));
        chop(&mut self.areas.values_mut().flat_map(|a| a.forces.iter_mut().flat_map(|f| f[..3].iter_mut())));
        chop(&mut self.areas.values_mut().flat_map(|a| a.forces.iter_mut().flat_map(|f| f[3..6].iter_mut())));
        chop(&mut self.areas.values_mut().flat_map(|a| a.forces.iter_mut().flat_map(|f| f[6..].iter_mut())));
    }

    /// Largest absolute joint translation, useful for scaling plots.
    pub fn max_translation(&self) -> f64 {
        self.displacements.values().flat_map(|d| d[..3].iter()).fold(0.0, |m, v| m.max(v.abs()))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Mode {
    pub period: f64,
    pub frequency: f64,
    pub circular_frequency: f64,
    pub eigenvalue: f64,
    /// Participation factors Γ for [UX, UY, UZ, RX, RY, RZ].
    pub participation_factor: [f64; 6],
    /// Effective mass ratios for this mode.
    pub mass_ratio: [f64; 6],
    pub cumulative_ratio: [f64; 6],
    /// Mass-normalised mode shape (frame "forces" are those of the shape).
    pub shape: StaticResult,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModalResult {
    pub modes: Vec<Mode>,
    /// Total unrestrained mass/inertia per direction.
    pub total_mass: [f64; 6],
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpectrumModeRow {
    pub period: f64,
    /// Spectral acceleration applied in X, Y, Z for this mode, in g (scale included).
    pub acceleration: [f64; 3],
}

/// Peak response of a response spectrum case: `max` holds +R and `min` holds -R.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpectrumResult {
    pub max: StaticResult,
    pub min: StaticResult,
    pub modes: Vec<SpectrumModeRow>,
}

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

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum CaseResult {
    Static(StaticResult),
    Modal(ModalResult),
    Spectrum(SpectrumResult),
    TimeHistory(TimeHistoryResult),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ComboResult {
    pub max: StaticResult,
    pub min: StaticResult,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AnalysisStats {
    pub joints: usize,
    /// Frame objects of the model.
    pub frames: usize,
    /// Analysis elements the frame objects were split into (equal to `frames`
    /// unless frames are connected part way along).
    pub frame_elements: usize,
    pub areas: usize,
    pub equations: usize,
    pub profile: usize,
    pub pdelta_iterations: Option<usize>,
    pub elapsed_ms: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AnalysisResults {
    pub cases: BTreeMap<CaseId, CaseResult>,
    pub combos: BTreeMap<ComboId, ComboResult>,
    pub warnings: Vec<String>,
    pub stats: AnalysisStats,
}

impl AnalysisResults {
    /// (max, min) results for a static case or combination; a single case returns itself twice.
    pub fn envelope(&self, source: ResultSource) -> Option<(&StaticResult, &StaticResult)> {
        match source {
            ResultSource::Case(id) => match self.cases.get(&id)? {
                CaseResult::Static(r) => Some((r, r)),
                CaseResult::Spectrum(s) => Some((&s.max, &s.min)),
                CaseResult::TimeHistory(t) => Some((&t.max, &t.min)),
                CaseResult::Modal(_) => None,
            },
            ResultSource::Combo(id) => self.combos.get(&id).map(|c| (&c.max, &c.min)),
        }
    }

    pub fn modal(&self, id: CaseId) -> Option<&ModalResult> {
        match self.cases.get(&id)? {
            CaseResult::Modal(m) => Some(m),
            _ => None,
        }
    }

    pub fn spectrum(&self, id: CaseId) -> Option<&SpectrumResult> {
        match self.cases.get(&id)? {
            CaseResult::Spectrum(s) => Some(s),
            _ => None,
        }
    }

    pub fn time_history(&self, id: CaseId) -> Option<&TimeHistoryResult> {
        match self.cases.get(&id)? {
            CaseResult::TimeHistory(t) => Some(t),
            _ => None,
        }
    }

    /// True when a source has distinct max and min results (combinations,
    /// response spectrum and time history cases).
    pub fn is_envelope(&self, source: ResultSource) -> bool {
        match source {
            ResultSource::Case(id) => matches!(self.cases.get(&id), Some(CaseResult::Spectrum(_) | CaseResult::TimeHistory(_))),
            ResultSource::Combo(id) => self.combos.contains_key(&id),
        }
    }
}
