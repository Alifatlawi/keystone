//! Four-node flat shell element (three-node triangles as collapsed quadrilaterals).
//!
//! * Membrane: bilinear isoparametric with Wilson's incompatible bending modes
//!   (Taylor's constant-Jacobian form, which passes the patch test), condensed
//!   at element level. Triangles use the plain bilinear field.
//! * Plate: Reissner–Mindlin with MITC4 assumed transverse shear strains, valid
//!   for thin and thick plates without shear locking.
//! * Drilling rotation: a small fictitious stiffness keeps the rotation normal to
//!   the shell from being singular.
//!
//! Local DOFs per node: [u, v, w, θx, θy, θz] in the element axes; local 3 is the
//! normal. Stress resultants per unit length are
//! [F11, F22, F12, M11, M22, M12, V13, V23]; positive M11 puts the +3 face in tension.

use nalgebra::{DMatrix, DVector, Matrix2, Matrix3, SMatrix, SVector, Vector3};

pub type Mat24 = SMatrix<f64, 24, 24>;
pub type Vec24 = SVector<f64, 24>;

const GAUSS: f64 = 0.577_350_269_189_625_8;
const GAUSS_POINTS: [(f64, f64); 4] = [(-GAUSS, -GAUSS), (GAUSS, -GAUSS), (GAUSS, GAUSS), (-GAUSS, GAUSS)];
const NODE_COORDS: [(f64, f64); 4] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
const DRILLING_FACTOR: f64 = 1.0e-4;

pub const RESULTANT_LABELS: [&str; 8] = ["F11", "F22", "F12", "M11", "M22", "M12", "V13", "V23"];

fn shape(xi: f64, eta: f64) -> ([f64; 4], [f64; 4], [f64; 4]) {
    let mut n = [0.0; 4];
    let mut dxi = [0.0; 4];
    let mut deta = [0.0; 4];
    for (k, &(a, b)) in NODE_COORDS.iter().enumerate() {
        n[k] = 0.25 * (1.0 + a * xi) * (1.0 + b * eta);
        dxi[k] = 0.25 * a * (1.0 + b * eta);
        deta[k] = 0.25 * b * (1.0 + a * xi);
    }
    (n, dxi, deta)
}

#[derive(Debug, Clone)]
pub struct ShellProps {
    pub membrane: bool,
    pub plate: bool,
    pub e: f64,
    pub nu: f64,
    pub thickness: f64,
    pub membrane_modifier: f64,
    pub bending_modifier: f64,
    pub alpha: f64,
    pub unit_mass: f64,
    pub unit_weight: f64,
}

/// Loads on one shell for one load case.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShellLoads {
    /// Uniform load per unit area, as a global vector.
    pub pressure: [f64; 3],
    pub delta_t: f64,
}

impl ShellLoads {
    pub fn is_empty(&self) -> bool {
        self.pressure == [0.0; 3] && self.delta_t == 0.0
    }
}

#[derive(Debug, Clone)]
pub struct ShellElement {
    /// Number of distinct nodes (3 or 4).
    pub nodes: usize,
    /// Rows are the local axes in global coordinates.
    pub rot: Matrix3<f64>,
    xy: [[f64; 2]; 4],
    dm: Matrix3<f64>,
    db: Matrix3<f64>,
    ds: f64,
    membrane: bool,
    plate: bool,
    alpha: f64,
    pub area: f64,
    pub mass_per_area: f64,
    pub weight_per_area: f64,
    /// Largest out-of-plane offset of a node from the mean plane, relative to √area.
    pub warping: f64,
}

/// Default local axes: 3 normal by the right-hand rule; 1 along global X for
/// horizontal areas, otherwise horizontal; 2 = 3 × 1.
pub fn shell_axes(points: &[[f64; 3]]) -> Option<Matrix3<f64>> {
    let p: Vec<Vector3<f64>> = points.iter().map(|&q| Vector3::from(q)).collect();
    let normal = if p.len() == 4 { (p[2] - p[0]).cross(&(p[3] - p[1])) } else { (p[1] - p[0]).cross(&(p[2] - p[0])) };
    if normal.norm() <= 0.0 {
        return None;
    }
    let e3 = normal.normalize();
    let e1 = if e3.z.abs() > 0.999 {
        (Vector3::x() - e3 * e3.x).normalize()
    } else {
        Vector3::z().cross(&e3).normalize()
    };
    let e2 = e3.cross(&e1);
    Some(Matrix3::from_rows(&[e1.transpose(), e2.transpose(), e3.transpose()]))
}

impl ShellElement {
    pub fn new(points: &[[f64; 3]], props: &ShellProps) -> Option<Self> {
        let rot = shell_axes(points)?;
        let n = points.len();
        let c: Vector3<f64> = points.iter().map(|&q| Vector3::from(q)).sum::<Vector3<f64>>() / n as f64;
        let mut xy = [[0.0; 2]; 4];
        let mut zmax = 0.0f64;
        for k in 0..4 {
            let q = Vector3::from(points[k.min(n - 1)]) - c;
            let l = rot * q;
            xy[k] = [l.x, l.y];
            zmax = zmax.max(l.z.abs());
        }
        let t = props.thickness;
        let iso = Matrix3::new(1.0, props.nu, 0.0, props.nu, 1.0, 0.0, 0.0, 0.0, 0.5 * (1.0 - props.nu));
        let factor = props.e / (1.0 - props.nu * props.nu);
        let g = props.e / (2.0 * (1.0 + props.nu));
        let mut el = Self {
            nodes: n,
            rot,
            xy,
            dm: iso * (factor * t * props.membrane_modifier),
            db: iso * (factor * t.powi(3) / 12.0 * props.bending_modifier),
            ds: 5.0 / 6.0 * g * t * props.bending_modifier,
            membrane: props.membrane,
            plate: props.plate,
            alpha: props.alpha,
            area: 0.0,
            mass_per_area: props.unit_mass * t,
            weight_per_area: props.unit_weight * t,
            warping: 0.0,
        };
        el.area = GAUSS_POINTS.iter().map(|&(a, b)| el.jacobian(a, b).1).sum();
        if el.area <= 0.0 {
            return None;
        }
        el.warping = zmax / el.area.sqrt();
        Some(el)
    }

    fn is_triangle(&self) -> bool {
        self.nodes == 3
    }

    /// (J⁻¹, det J) at a natural point.
    fn jacobian(&self, xi: f64, eta: f64) -> (Matrix2<f64>, f64) {
        let (_, dxi, deta) = shape(xi, eta);
        let mut j = Matrix2::zeros();
        for k in 0..4 {
            j[(0, 0)] += dxi[k] * self.xy[k][0];
            j[(0, 1)] += dxi[k] * self.xy[k][1];
            j[(1, 0)] += deta[k] * self.xy[k][0];
            j[(1, 1)] += deta[k] * self.xy[k][1];
        }
        let det = j.determinant();
        (j.try_inverse().unwrap_or_else(Matrix2::zeros), det)
    }

    fn cartesian(&self, xi: f64, eta: f64) -> ([f64; 4], [f64; 4], [f64; 4], f64) {
        let (n, dxi, deta) = shape(xi, eta);
        let (jinv, det) = self.jacobian(xi, eta);
        let mut dx = [0.0; 4];
        let mut dy = [0.0; 4];
        for k in 0..4 {
            dx[k] = jinv[(0, 0)] * dxi[k] + jinv[(0, 1)] * deta[k];
            dy[k] = jinv[(1, 0)] * dxi[k] + jinv[(1, 1)] * deta[k];
        }
        (n, dx, dy, det)
    }

    fn membrane_b(dx: &[f64; 4], dy: &[f64; 4]) -> SMatrix<f64, 3, 8> {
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
    fn incompatible_b(&self, xi: f64, eta: f64, det: f64) -> SMatrix<f64, 3, 4> {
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

    fn bending_b(dx: &[f64; 4], dy: &[f64; 4]) -> SMatrix<f64, 3, 12> {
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
    fn covariant_row(&self, xi: f64, eta: f64, along_xi: bool) -> SMatrix<f64, 1, 12> {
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
    fn shear_b(&self, xi: f64, eta: f64) -> SMatrix<f64, 2, 12> {
        let gx = self.covariant_row(0.0, 1.0, true) * (0.5 * (1.0 + eta)) + self.covariant_row(0.0, -1.0, true) * (0.5 * (1.0 - eta));
        let ge = self.covariant_row(1.0, 0.0, false) * (0.5 * (1.0 + xi)) + self.covariant_row(-1.0, 0.0, false) * (0.5 * (1.0 - xi));
        let (jinv, _) = self.jacobian(xi, eta);
        let mut b = SMatrix::<f64, 2, 12>::zeros();
        b.set_row(0, &(gx * jinv[(0, 0)] + ge * jinv[(0, 1)]));
        b.set_row(1, &(gx * jinv[(1, 0)] + ge * jinv[(1, 1)]));
        b
    }

    fn thermal_strain(&self, delta_t: f64) -> SVector<f64, 3> {
        SVector::<f64, 3>::new(self.alpha * delta_t, self.alpha * delta_t, 0.0)
    }

    /// Membrane stiffness/fixed-end forces condensed over the incompatible modes,
    /// plus the recovery operators a = -(X u + y).
    fn membrane(&self, delta_t: f64) -> (SMatrix<f64, 8, 8>, SVector<f64, 8>, SMatrix<f64, 4, 8>, SVector<f64, 4>) {
        let mut kcc = SMatrix::<f64, 8, 8>::zeros();
        let mut kci = SMatrix::<f64, 8, 4>::zeros();
        let mut kii = SMatrix::<f64, 4, 4>::zeros();
        let mut fc = SVector::<f64, 8>::zeros();
        let mut fi = SVector::<f64, 4>::zeros();
        let eps = self.thermal_strain(delta_t);
        for &(xi, eta) in &GAUSS_POINTS {
            let (_, dx, dy, det) = self.cartesian(xi, eta);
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

    fn plate(&self) -> SMatrix<f64, 12, 12> {
        let mut k = SMatrix::<f64, 12, 12>::zeros();
        for &(xi, eta) in &GAUSS_POINTS {
            let (_, dx, dy, det) = self.cartesian(xi, eta);
            let bb = Self::bending_b(&dx, &dy);
            let bs = self.shear_b(xi, eta);
            k += bb.transpose() * self.db * bb * det + bs.transpose() * bs * (self.ds * det);
        }
        k
    }

    /// Stiffness and fixed-end forces at the 4 (possibly collapsed) nodes, local axes.
    fn local24(&self, loads: &ShellLoads) -> (Mat24, Vec24) {
        let mut k = Mat24::zeros();
        let mut f = Vec24::zeros();
        if self.membrane {
            let (km, fm, _, _) = self.membrane(loads.delta_t);
            for a in 0..8 {
                let ga = 6 * (a / 2) + a % 2;
                f[ga] += fm[a];
                for b in 0..8 {
                    k[(ga, 6 * (b / 2) + b % 2)] += km[(a, b)];
                }
            }
        }
        if self.plate {
            let kp = self.plate();
            for a in 0..12 {
                let ga = 6 * (a / 3) + 2 + a % 3;
                for b in 0..12 {
                    k[(ga, 6 * (b / 3) + 2 + b % 3)] += kp[(a, b)];
                }
            }
        }
        if self.membrane && self.plate {
            let rot_diag: f64 = (0..4).map(|n| k[(6 * n + 3, 6 * n + 3)] + k[(6 * n + 4, 6 * n + 4)]).sum::<f64>() / 8.0;
            for n in 0..4 {
                k[(6 * n + 5, 6 * n + 5)] += DRILLING_FACTOR * rot_diag;
            }
        }
        if loads.pressure != [0.0; 3] {
            let q = self.rot * Vector3::from(loads.pressure);
            for &(xi, eta) in &GAUSS_POINTS {
                let (n, _, _, det) = self.cartesian(xi, eta);
                for node in 0..4 {
                    for d in 0..3 {
                        f[6 * node + d] -= n[node] * q[d] * det;
                    }
                }
            }
        }
        (k, f)
    }

    /// Maps the 4-node DOFs onto the element's distinct nodes (folds node 4 into 3 for triangles).
    fn fold(&self) -> DMatrix<f64> {
        let nd = 6 * self.nodes;
        let mut p = DMatrix::zeros(24, nd);
        for node in 0..4 {
            let target = node.min(self.nodes - 1);
            for d in 0..6 {
                p[(6 * node + d, 6 * target + d)] = 1.0;
            }
        }
        p
    }

    /// Stiffness and fixed-end forces (forces on the element at its joints), local axes.
    pub fn local_matrices(&self, loads: &ShellLoads) -> (DMatrix<f64>, DVector<f64>) {
        let (k, f) = self.local24(loads);
        let kd = DMatrix::from_column_slice(24, 24, k.as_slice());
        let fd = DVector::from_column_slice(f.as_slice());
        if self.is_triangle() {
            let p = self.fold();
            (p.transpose() * kd * &p, p.transpose() * fd)
        } else {
            (kd, fd)
        }
    }

    /// Global → local transformation for all element DOFs.
    pub fn transformation(&self) -> DMatrix<f64> {
        let nd = 6 * self.nodes;
        let mut t = DMatrix::zeros(nd, nd);
        for b in 0..2 * self.nodes {
            t.view_mut((3 * b, 3 * b), (3, 3)).copy_from(&self.rot);
        }
        t
    }

    pub fn global_stiffness(&self) -> DMatrix<f64> {
        let (k, _) = self.local_matrices(&ShellLoads::default());
        let t = self.transformation();
        t.transpose() * k * &t
    }

    /// Stress resultants at each distinct node, from local nodal displacements.
    pub fn resultants(&self, u_local: &DVector<f64>, loads: &ShellLoads) -> Vec<[f64; 8]> {
        let mut u = Vec24::zeros();
        for node in 0..4 {
            let src = node.min(self.nodes - 1);
            for d in 0..6 {
                u[6 * node + d] = u_local[6 * src + d];
            }
        }
        let (x, y) = if self.membrane {
            let (_, _, x, y) = self.membrane(loads.delta_t);
            (x, y)
        } else {
            (SMatrix::zeros(), SVector::zeros())
        };
        let uc = SVector::<f64, 8>::from_fn(|a, _| u[6 * (a / 2) + a % 2]);
        let up = SVector::<f64, 12>::from_fn(|a, _| u[6 * (a / 3) + 2 + a % 3]);
        let a = -(x * uc + y);
        let eps_th = self.thermal_strain(loads.delta_t);
        let at = |xi: f64, eta: f64| -> [f64; 8] {
            let (_, dx, dy, det) = self.cartesian(xi, eta);
            let mut r = [0.0; 8];
            if self.membrane {
                let mut eps = Self::membrane_b(&dx, &dy) * uc;
                if !self.is_triangle() {
                    eps += self.incompatible_b(xi, eta, det) * a;
                }
                let f = self.dm * (eps - eps_th);
                r[..3].copy_from_slice(f.as_slice());
            }
            if self.plate {
                let m = self.db * (Self::bending_b(&dx, &dy) * up);
                let v = self.shear_b(xi, eta) * up * self.ds;
                r[3..6].copy_from_slice(m.as_slice());
                r[6..8].copy_from_slice(v.as_slice());
            }
            r
        };
        if self.is_triangle() {
            // Collapsed edge: report the value at the centroid for all three nodes.
            let c = at(-1.0 / 3.0, -1.0 / 3.0);
            return vec![c; 3];
        }
        NODE_COORDS.iter().map(|&(xi, eta)| at(xi, eta)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(kind: (bool, bool)) -> ShellProps {
        ShellProps {
            membrane: kind.0,
            plate: kind.1,
            e: 1000.0,
            nu: 0.3,
            thickness: 0.1,
            membrane_modifier: 1.0,
            bending_modifier: 1.0,
            alpha: 0.0,
            unit_mass: 0.0,
            unit_weight: 0.0,
        }
    }

    fn distorted() -> Vec<[f64; 3]> {
        vec![[0.0, 0.0, 0.0], [2.0, 0.3, 0.0], [2.4, 1.7, 0.0], [0.2, 1.2, 0.0]]
    }

    #[test]
    fn rigid_body_modes_produce_no_force() {
        let mut pts = distorted();
        // Tilt the element in space.
        for p in &mut pts {
            let (x, z) = (p[0], p[2]);
            p[0] = 0.8 * x - 0.6 * z;
            p[2] = 0.6 * x + 0.8 * z + 0.5 * p[1];
        }
        let el = ShellElement::new(&pts, &props((true, true))).unwrap();
        let k = el.global_stiffness();
        let scale = k.abs().max();
        // Six rigid-body motions about the origin: translations and small rotations.
        for mode in 0..6 {
            let mut u = DVector::zeros(24);
            for (n, p) in pts.iter().enumerate() {
                let r = Vector3::from(*p);
                let (t, w) = if mode < 3 {
                    (Vector3::from_fn(|i, _| if i == mode { 1.0 } else { 0.0 }), Vector3::zeros())
                } else {
                    let w = Vector3::from_fn(|i, _| if i == mode - 3 { 1.0 } else { 0.0 });
                    (w.cross(&r), w)
                };
                for d in 0..3 {
                    u[6 * n + d] = t[d];
                    u[6 * n + 3 + d] = w[d];
                }
            }
            let f = &k * u;
            // Drilling springs resist rigid rotation slightly by design; everything else is exact.
            assert!(f.amax() < 1e-3 * scale, "mode {mode}: {}", f.amax());
        }
        assert!((&k - k.transpose()).amax() < 1e-9 * scale);
    }

    #[test]
    fn membrane_patch_test_constant_strain() {
        // Impose u = 1e-3·x + 2e-3·y, v = -0.5e-3·x + 1e-3·y on a distorted element:
        // the recovered membrane forces must be constant and exact.
        let pts = distorted();
        let p = props((true, false));
        let el = ShellElement::new(&pts, &p).unwrap();
        let mut u = DVector::zeros(24);
        for (n, q) in pts.iter().enumerate() {
            let l = el.rot * (Vector3::from(*q) - pts.iter().map(|&q| Vector3::from(q)).sum::<Vector3<f64>>() / 4.0);
            u[6 * n] = 1e-3 * l.x + 2e-3 * l.y;
            u[6 * n + 1] = -0.5e-3 * l.x + 1e-3 * l.y;
        }
        // Rotate the imposed field into the element axes (it is defined in local axes already).
        let r = el.resultants(&u, &ShellLoads::default());
        let eps = SVector::<f64, 3>::new(1e-3, 1e-3, 2e-3 - 0.5e-3);
        let expected = el.dm * eps;
        for node in r {
            for c in 0..3 {
                assert!((node[c] - expected[c]).abs() < 1e-9 * expected.amax(), "{node:?} vs {expected:?}");
            }
        }
    }
}
