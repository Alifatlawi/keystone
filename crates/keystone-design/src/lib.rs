//! Keystone member design.
//!
//! Steel member checks to EN 1993-1-1 (Eurocode 3) are in [`ec3`]; the
//! design code is selected with [`DesignCode`] and [`check_steel_model`].
//! Reinforced-concrete frame design is in [`concrete`] (ACI 318-19) and
//! [`ec2`] (EN 1992-1-1), selected with [`ConcreteCode`] and
//! [`concrete::design_concrete_model`].
//!
//! Steel member checks to ANSI/AISC 360-16 (LRFD and ASD) for I-shapes,
//! channels, rectangular and round HSS, and solid bars: local-buckling
//! classification (B4.1), tension (D2), compression (E3, E4, E7), flexure
//! (F2 to F8, F11), shear (G2, G4, G5, G6) and combined forces (H1.1).
//!
//! Every AISC 360-16 check also returns a calculation trace
//! ([`trace::CheckTrace`]) of its governing point: section properties,
//! classification, demands, each strength with its formula, substituted
//! inputs and clause, and the final ratios. [`trace_frame_at`] builds the same
//! trace for any other station and result source.
//!
//! The equations are implemented from the published design formulas; the
//! comments reference the clause or equation number. All quantities are SI
//! (N, m, Pa). Required strengths are taken directly from the analysis
//! results: second-order effects must already be included in the analysis
//! (e.g. a P-Delta case with the direct analysis method, K = 1).
//!
//! Not covered: angles, tees and general sections (reported as not
//! supported), torsion, H1.2 / H1.3 / H2, web local yielding and crippling
//! (chapter J), stiffened webs, built-up I-shapes (flange limits of rolled
//! shapes are used), channels with noncompact elements in major-axis flexure,
//! and rectangular HSS with slender webs in flexure.

pub mod check;
pub mod concrete;
pub mod design_settings;
pub mod dispatch;
pub mod ec2;
pub mod ec3;
pub mod interaction;
pub mod member_rows;
pub mod member_sets;
pub mod optimize;
pub mod params;
pub mod section;
pub mod service_settings;
pub mod serviceability;
pub mod strength;
pub mod trace;

pub use check::{
    CheckStatus, EnvelopeSide, GoverningPoint, MemberCapacity, MemberCheck, check_frame,
    check_model, trace_frame_at,
};
pub use design_settings::{ConcreteCode, DesignSettings, SteelCodeChoice};
pub use dispatch::{SteelCheckResults, check_steel_model};
pub use interaction::{
    Interaction, cb_for_segment, cb_for_segment_traced, cb_from_moments, h1_interaction,
    h1_interaction_traced,
};
pub use optimize::{
    IterationSummary, MemberOutcome, OptimizeEnd, OptimizeOptions, OptimizeReport, SectionChange,
    SectionComparison, compare_sections, optimize_steel,
    optimize_steel_with_progress, section_weight_per_length, sections_by_weight, total_steel_weight,
};
pub use params::{DesignCode, DesignMethod, SteelDesignParams, SteelDesignSettings};
pub use section::{Classification, ElementClass, ElementSlenderness, SteelSection, SteelShape};
pub use strength::{
    BendingAxis, CompressionStrength, FlexureStrength, ShearStrength, TensionStrength, compression,
    compression_traced, flexure, flexure_traced, shear, shear_traced, tension, tension_traced,
};
