//! Result and design tables in display units.

pub mod design;
pub mod results;

// restructure compat: `keystone_io::tables::X` used to be the results tables.
pub use results::*;
