//! Floor loads to beams: distributing the surface loads of floor load areas
//! ([`keystone_core::LoadArea`]) to the frames along their edges, for floors
//! modelled without shells (SAP2000's "uniform to frame", RFEM's member
//! loads from area loads).
//!
//! **Methods** (for a unit pressure; the loads of each pattern are scaled
//! copies):
//! * *One-way* ([`methods::one_way`]): strips parallel to the span carry
//!   their load half to each end; a side receives `q = p·c/2·|sin α|` (`c`
//!   the strip length, `α` the angle between side and span). Rectangle
//!   spanning `Lx`: `p·Lx/2` on the two supporting beams, nothing on the
//!   beams parallel to the span.
//! * *Two-way* ([`methods::two_way`]): the yield-line envelope. Every point
//!   goes to the nearest side line, i.e. the cell is divided by the angle
//!   bisectors of its corners (45° in a rectangle) and each side gets
//!   `q(s) = p·h(s)` from the height `h` of its region: trapezoids with peak
//!   `p·Lmin/2` on the long sides, triangles on the short ones. Convex cells
//!   only; a concave cell falls back to tributary with a warning.
//! * *Tributary* ([`methods::tributary`]): every point goes to the nearest
//!   point of the nearest frame (Voronoi cells of the frames). Equal to
//!   two-way for a convex cell with a frame along every side; otherwise
//!   sampled on a grid of exactly clipped cells (shape within about a cell,
//!   totals exact).
//!
//! **Frames along the sides** ([`layout`]): a frame carries the part of a
//! side it covers (both its ends on the side's line); a side may be carried
//! by several frames, or partly by none. The line load is cut at the frame
//! ends and written in each frame's own coordinates, so beams split at
//! intermediate joints, member sets and partial beams all get their share.
//!
//! **Sides without a frame** (decision): with one-way and two-way the load
//! that falls on a stretch without a frame goes to the joints at its ends as
//! point loads by the lever rule (the edge spans between them), with a
//! warning naming the stretch and its share. With tributary areas only the
//! frames are sites, so the load goes to the nearest frames (a warning names
//! the area when no side has a frame; all load then goes to the corners).
//!
//! **Generated loads** ([`generate`]) are ordinary frame distributed loads
//! (and joint loads) marked [`keystone_core::GeneratedBy::LoadArea`]; the sum
//! of all of them equals area × pressure for every pattern (tested). They
//! are replaced, never edited, when the load areas are updated: explicitly
//! (Update in the dialog, one undo step) and automatically before an
//! analysis when [`generate::is_stale`] finds that the model's generated
//! loads differ from what the load areas give now (the session records that
//! as its own undo step, "Updated floor loads before analysis").
//!
//! **Openings** ([`openings`]): the part of a load area under openings in
//! its plane is not loaded; each method takes exactly that part's share
//! away from the sides, with a warning naming the openings.
//!
//! **Cells** ([`cells`]): closed regions bounded by frames in a plane are
//! found automatically, around a picked point or for a set of frames.

pub mod cells;
pub mod distribute;
pub mod free;
pub mod generate;
pub mod geometry;
pub mod layout;
pub mod methods;
pub mod openings;

pub use cells::{CellGraph, cell_at, cells_of_frames};
pub use distribute::{AreaDistribution, Receiver, Region, RelPiece, distribute, distribute_field};
pub use generate::{Applied, AreaReport, Generation, PatternTotal, apply, compute, is_stale, update};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_linear;
