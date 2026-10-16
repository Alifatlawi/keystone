//! Legacy version-1 files.
//!
//! Files written before analysis-time frame options (and other later
//! additions) existed are still `version: 1`. They need no rewriting: every
//! field added since is `#[serde(default)]` in keystone-core, so loading fills
//! in the defaults, and saving writes them out. This is the migration for
//! those files, implemented by defaulting; it is exercised by
//! `tests/fixtures/format_v1_legacy.ksm` (`legacy_files_still_load`).
//!
//! Version 1 files never change on load beyond the defaulted fields, so there
//! is no code here. A migration that must transform data would put it here.
