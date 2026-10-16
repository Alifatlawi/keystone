//! Runs the design of the code edition selected in the settings: steel
//! checks (AISC 360-16, AISC 360-22 or EN 1993-1-1:2005) and concrete frame design
//! (ACI 318-19 or EN 1992-1-1:2004). The implementation of an edition is
//! found in [`crate::common::registry`]; adding an edition means registering
//! it there (and, when its results have a new type, adding a variant to the
//! result enums below).

use crate::common::edition::CodeEdition;
use crate::common::registry::{self, ConcreteEngine};
use crate::common::settings::{ConcreteCode, DesignCode, SteelDesignSettings};
use crate::common::status::{CheckStatus, EnvelopeSide};
use crate::common::trace::CheckTrace;
use crate::concrete::aci318::check::ConcreteDesign;
use crate::concrete::aci318::params::ConcreteDesignSettings;
use crate::concrete::diagram::ColumnInteraction;
use crate::concrete::en1992::Ec2Design;
use crate::steel::aisc360::check::MemberCheck;
use crate::steel::en1993::Ec3MemberCheck;
use keystone_core::{FrameId, Model, ResultSource};
use keystone_solver::AnalysisResults;
use serde::Serialize;

/// Member checks of one design code.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum SteelCheckResults {
    /// AISC 360 member checks of either edition (360-16 or 360-22; the name
    /// stays for compatibility). Each trace names its edition.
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

    /// Status and governing ratio of the k-th member.
    pub fn status_ratio(&self, k: usize) -> Option<(CheckStatus, f64)> {
        match self {
            Self::Aisc360_16(c) => c.get(k).map(|c| (c.status.clone(), c.ratio)),
            Self::En1993_1_1(c) => c.get(k).map(|c| (c.status.clone(), c.ratio)),
        }
    }

    /// Calculation trace of the k-th member.
    pub fn trace(&self, k: usize) -> Option<&CheckTrace> {
        match self {
            Self::Aisc360_16(c) => c.get(k)?.trace.as_ref(),
            Self::En1993_1_1(c) => c.get(k)?.trace.as_ref(),
        }
    }
}

/// Whether member results keep the calculation record ([`CheckTrace`]) of
/// their governing point.
///
/// A record takes about 50 kB, so a design of tens of thousands of members
/// keeps gigabytes of them. With [`Traces::Skip`] none is built; every other
/// field is the same, and designing one member again
/// ([`check_steel_frame`], [`design_concrete_frame`]) with the same results,
/// result sources and settings gives that member's full result with its
/// record, identical to the one [`Traces::Keep`] would have kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Traces {
    #[default]
    Keep,
    Skip,
}

impl Traces {
    pub fn keep(self) -> bool {
        self == Self::Keep
    }
}

/// Checks every steel frame with the code edition of `settings`. Frames of a
/// member set are designed together as one member (see [`crate::common::member_sets`]).
/// Members are checked in parallel; the results are in the order of the
/// frames and identical to checking them one by one.
pub fn check_steel_model(
    model: &Model,
    results: &AnalysisResults,
    combos: &[ResultSource],
    settings: &SteelDesignSettings,
) -> SteelCheckResults {
    check_steel_model_with(model, results, combos, settings, Traces::Keep)
}

/// [`check_steel_model`], keeping the calculation records or not.
pub fn check_steel_model_with(
    model: &Model,
    results: &AnalysisResults,
    combos: &[ResultSource],
    settings: &SteelDesignSettings,
    traces: Traces,
) -> SteelCheckResults {
    (settings.engine().check_model)(model, results, combos, settings, traces)
}

/// Checks one steel frame (its whole member set when it is in one) with the
/// code edition of `settings`: a one-member result.
pub fn check_steel_frame(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    combos: &[ResultSource],
    settings: &SteelDesignSettings,
) -> SteelCheckResults {
    (settings.engine().check_frame)(model, frame, results, combos, settings, Traces::Keep)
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

/// The registered implementation of a concrete edition. Settings read from
/// files only name implemented editions; any other edition falls back to the
/// legacy edition of its family.
fn concrete_engine(edition: CodeEdition) -> &'static ConcreteEngine {
    registry::concrete_engine(edition)
        .or_else(|| registry::concrete_engine(edition.family.legacy_edition()))
        .or_else(|| registry::concrete_engine(CodeEdition::ACI_318_19))
        .expect("ACI 318-19 is registered")
}

/// Designs every concrete frame with the code edition `code` (a
/// [`ConcreteCode`] stands for its legacy edition). Members are designed in
/// parallel; the results are in the order of the frames and identical to
/// designing them one by one.
pub fn design_concrete_model(
    model: &Model,
    results: &AnalysisResults,
    combos: &[ResultSource],
    code: impl Into<CodeEdition>,
    settings: &ConcreteDesignSettings,
) -> ConcreteResults {
    design_concrete_model_with(model, results, combos, code, settings, Traces::Keep)
}

/// [`design_concrete_model`], keeping the calculation records or not.
pub fn design_concrete_model_with(
    model: &Model,
    results: &AnalysisResults,
    combos: &[ResultSource],
    code: impl Into<CodeEdition>,
    settings: &ConcreteDesignSettings,
    traces: Traces,
) -> ConcreteResults {
    (concrete_engine(code.into()).design_model)(model, results, combos, settings, traces)
}

/// Designs one frame with the code edition `code` (a one-member result list).
pub fn design_concrete_frame(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    combos: &[ResultSource],
    code: impl Into<CodeEdition>,
    settings: &ConcreteDesignSettings,
) -> ConcreteResults {
    (concrete_engine(code.into()).design_frame)(model, frame, results, combos, settings, Traces::Keep)
}

/// Calculation trace of one frame at an output station with the code edition `code`.
#[allow(clippy::too_many_arguments)]
pub fn trace_concrete_frame_at(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
    station_index: usize,
    code: impl Into<CodeEdition>,
    settings: &ConcreteDesignSettings,
) -> Option<CheckTrace> {
    (concrete_engine(code.into()).trace_at)(model, frame, results, source, side, station_index, settings)
}
