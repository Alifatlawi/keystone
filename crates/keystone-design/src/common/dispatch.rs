//! Runs the design of the code selected in the settings: steel checks
//! (AISC 360-16 or EN 1993-1-1) and concrete frame design (ACI 318-19 or
//! EN 1992-1-1). Adding a code means adding its arm here.

use crate::steel::aisc360::check::MemberCheck;
use crate::steel::en1993::Ec3MemberCheck;
use crate::common::settings::{DesignCode, SteelDesignSettings};
use crate::concrete::aci318::check::{ConcreteDesign, design_frame, design_model};
use crate::concrete::diagram::ColumnInteraction;
use crate::concrete::aci318::params::ConcreteDesignSettings;
use crate::common::status::{CheckStatus, EnvelopeSide};
use crate::common::settings::ConcreteCode;
use crate::concrete::en1992::Ec2Design;
use crate::common::trace::CheckTrace;
use keystone_core::{FrameId, Model, ResultSource};
use keystone_solver::AnalysisResults;
use serde::Serialize;

/// Member checks of one design code.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum SteelCheckResults {
    Aisc360_16(Vec<MemberCheck>),
    En1993_1_1(Vec<Ec3MemberCheck>),
}

impl SteelCheckResults {
    pub fn code(&self) -> DesignCode {
        match self {
            Self::Aisc360_16(_) => DesignCode::Aisc360_16,
            Self::En1993_1_1(_) => DesignCode::En1993_1_1,
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Self::Aisc360_16(c) => c.len(),
            Self::En1993_1_1(c) => c.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Checks every steel frame with the code in `settings.code`. Frames of a
/// member set are designed together as one member (see [`crate::common::member_sets`]).
pub fn check_steel_model(
    model: &Model,
    results: &AnalysisResults,
    combos: &[ResultSource],
    settings: &SteelDesignSettings,
) -> SteelCheckResults {
    match settings.code {
        DesignCode::Aisc360_16 => SteelCheckResults::Aisc360_16(
            crate::common::member_sets::check_model_aisc(model, results, combos, settings),
        ),
        DesignCode::En1993_1_1 => SteelCheckResults::En1993_1_1(
            crate::common::member_sets::check_model_ec3(model, results, combos, &settings.ec3),
        ),
    }
}

// ---------------------------------------------------------------------------
// Concrete
// ---------------------------------------------------------------------------

/// Concrete member designs of one code.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum ConcreteResults {
    Aci318_19(Vec<ConcreteDesign>),
    En1992_1_1(Vec<Ec2Design>),
}

impl ConcreteResults {
    pub fn code(&self) -> ConcreteCode {
        match self {
            Self::Aci318_19(_) => ConcreteCode::Aci318_19,
            Self::En1992_1_1(_) => ConcreteCode::En1992_1_1,
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Self::Aci318_19(v) => v.len(),
            Self::En1992_1_1(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Calculation trace of the k-th member.
    pub fn trace(&self, k: usize) -> Option<&CheckTrace> {
        match self {
            Self::Aci318_19(v) => v.get(k)?.trace.as_ref(),
            Self::En1992_1_1(v) => v.get(k)?.trace.as_ref(),
        }
    }

    /// Section and design actions of the k-th member when it is a column
    /// (for the interaction diagram).
    pub fn column_interaction(&self, k: usize) -> Option<&ColumnInteraction> {
        match self {
            Self::Aci318_19(v) => v.get(k)?.column.as_ref()?.interaction.as_ref(),
            Self::En1992_1_1(v) => v.get(k)?.column.as_ref()?.interaction.as_ref(),
        }
    }

    /// Frame and status of the k-th member.
    pub fn status(&self, k: usize) -> Option<(FrameId, &CheckStatus)> {
        match self {
            Self::Aci318_19(v) => v.get(k).map(|d| (d.frame, &d.status)),
            Self::En1992_1_1(v) => v.get(k).map(|d| (d.frame, &d.status)),
        }
    }
}

/// Designs every concrete frame with `code`.
pub fn design_concrete_model(
    model: &Model,
    results: &AnalysisResults,
    combos: &[ResultSource],
    code: ConcreteCode,
    settings: &ConcreteDesignSettings,
) -> ConcreteResults {
    match code {
        ConcreteCode::Aci318_19 => ConcreteResults::Aci318_19(design_model(model, results, combos, settings)),
        ConcreteCode::En1992_1_1 => ConcreteResults::En1992_1_1(crate::concrete::en1992::design_model(model, results, combos, settings)),
    }
}

/// Designs one frame with `code` (a one-member result list).
pub fn design_concrete_frame(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    combos: &[ResultSource],
    code: ConcreteCode,
    settings: &ConcreteDesignSettings,
) -> ConcreteResults {
    let params = settings.params_for(frame);
    match code {
        ConcreteCode::Aci318_19 => ConcreteResults::Aci318_19(vec![design_frame(model, frame, results, combos, params)]),
        ConcreteCode::En1992_1_1 => {
            ConcreteResults::En1992_1_1(vec![crate::concrete::en1992::design_frame(model, frame, results, combos, params, &settings.ec2)])
        }
    }
}

/// Calculation trace of one frame at an output station with `code`.
#[allow(clippy::too_many_arguments)]
pub fn trace_concrete_frame_at(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
    station_index: usize,
    code: ConcreteCode,
    settings: &ConcreteDesignSettings,
) -> Option<CheckTrace> {
    let params = settings.params_for(frame);
    match code {
        ConcreteCode::Aci318_19 => crate::concrete::aci318::trace_frame_at(model, frame, results, source, side, station_index, params),
        ConcreteCode::En1992_1_1 => {
            crate::concrete::en1992::trace_frame_at(model, frame, results, source, side, station_index, params, &settings.ec2)
        }
    }
}
