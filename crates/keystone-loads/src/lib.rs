//! Keystone load generators: code rules that create load patterns, cases and
//! combinations on a [`keystone_core::Model`].
//!
//! * [`combinations`]: load-combination generators, EN 1990 and ASCE 7, on a
//!   shared engine;
//! * [`notional`]: notional load patterns for the AISC 360-16 direct analysis
//!   method;
//! * [`imperfection`]: equivalent sway imperfection forces of EN 1993-1-1
//!   5.3.2 (φ = φ0·αh·αm), as notional patterns;
//! * [`seismic`]: automatic seismic loads by the equivalent lateral force
//!   methods of ASCE 7-22 (12.8) and EN 1998-1 (4.3.3.2);
//! * [`area_to_frame`]: floor load areas distributed to the beams around
//!   them (one-way, two-way, tributary), with automatic cells;
//! * [`wind`]: automatic wind storey forces on buildings by ASCE 7-22
//!   (Chapters 26–27, directional procedure) and EN 1991-1-4 (7.2.2);
//! * [`trace`]: calculation traces shared by the generators.
//!
//! Snow loads by code will follow the same layout (`<kind>/<code>/`, see
//! `docs/architecture.md` section 5).

pub mod area_to_frame;
pub mod combinations;
pub mod imperfection;
pub mod notional;
pub mod seismic;
pub mod trace;
pub mod wind;
