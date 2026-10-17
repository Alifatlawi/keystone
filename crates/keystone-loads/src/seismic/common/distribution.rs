//! Distribution of a base shear over the storeys and accidental torsion,
//! shared by the codes: Fx = V·wx·sx / Σ wi·si, where the shape sx is hx^k
//! (ASCE 7-22 12.8.3), zx (EN 1998-1 4.11) or the fundamental mode
//! displacement (EN 1998-1 4.10).

use serde::Serialize;

/// Force on one storey in one direction.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoreyForce {
    /// Index into [`super::Storeys::storeys`].
    pub storey: usize,
    pub name: String,
    /// Seismic weight wx (N).
    pub weight: f64,
    /// Height above the base hx (m).
    pub height: f64,
    /// Distribution weight wx·sx (N·m^k for ASCE, N·m for EN).
    pub product: f64,
    /// Vertical distribution factor Cvx = wx·sx / Σ wi·si.
    pub factor: f64,
    /// Lateral force Fx (N).
    pub force: f64,
    /// Storey shear Vx = Σ Fi of the storeys at and above (N).
    pub shear: f64,
    /// Overturning moment at the storey's level from the forces above it (N·m).
    pub overturning: f64,
    /// Plan dimension perpendicular to the forces L (m).
    pub dimension: f64,
    /// Accidental eccentricity e = ratio·L (m).
    pub eccentricity: f64,
    /// Accidental torsional moment Mt = Ax·Fx·e (N·m), applied with both signs.
    pub torsion: f64,
    /// Amplification Ax of the accidental torsion (ASCE 7-22 12.8.4.3), 1 otherwise.
    pub amplification: f64,
    /// Moment about Z applied with the lateral force (N·m): user storey
    /// moments and the offset of a given point from the centre of mass; 0
    /// for the code generators.
    pub moment: f64,
}

/// Distributes `base_shear` over storeys with weights `w` and shape values
/// `s` (both bottom-up). Returns (factor, force) per storey; a zero or
/// negative total of w·s gives zero forces.
pub fn distribute(w: &[f64], s: &[f64], base_shear: f64) -> Vec<(f64, f64)> {
    let products: Vec<f64> = w.iter().zip(s).map(|(w, s)| w * s).collect();
    let total: f64 = products.iter().sum();
    products
        .iter()
        .map(|p| if total > 0.0 { let c = p / total; (c, c * base_shear) } else { (0.0, 0.0) })
        .collect()
}

/// Storey shears and overturning moments from the forces (bottom-up),
/// heights above the base.
pub fn shears_and_moments(forces: &[f64], heights: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let n = forces.len();
    let mut shear = vec![0.0; n];
    let mut otm = vec![0.0; n];
    for x in 0..n {
        shear[x] = forces[x..].iter().sum();
        // Moment about the level of storey x of the forces above it, plus at the base for x = 0 below.
        otm[x] = forces[x..].iter().zip(&heights[x..]).map(|(f, h)| f * (h - heights[x])).sum();
    }
    (shear, otm)
}

/// Overturning moment at the base: Σ Fi·hi.
pub fn base_overturning(forces: &[f64], heights: &[f64]) -> f64 {
    forces.iter().zip(heights).map(|(f, h)| f * h).sum()
}

/// ASCE 7-22 12.8.3 exponent k: 1 for T ≤ 0.5 s, 2 for T ≥ 2.5 s, linear between.
pub fn asce_exponent(t: f64) -> f64 {
    if t <= 0.5 {
        1.0
    } else if t >= 2.5 {
        2.0
    } else {
        1.0 + (t - 0.5) / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exponent_interpolates() {
        assert_eq!(asce_exponent(0.3), 1.0);
        assert_eq!(asce_exponent(0.5), 1.0);
        assert!((asce_exponent(1.5) - 1.5).abs() < 1e-12);
        assert!((asce_exponent(1.7) - 1.6).abs() < 1e-12);
        assert_eq!(asce_exponent(2.5), 2.0);
        assert_eq!(asce_exponent(4.0), 2.0);
    }

    #[test]
    fn distribution_sums_to_base_shear() {
        let w = [1000.0, 1200.0, 900.0, 400.0];
        let h: [f64; 4] = [3.0, 6.0, 9.0, 12.0];
        for k in [1.0, 1.37, 2.0] {
            let s: Vec<f64> = h.iter().map(|h| h.powf(k)).collect();
            let d = distribute(&w, &s, 500.0);
            let total: f64 = d.iter().map(|x| x.1).sum();
            assert!((total - 500.0).abs() < 1e-9);
            let cv: f64 = d.iter().map(|x| x.0).sum();
            assert!((cv - 1.0).abs() < 1e-12);
            let forces: Vec<f64> = d.iter().map(|x| x.1).collect();
            let (v, m) = shears_and_moments(&forces, &h);
            assert!((v[0] - 500.0).abs() < 1e-9);
            assert!((v[3] - forces[3]).abs() < 1e-12);
            assert!((m[3]).abs() < 1e-12);
            // Moment at the first level plus V·h1 is the base overturning moment.
            assert!((m[0] + v[0] * h[0] - base_overturning(&forces, &h)).abs() < 1e-9);
        }
        // Uniform mass and k = 1: forces proportional to height.
        let d = distribute(&[1.0, 1.0], &[1.0, 2.0], 3.0);
        assert!((d[0].1 - 1.0).abs() < 1e-12 && (d[1].1 - 2.0).abs() < 1e-12);
    }
}
