//! Model files and result tables.
//!
//! A `.ksm` file is JSON: `{"format": "keystone-model", "version": 1, "model": {...}}`
//! with every value in SI units, plus an optional `"design": {...}` section with
//! the design settings ([`keystone_design::DesignSettings`]). Files without it
//! load with default design settings; it is written only when the settings
//! differ from the defaults.
//!
//! # How to change the file format
//!
//! 1. Prefer additive changes: a new field gets `#[serde(default)]` so old files
//!    still load and the writer output for unchanged models stays identical.
//! 2. If the change is not backwards compatible, bump [`VERSION`]
//!    (`format/version.rs`); otherwise keep it.
//! 3. Add a migration step in `format/migrations/` (see its docs) when old
//!    files need rewriting rather than just defaulting.
//! 4. Add a new fixture `tests/fixtures/format_vN.ksm` and a test that loads it.
//! 5. Never edit or re-bless existing fixtures: they are the proof that old
//!    files still open.

pub mod export;
pub mod format;
pub mod import;
pub mod tables;

pub use format::ksm::*;
pub use format::version::{EXTENSION, FORMAT, VERSION};

// restructure compat: old module paths.
pub use crate::import::sections_csv as section_import;
pub use crate::tables::design as design_tables;
