//! Keystone built-in libraries: steel section tables and material grades,
//! with the loaders that turn them into [`keystone_core`] sections and materials.
//!
//! - [`sections::format`]: the plain-text table format (`data/sections/…`
//!   and the user's section library folder), parser and writer.
//! - [`sections::aisc`]: conversion of an AISC Shapes Database CSV export
//!   (which Keystone does not ship) into that format.
//! - [`sections::library`]: built-in plus user tables, search and filters.
//! - [`sections::compare`]: Keystone's computed properties against the
//!   tabulated ones, with the tolerance expected per family.
//!
//! Which tables may be built in is decided by their licence: see
//! `data/SOURCES.md`.
//!
//! - [`materials`]: the material library (concrete classes, reinforcing
//!   steel and structural steel grades by standard, `data/materials/`).

pub mod materials;
pub mod sections;

pub use sections::library::{EntryRef, Library, Query, Suggestion, user_library_dir};
pub use sections::{
    MassUnit, Origin, PropertySource, SectionEntry, SectionTable, ShapeKind, TableMeta, Tabulated,
};
