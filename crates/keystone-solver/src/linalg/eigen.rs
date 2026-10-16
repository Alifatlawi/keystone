//! Generalised eigenproblem K φ = ω² M φ by subspace iteration (lumped, diagonal M).
//!
//! Each iteration computes X̄ = K⁻¹ M X, M-orthonormalises X̄ (applying the same
//! column operations to K X̄ = M X), and solves the projected standard problem
//! X̄ᵀ K X̄ q = λ q. Dependent vectors are dropped and replaced, so stiffness
//! ratios of many orders of magnitude (axially rigid members, for example) are
//! handled without forming an ill-conditioned projected mass matrix.

use crate::linalg::skyline::Skyline;
use nalgebra::{DMatrix, SymmetricEigen};
use rayon::prelude::*;

pub struct EigenSolution {
    /// Eigenvalues ω², ascending.
    pub eigenvalues: Vec<f64>,
    /// Mass-normalised eigenvectors (φᵀ M φ = 1).
    pub vectors: Vec<Vec<f64>>,
}

const MAX_ITERATIONS: usize = 300;
const TOLERANCE: f64 = 1.0e-10;
/// A vector keeping less than this fraction of its M-norm after orthogonalisation is dependent.
const DEPENDENCE: f64 = 1.0e-9;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % 100_000) as f64 / 100_000.0 - 0.5
    }

    fn vector(&mut self, mass: &[f64]) -> Vec<f64> {
        mass.iter().map(|&m| if m > 0.0 { self.next() } else { 0.0 }).collect()
    }
}

fn m_dot(a: &[f64], b: &[f64], mass: &[f64]) -> f64 {
    a.iter().zip(b).zip(mass).map(|((x, y), m)| x * y * m).sum()
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// `k` must already be factorised. `kdiag` holds the unfactorised diagonal of K.
pub fn subspace_iteration(k: &Skyline, kdiag: &[f64], mass: &[f64], wanted: usize) -> Result<EigenSolution, String> {
    let n = mass.len();
    let mut mass_dofs: Vec<usize> = (0..n).filter(|&i| mass[i] > 0.0).collect();
    let p = wanted.min(mass_dofs.len());
    if p == 0 {
        return Ok(EigenSolution { eigenvalues: Vec::new(), vectors: Vec::new() });
    }
    let q = (2 * p).min(p + 8).min(mass_dofs.len());

    // Starting vectors: the mass diagonal, unit vectors at the most flexible
    // massive DOFs, and pseudo-random vectors.
    mass_dofs.sort_by(|&a, &b| {
        let ra = mass[a] / kdiag[a].max(f64::MIN_POSITIVE);
        let rb = mass[b] / kdiag[b].max(f64::MIN_POSITIVE);
        rb.partial_cmp(&ra).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let mut x: Vec<Vec<f64>> = vec![mass.to_vec()];
    let units = if q >= 3 { q - 2 } else { q - 1 };
    for &d in mass_dofs.iter().take(units) {
        let mut v = vec![0.0; n];
        v[d] = 1.0;
        x.push(v);
    }

    let mut previous: Vec<f64> = Vec::new();
    for _ in 1..=MAX_ITERATIONS {
        while x.len() < q {
            x.push(rng.vector(mass));
        }
        let mut y: Vec<Vec<f64>> = x.iter().map(|v| v.iter().zip(mass).map(|(a, m)| a * m).collect()).collect();
        let mut xbar: Vec<Vec<f64>> = y
            .par_iter()
            .map(|yv| {
                let mut b = yv.clone();
                k.solve(&mut b);
                b
            })
            .collect();

        // Modified Gram–Schmidt in the M inner product; K·xbar = y follows the same operations.
        let mut basis: Vec<Vec<f64>> = Vec::with_capacity(q);
        let mut kbasis: Vec<Vec<f64>> = Vec::with_capacity(q);
        for (mut v, mut kv) in xbar.drain(..).zip(y.drain(..)) {
            let original = m_dot(&v, &v, mass).sqrt();
            if !(original > 0.0) || !original.is_finite() {
                continue;
            }
            for (b, kb) in basis.iter().zip(&kbasis) {
                let c = m_dot(&v, b, mass);
                v.iter_mut().zip(b).for_each(|(vi, bi)| *vi -= c * bi);
                kv.iter_mut().zip(kb).for_each(|(ki, kbi)| *ki -= c * kbi);
            }
            let norm = m_dot(&v, &v, mass).sqrt();
            if norm <= DEPENDENCE * original {
                continue;
            }
            v.iter_mut().for_each(|vi| *vi /= norm);
            kv.iter_mut().for_each(|ki| *ki /= norm);
            basis.push(v);
            kbasis.push(kv);
        }
        let r = basis.len();
        if r < p {
            // Lost too many directions this round; refill with fresh vectors and retry.
            x = basis;
            continue;
        }

        let kr = DMatrix::from_fn(r, r, |i, j| dot(&basis[i], &kbasis[j]));
        let kr = (&kr + kr.transpose()) * 0.5;
        let eig = SymmetricEigen::new(kr);
        let mut order: Vec<usize> = (0..r).collect();
        order.sort_by(|&a, &b| eig.eigenvalues[a].partial_cmp(&eig.eigenvalues[b]).unwrap_or(std::cmp::Ordering::Equal));
        let lambda: Vec<f64> = order.iter().map(|&c| eig.eigenvalues[c]).collect();
        x = order
            .iter()
            .map(|&c| {
                let mut v = vec![0.0; n];
                for (row, b) in basis.iter().enumerate() {
                    let s = eig.eigenvectors[(row, c)];
                    if s != 0.0 {
                        v.iter_mut().zip(b).for_each(|(vi, bi)| *vi += s * bi);
                    }
                }
                v
            })
            .collect();

        let converged = previous.len() >= p
            && (0..p).all(|i| ((lambda[i] - previous[i]) / lambda[i].abs().max(f64::MIN_POSITIVE)).abs() <= TOLERANCE);
        previous = lambda.clone();
        if converged {
            if lambda[0] <= 0.0 {
                return Err("the stiffness matrix is not positive definite".into());
            }
            return Ok(EigenSolution { eigenvalues: lambda[..p].to_vec(), vectors: x[..p].to_vec() });
        }
    }
    Err(format!("subspace iteration did not converge in {MAX_ITERATIONS} iterations"))
}
