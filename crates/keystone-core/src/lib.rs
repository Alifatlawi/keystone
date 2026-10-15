//! Keystone structural model.
//!
//! All quantities are stored in SI units (N, m, s, kg, °C). Display units are a
//! presentation concern handled by [`units::UnitSystem`].

pub mod edit_ops;
pub mod ids;
pub mod loads;
pub mod material;
pub mod model;
pub mod mesh;
pub mod section;
pub mod shell;
pub mod spectrum;
pub mod templates;
pub mod units;

pub use ids::*;
pub use loads::*;
pub use material::{GRAVITY, Material, MaterialKind};
pub use model::*;
pub use section::{FrameSection, PropertyModifiers, SectionProfile, SectionProperties, SectionShape};
pub use shell::{Area, AreaLoad, AreaLoadKind, Diaphragm, ShellKind, ShellSection};
pub use spectrum::{SoilClass, SpectrumFunction, SpectrumKind};
pub use units::{Quantity, UnitSystem};
