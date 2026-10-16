//! Assembly of element matrices into the global matrix (skyline or sparse).

use crate::assembly::dofmap::DofMap;
use crate::linalg::SymmetricMatrix;

/// Adds T_aᵀ k T_b over all DOF combinations into the upper triangle of `k`.
pub(crate) fn assemble(target: &mut SymmetricMatrix, maps: &[DofMap], value: impl Fn(usize, usize) -> f64) {
    for (a, ma) in maps.iter().enumerate() {
        if ma.n == 0 {
            continue;
        }
        for (b, mb) in maps.iter().enumerate() {
            if mb.n == 0 {
                continue;
            }
            let v = value(a, b);
            if v == 0.0 {
                continue;
            }
            for (p, ca) in ma.terms() {
                for (q, cb) in mb.terms() {
                    if p <= q {
                        target.add(p, q, ca * cb * v);
                    }
                }
            }
        }
    }
}
