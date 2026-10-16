//! Load-combination generators (the combination wizard).
//!
//! The settings the wizard saves with the model are
//! [`keystone_core::loads::combination_settings::CombinationSettings`];
//! [`regenerate`] reproduces the combinations from them.
//!
//! The generators turn a list of [`Action`]s (load cases tagged with an action
//! category) into ordinary [`Combination`]s following the EN 1990 design
//! situations (persistent/transient by 6.10 or 6.10a/b, accidental, seismic,
//! SLS characteristic/frequent/quasi-permanent) or the ASCE 7 strength (LRFD)
//! and allowable-stress (ASD) basic combinations.
//!
//! Partial factors and combination factors are inputs (the "nationally
//! determined parameters"), with the recommended values as defaults.
//!
//! Conventions:
//! * all `Permanent` and `Prestress` actions act together;
//! * every imposed / snow / other action is an independent variable action;
//! * the actions of one category among Wind, Temperature, Seismic and
//!   Accidental are alternatives (never simultaneous), each in both signs when
//!   [`Action::both_signs`] is set;
//! * named action groups override this: their cases act together as one
//!   action, or are alternatives of one action ([`ActionRelation`]);
//! * separate seismic cases of X and Y are alternatives, or combined by the
//!   100 % + 30 % rule or SRSS ([`SeismicDirections`]);
//! * by default every accompanying variable action is present in a combination
//!   (the usual practice); `all_subsets` enumerates every subset instead.

mod asce7;
mod common;
mod en1990;
mod model;
mod imperfection;

pub use asce7::*;
pub use common::*;
pub use en1990::*;
pub use model::*;

#[cfg(test)]
mod tests;
