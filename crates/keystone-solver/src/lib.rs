//! Keystone analysis engine: linear static, P-Delta and modal analysis of 3D frames.

mod analysis;
mod combos;
pub mod element;
mod error;
mod modal;
mod ordering;
pub mod results;
pub mod shell;
pub mod skyline;
pub mod spectrum;

pub use analysis::analyze;
pub use error::AnalysisError;
pub use results::*;
