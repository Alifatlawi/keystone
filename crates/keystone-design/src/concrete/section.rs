//! Biaxial axial-force / moment interaction of reinforced-concrete column
//! sections by strain compatibility (ACI 318-19 22.2, 22.4, 21.2.2).
//!
//! Section coordinates: y along local 2 (section depth), z along local 3
//! (width), origin at the centroid. Forces are compression positive. The
//! resultant moments follow the analysis convention for the positive face:
//! M3 = Σ F·y (compression on the +2 side gives positive M3, as in a
//! sagging beam) and M2 = −Σ F·z.
//!
//! A neutral axis is described by the direction θ of its compression side,
//! n = (cos θ, sin θ) in (y, z), and the depth c from the extreme compression
//! fibre. The strain varies linearly with u = n·p, reaching εcu = 0.003 at
//! the extreme fibre. Concrete carries 0.85·f'c over the depth a = β1·c
//! (22.2.2.4.1); the compressed region is integrated exactly (polygon
//! clipping for rectangles, the circular segment for circles), and each bar
//! carries Es·ε limited to ±fy, less 0.85·f'c when it lies in the stress block.
//!
//! The factored surface is φ(εt)·(Pn, Mn2, Mn3), φ from the net tensile
//! strain in the extreme tension bar, with the axial capacity cut off at
//! φ·Pn,max (22.4.2.1).
//!
//! Capacity ratio (radial method): the demand (Pu, Mu2, Mu3) defines a ray
//! from the origin of the (P, M2, M3) space. The ratio is |D| / |C| where C
//! is the point where the ray leaves the factored surface; the ratio is the
//! same for any scaling of the axes, so P and M are normalised by f'c·Ag and
//! f'c·Ag·h only for numerical conditioning. The surface is meshed over
//! (θ, c) with c = h·s/(1 − s), s ∈ [0, 1] (s = 0 is pure tension, s = 1 pure
//! compression), the ray is intersected with the triangulated mesh and the
//! hit is then refined with Gauss–Newton iterations on (θ, s) against the
//! exact surface, so the ratio is that of the strain-compatibility surface,
//! not of the facets. The cut-off at φPn,max gives ratio ≥ Pu/(φPn,max).

use super::aci318::params::{ConcreteMaterial, Confinement, EPS_CU, ES, PHI_TENSION, phi_from_strain};
use crate::concrete::en1992::Ec2Material;
use serde::Serialize;
use std::f64::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum ColumnShape {
    /// Depth `h` along local 2 and width `b` along local 3.
    Rectangle {
        h: f64,
        b: f64,
    },
    Circle {
        d: f64,
    },
}

/// Stress–strain rules of the section resultants.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum SectionLaw {
    /// ACI 318-19 (22.2, 21.2.2): rectangular block 0.85·f'c over β1·c,
    /// εcu = 0.003, steel at ±fy, φ from the net tensile strain and the
    /// φPn,max cut-off (22.4.2.1).
    Aci,
    /// EN 1992-1-1 (6.1, Figure 6.1): parabola-rectangle diagram with
    /// fcd (3.1.7(1)), steel at ±fyd, strains pivoting about εcu2 at the
    /// extreme fibre or εc2 at (1 − εc2/εcu2)·h when the whole section is
    /// compressed; no strength reduction factor (φ = 1). See [`crate::concrete::en1992::section`].
    Ec2(Ec2Material),
}

/// Column cross-section with its longitudinal bars.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ColumnSection {
    pub shape: ColumnShape,
    /// Bar centres (y, z), m.
    pub bars: Vec<[f64; 2]>,
    /// Area of one bar, m².
    pub bar_area: f64,
    /// ACI material (for EN 1992-1-1 sections: f'c = fck, fy = fyk, used to
    /// normalise the surface only).
    pub mat: ConcreteMaterial,
    pub confinement: Confinement,
    pub law: SectionLaw,
}

/// Nominal resultants at one neutral-axis position.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct InteractionPoint {
    pub theta: f64,
    /// Neutral-axis depth, m (infinite for pure compression, 0 for pure tension).
    pub c: f64,
    /// Nominal axial strength (compression positive), N, and moments, N·m.
    pub pn: f64,
    pub mn2: f64,
    pub mn3: f64,
    /// Net tensile strain in the extreme tension bar (negative when all bars are compressed).
    pub eps_t: f64,
    pub phi: f64,
}

impl InteractionPoint {
    /// φ·(Pn, Mn2, Mn3).
    pub fn factored(&self) -> [f64; 3] {
        [self.phi * self.pn, self.phi * self.mn2, self.phi * self.mn3]
    }
}

/// Area and centroid of the part of the closed polygon with n·p ≥ u0.
fn clipped_polygon(poly: &[[f64; 2]], n: [f64; 2], u0: f64) -> (f64, [f64; 2]) {
    let u = |p: [f64; 2]| n[0] * p[0] + n[1] * p[1];
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(poly.len() + 2);
    for k in 0..poly.len() {
        let p = poly[k];
        let q = poly[(k + 1) % poly.len()];
        let (up, uq) = (u(p) - u0, u(q) - u0);
        if up >= 0.0 {
            out.push(p);
        }
        if (up >= 0.0) != (uq >= 0.0) {
            let t = up / (up - uq);
            out.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
        }
    }
    let (mut a2, mut cy, mut cz) = (0.0, 0.0, 0.0);
    for k in 0..out.len() {
        let p = out[k];
        let q = out[(k + 1) % out.len()];
        let cross = p[0] * q[1] - q[0] * p[1];
        a2 += cross;
        cy += (p[0] + q[0]) * cross;
        cz += (p[1] + q[1]) * cross;
    }
    if a2.abs() <= 0.0 {
        return (0.0, [0.0, 0.0]);
    }
    let area = a2 / 2.0;
    (area.abs(), [cy / (3.0 * a2), cz / (3.0 * a2)])
}

/// Area and centroid distance (from the centre, along n) of the circular
/// segment of radius r beyond the chord at distance `u0` from the centre.
fn circular_segment(r: f64, u0: f64) -> (f64, f64) {
    if u0 >= r {
        return (0.0, 0.0);
    }
    if u0 <= -r {
        return (PI * r * r, 0.0);
    }
    // Half-angle α of the chord: cos α = u0/r.
    let alpha = (u0 / r).acos();
    let area = r * r * (alpha - alpha.sin() * alpha.cos());
    let centroid = 2.0 * r * alpha.sin().powi(3) / (3.0 * (alpha - alpha.sin() * alpha.cos()));
    (area, centroid)
}

impl ColumnSection {
    /// Rectangular section with `n3` bars on each face normal to local 2
    /// and `n2` bars on each face normal to local 3 (corners shared), bar
    /// centres at `cover` from the faces.
    #[allow(clippy::too_many_arguments)]
    pub fn rectangular(
        h: f64,
        b: f64,
        cover: f64,
        n3: usize,
        n2: usize,
        bar_area: f64,
        mat: ConcreteMaterial,
        confinement: Confinement,
    ) -> Self {
        let (yh, zh) = (h / 2.0 - cover, b / 2.0 - cover);
        let mut bars = Vec::new();
        let n3 = n3.max(2);
        let n2 = n2.max(2);
        for k in 0..n3 {
            let z = -zh + 2.0 * zh * k as f64 / (n3 - 1) as f64;
            bars.push([yh, z]);
            bars.push([-yh, z]);
        }
        for k in 1..n2 - 1 {
            let y = -yh + 2.0 * yh * k as f64 / (n2 - 1) as f64;
            bars.push([y, zh]);
            bars.push([y, -zh]);
        }
        Self {
            shape: ColumnShape::Rectangle { h, b },
            bars,
            bar_area,
            mat,
            confinement,
            law: SectionLaw::Aci,
        }
    }

    /// Circular section with `n` bars equally spaced at `cover` from the face,
    /// the first one on the +2 axis.
    pub fn circular(
        d: f64,
        cover: f64,
        n: usize,
        bar_area: f64,
        mat: ConcreteMaterial,
        confinement: Confinement,
    ) -> Self {
        let r = d / 2.0 - cover;
        let bars = (0..n)
            .map(|k| {
                let t = TAU * k as f64 / n as f64;
                [r * t.cos(), r * t.sin()]
            })
            .collect();
        Self {
            shape: ColumnShape::Circle { d },
            bars,
            bar_area,
            mat,
            confinement,
            law: SectionLaw::Aci,
        }
    }

    pub fn with_bar_area(&self, bar_area: f64) -> Self {
        Self {
            bar_area,
            ..self.clone()
        }
    }

    /// The same section with other stress–strain rules.
    pub fn with_law(self, law: SectionLaw) -> Self {
        Self { law, ..self }
    }

    pub fn gross_area(&self) -> f64 {
        match self.shape {
            ColumnShape::Rectangle { h, b } => h * b,
            ColumnShape::Circle { d } => PI * d * d / 4.0,
        }
    }

    pub fn steel_area(&self) -> f64 {
        self.bar_area * self.bars.len() as f64
    }

    pub fn steel_ratio(&self) -> f64 {
        self.steel_area() / self.gross_area()
    }

    /// Largest section dimension (normalisation length).
    pub fn size(&self) -> f64 {
        match self.shape {
            ColumnShape::Rectangle { h, b } => h.max(b),
            ColumnShape::Circle { d } => d,
        }
    }

    /// Po = 0.85·f'c·(Ag − Ast) + fy·Ast (22.4.2.2). EN 1992-1-1: the
    /// design resistance in pure compression NRd,0 = fcd·(Ac − As) + σs(εc2)·As.
    pub fn po(&self) -> f64 {
        let ast = self.steel_area();
        match self.law {
            SectionLaw::Aci => 0.85 * self.mat.fc * (self.gross_area() - ast) + self.mat.fy * ast,
            SectionLaw::Ec2(m) => m.fcd * (self.gross_area() - ast) + m.sigma_s(m.eps_c2) * ast,
        }
    }

    /// φ·Pn,max = φ·(0.80 or 0.85)·Po (22.4.2.1, φ compression-controlled).
    /// EN 1992-1-1 has no cut-off: NRd,0.
    pub fn phi_pn_max(&self) -> f64 {
        match self.law {
            SectionLaw::Aci => {
                self.confinement.phi_compression() * self.confinement.pn_max_factor() * self.po()
            }
            SectionLaw::Ec2(_) => self.po(),
        }
    }

    /// Design axial tensile strength φ·fy·Ast (22.4.3), as a positive number
    /// (EN 1992-1-1: fyd·As).
    pub fn phi_pnt(&self) -> f64 {
        match self.law {
            SectionLaw::Aci => PHI_TENSION * self.mat.fy * self.steel_area(),
            SectionLaw::Ec2(m) => m.fyd * self.steel_area(),
        }
    }

    /// Extreme-fibre coordinate along the compression direction n.
    pub(crate) fn u_max(&self, n: [f64; 2]) -> f64 {
        match self.shape {
            ColumnShape::Rectangle { h, b } => 0.5 * h * n[0].abs() + 0.5 * b * n[1].abs(),
            ColumnShape::Circle { d } => d / 2.0,
        }
    }

    /// Nominal resultants for the neutral axis (θ, c). `c = ∞` gives the
    /// uniform εcu state (pure compression), `c = 0` the uniform yield
    /// tension state (pure tension).
    pub fn point(&self, theta: f64, c: f64) -> InteractionPoint {
        if let SectionLaw::Ec2(m) = &self.law {
            return crate::concrete::en1992::section::point(self, m, theta, c);
        }
        let mat = &self.mat;
        let n = [theta.cos(), theta.sin()];
        let fy = mat.fy;
        let eps_ty = mat.eps_ty();
        let mut pn = 0.0;
        let mut sy = 0.0;
        let mut sz = 0.0;
        if c <= 0.0 {
            for b in &self.bars {
                pn -= fy * self.bar_area;
                sy -= fy * self.bar_area * b[0];
                sz -= fy * self.bar_area * b[1];
            }
            return InteractionPoint {
                theta,
                c: 0.0,
                pn,
                mn2: -sz,
                mn3: sy,
                eps_t: f64::INFINITY,
                phi: PHI_TENSION,
            };
        }
        let u_max = self.u_max(n);
        let u = |p: &[f64; 2]| n[0] * p[0] + n[1] * p[1];
        // Compression zone of the stress block.
        let (u_block, strain_at) = if c.is_finite() {
            let a = mat.beta1 * c;
            (
                u_max - a,
                Box::new(move |up: f64| EPS_CU * (up - (u_max - c)) / c) as Box<dyn Fn(f64) -> f64>,
            )
        } else {
            (
                f64::NEG_INFINITY,
                Box::new(|_: f64| EPS_CU) as Box<dyn Fn(f64) -> f64>,
            )
        };
        let (area, centroid) = match self.shape {
            ColumnShape::Rectangle { h, b } => {
                let poly = [
                    [-h / 2.0, -b / 2.0],
                    [h / 2.0, -b / 2.0],
                    [h / 2.0, b / 2.0],
                    [-h / 2.0, b / 2.0],
                ];
                if u_block <= -u_max {
                    (h * b, [0.0, 0.0])
                } else {
                    clipped_polygon(&poly, n, u_block)
                }
            }
            ColumnShape::Circle { d } => {
                let (area, dist) = circular_segment(d / 2.0, u_block.max(-d));
                (area, [dist * n[0], dist * n[1]])
            }
        };
        let cc = 0.85 * mat.fc * area;
        pn += cc;
        sy += cc * centroid[0];
        sz += cc * centroid[1];
        let mut eps_min = f64::INFINITY;
        for b in &self.bars {
            let ub = u(b);
            let eps = strain_at(ub);
            eps_min = eps_min.min(eps);
            let mut fs = (ES * eps).clamp(-fy, fy);
            if ub >= u_block {
                fs -= 0.85 * mat.fc;
            }
            let f = fs * self.bar_area;
            pn += f;
            sy += f * b[0];
            sz += f * b[1];
        }
        let eps_t = if self.bars.is_empty() {
            -EPS_CU
        } else {
            -eps_min
        };
        InteractionPoint {
            theta,
            c,
            pn,
            mn2: -sz,
            mn3: sy,
            eps_t,
            phi: phi_from_strain(eps_t, eps_ty, self.confinement),
        }
    }

    /// Point at the mesh parameter s ∈ [0, 1]: c = size·s/(1 − s).
    pub fn point_s(&self, theta: f64, s: f64) -> InteractionPoint {
        let c = if s >= 1.0 {
            f64::INFINITY
        } else if s <= 0.0 {
            0.0
        } else {
            self.size() * s / (1.0 - s)
        };
        self.point(theta, c)
    }

    /// Neutral-axis depth giving Pn = `p` for axis direction θ (bisection;
    /// `None` if p is outside the pure tension / pure compression range).
    pub fn depth_for_axial(&self, theta: f64, p: f64) -> Option<f64> {
        let (mut lo, mut hi) = (0.0, 1.0);
        if p < self.point_s(theta, 0.0).pn || p > self.point_s(theta, 1.0).pn {
            return None;
        }
        for _ in 0..200 {
            let mid = 0.5 * (lo + hi);
            if self.point_s(theta, mid).pn < p {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let s = 0.5 * (lo + hi);
        Some(self.size() * s / (1.0 - s))
    }

    /// Meshed factored surface for ray casting.
    pub fn surface(&self) -> InteractionSurface {
        InteractionSurface::new(self, SURFACE_ANGLES, SURFACE_DEPTHS)
    }
}

/// Neutral-axis directions in the mesh (a multiple of 4 keeps the
/// symmetries of rectangular and circular sections).
pub const SURFACE_ANGLES: usize = 72;
/// Depth intervals in the mesh, from pure tension to pure compression.
pub const SURFACE_DEPTHS: usize = 48;

/// Factored interaction surface sampled over (θ, s), in normalised
/// coordinates (P/(f'c·Ag), M2/(f'c·Ag·h), M3/(f'c·Ag·h)).
#[derive(Debug, Clone)]
pub struct InteractionSurface {
    section: ColumnSection,
    n_theta: usize,
    n_s: usize,
    /// Row-major (θ index, s index) normalised factored points.
    points: Vec<[f64; 3]>,
    scale_p: f64,
    scale_m: f64,
    phi_pn_max: f64,
}

/// Result of a capacity-ratio evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct CapacityRatio {
    /// Demand / capacity along the ray (≥ Pu/φPn,max under compression).
    pub ratio: f64,
    /// Factored capacity (φPn, φMn2, φMn3) where the demand ray leaves the surface.
    pub capacity: [f64; 3],
    /// Neutral-axis state at that point (`None` where the φPn,max cut-off or a pole governs).
    pub point: Option<InteractionPoint>,
    /// The φPn,max cut-off governs.
    pub axial_limit: bool,
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// Ray from the origin along `dir` against triangle (a, b, c)
/// (Möller–Trumbore). Returns (t, u, v) with the hit at a + u(b − a) + v(c − a).
fn ray_triangle(dir: [f64; 3], a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> Option<(f64, f64, f64)> {
    let e1 = sub(b, a);
    let e2 = sub(c, a);
    let p = cross(dir, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-14 {
        return None;
    }
    let inv = 1.0 / det;
    let s = [-a[0], -a[1], -a[2]];
    let u = dot(s, p) * inv;
    let tol = 1e-9;
    if u < -tol || u > 1.0 + tol {
        return None;
    }
    let q = cross(s, e1);
    let v = dot(dir, q) * inv;
    if v < -tol || u + v > 1.0 + tol {
        return None;
    }
    let t = dot(e2, q) * inv;
    (t > 0.0).then_some((t, u, v))
}

impl InteractionSurface {
    pub fn new(section: &ColumnSection, n_theta: usize, n_s: usize) -> Self {
        let scale_p = section.mat.fc * section.gross_area();
        let scale_m = scale_p * section.size();
        let mut s = Self {
            section: section.clone(),
            n_theta,
            n_s,
            points: Vec::with_capacity(n_theta * (n_s + 1)),
            scale_p,
            scale_m,
            phi_pn_max: section.phi_pn_max(),
        };
        for k in 0..n_theta {
            let theta = TAU * k as f64 / n_theta as f64;
            for j in 0..=n_s {
                let pt = section.point_s(theta, j as f64 / n_s as f64);
                s.points.push(s.normalise(pt.factored()));
            }
        }
        s
    }

    pub fn section(&self) -> &ColumnSection {
        &self.section
    }

    fn normalise(&self, v: [f64; 3]) -> [f64; 3] {
        [
            v[0] / self.scale_p,
            v[1] / self.scale_m,
            v[2] / self.scale_m,
        ]
    }

    fn denormalise(&self, v: [f64; 3]) -> [f64; 3] {
        [
            v[0] * self.scale_p,
            v[1] * self.scale_m,
            v[2] * self.scale_m,
        ]
    }

    fn mesh(&self, k: usize, j: usize) -> [f64; 3] {
        self.points[(k % self.n_theta) * (self.n_s + 1) + j]
    }

    /// Normalised factored point at continuous parameters.
    fn eval(&self, theta: f64, s: f64) -> [f64; 3] {
        self.normalise(self.section.point_s(theta, s).factored())
    }

    /// Capacity ratio of the demand (Pu compression positive, Mu2, Mu3).
    pub fn ratio(&self, pu: f64, mu2: f64, mu3: f64) -> CapacityRatio {
        // A demand without a finite value (an unstable slender column) has no capacity.
        if !(pu.is_finite() && mu2.is_finite() && mu3.is_finite()) {
            return CapacityRatio { ratio: f64::INFINITY, capacity: [0.0; 3], point: None, axial_limit: false };
        }
        let demand = self.normalise([pu, mu2, mu3]);
        let len = norm(demand);
        let axial_cap = if pu > 0.0 { pu / self.phi_pn_max } else { 0.0 };
        if len <= 0.0 {
            return CapacityRatio {
                ratio: 0.0,
                capacity: [0.0; 3],
                point: None,
                axial_limit: false,
            };
        }
        let dir = [demand[0] / len, demand[1] / len, demand[2] / len];
        let m_len = (dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        // Pure axial demand: the ray runs through a pole of the mesh.
        if m_len < 1e-12 {
            let (ratio, cap, axial_limit) = if pu > 0.0 {
                (axial_cap, self.phi_pn_max, true)
            } else {
                let pnt = self.section.phi_pnt();
                (-pu / pnt, -pnt, false)
            };
            return CapacityRatio {
                ratio,
                capacity: [cap, 0.0, 0.0],
                point: None,
                axial_limit,
            };
        }
        // 1. Linear hit on the triangulated mesh (closest exit).
        let mut best: Option<(f64, f64, f64)> = None; // (t, theta, s)
        let dth = TAU / self.n_theta as f64;
        let ds = 1.0 / self.n_s as f64;
        for k in 0..self.n_theta {
            for j in 0..self.n_s {
                let p00 = self.mesh(k, j);
                let p10 = self.mesh(k + 1, j);
                let p11 = self.mesh(k + 1, j + 1);
                let p01 = self.mesh(k, j + 1);
                let (th0, s0) = (k as f64 * dth, j as f64 * ds);
                // Triangles (00, 10, 11) and (00, 11, 01).
                let tris = [
                    (p00, p10, p11, [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]),
                    (p00, p11, p01, [(0.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
                ];
                for (a, b, c, uv) in tris {
                    if let Some((t, u, v)) = ray_triangle(dir, a, b, c) {
                        if best.is_none_or(|bst| t < bst.0) {
                            let w = 1.0 - u - v;
                            let ti = w * uv[0].0 + u * uv[1].0 + v * uv[2].0;
                            let si = w * uv[0].1 + u * uv[1].1 + v * uv[2].1;
                            best = Some((t, th0 + ti * dth, s0 + si * ds));
                        }
                    }
                }
            }
        }
        let Some((t_lin, theta0, s0)) = best else {
            // Not reachable for a closed surface around the origin; fall
            // back to the axial checks.
            return CapacityRatio {
                ratio: f64::INFINITY,
                capacity: [0.0; 3],
                point: None,
                axial_limit: false,
            };
        };
        // 2. Gauss–Newton on (θ, s): drive the components of X(θ, s)
        //    normal to the ray to zero.
        let e1 = {
            let trial = if dir[0].abs() < 0.9 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            };
            let c = cross(dir, trial);
            let l = norm(c);
            [c[0] / l, c[1] / l, c[2] / l]
        };
        let e2 = cross(dir, e1);
        let resid = |x: [f64; 3]| [dot(x, e1), dot(x, e2)];
        let (mut theta, mut s) = (theta0, s0.clamp(1e-9, 1.0 - 1e-9));
        let mut x = self.eval(theta, s);
        let mut r = resid(x);
        let scale = norm(x).max(1e-12);
        let mut converged = false;
        for _ in 0..50 {
            let rn = (r[0] * r[0] + r[1] * r[1]).sqrt();
            if rn <= 1e-11 * scale {
                converged = true;
                break;
            }
            let (ht, hs) = (1e-7, 1e-8);
            let rt = resid(self.eval(theta + ht, s));
            let s_h = if s + hs < 1.0 { hs } else { -hs };
            let rs = resid(self.eval(theta, s + s_h));
            let j = [
                [(rt[0] - r[0]) / ht, (rs[0] - r[0]) / s_h],
                [(rt[1] - r[1]) / ht, (rs[1] - r[1]) / s_h],
            ];
            let det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
            if det.abs() < 1e-300 {
                break;
            }
            let dtheta = -(j[1][1] * r[0] - j[0][1] * r[1]) / det;
            let ds_ = -(-j[1][0] * r[0] + j[0][0] * r[1]) / det;
            // Backtracking keeps the iteration on the hit's neighbourhood.
            let mut step = 1.0;
            let mut accepted = false;
            for _ in 0..30 {
                let tn = theta + step * dtheta;
                let sn = (s + step * ds_).clamp(1e-9, 1.0 - 1e-9);
                let xn = self.eval(tn, sn);
                let rnew = resid(xn);
                if (rnew[0] * rnew[0] + rnew[1] * rnew[1]).sqrt() < rn && dot(xn, dir) > 0.0 {
                    theta = tn;
                    s = sn;
                    x = xn;
                    r = rnew;
                    accepted = true;
                    break;
                }
                step *= 0.5;
            }
            if !accepted {
                break;
            }
        }
        let refined_ok = converged
            && dot(x, dir) > 0.0
            && (dot(x, dir) - t_lin).abs() <= 0.25 * t_lin
            && (theta - theta0).abs() <= 2.0 * dth;
        let (t, point) = if refined_ok {
            (dot(x, dir), Some(self.section.point_s(theta, s)))
        } else {
            (t_lin, Some(self.section.point_s(theta0, s0)))
        };
        let ratio_surface = len / t;
        let capacity = self.denormalise([dir[0] * t, dir[1] * t, dir[2] * t]);
        if axial_cap > ratio_surface {
            let k = self.phi_pn_max / pu;
            CapacityRatio {
                ratio: axial_cap,
                capacity: [self.phi_pn_max, k * mu2, k * mu3],
                point: None,
                axial_limit: true,
            }
        } else {
            CapacityRatio {
                ratio: ratio_surface,
                capacity,
                point: point.map(|mut p| {
                    p.theta = p.theta.rem_euclid(TAU);
                    p
                }),
                axial_limit: false,
            }
        }
    }
}
