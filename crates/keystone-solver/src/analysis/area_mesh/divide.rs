//! Sub-edge divisions, balancing of mapped regions and meshing each region.

use super::*;

pub(super) fn region_edges(r: &Region) -> Vec<(usize, usize)> {
    let n = r.boundary.len();
    let mut v: Vec<(usize, usize)> = (0..n).map(|k| (r.boundary[k], r.boundary[(k + 1) % n])).collect();
    for c in &r.constraints {
        v.extend(c.windows(2).map(|w| (w[0], w[1])));
    }
    for h in &r.holes {
        let m = h.len();
        v.extend((0..m).map(|k| (h[k], h[(k + 1) % m])));
    }
    v
}

/// The number of segments an area wants on the sub-edge a–b.
pub(super) fn wish(w: &AreaWork, a: P3, b: P3) -> u32 {
    let len = dist3(a, b);
    match w.mesh.method {
        MeshMethod::None => 1,
        MeshMethod::MaxSize { size } | MeshMethod::Auto { size } => ((len / size) * (1.0 - 1e-9)).ceil().max(1.0) as u32,
        MeshMethod::Divisions { n12, n23 } => {
            let n = w.corners3.len();
            let side_n = |k: usize| if n == 4 && k % 2 == 1 { n23 } else { n12 } as f64;
            // On a side of the area: its share of the side's divisions.
            let mid = lerp3(a, b, 0.5);
            for k in 0..n {
                let (c, d) = (w.corners3[k], w.corners3[(k + 1) % n]);
                let l = dist3(c, d);
                if w.arc_chord[k] {
                    // A chord of an arc: its divisions are the arc's points.
                    let on = |p: P3| dist3(p, c) <= 1e-6 * l || dist3(p, d) <= 1e-6 * l;
                    if on(a) && on(b) {
                        return 1;
                    }
                    continue;
                }
                let near = |p: P3| {
                    let t = (dot3(sub3(p, c), sub3(d, c)) / (l * l)).clamp(0.0, 1.0);
                    dist3(p, lerp3(c, d, t)) <= 1e-6 * l
                };
                if near(a) && near(b) && near(mid) {
                    return (side_n(k) * len / l).round().max(1.0) as u32;
                }
            }
            // Inside the area: the finest size of its sides.
            let h = (0..n).map(|k| dist3(w.corners3[k], w.corners3[(k + 1) % n]) / side_n(k)).fold(f64::INFINITY, f64::min);
            ((len / h) * (1.0 - 1e-9)).ceil().max(1.0) as u32
        }
    }
}

/// Sides of a mapped region as lists of boundary edges (pool id pairs).
pub(super) fn sides(r: &Region, c: [usize; 4]) -> [Vec<(usize, usize)>; 4] {
    let n = r.boundary.len();
    std::array::from_fn(|s| {
        let (from, to) = (c[s], c[(s + 1) % 4]);
        let mut v = Vec::new();
        let mut i = from;
        while i != to {
            v.push((r.boundary[i], r.boundary[(i + 1) % n]));
            i = (i + 1) % n;
        }
        v
    })
}

/// Raises sub-edge counts until mapped regions have equal opposite sides and
/// general regions even counts; regions that cannot be balanced become general.
pub(super) fn balance(regions: &mut [Region], general: &mut [bool], count: &mut BTreeMap<(usize, usize), u32>, initial: &BTreeMap<(usize, usize), u32>, pool: &Pool) {
    let len = |k: (usize, usize)| dist3(pool.pos[k.0], pool.pos[k.1]);
    // A mapped region is not allowed to raise a sub-edge beyond this; it is
    // meshed as a general region (with a graded mesh) instead.
    let limit = |k: (usize, usize)| 3 * initial[&k] + 4;
    for round in 0..400 {
        let mut changed = false;
        for (ri, r) in regions.iter().enumerate() {
            if general[ri] {
                for (a, b) in region_edges(r) {
                    let c = count.get_mut(&key(a, b)).unwrap();
                    if *c % 2 == 1 {
                        *c += 1;
                        changed = true;
                    }
                }
                continue;
            }
            let s = sides(r, r.mapped.unwrap());
            let total = |side: &Vec<(usize, usize)>, count: &BTreeMap<(usize, usize), u32>| side.iter().map(|&(a, b)| count[&key(a, b)]).sum::<u32>();
            for (x, y) in [(0, 2), (1, 3)] {
                let (tx, ty) = (total(&s[x], count), total(&s[y], count));
                if tx == ty {
                    continue;
                }
                let (small, diff) = if tx < ty { (&s[x], ty - tx) } else { (&s[y], tx - ty) };
                // Add one segment at a time to the sub-edge with the longest segments.
                let mut raised: HashMap<(usize, usize), u32> = HashMap::new();
                for _ in 0..diff {
                    let now = |k: (usize, usize)| count[&k] + raised.get(&k).copied().unwrap_or(0);
                    let &(a, b) = small.iter().max_by(|p, q| (len(key(p.0, p.1)) / now(key(p.0, p.1)) as f64).total_cmp(&(len(key(q.0, q.1)) / now(key(q.0, q.1)) as f64))).unwrap();
                    *raised.entry(key(a, b)).or_insert(0) += 1;
                }
                changed = true;
                if round > 200 || raised.iter().any(|(&k, &n)| count[&k] + n > limit(k)) {
                    general[ri] = true;
                    break;
                }
                for (k, n) in raised {
                    *count.get_mut(&k).unwrap() += n;
                }
            }
        }
        if !changed {
            return;
        }
    }
}

/// A fixed node of a region: a pool point or the i-th node of a sub-edge
/// (counted from the sub-edge's smaller pool id).
#[derive(Debug, Clone, Copy)]
pub(super) enum FixedRef {
    Pool(usize),
    Edge((usize, usize), u32),
}

pub(super) struct RegionOut {
    pub(super) fixed: Vec<FixedRef>,
    pub(super) new_nodes: Vec<P3>,
    pub(super) elements: Vec<[Node; 4]>,
}

/// The fixed nodes handed to a region mesher.
pub(super) struct Fixed<'a> {
    pool: &'a Pool,
    count: &'a BTreeMap<(usize, usize), u32>,
    refs: Vec<FixedRef>,
    pos: Vec<P3>,
    of_pool: HashMap<usize, u32>,
}

impl Fixed<'_> {
    fn pool_point(&mut self, p: usize) -> u32 {
        if let Some(&k) = self.of_pool.get(&p) {
            return k;
        }
        self.refs.push(FixedRef::Pool(p));
        self.pos.push(self.pool.pos[p]);
        let k = (self.refs.len() - 1) as u32;
        self.of_pool.insert(p, k);
        k
    }

    /// The nodes of sub-edge a–b from a (included) to b (excluded).
    fn chain(&mut self, a: usize, b: usize) -> Vec<u32> {
        let k = key(a, b);
        let n = self.count[&k];
        let mut v = vec![self.pool_point(a)];
        for i in 1..n {
            let idx = if a == k.0 { i } else { n - i };
            self.refs.push(FixedRef::Edge(k, idx));
            self.pos.push(lerp3(self.pool.pos[k.0], self.pool.pos[k.1], idx as f64 / n as f64));
            v.push((self.refs.len() - 1) as u32);
        }
        v
    }
}

pub(super) fn mesh_region(r: &Region, general: bool, w: &AreaWork, pool: &Pool, count: &BTreeMap<(usize, usize), u32>) -> Result<RegionOut, String> {
    let mut fx = Fixed { pool, count, refs: Vec::new(), pos: Vec::new(), of_pool: HashMap::new() };
    let nb = r.boundary.len();
    let boundary: Vec<Vec<u32>> = (0..nb).map(|k| fx.chain(r.boundary[k], r.boundary[(k + 1) % nb])).collect();
    if !general {
        let c = r.mapped.unwrap();
        let sides: [Vec<u32>; 4] = std::array::from_fn(|s| {
            let (from, to) = (c[s], c[(s + 1) % 4]);
            let mut v = Vec::new();
            let mut i = from;
            while i != to {
                v.extend_from_slice(&boundary[i]);
                i = (i + 1) % nb;
            }
            v.push(boundary[to][0]);
            v
        });
        let pos3 = |k: u32| fx.pos[k as usize];
        let (new_nodes, elements) = mapped::mesh(&sides, &pos3, &w.plane)?;
        return Ok(RegionOut { fixed: fx.refs, new_nodes, elements });
    }
    let mut constraints: Vec<Vec<u32>> = Vec::new();
    for c in &r.constraints {
        for seg in c.windows(2) {
            let mut v = fx.chain(seg[0], seg[1]);
            v.push(fx.pool_point(seg[1]));
            constraints.push(v);
        }
    }
    let holes: Vec<Vec<Vec<u32>>> =
        r.holes.iter().map(|h| (0..h.len()).map(|k| fx.chain(h[k], h[(k + 1) % h.len()])).collect()).collect();
    let points: Vec<u32> = r.interior.iter().map(|&p| fx.pool_point(p)).collect();
    let fixed2: Vec<P2> = fx.pos.iter().map(|&p| w.plane.to2(p)).collect();
    let size = match w.mesh.method {
        MeshMethod::MaxSize { size } | MeshMethod::Auto { size } => size,
        _ => {
            // Divisions: the mean segment length of the boundary.
            let n: u32 = (0..nb).map(|k| count[&key(r.boundary[k], r.boundary[(k + 1) % nb])]).sum();
            let perimeter: f64 = (0..nb).map(|k| dist3(pool.pos[r.boundary[k]], pool.pos[r.boundary[(k + 1) % nb]])).sum();
            perimeter / n.max(1) as f64
        }
    };
    let input = unstructured::GeneralInput { fixed: &fixed2, boundary: &boundary, holes: &holes, constraints: &constraints, points: &points, size };
    let m = unstructured::mesh(&input)?;
    let new_nodes: Vec<P3> = if w.warped {
        let c2: [P2; 4] = std::array::from_fn(|k| w.plane.to2(w.corners3[k]));
        let c3: [P3; 4] = std::array::from_fn(|k| w.corners3[k]);
        m.nodes.iter().map(|&q| {
            let uv = inverse_bilinear(&c2, q);
            bilinear3(&c3, uv[0], uv[1])
        }).collect()
    } else {
        m.nodes.iter().map(|&q| w.plane.to3(q)).collect()
    };
    Ok(RegionOut { fixed: fx.refs, new_nodes, elements: m.elements })
}
