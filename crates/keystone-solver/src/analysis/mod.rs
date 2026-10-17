//! Model preparation, assembly, solution and result recovery.
//!
//! Every joint DOF maps to a linear combination of equations ([`DofMap`]): a
//! free DOF is one equation, a restrained or inactive DOF none, and a DOF tied
//! to a rigid diaphragm three (the diaphragm master's UX, UY and RZ).
//!
//! The pieces: [`prepared`] builds the model, [`loads`] turns patterns into case
//! loads, [`linear_static`], [`pdelta`], [`direct_analysis`] and [`modal`] solve,
//! [`spectrum`] and [`time_history`] build on the modes, and [`driver`] runs a
//! whole model.

pub(crate) mod area_edges;
pub(crate) mod area_mesh;
mod combos;
mod diagnose;
mod direct_analysis;
mod driver;
mod frame_mesh;
mod free_loads;
mod linear_static;
mod loads;
mod modal;
mod opening_loads;
mod pdelta;
mod prepared;
mod rigidity;
pub mod spectrum;
mod time_history;

pub(crate) use prepared::Prepared;
pub use combos::evaluate_combinations;
pub use driver::{AnalysisInputs, analysis_mesh, analyze, analyze_with, gravity_joint_loads, joint_masses, pattern_joint_forces};
pub use rigidity::{DiaphragmRigidity, RigidityBasis, StoreyRigidity, centres_of_rigidity, storey_centres_of_rigidity, storey_floor_diaphragm};
