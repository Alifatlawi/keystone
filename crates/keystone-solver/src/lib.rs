//! Keystone analysis engine: linear static, P-Delta, modal, response spectrum and
//! linear time history analysis of 3D frames and shells.

mod analysis;
mod assembly;
pub mod elements;
mod error;
pub mod linalg;
pub mod polygons;
pub mod post;
pub mod results;

pub use analysis::{AnalysisInputs, DiaphragmRigidity, RigidityBasis, StoreyRigidity, analysis_mesh, analyze, analyze_with, evaluate_combinations, centres_of_rigidity, storey_centres_of_rigidity, gravity_joint_loads, joint_masses, pattern_joint_forces};
pub use error::AnalysisError;
pub use results::*;
