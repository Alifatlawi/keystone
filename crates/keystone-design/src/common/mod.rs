//! Parts of member design shared by every material and code: design-code
//! editions and their registry, nationally determined parameters as data,
//! the project's code profile, calculation traces, check status, design
//! settings and their code selection, the dispatch to the selected code,
//! member result rows, member sets, optimisation, the serviceability
//! checks, progress and cancellation of design runs and envelope design.

pub mod dispatch;
pub mod edition;
pub mod envelope;
pub mod member_rows;
pub mod member_sets;
pub mod ndp;
pub mod optimize;
pub mod profile;
pub mod progress;
pub mod registry;
pub mod serviceability;
pub mod settings;
pub mod status;
pub mod trace;

/// Why a frame with a tapered (non-prismatic) section is not designed: the
/// same words for every code. Steel: AISC 360 needs the approach of AISC
/// Design Guide 25 (elastic buckling analysis of the tapered member, checks
/// at many sections) and EN 1993-1-1 the general method of 6.3.4 (αcr,op
/// from an eigenvalue analysis with warping); concrete members with a
/// varying section need the section designed station by station. None of
/// this exists yet, so the check refuses rather than check the start
/// section as if it ran the whole length.
pub fn tapered_refusal(section: &keystone_core::FrameSection, check: &str) -> String {
    format!(
        "section '{}' is tapered (non-prismatic), which the {check} does not support: its member stability rules are for \
         prismatic members (tapered members need AISC Design Guide 25 or the general method of EN 1993-1-1 6.3.4; concrete \
         needs each section checked along the member). The analysis results of the member are valid; check it by hand or \
         with dedicated software",
        section.name
    )
}
