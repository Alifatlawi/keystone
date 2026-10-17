//! Four-node flat shell element (three-node triangles as collapsed quadrilaterals).
//!
//! * Membrane: bilinear isoparametric with Wilson's incompatible bending modes
//!   (Taylor's constant-Jacobian form, which passes the patch test), condensed
//!   at element level. Triangles use the plain bilinear field.
//! * Plate: Reissner–Mindlin with MITC4 assumed transverse shear strains, valid
//!   for thin and thick plates without shear locking.
//! * Drilling rotation: a small fictitious stiffness on the difference between
//!   the rotation normal to the shell and the in-plane rotation of the
//!   membrane field keeps it from being singular without resisting rigid
//!   rotation (see `add_drilling`).
//!
//! Local DOFs per node: [u, v, w, θx, θy, θz] in the element axes; local 3 is the
//! normal. Stress resultants per unit length are
//! [F11, F22, F12, M11, M22, M12, V13, V23]; positive M11 puts the +3 face in tension.

mod membrane;
mod plate;

use nalgebra::{DMatrix, DVector, Matrix2, Matrix3, SMatrix, SVector, Vector3};

pub type Mat24 = SMatrix<f64, 24, 24>;
pub type Vec24 = SVector<f64, 24>;

const GAUSS: f64 = 0.577_350_269_189_625_8;
const GAUSS_POINTS: [(f64, f64); 4] = [(-GAUSS, -GAUSS), (GAUSS, -GAUSS), (GAUSS, GAUSS), (-GAUSS, GAUSS)];
const NODE_COORDS: [(f64, f64); 4] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
/// Drilling stiffness per node as a fraction of the mean bending rotational
/// diagonal. Chosen by a study (docs/architecture.md, 2.3): larger values
/// stiffen in-plane bending of coarse meshes (membrane locking: an in-plane
/// cantilever of 10 × 1 elements 0.996 of beam theory at 1e-4, 0.993 at
/// 1e-2, 0.746 at 1); equilibrium is exact at any value since the drilling
/// rotation is coupled to the membrane rotation.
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
    /// An orthotropic section (ribbed, waffle, hollow block): its stiffness
    /// per unit width in the element's local axes, which replaces the
    /// isotropic one, and its mass and weight per unit area. `thickness` is
    /// then the overall depth (for temperature gradients).
    pub ortho: Option<OrthoProps>,
}

/// Orthotropic stiffness of a shell section in the element's local axes.
#[derive(Debug, Clone, Copy)]
pub struct OrthoProps {
    pub membrane: [[f64; 3]; 3],
    pub bending: [[f64; 3]; 3],
    pub shear: [[f64; 2]; 2],
    pub mass_per_area: f64,
    pub weight_per_area: f64,
}

/// Loads on one shell for one load case.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShellLoads {
    /// Uniform load per unit area, as a global vector.
    pub pressure: [f64; 3],
    pub delta_t: f64,
    /// Varying load per unit area: its global vector at each of the four
    /// corners (a triangle repeats its third), interpolated by the shape
    /// functions.
    pub nodal: [[f64; 3]; 4],
    /// Consistent nodal forces already integrated (free loads): a global
    /// force at each distinct node.
    pub forces: [[f64; 3]; 4],
    /// Consistent nodal moments already integrated (free moments): a global
    /// moment at each distinct node, on its rotations.
    pub moments: [[f64; 3]; 4],
    /// Imposed strains in the element's local axes at each of the four
    /// corners (a triangle repeats its third), interpolated by the shape
    /// functions: [ε11, ε22, γ12, κ11, κ22, κ12] (temperatures, temperature
    /// gradients and strain loads; see `keystone_core::ShellStrain`).
    pub strain: [[f64; 6]; 4],
}

impl ShellLoads {
    pub fn is_empty(&self) -> bool {
        self.pressure == [0.0; 3]
            && self.delta_t == 0.0
            && self.nodal == [[0.0; 3]; 4]
            && self.forces == [[0.0; 3]; 4]
            && self.moments == [[0.0; 3]; 4]
            && self.strain == [[0.0; 6]; 4]
    }

    /// The imposed strain [ε11, ε22, γ12, κ11, κ22, κ12] at shape function values `n`.
    fn strain_at(&self, n: &[f64; 4]) -> [f64; 6] {
        std::array::from_fn(|k| (0..4).map(|c| n[c] * self.strain[c][k]).sum())
    }

    fn has_membrane_strain(&self) -> bool {
        self.strain.iter().any(|s| s[..3] != [0.0; 3])
    }

    fn has_curvature(&self) -> bool {
        self.strain.iter().any(|s| s[3..] != [0.0; 3])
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
    /// Transverse shear modifiers [v13, v23] of an area (None: both 1).
    ds_scale: Option<[f64; 2]>,
    /// Transverse shear stiffness [V13, V23] from [γ13, γ23] of an
    /// orthotropic section (replaces `ds` and `ds_scale`).
    ds_matrix: Option<Matrix2<f64>>,
    membrane: bool,
    plate: bool,
    /// Thermal expansion coefficient (1/°C) and thickness (m).
    pub alpha: f64,
    pub thickness: f64,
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
            ds_scale: None,
            ds_matrix: None,
            membrane: props.membrane,
            plate: props.plate,
            alpha: props.alpha,
            thickness: t,
            area: 0.0,
            mass_per_area: props.unit_mass * t,
            weight_per_area: props.unit_weight * t,
            warping: 0.0,
        };
        if let Some(o) = &props.ortho {
            let m3 = |d: &[[f64; 3]; 3], f: f64| Matrix3::from_fn(|i, j| d[i][j] * f);
            el.dm = m3(&o.membrane, props.membrane_modifier);
            el.db = m3(&o.bending, props.bending_modifier);
            el.ds_matrix = Some(Matrix2::from_fn(|i, j| o.shear[i][j] * props.bending_modifier));
            el.mass_per_area = o.mass_per_area;
            el.weight_per_area = o.weight_per_area;
        }
        el.area =GAUSS_POINTS.iter().map(|&(a, b)| el.jacobian(a, b).1).sum();
        if el.area <= 0.0 {
            return None;
        }
        el.warping = zmax / el.area.sqrt();
        Some(el)
    }

    /// Applies an area's stiffness modifiers (membrane f11, f22, f12; bending
    /// m11, m22, m12; transverse shear v13, v23) and its mass and weight
    /// factors. A constitutive term coupling components i and j is scaled by
    /// √(mᵢ·mⱼ) (see `keystone_core::ShellModifiers`).
    pub fn apply_modifiers(&mut self, membrane: [f64; 3], bending: [f64; 3], shear: [f64; 2], mass: f64, weight: f64) {
        let scale = |d: &mut Matrix3<f64>, f: [f64; 3]| {
            for i in 0..3 {
                for j in 0..3 {
                    d[(i, j)] *= (f[i] * f[j]).sqrt();
                }
            }
        };
        scale(&mut self.dm, membrane);
        scale(&mut self.db, bending);
        if let Some(d) = &mut self.ds_matrix {
            for i in 0..2 {
                for j in 0..2 {
                    d[(i, j)] *= (shear[i] * shear[j]).sqrt();
                }
            }
        } else if shear != [1.0, 1.0] {
            self.ds_scale = Some(shear);
        }
        self.mass_per_area *= mass;
        self.weight_per_area *= weight;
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


    /// Stiffness and fixed-end forces at the 4 (possibly collapsed) nodes, local axes.
    fn local24(&self, loads: &ShellLoads) -> (Mat24, Vec24) {
        let mut k = Mat24::zeros();
        let mut f = Vec24::zeros();
        if self.membrane {
            let (km, fm, _, _) = self.membrane(loads);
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
            // Imposed curvatures: f = −∫ Bbᵀ·Db·κ0 dA.
            if loads.has_curvature() {
                for &(xi, eta) in &GAUSS_POINTS {
                    let (n, dx, dy, det) = self.cartesian(xi, eta);
                    let e = loads.strain_at(&n);
                    let fb = Self::bending_b(&dx, &dy).transpose() * (self.db * SVector::<f64, 3>::new(e[3], e[4], e[5])) * det;
                    for a in 0..12 {
                        f[6 * (a / 3) + 2 + a % 3] -= fb[a];
                    }
                }
            }
        }
        if self.membrane && self.plate {
            let rot_diag: f64 = (0..4).map(|n| k[(6 * n + 3, 6 * n + 3)] + k[(6 * n + 4, 6 * n + 4)]).sum::<f64>() / 8.0;
            self.add_drilling(&mut k, DRILLING_FACTOR * rot_diag);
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
        if loads.nodal != [[0.0; 3]; 4] {
            let local: Vec<Vector3<f64>> = loads.nodal.iter().map(|&v| self.rot * Vector3::from(v)).collect();
            for &(xi, eta) in &GAUSS_POINTS {
                let (n, _, _, det) = self.cartesian(xi, eta);
                let q: Vector3<f64> = (0..4).map(|c| local[c] * n[c]).sum();
                for node in 0..4 {
                    for d in 0..3 {
                        f[6 * node + d] -= n[node] * q[d] * det;
                    }
                }
            }
        }
        if loads.forces != [[0.0; 3]; 4] {
            for (node, &v) in loads.forces.iter().enumerate() {
                let q = self.rot * Vector3::from(v);
                for d in 0..3 {
                    f[6 * node + d] -= q[d];
                }
            }
        }
        if loads.moments != [[0.0; 3]; 4] {
            for (node, &v) in loads.moments.iter().enumerate() {
                let q = self.rot * Vector3::from(v);
                for d in 0..3 {
                    f[6 * node + 3 + d] -= q[d];
                }
            }
        }
        (k, f)
    }

    /// Drilling stiffness `kd` per node, coupled to the membrane: the energy
    /// ½·kd·Σₙ (θzₙ − ω₀)², with ω₀ = ½(∂v/∂x − ∂u/∂y) the in-plane rotation
    /// of the bilinear displacement field at the element centre (a
    /// Hughes–Brezzi type penalty, evaluated at one point and kept per node
    /// so that no θz pattern is without stiffness). A rigid rotation about
    /// the normal (θz = ω₀ everywhere) strains nothing, so the element stays
    /// in equilibrium and no moment about the normal leaks to ground.
    fn add_drilling(&self, k: &mut Mat24, kd: f64) {
        let (_, dx, dy, _) = self.cartesian(0.0, 0.0);
        // g: the 24 coefficients of θzₙ − ω₀ for node n (the θz entry added per node).
        let mut g = Vec24::zeros();
        for c in 0..4 {
            g[6 * c] = 0.5 * dy[c];
            g[6 * c + 1] = -0.5 * dx[c];
        }
        for n in 0..4 {
            let mut gn = g;
            gn[6 * n + 5] = 1.0;
            *k += kd * gn * gn.transpose();
        }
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

    /// ∫Nᵢ dA of each distinct node (the share of a uniform pressure each
    /// node takes; a triangle's collapsed fourth node folds into its third).
    pub fn node_weights(&self) -> Vec<f64> {
        let mut w = vec![0.0; self.nodes];
        for &(xi, eta) in &GAUSS_POINTS {
            let (n, _, _, det) = self.cartesian(xi, eta);
            for node in 0..4 {
                w[node.min(self.nodes - 1)] += n[node] * det;
            }
        }
        w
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
            let (_, _, x, y) = self.membrane(loads);
            (x, y)
        } else {
            (SMatrix::zeros(), SVector::zeros())
        };
        let uc = SVector::<f64, 8>::from_fn(|a, _| u[6 * (a / 2) + a % 2]);
        let up = SVector::<f64, 12>::from_fn(|a, _| u[6 * (a / 3) + 2 + a % 3]);
        let a = -(x * uc + y);
        let eps_th = self.thermal_strain(loads.delta_t);
        let at = |xi: f64, eta: f64| -> [f64; 8] {
            let (n, dx, dy, det) = self.cartesian(xi, eta);
            let e0 = loads.strain_at(&n);
            let mut r = [0.0; 8];
            if self.membrane {
                let mut eps = Self::membrane_b(&dx, &dy) * uc;
                if !self.is_triangle() {
                    eps += self.incompatible_b(xi, eta, det) * a;
                }
                let f = self.dm * (eps - eps_th - SVector::<f64, 3>::new(e0[0], e0[1], e0[2]));
                r[..3].copy_from_slice(f.as_slice());
            }
            if self.plate {
                let m = self.db * (Self::bending_b(&dx, &dy) * up - SVector::<f64, 3>::new(e0[3], e0[4], e0[5]));
                let mut v = match &self.ds_matrix {
                    Some(d) => d * (self.shear_b(xi, eta) * up),
                    None => self.shear_b(xi, eta) * up * self.ds,
                };
                if let Some(s) = self.ds_scale {
                    v[0] *= s[0];
                    v[1] *= s[1];
                }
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
            ortho: None,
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
            // The drilling stiffness is coupled to the in-plane rotation: rigid motions are exact.
            assert!(f.amax() < 1e-12 * scale, "mode {mode}: {}", f.amax());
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
