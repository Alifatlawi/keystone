//! Outcome of a member check, shared by every design code.

use serde::Serialize;

/// Which side of an envelope the demands were taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum EnvelopeSide {
    Max,
    Min,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum CheckStatus {
    /// Governing ratio ≤ 1.0.
    Pass,
    /// Governing ratio > 1.0.
    Overstressed,
    /// The shape or a required limit state is outside the implemented scope;
    /// no ratio is reported.
    NotSupported(String),
    /// None of the requested result sources had results for the member.
    NoResults,
}

impl CheckStatus {
    pub fn label(&self) -> &str {
        match self {
            Self::Pass => "OK",
            Self::Overstressed => "Overstressed",
            Self::NotSupported(_) => "Not supported",
            Self::NoResults => "No results",
        }
    }
}
