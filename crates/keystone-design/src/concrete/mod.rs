//! Reinforced-concrete frame design: the strain-compatibility column section
//! shared by the codes ([`section`]), the interaction-diagram data
//! ([`diagram`]), ACI 318-19 ([`aci318`]) and EN 1992-1-1 ([`en1992`]).
//! [`crate::common::dispatch`] runs the code selected in the design settings.

pub mod aci318;
pub mod diagram;
pub mod en1992;
pub mod section;

pub use diagram::{ColumnInteraction, DemandPoint, PmCurve, moment_angle, project, ratio_on_curve};
pub use section::{
    CapacityRatio, ColumnSection, ColumnShape, InteractionPoint, InteractionSurface, SectionLaw,
};

// restructure compat: `keystone_design::concrete::X` used to be the ACI 318-19
// module and the concrete dispatch; remove after the app imports are updated.
pub use crate::common::dispatch::{
    ConcreteResults, design_concrete_frame, design_concrete_model, trace_concrete_frame_at,
};
pub use aci318::{
    BeamBars, BeamDesign, BeamMode, BeamStation, ColumnDesign, ColumnLayout, ColumnMode,
    ConcreteDesign, ConcreteDesignParams, ConcreteDesignSettings, ConcreteGoverning,
    ConcreteMaterial, ConcreteMemberKind, ConcreteMemberType, Confinement, FlexuralCapacity,
    FlexureCheck, FlexureDesign, Governed, AxisInput, Magnification, ShearCheck, ShearDesign,
    TorsionDesign, beta1, check_flexure, cm_factor, critical_load, design_flexure, design_frame,
    design_model, design_shear, design_torsion_rect, end_moment_ratio, magnifier, magnify_nonsway,
    nonsway_limit, phi_from_strain, rect_flexural_strength, resolve_kind, torsion_threshold,
    trace_frame_at,
};
