//! ASCE 7-22 seismic loads: the equivalent lateral force procedure (12.8).
//!
//! The inputs are [`keystone_core::seismic::Asce7Elf`]; [`elf::compute`]
//! gives the base shear and storey forces with their trace, and [`tables`]
//! holds the coefficients. The seismic load effect E = ρ·QE ± 0.2·SDS·D
//! (12.4.2) is formed by the ASCE 7 combination generator
//! ([`crate::combinations::generate_asce7`]) with SDS, ρ and Ω0 taken from
//! the definition ([`crate::seismic::combination_hint`]).

pub mod elf;
pub mod tables;
