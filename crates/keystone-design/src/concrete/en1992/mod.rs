//! Reinforced-concrete frame design to EN 1992-1-1 (Eurocode 2), SI units
//! (N, m, Pa), mirroring the ACI 318-19 design of [`crate::concrete`] so the
//! app can switch codes: the same member parameters
//! ([`ConcreteDesignParams`](crate::concrete::aci318::ConcreteDesignParams)), the
//! same governing-point and trace structure, and the model-wide Nationally
//! Determined Parameters in [`Ec2Ndp`] (recommended values by default).
//!
//! * Materials (3.1, 3.2): fcd = αcc·fck/γc, fyd = fyk/γs, Table 3.1 strains,
//!   the parabola-rectangle diagram (3.1.7(1)) for columns and the
//!   rectangular block λ, η (3.1.7(3), including fck > 50 MPa) for beams.
//! * Beams (rectangular): bending, singly or doubly reinforced with the
//!   neutral-axis limit xu/d ≤ 0.45 (≤ C50/60) or 0.35 (5.6.3(2)); As,min and
//!   As,max (9.2.1.1); shear (6.2.2 VRd,c with the axial stress, 6.2.3 VRd,s and
//!   VRd,max with the variable strut angle 1 ≤ cot θ ≤ 2.5, ρw,min of 9.2.2(5),
//!   the spacing limit 9.2.2(6) and ΔFtd of 6.2.3(7)); torsion of the solid
//!   section as a thin-walled one (6.3.2: the 6.31 threshold, TRd,max and the
//!   6.29 interaction, which may lower cot θ for shear too, Ast/s and ΣAsl).
//!   Check mode ([`BeamMode::Check`](crate::concrete::aci318::BeamMode)) gives MEd/MRd
//!   by strain compatibility, VEd/VRd with the provided links and, with
//!   torsion, the link demand on the outer leg.
//! * Columns (rectangular, circular): biaxial N–M2–M3 resistance by strain
//!   compatibility ([`section`], the pivots of Figure 6.1) with the radial
//!   capacity ratio of [`crate::concrete::section`]; slenderness λlim
//!   (5.8.3.1); geometric imperfection ei = θi·l0/2 (5.2(7)) in one direction
//!   at a time (5.8.9(2), both directions are checked); minimum eccentricity
//!   e0 = max(h/30, 20 mm) (6.1(4)) with the imperfection; second-order
//!   moments by the nominal-curvature method (5.8.8) with Kr and Kφ, chosen
//!   over the nominal-stiffness method because it needs no iteration on EI
//!   and is the method most often used in hand calculations; As,min and
//!   As,max of 9.5.2; design mode (smallest As in [As,min, As,max]) and check
//!   mode; shear with the axial force and the torsion threshold.
//! * The nominal-stiffness method (5.8.7) as an alternative per member
//!   ([`SecondOrderMethod`](params::SecondOrderMethod)); nominal curvature
//!   stays the default.
//! * Torsion reinforcement of columns (6.3.2) where 6.31 is exceeded: links
//!   Ast/s, ΣAsl taken from the column bars (the rest carries N–M) and the
//!   6.29 crushing interaction.
//! * T- and L-beams ([`crate::concrete::flange`]): beff by 5.3.2.1 with l0
//!   between the points of zero moment of each region, T design with the
//!   xu/d limit, bt of 9.2.1.1(1); shear and torsion use the web.
//!
//! Not covered: other shapes (not supported), minor-axis bending and V3 of
//! beams (noted), axial force in beams (noted above 0.08·fck·Ac),
//! redistribution (δ = 1), prestress (αcw = 1), lightweight concrete
//! (chapter 11), inclined links, shear between web and flanges (6.2.4), the
//! simplified biaxial criteria of 5.8.9(3)–(4) (the full biaxial surface is
//! used instead), the simplified Kc of (5.26), sway frames beyond the
//! isolated-member treatment (l0 must be the sway effective length),
//! detailing (bar spacing, anchorage, laps), serviceability (chapter 7) and
//! the seismic rules of EN 1998.
//!
//! Assumptions not fixed by the code: shear of circular columns uses
//! bw = √π/2·D (the square of equal area) and d = 0.8·D; αm = 1 (isolated
//! member) in θi; the curvature factor c = 10 (5.8.8.2(4)); tef of torsion is
//! limited to 0.45 of the smaller side.

/// Clause reference of EN 1992-1-1 for calculation traces.
macro_rules! ec2 {
    ($clause:literal) => {
        concat!("EN 1992-1-1 ", $clause)
    };
}

use crate::common::dispatch::ConcreteResults;
use crate::common::edition::CodeEdition;
use crate::common::registry::{ConcreteEngine, Engine, Registration};

/// The edition this module implements (first-generation Eurocode 2).
pub const EDITION: CodeEdition = CodeEdition::EN_1992_1_1_2004;

/// Registration of EN 1992-1-1:2004 in [`crate::common::registry`].
pub const REGISTRATION: Registration = Registration {
    edition: EDITION,
    title: "EN 1992-1-1:2004 Eurocode 2: Design of concrete structures, Part 1-1: General rules and rules for buildings",
    engine: Engine::Concrete(ConcreteEngine {
        design_model: |m, r, c, s, t| ConcreteResults::En1992_1_1(check::design_model_with(m, r, c, s, t)),
        design_frame: |m, f, r, c, s, t| ConcreteResults::En1992_1_1(crate::common::member_sets::design_concrete_frames_ec2(m, &[f], r, c, s, t)),
        trace_at: |m, f, r, src, side, k, s| crate::common::member_sets::trace_ec2_concrete_at(m, f, r, src, side, k, s),
    }),
};

pub mod beam;
pub mod check;
pub mod column;
pub mod params;
pub mod section;
pub mod trace;

pub use beam::{
    Ec2FlexureCheck, Ec2FlexureDesign, Ec2ShearCheck, Ec2ShearDesign, Ec2TorsionDesign, check_flexure, design_flexure,
    design_shear, design_torsion, rect_moment_resistance,
};
pub use check::{Ec2BeamDesign, Ec2BeamStation, Ec2ColumnDesign, Ec2Design, design_frame, design_model};
pub use column::{Ec2AxisInput, Ec2Slenderness, NominalStiffness, nominal_curvature, nominal_stiffness};
pub use params::{Ec2Material, Ec2Ndp};
pub use trace::trace_frame_at;
