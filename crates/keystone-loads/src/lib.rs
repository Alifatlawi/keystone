//! Keystone load generators: code rules that create load patterns, cases and
//! combinations on a [`keystone_core::Model`].
//!
//! * [`combinations`]: load-combination generators, EN 1990 and ASCE 7, on a
//!   shared engine;
//! * [`notional`]: notional load patterns for the AISC 360-16 direct analysis
//!   method.
//!
//! Seismic, wind and snow loads by code will follow the same layout
//! (`<kind>/<code>/`, see `docs/architecture.md` section 5).

pub mod combinations;
pub mod notional;

// restructure compat: `keystone_core::combo_gen` became
// `keystone_loads::combinations`; remove after the app imports are updated.
pub use combinations as combo_gen;
