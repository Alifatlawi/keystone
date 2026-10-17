//! Plate part: Reissner-Mindlin with MITC4 assumed shear strains.

use super::*;

impl ShellElement {
    pub(super) fn bending_b(dx: &[f64; 4], dy: &[f64; 4]) -> SMatrix<f64, 3, 12> {
        let mut b = SMatrix::<f64, 3, 12>::zeros();
        for k in 0..4 {
            b[(0, 3 * k + 2)] = dx[k];
            b[(1, 3 * k + 1)] = -dy[k];
            b[(2, 3 * k + 2)] = dy[k];
            b[(2, 3 * k + 1)] = -dx[k];
        }
        b
    }

    /// Covariant transverse shear strain rows γξ (along = true) or γη at a natural point.
    pub(super) fn covariant_row(&self, xi: f64, eta: f64, along_xi: bool) -> SMatrix<f64, 1, 12> {
        let (n, dxi, deta) = shape(xi, eta);
        let d = if along_xi { dxi } else { deta };
        let (mut xd, mut yd) = (0.0, 0.0);
        for k in 0..4 {
            xd += d[k] * self.xy[k][0];
            yd += d[k] * self.xy[k][1];
        }
        let mut row = SMatrix::<f64, 1, 12>::zeros();
        for k in 0..4 {
            row[3 * k] = d[k];
            row[3 * k + 2] = n[k] * xd;
            row[3 * k + 1] = -n[k] * yd;
        }
        row
    }

    /// MITC4 transverse shear strain matrix [γxz; γyz].
    pub(super) fn shear_b(&self, xi: f64, eta: f64) -> SMatrix<f64, 2, 12> {
        let gx = self.covariant_row(0.0, 1.0, true) * (0.5 * (1.0 + eta)) + self.covariant_row(0.0, -1.0, true) * (0.5 * (1.0 - eta));
        let ge = self.covariant_row(1.0, 0.0, false) * (0.5 * (1.0 + xi)) + self.covariant_row(-1.0, 0.0, false) * (0.5 * (1.0 - xi));
        let (jinv, _) = self.jacobian(xi, eta);
        let mut b = SMatrix::<f64, 2, 12>::zeros();
        b.set_row(0, &(gx * jinv[(0, 0)] + ge * jinv[(0, 1)]));
        b.set_row(1, &(gx * jinv[(1, 0)] + ge * jinv[(1, 1)]));
        b
    }

    pub(super) fn plate(&self) -> SMatrix<f64, 12, 12> {
        let mut k = SMatrix::<f64, 12, 12>::zeros();
        for &(xi, eta) in &GAUSS_POINTS {
            let (_, dx, dy, det) = self.cartesian(xi, eta);
            let bb = Self::bending_b(&dx, &dy);
            let bs = self.shear_b(xi, eta);
            if let Some(d) = &self.ds_matrix {
                k += bb.transpose() * self.db * bb * det + bs.transpose() * d * bs * det;
                continue;
            }
            match self.ds_scale {
                None => k += bb.transpose() * self.db * bb * det + bs.transpose() * bs * (self.ds * det),
                Some(s) => {
                    let d = nalgebra::Matrix2::new(s[0], 0.0, 0.0, s[1]);
                    k += bb.transpose() * self.db * bb * det + bs.transpose() * d * bs * (self.ds * det)
                }
            }
        }
        k
    }
}
