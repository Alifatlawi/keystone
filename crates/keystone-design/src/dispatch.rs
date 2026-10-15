//! Runs the steel checks of the design code selected in the settings.

use crate::check::MemberCheck;
use crate::ec3::Ec3MemberCheck;
use crate::params::{DesignCode, SteelDesignSettings};
use keystone_core::{Model, ResultSource};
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
/// member set are designed together as one member (see [`crate::member_sets`]).
pub fn check_steel_model(
    model: &Model,
    results: &AnalysisResults,
    combos: &[ResultSource],
    settings: &SteelDesignSettings,
) -> SteelCheckResults {
    match settings.code {
        DesignCode::Aisc360_16 => SteelCheckResults::Aisc360_16(
            crate::member_sets::check_model_aisc(model, results, combos, settings),
        ),
        DesignCode::En1993_1_1 => SteelCheckResults::En1993_1_1(
            crate::member_sets::check_model_ec3(model, results, combos, &settings.ec3),
        ),
    }
}
