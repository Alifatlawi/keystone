//! Keystone structural model.
//!
//! All quantities are stored in SI units (N, m, s, kg, °C). Display units are a
//! presentation concern handled by [`units::UnitSystem`].

pub mod combo_gen;
pub mod edit_ops;
pub mod ids;
pub mod loads;
pub mod material;
pub mod member_set;
pub mod model;
pub mod mesh;
pub mod model_check;
pub mod notional;
pub mod pvec;
pub mod section;
pub mod shell;
pub mod spectrum;
pub mod templates;
pub mod time_function;
pub mod units;

pub use ids::*;
pub use loads::*;
pub use material::{GRAVITY, Material, MaterialKind};
pub use member_set::{MemberSet, SetLayout, SetPiece};
pub use model::*;
pub use pvec::PVec;
pub use section::{FrameSection, PropertyModifiers, SectionProfile, SectionProperties, SectionShape};
pub use shell::{Area, AreaLoad, AreaLoadKind, Diaphragm, ShellKind, ShellSection};
pub use spectrum::{SoilClass, SpectrumFunction, SpectrumKind};
pub use time_function::{SeriesLayout, TimeFunction, TimeFunctionKind, parse_time_series};
pub use units::{Quantity, UnitSystem};
