//! Steel member checks to ANSI/AISC 360-16 (LRFD and ASD) for I-shapes,
//! channels, rectangular and round HSS, solid bars, single angles, tees and
//! double angles: local-buckling classification (B4.1), tension (D2, with the
//! shear lag factor of D3), compression (E3, E4, E5, E7), flexure (F2 to F11),
//! shear (G2 to G6), combined forces (H1.1; H2 for single angles, and for any
//! other shape on request, [`h2`]) and torsion (H3, on request: H3.1/H3.2 for
//! HSS, H3.3 with the stresses of AISC Design Guide 9, [`torsion`]). Angles,
//! tees and double angles are in [`angles`], which lists its assumptions; the
//! E6 modified slenderness of double angles with intermediate connectors is
//! applied when the connectors are given.
//!
//! Every AISC 360-16 check also returns a calculation trace
//! ([`crate::common::trace::CheckTrace`]) of its governing point: section properties,
//! classification, demands, each strength with its formula, substituted
//! inputs and clause, and the final ratios. [`trace_frame_at`] builds the same
//! trace for any other station and result source.
//!
//! The equations are implemented from the published design formulas; the
//! comments reference the clause or equation number. All quantities are SI
//! (N, m, Pa). Required strengths are taken directly from the analysis
//! results: second-order effects must already be included in the analysis.
//! When the model's P-Delta options use the direct analysis method
//! ([`keystone_core::DirectAnalysis`]) the checks take K = 1 for flexural
//! buckling (C3); otherwise the K factors of the parameters apply.
//!
//! The same implementation also computes AISC 360-22: the calculation
//! context carries the edition ([`edition::Spec`]) and the clauses that
//! changed branch on it; the 360-22 engine and its documentation are in
//! [`crate::steel::aisc360_22`]. The public functions of this module
//! (`compression`, `flexure`, `check_frame`, …) are AISC 360-16.
//!
//! Not covered: general sections (reported as not supported), H1.2 / H1.3,
//! web local yielding and crippling (chapter J), stiffened webs, built-up
//! I-shapes (flange limits of rolled shapes are used), channels with
//! noncompact elements in major-axis flexure, rectangular HSS with slender
//! webs in flexure, the geometric-axis simplification of F10 for single
//! angles (the principal-axis approach is used), and second-order
//! amplification of torsion.
//!
//! Nominal and available member strengths to AISC 360-16 chapters D, E, F and G.
//!
//! Each function returns the nominal strength together with the resistance
//! factor φ (LRFD) and safety factor Ω (ASD) of the governing limit state,
//! and an identifier of the equation or clause that produced it. Functions
//! return `Err` with a reason for cases outside the implemented scope instead
//! of returning an unconservative value.
//!
//! Every function has a `*_traced` variant that runs the same computation and
//! also records each intermediate quantity in a [`crate::common::trace::TraceSection`]: the traced
//! and untraced variants share one implementation, so their results are
//! identical.
//!
//! Single angles, tees and double angles are computed in [`angles`];
//! the functions here dispatch to it.

use crate::common::dispatch::SteelCheckResults;
use crate::common::edition::CodeEdition;
use crate::common::registry::{Engine, Registration, SteelEngine};
pub use edition::Spec;

/// The edition this module implements.
pub const EDITION: CodeEdition = CodeEdition::AISC_360_16;

/// Registration of AISC 360-16 in [`crate::common::registry`].
pub const REGISTRATION: Registration = Registration {
    edition: EDITION,
    title: "ANSI/AISC 360-16 Specification for Structural Steel Buildings",
    engine: Engine::Steel(SteelEngine {
        check_model: |m, r, c, s, t| {
            SteelCheckResults::Aisc360_16(crate::common::member_sets::check_model_aisc_with(m, r, c, s, t, Spec::V16))
        },
        check_frame: |m, f, r, c, s, t| {
            SteelCheckResults::Aisc360_16(vec![crate::common::member_sets::check_frame_aisc_with(m, f, r, c, s, t, Spec::V16)])
        },
        trace_at: |m, f, r, src, side, k, s| crate::common::member_sets::trace_aisc_steel_at(m, f, r, src, side, k, s, Spec::V16),
    }),
};

pub mod angles;
pub mod check;
pub mod classify;
pub mod compression;
pub mod edition;
pub mod shear_lag;
pub mod flexure;
pub mod h2;
pub mod interaction;
pub mod params;
pub mod shear;
pub mod sidesway;
pub mod tension;
pub mod torsion;
pub mod trace;

// The strength functions of chapters D to G, as the former `strength` module
// offered them.
pub use compression::*;
pub use flexure::*;
pub use shear::*;
pub use tension::*;
pub(crate) use trace::*;
