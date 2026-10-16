//! ASCE 7-22 wind loads on the main wind force resisting system of
//! buildings, directional procedure (Chapters 26 and 27, Part 1).
//!
//! * [`tables`]: Kz, Ke, Cp, GCpi and the exposure constants;
//! * [`gust`]: the gust-effect factor of flexible buildings (26.11.5);
//! * [`mwfrs`]: velocity pressures, wall pressures and storey forces;
//! * [`envelope`]: the envelope procedure of Chapter 28 for low-rise buildings.

pub mod envelope;
pub mod gust;
pub mod mwfrs;
pub mod roof;
pub mod tables;
