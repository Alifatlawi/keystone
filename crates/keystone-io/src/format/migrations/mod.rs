//! Migrations for older `.ksm` files.
//!
//! Rule for adding a migration: when a format change cannot be handled by a
//! `#[serde(default)]` field alone, bump `VERSION`, add `vN_<name>.rs` here
//! with a function that upgrades the parsed JSON of version N-1 to N, and call
//! it from the reader in order (oldest first). Document what changed, add a
//! fixture for the old version, and never edit existing fixtures.

pub mod v1_legacy;
