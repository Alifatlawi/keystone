//! Generalised eigenproblem K φ = ω² M φ by subspace iteration (lumped, diagonal M).

use crate::skyline::Skyline;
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
    // massive DOFs, and a pseudo-random vector to avoid missing modes.
    mass_dofs.sort_by(|&a, &b| {
        let ra = mass[a] / kdiag[a].max(f64::MIN_POSITIVE);
        let rb = mass[b] / kdiag[b].max(f64::MIN_POSITIVE);
        rb.partial_cmp(&ra).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut x: Vec<Vec<f64>> = Vec::with_capacity(q);
    x.push(mass.to_vec());
    let units = if q >= 3 { q - 2 } else { q - 1 };
    for &d in mass_dofs.iter().take(units) {
        let mut v = vec![0.0; n];
        v[d] = 1.0;
        x.push(v);
    }
    let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
    while x.len() < q {
        let v = (0..n)
            .map(|i| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                if mass[i] > 0.0 { (seed % 10_000) as f64 / 10_000.0 - 0.5 } else { 0.0 }
            })
            .collect();
        x.push(v);
    }

    let mut previous = vec![f64::INFINITY; q];
    for iteration in 1..=MAX_ITERATIONS {
        let y: Vec<Vec<f64>> = x.iter().map(|v| v.iter().zip(mass).map(|(a, m)| a * m).collect()).collect();
        let xbar: Vec<Vec<f64>> = y
            .par_iter()
            .map(|yv| {
                let mut b = yv.clone();
                k.solve(&mut b);
                b
            })
            .collect();
        let kr = DMatrix::from_fn(q, q, |i, j| dot(&xbar[i], &y[j]));
        let kr = (&kr + kr.transpose()) * 0.5;
        let mr = DMatrix::from_fn(q, q, |i, j| xbar[i].iter().zip(&xbar[j]).zip(mass).map(|((a, b), m)| a * b * m).sum());
        let (lambda, qmat) = reduced_eigen(kr, mr)?;
        x = (0..q)
            .map(|c| {
                let mut v = vec![0.0; n];
                for (r, xb) in xbar.iter().enumerate() {
                    let s = qmat[(r, c)];
                    if s != 0.0 {
                        for (vi, xi) in v.iter_mut().zip(xb) {
                            *vi += s * xi;
                        }
                    }
                }
                v
            })
            .collect();
        let converged = (0..p).all(|i| ((lambda[i] - previous[i]) / lambda[i]).abs() <= TOLERANCE);
        previous = lambda.clone();
        if converged || iteration == MAX_ITERATIONS {
            if !converged {
                return Err(format!("subspace iteration did not converge in {MAX_ITERATIONS} iterations"));
            }
            return Ok(EigenSolution { eigenvalues: lambda[..p].to_vec(), vectors: x[..p].to_vec() });
        }
    }
    unreachable!()
}

/// Solves Kr q = λ Mr q for the projected matrices; returns ascending λ and
/// Mr-normalised eigenvectors as columns.
fn reduced_eigen(kr: DMatrix<f64>, mr: DMatrix<f64>) -> Result<(Vec<f64>, DMatrix<f64>), String> {
    let q = kr.nrows();
    let chol = kr.cholesky().ok_or("projected stiffness is not positive definite")?;
    let l = chol.l();
    // C = L⁻¹ Mr L⁻ᵀ, whose eigenvalues are μ = 1/λ.
    let linv_mr = l.solve_lower_triangular(&mr).ok_or("triangular solve failed")?;
    let c = l.solve_lower_triangular(&linv_mr.transpose()).ok_or("triangular solve failed")?;
    let c = (&c + c.transpose()) * 0.5;
    let eig = SymmetricEigen::new(c);
    let mut order: Vec<usize> = (0..q).collect();
    order.sort_by(|&a, &b| eig.eigenvalues[b].partial_cmp(&eig.eigenvalues[a]).unwrap_or(std::cmp::Ordering::Equal));
    let lt = l.transpose();
    let mut lambda = Vec::with_capacity(q);
    let mut vecs = DMatrix::zeros(q, q);
    for (col, &k) in order.iter().enumerate() {
        let mu = eig.eigenvalues[k];
        let y = eig.eigenvectors.column(k).into_owned();
        let v = lt.solve_upper_triangular(&y).ok_or("triangular solve failed")?;
        if mu > 1.0e-300 {
            lambda.push(1.0 / mu);
            vecs.set_column(col, &(v / mu.sqrt()));
        } else {
            lambda.push(f64::INFINITY);
        }
    }
    Ok((lambda, vecs))
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
