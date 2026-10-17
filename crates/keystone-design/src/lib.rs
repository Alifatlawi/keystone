//! Keystone member design, organised by material and design code:
//!
//! * [`steel`]: steel members to AISC 360-16 ([`steel::aisc360`], LRFD and
//!   ASD), AISC 360-22 ([`steel::aisc360_22`], the same implementation
//!   evaluated to the 2022 edition) and EN 1993-1-1 ([`steel::en1993`]), on the shared section data of
//!   [`steel::section`];
//! * [`concrete`]: reinforced-concrete frames to ACI 318-19
//!   ([`concrete::aci318`]) and EN 1992-1-1 ([`concrete::en1992`]), on the
//!   shared strain-compatibility column section of [`concrete::section`];
//! * [`common`]: calculation traces, check status, the design settings and the
//!   dispatch to the selected code, member result rows, member sets,
//!   optimisation and the serviceability checks.
//!
//! The steel code is selected with [`DesignCode`] and run by
//! [`check_steel_model`]; the concrete code with [`ConcreteCode`] and
//! [`design_concrete_model`]. Each code is selectable by edition
//! ([`CodeEdition`], [`DesignStandard`]): the implemented editions are listed
//! in [`common::registry`], nationally determined parameters are versioned
//! data ([`common::ndp`], files under `data/codes/`), and
//! [`DesignSettings::code_profile`] summarises the selected codes. Every check also returns a calculation trace
//! ([`common::trace::CheckTrace`]) of its governing point.
//!
//! All quantities are SI (N, m, Pa). Required strengths are taken directly
//! from the analysis results: second-order effects must already be included
//! in the analysis. Each code module lists what it covers and what it does
//! not.

pub mod common;
pub mod concrete;
pub mod steel;

pub use common::dispatch::{
    ConcreteResults, SteelCheckResults, Traces, check_steel_frame, check_steel_model, check_steel_model_with,
    design_concrete_frame, design_concrete_model, design_concrete_model_with, trace_concrete_frame_at,
};
pub use common::edition::{AnnexId, ClauseRef, CodeEdition, CodeFamily, DesignStandard};
pub use common::envelope::{DesignMode, EnvelopeBasis, EnvelopeValues, envelope_basis};
pub use common::live_reduction::{ReducedBasis, live_reduction_basis};
pub use common::progress::{Cancelled, DesignProgress};
pub use common::profile::{CodeProfile, ProfileEntry};
pub use common::registry::EditionWarning;
pub use common::optimize::{
    IterationSummary, MemberOutcome, OptimizeEnd, OptimizeOptions, OptimizeReport, SectionChange,
    SectionComparison, compare_sections, optimize_steel,
    optimize_steel_with_progress, section_weight_per_length, sections_by_weight, total_steel_weight,
};
pub use common::settings::{ConcreteCode, DesignCode, DesignSettings, SteelCodeChoice, SteelDesignSettings};
pub use common::status::{CheckStatus, EnvelopeSide};
pub use steel::aisc360::angles::{
    AngleAxes, AngleMember, angle_axes, double_angle_ri, e6_spacing_limit, h2_interaction, h2_interaction_traced, modified_slenderness,
};
pub use steel::aisc360::compression::BuiltUp;
pub use steel::aisc360::check::{
    GoverningPoint, MemberCapacity, MemberCheck, check_frame, check_model, trace_frame_at,
};
pub use steel::aisc360::classify::{Classification, ElementClass, ElementSlenderness};
pub use steel::aisc360::interaction::{
    Interaction, cb_for_segment, cb_for_segment_traced, cb_from_moments, h1_interaction,
    h1_interaction_traced,
};
pub use steel::aisc360::params::{
    AngleCompression, AngleLeg, ConnectorKind, Connectors, DesignMethod, InteractionMethod, SteelDesignParams, WarpingRestraint,
};
pub use steel::aisc360::torsion::{
    OpenSection, OpenTorsionCheck, TorsionAtPoint, TorsionalStrength, TwistAt, h3_interaction, hss_torsional_strength,
    hss_torsional_strength_traced, open_section, open_torsion_check, twist_derivatives, warping_properties,
};
pub use steel::aisc360::h2::{h2_general, h2_general_traced};
pub use steel::aisc360::{
    BendingAxis, CompressionStrength, FlexureStrength, MomentSense, ShearStrength, TensionStrength,
    compression, compression_of_member, compression_traced, flexure, flexure_for, flexure_traced,
    shear, shear_traced, tension, tension_traced, tension_with_shear_lag,
};
pub use steel::section::{SteelSection, SteelShape};
