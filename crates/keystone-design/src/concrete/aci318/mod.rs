//! Reinforced-concrete frame design to ACI 318-19 (SI units: N, m, Pa).
//! EN 1992-1-1 is in [`crate::concrete::en1992`]; [`dispatch`] runs the code selected in
//! the design settings.
//!
//! * Beams (rectangular): required top and bottom longitudinal steel at
//!   every output station for +M3 and −M3 (singly reinforced, or doubly
//!   reinforced beyond the tension-controlled limit), minimum steel (9.6.1.2,
//!   9.6.1.3), shear reinforcement Av/s with Vc from Table 22.5.5.1 (a),
//!   Av,min (9.6.3) and the maximum spacing (9.7.6.2.2), and torsion: the
//!   threshold of 22.7.4.1 and, when exceeded, At/s, Al and the cross-section
//!   limit of 22.7.7.1 (θ = 45°). In check mode ([`BeamMode::Check`]) the
//!   provided bars ([`BeamBars`]) give demand/capacity ratios: Mu/φMn by
//!   strain compatibility, Vu/φVn with the provided stirrups and, where
//!   torsion must be designed, (Av + 2At)/s over the provided stirrups.
//! * Columns (rectangular and circular): biaxial P–M2–M3 interaction by
//!   strain compatibility with φ from the net tensile strain, the axial
//!   cut-off φPn,max (22.4.2.1), a capacity ratio by the radial method (see
//!   [`interaction`]), design mode (smallest steel ratio in 1 %–8 % that
//!   satisfies every combination) or check mode (given bars), shear with the
//!   axial-force term of 22.5.5.1, slenderness (6.2.5) and non-sway moment
//!   magnification (6.6.4.5) with EI = 0.4·Ec·Ig/(1 + βdns).
//!
//! Axis conventions follow the analysis: the section depth runs along local
//! 2 and the width along local 3; positive M3 puts the +2 face (top of a
//! beam) in compression, so +M3 needs bottom steel and −M3 top steel.
//!
//! The equations are implemented from the published design formulas in
//! the code's SI form; comments cite the clause or table.
//!
//! Every check can produce a calculation trace ([`crate::common::trace::CheckTrace`]):
//! [`ConcreteDesign::trace`] holds the trace of the governing point and
//! [`trace_frame_at`] builds one for any station, source and envelope side.
//! The design functions record their steps while computing, so the trace
//! shows exactly the numbers the design used.
//!
//! * T- and L-beams ([`crate::concrete::flange`]): a Tee section, the slab
//!   areas along the beam or a given flange; effective width by Table 6.3.2.1
//!   with the clear span, flange-and-web design and strain-compatibility
//!   check with the flange in compression, the web with the flange in
//!   tension (As,min with bw, min(bf, 2·bw) for statically determinate beams,
//!   distribution width of 24.3.4); shear and torsion use the web.
//! * Sway columns ([`sway`]): optional moment magnification 6.6.4.6 with δs
//!   from Q or ΣPc of the storey, or δs = 1 after a P-Delta analysis, the
//!   check along the length (6.6.4.6.4) and the 1.4 limit of 6.2.5.3.
//!
//! Not covered: other shapes (reported as not supported), minor-axis
//! bending and V3 in beams (noted), beam–column axial-flexure interaction in
//! beams (noted when Pu > 0.10·f'c·Ag), the size-effect Vc expressions of
//! Table 22.5.5.1 (b), (c), torsion reinforcement in columns (only the
//! threshold is checked), detailing (bar spacing, development, splices),
//! seismic provisions (chapter 18), deflections and crack control.

/// Clause reference of ACI 318-19 for calculation traces.
macro_rules! aci {
    ($clause:literal) => {
        concat!("ACI 318-19 ", $clause)
    };
}

use crate::common::dispatch::ConcreteResults;
use crate::common::edition::CodeEdition;
use crate::common::registry::{ConcreteEngine, Engine, Registration};

/// The edition this module implements.
pub const EDITION: CodeEdition = CodeEdition::ACI_318_19;

/// Registration of ACI 318-19 in [`crate::common::registry`].
pub const REGISTRATION: Registration = Registration {
    edition: EDITION,
    title: "ACI 318-19 Building Code Requirements for Structural Concrete",
    engine: Engine::Concrete(ConcreteEngine {
        design_model: |m, r, c, s, t| ConcreteResults::Aci318_19(check::design_model_with(m, r, c, s, t)),
        design_frame: |m, f, r, c, s, t| ConcreteResults::Aci318_19(crate::common::member_sets::design_concrete_frames_aci(m, &[f], r, c, s, t)),
        trace_at: |m, f, r, src, side, k, s| crate::common::member_sets::trace_aci_concrete_at(m, f, r, src, side, k, s),
    }),
};

pub mod beam;
pub mod check;
pub mod column;
pub mod params;
pub mod sway;
pub mod trace;

pub use beam::{
    FlexuralCapacity, FlexureCheck, FlexureDesign, ShearCheck, ShearDesign, TorsionDesign,
    check_flexure, design_flexure, design_shear, design_torsion_rect, rect_flexural_strength,
    torsion_threshold,
};
pub use check::{
    BeamDesign, BeamStation, ColumnDesign, ConcreteDesign, ConcreteGoverning, ConcreteMemberKind,
    Governed, design_frame, design_model, resolve_kind,
};
pub use column::{
    AxisInput, Magnification, SwayTerms, cm_factor, critical_load, end_moment_ratio, magnifier, magnify_sway,
    magnify_nonsway, nonsway_limit,
};
pub use trace::trace_frame_at;
pub use params::{
    BeamBars, BeamMode, ColumnLayout, ColumnMode, ConcreteDesignParams, ConcreteDesignSettings,
    ConcreteMaterial, ConcreteMemberType, Confinement, FlangeInput, NominalCover, RebarStrength, SecondOrderMethod,
    SwayMagnification, beta1, phi_from_strain,
};
