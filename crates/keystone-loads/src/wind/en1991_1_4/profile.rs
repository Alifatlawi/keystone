//! EN 1991-1-4 Section 4: basic velocity, mean wind, turbulence and the peak
//! velocity pressure, and the reference heights of walls (Figure 7.4).
//!
//! In short (paraphrased): vb = cdir·cseason·vb,0 (4.1); the roughness factor
//! cr(z) = kr·ln(z/z0) for zmin ≤ z ≤ zmax, cr(zmin) below (4.4), with
//! kr = 0.19·(z0/z0,II)^0.07 (4.5); the mean wind vm(z) = cr(z)·co(z)·vb (4.3);
//! the turbulence intensity Iv(z) = kI/(co(z)·ln(z/z0)), Iv(zmin) below
//! zmin (4.7); the peak velocity pressure qp(z) = (1 + 7·Iv(z))·½·ρ·vm²(z)
//! (4.8).

use super::tables;
use keystone_core::wind::En1991Wind;

/// Basic wind velocity vb = cdir·cseason·vb,0 (4.1), m/s.
pub fn basic_velocity(p: &En1991Wind) -> f64 {
    p.cdir * p.cseason * p.vb0
}

/// Terrain factor kr = 0.19·(z0/0.05)^0.07 (4.5).
pub fn terrain_factor(z0: f64) -> f64 {
    0.19 * (z0 / tables::Z0_II).powf(0.07)
}

/// The profile values at one height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Profile {
    /// Height used (max(z, zmin)), m.
    pub z: f64,
    pub cr: f64,
    /// Mean wind velocity (m/s).
    pub vm: f64,
    pub iv: f64,
    /// Peak velocity pressure (Pa).
    pub qp: f64,
}

/// cr, vm, Iv and qp at height z (m) above ground.
pub fn profile(p: &En1991Wind, z: f64) -> Profile {
    let (z0, zmin) = tables::terrain(p.terrain);
    let kr = terrain_factor(z0);
    let zz = z.max(zmin);
    let ln = (zz / z0).ln();
    let cr = kr * ln;
    let vm = cr * p.co * basic_velocity(p);
    let iv = p.ki / (p.co * ln);
    let qp = (1.0 + 7.0 * iv) * 0.5 * p.rho * vm * vm;
    Profile { z: zz, cr, vm, iv, qp }
}

/// The three cases of Figure 7.4 for the windward wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeightCase {
    /// h ≤ b: one part, ze = h.
    Low,
    /// b < h ≤ 2b: lower part up to b with ze = b, upper part with ze = h.
    Medium,
    /// h > 2b: lower part ze = b, upper part (h − b … h) ze = h, strips between
    /// with ze at the top of each strip.
    Tall,
}

pub fn height_case(h: f64, b: f64) -> HeightCase {
    if h <= b {
        HeightCase::Low
    } else if h <= 2.0 * b {
        HeightCase::Medium
    } else {
        HeightCase::Tall
    }
}

/// Splits the windward wall between heights z1 and z2 into parts with one
/// reference height each (Figure 7.4): (bottom, top, ze). In the middle
/// region of tall buildings the strip is the part of the storey's wall that
/// lies there, with ze at its top (the reference height is always the
/// upper height of a part).
pub fn windward_parts(h: f64, b: f64, z1: f64, z2: f64) -> Vec<(f64, f64, f64)> {
    let regions: Vec<(f64, f64, Option<f64>)> = match height_case(h, b) {
        HeightCase::Low => vec![(f64::NEG_INFINITY, f64::INFINITY, Some(h))],
        HeightCase::Medium => vec![(f64::NEG_INFINITY, b, Some(b)), (b, f64::INFINITY, Some(h))],
        HeightCase::Tall => vec![(f64::NEG_INFINITY, b, Some(b)), (b, h - b, None), (h - b, f64::INFINITY, Some(h))],
    };
    let mut out = Vec::new();
    for (lo, hi, ze) in regions {
        let (a, c) = (z1.max(lo), z2.min(hi));
        if c - a > 1e-12 {
            out.push((a, c, ze.unwrap_or(c)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::wind::TerrainCategory;

    #[test]
    fn terrain_factor_and_profile() {
        // kr of Table 4.1 terrain categories (4.5): 0.156, 0.170, 0.190, 0.215, 0.234.
        let want = [0.156, 0.170, 0.190, 0.215, 0.234];
        for (t, w) in TerrainCategory::ALL.into_iter().zip(want) {
            let kr = terrain_factor(tables::terrain(t).0);
            assert!((kr - w).abs() < 0.0006, "{t:?}: {kr}");
        }
        // Category II, vb = 26 m/s, z = 10 m: cr = 0.19·ln(200) = 1.0067,
        // Iv = 1/ln(200) = 0.1887, qp = (1 + 7·0.1887)·0.5·1.25·(1.0067·26)²
        // = 2.3209 × 428.2 = 993.9 Pa (ce(10) = 2.35 of Figure 4.2).
        let p = En1991Wind { vb0: 26.0, ..Default::default() };
        let pr = profile(&p, 10.0);
        assert!((pr.cr - 0.19 * 200f64.ln()).abs() < 1e-12);
        assert!((pr.iv - 1.0 / 200f64.ln()).abs() < 1e-12);
        let qb = 0.5 * 1.25 * 26.0 * 26.0;
        assert!((pr.qp / qb - 2.35).abs() < 0.01, "ce = {}", pr.qp / qb);
        // Below zmin the values at zmin are used.
        let c4 = En1991Wind { terrain: TerrainCategory::IV, ..p.clone() };
        assert_eq!(profile(&c4, 3.0), profile(&c4, 10.0));
        assert_eq!(profile(&c4, 3.0).z, 10.0);
    }

    #[test]
    fn reference_heights_of_figure_7_4() {
        // h ≤ b: everything at ze = h.
        assert_eq!(windward_parts(10.0, 20.0, 2.0, 5.0), [(2.0, 5.0, 10.0)]);
        // b < h ≤ 2b: split at b.
        assert_eq!(windward_parts(30.0, 20.0, 18.0, 22.0), [(18.0, 20.0, 20.0), (20.0, 22.0, 30.0)]);
        assert_eq!(height_case(30.0, 20.0), HeightCase::Medium);
        // h > 2b: lower b, strips with ze at their top, upper b.
        let h = 50.0;
        let b = 10.0;
        assert_eq!(height_case(h, b), HeightCase::Tall);
        assert_eq!(windward_parts(h, b, 8.0, 12.0), [(8.0, 10.0, 10.0), (10.0, 12.0, 12.0)]);
        assert_eq!(windward_parts(h, b, 20.0, 24.0), [(20.0, 24.0, 24.0)]);
        assert_eq!(windward_parts(h, b, 38.0, 42.0), [(38.0, 40.0, 40.0), (40.0, 42.0, 50.0)]);
    }
}
