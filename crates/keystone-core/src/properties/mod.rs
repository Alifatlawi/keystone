//! Properties assigned to objects: materials, frame sections (tapered too), shell
//! sections (ribbed, waffle and hollow-block slabs too), named support and release (hinge) types, and input presets
//! (thicknesses, cracked-stiffness factors).

pub mod designer;
pub mod hinges;
pub mod named_sets;
pub mod material;
pub mod presets;
pub mod ribbed;
pub mod section;
pub mod shell;
pub mod supports;
pub mod taper;

pub use designer::{DesignPart, DesignedProperties, DesignedSection, MaterialRatios, PartGeometry, Placement, RebarPoint};
pub use named_sets::{AreaModifierSet, FrameModifierSet};
pub use hinges::{ReleasePreset, ReleaseType, release_messages, releases_summary};
pub use material::*;
pub use presets::StiffnessPreset;
pub use ribbed::{OrthoStiffness, RibKind, RibbedSlab, TSection};
pub use section::*;
pub use shell::*;
pub use supports::{DofSupport, SupportPreset, SupportType};
pub use taper::{InertiaVariation, Taper, TaperLayout, TaperSegment, TaperVariation};
