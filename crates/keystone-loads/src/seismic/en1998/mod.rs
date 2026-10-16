//! EN 1998-1:2004 seismic loads: the lateral force method of analysis (4.3.3.2).
//!
//! The inputs are [`keystone_core::seismic::En1998Lf`]; the design spectrum
//! is the existing EN 1998-1 spectrum function
//! ([`keystone_core::SpectrumKind::Eurocode8`] with the behaviour factor q).
//! The seismic design situation is combined by the EN 1990 generator
//! (6.4.3.4, expression 6.12b).

pub mod lateral_force;
pub mod tables;
