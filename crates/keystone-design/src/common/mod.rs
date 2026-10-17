//! Parts of member design shared by every material and code: design-code
//! editions and their registry, nationally determined parameters as data,
//! the project's code profile, calculation traces, check status, design
//! settings and their code selection, the dispatch to the selected code,
//! member result rows, member sets, optimisation, the serviceability
//! checks, progress and cancellation of design runs, envelope design and
//! live load reduction of the design forces.

pub mod dispatch;
pub mod edition;
pub mod envelope;
pub mod live_reduction;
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

/// Why a frame with a Section Designer section is not designed, unless the
/// section is one standard shape ([`keystone_core::SectionShape::design_shape`]):
/// the code checks classify plates and place bars, which an arbitrary
/// section (several parts, rotated, with openings or bars) does not have.
pub fn designed_refusal(check: &str) -> String {
    format!(
        "Section Designer sections are not supported by the {check} unless they are one standard shape placed without \
         rotation or mirror, in the section's material, without openings or bars (they are then checked as that shape). \
         The code rules need the shape's plates and reinforcement (classification, local and lateral buckling, bar layout), \
         which an arbitrary section does not have. The analysis uses the section's computed properties; check the member \
         by hand or with dedicated software"
    )
}

/// Why a frame with a tapered (non-prismatic) section is not designed: the
/// same words for every code. Steel: AISC 360 needs the approach of AISC
/// Design Guide 25 (elastic buckling analysis of the tapered member, checks
/// at many sections) and EN 1993-1-1 the general method of 6.3.4 (αcr,op
/// from an eigenvalue analysis with warping); concrete members with a
/// varying section need the section designed station by station. None of
/// this exists yet, so the check refuses rather than check the start
/// section as if it ran the whole length.
/// Why a curved frame is not designed: the member checks are for straight
/// members (SAP2000 designs each straight segment of a curved frame as a
/// member of its own; arches need in-plane and out-of-plane buckling of the
/// arch as a whole, which no straight-member rule covers).
pub fn curved_refusal(frame: &keystone_core::Frame, check: &str) -> String {
    format!(
        "frame '{}' is curved, which the {check} does not support: its member rules are for straight members (arches and \
         curved beams need the buckling of the curved member as a whole). The analysis results of the member are valid; \
         check it by hand or with dedicated software",
        frame.name
    )
}

pub fn tapered_refusal(section: &keystone_core::FrameSection, check: &str) -> String {
    format!(
        "section '{}' is tapered (non-prismatic), which the {check} does not support: its member stability rules are for \
         prismatic members (tapered members need AISC Design Guide 25 or the general method of EN 1993-1-1 6.3.4; concrete \
         needs each section checked along the member). The analysis results of the member are valid; check it by hand or \
         with dedicated software",
        section.name
    )
}
