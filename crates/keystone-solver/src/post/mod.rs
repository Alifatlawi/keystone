//! Post-processing of analysis results: section cuts and storey results.
//!
//! * [`section_cuts`]: resultant forces through a cut (by group or plane) for
//!   every case and combination, envelopes included;
//! * [`storeys`]: storey shears and overturning moments (cuts at the storey
//!   bottoms), masses and centres of mass, centres of rigidity, drifts and
//!   storey stiffness.

pub mod section_cuts;
pub mod storeys;

pub use section_cuts::{CutForces, CutGeometry, CutResult, cut_forces, linear_response, section_cut_results};
pub use storeys::{DriftStats, FloorKind, FloorPoint, StoreyInfo, StoreyResults, StoreyRow, storey_results};
