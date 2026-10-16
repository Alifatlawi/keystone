//! Triangle meshes of a section's parts for the exact property integrals
//! and the torsion / shear finite elements.
//!
//! The parts are given as loops (even-odd: a part is the set of points
//! inside an odd number of its loops). Every loop edge of every part becomes
//! a constraint: edges are split where they cross or touch each other (a
//! planar straight-line graph), all points are triangulated by incremental
//! Delaunay insertion with Lawson flips, and constraint edges missing from
//! the triangulation are recovered by inserting split points (midpoints, or
//! "concentric shell" points at a power-of-two distance from a vertex the
//! constraint starts at, which makes the splitting terminate at small
//! angles: Ruppert 1995, Shewchuk 2002). Every constraint is then a chain of
//! triangle edges, so each triangle lies in exactly one face of the
//! arrangement and its centroid tells which part it belongs to: openings cut
//! every solid part; among overlapping solid parts the later one wins.
//!
//! With a target size `h` the constraints are first split into pieces no
//! longer than `h` and a triangular lattice of spacing `h` fills the solid
//! interior (points closer than h/2 to a constraint are left out), which
//! gives well-shaped triangles for the finite elements; [`Mesh::refined`]
//! then halves every edge (each triangle into four similar ones), which
//! keeps the boundary exact and the shapes of the triangles.
//!
//! Coordinates are expected to be normalised (extent of order 1): the
//! tolerances are absolute.

use std::collections::{HashMap, HashSet};

pub(crate) type P = [f64; 2];

/// A part to mesh: its loops (even-odd) and whether it is an opening.
#[derive(Debug, Clone)]
pub(crate) struct Region {
    pub loops: Vec<Vec<P>>,
    pub opening: bool,
}

impl Region {
    /// Even-odd containment over all loops.
    pub fn contains(&self, p: P) -> bool {
        self.loops.iter().filter(|l| crate::polygon::inside(p, l)).count() % 2 == 1
    }
}

/// A triangle mesh of the solid part of the regions.
#[derive(Debug, Clone, Default)]
pub(crate) struct Mesh {
    pub points: Vec<P>,
    /// Counter-clockwise triangles.
    pub triangles: Vec<[usize; 3]>,
    /// The region (index into the regions meshed) each triangle belongs to.
    pub part: Vec<usize>,
}

/// Merge distance for points (normalised coordinates).
const MERGE: f64 = 1e-9;
/// A point closer than this to a line counts as on it.
const ON_LINE: f64 = 1e-11;

impl Mesh {
    /// Each triangle split into four by its edge midpoints.
    pub fn refined(&self) -> Mesh {
        let mut points = self.points.clone();
        let mut mid: HashMap<(usize, usize), usize> = HashMap::new();
        let mut at = |a: usize, b: usize, points: &mut Vec<P>| -> usize {
            let key = (a.min(b), a.max(b));
            *mid.entry(key).or_insert_with(|| {
                let (p, q) = (points[a], points[b]);
                points.push([0.5 * (p[0] + q[0]), 0.5 * (p[1] + q[1])]);
                points.len() - 1
            })
        };
        let mut triangles = Vec::with_capacity(4 * self.triangles.len());
        let mut part = Vec::with_capacity(4 * self.triangles.len());
        for (t, &[a, b, c]) in self.triangles.iter().enumerate() {
            let ab = at(a, b, &mut points);
            let bc = at(b, c, &mut points);
            let ca = at(c, a, &mut points);
            triangles.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
            part.extend([self.part[t]; 4]);
        }
        Mesh { points, triangles, part }
    }

    /// Area of triangle `t` (positive).
    #[cfg(test)]
    pub fn area(&self, t: usize) -> f64 {
        let [a, b, c] = self.triangles[t];
        0.5 * orient(self.points[a], self.points[b], self.points[c])
    }

    /// Smallest angle of any triangle, degrees (a quality measure for tests).
    #[cfg(test)]
    pub fn min_angle(&self) -> f64 {
        let mut worst = 180.0f64;
        for &[a, b, c] in &self.triangles {
            let p = [self.points[a], self.points[b], self.points[c]];
            for k in 0..3 {
                let (o, u, v) = (p[k], p[(k + 1) % 3], p[(k + 2) % 3]);
                let (du, dv) = ([u[0] - o[0], u[1] - o[1]], [v[0] - o[0], v[1] - o[1]]);
                let cos = (du[0] * dv[0] + du[1] * dv[1]) / (du[0].hypot(du[1]) * dv[0].hypot(dv[1]));
                worst = worst.min(cos.clamp(-1.0, 1.0).acos().to_degrees());
            }
        }
        worst
    }
}

/// Twice the signed area of a–b–c (positive counter-clockwise).
pub(crate) fn orient(a: P, b: P, c: P) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Positive when `d` lies inside the circumcircle of the counter-clockwise a–b–c.
fn incircle(a: P, b: P, c: P, d: P) -> f64 {
    let (adx, ady) = (a[0] - d[0], a[1] - d[1]);
    let (bdx, bdy) = (b[0] - d[0], b[1] - d[1]);
    let (cdx, cdy) = (c[0] - d[0], c[1] - d[1]);
    let ad = adx * adx + ady * ady;
    let bd = bdx * bdx + bdy * bdy;
    let cd = cdx * cdx + cdy * cdy;
    adx * (bdy * cd - bd * cdy) - ady * (bdx * cd - bd * cdx) + ad * (bdx * cdy - bdy * cdx)
}

/// Points with merging of near-coincident ones (a hash grid of cell MERGE).
struct Pool {
    points: Vec<P>,
    grid: HashMap<(i64, i64), Vec<usize>>,
}

impl Pool {
    fn new() -> Self {
        Self { points: Vec::new(), grid: HashMap::new() }
    }

    fn cell(p: P) -> (i64, i64) {
        ((p[0] / MERGE).floor() as i64, (p[1] / MERGE).floor() as i64)
    }

    fn find(&self, p: P) -> Option<usize> {
        let (cx, cy) = Self::cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(v) = self.grid.get(&(cx + dx, cy + dy)) {
                    for &i in v {
                        let q = self.points[i];
                        if (q[0] - p[0]).abs() <= MERGE && (q[1] - p[1]).abs() <= MERGE {
                            return Some(i);
                        }
                    }
                }
            }
        }
        None
    }

    fn add(&mut self, p: P) -> usize {
        if let Some(i) = self.find(p) {
            return i;
        }
        self.points.push(p);
        let i = self.points.len() - 1;
        self.grid.entry(Self::cell(p)).or_default().push(i);
        i
    }
}

/// Distance from `p` to segment a–b and the parameter of the nearest point.
fn point_segment(p: P, a: P, b: P) -> (f64, f64) {
    crate::polygon::point_segment(p, a, b)
}

/// The planar straight-line graph of the regions' loops: points and
/// constraint segments that meet only at their ends.
fn graph(regions: &[Region], h: Option<f64>) -> (Pool, Vec<(usize, usize)>) {
    let mut pool = Pool::new();
    let mut segs: Vec<(usize, usize)> = Vec::new();
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    for r in regions {
        for l in &r.loops {
            let n = l.len();
            for k in 0..n {
                let (a, b) = (pool.add(l[k]), pool.add(l[(k + 1) % n]));
                if a != b && seen.insert((a.min(b), a.max(b))) {
                    segs.push((a, b));
                }
            }
        }
    }
    // Crossings: new points where two segments cross away from their ends.
    let mut splits: Vec<Vec<usize>> = vec![Vec::new(); segs.len()];
    for i in 0..segs.len() {
        for j in i + 1..segs.len() {
            let (a, b) = (pool.points[segs[i].0], pool.points[segs[i].1]);
            let (c, d) = (pool.points[segs[j].0], pool.points[segs[j].1]);
            // Quick bounding-box rejection.
            if a[0].max(b[0]) < c[0].min(d[0]) - MERGE
                || c[0].max(d[0]) < a[0].min(b[0]) - MERGE
                || a[1].max(b[1]) < c[1].min(d[1]) - MERGE
                || c[1].max(d[1]) < a[1].min(b[1]) - MERGE
            {
                continue;
            }
            if let Some((t, _)) = crate::polygon::segment_intersection(a, b, c, d) {
                let x = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                let v = pool.add(x);
                splits[i].push(v);
                splits[j].push(v);
            }
        }
    }
    // Points lying on a segment (T junctions, collinear overlaps, crossings).
    for (s, &(a, b)) in segs.iter().enumerate() {
        let (pa, pb) = (pool.points[a], pool.points[b]);
        let (lo, hi) = ([pa[0].min(pb[0]) - MERGE, pa[1].min(pb[1]) - MERGE], [pa[0].max(pb[0]) + MERGE, pa[1].max(pb[1]) + MERGE]);
        for (v, &p) in pool.points.iter().enumerate() {
            if v == a || v == b || p[0] < lo[0] || p[0] > hi[0] || p[1] < lo[1] || p[1] > hi[1] {
                continue;
            }
            if point_segment(p, pa, pb).0 <= MERGE {
                splits[s].push(v);
            }
        }
    }
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    let base = segs.clone();
    for (s, &(a, b)) in base.iter().enumerate() {
        let (pa, pb) = (pool.points[a], pool.points[b]);
        let mut chain: Vec<(f64, usize)> = splits[s]
            .iter()
            .filter(|&&v| v != a && v != b)
            .map(|&v| (point_segment(pool.points[v], pa, pb).1, v))
            .collect();
        chain.push((0.0, a));
        chain.push((1.0, b));
        chain.sort_by(|x, y| x.0.total_cmp(&y.0));
        chain.dedup_by_key(|x| x.1);
        for w in chain.windows(2) {
            let (u, v) = (w[0].1, w[1].1);
            if u == v {
                continue;
            }
            // Pieces no longer than h.
            let (pu, pv) = (pool.points[u], pool.points[v]);
            let len = (pv[0] - pu[0]).hypot(pv[1] - pu[1]);
            let pieces = h.map_or(1, |h| (len / h).ceil().max(1.0) as usize);
            let mut prev = u;
            for k in 1..=pieces {
                let next = if k == pieces {
                    v
                } else {
                    let t = k as f64 / pieces as f64;
                    pool.add([pu[0] + (pv[0] - pu[0]) * t, pu[1] + (pv[1] - pu[1]) * t])
                };
                if prev != next && seen.insert((prev.min(next), prev.max(next))) {
                    out.push((prev, next));
                }
                prev = next;
            }
        }
    }
    (pool, out)
}

#[derive(Debug, Clone, Copy)]
struct Tri {
    v: [usize; 3],
    /// Neighbour across the edge opposite v[i].
    n: [usize; 3],
}

const NONE: usize = usize::MAX;

/// Incremental Delaunay triangulation (Lawson flips) inside a large
/// enclosing triangle whose corners are points 0, 1, 2.
struct Delaunay {
    pts: Vec<P>,
    tris: Vec<Tri>,
    last: usize,
}

enum Location {
    Inside(usize),
    OnEdge(usize, usize),
    OnVertex(usize),
}

impl Delaunay {
    fn new(lo: P, hi: P) -> Self {
        let c = [0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1])];
        let r = 20.0 * (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-6);
        let pts = vec![[c[0] - 2.0 * r, c[1] - r], [c[0] + 2.0 * r, c[1] - r], [c[0], c[1] + 2.0 * r]];
        Self { pts, tris: vec![Tri { v: [0, 1, 2], n: [NONE; 3] }], last: 0 }
    }

    fn edge_index(t: &Tri, a: usize, b: usize) -> Option<usize> {
        (0..3).find(|&i| {
            let (u, v) = (t.v[(i + 1) % 3], t.v[(i + 2) % 3]);
            (u == a && v == b) || (u == b && v == a)
        })
    }

    /// Sets `t`'s neighbour across edge a–b to `u` and `u`'s across it to `t`.
    fn link(&mut self, t: usize, a: usize, b: usize, u: usize) {
        if let Some(i) = Self::edge_index(&self.tris[t], a, b) {
            self.tris[t].n[i] = u;
        }
        if u != NONE {
            if let Some(i) = Self::edge_index(&self.tris[u], a, b) {
                self.tris[u].n[i] = t;
            }
        }
    }

    fn classify(&self, t: usize, p: P) -> Option<Location> {
        let tri = &self.tris[t];
        let mut on = None;
        for i in 0..3 {
            let (a, b) = (self.pts[tri.v[(i + 1) % 3]], self.pts[tri.v[(i + 2) % 3]]);
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            let d = orient(a, b, p) / len.max(f64::MIN_POSITIVE);
            if d < -ON_LINE {
                return None;
            }
            if d <= ON_LINE {
                if let Some(j) = on {
                    // On two edges: at their shared corner.
                    return Some(Location::OnVertex(tri.v[3 - i - j]));
                }
                on = Some(i);
            }
        }
        Some(match on {
            Some(i) => Location::OnEdge(t, i),
            None => Location::Inside(t),
        })
    }

    fn locate(&mut self, p: P) -> Location {
        let mut t = self.last.min(self.tris.len() - 1);
        let limit = 4 * self.tris.len() + 16;
        for _ in 0..limit {
            let tri = self.tris[t];
            let mut moved = false;
            for i in 0..3 {
                let (a, b) = (self.pts[tri.v[(i + 1) % 3]], self.pts[tri.v[(i + 2) % 3]]);
                let len = (b[0] - a[0]).hypot(b[1] - a[1]);
                if orient(a, b, p) / len.max(f64::MIN_POSITIVE) < -ON_LINE && tri.n[i] != NONE {
                    t = tri.n[i];
                    moved = true;
                    break;
                }
            }
            if !moved {
                if let Some(l) = self.classify(t, p) {
                    return l;
                }
                break;
            }
        }
        // Fall back to a scan (a walk can cycle in degenerate cases).
        for t in 0..self.tris.len() {
            if let Some(l) = self.classify(t, p) {
                return l;
            }
        }
        // Outside every triangle (cannot happen inside the enclosing one);
        // take the nearest vertex.
        let mut best = (f64::INFINITY, 0);
        for (i, q) in self.pts.iter().enumerate() {
            let d = (q[0] - p[0]).hypot(q[1] - p[1]);
            if d < best.0 {
                best = (d, i);
            }
        }
        Location::OnVertex(best.1)
    }

    /// Inserts `p`; returns its index (an existing one when it coincides).
    fn insert(&mut self, p: P) -> usize {
        let loc = self.locate(p);
        let (t, edge) = match loc {
            Location::OnVertex(v) => return v,
            Location::Inside(t) => (t, None),
            Location::OnEdge(t, i) => (t, Some(i)),
        };
        // Snap to an existing vertex within the merge distance.
        for &v in &self.tris[t].v {
            let q = self.pts[v];
            if (q[0] - p[0]).abs() <= MERGE && (q[1] - p[1]).abs() <= MERGE {
                return v;
            }
        }
        self.pts.push(p);
        let pi = self.pts.len() - 1;
        let mut stack: Vec<usize> = Vec::new();
        match edge {
            None => {
                let Tri { v: [a, b, c], n: [na, nb, nc] } = self.tris[t];
                self.tris[t] = Tri { v: [pi, b, c], n: [na, NONE, NONE] };
                self.tris.push(Tri { v: [a, pi, c], n: [NONE; 3] });
                let t1 = self.tris.len() - 1;
                self.tris.push(Tri { v: [a, b, pi], n: [NONE; 3] });
                let t2 = self.tris.len() - 1;
                self.link(t, b, c, na);
                self.link(t1, c, a, nb);
                self.link(t2, a, b, nc);
                self.link(t, c, pi, t1);
                self.link(t, pi, b, t2);
                self.link(t1, a, pi, t2);
                stack.extend([t, t1, t2]);
            }
            Some(i) => {
                let tri = self.tris[t];
                let (a, b, c) = (tri.v[i], tri.v[(i + 1) % 3], tri.v[(i + 2) % 3]);
                let u = tri.n[i];
                let nb_t = tri.n[(i + 1) % 3]; // across c–a
                let nc_t = tri.n[(i + 2) % 3]; // across a–b
                // t: a b c → (a, b, p) and (a, p, c).
                self.tris[t] = Tri { v: [a, b, pi], n: [NONE; 3] };
                self.tris.push(Tri { v: [a, pi, c], n: [NONE; 3] });
                let t1 = self.tris.len() - 1;
                self.link(t, a, b, nc_t);
                self.link(t1, c, a, nb_t);
                self.link(t, a, pi, t1);
                stack.extend([t, t1]);
                if u != NONE {
                    let ut = self.tris[u];
                    let j = Self::edge_index(&ut, b, c).expect("shared edge");
                    let d = ut.v[j];
                    // Neighbours of u across d–b... find by edges.
                    let opposite = |v: usize| ut.n[(0..3).find(|&k| ut.v[k] == v).expect("vertex of u")];
                    let (n_cd, n_db) = (opposite(b), opposite(c));
                    // u: d c b (ccw) → (d, c, p) and (d, p, b).
                    self.tris[u] = Tri { v: [d, c, pi], n: [NONE; 3] };
                    self.tris.push(Tri { v: [d, pi, b], n: [NONE; 3] });
                    let u1 = self.tris.len() - 1;
                    self.link(u, c, d, n_cd);
                    self.link(u1, d, b, n_db);
                    self.link(u, d, pi, u1);
                    self.link(u, c, pi, t1);
                    self.link(u1, pi, b, t);
                    stack.extend([u, u1]);
                } else {
                    self.link(t1, pi, c, NONE);
                    self.link(t, b, pi, NONE);
                }
            }
        }
        // Legalise the edges opposite the new point.
        while let Some(t) = stack.pop() {
            let tri = self.tris[t];
            let Some(k) = (0..3).find(|&k| tri.v[k] == pi) else { continue };
            let u = tri.n[k];
            if u == NONE {
                continue;
            }
            let (a, b) = (tri.v[(k + 1) % 3], tri.v[(k + 2) % 3]);
            let ut = self.tris[u];
            let Some(j) = Self::edge_index(&ut, a, b) else { continue };
            let d = ut.v[j];
            if incircle(self.pts[pi], self.pts[a], self.pts[b], self.pts[d]) <= 0.0 {
                continue;
            }
            // The quad p-a-d-b must be convex for the flip.
            if orient(self.pts[pi], self.pts[a], self.pts[d]) <= 0.0 || orient(self.pts[pi], self.pts[d], self.pts[b]) <= 0.0 {
                continue;
            }
            let n_pa = tri.n[(k + 2) % 3]; // across p–a (opposite b)
            let n_bp = tri.n[(k + 1) % 3]; // across b–p (opposite a)
            let n_ad = ut.n[(0..3).find(|&q| ut.v[q] == b).unwrap()]; // across a–d (opposite b)
            let n_db = ut.n[(0..3).find(|&q| ut.v[q] == a).unwrap()]; // across d–b (opposite a)
            self.tris[t] = Tri { v: [pi, a, d], n: [NONE; 3] };
            self.tris[u] = Tri { v: [pi, d, b], n: [NONE; 3] };
            self.link(t, pi, a, n_pa);
            self.link(t, a, d, n_ad);
            self.link(u, d, b, n_db);
            self.link(u, b, pi, n_bp);
            self.link(t, pi, d, u);
            stack.push(t);
            stack.push(u);
        }
        self.last = t;
        pi
    }

    fn edges(&self) -> HashSet<(usize, usize)> {
        let mut e = HashSet::with_capacity(3 * self.tris.len());
        for t in &self.tris {
            for i in 0..3 {
                let (a, b) = (t.v[i], t.v[(i + 1) % 3]);
                e.insert((a.min(b), a.max(b)));
            }
        }
        e
    }
}

/// The power-of-two distance from a segment's end in (len/3, 2len/3]
/// (concentric shells round the vertex the constraint starts at).
fn shell_distance(len: f64) -> f64 {
    let mut d = 2f64.powf((len / 2.0).log2().round());
    while d > 2.0 * len / 3.0 {
        d /= 2.0;
    }
    while d <= len / 3.0 {
        d *= 2.0;
    }
    d
}

/// Meshes the regions. `h`: target edge length for the finite elements
/// (`None`: the coarsest conforming mesh, for the exact integrals).
pub(crate) fn mesh(regions: &[Region], h: Option<f64>) -> Result<Mesh, String> {
    let (pool, segs) = graph(regions, h);
    if pool.points.len() < 3 || segs.is_empty() {
        return Err("the section has no area".into());
    }
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in &pool.points {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let solid_at = |p: P| -> bool {
        if regions.iter().any(|r| r.opening && r.contains(p)) {
            return false;
        }
        regions.iter().any(|r| !r.opening && r.contains(p))
    };
    let mut dt = Delaunay::new(lo, hi);
    // Map pool index → triangulation index.
    let mut map = vec![0usize; pool.points.len()];
    for (i, &p) in pool.points.iter().enumerate() {
        map[i] = dt.insert(p);
    }
    let mut pending: Vec<(usize, usize)> = segs.iter().map(|&(a, b)| (map[a], map[b])).filter(|(a, b)| a != b).collect();
    // Endpoints of the input constraints (where shells are centred).
    let corners: HashSet<usize> = pending.iter().flat_map(|&(a, b)| [a, b]).collect();
    if let Some(h) = h {
        // Interior lattice (rows h·√3/2 apart, alternate rows shifted by h/2).
        let dy = h * 3f64.sqrt() / 2.0;
        let rows = ((hi[1] - lo[1]) / dy).ceil() as usize + 1;
        let cols = ((hi[0] - lo[0]) / h).ceil() as usize + 2;
        let seg_pts: Vec<(P, P)> = segs.iter().map(|&(a, b)| (pool.points[a], pool.points[b])).collect();
        for r in 0..rows {
            let y = lo[1] + r as f64 * dy;
            let shift = if r % 2 == 1 { 0.5 * h } else { 0.0 };
            for c in 0..cols {
                let p = [lo[0] + shift + c as f64 * h, y];
                if p[0] > hi[0] || !solid_at(p) {
                    continue;
                }
                let near = seg_pts.iter().any(|&(a, b)| {
                    (p[0] - a[0].max(b[0]) <= 0.5 * h && a[0].min(b[0]) - p[0] <= 0.5 * h)
                        && (p[1] - a[1].max(b[1]) <= 0.5 * h && a[1].min(b[1]) - p[1] <= 0.5 * h)
                        && point_segment(p, a, b).0 < 0.5 * h
                });
                if !near {
                    dt.insert(p);
                }
            }
        }
    }
    // Recover the constraints.
    let mut passes = 0;
    loop {
        let edges = dt.edges();
        let mut missing = Vec::new();
        let mut kept = Vec::with_capacity(pending.len());
        for &(a, b) in &pending {
            if edges.contains(&(a.min(b), a.max(b))) {
                kept.push((a, b));
            } else {
                missing.push((a, b));
            }
        }
        if missing.is_empty() {
            break;
        }
        passes += 1;
        if passes > 60 || dt.pts.len() > 400_000 {
            return Err("the section could not be meshed (constraint recovery did not finish); check for very thin slivers or nearly touching edges".into());
        }
        pending = kept;
        for (a, b) in missing {
            let (pa, pb) = (dt.pts[a], dt.pts[b]);
            let len = (pb[0] - pa[0]).hypot(pb[1] - pa[1]);
            let (from, to, t) = match (corners.contains(&a), corners.contains(&b)) {
                (true, false) => (pa, pb, shell_distance(len) / len),
                (false, true) => (pb, pa, shell_distance(len) / len),
                _ => (pa, pb, 0.5),
            };
            let m = [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t];
            let v = dt.insert(m);
            if v == a || v == b {
                return Err("the section could not be meshed (points closer than the merge tolerance)".into());
            }
            pending.push((a, v));
            pending.push((v, b));
        }
    }
    // Keep the triangles inside a solid part.
    let mut points: Vec<P> = Vec::new();
    let mut index = vec![NONE; dt.pts.len()];
    let mut triangles = Vec::new();
    let mut part = Vec::new();
    for t in &dt.tris {
        if t.v.iter().any(|&v| v < 3) {
            continue;
        }
        let [a, b, c] = t.v.map(|v| dt.pts[v]);
        if orient(a, b, c) <= 0.0 {
            continue;
        }
        let g = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0];
        if regions.iter().any(|r| r.opening && r.contains(g)) {
            continue;
        }
        let Some(owner) = (0..regions.len()).rev().find(|&k| !regions[k].opening && regions[k].contains(g)) else { continue };
        let tri = t.v.map(|v| {
            if index[v] == NONE {
                index[v] = points.len();
                points.push(dt.pts[v]);
            }
            index[v]
        });
        triangles.push(tri);
        part.push(owner);
    }
    if triangles.is_empty() {
        return Err("the section has no solid area".into());
    }
    Ok(Mesh { points, triangles, part })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(y0: f64, z0: f64, y1: f64, z1: f64) -> Vec<P> {
        vec![[y0, z0], [y1, z0], [y1, z1], [y0, z1]]
    }

    fn total_area(m: &Mesh) -> f64 {
        (0..m.triangles.len()).map(|t| m.area(t)).sum()
    }

    #[test]
    fn rectangle_and_hole_areas_are_exact() {
        let r = vec![Region { loops: vec![rect(0.0, 0.0, 1.0, 0.5), rect(0.2, 0.1, 0.4, 0.3)], opening: false }];
        let m = mesh(&r, None).unwrap();
        assert!((total_area(&m) - (0.5 - 0.04)).abs() < 1e-14, "{}", total_area(&m));
        let f = mesh(&r, Some(0.05)).unwrap();
        assert!((total_area(&f) - 0.46).abs() < 1e-13);
        assert!(f.min_angle() > 20.0, "{}", f.min_angle());
        let g = f.refined();
        assert!((total_area(&g) - 0.46).abs() < 1e-13);
        assert_eq!(g.triangles.len(), 4 * f.triangles.len());
    }

    #[test]
    fn overlapping_parts_and_openings() {
        // Two overlapping squares: the union, the later one owning the overlap.
        let r = vec![
            Region { loops: vec![rect(0.0, 0.0, 1.0, 1.0)], opening: false },
            Region { loops: vec![rect(0.5, 0.5, 1.5, 1.5)], opening: false },
            Region { loops: vec![rect(0.1, 0.1, 0.3, 0.3)], opening: true },
        ];
        let m = mesh(&r, None).unwrap();
        assert!((total_area(&m) - (1.75 - 0.04)).abs() < 1e-13, "{}", total_area(&m));
        let second: f64 = (0..m.triangles.len()).filter(|&t| m.part[t] == 1).map(|t| m.area(t)).sum();
        assert!((second - 1.0).abs() < 1e-13);
    }

    #[test]
    fn thin_plates_touching_and_small_angles() {
        // A T: a flange on a stem, the stem's top edge a part of the flange's
        // bottom edge (T junction); and a 10° wedge.
        let r = vec![
            Region { loops: vec![rect(0.0, 0.45, 0.9, 0.55)], opening: false },
            Region { loops: vec![rect(0.9, 0.0, 1.0, 1.0)], opening: false },
        ];
        for h in [None, Some(0.04)] {
            let m = mesh(&r, h).unwrap();
            assert!((total_area(&m) - (0.09 + 0.1)).abs() < 1e-13);
        }
        let a = 10f64.to_radians();
        let wedge = vec![Region { loops: vec![vec![[0.0, 0.0], [1.0, 0.0], [a.cos(), a.sin()]]], opening: false }];
        let m = mesh(&wedge, Some(0.05)).unwrap();
        let exact = 0.5 * a.sin();
        assert!((total_area(&m) - exact).abs() < 1e-13);
    }
}
