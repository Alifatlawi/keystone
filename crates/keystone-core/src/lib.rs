//! Keystone structural model.
//!
//! * [`model`]: the [`Model`] and its objects (joints, frames, areas,
//!   diaphragms), grids and analysis options;
//! * [`properties`]: materials, frame sections and shell sections;
//! * [`loads`]: load patterns, applied loads, load cases, combinations,
//!   response spectrum and time functions;
//! * [`groups`]: member sets, groups and rule-based selections;
//! * [`edit`]: editing operations (move, replicate, divide, join, merge,
//!   extrude, delete, mesh);
//! * [`polygon`]: plane polygons (the plane of a polygon of joints, the
//!   exact overlap of two polygons, used by openings);
//! * [`check`]: the model check (issues with severity and quick fixes);
//! * [`message`]: messages to the user (what, which objects, likely cause,
//!   what to do), shared by the analysis, the model check and the CLI;
//! * [`templates`]: starter models.
//!
//! Load generators that apply a code (combinations, notional loads) are in
//! the `keystone-loads` crate.
//!
//! All quantities are stored in SI units (N, m, s, kg, °C). Display units are a
//! presentation concern handled by [`units::UnitSystem`].

pub mod check;
pub mod edit;
pub mod expr;
pub mod polygon;
pub mod groups;
pub mod ids;
pub mod loads;
pub mod message;
pub mod model;
pub mod properties;
pub mod pvec;
pub mod templates;
pub mod units;

pub use groups::{Group, MemberSet, SelectionRule, SetLayout, SetPiece};
pub use ids::*;
pub use loads::spectrum::{Asce7Reduction, Asce7Spectrum, EC8_IMPORTANCE, Ec8Component, Ec8Spectrum, SoilClass, SpectrumFunction, SpectrumKind};
pub use loads::time_function::{RecordUnit, SeriesLayout, TimeFunction, TimeFunctionKind, parse_time_series};
pub use loads::*;
pub use message::{Message, Topic};
pub use model::*;
pub use properties::{
    FrameSection, GRAVITY, Material, MaterialGrade, MaterialKind, PropertyModifiers,
    SectionProfile, SectionProperties, SectionShape, SectionUsage, ShellKind, ShellModifiers, ShellSection,
    RibKind, RibbedSlab, OrthoStiffness,
    ThicknessRange, InertiaVariation, Taper, TaperLayout, TaperSegment, TaperVariation,
    DofSupport, ReleasePreset, ReleaseType, StiffnessPreset, SupportPreset, SupportType, FrameModifierSet, AreaModifierSet,
};
pub use pvec::PVec;
pub use units::{Quantity, UnitSystem};
