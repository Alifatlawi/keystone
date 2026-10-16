//! Keystone structural model.
//!
//! * [`model`]: the [`Model`] and its objects (joints, frames, areas,
//!   diaphragms), grids and analysis options;
//! * [`properties`]: materials, frame sections and shell sections;
//! * [`loads`]: load patterns, applied loads, load cases, combinations,
//!   response spectrum and time functions;
//! * [`groups`]: member sets;
//! * [`edit`]: editing operations (move, replicate, divide, join, merge,
//!   extrude, delete, mesh);
//! * [`check`]: the model check (issues with severity and quick fixes);
//! * [`templates`]: starter models.
//!
//! Load generators that apply a code (combinations, notional loads) are in
//! the `keystone-loads` crate.
//!
//! All quantities are stored in SI units (N, m, s, kg, °C). Display units are a
//! presentation concern handled by [`units::UnitSystem`].

pub mod check;
pub mod edit;
pub mod groups;
pub mod ids;
pub mod loads;
pub mod model;
pub mod properties;
pub mod pvec;
pub mod templates;
pub mod units;

pub use groups::{MemberSet, SetLayout, SetPiece};
pub use ids::*;
pub use loads::spectrum::{SoilClass, SpectrumFunction, SpectrumKind};
pub use loads::time_function::{SeriesLayout, TimeFunction, TimeFunctionKind, parse_time_series};
pub use loads::*;
pub use model::*;
pub use properties::{
    FrameSection, GRAVITY, Material, MaterialKind, PropertyModifiers, SectionProfile,
    SectionProperties, SectionShape, ShellKind, ShellSection,
};
pub use pvec::PVec;
pub use units::{Quantity, UnitSystem};

// restructure compat: the module paths before the restructure; remove after
// the app and other crates import from the new paths.
pub use check as model_check;
pub use edit as edit_ops;
pub use edit::mesh;
pub use groups::member_set;
pub use loads::{spectrum, time_function};
pub use properties::{material, section, shell};
