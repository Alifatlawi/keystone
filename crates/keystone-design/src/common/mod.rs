//! Parts of member design shared by every material and code: calculation
//! traces, check status, design settings and their code selection, the
//! dispatch to the selected code, member result rows, member sets,
//! optimisation and the serviceability checks.

pub mod dispatch;
pub mod member_rows;
pub mod member_sets;
pub mod optimize;
pub mod serviceability;
pub mod settings;
pub mod status;
pub mod trace;
