//! Wall-clock timing per stage and the process's peak resident memory.
//!
//! The types live in `keystone_session::profile`, shared with the desktop
//! app's performance report; they are re-exported here so the suite keeps
//! its paths.

pub use keystone_session::profile::{Stage, Timings, mb, peak_rss_bytes};
