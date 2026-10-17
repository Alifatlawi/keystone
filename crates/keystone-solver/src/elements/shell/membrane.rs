//! Membrane part: bilinear isoparametric with incompatible bending modes.

use super::*;

impl ShellElement {
    pub(super) fn membrane_b(dx: &[f64; 4], dy: &[f64; 4]) -> SMatrix<f64, 3, 8> {
        let mut b = SMatrix::<f64, 3, 8>::zeros();
        for k in 0..4 {
            b[(0, 2 * k)] = dx[k];
            b[(1, 2 * k + 1)] = dy[k];
            b[(2, 2 * k)] = dy[k];
            b[(2, 2 * k + 1)] = dx[k];
        }
        b
    }

    /// Incompatible-mode strain matrix (Taylor's form: centre Jacobian, scaled by det J0 / det J).
    pub(super) fn incompatible_b(&self, xi: f64, eta: f64, det: f64) -> SMatrix<f64, 3, 4> {
        let (j0inv, det0) = self.jacobian(0.0, 0.0);
        let scale = det0 / det;
        let d = |pxi: f64, peta: f64| {
            (scale * (j0inv[(0, 0)] * pxi + j0inv[(0, 1)] * peta), scale * (j0inv[(1, 0)] * pxi + j0inv[(1, 1)] * peta))
        };
        let (p1x, p1y) = d(-2.0 * xi, 0.0);
        let (p2x, p2y) = d(0.0, -2.0 * eta);
        let mut b = SMatrix::<f64, 3, 4>::zeros();
        b[(0, 0)] = p1x;
        b[(2, 0)] = p1y;
        b[(0, 1)] = p2x;
        b[(2, 1)] = p2y;
        b[(1, 2)] = p1y;
        b[(2, 2)] = p1x;
        b[(1, 3)] = p2y;
        b[(2, 3)] = p2x;
        b
    }

    pub(super) fn thermal_strain(&self, delta_t: f64) -> SVector<f64, 3> {
        SVector::<f64, 3>::new(self.alpha * delta_t, self.alpha * delta_t, 0.0)
    }

    /// Membrane stiffness/fixed-end forces condensed over the incompatible modes,
    /// plus the recovery operators a = -(X u + y).
    pub(super) fn membrane(&self, loads: &ShellLoads) -> (SMatrix<f64, 8, 8>, SVector<f64, 8>, SMatrix<f64, 4, 8>, SVector<f64, 4>) {
        let mut kcc = SMatrix::<f64, 8, 8>::zeros();
        let mut kci = SMatrix::<f64, 8, 4>::zeros();
        let mut kii = SMatrix::<f64, 4, 4>::zeros();
        let mut fc = SVector::<f64, 8>::zeros();
        let mut fi = SVector::<f64, 4>::zeros();
        let thermal = self.thermal_strain(loads.delta_t);
        let varying = loads.has_membrane_strain();
        for &(xi, eta) in &GAUSS_POINTS {
            let (n, dx, dy, det) = self.cartesian(xi, eta);
            // Imposed membrane strain: temperature plus the strain loads.
            let eps = if varying {
                let e = loads.strain_at(&n);
                thermal + SVector::<f64, 3>::new(e[0], e[1], e[2])
            } else {
                thermal
            };
            let bc = Self::membrane_b(&dx, &dy);
            let dbc = self.dm * bc;
            kcc += bc.transpose() * dbc * det;
            fc -= bc.transpose() * (self.dm * eps) * det;
            if !self.is_triangle() {
                let bi = self.incompatible_b(xi, eta, det);
                kci += dbc.transpose() * bi * det;
                kii += bi.transpose() * self.dm * bi * det;
                fi -= bi.transpose() * (self.dm * eps) * det;
            }
        }
        if self.is_triangle() {
            return (kcc, fc, SMatrix::zeros(), SVector::zeros());
        }
        let kii_inv = kii.try_inverse().unwrap_or_else(SMatrix::zeros);
        let x = kii_inv * kci.transpose();
        let y = kii_inv * fi;
        (kcc - kci * x, fc - kci * y, x, y)
    }
}
