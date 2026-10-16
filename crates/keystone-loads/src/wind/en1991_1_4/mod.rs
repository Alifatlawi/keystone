//! EN 1991-1-4:2005 wind actions on buildings (Sections 4, 5 and 7.2.2).
//!
//! * [`tables`]: terrain categories (Table 4.1), wall pressure coefficients
//!   (Table 7.1) and the lack-of-correlation factor (7.2.2(3));
//! * [`profile`]: basic velocity, roughness, turbulence, peak velocity
//!   pressure and the reference heights of Figure 7.4;
//! * [`structural`]: the structural factor cs·cd by 6.3.1 and Annex B;
//! * [`walls`]: storey forces from the windward and leeward wall pressures.

pub mod profile;
pub mod roof;
pub mod structural;
pub mod tables;
pub mod walls;
