//! Quadrilateral meshing of a general region (any simple polygon, with
//! required interior points and constraint lines).
//!
//! Method (triangulate, pair, split):
//! 1. The boundary and constraint chains are given with their final nodes.
//!    When every chain has an even number of segments, every other node is a
//!    vertex of a *coarse* triangulation of size 2h and the skipped nodes are
//!    the midpoints of its boundary edges.
//! 2. Interior points on a square lattice of spacing 2h aligned with the
//!    longest boundary edge, kept at least 0.6·2h from the boundary, the
//!    constraint lines and the required points, are triangulated with the
//!    coarse boundary by a constrained Delaunay triangulation.
//! 3. Pairs of triangles are merged into quadrilaterals greedily, best shape
//!    first (no pair across a constraint).
//! 4. Every quadrilateral is split into four and every remaining triangle
//!    into three quadrilaterals through its edge midpoints and centroid, so
//!    the mesh is all quadrilaterals of size h whose boundary nodes are
//!    exactly the given ones.
//! 5. Laplacian smoothing of the new interior nodes, a move kept only when
//!    it does not worsen the elements around the node.
//!
//! When a chain has an odd number of segments the triangulation uses every
//! node with spacing h and step 4 is skipped: the mesh is then
//! quadrilateral-dominant with a few triangles.

use super::cdt::Cdt;
use super::geometry::*;
use super::Node;
use std::collections::HashMap;

pub(crate) struct GeneralInput<'a> {
    /// 2D positions of the fixed nodes.
    pub fixed: &'a [P2],
    /// Boundary loop as chains (counter-clockwise): each chain lists the
    /// nodes of one sub-edge from its start, without its end (the next
    /// chain's start).
    pub boundary: &'a [Vec<u32>],
    /// Holes, each a closed loop of chains like the boundary (either
    /// direction); no element is made inside them.
    pub holes: &'a [Vec<Vec<u32>>],
    /// Constraint chains inside the region, both ends included.
    pub constraints: &'a [Vec<u32>],
    /// Required interior points.
    pub points: &'a [u32],
    /// Target element size.
    pub size: f64,
}

pub(crate) struct GeneralMesh {
    /// Positions of the new nodes (2D).
    pub nodes: Vec<P2>,
    /// Elements, counter-clockwise; triangles repeat their last node.
    pub elements: Vec<[Node; 4]>,
}

/// Quality used for pairing and smoothing: 1 for a square, falling to 0 as a
/// corner angle approaches 0 or 180°; negative for a non-convex element.
pub(crate) fn shape_quality(p: &[P2]) -> f64 {
    let n = p.len();
    let ideal = if n == 3 { std::f64::consts::FRAC_PI_3 } else { std::f64::consts::FRAC_PI_2 };
    let mut worst = 1.0f64;
    for k in 0..n {
        let (a, b, c) = (p[(k + n - 1) % n], p[k], p[(k + 1) % n]);
        let o = orient(a, b, c);
        let la = dist2(a, b);
        let lc = dist2(b, c);
        if !(o > 1e-14 * la * lc) {
            return -1.0;
        }
        let u = sub2(c, b);
        let v = sub2(a, b);
        let angle = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]);
        let dev = if angle > ideal { (angle - ideal) / (std::f64::consts::PI - ideal) } else { (ideal - angle) / ideal };
        worst = worst.min(1.0 - dev);
    }
    worst
}

pub(crate) fn mesh(input: &GeneralInput) -> Result<GeneralMesh, String> {
    let split = input.boundary.iter().all(|c| c.len() % 2 == 0)
        && input.holes.iter().flatten().all(|c| c.len() % 2 == 0)
        && input.constraints.iter().all(|c| (c.len() - 1) % 2 == 0);
    let h = input.size * if split { 2.0 } else { 1.0 };
    let pos = |n: u32| input.fixed[n as usize];

    // Coarse chains: vertices and, when splitting, the node between each pair.
    let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
    let mut coarse_loop: Vec<u32> = Vec::new();
    let all_loop: Vec<u32> = input.boundary.iter().flatten().copied().collect();
    if all_loop.len() < 3 {
        return Err("the region has fewer than 3 boundary nodes".into());
    }
    for (c, chain) in input.boundary.iter().enumerate() {
        let next = input.boundary[(c + 1) % input.boundary.len()][0];
        if split {
            let mut k = 0;
            while k < chain.len() {
                let a = chain[k];
                let b = if k + 2 < chain.len() { chain[k + 2] } else { next };
                coarse_loop.push(a);
                mid.insert((a.min(b), a.max(b)), chain[k + 1]);
                k += 2;
            }
        } else {
            coarse_loop.extend_from_slice(chain);
        }
    }
    // Holes: coarse loops like the boundary.
    let mut coarse_holes: Vec<Vec<u32>> = Vec::new();
    let mut hole_loops: Vec<Vec<u32>> = Vec::new();
    for hole in input.holes {
        let mut coarse = Vec::new();
        for (c, chain) in hole.iter().enumerate() {
            let next = hole[(c + 1) % hole.len()][0];
            if split {
                let mut k = 0;
                while k < chain.len() {
                    let a = chain[k];
                    let b = if k + 2 < chain.len() { chain[k + 2] } else { next };
                    coarse.push(a);
                    mid.insert((a.min(b), a.max(b)), chain[k + 1]);
                    k += 2;
                }
            } else {
                coarse.extend_from_slice(chain);
            }
        }
        hole_loops.push(hole.iter().flatten().copied().collect());
        coarse_holes.push(coarse);
    }
    let mut coarse_constraints: Vec<Vec<u32>> = Vec::new();
    for chain in input.constraints {
        if split {
            let v: Vec<u32> = chain.iter().step_by(2).copied().collect();
            for (k, w) in v.windows(2).enumerate() {
                mid.insert((w[0].min(w[1]), w[0].max(w[1])), chain[2 * k + 1]);
            }
            coarse_constraints.push(v);
        } else {
            coarse_constraints.push(chain.clone());
        }
    }
    let poly: Vec<P2> = all_loop.iter().map(|&n| pos(n)).collect();
    let coarse_poly: Vec<P2> = coarse_loop.iter().map(|&n| pos(n)).collect();
    let hole_polys: Vec<Vec<P2>> = hole_loops.iter().map(|l| l.iter().map(|&n| pos(n)).collect()).collect();
    let in_domain = |p: P2| inside(p, &poly) && !hole_polys.iter().any(|h| inside(p, h));

    // Lattice aligned with the longest coarse boundary segment.
    let nc = coarse_poly.len();
    let longest = (0..nc).max_by(|&i, &j| dist2(coarse_poly[i], coarse_poly[(i + 1) % nc]).total_cmp(&dist2(coarse_poly[j], coarse_poly[(j + 1) % nc]))).unwrap();
    let (o, e) = (coarse_poly[longest], coarse_poly[(longest + 1) % nc]);
    let l = dist2(o, e).max(1e-300);
    let u = [(e[0] - o[0]) / l, (e[1] - o[1]) / l];
    let v = [-u[1], u[0]];
    let (mut smin, mut smax, mut tmin, mut tmax) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for p in &poly {
        let d = sub2(*p, o);
        let (s, t) = (d[0] * u[0] + d[1] * u[1], d[0] * v[0] + d[1] * v[1]);
        smin = smin.min(s);
        smax = smax.max(s);
        tmin = tmin.min(t);
        tmax = tmax.max(t);
    }
    let segments: Vec<(P2, P2)> = (0..nc)
        .map(|k| (coarse_poly[k], coarse_poly[(k + 1) % nc]))
        .chain(coarse_constraints.iter().flat_map(|c| c.windows(2).map(|w| (pos(w[0]), pos(w[1])))))
        .chain(coarse_holes.iter().flat_map(|l| (0..l.len()).map(|k| (pos(l[k]), pos(l[(k + 1) % l.len()])))))
        .collect();
    let clearance = 0.6 * h;
    let mut lattice: Vec<P2> = Vec::new();
    let (i0, i1) = ((smin / h).floor() as i64, (smax / h).ceil() as i64);
    let (j0, j1) = ((tmin / h).floor() as i64, (tmax / h).ceil() as i64);
    if (i1 - i0 + 1) * (j1 - j0 + 1) > 4_000_000 {
        return Err("the element size is too small for this area (over 4 million points)".into());
    }
    for i in i0..=i1 {
        for j in j0..=j1 {
            let (s, t) = (i as f64 * h, j as f64 * h);
            let p = [o[0] + u[0] * s + v[0] * t, o[1] + u[1] * s + v[1] * t];
            if !in_domain(p) {
                continue;
            }
            if segments.iter().any(|&(a, b)| point_segment(p, a, b).0 < clearance) {
                continue;
            }
            if input.points.iter().any(|&q| dist2(p, pos(q)) < clearance) {
                continue;
            }
            lattice.push(p);
        }
    }

    // Triangulate.
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in &poly {
        for d in 0..2 {
            lo[d] = lo[d].min(p[d]);
            hi[d] = hi[d].max(p[d]);
        }
    }
    let mut cdt = Cdt::new(lo, hi);
    let mut vertex_node: HashMap<u32, Node> = HashMap::new();
    let mut fixed_vertex: HashMap<u32, u32> = HashMap::new();
    let mut add_fixed = |cdt: &mut Cdt, n: u32| -> u32 {
        if let Some(&v) = fixed_vertex.get(&n) {
            return v;
        }
        let v = cdt.insert(pos(n));
        fixed_vertex.insert(n, v);
        vertex_node.insert(v, Node::Fixed(n));
        v
    };
    let loop_v: Vec<u32> = coarse_loop.iter().map(|&n| add_fixed(&mut cdt, n)).collect();
    let con_v: Vec<Vec<u32>> = coarse_constraints.iter().map(|c| c.iter().map(|&n| add_fixed(&mut cdt, n)).collect()).collect();
    let hole_v: Vec<Vec<u32>> = coarse_holes.iter().map(|c| c.iter().map(|&n| add_fixed(&mut cdt, n)).collect()).collect();
    for &n in input.points {
        add_fixed(&mut cdt, n);
    }
    let mut nodes: Vec<P2> = Vec::new();
    for p in &lattice {
        let v = cdt.insert(*p);
        if let std::collections::hash_map::Entry::Vacant(e) = vertex_node.entry(v) {
            e.insert(Node::New(nodes.len() as u32));
            nodes.push(*p);
        }
    }
    let distinct: std::collections::HashSet<u32> = loop_v.iter().chain(hole_v.iter().flatten()).copied().collect();
    if distinct.len() != loop_v.len() + hole_v.iter().map(Vec::len).sum::<usize>() {
        return Err("boundary nodes coincide".into());
    }
    for k in 0..loop_v.len() {
        cdt.constrain(loop_v[k], loop_v[(k + 1) % loop_v.len()]).map_err(|e| e.0)?;
    }
    for c in &con_v {
        for w in c.windows(2) {
            cdt.constrain(w[0], w[1]).map_err(|e| e.0)?;
        }
    }
    for l in &hole_v {
        for k in 0..l.len() {
            cdt.constrain(l[k], l[(k + 1) % l.len()]).map_err(|e| e.0)?;
        }
    }
    if hole_v.is_empty() {
        cdt.keep_inside(|c| inside(c, &poly));
    } else {
        cdt.keep_inside(in_domain);
    }
    let tris = cdt.triangles();
    if tris.is_empty() {
        return Err("triangulation is empty".into());
    }
    let node_of = |v: u32| vertex_node[&v];
    let npos = |nodes: &Vec<P2>, n: Node| match n {
        Node::Fixed(i) => pos(i),
        Node::New(i) => nodes[i as usize],
    };

    // Pair triangles into quadrilaterals, best first.
    let mut pairs: Vec<(f64, usize, usize, [Node; 4])> = Vec::new();
    for (t, (v, fixed, nbr)) in tris.iter().enumerate() {
        for k in 0..3 {
            let u = nbr[k] as usize;
            if fixed[k] || nbr[k] == u32::MAX || u <= t {
                continue;
            }
            let (p, a, b) = (v[k], v[(k + 1) % 3], v[(k + 2) % 3]);
            let w = tris[u].0;
            let Some(d) = w.iter().copied().find(|&x| x != a && x != b) else { continue };
            let quad = [node_of(p), node_of(a), node_of(d), node_of(b)];
            let q = shape_quality(&quad.map(|n| npos(&nodes, n)));
            if q > 0.25 {
                pairs.push((q, t, u, quad));
            }
        }
    }
    pairs.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
    let mut used = vec![false; tris.len()];
    let mut quads: Vec<[Node; 4]> = Vec::new();
    for (_, t, u, quad) in pairs {
        if used[t] || used[u] {
            continue;
        }
        used[t] = true;
        used[u] = true;
        quads.push(quad);
    }
    let triangles: Vec<[Node; 3]> = tris
        .iter()
        .enumerate()
        .filter(|(t, _)| !used[*t])
        .map(|(_, (v, _, _))| v.map(node_of))
        .collect();

    let mut elements: Vec<[Node; 4]> = Vec::new();
    if split {
        let mut midpoints: HashMap<(Node, Node), Node> = HashMap::new();
        let mut midpoint = |nodes: &mut Vec<P2>, a: Node, b: Node| -> Node {
            if let (Node::Fixed(x), Node::Fixed(y)) = (a, b) {
                if let Some(&m) = mid.get(&(x.min(y), x.max(y))) {
                    return Node::Fixed(m);
                }
            }
            let key = if a < b { (a, b) } else { (b, a) };
            *midpoints.entry(key).or_insert_with(|| {
                let p = lerp2(npos(nodes, a), npos(nodes, b), 0.5);
                nodes.push(p);
                Node::New(nodes.len() as u32 - 1)
            })
        };
        for q in &quads {
            let m: [Node; 4] = std::array::from_fn(|k| midpoint(&mut nodes, q[k], q[(k + 1) % 4]));
            let c = q.iter().map(|&n| npos(&nodes, n)).fold([0.0; 2], |s, p| [s[0] + p[0] / 4.0, s[1] + p[1] / 4.0]);
            nodes.push(c);
            let c = Node::New(nodes.len() as u32 - 1);
            elements.push([q[0], m[0], c, m[3]]);
            elements.push([m[0], q[1], m[1], c]);
            elements.push([c, m[1], q[2], m[2]]);
            elements.push([m[3], c, m[2], q[3]]);
        }
        for t in &triangles {
            let m: [Node; 3] = std::array::from_fn(|k| midpoint(&mut nodes, t[k], t[(k + 1) % 3]));
            let c = t.iter().map(|&n| npos(&nodes, n)).fold([0.0; 2], |s, p| [s[0] + p[0] / 3.0, s[1] + p[1] / 3.0]);
            nodes.push(c);
            let c = Node::New(nodes.len() as u32 - 1);
            elements.push([t[0], m[0], c, m[2]]);
            elements.push([m[0], t[1], m[1], c]);
            elements.push([m[2], c, m[1], t[2]]);
        }
    } else {
        elements.extend(quads);
        elements.extend(triangles.iter().map(|t| [t[0], t[1], t[2], t[2]]));
    }
    smooth(&mut nodes, &elements, &pos);
    Ok(GeneralMesh { nodes, elements })
}

fn element_points(nodes: &[P2], e: &[Node; 4], fixed: &dyn Fn(u32) -> P2) -> Vec<P2> {
    let n = if e[3] == e[2] { 3 } else { 4 };
    e[..n]
        .iter()
        .map(|&x| match x {
            Node::Fixed(i) => fixed(i),
            Node::New(i) => nodes[i as usize],
        })
        .collect()
}

/// Laplacian smoothing of the new nodes; a move is kept only when the worst
/// element around the node does not get worse.
fn smooth(nodes: &mut [P2], elements: &[[Node; 4]], fixed: &dyn Fn(u32) -> P2) {
    let n = nodes.len();
    let mut around: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut neighbours: Vec<Vec<Node>> = vec![Vec::new(); n];
    for (k, e) in elements.iter().enumerate() {
        let m = if e[3] == e[2] { 3 } else { 4 };
        for i in 0..m {
            if let Node::New(a) = e[i] {
                around[a as usize].push(k);
                neighbours[a as usize].push(e[(i + 1) % m]);
                neighbours[a as usize].push(e[(i + m - 1) % m]);
            }
        }
    }
    for list in &mut neighbours {
        list.sort();
        list.dedup();
    }
    let pos = |nodes: &[P2], x: Node| match x {
        Node::Fixed(i) => fixed(i),
        Node::New(i) => nodes[i as usize],
    };
    for _ in 0..8 {
        for a in 0..n {
            if neighbours[a].is_empty() {
                continue;
            }
            let worst = |nodes: &[P2]| around[a].iter().map(|&k| shape_quality(&element_points(nodes, &elements[k], fixed))).fold(f64::INFINITY, f64::min);
            let before = worst(nodes);
            let target = neighbours[a].iter().fold([0.0; 2], |s, &x| {
                let p = pos(nodes, x);
                [s[0] + p[0], s[1] + p[1]]
            });
            let target = [target[0] / neighbours[a].len() as f64, target[1] / neighbours[a].len() as f64];
            let old = nodes[a];
            nodes[a] = target;
            if worst(nodes) < before {
                nodes[a] = old;
            }
        }
    }
}
