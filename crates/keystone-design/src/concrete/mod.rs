//! Reinforced-concrete frame design: the strain-compatibility column section
//! shared by the codes ([`section`]), the interaction-diagram data
//! ([`diagram`]), ACI 318-19 ([`aci318`]) and EN 1992-1-1 ([`en1992`]).
//! [`crate::common::dispatch`] runs the code selected in the design settings.

pub mod aci318;
pub mod diagram;
pub mod en1992;
pub mod flange;
pub mod section;

pub use diagram::{ColumnInteraction, DemandPoint, PmCurve, moment_angle, project, ratio_on_curve};
pub use section::{
    CapacityRatio, ColumnSection, ColumnShape, InteractionPoint, InteractionSurface, SectionLaw,
};
