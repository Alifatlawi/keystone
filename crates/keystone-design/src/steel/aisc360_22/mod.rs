//! Steel member checks to ANSI/AISC 360-22 (LRFD and ASD), registered
//! beside AISC 360-16 (decision 0004).
//!
//! Sources: ANSI/AISC 360-22, *Specification for Structural Steel
//! Buildings*, August 1, 2022 (free PDF from aisc.org, read from the Wayback
//! Machine copy of `a360-22w.pdf`), and AISC's *Comparison of ANSI/AISC
//! 360-22 to ANSI/AISC 360-16* (Desch and Gudhibandi, 37 pages, Wayback copy
//! of `2022-to-2016-spec-comparison.pdf`). Every clause below was read in the
//! 2022 Specification itself; the comparison document says which ones
//! changed. Comments paraphrase; no text of the Specification is copied.
//!
//! The 360-22 engine runs the shared AISC 360 implementation of
//! [`crate::steel::aisc360`] with the edition set to [`Spec::V22`]; where a
//! clause is unchanged both editions run the same code. For the members
//! Keystone checks, 360-22 differs from 360-16 in:
//!
//! | Clause | 360-22 | Keystone |
//! |---|---|---|
//! | A3.1a, Table A3.1 | listed materials (new table) | data `data/codes/aisc360/2022/listed-materials.toml`; the check sheet notes whether the material name gives a listed ASTM designation ([`materials`]) |
//! | B4.1 | Table B4.1b presumes flanges continuously connected to the webs; new B4.1b(g): round HSS width D, design wall thickness | limits unchanged; noted on the check sheet |
//! | C2.3 | Pns of slender-element sections = Fy·Ae with Ae of E7 at Fn = Fy (360-16 already had Fy·Ae, without the stress of Ae) | for either edition the analysis takes Pns = Fy·Ae for τb ([`crate::steel::aisc360::check::direct_analysis_pns`] through `SteelDesignSettings::analysis_inputs`, Ae at Fn = Fy), and the check notes it ([`crate::steel::aisc360::compression::cross_section_strength`]) |
//! | D3, Table D3.1 | Cases 5 and 6 for HSS revised | U is a design parameter; [`crate::steel::aisc360::shear_lag`] computes it for both editions |
//! | Chapter E | Fcr renamed Fn (equations unchanged) | traces use Fn |
//! | E4(d), E4(e) | doubly symmetric I-members with lateral bracing offset from the shear centre, Eq. E4-10 to E4-12; E4(f) others by analysis | design parameters `bracing_offset_minor` (ya) and `bracing_offset_major` (xa); both, or another shape, are reported as not supported (E4(f)) |
//! | F6.2(c) | Eq. F6-4 coefficient 0.70 (360-16: 0.69) | implemented (also in Keystone's F6 treatment of tees) |
//! | F7.2(b), F7.3(b) | F7-2 and F7-6 as interpolations between λp and λr | implemented (differs from 360-16 in the third digit) |
//! | F7.3(c) | slender webs with compact or noncompact flanges: Mn = Rpg·Fy·S (F7-7) only; compression flange local buckling removed | implemented (360-16 slender webs remain not supported); slender webs with slender flanges not supported (not addressed by 360-22) |
//! | F7.4 | renumbered F7-8 to F7-11 | clause references follow 360-22 |
//! | F11.1 | rectangular bars Mp ≤ 1.5FySx (F11-1), rounds ≤ 1.6FySx (F11-2); F11.2 renumbered F11-3 to F11-5 | implemented (no change in value: Z = 1.5S for a rectangle) |
//! | F13.1, F13.2 | bolt-hole wording; web-area ratio limit of built-up I-members | not used: Keystone checks no tension-flange holes and no built-up I-members |
//! | G2.1 to G2.4 | new G2.3, tension field action in end panels; G2.4 h/tw limit | not used: Keystone models webs without transverse stiffeners (G2.1, kv = 5.34); noted on the check sheet |
//! | Chapter H | H1.1 definitions only; H1-1a/b and H2-1 unchanged | unchanged (shared code) |
//!
//! Everything else that Keystone checks (F1 to F5, F8 to F10, G3 to G6, H1,
//! H2, E3, E5, E7, D2) has the same equations and numbers in both editions.
//! Not covered, as for 360-16: general sections, torsion (H3), H1.2/H1.3,
//! chapter J, built-up I-members, channels with noncompact elements in
//! major-axis flexure, and the E6 connector rules of double angles.

pub mod materials;

use crate::common::dispatch::SteelCheckResults;
use crate::common::edition::CodeEdition;
use crate::common::registry::{Engine, Registration, SteelEngine};
use crate::common::status::EnvelopeSide;
use crate::common::trace::{CheckTrace, TraceSection};
use crate::steel::aisc360::check::MemberCheck;
use crate::steel::aisc360::classify::Classification;
use crate::steel::aisc360::params::{DesignMethod, SteelDesignParams};
use crate::steel::aisc360::{
    BendingAxis, CompressionStrength, FlexureStrength, MomentSense, ShearStrength, Spec, TensionStrength, Tr,
};
use crate::steel::section::SteelSection;
use keystone_core::{FrameId, Model, ResultSource};
use keystone_solver::AnalysisResults;

pub use crate::steel::aisc360::compression::BracingOffset;
pub use crate::steel::aisc360::shear_lag::{HssGusset, ShearLag};

/// The edition this module implements.
pub const EDITION: CodeEdition = CodeEdition::AISC_360_22;

/// Registration of AISC 360-22 in [`crate::common::registry`]. The results
/// have the AISC 360 member-check type (the `Aisc360_16` variant of
/// [`SteelCheckResults`] holds AISC 360 checks of either edition; each trace
/// names its edition).
pub const REGISTRATION: Registration = Registration {
    edition: EDITION,
    title: "ANSI/AISC 360-22 Specification for Structural Steel Buildings",
    engine: Engine::Steel(SteelEngine {
        check_model: |m, r, c, s, t| {
            SteelCheckResults::Aisc360_16(crate::common::member_sets::check_model_aisc_with(m, r, c, s, t, Spec::V22))
        },
        check_frame: |m, f, r, c, s, t| {
            SteelCheckResults::Aisc360_16(vec![crate::common::member_sets::check_frame_aisc_with(m, f, r, c, s, t, Spec::V22)])
        },
        trace_at: |m, f, r, src, side, k, s| crate::common::member_sets::trace_aisc_steel_at(m, f, r, src, side, k, s, Spec::V22),
    }),
};

/// AISC 360-22 compressive strength (E3, E4, E5, E7) with the lateral
/// bracing at the shear centre.
pub fn compression(
    sec: &SteelSection,
    class: &Classification,
    lc33: f64,
    lc22: f64,
    lcz: f64,
    method: DesignMethod,
) -> Result<CompressionStrength, String> {
    compression_braced(sec, class, lc33, lc22, lcz, method, BracingOffset::default())
}

/// AISC 360-22 compressive strength with lateral bracing offset from the
/// shear centre (E4(d), E4(e)).
pub fn compression_braced(
    sec: &SteelSection,
    class: &Classification,
    lc33: f64,
    lc22: f64,
    lcz: f64,
    method: DesignMethod,
    offset: BracingOffset,
) -> Result<CompressionStrength, String> {
    crate::steel::aisc360::compression_with(sec, class, lc33, lc22, lcz, method, None, offset, &mut Tr::off_in(Spec::V22))
}

/// [`compression_braced`] that also records the calculation in `trace`.
#[allow(clippy::too_many_arguments)]
pub fn compression_traced(
    sec: &SteelSection,
    class: &Classification,
    lc33: f64,
    lc22: f64,
    lcz: f64,
    method: DesignMethod,
    offset: BracingOffset,
    trace: &mut TraceSection,
) -> Result<CompressionStrength, String> {
    crate::steel::aisc360::compression_with(sec, class, lc33, lc22, lcz, method, None, offset, &mut Tr::on_in(trace, Spec::V22))
}

/// AISC 360-22 nominal and available flexural strength about `axis`.
pub fn flexure(
    sec: &SteelSection,
    class: &Classification,
    axis: BendingAxis,
    lb: f64,
    cb: f64,
    method: DesignMethod,
) -> Result<FlexureStrength, String> {
    crate::steel::aisc360::flexure_with(sec, class, axis, lb, cb, method, MomentSense::UNKNOWN, &mut Tr::off_in(Spec::V22))
}

/// [`flexure`] that also records the calculation in `trace`.
pub fn flexure_traced(
    sec: &SteelSection,
    class: &Classification,
    axis: BendingAxis,
    lb: f64,
    cb: f64,
    method: DesignMethod,
    trace: &mut TraceSection,
) -> Result<FlexureStrength, String> {
    crate::steel::aisc360::flexure_with(sec, class, axis, lb, cb, method, MomentSense::UNKNOWN, &mut Tr::on_in(trace, Spec::V22))
}

/// AISC 360-22 shear strength (chapter G, same equations as 360-16).
pub fn shear(sec: &SteelSection, axis: BendingAxis, length: f64, method: DesignMethod) -> ShearStrength {
    crate::steel::aisc360::shear_with(sec, axis, length, method, &mut Tr::off_in(Spec::V22))
}

/// AISC 360-22 tensile strength (D2) with Ae = U·An (D3-1).
pub fn tension(sec: &SteelSection, net_area_ratio: f64, shear_lag: f64, method: DesignMethod) -> TensionStrength {
    crate::steel::aisc360::tension_with(sec, net_area_ratio, shear_lag, method, &mut Tr::off_in(Spec::V22))
}

/// Shear lag factor U of Table D3.1 (360-22 Cases 5 and 6) for an HSS gusset
/// connection of length `l`.
pub fn hss_shear_lag(connection: HssGusset, l: f64) -> Result<ShearLag, String> {
    crate::steel::aisc360::shear_lag::hss_gusset_shear_lag(Spec::V22, connection, l)
}

/// Checks one frame to AISC 360-22 (see [`crate::check_frame`] for 360-16).
pub fn check_frame(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &SteelDesignParams,
) -> MemberCheck {
    crate::steel::aisc360::check::check_frame_with(model, frame, results, combos, params, crate::Traces::Keep, Spec::V22)
}

/// The AISC 360-22 calculation trace of a frame at one output station.
pub fn trace_frame_at(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
    station_index: usize,
    params: &SteelDesignParams,
) -> Option<CheckTrace> {
    crate::steel::aisc360::check::trace_frame_at_in(model, frame, results, source, side, station_index, params, Spec::V22)
}
