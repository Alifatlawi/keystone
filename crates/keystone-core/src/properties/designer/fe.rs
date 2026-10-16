//! Saint-Venant torsion, shear centre, warping constant and shear areas of
//! an arbitrary section by finite elements: six-node (quadratic) triangles
//! on a [`Mesh`].
//!
//! **Warping function.** With twist θ' about the member axis, the axial
//! displacement is θ'·ω(y, z), where ω is harmonic with
//! ∂ω/∂n = z·n_y − y·n_z on every boundary (Saint-Venant). The weak form
//! ∫ G ∇N·∇ω dA = ∫ G ∇N·(z, −y) dA needs no condition on holes, so hollow,
//! multi-cell and open sections are all the same problem (a Prandtl stress
//! function would need an unknown constant on each hole). Then
//! J = ∫ G (y² + z²) dA − ωᵀ K ω (Pilkey, *Analysis and Design of Elastic
//! Beams*, 2002, ch. 6; the formulation of the `sectionproperties` package).
//! With quadratic elements ω = −y·z of a thin strip is represented exactly,
//! so thin walls converge with few elements across the thickness.
//!
//! **Shear centre (Trefftz).** Twist about a pole (y_p, z_p) has the warping
//! function ω_p = ω − z_p·y + y_p·z (+ c); the shear centre is the pole for
//! which ∫ E ω_p y dA = ∫ E ω_p z dA = 0, i.e.
//! y_s = (I_ωy·I_yz − I_y·I_ωz)/D, z_s = (I_z·I_ωy − I_yz·I_ωz)/D with
//! D = I_y·I_z − I_yz² (centroidal, I_y = ∫y², I_z = ∫z²). This is the
//! centre of twist of Vlasov's theory and does not depend on Poisson's ratio
//! (the elasticity shear centre differs from it by a term in ν, small for
//! steel sections). **Warping constant:** C_w = ∫ E ω_s² dA − (∫ E ω_s dA)²/A.
//!
//! **Shear areas.** For a shear force V along y in a bar with ν = 0, the
//! shear stress is τ = G ∇Ψ·V/D with ∇·(G ∇Ψ) = −E·(I_z·y − I_yz·z) and
//! G ∂Ψ/∂n = 0 on the boundary; equating the shear strain energy to
//! V²/(2·G·A_s) gives A_s,y = D² / ∫ G |∇Ψ|² dA (Pilkey ch. 6 with ν = 0;
//! Cowper's coefficients for ν = 0: 5/6 for a rectangle, 6/7 for a circle).
//!
//! All quantities are in the reference material: E and G of each triangle
//! enter as the ratios `n_e`, `n_g` to the section's material.
//!
//! **Solution.** The meshes are nested (each refinement splits every
//! triangle into four), so the quadratic spaces are nested too and the
//! coarse solution interpolates exactly into the fine one. The systems are
//! solved by conjugate gradients preconditioned with a multigrid V-cycle on
//! that hierarchy (symmetric Gauss–Seidel smoothing, exact prolongation, a
//! profile Cholesky factorisation in reverse Cuthill–McKee order on the
//! starting mesh), which takes a few tens of iterations at any refinement.
//! One node per connected part is held at zero (the Neumann problems are
//! determined up to a constant on each part).

use super::mesh::{Mesh, P};
use std::collections::{HashMap, VecDeque};

/// Six-point Gauss rule on a triangle (Dunavant 1985, degree 4): area
/// coordinates and weights (summing to 1).
const GAUSS: [([f64; 3], f64); 6] = [
    ([0.108_103_018_168_070, 0.445_948_490_915_965, 0.445_948_490_915_965], 0.223_381_589_678_011),
    ([0.445_948_490_915_965, 0.108_103_018_168_070, 0.445_948_490_915_965], 0.223_381_589_678_011),
    ([0.445_948_490_915_965, 0.445_948_490_915_965, 0.108_103_018_168_070], 0.223_381_589_678_011),
    ([0.816_847_572_980_459, 0.091_576_213_509_771, 0.091_576_213_509_771], 0.109_951_743_655_322),
    ([0.091_576_213_509_771, 0.816_847_572_980_459, 0.091_576_213_509_771], 0.109_951_743_655_322),
    ([0.091_576_213_509_771, 0.091_576_213_509_771, 0.816_847_572_980_459], 0.109_951_743_655_322),
];

/// Results in the (normalised) coordinates of the mesh, about the origin
/// (which must be the elastic centroid).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FeResult {
    pub torsion: f64,
    /// Shear centre (Trefftz).
    pub shear_centre: P,
    pub warping: f64,
    /// Shear areas for shear along y and z.
    pub shear_area: [f64; 2],
    pub elements: usize,
    pub nodes: usize,
}

/// Geometric moments of the mesh about the origin, E-weighted.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Inertia {
    pub iy: f64,
    pub iz: f64,
    pub iyz: f64,
}

struct Csr {
    start: Vec<usize>,
    col: Vec<usize>,
    val: Vec<f64>,
}

impl Csr {
    fn from_triplets(n: usize, mut t: Vec<(usize, usize, f64)>) -> Self {
        t.sort_unstable_by_key(|a| (a.0, a.1));
        let mut start = vec![0usize; n + 1];
        let mut col = Vec::with_capacity(t.len() / 3);
        let mut val: Vec<f64> = Vec::with_capacity(t.len() / 3);
        let mut row = 0;
        for (r, c, v) in t {
            while row < r {
                row += 1;
                start[row] = col.len();
            }
            if col.len() > start[r] && *col.last().unwrap() == c {
                *val.last_mut().unwrap() += v;
            } else {
                col.push(c);
                val.push(v);
            }
        }
        while row < n {
            row += 1;
            start[row] = col.len();
        }
        Self { start, col, val }
    }

    fn rows(&self) -> usize {
        self.start.len() - 1
    }

    fn mul(&self, x: &[f64], y: &mut [f64]) {
        for (r, out) in y.iter_mut().enumerate() {
            let mut s = 0.0;
            for k in self.start[r]..self.start[r + 1] {
                s += self.val[k] * x[self.col[k]];
            }
            *out = s;
        }
    }

    /// y += Aᵀ x.
    fn mul_transpose_add(&self, x: &[f64], y: &mut [f64]) {
        for (r, &xr) in x.iter().enumerate() {
            if xr == 0.0 {
                continue;
            }
            for k in self.start[r]..self.start[r + 1] {
                y[self.col[k]] += self.val[k] * xr;
            }
        }
    }

    fn diagonal(&self) -> Vec<f64> {
        (0..self.rows()).map(|r| (self.start[r]..self.start[r + 1]).find(|&k| self.col[k] == r).map_or(0.0, |k| self.val[k])).collect()
    }
}

/// Quadratic shape functions at area coordinates `l` (node order: corners,
/// then the midpoints of edges 0–1, 1–2, 2–0).
fn values(l: [f64; 3]) -> [f64; 6] {
    [l[0] * (2.0 * l[0] - 1.0), l[1] * (2.0 * l[1] - 1.0), l[2] * (2.0 * l[2] - 1.0), 4.0 * l[0] * l[1], 4.0 * l[1] * l[2], 4.0 * l[2] * l[0]]
}

/// Shape functions and their gradients at `l` of a triangle with ∇L1,
/// ∇L2, ∇L3 `g`.
fn shape(l: [f64; 3], g: &[[f64; 2]; 3]) -> ([f64; 6], [[f64; 2]; 6]) {
    let lin = |a: f64, ga: [f64; 2], b: f64, gb: [f64; 2]| [4.0 * (a * gb[0] + b * ga[0]), 4.0 * (a * gb[1] + b * ga[1])];
    let corner = |i: usize| [(4.0 * l[i] - 1.0) * g[i][0], (4.0 * l[i] - 1.0) * g[i][1]];
    let dn = [corner(0), corner(1), corner(2), lin(l[0], g[0], l[1], g[1]), lin(l[1], g[1], l[2], g[2]), lin(l[2], g[2], l[0], g[0])];
    (values(l), dn)
}

/// The quadratic elements of a linear mesh: nodes (corners first, then edge
/// midpoints) and per triangle its six nodes.
fn quadratic(mesh: &Mesh) -> (Vec<P>, Vec<[usize; 6]>) {
    let mut nodes = mesh.points.clone();
    let mut mid: HashMap<(usize, usize), usize> = HashMap::new();
    let mut elems = Vec::with_capacity(mesh.triangles.len());
    for &[a, b, c] in &mesh.triangles {
        let mut at = |u: usize, v: usize| -> usize {
            *mid.entry((u.min(v), u.max(v))).or_insert_with(|| {
                let (p, q) = (mesh.points[u], mesh.points[v]);
                nodes.push([0.5 * (p[0] + q[0]), 0.5 * (p[1] + q[1])]);
                nodes.len() - 1
            })
        };
        let (ab, bc, ca) = (at(a, b), at(b, c), at(c, a));
        elems.push([a, b, c, ab, bc, ca]);
    }
    (nodes, elems)
}

/// Area and gradients of the area coordinates of each triangle.
fn geometry(mesh: &Mesh) -> Vec<(f64, [[f64; 2]; 3])> {
    mesh.triangles
        .iter()
        .map(|&[a, b, c]| {
            let (p1, p2, p3) = (mesh.points[a], mesh.points[b], mesh.points[c]);
            let two_a = (p2[0] - p1[0]) * (p3[1] - p1[1]) - (p2[1] - p1[1]) * (p3[0] - p1[0]);
            let g = [
                [(p2[1] - p3[1]) / two_a, (p3[0] - p2[0]) / two_a],
                [(p3[1] - p1[1]) / two_a, (p1[0] - p3[0]) / two_a],
                [(p1[1] - p2[1]) / two_a, (p2[0] - p1[0]) / two_a],
            ];
            (0.5 * two_a, g)
        })
        .collect()
}

/// Connected parts of the element mesh: the smallest node of each part
/// (a corner node, so it exists at every refinement) and the part of each node.
fn components(n: usize, elems: &[[usize; 6]]) -> (Vec<usize>, Vec<usize>) {
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    for e in elems {
        for k in 1..6 {
            let (a, b) = (find(&mut parent, e[0]), find(&mut parent, e[k]));
            if a != b {
                parent[a.max(b)] = a.min(b);
            }
        }
    }
    let roots: Vec<usize> = (0..n).map(|i| find(&mut parent, i)).collect();
    let mut reps: Vec<usize> = roots.clone();
    reps.sort_unstable();
    reps.dedup();
    let index: HashMap<usize, usize> = reps.iter().enumerate().map(|(k, &r)| (r, k)).collect();
    (reps, roots.iter().map(|r| index[r]).collect())
}

/// Cholesky factorisation of a sparse SPD matrix in profile (envelope)
/// storage after a reverse Cuthill–McKee ordering.
struct Profile {
    /// perm[new] = old.
    perm: Vec<usize>,
    first: Vec<usize>,
    /// Row i holds columns first[i]..=i at start[i]..
    start: Vec<usize>,
    l: Vec<f64>,
}

impl Profile {
    fn new(k: &Csr, fixed: &[bool]) -> Self {
        let n = k.rows();
        // Reverse Cuthill–McKee, each part from a node of least degree.
        let degree: Vec<usize> = (0..n).map(|r| k.start[r + 1] - k.start[r]).collect();
        let mut order = Vec::with_capacity(n);
        let mut seen = vec![false; n];
        let mut by_degree: Vec<usize> = (0..n).collect();
        by_degree.sort_by_key(|&i| degree[i]);
        for &s in &by_degree {
            if seen[s] {
                continue;
            }
            seen[s] = true;
            let mut queue = VecDeque::from([s]);
            while let Some(v) = queue.pop_front() {
                order.push(v);
                let mut next: Vec<usize> = (k.start[v]..k.start[v + 1]).map(|q| k.col[q]).filter(|&c| !seen[c]).collect();
                next.sort_by_key(|&c| degree[c]);
                for c in next {
                    seen[c] = true;
                    queue.push_back(c);
                }
            }
        }
        order.reverse();
        let mut inv = vec![0usize; n];
        for (new, &old) in order.iter().enumerate() {
            inv[old] = new;
        }
        let mut first: Vec<usize> = (0..n).collect();
        for old in 0..n {
            if fixed[old] {
                continue;
            }
            let i = inv[old];
            for q in k.start[old]..k.start[old + 1] {
                let c = k.col[q];
                if !fixed[c] && inv[c] < first[i] {
                    first[i] = inv[c];
                }
            }
        }
        let mut start = vec![0usize; n + 1];
        for i in 0..n {
            start[i + 1] = start[i] + (i - first[i] + 1);
        }
        let mut l = vec![0.0; start[n]];
        for old in 0..n {
            let i = inv[old];
            if fixed[old] {
                l[start[i] + (i - first[i])] = 1.0;
                continue;
            }
            for q in k.start[old]..k.start[old + 1] {
                let c = k.col[q];
                let j = inv[c];
                if j <= i && !fixed[c] {
                    l[start[i] + (j - first[i])] += k.val[q];
                }
            }
        }
        // In-place factorisation, row by row.
        for i in 0..n {
            for j in first[i]..=i {
                let lo = first[i].max(first[j]);
                let mut s = l[start[i] + (j - first[i])];
                for q in lo..j {
                    s -= l[start[i] + (q - first[i])] * l[start[j] + (q - first[j])];
                }
                if j < i {
                    l[start[i] + (j - first[i])] = s / l[start[j] + (j - first[j])];
                } else {
                    l[start[i] + (i - first[i])] = s.max(f64::MIN_POSITIVE).sqrt();
                }
            }
        }
        Self { perm: order, first, start, l }
    }

    fn solve(&self, b: &[f64]) -> Vec<f64> {
        let n = self.perm.len();
        let mut y: Vec<f64> = self.perm.iter().map(|&old| b[old]).collect();
        for i in 0..n {
            let mut s = y[i];
            for j in self.first[i]..i {
                s -= self.l[self.start[i] + (j - self.first[i])] * y[j];
            }
            y[i] = s / self.l[self.start[i] + (i - self.first[i])];
        }
        for i in (0..n).rev() {
            y[i] /= self.l[self.start[i] + (i - self.first[i])];
            let yi = y[i];
            for j in self.first[i]..i {
                y[j] -= self.l[self.start[i] + (j - self.first[i])] * yi;
            }
        }
        let mut x = vec![0.0; n];
        for (new, &old) in self.perm.iter().enumerate() {
            x[old] = y[new];
        }
        x
    }
}

/// One level of the hierarchy: the quadratic elements of a mesh and its
/// stiffness matrix ∫ n_g ∇N·∇N.
struct Level {
    nodes: Vec<P>,
    elems: Vec<[usize; 6]>,
    k: Csr,
    diag: Vec<f64>,
    fixed: Vec<bool>,
    /// Interpolation from the previous (coarser) level's nodes.
    prolong: Option<Csr>,
}

/// The nested meshes and their solver.
pub(crate) struct Multigrid {
    levels: Vec<Level>,
    coarse: Profile,
    /// The node held at zero in each connected part (a corner of the
    /// starting mesh: the same index at every level).
    pins: Vec<usize>,
}

fn stiffness(mesh: &Mesh, elems: &[[usize; 6]], n: usize, n_g: &[f64]) -> Csr {
    let geo = geometry(mesh);
    let mut triplets = Vec::with_capacity(36 * elems.len());
    for (e, nodes_e) in elems.iter().enumerate() {
        let (area, g) = geo[e];
        let mut ke = [[0.0; 6]; 6];
        for &(l, w) in &GAUSS {
            let (_, dn) = shape(l, &g);
            let wa = w * area * n_g[e];
            for i in 0..6 {
                for j in 0..6 {
                    ke[i][j] += wa * (dn[i][0] * dn[j][0] + dn[i][1] * dn[j][1]);
                }
            }
        }
        for i in 0..6 {
            for j in 0..6 {
                triplets.push((nodes_e[i], nodes_e[j], ke[i][j]));
            }
        }
    }
    Csr::from_triplets(n, triplets)
}

impl Multigrid {
    /// The starting level on `mesh` with torsional stiffness ratios `n_g`.
    pub fn new(mesh: &Mesh, n_g: &[f64]) -> Self {
        let (nodes, elems) = quadratic(mesh);
        let n = nodes.len();
        let k = stiffness(mesh, &elems, n, n_g);
        let (pins, _) = components(n, &elems);
        let mut fixed = vec![false; n];
        for &p in &pins {
            fixed[p] = true;
        }
        let coarse = Profile::new(&k, &fixed);
        let diag = k.diagonal();
        Self { levels: vec![Level { nodes, elems, k, diag, fixed, prolong: None }], coarse, pins }
    }

    /// Adds the level of `fine`, which must be the last level's mesh
    /// [`Mesh::refined`].
    pub fn push(&mut self, fine: &Mesh, n_g: &[f64]) {
        let (nodes, elems) = quadratic(fine);
        let n = nodes.len();
        let k = stiffness(fine, &elems, n, n_g);
        let prev = self.levels.last().expect("a starting level");
        // Children of coarse triangle t are 4t..4t+3 with corners (in the
        // parent's area coordinates) a, ab, ca / ab, b, bc / ca, bc, c / ab, bc, ca.
        const A: [f64; 3] = [1.0, 0.0, 0.0];
        const B: [f64; 3] = [0.0, 1.0, 0.0];
        const C: [f64; 3] = [0.0, 0.0, 1.0];
        const AB: [f64; 3] = [0.5, 0.5, 0.0];
        const BC: [f64; 3] = [0.0, 0.5, 0.5];
        const CA: [f64; 3] = [0.5, 0.0, 0.5];
        let children = [[A, AB, CA], [AB, B, BC], [CA, BC, C], [AB, BC, CA]];
        let mut done = vec![false; n];
        let mut triplets = Vec::with_capacity(6 * n);
        for (t, parent) in prev.elems.iter().enumerate() {
            for (k, corners) in children.iter().enumerate() {
                let child = &elems[4 * t + k];
                let mid = |u: [f64; 3], v: [f64; 3]| [0.5 * (u[0] + v[0]), 0.5 * (u[1] + v[1]), 0.5 * (u[2] + v[2])];
                let at = [corners[0], corners[1], corners[2], mid(corners[0], corners[1]), mid(corners[1], corners[2]), mid(corners[2], corners[0])];
                for (j, &node) in child.iter().enumerate() {
                    if done[node] {
                        continue;
                    }
                    done[node] = true;
                    for (i, v) in values(at[j]).iter().enumerate() {
                        if v.abs() > 1e-14 {
                            triplets.push((node, parent[i], *v));
                        }
                    }
                }
            }
        }
        let prolong = Csr::from_triplets(n, triplets);
        let mut fixed = vec![false; n];
        for &p in &self.pins {
            fixed[p] = true;
        }
        let diag = k.diagonal();
        self.levels.push(Level { nodes, elems, k, diag, fixed, prolong: Some(prolong) });
    }

    /// Symmetric Gauss–Seidel sweeps on level `l` (forward, or backward).
    fn smooth(&self, l: usize, b: &[f64], x: &mut [f64], forward: bool) {
        let lv = &self.levels[l];
        let n = b.len();
        let mut sweep = |i: usize| {
            if lv.fixed[i] || lv.diag[i] <= 0.0 {
                return;
            }
            let mut s = b[i];
            for q in lv.k.start[i]..lv.k.start[i + 1] {
                let c = lv.k.col[q];
                if c != i {
                    s -= lv.k.val[q] * x[c];
                }
            }
            x[i] = s / lv.diag[i];
        };
        for _ in 0..2 {
            if forward {
                (0..n).for_each(&mut sweep);
            } else {
                (0..n).rev().for_each(&mut sweep);
            }
        }
    }

    /// One V-cycle for K_l x = b from x = 0.
    fn vcycle(&self, l: usize, b: &[f64]) -> Vec<f64> {
        if l == 0 {
            let mut x = self.coarse.solve(b);
            for &p in &self.pins {
                x[p] = 0.0;
            }
            return x;
        }
        let lv = &self.levels[l];
        let n = b.len();
        let mut x = vec![0.0; n];
        self.smooth(l, b, &mut x, true);
        let mut r = vec![0.0; n];
        lv.k.mul(&x, &mut r);
        for i in 0..n {
            r[i] = if lv.fixed[i] { 0.0 } else { b[i] - r[i] };
        }
        let p = lv.prolong.as_ref().expect("prolongation");
        let mut rc = vec![0.0; self.levels[l - 1].nodes.len()];
        p.mul_transpose_add(&r, &mut rc);
        for &q in &self.pins {
            rc[q] = 0.0;
        }
        let ec = self.vcycle(l - 1, &rc);
        let mut e = vec![0.0; n];
        p.mul(&ec, &mut e);
        for i in 0..n {
            if !lv.fixed[i] {
                x[i] += e[i];
            }
        }
        self.smooth(l, b, &mut x, false);
        x
    }

    /// K x = b on the finest level by multigrid-preconditioned CG.
    fn solve(&self, b: &[f64]) -> Vec<f64> {
        let top = self.levels.len() - 1;
        let lv = &self.levels[top];
        let n = b.len();
        let mut x = vec![0.0; n];
        let mut r: Vec<f64> = (0..n).map(|i| if lv.fixed[i] { 0.0 } else { b[i] }).collect();
        let norm0 = r.iter().map(|v| v * v).sum::<f64>().sqrt();
        if norm0 == 0.0 {
            return x;
        }
        let mut z = self.vcycle(top, &r);
        let mut p = z.clone();
        let mut rz: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
        let mut q = vec![0.0; n];
        for _ in 0..500 {
            lv.k.mul(&p, &mut q);
            for i in 0..n {
                if lv.fixed[i] {
                    q[i] = 0.0;
                }
            }
            let pq: f64 = p.iter().zip(&q).map(|(a, b)| a * b).sum();
            if pq <= 0.0 {
                break;
            }
            let alpha = rz / pq;
            for i in 0..n {
                x[i] += alpha * p[i];
                r[i] -= alpha * q[i];
            }
            if r.iter().map(|v| v * v).sum::<f64>().sqrt() <= 1e-12 * norm0 {
                break;
            }
            z = self.vcycle(top, &r);
            let rz_new: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
            let beta = rz_new / rz;
            rz = rz_new;
            for i in 0..n {
                p[i] = z[i] + beta * p[i];
            }
        }
        x
    }
}

/// Solves the torsion and shear problems on the finest level of `mg`,
/// whose mesh is `mesh` (coordinates about the elastic centroid), with
/// per-triangle modulus ratios `n_e`, `n_g`; `inertia` are the E-weighted
/// centroidal second moments.
pub(crate) fn solve(mg: &Multigrid, mesh: &Mesh, n_e: &[f64], n_g: &[f64], inertia: Inertia) -> FeResult {
    let lv = mg.levels.last().expect("a level");
    let (nodes, elems) = (&lv.nodes, &lv.elems);
    let n = nodes.len();
    let Inertia { iy, iz, iyz } = inertia;
    let geo = geometry(mesh);
    let at = |e: usize, l: [f64; 3]| -> P {
        let [a, b, c] = mesh.triangles[e];
        let (p1, p2, p3) = (mesh.points[a], mesh.points[b], mesh.points[c]);
        [l[0] * p1[0] + l[1] * p2[0] + l[2] * p3[0], l[0] * p1[1] + l[1] * p2[1] + l[2] * p3[1]]
    };
    let mut f_w = vec![0.0; n];
    let mut f_psi = vec![0.0; n];
    let mut f_phi = vec![0.0; n];
    let mut polar = 0.0;
    for (e, nodes_e) in elems.iter().enumerate() {
        let (area, g) = geo[e];
        let (ne, ng) = (n_e[e], n_g[e]);
        for &(l, w) in &GAUSS {
            let (nn, dn) = shape(l, &g);
            let [y, z] = at(e, l);
            let wa = w * area;
            polar += ng * wa * (y * y + z * z);
            for i in 0..6 {
                f_w[nodes_e[i]] += ng * wa * (dn[i][0] * z - dn[i][1] * y);
                f_psi[nodes_e[i]] += ne * wa * nn[i] * (iz * y - iyz * z);
                f_phi[nodes_e[i]] += ne * wa * nn[i] * (iy * z - iyz * y);
            }
        }
    }
    let mut omega = mg.solve(&f_w);
    let psi = mg.solve(&f_psi);
    let phi = mg.solve(&f_phi);
    let k = &lv.k;
    let mut kx = vec![0.0; n];
    let mut energy = |a: &[f64], b: &[f64]| -> f64 {
        k.mul(b, &mut kx);
        a.iter().zip(kx.iter()).map(|(x, y)| x * y).sum()
    };
    let torsion = polar - energy(&omega, &omega);
    let kyy = energy(&psi, &psi);
    let kzz = energy(&phi, &phi);

    let (reps, part) = components(n, elems);
    let value = |v: &[f64], e: usize, nn: [f64; 6]| -> f64 { (0..6).map(|i| nn[i] * v[elems[e][i]]).sum() };
    // Zero E-weighted mean on each connected part.
    let zero_mean = |v: &mut Vec<f64>| {
        let mut mean = vec![0.0; reps.len()];
        let mut weight = vec![0.0; reps.len()];
        for (e, nodes_e) in elems.iter().enumerate() {
            let (area, g) = geo[e];
            for &(l, w) in &GAUSS {
                let (nn, _) = shape(l, &g);
                mean[part[nodes_e[0]]] += n_e[e] * w * area * value(v, e, nn);
                weight[part[nodes_e[0]]] += n_e[e] * w * area;
            }
        }
        for i in 0..v.len() {
            let c = part[i];
            if weight[c] > 0.0 {
                v[i] -= mean[c] / weight[c];
            }
        }
    };
    zero_mean(&mut omega);
    let integrate = |f: &dyn Fn(usize, [f64; 6], P) -> f64| -> f64 {
        let mut s = 0.0;
        for e in 0..elems.len() {
            let (area, g) = geo[e];
            for &(l, w) in &GAUSS {
                let (nn, _) = shape(l, &g);
                s += w * area * f(e, nn, at(e, l));
            }
        }
        s
    };
    let i_wy = integrate(&|e, nn, p| n_e[e] * value(&omega, e, nn) * p[0]);
    let i_wz = integrate(&|e, nn, p| n_e[e] * value(&omega, e, nn) * p[1]);
    let d = iy * iz - iyz * iyz;
    let ys = (i_wy * iyz - iy * i_wz) / d;
    let zs = (iz * i_wy - iyz * i_wz) / d;
    // Warping about the shear centre, zero mean per part again.
    let mut omega_s: Vec<f64> = (0..n).map(|i| omega[i] - zs * nodes[i][0] + ys * nodes[i][1]).collect();
    zero_mean(&mut omega_s);
    let warping = integrate(&|e, nn, _| n_e[e] * value(&omega_s, e, nn).powi(2));
    FeResult {
        torsion,
        shear_centre: [ys, zs],
        warping,
        shear_area: [if kyy > 0.0 { d * d / kyy } else { 0.0 }, if kzz > 0.0 { d * d / kzz } else { 0.0 }],
        elements: elems.len(),
        nodes: n,
    }
}
