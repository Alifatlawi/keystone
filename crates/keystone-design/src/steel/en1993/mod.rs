//! Steel member checks to EN 1993-1-1 (Eurocode 3) for rolled I/H sections,
//! channels, rectangular and circular hollow sections, solid bars, single
//! angles, tees and double angles (the last three in `angles.rs`, which lists
//! its methods and sources).
//!
//! Implemented from the design rules of the standard; comments cite clauses
//! (e.g. "6.3.2.2"). All quantities are SI (N, m, Pa). Axis naming follows
//! Eurocode 3: y-y is the major axis (Keystone local 3, M3) and z-z the minor
//! axis (local 2, M2).
//!
//! Covered:
//! * classification, 5.5 / Table 5.2, for the actual combination of NEd,
//!   My,Ed and Mz,Ed at each station (internal parts with α and ψ, outstands
//!   with kσ, CHS d/t);
//! * cross-section resistance, 6.2.3 tension, 6.2.4 compression, 6.2.5
//!   bending (plastic / elastic / effective), 6.2.6 shear, 6.2.8 bending and
//!   shear, 6.2.9 bending and axial force (6.2.9.1 reduced plastic moments for
//!   I/H, RHS and CHS; 6.2.9.2 / 6.2.9.3 elastic summation), 6.2.10;
//! * class 4 effective properties (EN 1993-1-5 4.4) for I/H and RHS;
//! * member buckling, 6.3.1 flexural (Table 6.2 curve selection), 6.3.1.4
//!   torsional (I/H) and torsional-flexural (channel) buckling, 6.3.2
//!   lateral-torsional buckling by 6.3.2.2 or 6.3.2.3, and 6.3.3 with the
//!   Annex B (Method 2) interaction factors.
//!
//! Every checked member carries a calculation trace of its governing point
//! ([`Ec3MemberCheck::trace`]); [`trace_frame_at`] builds the same trace for
//! any station and result source on demand.
//!
//! Not covered (reported as not supported, never as passing): general
//! sections; class 4 channels and class 4 CHS; angles, tees and double angles
//! that are class 4 in bending; webs needing a
//! shear buckling check (hw/tw > 72ε/η). Not checked: torsion (6.2.7),
//! bearing / transverse forces (EN 1993-1-5 section 6), net-section holes
//! other than through the Anet/A ratio, Annex A (Method 1), 6.3.4, and
//! built-up members (6.4). See the individual modules for the simplifications.

use crate::common::dispatch::SteelCheckResults;
use crate::common::edition::CodeEdition;
use crate::common::registry::{Engine, Registration, SteelEngine};

/// The edition this module implements (first-generation Eurocode 3).
pub const EDITION: CodeEdition = CodeEdition::EN_1993_1_1_2005;

/// Registration of EN 1993-1-1:2005 in [`crate::common::registry`].
pub const REGISTRATION: Registration = Registration {
    edition: EDITION,
    title: "EN 1993-1-1:2005 Eurocode 3: Design of steel structures, Part 1-1: General rules and rules for buildings",
    engine: Engine::Steel(SteelEngine {
        check_model: |m, r, c, s, t| SteelCheckResults::En1993_1_1(crate::common::member_sets::check_model_ec3_with(m, r, c, &s.ec3, t)),
        check_frame: |m, f, r, c, s, t| {
            SteelCheckResults::En1993_1_1(vec![crate::common::member_sets::check_frame_ec3_with(m, f, r, c, &s.ec3, t)])
        },
        trace_at: crate::common::member_sets::trace_ec3_steel_at,
    }),
};

mod angles;
pub mod buckling;
pub mod check;
pub mod classify;
pub mod effective;
pub mod params;
pub mod resistance;
mod sheet;

pub use buckling::{
    AnnexBInput, BeamColumnInteraction, BucklingCurve, C1Factor, C1Method, FlexuralBuckling,
    LateralTorsional, MomentDiagram, SN003_C1_LINEAR, annex_b, c1_linear_published, flexural_buckling, flexural_curves, lateral_torsional, ltb_curve, mcr,
    reduction_factor,
};
pub use check::{
    Ec3Classes, Ec3GoverningPoint, Ec3MemberCheck, MemberDetail, SectionDetail, check_frame,
    check_model, trace_frame_at,
};
pub use classify::{
    Ec3Classification, PartClass, PartKind, SectionClass, classify, classify_bending_y,
    classify_bending_z, classify_compression, epsilon,
};
pub use effective::{EffectiveProperties, PlateReduction, effective_properties};
pub use params::{Ec3DesignSettings, Ec3Ndp, Ec3Params, HollowSectionProcess, LtbMethod};
pub use resistance::{SectionCheck, SectionResistance, section_check, section_resistance};
