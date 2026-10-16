//! Analysis result containers.

mod envelopes;
mod mesh;
mod modal;
mod static_result;

pub use envelopes::*;
pub use mesh::*;
pub use modal::*;
pub use static_result::*;

use keystone_core::{CaseId, ComboId, Message, ResultSource};
use serde::Serialize;
use std::collections::BTreeMap;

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
    /// Numbers a skyline of the equation numbering stores (whichever solver runs).
    pub profile: usize,
    /// Equation solver used: "skyline" or "sparse".
    pub solver: &'static str,
    /// Numbers stored by the largest factorisation (skyline profile or entries of
    /// the sparse factor).
    pub factor_entries: usize,
    pub pdelta_iterations: Option<usize>,
    pub elapsed_ms: f64,
    /// Shell elements the meshed areas were divided into, and the joints the
    /// mesh added (0 without meshed areas; then not written).
    #[serde(skip_serializing_if = "is_zero")]
    pub area_elements: usize,
    #[serde(skip_serializing_if = "is_zero")]
    pub mesh_joints: usize,
}

fn is_zero(v: &usize) -> bool {
    *v == 0
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AnalysisResults {
    pub cases: BTreeMap<CaseId, CaseResult>,
    pub combos: BTreeMap<ComboId, ComboResult>,
    pub warnings: Vec<Message>,
    pub stats: AnalysisStats,
    /// The analysis mesh of meshed areas (empty when no area is meshed; then not written).
    #[serde(skip_serializing_if = "AnalysisMesh::is_empty")]
    pub mesh: AnalysisMesh,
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
