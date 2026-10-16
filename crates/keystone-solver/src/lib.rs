//! Keystone analysis engine: linear static, P-Delta, modal, response spectrum and
//! linear time history analysis of 3D frames and shells.

mod analysis;
mod assembly;
pub mod elements;
mod error;
pub mod linalg;
pub mod results;

// Public module paths from before the restructure.
pub use analysis::spectrum; // restructure compat
pub use elements::frame as element; // restructure compat
pub use elements::shell; // restructure compat
pub use linalg::skyline; // restructure compat

pub use analysis::{analyze, gravity_joint_loads, pattern_joint_forces};
pub use error::AnalysisError;
pub use results::*;
