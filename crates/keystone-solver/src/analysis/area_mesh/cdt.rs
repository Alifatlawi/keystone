//! Constrained Delaunay triangulation in the plane.
//!
//! Incremental insertion with Lawson flips inside a large enclosing triangle,
//! constraint segments recovered by edge flips (Sloan 1993), triangles
//! outside the domain removed, and a final pass of Lawson flips that never
//! flips a constrained edge (the result is the constrained Delaunay
//! triangulation of the points and segments). Coordinates are normalised to
//! the unit box so the tolerances of the predicates are relative.

use super::geometry::{P2, orient};

const NONE: u32 = u32::MAX;

/// A triangle: vertices (counter-clockwise), whether each edge (opposite each
/// vertex) is a constraint or boundary, and the neighbour across it.
pub(crate) type Triangle = ([u32; 3], [bool; 3], [u32; 3]);
/// Relative tolerance of the orientation and in-circle tests (unit box).
const EPS: f64 = 1e-12;

pub(crate) struct Cdt {
    /// Normalised points; the first three are the enclosing triangle.
    pts: Vec<P2>,
    tri: Vec<[u32; 3]>,
    /// Neighbour across the edge opposite each vertex.
    nbr: Vec<[u32; 3]>,
    /// The edge opposite each vertex is a constraint.
    fixed: Vec<[bool; 3]>,
    alive: Vec<bool>,
    last: u32,
    offset: P2,
    scale: f64,
}

#[derive(Debug)]
pub(crate) struct CdtError(pub String);

fn incircle(a: P2, b: P2, c: P2, d: P2) -> f64 {
    let (adx, ady) = (a[0] - d[0], a[1] - d[1]);
    let (bdx, bdy) = (b[0] - d[0], b[1] - d[1]);
    let (cdx, cdy) = (c[0] - d[0], c[1] - d[1]);
    let ad = adx * adx + ady * ady;
    let bd = bdx * bdx + bdy * bdy;
    let cd = cdx * cdx + cdy * cdy;
    adx * (bdy * cd - bd * cdy) - ady * (bdx * cd - bd * cdx) + ad * (bdx * cdy - bdy * cdx)
}

impl Cdt {
    /// An empty triangulation for points inside the box `lo`–`hi`.
    pub(crate) fn new(lo: P2, hi: P2) -> Self {
        let scale = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-300);
        let pts = vec![[-20.0, -20.0], [60.0, -20.0], [-20.0, 60.0]];
        Self {
            pts,
            tri: vec![[0, 1, 2]],
            nbr: vec![[NONE; 3]],
            fixed: vec![[false; 3]],
            alive: vec![true],
            last: 0,
            offset: lo,
            scale,
        }
    }

    fn norm(&self, p: P2) -> P2 {
        [(p[0] - self.offset[0]) / self.scale, (p[1] - self.offset[1]) / self.scale]
    }

    /// Inserts a point; returns its vertex index (an existing vertex if the
    /// point coincides with one, within `1e-9` of the box size).
    pub(crate) fn insert(&mut self, p: P2) -> u32 {
        let q = self.norm(p);
        let (t, hit) = self.locate(q);
        match hit {
            Hit::Vertex(v) => v,
            Hit::Inside => {
                let v = self.push_point(q);
                self.split_triangle(t, v);
                v
            }
            Hit::Edge(k) => {
                let v = self.push_point(q);
                self.split_edge(t, k, v);
                v
            }
        }
    }

    fn push_point(&mut self, q: P2) -> u32 {
        self.pts.push(q);
        (self.pts.len() - 1) as u32
    }

    /// Point location by walking from the last triangle; falls back to a scan.
    fn locate(&mut self, q: P2) -> (u32, Hit) {
        let mut t = self.last;
        if !self.alive[t as usize] {
            t = self.alive.iter().position(|&a| a).unwrap_or(0) as u32;
        }
        let limit = 4 * self.tri.len() + 16;
        let mut steps = 0;
        let mut start = 0usize;
        'walk: loop {
            steps += 1;
            if steps > limit {
                break;
            }
            let v = self.tri[t as usize];
            for i in 0..3 {
                let k = (i + start) % 3;
                let (a, b) = (self.pts[v[(k + 1) % 3] as usize], self.pts[v[(k + 2) % 3] as usize]);
                if orient(a, b, q) < -EPS {
                    let n = self.nbr[t as usize][k];
                    if n == NONE {
                        break 'walk;
                    }
                    t = n;
                    start = (start + 1) % 3;
                    continue 'walk;
                }
            }
            self.last = t;
            return (t, self.classify(t, q));
        }
        // Scan every triangle (robust, slow; only after a failed walk).
        for t in 0..self.tri.len() as u32 {
            if !self.alive[t as usize] {
                continue;
            }
            let v = self.tri[t as usize];
            if (0..3).all(|k| orient(self.pts[v[(k + 1) % 3] as usize], self.pts[v[(k + 2) % 3] as usize], q) >= -EPS) {
                self.last = t;
                return (t, self.classify(t, q));
            }
        }
        (self.last, Hit::Inside)
    }

    fn classify(&self, t: u32, q: P2) -> Hit {
        let v = self.tri[t as usize];
        for &w in &v {
            let p = self.pts[w as usize];
            if (p[0] - q[0]).abs() <= 1e-9 && (p[1] - q[1]).abs() <= 1e-9 {
                return Hit::Vertex(w);
            }
        }
        for k in 0..3 {
            let (a, b) = (self.pts[v[(k + 1) % 3] as usize], self.pts[v[(k + 2) % 3] as usize]);
            let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            if orient(a, b, q).abs() <= EPS.max(1e-10 * len) {
                return Hit::Edge(k);
            }
        }
        Hit::Inside
    }

    fn new_tri(&mut self, v: [u32; 3], n: [u32; 3], f: [bool; 3]) -> u32 {
        self.tri.push(v);
        self.nbr.push(n);
        self.fixed.push(f);
        self.alive.push(true);
        (self.tri.len() - 1) as u32
    }

    /// In triangle `t`, the slot of the edge with vertices `a`, `b`.
    fn edge_slot(&self, t: u32, a: u32, b: u32) -> Option<usize> {
        let v = self.tri[t as usize];
        (0..3).find(|&k| {
            let (x, y) = (v[(k + 1) % 3], v[(k + 2) % 3]);
            (x == a && y == b) || (x == b && y == a)
        })
    }

    fn replace_nbr(&mut self, t: u32, a: u32, b: u32, new: u32) {
        if t == NONE {
            return;
        }
        if let Some(k) = self.edge_slot(t, a, b) {
            self.nbr[t as usize][k] = new;
        }
    }

    fn split_triangle(&mut self, t: u32, p: u32) {
        let [a, b, c] = self.tri[t as usize];
        let [na, nb, nc] = self.nbr[t as usize];
        let [fa, fb, fc] = self.fixed[t as usize];
        // t becomes (a, b, p); new t1 = (b, c, p), t2 = (c, a, p).
        let t1 = self.new_tri([b, c, p], [NONE, NONE, na], [false, false, fa]);
        let t2 = self.new_tri([c, a, p], [NONE, NONE, nb], [false, false, fb]);
        self.tri[t as usize] = [a, b, p];
        self.nbr[t as usize] = [t1, t2, nc];
        self.fixed[t as usize] = [false, false, fc];
        self.nbr[t1 as usize][0] = t2;
        self.nbr[t1 as usize][1] = t;
        self.nbr[t2 as usize][0] = t;
        self.nbr[t2 as usize][1] = t1;
        self.replace_nbr(na, b, c, t1);
        self.replace_nbr(nb, c, a, t2);
        self.legalize(&mut vec![(t, 2), (t1, 2), (t2, 2)]);
    }

    fn split_edge(&mut self, t: u32, k: usize, p: u32) {
        let v = self.tri[t as usize];
        let (a, b, c) = (v[k], v[(k + 1) % 3], v[(k + 2) % 3]);
        // Edge b–c is split; t = (a, b, c) with the edge opposite a.
        let n_ab = self.nbr[t as usize][(k + 2) % 3];
        let n_ca = self.nbr[t as usize][(k + 1) % 3];
        let f_ab = self.fixed[t as usize][(k + 2) % 3];
        let f_ca = self.fixed[t as usize][(k + 1) % 3];
        let f_bc = self.fixed[t as usize][k];
        let u = self.nbr[t as usize][k];
        // t → (a, b, p), t1 → (a, p, c)
        self.tri[t as usize] = [a, b, p];
        let t1 = self.new_tri([a, p, c], [NONE, n_ca, NONE], [f_bc, f_ca, false]);
        self.nbr[t as usize] = [NONE, NONE, n_ab];
        self.fixed[t as usize] = [f_bc, false, f_ab];
        self.nbr[t as usize][1] = t1;
        self.nbr[t1 as usize][2] = t;
        self.replace_nbr(n_ca, c, a, t1);
        let mut stack = vec![(t, 2), (t1, 1)];
        if u != NONE {
            let w = self.tri[u as usize];
            let ku = self.edge_slot(u, b, c).expect("neighbour shares the edge");
            let d = w[ku];
            // u = (d, c, b) in its own order; rebuild as (d, c, p) and (d, p, b).
            let n_cd = self.nbr[u as usize][self.edge_slot(u, c, d).unwrap()];
            let n_db = self.nbr[u as usize][self.edge_slot(u, d, b).unwrap()];
            let f_cd = self.fixed[u as usize][self.edge_slot(u, c, d).unwrap()];
            let f_db = self.fixed[u as usize][self.edge_slot(u, d, b).unwrap()];
            self.tri[u as usize] = [d, c, p];
            self.nbr[u as usize] = [t1, NONE, n_cd];
            self.fixed[u as usize] = [f_bc, false, f_cd];
            let u1 = self.new_tri([d, p, b], [t, n_db, u], [f_bc, f_db, false]);
            self.nbr[u as usize][1] = u1;
            self.nbr[t as usize][0] = u1;
            self.nbr[t1 as usize][0] = u;
            self.replace_nbr(n_db, d, b, u1);
            stack.push((u, 2));
            stack.push((u1, 1));
        }
        self.legalize(&mut stack);
    }

    /// Lawson flips: each entry is (triangle, slot) of an edge to check.
    fn legalize(&mut self, stack: &mut Vec<(u32, usize)>) {
        let mut guard = 0usize;
        while let Some((t, k)) = stack.pop() {
            guard += 1;
            if guard > 1_000_000 {
                break;
            }
            if !self.alive[t as usize] || self.fixed[t as usize][k] {
                continue;
            }
            let u = self.nbr[t as usize][k];
            if u == NONE {
                continue;
            }
            let v = self.tri[t as usize];
            let (p, a, b) = (v[k], v[(k + 1) % 3], v[(k + 2) % 3]);
            let Some(ku) = self.edge_slot(u, a, b) else { continue };
            let d = self.tri[u as usize][ku];
            let pts = |i: u32| self.pts[i as usize];
            if incircle(pts(p), pts(a), pts(b), pts(d)) > EPS {
                if let Some((t2, u2)) = self.flip(t, k) {
                    // New outer edges to check: the ones opposite p in both.
                    let kt = self.edge_slot(t2, a, d).or_else(|| self.edge_slot(t2, b, d));
                    let ku2 = self.edge_slot(u2, a, d).or_else(|| self.edge_slot(u2, b, d));
                    if let Some(kt) = kt {
                        stack.push((t2, kt));
                    }
                    if let Some(ku2) = ku2 {
                        stack.push((u2, ku2));
                    }
                }
            }
        }
    }

    /// Flips the edge opposite slot `k` of `t`. Returns the two triangles.
    fn flip(&mut self, t: u32, k: usize) -> Option<(u32, u32)> {
        let u = self.nbr[t as usize][k];
        if u == NONE {
            return None;
        }
        let v = self.tri[t as usize];
        let (p, a, b) = (v[k], v[(k + 1) % 3], v[(k + 2) % 3]);
        let ku = self.edge_slot(u, a, b)?;
        let d = self.tri[u as usize][ku];
        // t = (p, a, b), u = (d, b, a). After: t = (p, a, d), u = (d, b, p).
        let n_pa = self.nbr[t as usize][(k + 2) % 3];
        let n_bp = self.nbr[t as usize][(k + 1) % 3];
        let f_pa = self.fixed[t as usize][(k + 2) % 3];
        let f_bp = self.fixed[t as usize][(k + 1) % 3];
        let s_ad = self.edge_slot(u, a, d)?;
        let s_db = self.edge_slot(u, d, b)?;
        let n_ad = self.nbr[u as usize][s_ad];
        let n_db = self.nbr[u as usize][s_db];
        let f_ad = self.fixed[u as usize][s_ad];
        let f_db = self.fixed[u as usize][s_db];
        self.tri[t as usize] = [p, a, d];
        self.nbr[t as usize] = [n_ad, u, n_pa];
        self.fixed[t as usize] = [f_ad, false, f_pa];
        self.tri[u as usize] = [d, b, p];
        self.nbr[u as usize] = [n_bp, t, n_db];
        self.fixed[u as usize] = [f_bp, false, f_db];
        self.replace_nbr(n_ad, a, d, t);
        self.replace_nbr(n_bp, b, p, u);
        Some((t, u))
    }

    /// True when edge a–b exists; marks it as a constraint.
    fn mark_edge(&mut self, a: u32, b: u32) -> bool {
        for t in 0..self.tri.len() as u32 {
            if !self.alive[t as usize] {
                continue;
            }
            if let Some(k) = self.edge_slot(t, a, b) {
                self.fixed[t as usize][k] = true;
                let u = self.nbr[t as usize][k];
                if u != NONE {
                    if let Some(ku) = self.edge_slot(u, a, b) {
                        self.fixed[u as usize][ku] = true;
                    }
                }
                return true;
            }
        }
        false
    }

    /// Makes segment a–b an edge of the triangulation (vertex indices).
    pub(crate) fn constrain(&mut self, a: u32, b: u32) -> Result<(), CdtError> {
        if a == b || self.mark_edge(a, b) {
            return Ok(());
        }
        let (pa, pb) = (self.pts[a as usize], self.pts[b as usize]);
        let crosses = |cdt: &Cdt, x: u32, y: u32| -> bool {
            if x == a || x == b || y == a || y == b {
                return false;
            }
            let (px, py) = (cdt.pts[x as usize], cdt.pts[y as usize]);
            let o1 = orient(pa, pb, px);
            let o2 = orient(pa, pb, py);
            let o3 = orient(px, py, pa);
            let o4 = orient(px, py, pb);
            ((o1 > EPS && o2 < -EPS) || (o1 < -EPS && o2 > EPS)) && ((o3 > EPS && o4 < -EPS) || (o3 < -EPS && o4 > EPS))
        };
        let mut queue: std::collections::VecDeque<(u32, u32)> = std::collections::VecDeque::new();
        for t in 0..self.tri.len() as u32 {
            if !self.alive[t as usize] {
                continue;
            }
            let v = self.tri[t as usize];
            for k in 0..3 {
                let (x, y) = (v[(k + 1) % 3], v[(k + 2) % 3]);
                if x < y && crosses(self, x, y) {
                    if self.fixed[t as usize][k] {
                        return Err(CdtError("two constraint segments cross".into()));
                    }
                    queue.push_back((x, y));
                }
            }
        }
        // A vertex lying on the open segment blocks it.
        for (i, p) in self.pts.iter().enumerate().skip(3) {
            let i = i as u32;
            if i == a || i == b {
                continue;
            }
            let len = ((pb[0] - pa[0]).powi(2) + (pb[1] - pa[1]).powi(2)).sqrt();
            if orient(pa, pb, *p).abs() <= 1e-10 * len {
                let t = ((p[0] - pa[0]) * (pb[0] - pa[0]) + (p[1] - pa[1]) * (pb[1] - pa[1])) / (len * len);
                if t > 1e-9 && t < 1.0 - 1e-9 {
                    return Err(CdtError("a point lies on a constraint segment".into()));
                }
            }
        }
        let mut guard = 0usize;
        let limit = 50 * (queue.len() + 10) * (queue.len() + 10);
        let mut new_edges = Vec::new();
        while let Some((x, y)) = queue.pop_front() {
            guard += 1;
            if guard > limit {
                return Err(CdtError("constraint recovery did not finish".into()));
            }
            // Find the triangle with edge x–y.
            let Some((t, k)) = self.find_edge(x, y) else { continue };
            let u = self.nbr[t as usize][k];
            if u == NONE {
                continue;
            }
            let p = self.tri[t as usize][k];
            let ku = self.edge_slot(u, x, y).unwrap();
            let d = self.tri[u as usize][ku];
            // Convex quadrilateral p, x, d, y?
            let (pp, px, pd, py) = (self.pts[p as usize], self.pts[x as usize], self.pts[d as usize], self.pts[y as usize]);
            let o = [orient(pp, px, pd), orient(px, pd, py), orient(pd, py, pp), orient(py, pp, px)];
            let strictly_convex = o.iter().all(|&v| v > EPS) || o.iter().all(|&v| v < -EPS);
            if !strictly_convex {
                queue.push_back((x, y));
                continue;
            }
            self.flip(t, k);
            if crosses(self, p, d) {
                queue.push_back((p.min(d), p.max(d)));
            } else {
                new_edges.push((p, d));
            }
        }
        if !self.mark_edge(a, b) {
            return Err(CdtError("constraint segment not recovered".into()));
        }
        // Restore the Delaunay property of the new edges where possible.
        let mut stack = Vec::new();
        for (p, d) in new_edges {
            if let Some((t, k)) = self.find_edge(p, d) {
                stack.push((t, k));
            }
        }
        self.legalize(&mut stack);
        Ok(())
    }

    fn find_edge(&self, x: u32, y: u32) -> Option<(u32, usize)> {
        (0..self.tri.len() as u32).filter(|&t| self.alive[t as usize]).find_map(|t| self.edge_slot(t, x, y).map(|k| (t, k)))
    }

    /// Removes every triangle whose centroid is outside the domain
    /// (`keep(centroid in original coordinates)` false) and every triangle
    /// touching the enclosing triangle; then restores the constrained
    /// Delaunay property with flips between the remaining triangles.
    pub(crate) fn keep_inside(&mut self, keep: impl Fn(P2) -> bool) {
        for t in 0..self.tri.len() {
            if !self.alive[t] {
                continue;
            }
            let v = self.tri[t];
            if v.iter().any(|&i| i < 3) {
                self.alive[t] = false;
                continue;
            }
            let c = [0, 1].map(|d| v.iter().map(|&i| self.pts[i as usize][d]).sum::<f64>() / 3.0);
            let c = [c[0] * self.scale + self.offset[0], c[1] * self.scale + self.offset[1]];
            if !keep(c) {
                self.alive[t] = false;
            }
        }
        for t in 0..self.tri.len() {
            if !self.alive[t] {
                continue;
            }
            for k in 0..3 {
                let u = self.nbr[t][k];
                if u != NONE && !self.alive[u as usize] {
                    self.nbr[t][k] = NONE;
                    self.fixed[t][k] = true;
                }
            }
        }
        // Constrained Delaunay: flip until no non-constrained edge is illegal.
        for _ in 0..50 {
            let mut flipped = false;
            for t in 0..self.tri.len() as u32 {
                if !self.alive[t as usize] {
                    continue;
                }
                for k in 0..3 {
                    if self.fixed[t as usize][k] {
                        continue;
                    }
                    let u = self.nbr[t as usize][k];
                    if u == NONE || u < t {
                        continue;
                    }
                    let v = self.tri[t as usize];
                    let (p, a, b) = (v[k], v[(k + 1) % 3], v[(k + 2) % 3]);
                    let Some(ku) = self.edge_slot(u, a, b) else { continue };
                    let d = self.tri[u as usize][ku];
                    let q = |i: u32| self.pts[i as usize];
                    if incircle(q(p), q(a), q(b), q(d)) > 1e3 * EPS
                        && orient(q(p), q(a), q(d)) > EPS
                        && orient(q(d), q(b), q(p)) > EPS
                    {
                        self.flip(t, k);
                        flipped = true;
                        break;
                    }
                }
            }
            if !flipped {
                break;
            }
        }
    }

    /// Remaining triangles (vertex indices, counter-clockwise) and, for each
    /// edge slot, whether it is a constraint or on the boundary.
    pub(crate) fn triangles(&self) -> Vec<Triangle> {
        let index: Vec<u32> = {
            let mut idx = vec![NONE; self.tri.len()];
            let mut n = 0;
            for t in 0..self.tri.len() {
                if self.alive[t] {
                    idx[t] = n;
                    n += 1;
                }
            }
            idx
        };
        (0..self.tri.len())
            .filter(|&t| self.alive[t])
            .map(|t| {
                let n = self.nbr[t].map(|u| if u == NONE { NONE } else { index[u as usize] });
                (self.tri[t], self.fixed[t], n)
            })
            .collect()
    }
}

#[derive(Debug, Clone, Copy)]
enum Hit {
    Inside,
    Edge(usize),
    Vertex(u32),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::area_mesh::geometry::{inside, signed_area};

    fn triangulate(poly: &[P2], extra: &[P2]) -> (Vec<u32>, Vec<Triangle>, Cdt) {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for p in poly {
            for d in 0..2 {
                lo[d] = lo[d].min(p[d]);
                hi[d] = hi[d].max(p[d]);
            }
        }
        let mut cdt = Cdt::new(lo, hi);
        let ids: Vec<u32> = poly.iter().map(|&p| cdt.insert(p)).collect();
        for &p in extra {
            cdt.insert(p);
        }
        for k in 0..ids.len() {
            cdt.constrain(ids[k], ids[(k + 1) % ids.len()]).unwrap();
        }
        cdt.keep_inside(|c| inside(c, poly));
        let t = cdt.triangles();
        (ids, t, cdt)
    }

    #[test]
    fn concave_polygon_area_is_covered() {
        // A comb-like polygon whose boundary edges are not all Delaunay.
        let poly = [
            [0.0, 0.0], [10.0, 0.0], [10.0, 6.0], [8.0, 6.0], [8.0, 1.0], [6.0, 1.0], [6.0, 6.0], [4.0, 6.0], [4.0, 1.0],
            [2.0, 1.0], [2.0, 6.0], [0.0, 6.0],
        ];
        let extra: Vec<P2> = (1..10).flat_map(|i| (1..6).map(move |j| [i as f64 + 0.37, j as f64 * 0.9 + 0.11])).filter(|p| inside(*p, &poly)).collect();
        let (_, tris, cdt) = triangulate(&poly, &extra);
        let total: f64 = tris
            .iter()
            .map(|(v, _, _)| {
                let p: Vec<P2> = v.iter().map(|&i| cdt.pts[i as usize]).collect();
                orient(p[0], p[1], p[2]) / 2.0 * cdt.scale * cdt.scale
            })
            .sum();
        assert!((total - signed_area(&poly)).abs() < 1e-9 * signed_area(&poly), "{total} vs {}", signed_area(&poly));
        assert!(tris.iter().all(|(v, _, _)| {
            let p: Vec<P2> = v.iter().map(|&i| cdt.pts[i as usize]).collect();
            orient(p[0], p[1], p[2]) > 0.0
        }));
    }

    #[test]
    fn collinear_boundary_points_and_lattice() {
        // Square with 8 points per edge and a square lattice inside (co-circular points).
        let mut poly = Vec::new();
        for k in 0..8 {
            poly.push([k as f64, 0.0]);
        }
        for k in 0..8 {
            poly.push([8.0, k as f64]);
        }
        for k in 0..8 {
            poly.push([8.0 - k as f64, 8.0]);
        }
        for k in 0..8 {
            poly.push([0.0, 8.0 - k as f64]);
        }
        let extra: Vec<P2> = (1..8).flat_map(|i| (1..8).map(move |j| [i as f64, j as f64])).collect();
        let (_, tris, _) = triangulate(&poly, &extra);
        assert_eq!(tris.len(), 2 * 64);
    }
}
