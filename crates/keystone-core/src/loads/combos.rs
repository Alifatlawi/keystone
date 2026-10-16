//! Load combinations and result sources.

use crate::ids::{CaseId, ComboId, Named};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComboType {
    LinearAdd,
    Envelope,
    AbsAdd,
    Srss,
}

impl ComboType {
    pub const ALL: [ComboType; 4] = [Self::LinearAdd, Self::Envelope, Self::AbsAdd, Self::Srss];

    pub fn label(self) -> &'static str {
        match self {
            Self::LinearAdd => "Linear add",
            Self::Envelope => "Envelope",
            Self::AbsAdd => "Absolute add",
            Self::Srss => "SRSS",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ResultSource {
    Case(CaseId),
    Combo(ComboId),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ComboItem {
    pub source: ResultSource,
    pub factor: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Combination {
    pub name: String,
    pub kind: ComboType,
    pub items: Vec<ComboItem>,
}

impl Named for Combination {
    fn name(&self) -> &str {
        &self.name
    }
}
