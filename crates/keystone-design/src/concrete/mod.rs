//! Reinforced-concrete frame design to ACI 318-19 (SI units: N, m, Pa).
//! EN 1992-1-1 is in [`crate::ec2`]; [`dispatch`] runs the code selected in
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
//! Every check can produce a calculation trace ([`crate::trace::CheckTrace`]):
//! [`ConcreteDesign::trace`] holds the trace of the governing point and
//! [`trace_frame_at`] builds one for any station, source and envelope side.
//! The design functions record their steps while computing, so the trace
//! shows exactly the numbers the design used.
//!
//! Not covered: T- and L-beams and other shapes (reported as not
//! supported), minor-axis bending and V3 in beams (noted), beam–column
//! axial-flexure interaction in beams (noted when Pu > 0.10·f'c·Ag), the
//! size-effect Vc expressions of Table 22.5.5.1 (b), (c), torsion
//! reinforcement in columns (only the threshold is checked), sway moment
//! magnification 6.6.4.6 (sway columns must be analysed with P-Delta),
//! detailing (bar spacing, development, splices), seismic provisions
//! (chapter 18), deflections and crack control.

/// Clause reference of ACI 318-19 for calculation traces.
macro_rules! aci {
    ($clause:literal) => {
        concat!("ACI 318-19 ", $clause)
    };
}

pub mod beam;
pub mod check;
pub mod column;
pub mod diagram;
pub mod dispatch;
pub mod interaction;
pub mod params;
pub mod trace;

pub use beam::{
    FlexuralCapacity, FlexureCheck, FlexureDesign, ShearCheck, ShearDesign, TorsionDesign,
    check_flexure, design_flexure, design_shear, design_torsion_rect, rect_flexural_strength,
    torsion_threshold,
};
pub use dispatch::{ConcreteResults, design_concrete_model, design_concrete_frame, trace_concrete_frame_at};
pub use check::{
    BeamDesign, BeamStation, ColumnDesign, ConcreteDesign, ConcreteGoverning, ConcreteMemberKind,
    Governed, design_frame, design_model, resolve_kind,
};
pub use column::{
    AxisInput, Magnification, cm_factor, critical_load, end_moment_ratio, magnifier,
    magnify_nonsway, nonsway_limit,
};
pub use diagram::{ColumnInteraction, DemandPoint, PmCurve, moment_angle, project, ratio_on_curve};
pub use interaction::{
    CapacityRatio, ColumnSection, ColumnShape, InteractionPoint, InteractionSurface, SectionLaw,
};
pub use trace::trace_frame_at;
pub use params::{
    BeamBars, BeamMode, ColumnLayout, ColumnMode, ConcreteDesignParams, ConcreteDesignSettings,
    ConcreteMaterial, ConcreteMemberType, Confinement, beta1, phi_from_strain,
};
