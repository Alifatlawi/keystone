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
//! * [`snow`]: snow loads on roofs by EN 1991-1-3 (5.2, 5.3) and ASCE 7-22
//!   (Chapter 7), one pattern per load arrangement, on areas, floor load
//!   areas and frames;
//! * [`live_reduction`]: live load reduction factors per member (ASCE 7-22
//!   4.7/4.8, EN 1991-1-1 6.3.1.2) from the tributary floor areas;
//! * [`pattern_live`]: pattern (skip) live loading: the live loads arranged
//!   span by span (EN 1992-1-1 5.1.3, ACI 318-19 6.4) and enveloped;
//! * [`earth`]: earth and water pressure on basement walls and tanks (at
//!   rest by EN 1997-1 9.5.2, active by Rankine or Coulomb, or a given
//!   coefficient; surcharge, groundwater, fluid), one pattern per kind;
//! * [`trace`]: calculation traces shared by the generators.

pub mod area_to_frame;
pub mod combinations;
pub mod earth;
pub mod imperfection;
pub mod live_reduction;
pub mod notional;
pub mod pattern_live;
pub mod seismic;
pub mod snow;
pub mod trace;
pub mod wind;
