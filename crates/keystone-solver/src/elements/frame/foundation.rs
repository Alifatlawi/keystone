//! Frame elements on an elastic foundation (line springs, Winkler type).
//!
//! The flexible part of the element is divided into `pieces` equal
//! sub-elements. Each has the beam stiffness of its length plus the
//! consistent foundation stiffness K_f = ∫ Nᵀ k N ds (linear axial and cubic
//! Hermite transverse shape functions, k the 3×3 stiffness per unit length in
//! local axes). The interior nodes are condensed out node by node (the chain
//! is block tridiagonal), leaving a 12×12 element that is then released and
//! offset like any other. Results are recovered by back-substitution: the
//! interior node displacements, the sub-element end forces and, inside a
//! sub-element, the foundation's distributed reaction −k·u(s) added to the
//! span loads, so section forces are in equilibrium along the member.
//!
//! The number of pieces follows the characteristic length of the beam on
//! elastic foundation, β = (k/4EI)^¼ (and √(k/EA) axially): pieces of at most
//! 0.3/β (at least one, at most [`MAX_PIECES`]), where cubic elements are
//! accurate to well under 0.1 % (checked against Hetényi's closed form).
//!
//! **Rotational foundations** (stiffness per unit length about the local
//! axes) add ∫ Rᵀ k_r R ds, R the rotations of the same shape functions:
//! twist linear (θ1), and the slopes of the Hermite cubics (θ3 = du2/ds,
//! θ2 = −du3/ds). Their distributed moments −k_r·θ(s) enter the section
//! forces like the distributed reaction. Twist about local 1 (a torsional
//! foundation: GJ·θ'' = k_t·θ, λ = √(k_t/GJ)) has linear shape functions,
//! so it takes pieces of at most 0.1/λ (0.03 % on the tip twist of a
//! cantilever, T·tanh(λL)/(GJ·λ)); about 2 and 3 (EI·v'''' − k_r·v'' = q,
//! like a tension) λ = √(k_r/EI) with the cubic's 0.3/λ.

use super::*;
use nalgebra::{SMatrix, SVector};

type M6 = SMatrix<f64, 6, 6>;
type M6x12 = SMatrix<f64, 6, 12>;
type V6 = SVector<f64, 6>;

/// Upper limit on the sub-elements of one foundation element.
pub const MAX_PIECES: usize = 200;
/// Target β·h of a sub-element.
const BETA_H: f64 = 0.3;
/// Target λ·h of a sub-element on a torsional foundation (linear twist).
const LAMBDA_H_TWIST: f64 = 0.1;

/// Elastic foundation along an element's flexible part.
#[derive(Debug, Clone, PartialEq)]
pub struct Foundation {
    /// Stiffness per unit length in the element's local axes (symmetric).
    pub k: Matrix3<f64>,
    /// Rotational stiffness per unit length about the element's local axes
    /// (symmetric; zero without rotational springs).
    pub kr: Matrix3<f64>,
    /// Equal sub-elements the flexible part is divided into.
    pub pieces: usize,
}

impl Foundation {
    /// A foundation of stiffness `k` and rotational stiffness `kr` (local
    /// axes) on an element with properties `props` and flexible length
    /// `flex_length`.
    pub fn new(k: Matrix3<f64>, kr: Matrix3<f64>, props: &ElementProps, flex_length: f64) -> Self {
        let beta = |kk: f64, ei: f64| if kk > 0.0 && ei > 0.0 { (kk / (4.0 * ei)).powf(0.25) } else { 0.0 };
        let axial = if k[(0, 0)] > 0.0 && props.ea > 0.0 { (k[(0, 0)] / props.ea).sqrt() } else { 0.0 };
        let b = beta(k[(1, 1)].abs().max(k[(1, 2)].abs()), props.ei33).max(beta(k[(2, 2)].abs().max(k[(1, 2)].abs()), props.ei22)).max(axial);
        let mut pieces = ((flex_length * b / BETA_H).ceil() as usize).clamp(1, MAX_PIECES);
        if kr != Matrix3::zeros() {
            let lambda = |kk: f64, stiff: f64| if kk > 0.0 && stiff > 0.0 { (kk / stiff).sqrt() } else { 0.0 };
            let twist = lambda(kr[(0, 0)].abs(), props.gj) / LAMBDA_H_TWIST;
            let bend = lambda(kr[(1, 1)].abs().max(kr[(1, 2)].abs()), props.ei22).max(lambda(kr[(2, 2)].abs().max(kr[(1, 2)].abs()), props.ei33)) / BETA_H;
            pieces = pieces.max(((flex_length * twist.max(bend)).ceil() as usize).clamp(1, MAX_PIECES));
        }
        Self { k, kr, pieces }
    }
}

/// The sub-elements of a foundation element for one stiffness state and load case.
pub(super) struct Chain {
    /// Start of each sub-element (distance from joint i) and its length.
    pub(super) starts: Vec<f64>,
    pub(super) h: f64,
    /// Stiffness of each sub-element (beam and foundation), local axes (one
    /// for all of them on a prismatic element).
    pub(super) e: Vec<Mat12>,
    /// Consistent foundation stiffness of a sub-element.
    pub(super) kf: Mat12,
    /// Fixed-end forces of each sub-element.
    pub(super) fe: Vec<Vec12>,
}

impl Chain {
    /// Stiffness of sub-element `k`.
    pub(super) fn stiffness(&self, k: usize) -> &Mat12 {
        &self.e[k.min(self.e.len() - 1)]
    }
}

/// One interior node eliminated: u_k = −M⁻¹·(C·[u₀; u_{k+1}] + b).
pub(super) struct Step {
    minv: M6,
    c: M6x12,
    b: V6,
}

/// Axial (linear) and transverse (Hermite) shape functions at ξ ∈ [0, 1] of a
/// sub-element of length `h`: the local translations [u1, u2, u3] are N·d for
/// the 12 end DOFs d.
fn shape(xi: f64, h: f64) -> SMatrix<f64, 3, 12> {
    let (x2, x3) = (xi * xi, xi * xi * xi);
    let v1 = 1.0 - 3.0 * x2 + 2.0 * x3;
    let t1 = h * (xi - 2.0 * x2 + x3);
    let v2 = 3.0 * x2 - 2.0 * x3;
    let t2 = h * (x3 - x2);
    let mut n = SMatrix::<f64, 3, 12>::zeros();
    n[(0, 0)] = 1.0 - xi;
    n[(0, 6)] = xi;
    // u2 with r3 = du2/ds; u3 with r2 = −du3/ds.
    n[(1, 1)] = v1;
    n[(1, 5)] = t1;
    n[(1, 7)] = v2;
    n[(1, 11)] = t2;
    n[(2, 2)] = v1;
    n[(2, 4)] = -t1;
    n[(2, 8)] = v2;
    n[(2, 10)] = -t2;
    n
}

/// The rotations of the same field at ξ: [θ1, θ2, θ3] = R·d, twist linear,
/// θ3 = du2/ds and θ2 = −du3/ds of the Hermite cubics.
fn rotation_shape(xi: f64, h: f64) -> SMatrix<f64, 3, 12> {
    let x2 = xi * xi;
    let dv1 = (6.0 * x2 - 6.0 * xi) / h;
    let dt1 = 1.0 - 4.0 * xi + 3.0 * x2;
    let dv2 = (6.0 * xi - 6.0 * x2) / h;
    let dt2 = 3.0 * x2 - 2.0 * xi;
    let mut r = SMatrix::<f64, 3, 12>::zeros();
    r[(0, 3)] = 1.0 - xi;
    r[(0, 9)] = xi;
    r[(1, 2)] = -dv1;
    r[(1, 4)] = dt1;
    r[(1, 8)] = -dv2;
    r[(1, 10)] = dt2;
    r[(2, 1)] = dv1;
    r[(2, 5)] = dt1;
    r[(2, 7)] = dv2;
    r[(2, 11)] = dt2;
    r
}

/// Four-point Gauss–Legendre on [0, 1] (exact to degree 7).
const GAUSS4: [(f64, f64); 4] = [
    (0.069_431_844_202_973_71, 0.173_927_422_568_726_93),
    (0.330_009_478_207_571_9, 0.326_072_577_431_273_07),
    (0.669_990_521_792_428_1, 0.326_072_577_431_273_07),
    (0.930_568_155_797_026_3, 0.173_927_422_568_726_93),
];

/// Consistent foundation stiffness ∫₀ʰ (Nᵀ·k·N + Rᵀ·k_r·R) ds (the
/// rotational part only when there is one, so translational foundations
/// keep their values bit for bit).
fn foundation_matrix(k: &Matrix3<f64>, kr: &Matrix3<f64>, h: f64) -> Mat12 {
    let mut out = Mat12::zeros();
    for &(xi, w) in &GAUSS4 {
        let n = shape(xi, h);
        out += n.transpose() * k * n * (w * h);
    }
    if *kr != Matrix3::zeros() {
        for &(xi, w) in &GAUSS4 {
            let r = rotation_shape(xi, h);
            out += r.transpose() * kr * r * (w * h);
        }
    }
    out
}

/// Inverse of a symmetric 6×6 block; a singular one (a DOF without any
/// stiffness, e.g. torsion with J = 0) gets the pseudo-inverse.
fn invert6(m: &M6) -> M6 {
    if let Some(c) = m.cholesky() {
        return c.inverse();
    }
    if let Some(inv) = m.try_inverse() {
        return inv;
    }
    let scale = m.abs().max().max(f64::MIN_POSITIVE);
    m.pseudo_inverse(1e-12 * scale).unwrap_or_else(|_| M6::zeros())
}

/// Condenses the chain to its two end nodes: (stiffness, fixed-end forces)
/// in flexible-end coordinates. The eliminated steps are kept when asked.
pub(super) fn condense_chain(chain: &Chain, mut steps: Option<&mut Vec<Step>>) -> (Mat12, Vec12) {
    let n = chain.fe.len();
    let mut s = *chain.stiffness(0);
    let mut g = chain.fe[0];
    for k in 1..n {
        let fe = &chain.fe[k];
        let e = chain.stiffness(k);
        // Nodes: 0 (rows 0..6 of s), k (rows 6..12 of s, eliminated), k + 1 (new).
        let m: M6 = s.fixed_view::<6, 6>(6, 6) + e.fixed_view::<6, 6>(0, 0);
        let mut c = M6x12::zeros();
        c.fixed_view_mut::<6, 6>(0, 0).copy_from(&s.fixed_view::<6, 6>(6, 0));
        c.fixed_view_mut::<6, 6>(0, 6).copy_from(&e.fixed_view::<6, 6>(0, 6));
        let b: V6 = g.fixed_rows::<6>(6) + fe.fixed_rows::<6>(0);
        let mut outer = Mat12::zeros();
        outer.fixed_view_mut::<6, 6>(0, 0).copy_from(&s.fixed_view::<6, 6>(0, 0));
        outer.fixed_view_mut::<6, 6>(6, 6).copy_from(&e.fixed_view::<6, 6>(6, 6));
        let mut go = Vec12::zeros();
        go.fixed_rows_mut::<6>(0).copy_from(&g.fixed_rows::<6>(0));
        go.fixed_rows_mut::<6>(6).copy_from(&fe.fixed_rows::<6>(6));
        let minv = invert6(&m);
        let ct_minv: SMatrix<f64, 12, 6> = c.transpose() * minv;
        s = outer - ct_minv * c;
        g = go - ct_minv * b;
        // Keep exact symmetry.
        s = (s + s.transpose()) * 0.5;
        if let Some(st) = steps.as_deref_mut() {
            st.push(Step { minv, c, b });
        }
    }
    (s, g)
}

/// Section forces, deflections and foundation forces of a foundation element.
#[derive(Debug, Clone, Default)]
pub struct FoundationResults {
    /// [P, V2, V3, T, M2, M3] at each station.
    pub forces: Vec<[f64; 6]>,
    /// Global translations at each station.
    pub deflections: Vec<[f64; 3]>,
    /// Per node of the sub-elements: its distance from joint i and the
    /// foundation's force on the member there, local axes [F1, F2, F3, M1,
    /// M2, M3] (consistent nodal forces of the distributed reaction −k·u).
    pub reactions: Vec<(f64, [f64; 6])>,
    /// The foundation's force per unit length on the member at each station,
    /// local axes [q1, q2, q3, m1, m2, m3] (−k·u(x) and −k_r·θ(x); zero on
    /// the rigid end zones).
    pub per_length: Vec<[f64; 6]>,
}

impl FrameElement {
    /// The sub-elements for `axial` (tension positive) and `loads`.
    pub(super) fn chain(&self, fd: &Foundation, axial: f64, loads: &ElemLoads) -> Chain {
        let n = fd.pieces.max(1);
        let lf = self.flex_length();
        let h = lf / n as f64;
        let kf = foundation_matrix(&fd.k, &fd.kr, h);
        let mut e = Vec::with_capacity(if self.varying.is_some() { n } else { 1 });
        let mut starts = Vec::with_capacity(n);
        let mut fe = Vec::with_capacity(n);
        for k in 0..n {
            let a = self.rigid_i + k as f64 * h;
            let last = k + 1 == n;
            let b = if last { self.length - self.rigid_j } else { self.rigid_i + (k + 1) as f64 * h };
            starts.push(a);
            // A tapered element's sub-elements each have their own stiffness.
            if k == 0 || self.varying.is_some() {
                e.push(self.span_stiffness(a, b, axial) + kf);
            }
            fe.push(if loads.is_empty() { Vec12::zeros() } else { self.span_fixed_end_forces(loads, a, b, last && self.rigid_j <= 0.0) });
        }
        Chain { starts, h, e, kf, fe }
    }

    /// Results along a foundation element from its joint displacements in
    /// local axes (`u_local`, as [`FrameElement::transformation`] gives them),
    /// its end forces at the joints (`end`) and the axial force of the
    /// stiffness state, at the stations `xs` (from joint i).
    pub fn foundation_results(&self, axial: f64, loads: &ElemLoads, u_local: &Vec12, end: &Vec12, xs: &[f64]) -> FoundationResults {
        let Some(fd) = &self.foundation else { return FoundationResults::default() };
        let chain = self.chain(fd, axial, loads);
        let n = chain.fe.len();
        let mut steps = Vec::with_capacity(n.saturating_sub(1));
        let (kflex, fflex) = condense_chain(&chain, Some(&mut steps));
        let uf = self.flexible_end_displacements(&kflex, &fflex, u_local);
        // Node displacements, back from the j end.
        let mut nodes = vec![V6::zeros(); n + 1];
        nodes[0] = uf.fixed_rows::<6>(0).into_owned();
        nodes[n] = uf.fixed_rows::<6>(6).into_owned();
        for k in (1..n).rev() {
            let st = &steps[k - 1];
            let mut outer = Vec12::zeros();
            outer.fixed_rows_mut::<6>(0).copy_from(&nodes[0]);
            outer.fixed_rows_mut::<6>(6).copy_from(&nodes[k + 1]);
            nodes[k] = -(st.minv * (st.c * outer + st.b));
        }
        let pair = |k: usize| -> Vec12 {
            let mut d = Vec12::zeros();
            d.fixed_rows_mut::<6>(0).copy_from(&nodes[k]);
            d.fixed_rows_mut::<6>(6).copy_from(&nodes[k + 1]);
            d
        };
        let sub_end: Vec<Vec12> = (0..n).map(|k| chain.stiffness(k) * pair(k) + chain.fe[k]).collect();
        // Foundation forces on the member at the nodes: −K_f·d of each piece.
        let mut reactions: Vec<(f64, [f64; 6])> =
            (0..=n).map(|k| (self.rigid_i + k as f64 * chain.h, [0.0; 6])).collect();
        reactions[n].0 = self.length - self.rigid_j;
        for k in 0..n {
            let f = -(chain.kf * pair(k));
            for d in 0..6 {
                reactions[k].1[d] += f[d];
                reactions[k + 1].1[d] += f[6 + d];
            }
        }
        let lo = self.rigid_i;
        let hi = self.length - self.rigid_j;
        let piece_at = |x: f64| -> usize { (((x - lo) / chain.h).floor().max(0.0) as usize).min(n - 1) };
        let rotational = fd.kr != Matrix3::zeros();
        // Section forces at x inside piece k: its end forces at i, the span
        // loads on [start, x] and the foundation's distributed reaction
        // q(s) = −k·u(s) over the same stretch.
        let inside = |k: usize, x: f64| -> [f64; 6] {
            let a = chain.starts[k];
            let xl = x - a;
            let d = pair(k);
            let fk = &sub_end[k];
            let (mut sumf, mut armf, mut summ) = (Vector3::zeros(), Vector3::zeros(), Vector3::zeros());
            if xl > 0.0 {
                (sumf, armf) = gauss3_vec(0.0, xl, |s| {
                    let v = -(fd.k * (shape(s / chain.h, chain.h) * d));
                    (v, v * (xl - s))
                });
                if rotational {
                    // Distributed moments of a rotational foundation.
                    summ = gauss3_vec(0.0, xl, |s| (-(fd.kr * (rotation_shape(s / chain.h, chain.h) * d)), Vector3::zeros())).0;
                }
            }
            let sum = |dir: usize| loads.integrate(dir, a, x, true, |_| 1.0) + sumf[dir];
            let arm = |dir: usize| loads.integrate(dir, a, x, true, |s| x - s) + armf[dir];
            let mom = |dir: usize| if rotational { loads.moments(dir, a, x, true) + summ[dir] } else { loads.moments(dir, a, x, true) };
            [
                -(fk[0] + sum(0)),
                -(fk[1] + sum(1)),
                -(fk[2] + sum(2)),
                -(fk[3] + mom(0)),
                -(fk[4] + xl * fk[2] + arm(2) + mom(1)),
                -(fk[5] - xl * fk[1] - arm(1) + mom(2)),
            ]
        };
        let mut forces = Vec::with_capacity(xs.len());
        let mut deflections = Vec::with_capacity(xs.len());
        let mut per_length = Vec::with_capacity(xs.len());
        for &x in xs {
            forces.push(if x < lo {
                self.section_forces(end, loads, x)
            } else if x > hi {
                self.section_forces_from_j(end, loads, x)
            } else {
                inside(piece_at(x), x)
            });
            // Deflections: inside the flexible part the end translations of
            // the piece and its curvature M/EI integrated twice (like
            // [`FrameElement::deflections`]); linear over rigid zones.
            let local = if x < lo {
                let t = if lo > 0.0 { x / lo } else { 0.0 };
                Vector3::from_fn(|r, _| u_local[r] + (nodes[0][r] - u_local[r]) * t)
            } else if x > hi {
                let t = if self.rigid_j > 0.0 { (x - hi) / self.rigid_j } else { 0.0 };
                Vector3::from_fn(|r, _| nodes[n][r] + (u_local[6 + r] - nodes[n][r]) * t)
            } else {
                let k = piece_at(x);
                self.piece_deflection(&|y| inside(k, y), [loads.curvature[0] + loads.curvature_strain[0], loads.curvature[1] + loads.curvature_strain[1]], chain.starts[k], chain.h, &nodes[k], &nodes[k + 1], x)
            };
            // The foundation's force per length: −k·u(x) with the
            // translation just found (it follows loads inside a piece, which
            // the piece's cubic does not), −k_r·θ(x) from the shape functions.
            per_length.push(if x < lo || x > hi {
                [0.0; 6]
            } else {
                let q = -(fd.k * local);
                let m = if rotational {
                    let k = piece_at(x);
                    let xi = ((x - chain.starts[k]) / chain.h).clamp(0.0, 1.0);
                    -(fd.kr * (rotation_shape(xi, chain.h) * pair(k)))
                } else {
                    Vector3::zeros()
                };
                [q.x, q.y, q.z, m.x, m.y, m.z]
            });
            let g = self.rot.transpose() * local;
            deflections.push([g.x, g.y, g.z]);
        }
        FoundationResults { forces, deflections, reactions, per_length }
    }

    /// Local translation at `x` of a piece from `a` of length `h` with end
    /// displacements `ui`, `uj`: axial linear, transverse from the curvature
    /// of the section forces `forces(x)` integrated twice (trapezoidal rule)
    /// and matched to the end translations.
    #[allow(clippy::too_many_arguments)]
    fn piece_deflection(&self, forces: &dyn Fn(f64) -> [f64; 6], kappa: [f64; 2], a: f64, h: f64, ui: &V6, uj: &V6, x: f64) -> Vector3<f64> {
        const N: usize = 16;
        let step = h / N as f64;
        let curvature = |y: f64| -> (f64, f64) {
            let s = forces(y);
            let (k3, k2) = self.props_at(y).curvatures(s[4], s[5]);
            (k3 + self.curvature_at(kappa[0], y, 0), k2 + self.curvature_at(kappa[1], y, 1))
        };
        let mut dv = [0.0; N + 1];
        let mut dw = [0.0; N + 1];
        let (mut sv, mut sw) = (0.0, 0.0);
        let mut prev = curvature(a);
        for k in 1..=N {
            let cur = curvature(a + k as f64 * step);
            let (sv0, sw0) = (sv, sw);
            sv += 0.5 * step * (prev.0 + cur.0);
            sw += 0.5 * step * (prev.1 + cur.1);
            dv[k] = dv[k - 1] + 0.5 * step * (sv0 + sv);
            dw[k] = dw[k - 1] + 0.5 * step * (sw0 + sw);
            prev = cur;
        }
        let xl = (x - a).clamp(0.0, h);
        let t = (xl / step).clamp(0.0, N as f64);
        let k = (t.floor() as usize).min(N - 1);
        let r = t - k as f64;
        let interp = |arr: &[f64; N + 1]| arr[k] * (1.0 - r) + arr[k + 1] * r;
        let cv = (uj[1] - ui[1] - dv[N]) / h;
        let cw = (uj[2] - ui[2] - dw[N]) / h;
        Vector3::new(ui[0] + (uj[0] - ui[0]) * xl / h, ui[1] + cv * xl + interp(&dv), ui[2] + cw * xl + interp(&dw))
    }

    /// Flexible-end displacements from the joint displacements (local axes):
    /// through the rigid zones, and for released DOFs from the flexible
    /// part's own equilibrium (K_RR·u_R + K_RN·u_N + f_R = 0).
    fn flexible_end_displacements(&self, kflex: &Mat12, fflex: &Vec12, u_local: &Vec12) -> Vec12 {
        let mut u = if self.has_offsets() { self.offset_transform() * u_local } else { *u_local };
        let released: Vec<usize> = (0..12).filter(|&c| self.releases[c]).collect();
        if released.is_empty() {
            return u;
        }
        let r = released.len();
        let mut krr = nalgebra::DMatrix::zeros(r, r);
        let mut rhs = nalgebra::DVector::zeros(r);
        for (a, &ca) in released.iter().enumerate() {
            // A partial-fixity spring ks joins the end to the joint value
            // u[ca]: (K_RR + ks)·u_R = … + ks·u_joint.
            let ks = self.release_springs[ca].max(0.0);
            rhs[a] = -fflex[ca] + ks * u[ca];
            for c in (0..12).filter(|c| !self.releases[*c]) {
                rhs[a] -= kflex[(ca, c)] * u[c];
            }
            for (b, &cb) in released.iter().enumerate() {
                krr[(a, b)] = kflex[(ca, cb)];
            }
            krr[(a, a)] += ks;
        }
        let scale = krr.abs().max().max(f64::MIN_POSITIVE);
        let sol = krr.clone().lu().solve(&rhs).filter(|x| x.iter().all(|v| v.is_finite())).unwrap_or_else(|| {
            krr.pseudo_inverse(1e-12 * scale).map(|p| p * &rhs).unwrap_or_else(|_| nalgebra::DVector::zeros(r))
        });
        for (a, &ca) in released.iter().enumerate() {
            u[ca] = sol[a];
        }
        u
    }

    /// Section forces at `x` from the end forces at joint j (equal to
    /// [`FrameElement::section_forces`] by equilibrium; used past the
    /// foundation of a foundation element).
    pub fn section_forces_from_j(&self, end: &Vec12, loads: &ElemLoads, x: f64) -> [f64; 6] {
        let l = self.length;
        let sum = |d: usize| loads.integrate(d, x, l, true, |_| 1.0) - loads.integrate(d, x, x, true, |_| 1.0);
        let arm = |d: usize| loads.integrate(d, x, l, true, |s| s - x);
        let mom = |d: usize| loads.moments(d, x, l, true) - loads.moments(d, x, x, true);
        [
            end[6] + sum(0),
            end[7] + sum(1),
            end[8] + sum(2),
            end[9] + mom(0),
            end[10] - (l - x) * end[8] - arm(2) + mom(1),
            end[11] + (l - x) * end[7] + arm(1) + mom(2),
        ]
    }
}

/// Three-point Gauss rule for a pair of vector integrands.
fn gauss3_vec(a: f64, b: f64, f: impl Fn(f64) -> (Vector3<f64>, Vector3<f64>)) -> (Vector3<f64>, Vector3<f64>) {
    let h = 0.5 * (b - a);
    let c = 0.5 * (a + b);
    let r = 0.6f64.sqrt();
    let mut s = (Vector3::zeros(), Vector3::zeros());
    for (x, w) in [(c - h * r, 5.0 / 9.0), (c, 8.0 / 9.0), (c + h * r, 5.0 / 9.0)] {
        let (p, q) = f(x);
        s.0 += p * (w * h);
        s.1 += q * (w * h);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(l: f64) -> FrameElement {
        FrameElement {
            length: l,
            rigid_i: 0.0,
            rigid_j: 0.0,
            rot: Matrix3::identity(),
            props: ElementProps { ea: 1e9, gj: 1e6, ei33: 2e7, ei22: 1e7, ..Default::default() },
            releases: [false; 12],
            release_springs: [0.0; 12],
            eccentricity: None,
            foundation: None,
            varying: None,
        }
    }

    #[test]
    fn foundation_matrix_resultants() {
        // A rigid translation along 2 of a piece: total force k·h, spread
        // h/2 to each end with end moments ±k·h²/12.
        let k = Matrix3::from_diagonal(&Vector3::new(3.0, 5.0, 7.0));
        let h = 2.0;
        let kf = foundation_matrix(&k, &Matrix3::zeros(), h);
        assert!((kf - kf.transpose()).abs().max() < 1e-12);
        let mut d = Vec12::zeros();
        d[1] = 1.0;
        d[7] = 1.0;
        let f = kf * d;
        assert!((f[1] - 5.0 * h / 2.0).abs() < 1e-12 && (f[7] - 5.0 * h / 2.0).abs() < 1e-12);
        assert!((f[5] - 5.0 * h * h / 12.0).abs() < 1e-12 && (f[11] + 5.0 * h * h / 12.0).abs() < 1e-12);
        // Axial: the consistent bar mass matrix pattern k·h/6·[2 1; 1 2].
        assert!((kf[(0, 0)] - 3.0 * h / 3.0).abs() < 1e-12 && (kf[(0, 6)] - 3.0 * h / 6.0).abs() < 1e-12);
    }

    #[test]
    fn rotational_foundation_matrix_resultants() {
        // Uniform twist θ1 = 1: moment kt·h, half to each end. A rigid
        // rotation θ3 = 1 (u2 = s) and θ2 = 1 (u3 = −s): work kr·h.
        let kr = Matrix3::from_diagonal(&Vector3::new(3.0, 5.0, 7.0));
        let h = 2.0;
        let kf = foundation_matrix(&Matrix3::zeros(), &kr, h);
        assert!((kf - kf.transpose()).abs().max() < 1e-12);
        let mut d = Vec12::zeros();
        d[3] = 1.0;
        d[9] = 1.0;
        let f = kf * d;
        assert!((f[3] - 3.0).abs() < 1e-12 && (f[9] - 3.0).abs() < 1e-12);
        let mut d = Vec12::zeros();
        (d[5], d[7], d[11]) = (1.0, h, 1.0);
        assert!(((d.transpose() * kf * d)[0] - 7.0 * h).abs() < 1e-12);
        let mut d = Vec12::zeros();
        (d[4], d[8], d[10]) = (1.0, -h, 1.0);
        assert!(((d.transpose() * kf * d)[0] - 5.0 * h).abs() < 1e-12);
        // Rigid translations do no work against a rotational foundation.
        let mut d = Vec12::zeros();
        (d[1], d[7]) = (1.0, 1.0);
        assert!((kf * d).abs().max() < 1e-12);
    }

    #[test]
    fn section_forces_from_either_end_agree() {
        let l = 6.0;
        let mut e = element(l);
        e.rigid_i = 0.4;
        e.rigid_j = 0.3;
        let loads = ElemLoads {
            dist: vec![DistLoad { dir: 1, a: 0.0, b: l, wa: -3.0, wb: -5.0 }, DistLoad { dir: 2, a: 1.0, b: 4.0, wa: 2.0, wb: 2.0 }],
            point: vec![PointLoad { dir: 1, x: 2.5, p: -7.0 }, PointLoad { dir: 2, x: 5.9, p: 4.0 }, PointLoad { dir: 0, x: 3.0, p: 1.5 }],
            thermal_force: 0.0,
            moment: vec![PointLoad { dir: 2, x: 2.0, p: 3.0 }, PointLoad { dir: 1, x: 4.4, p: -2.0 }, PointLoad { dir: 0, x: 1.2, p: 0.7 }, PointLoad { dir: 2, x: 0.1, p: 1.1 }, PointLoad { dir: 1, x: 5.8, p: 0.6 }],
            curvature: [1.0e-4, -2.0e-4],
            curvature_strain: [0.0; 2],
        };
        let (_, f) = e.local_matrices(0.0, &loads);
        for x in [0.0, 0.2, 1.7, 2.5, 3.3, 5.8, 5.95, 6.0] {
            let a = e.section_forces(&f, &loads, x);
            let b = e.section_forces_from_j(&f, &loads, x);
            for d in 0..6 {
                assert!((a[d] - b[d]).abs() < 1e-9, "x = {x}, {d}: {a:?} vs {b:?}");
            }
        }
    }

    #[test]
    fn foundation_with_one_piece_is_the_plain_beam_plus_kf() {
        let l = 3.0;
        let mut e = element(l);
        let k = Matrix3::from_diagonal(&Vector3::new(0.0, 4.0e5, 2.0e5));
        e.foundation = Some(Foundation { k, kr: Matrix3::zeros(), pieces: 1 });
        let (kk, _) = e.local_matrices(0.0, &ElemLoads::default());
        let plain = element(l).local_matrices(0.0, &ElemLoads::default()).0;
        assert!((kk - plain - foundation_matrix(&k, &Matrix3::zeros(), l)).abs().max() < 1e-6);
    }

    #[test]
    fn condensed_chain_matches_the_assembled_chain() {
        // Three pieces condensed equals assembling them and condensing by a
        // dense solve; the chain recovers the interior displacements.
        let l = 6.0;
        let mut e = element(l);
        let k = Matrix3::new(1.0e6, 0.0, 0.0, 0.0, 3.0e6, 1.0e5, 0.0, 1.0e5, 2.0e6);
        e.foundation = Some(Foundation { k, kr: Matrix3::from_diagonal(&Vector3::new(4.0e5, 2.0e5, 3.0e5)), pieces: 3 });
        let loads = ElemLoads { dist: vec![DistLoad { dir: 1, a: 0.0, b: l, wa: -10.0, wb: -10.0 }], ..Default::default() };
        let chain = e.chain(e.foundation.as_ref().unwrap(), -2.0e3, &loads);
        let (kc, fc) = condense_chain(&chain, None);
        // Dense: 4 nodes, 24 DOFs.
        let mut big = nalgebra::DMatrix::<f64>::zeros(24, 24);
        let mut fb = nalgebra::DVector::<f64>::zeros(24);
        for p in 0..3 {
            for a in 0..12 {
                fb[6 * p + a] += chain.fe[p][a];
                for b in 0..12 {
                    big[(6 * p + a, 6 * p + b)] += chain.stiffness(p)[(a, b)];
                }
            }
        }
        let outer: Vec<usize> = (0..6).chain(18..24).collect();
        let inner: Vec<usize> = (6..18).collect();
        let pick = |rows: &[usize], cols: &[usize]| nalgebra::DMatrix::from_fn(rows.len(), cols.len(), |r, c| big[(rows[r], cols[c])]);
        let kii = pick(&inner, &inner);
        let koi = pick(&outer, &inner);
        let inv = kii.try_inverse().unwrap();
        let dense = pick(&outer, &outer) - &koi * &inv * koi.transpose();
        let fo = nalgebra::DVector::from_fn(12, |r, _| fb[outer[r]]);
        let fi = nalgebra::DVector::from_fn(12, |r, _| fb[inner[r]]);
        let fd = fo - &koi * &inv * fi;
        for a in 0..12 {
            assert!((fd[a] - fc[a]).abs() < 1e-9 * fd.amax().max(1.0), "{a}");
            for b in 0..12 {
                assert!((dense[(a, b)] - kc[(a, b)]).abs() < 1e-9 * dense.amax(), "{a} {b}");
            }
        }
    }
}
