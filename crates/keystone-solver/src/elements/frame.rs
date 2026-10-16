//! 3D frame (beam-column) element.
//!
//! Local DOF order per end: [u1, u2, u3, r1, r2, r3]; end i first, then end j.
//! Bending in the 1-2 plane (u2, r3) uses I33 and shear area As2; bending in
//! the 1-3 plane (u3, r2) uses I22 and As3. Shear deformation is included when
//! the shear area is non-zero (Timoshenko beam). End releases are condensed out
//! statically; rigid end zones are handled by a kinematic offset transformation.
//!
//! A section whose principal axes are not the local axes (a Section Designer
//! section with a product of inertia I23) bends about its principal axes:
//! [`ElementProps::principal_angle`] is the angle from local 2 to principal
//! 2', and `ei33`, `ei22`, `gas2`, `gas3` are then about the principal axes.
//! The stiffness is built in the principal axes and turned into the local
//! axes (K = Rᵀ·K'·R, R turning the 2–3 components of each end's translation
//! and rotation), span loads are turned into the principal axes for the
//! fixed-end forces and the curvatures for the deflections, so end forces,
//! section forces and deflections stay in the local axes. With an angle of
//! 0 (every other section) nothing changes.
//!
//! An eccentric element (insertion point other than the centroid, or joint
//! offsets) sits away from its joints: `eccentricity` holds the global vectors
//! from each joint to the element end, and [`FrameElement::transformation`]
//! includes the rigid links between them (u_end = u_joint + θ_joint × r), so
//! every user of the transformation (stiffness, loads, end forces, reactions)
//! connects the element eccentrically. End forces and section forces are then
//! those of the element's own (centroid) axis, at its ends.
//!
//! "End forces" are the forces acting *on* the element at its joints, in local
//! axes. Section forces follow the usual frame convention: P (tension +), V2,
//! V3, T, M2, M3 act on the positive face of the cut in the positive local
//! directions, so a simply supported beam under gravity has positive M3.

use nalgebra::{Matrix3, SMatrix, SVector, Vector3};

mod foundation;
mod taper;
pub use foundation::{Foundation, FoundationResults};
pub use taper::{SectionMaterial, SpanFlexibility, VaryingSection, element_props};

pub type Mat12 = SMatrix<f64, 12, 12>;
pub type Vec12 = SVector<f64, 12>;
pub type Mat3 = Matrix3<f64>;

/// Section stiffness, mass and weight resultants (modifiers already applied).
#[derive(Debug, Clone, Copy, Default)]
pub struct ElementProps {
    pub ea: f64,
    pub gj: f64,
    pub ei33: f64,
    pub ei22: f64,
    /// G·As2; zero means shear deformation is ignored.
    pub gas2: f64,
    pub gas3: f64,
    pub mass_per_length: f64,
    pub weight_per_length: f64,
    /// E·A·α: axial force per degree of restrained temperature rise.
    pub thermal_per_degree: f64,
    /// Axial force per unit of restrained imposed strain: E·A, or L/∫ds/EA
    /// for a tapered element.
    pub ea_restrained: f64,
    /// Angle (radians) from local 2 to principal axis 2' (0: the local axes
    /// are principal); see the module documentation.
    pub principal_angle: f64,
}

impl ElementProps {
    /// Couples the two bending planes by EI23 = E·∫y·z dA (local axes,
    /// y along 2, z along 3): `ei33` and `ei22` (about the local axes) become
    /// the principal values with the angle α (tan 2α = 2·EI23/(EI33 − EI22),
    /// |α| ≤ 45°, so 2' is the principal axis nearer local 2), and the shear
    /// stiffnesses those along the principal axes,
    /// 1/GAs(2') = cos²α/GAs2 + sin²α/GAs3 (the cross term of the shear
    /// flexibility is neglected). EI23 = 0 leaves the properties unchanged.
    pub fn with_product(mut self, ei23: f64) -> Self {
        if ei23 == 0.0 {
            return self;
        }
        let (e3, e2) = (self.ei33, self.ei22);
        let alpha = if (e3 - e2).abs() <= 1e-12 * (e3 + e2) { ei23.signum() * std::f64::consts::FRAC_PI_4 } else { 0.5 * (2.0 * ei23 / (e3 - e2)).atan() };
        let (s, c) = alpha.sin_cos();
        self.ei33 = c * c * e3 + 2.0 * s * c * ei23 + s * s * e2;
        self.ei22 = s * s * e3 - 2.0 * s * c * ei23 + c * c * e2;
        if self.gas2 > 0.0 && self.gas3 > 0.0 {
            let (g2, g3) = (self.gas2, self.gas3);
            self.gas2 = 1.0 / (c * c / g2 + s * s / g3);
            self.gas3 = 1.0 / (s * s / g2 + c * c / g3);
        }
        self.principal_angle = alpha;
        self
    }

    /// The bending curvatures [d²u2/ds², d²u3/ds²] in local axes caused by
    /// the bending moments `m2`, `m3` (local axes).
    pub fn curvatures(&self, m2: f64, m3: f64) -> (f64, f64) {
        let bend = |m2: f64, m3: f64| (if self.ei33 > 0.0 { m3 / self.ei33 } else { 0.0 }, if self.ei22 > 0.0 { -m2 / self.ei22 } else { 0.0 });
        if self.principal_angle == 0.0 {
            return bend(m2, m3);
        }
        let (s, c) = self.principal_angle.sin_cos();
        let (k2p, k3p) = bend(c * m2 + s * m3, -s * m2 + c * m3);
        (c * k2p - s * k3p, s * k2p + c * k3p)
    }
}

/// The 12 × 12 rotation from local to principal components (2–3 pairs of
/// both ends' translations and rotations) for the angle with sine `s` and
/// cosine `c`.
fn principal_rotation(s: f64, c: f64) -> Mat12 {
    let mut r = Mat12::identity();
    for b in [1, 4, 7, 10] {
        r[(b, b)] = c;
        r[(b, b + 1)] = s;
        r[(b + 1, b)] = -s;
        r[(b + 1, b + 1)] = c;
    }
    r
}

impl ElemLoads {
    /// The loads with their 2–3 components in the principal axes at angle
    /// (`s`, `c`) = (sin α, cos α).
    fn to_principal(&self, s: f64, c: f64) -> ElemLoads {
        let split = |dir: usize, v: f64| -> [(usize, f64); 2] {
            match dir {
                1 => [(1, c * v), (2, -s * v)],
                2 => [(1, s * v), (2, c * v)],
                _ => [(dir, v), (dir, 0.0)],
            }
        };
        let mut out = ElemLoads { thermal_force: self.thermal_force, ..Default::default() };
        for d in &self.dist {
            let (a, b) = (split(d.dir, d.wa), split(d.dir, d.wb));
            for k in 0..2 {
                if a[k].1 != 0.0 || b[k].1 != 0.0 {
                    out.dist.push(DistLoad { dir: a[k].0, a: d.a, b: d.b, wa: a[k].1, wb: b[k].1 });
                }
            }
        }
        for (src, dst) in [(&self.point, &mut out.point), (&self.moment, &mut out.moment)] {
            for p in src {
                for (dir, v) in split(p.dir, p.p) {
                    if v != 0.0 {
                        dst.push(PointLoad { dir, x: p.x, p: v });
                    }
                }
            }
        }
        let turn = |k: [f64; 2]| [c * k[0] + s * k[1], -s * k[0] + c * k[1]];
        out.curvature = turn(self.curvature);
        out.curvature_strain = turn(self.curvature_strain);
        out
    }
}

/// Linearly varying distributed load along local direction `dir` (0, 1, 2)
/// between absolute positions `a` and `b` measured from joint i.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DistLoad {
    pub dir: usize,
    pub a: f64,
    pub b: f64,
    pub wa: f64,
    pub wb: f64,
}

impl DistLoad {
    fn w(&self, s: f64) -> f64 {
        if self.b > self.a { self.wa + (self.wb - self.wa) * (s - self.a) / (self.b - self.a) } else { self.wa }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointLoad {
    pub dir: usize,
    pub x: f64,
    pub p: f64,
}

/// All span loads on one element for one load case, in local axes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ElemLoads {
    pub dist: Vec<DistLoad>,
    pub point: Vec<PointLoad>,
    /// Concentrated moments: `dir` is the local axis (0, 1, 2) they turn
    /// about (right-hand rule), `p` the moment.
    pub moment: Vec<PointLoad>,
    /// E·A·α·ΔT summed over the applied temperature loads.
    pub thermal_force: f64,
    /// Free (thermal) curvature of the flexible part from temperature
    /// gradients: [d²u2/ds², d²u3/ds²] (α·ΔT/h with the sign of the bend).
    pub curvature: [f64; 2],
    /// Imposed curvature strain [d²u2/ds², d²u3/ds²] (frame strain loads):
    /// the same everywhere along the member, also on a tapered one (where
    /// `curvature` follows the depth, as α·ΔT/h does).
    pub curvature_strain: [f64; 2],
}

impl ElemLoads {
    pub fn is_empty(&self) -> bool {
        self.dist.is_empty() && self.point.is_empty() && self.moment.is_empty() && self.thermal_force == 0.0 && self.curvature == [0.0; 2] && self.curvature_strain == [0.0; 2]
    }

    /// Σ of the concentrated moments about local axis `dir` in [lo, hi]
    /// (those at `hi` only when `closed`).
    fn moments(&self, dir: usize, lo: f64, hi: f64, closed: bool) -> f64 {
        self.moment.iter().filter(|m| m.dir == dir && m.x >= lo && (m.x < hi || (closed && m.x <= hi))).map(|m| m.p).sum()
    }

    /// ∫ q_dir(s)·g(s) ds over [lo, hi] plus Σ P·g(x) for point loads in the range.
    /// Point loads at `hi` are included only when `closed` is set.
    fn integrate(&self, dir: usize, lo: f64, hi: f64, closed: bool, g: impl Fn(f64) -> f64) -> f64 {
        let mut total = 0.0;
        for d in self.dist.iter().filter(|d| d.dir == dir) {
            let a = d.a.max(lo);
            let b = d.b.min(hi);
            if b > a {
                total += gauss3(a, b, |s| d.w(s) * g(s));
            }
        }
        for p in self.point.iter().filter(|p| p.dir == dir) {
            if p.x >= lo && (p.x < hi || (closed && p.x <= hi)) {
                total += p.p * g(p.x);
            }
        }
        total
    }
}

/// Three-point Gauss–Legendre rule; exact for polynomials up to degree 5.
fn gauss3(a: f64, b: f64, f: impl Fn(f64) -> f64) -> f64 {
    let h = 0.5 * (b - a);
    let c = 0.5 * (a + b);
    let r = 0.6f64.sqrt();
    h * (5.0 / 9.0 * f(c - h * r) + 8.0 / 9.0 * f(c) + 5.0 / 9.0 * f(c + h * r))
}

/// Local axes as rows of a rotation matrix (global → local).
///
/// Local 1 runs from joint i to joint j. For non-vertical members local 2 lies
/// in the vertical plane through local 1 with an upward component; for vertical
/// members local 2 is global +X. `angle` (degrees) then rotates axes 2 and 3
/// about axis 1.
pub fn local_axes(pi: [f64; 3], pj: [f64; 3], angle_deg: f64) -> Option<Matrix3<f64>> {
    let d = Vector3::from(pj) - Vector3::from(pi);
    let len = d.norm();
    if len <= 0.0 || !len.is_finite() {
        return None;
    }
    let e1 = d / len;
    let horizontal = (e1.x * e1.x + e1.y * e1.y).sqrt();
    let (e2, e3) = if horizontal < 1.0e-3 {
        let e3 = e1.cross(&Vector3::x()).normalize();
        (e3.cross(&e1), e3)
    } else {
        let e3 = e1.cross(&Vector3::z()).normalize();
        (e3.cross(&e1), e3)
    };
    let (s, c) = angle_deg.to_radians().sin_cos();
    let r2 = e2 * c + e3 * s;
    let r3 = -e2 * s + e3 * c;
    Some(Matrix3::from_rows(&[e1.transpose(), r2.transpose(), r3.transpose()]))
}

#[derive(Debug, Clone)]
pub struct FrameElement {
    /// Joint-to-joint length.
    pub length: f64,
    /// Rigid zone lengths at each end.
    pub rigid_i: f64,
    pub rigid_j: f64,
    pub rot: Matrix3<f64>,
    pub props: ElementProps,
    pub releases: [bool; 12],
    /// Partial-fixity springs of released components (N/m, N·m/rad; zero:
    /// fully released). A released component with a spring is joined to its
    /// joint by the spring instead of being free.
    pub release_springs: [f64; 12],
    /// Global vectors from joint i and joint j to the element's ends (rigid
    /// links), `None` when the element is on the joint line.
    pub eccentricity: Option<[[f64; 3]; 2]>,
    /// Elastic foundation (line springs) along the flexible part.
    pub foundation: Option<Foundation>,
    /// Tapered (non-prismatic) section: the properties along the element.
    /// `props` then hold their means over the flexible part, and changing
    /// them (the direct analysis method's factors) scales the whole profile.
    pub varying: Option<std::sync::Arc<VaryingSection>>,
}

impl FrameElement {
    pub fn flex_length(&self) -> f64 {
        self.length - self.rigid_i - self.rigid_j
    }

    fn has_offsets(&self) -> bool {
        self.rigid_i > 0.0 || self.rigid_j > 0.0
    }

    /// Joint DOFs (global) → element end DOFs (local) for all 12 DOFs: the
    /// rotation, and for an eccentric element the rigid links before it.
    pub fn transformation(&self) -> Mat12 {
        let mut t = Mat12::zeros();
        for b in 0..4 {
            t.fixed_view_mut::<3, 3>(3 * b, 3 * b).copy_from(&self.rot);
        }
        if let Some(ecc) = &self.eccentricity {
            // u_end = u_joint − r × θ_joint: the translation rows of each end
            // get −R·[r]× in their rotation columns.
            for (n, r) in ecc.iter().enumerate() {
                let skew = Mat3::new(0.0, -r[2], r[1], r[2], 0.0, -r[0], -r[1], r[0], 0.0);
                t.fixed_view_mut::<3, 3>(6 * n, 6 * n + 3).copy_from(&(-(self.rot * skew)));
            }
        }
        t
    }

    /// Elastic + geometric stiffness of the flexible part (length `flex_length`).
    /// `axial` is the axial force, tension positive.
    fn flexible_stiffness(&self, axial: f64) -> Mat12 {
        self.span_stiffness(self.rigid_i, self.length - self.rigid_j, axial)
    }

    /// Fixed-end forces of the flexible part, in flexible-end coordinates.
    fn flexible_fixed_end_forces(&self, loads: &ElemLoads) -> Vec12 {
        self.span_fixed_end_forces(loads, self.rigid_i, self.length - self.rigid_j, self.rigid_j <= 0.0)
    }

    /// Elastic + geometric stiffness of the span [a, b] (positions from
    /// joint i) of the flexible part.
    fn span_stiffness(&self, a: f64, b: f64, axial: f64) -> Mat12 {
        match &self.varying {
            None if self.props.principal_angle != 0.0 => {
                let (s, c) = self.props.principal_angle.sin_cos();
                let r = principal_rotation(s, c);
                r.transpose() * span_stiffness(&self.props, b - a, axial) * r
            }
            None => span_stiffness(&self.props, b - a, axial),
            Some(v) => self.varying_span_stiffness(v, a, b, axial),
        }
    }

    /// Fixed-end forces of the span [a, b]; loads at `b` count when `closed`.
    fn span_fixed_end_forces(&self, loads: &ElemLoads, a: f64, b: f64, closed: bool) -> Vec12 {
        match &self.varying {
            None if self.props.principal_angle != 0.0 => {
                let (s, c) = self.props.principal_angle.sin_cos();
                let f = span_fixed_end_forces(&self.props, &loads.to_principal(s, c), a, b, b - a, closed);
                principal_rotation(s, c).transpose() * f
            }
            None => span_fixed_end_forces(&self.props, loads, a, b, b - a, closed),
            Some(v) => self.varying_fixed_end_forces(v, loads, a, b, closed),
        }
    }

    /// Kinematic map from joint DOFs to flexible-end DOFs (local axes).
    fn offset_transform(&self) -> Mat12 {
        let mut t = Mat12::identity();
        t[(1, 5)] = self.rigid_i;
        t[(2, 4)] = -self.rigid_i;
        t[(7, 11)] = -self.rigid_j;
        t[(8, 10)] = self.rigid_j;
        t
    }

    /// Joint reactions (on the element) from loads that sit on the rigid zones.
    fn rigid_zone_forces(&self, loads: &ElemLoads) -> Vec12 {
        let mut f = Vec12::zeros();
        let l = self.length;
        let zones = [(0usize, 0.0, self.rigid_i, false, 0.0), (6usize, l - self.rigid_j, l, true, l)];
        for (base, lo, hi, closed, origin) in zones {
            if hi <= lo {
                continue;
            }
            for d in 0..3 {
                f[base + d] -= loads.integrate(d, lo, hi, closed, |_| 1.0);
            }
            f[base + 4] += loads.integrate(2, lo, hi, closed, |s| s - origin);
            f[base + 5] -= loads.integrate(1, lo, hi, closed, |s| s - origin);
            for d in 0..3 {
                f[base + 3 + d] -= loads.moments(d, lo, hi, closed);
            }
        }
        f
    }

    /// Stiffness and fixed-end forces at the joints, in local axes.
    pub fn local_matrices(&self, axial: f64, loads: &ElemLoads) -> (Mat12, Vec12) {
        let (mut k, mut f) = match &self.foundation {
            None => {
                let k = self.flexible_stiffness(axial);
                (k, if loads.is_empty() { Vec12::zeros() } else { self.flexible_fixed_end_forces(loads) })
            }
            Some(fd) => foundation::condense_chain(&self.chain(fd, axial, loads), None),
        };
        condense(&mut k, &mut f, &self.releases, &self.release_springs);
        if self.has_offsets() {
            let t = self.offset_transform();
            k = t.transpose() * k * t;
            f = t.transpose() * f;
            if !loads.is_empty() {
                f += self.rigid_zone_forces(loads);
            }
        }
        (k, f)
    }

    pub fn global_stiffness(&self, axial: f64) -> Mat12 {
        let (k, _) = self.local_matrices(axial, &ElemLoads::default());
        let t = self.transformation();
        t.transpose() * k * t
    }

    /// Section forces [P, V2, V3, T, M2, M3] at distance `x` from joint i.
    pub fn section_forces(&self, end: &Vec12, loads: &ElemLoads, x: f64) -> [f64; 6] {
        let sum = |d: usize| loads.integrate(d, 0.0, x, true, |_| 1.0);
        let arm = |d: usize| loads.integrate(d, 0.0, x, true, |s| x - s);
        let mom = |d: usize| loads.moments(d, 0.0, x, true);
        [
            -(end[0] + sum(0)),
            -(end[1] + sum(1)),
            -(end[2] + sum(2)),
            -(end[3] + mom(0)),
            -(end[4] + x * end[2] + arm(2) + mom(1)),
            -(end[5] - x * end[1] - arm(1) + mom(2)),
        ]
    }

    /// Global translations at each station, from the joint translations and the
    /// bending curvature M/EI (shear deformation is neglected for display).
    pub fn deflections(&self, end: &Vec12, loads: &ElemLoads, u_local: &Vec12, stations: &[f64]) -> Vec<[f64; 3]> {
        const N: usize = 64;
        let l = self.length;
        let h = l / N as f64;
        let lo = self.rigid_i;
        let hi = l - self.rigid_j;
        let curvature = |x: f64| -> (f64, f64) {
            if x < lo - 1e-12 || x > hi + 1e-12 {
                return (0.0, 0.0);
            }
            let s = self.section_forces(end, loads, x);
            // Elastic curvature M/EI plus the free thermal curvature.
            let (k3, k2) = self.props_at(x).curvatures(s[4], s[5]);
            let k3 = k3 + self.curvature_at(loads.curvature[0], x, 0) + loads.curvature_strain[0];
            let k2 = k2 + self.curvature_at(loads.curvature[1], x, 1) + loads.curvature_strain[1];
            (k3, k2)
        };
        // Double integration of curvature with the trapezoidal rule.
        let mut dv = vec![0.0; N + 1];
        let mut dw = vec![0.0; N + 1];
        let (mut sv, mut sw) = (0.0, 0.0);
        let mut prev = curvature(0.0);
        for k in 1..=N {
            let cur = curvature(k as f64 * h);
            let (sv0, sw0) = (sv, sw);
            sv += 0.5 * h * (prev.0 + cur.0);
            sw += 0.5 * h * (prev.1 + cur.1);
            dv[k] = dv[k - 1] + 0.5 * h * (sv0 + sv);
            dw[k] = dw[k - 1] + 0.5 * h * (sw0 + sw);
            prev = cur;
        }
        let interp = |arr: &[f64], x: f64| {
            let t = (x / h).clamp(0.0, N as f64);
            let k = (t.floor() as usize).min(N - 1);
            let r = t - k as f64;
            arr[k] * (1.0 - r) + arr[k + 1] * r
        };
        let (ui, uj) = (Vector3::new(u_local[0], u_local[1], u_local[2]), Vector3::new(u_local[6], u_local[7], u_local[8]));
        let cv = (uj.y - ui.y - dv[N]) / l;
        let cw = (uj.z - ui.z - dw[N]) / l;
        stations
            .iter()
            .map(|&x| {
                let t = x / l;
                let local = Vector3::new(
                    ui.x + (uj.x - ui.x) * t,
                    ui.y + cv * x + interp(&dv, x),
                    ui.z + cw * x + interp(&dw, x),
                );
                let g = self.rot.transpose() * local;
                [g.x, g.y, g.z]
            })
            .collect()
    }
}

/// Elastic + geometric stiffness of a span of length `l` (local axes).
fn span_stiffness(p: &ElementProps, l: f64, axial: f64) -> Mat12 {
    let mut k = Mat12::zeros();
    let a = p.ea / l;
    k[(0, 0)] = a;
    k[(6, 6)] = a;
    k[(0, 6)] = -a;
    k[(6, 0)] = -a;
    let t = p.gj / l;
    k[(3, 3)] = t;
    k[(9, 9)] = t;
    k[(3, 9)] = -t;
    k[(9, 3)] = -t;
    bending_block(&mut k, [1, 5, 7, 11], p.ei33, p.gas2, l, 1.0);
    bending_block(&mut k, [2, 4, 8, 10], p.ei22, p.gas3, l, -1.0);
    if axial != 0.0 {
        geometric_block(&mut k, [1, 5, 7, 11], axial, l, 1.0);
        geometric_block(&mut k, [2, 4, 8, 10], axial, l, -1.0);
    }
    k
}

/// Fixed-end forces (forces on the element at its ends, local axes) of a
/// flexible span of length `lf` from `ai` to `hi` (positions of the loads):
/// point loads at `hi` count only when `closed`.
fn span_fixed_end_forces(props: &ElementProps, loads: &ElemLoads, ai: f64, hi: f64, lf: f64, closed: bool) -> Vec12 {
    let mut f = Vec12::zeros();
    let int = |dir: usize, g: &dyn Fn(f64) -> f64| loads.integrate(dir, ai, hi, closed, |s| g(s - ai));

    f[0] = -int(0, &|s| (lf - s) / lf);
    f[6] = -int(0, &|s| s / lf);
    f[0] += loads.thermal_force;
    f[6] -= loads.thermal_force;
    // Concentrated torques: shared like an axial point load.
    for m in loads.moment.iter().filter(|m| m.dir == 0 && m.x >= ai && (m.x < hi || (closed && m.x <= hi))) {
        let s = m.x - ai;
        f[3] -= m.p * (lf - s) / lf;
        f[9] -= m.p * s / lf;
    }

    // Bending in the plane of local direction `dir` (1: u2 with r3, 2: u3
    // with −r2): concentrated moments in the plane's own sign (about 3, or
    // about −2) and the free curvature d²u/ds².
    let plane = |dir: usize, ei: f64, gas: f64| -> [f64; 4] {
        if ei <= 0.0 {
            return [0.0; 4];
        }
        let (maxis, msign) = if dir == 1 { (2, 1.0) } else { (1, -1.0) };
        let moments: Vec<(f64, f64)> = loads
            .moment
            .iter()
            .filter(|m| m.dir == maxis && m.x >= ai && (m.x < hi || (closed && m.x <= hi)))
            .map(|m| (m.x - ai, msign * m.p))
            .collect();
        let kappa = loads.curvature[dir - 1] + loads.curvature_strain[dir - 1];
        let shear = |a: f64| if gas > 0.0 { a / gas } else { 0.0 };
        // Cantilever fixed at i: tip displacement and rotation due to span
        // loads, concentrated moments (M at a: θ = M·a/EI, v = M·a·(L − a/2)/EI)
        // and the free curvature (θ = κ·L, v = κ·L²/2).
        let mut v_load = int(dir, &|a| a * a * (3.0 * lf - a) / (6.0 * ei) + shear(a));
        let mut th_load = int(dir, &|a| a * a / (2.0 * ei));
        for &(a, m) in &moments {
            v_load += m * a * (lf - a / 2.0) / ei;
            th_load += m * a / ei;
        }
        v_load += kappa * lf * lf / 2.0;
        th_load += kappa * lf;
        let f11 = lf.powi(3) / (3.0 * ei) + shear(lf);
        let f12 = lf * lf / (2.0 * ei);
        let f22 = lf / ei;
        let det = f11 * f22 - f12 * f12;
        let vj = -(f22 * v_load - f12 * th_load) / det;
        let mj = -(-f12 * v_load + f11 * th_load) / det;
        let total = int(dir, &|_| 1.0);
        let moment = int(dir, &|a| a) + moments.iter().map(|m| m.1).sum::<f64>();
        [-vj - total, -mj - vj * lf - moment, vj, mj]
    };
    let [vi, mi, vj, mj] = plane(1, props.ei33, props.gas2);
    f[1] = vi;
    f[5] = mi;
    f[7] = vj;
    f[11] = mj;
    let [vi, mi, vj, mj] = plane(2, props.ei22, props.gas3);
    f[2] = vi;
    f[4] = -mi;
    f[8] = vj;
    f[10] = -mj;
    f
}

fn bending_block(k: &mut Mat12, idx: [usize; 4], ei: f64, gas: f64, l: f64, s: f64) {
    if ei <= 0.0 {
        return;
    }
    let phi = if gas > 0.0 { 12.0 * ei / (gas * l * l) } else { 0.0 };
    let c = ei / (l * l * l * (1.0 + phi));
    let m = [
        [12.0, 6.0 * l * s, -12.0, 6.0 * l * s],
        [6.0 * l * s, (4.0 + phi) * l * l, -6.0 * l * s, (2.0 - phi) * l * l],
        [-12.0, -6.0 * l * s, 12.0, -6.0 * l * s],
        [6.0 * l * s, (2.0 - phi) * l * l, -6.0 * l * s, (4.0 + phi) * l * l],
    ];
    for a in 0..4 {
        for b in 0..4 {
            k[(idx[a], idx[b])] += c * m[a][b];
        }
    }
}

/// Consistent geometric stiffness of a beam-column (cubic shape functions).
fn geometric_block(k: &mut Mat12, idx: [usize; 4], p: f64, l: f64, s: f64) {
    let c = p / (30.0 * l);
    let m = [
        [36.0, 3.0 * l * s, -36.0, 3.0 * l * s],
        [3.0 * l * s, 4.0 * l * l, -3.0 * l * s, -l * l],
        [-36.0, -3.0 * l * s, 36.0, -3.0 * l * s],
        [3.0 * l * s, -l * l, -3.0 * l * s, 4.0 * l * l],
    ];
    for a in 0..4 {
        for b in 0..4 {
            k[(idx[a], idx[b])] += c * m[a][b];
        }
    }
}

/// Static condensation of released DOFs, applied to the stiffness and the
/// fixed-end force vector together. Released rows/columns end up exactly
/// zero, unless the component has a partial-fixity spring `ks > 0`.
///
/// Partial fixity: the element end DOF c becomes an internal DOF joined to
/// the joint DOF by the spring. Condensing that internal DOF out of the
/// element + spring system gives, with d = K_cc + ks,
///   K'_ij = K_ij − K_ic·K_cj/d,   f'_i = f_i − K_ic·f_c/d   (i, j ≠ c)
///   K'_ic = K_ic·ks/d,  K'_cc = K_cc·ks/d,  f'_c = f_c·ks/d,
/// which is exactly the full release's update with d in place of K_cc
/// (applied to every row and column, c included). ks → 0 gives the release,
/// ks → ∞ the rigid connection. Several components are condensed one after
/// another, as an elimination of the internal DOFs in turn.
fn condense(k: &mut Mat12, f: &mut Vec12, released: &[bool; 12], springs: &[f64; 12]) {
    if !released.iter().any(|&r| r) {
        return;
    }
    let scale = (0..12).map(|i| k[(i, i)].abs()).fold(0.0, f64::max);
    for c in (0..12).filter(|&c| released[c]) {
        let ks = springs[c];
        if ks > 0.0 {
            let d = k[(c, c)] + ks;
            let col: Vec12 = k.column(c).into_owned();
            let fc = f[c];
            for i in 0..12 {
                f[i] -= col[i] * fc / d;
                for j in 0..12 {
                    k[(i, j)] -= col[i] * col[j] / d;
                }
            }
            continue;
        }
        let kcc = k[(c, c)];
        if kcc.abs() > 1.0e-12 * scale {
            let col: Vec12 = k.column(c).into_owned();
            let fc = f[c];
            for i in 0..12 {
                f[i] -= col[i] * fc / kcc;
                for j in 0..12 {
                    k[(i, j)] -= col[i] * col[j] / kcc;
                }
            }
        }
        for i in 0..12 {
            k[(i, c)] = 0.0;
            k[(c, i)] = 0.0;
        }
        f[c] = 0.0;
    }
    // Remove round-off left behind by the condensation.
    for v in k.iter_mut() {
        if v.abs() < 1.0e-13 * scale {
            *v = 0.0;
        }
    }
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
    fn stiffness_is_symmetric_and_rigid_body_free() {
        let mut e = element(4.0);
        e.props.gas2 = 5e8;
        e.rot = local_axes([0.0, 0.0, 0.0], [3.0, 2.0, 1.0], 30.0).unwrap();
        let k = e.global_stiffness(-1e5);
        assert!((k - k.transpose()).abs().max() < 1e-6 * k.abs().max());
        // A rigid translation produces no force (geometric terms included).
        let mut u = Vec12::zeros();
        for b in [0, 6] {
            u[b] = 1.0;
            u[b + 1] = -2.0;
            u[b + 2] = 0.5;
        }
        assert!((k * u).norm() < 1e-6 * k.abs().max());
    }

    #[test]
    fn local_axes_conventions() {
        // Horizontal beam along X: local 2 is +Z, local 3 is -Y.
        let r = local_axes([0.0; 3], [5.0, 0.0, 0.0], 0.0).unwrap();
        assert!((r.row(1) - Vector3::z().transpose()).norm() < 1e-12);
        assert!((r.row(2) + Vector3::y().transpose()).norm() < 1e-12);
        // Vertical column: local 2 is +X.
        let r = local_axes([0.0; 3], [0.0, 0.0, 3.0], 0.0).unwrap();
        assert!((r.row(1) - Vector3::x().transpose()).norm() < 1e-12);
    }

    #[test]
    fn eccentric_stiffness_is_rigid_body_free() {
        // Rigid links of different length at each end, inclined member, P-Delta terms.
        let (ri, rj) = ([0.1, -0.2, 0.3], [0.0, 0.25, -0.15]);
        let (qi, qj) = (ri, [3.0 + rj[0], 2.0 + rj[1], 1.0 + rj[2]]);
        let mut e = element((Vector3::from(qj) - Vector3::from(qi)).norm());
        e.rot = local_axes(qi, qj, 30.0).unwrap();
        e.eccentricity = Some([ri, rj]);
        let k = e.global_stiffness(-1e5);
        assert!((k - k.transpose()).abs().max() < 1e-6 * k.abs().max());
        // A rigid rotation of the joints (θ about an axis through the origin,
        // u = θ × p at each joint) is a rigid motion of the eccentric element too.
        let theta = Vector3::new(0.01, -0.02, 0.015);
        let p = [Vector3::new(0.0, 0.0, 0.0), Vector3::new(3.0, 2.0, 1.0)];
        let mut u = Vec12::zeros();
        for (n, pn) in p.iter().enumerate() {
            let v = theta.cross(pn);
            for d in 0..3 {
                u[6 * n + d] = v[d];
                u[6 * n + 3 + d] = theta[d];
            }
        }
        let kel = e.global_stiffness(0.0);
        assert!((kel * u).norm() < 1e-6 * kel.abs().max(), "{}", (kel * u).norm());
    }

    #[test]
    fn uniform_load_fixed_end_forces() {
        let l = 6.0;
        let q = -10.0;
        let e = element(l);
        let loads = ElemLoads { dist: vec![DistLoad { dir: 1, a: 0.0, b: l, wa: q, wb: q }], ..Default::default() };
        let (_, f) = e.local_matrices(0.0, &loads);
        assert!((f[1] + q * l / 2.0).abs() < 1e-9);
        assert!((f[5] + q * l * l / 12.0).abs() < 1e-9);
        assert!((f[11] - q * l * l / 12.0).abs() < 1e-9);
    }

    #[test]
    fn released_end_gives_propped_cantilever() {
        // Fixed at i, moment released at j: M_i = qL²/8 for a uniform load.
        let l = 5.0;
        let q = -4.0;
        let mut e = element(l);
        e.releases[11] = true;
        let loads = ElemLoads { dist: vec![DistLoad { dir: 1, a: 0.0, b: l, wa: q, wb: q }], ..Default::default() };
        let (_, f) = e.local_matrices(0.0, &loads);
        assert!((f[5] + q * l * l / 8.0).abs() < 1e-9);
        assert!(f[11].abs() < 1e-12);
        assert!((f[7] + 3.0 * q * l / 8.0).abs() < 1e-9);
    }
}
