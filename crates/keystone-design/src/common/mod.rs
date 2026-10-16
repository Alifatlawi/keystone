//! Parts of member design shared by every material and code: design-code
//! editions and their registry, nationally determined parameters as data,
//! the project's code profile, calculation traces, check status, design
//! settings and their code selection, the dispatch to the selected code,
//! member result rows, member sets, optimisation, the serviceability
//! checks, progress and cancellation of design runs and envelope design.

pub mod dispatch;
pub mod edition;
pub mod envelope;
pub mod member_rows;
pub mod member_sets;
pub mod ndp;
pub mod optimize;
pub mod profile;
pub mod progress;
pub mod registry;
pub mod serviceability;
pub mod settings;
pub mod status;
pub mod trace;
