//! Automatic cells: the closed regions bounded by frames in a plane (the
//! beam grid of a floor, or the rafters and purlins of a sloped roof).
//!
//! The frames in the plane form a planar graph: their end points are nodes,
//! frames are cut where they cross or where another frame ends on them
//! (T-junctions), dangling frames (cantilevers) are pruned. The bounded
//! faces of the graph, traced with the face on the left (at every node the
//! sharpest left turn), are the cells. A cell's corners are the nodes where
//! its boundary turns; each must be a joint (a crossing of two frames
//! without a joint is reported, since the beams are not connected there).

use super::geometry::*;
use super::layout::tolerance;
use keystone_core::{FrameId, JointId, Model};
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone)]
struct Node {
    p: V2,
    joint: Option<JointId>,
}

/// The planar graph of frames in a plane, with its bounded faces.
#[derive(Debug, Clone)]
pub struct CellGraph {
    plane: PlaneFrame,
    nodes: Vec<Node>,
    /// Bounded faces as node cycles (counter-clockwise) with their areas.
    faces: Vec<(Vec<usize>, f64)>,
    tol: f64,
    /// Frames on the boundary of at least one face.
    pub used: BTreeSet<FrameId>,
}

/// A cell: corner joints in order, or why it cannot be used.
pub type Cell = Result<Vec<JointId>, String>;

impl CellGraph {
    /// The graph of `frames` lying in `plane` (both ends within the
    /// tolerance of it); other frames are ignored.
    pub fn new(model: &Model, plane: PlaneFrame, frames: impl IntoIterator<Item = FrameId>) -> Self {
        let (lo, hi) = model.bounds();
        let tol = tolerance(model, norm3(sub3(hi, lo)));
        let mut segs: Vec<(V2, V2, JointId, JointId, FrameId)> = Vec::new();
        for f in frames {
            let Some(fr) = model.frames.get(f) else { continue };
            let (Some(a), Some(b)) = (model.joints.get(fr.joint_i), model.joints.get(fr.joint_j)) else { continue };
            if plane.offset(a.position).abs() > tol || plane.offset(b.position).abs() > tol {
                continue;
            }
            let (a2, b2) = (plane.to_2d(a.position), plane.to_2d(b.position));
            if dist2(a2, b2) > tol {
                segs.push((a2, b2, fr.joint_i, fr.joint_j, f));
            }
        }
        // Cut parameters per segment: ends, crossings, T-junctions, overlaps.
        let mut cuts: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; segs.len()];
        let mut order: Vec<usize> = (0..segs.len()).collect();
        let xmin = |s: &(V2, V2, JointId, JointId, FrameId)| s.0[0].min(s.1[0]);
        let xmax = |s: &(V2, V2, JointId, JointId, FrameId)| s.0[0].max(s.1[0]);
        order.sort_by(|&a, &b| xmin(&segs[a]).total_cmp(&xmin(&segs[b])));
        for (oi, &i) in order.iter().enumerate() {
            for &j in &order[oi + 1..] {
                if xmin(&segs[j]) > xmax(&segs[i]) + tol {
                    break;
                }
                let (a, b, c, d) = (segs[i].0, segs[i].1, segs[j].0, segs[j].1);
                let (ymin_i, ymax_i) = (a[1].min(b[1]), a[1].max(b[1]));
                if c[1].min(d[1]) > ymax_i + tol || c[1].max(d[1]) < ymin_i - tol {
                    continue;
                }
                for (p, on, cut) in [(c, (a, b), i), (d, (a, b), i), (a, (c, d), j), (b, (c, d), j)] {
                    let (t, dist) = segment_foot(p, on.0, on.1);
                    if dist <= tol && t > 0.0 && t < 1.0 {
                        cuts[cut].push(t);
                    }
                }
                if let Some((t, u)) = segment_intersection(a, b, c, d) {
                    cuts[i].push(t);
                    cuts[j].push(u);
                }
            }
        }
        // Nodes, merged within the tolerance (hashed on a grid).
        let mut nodes: Vec<Node> = Vec::new();
        let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        let cell = 4.0 * tol;
        let mut node_of = |p: V2, joint: Option<JointId>, nodes: &mut Vec<Node>| -> usize {
            let key = ((p[0] / cell).floor() as i64, (p[1] / cell).floor() as i64);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if let Some(list) = grid.get(&(key.0 + dx, key.1 + dy)) {
                        for &k in list {
                            if dist2(nodes[k].p, p) <= tol {
                                if nodes[k].joint.is_none() {
                                    nodes[k].joint = joint;
                                }
                                return k;
                            }
                        }
                    }
                }
            }
            nodes.push(Node { p, joint });
            grid.entry(key).or_default().push(nodes.len() - 1);
            nodes.len() - 1
        };
        let mut edges: HashMap<(usize, usize), FrameId> = HashMap::new();
        for (k, s) in segs.iter().enumerate() {
            let mut ts = std::mem::take(&mut cuts[k]);
            ts.sort_by(f64::total_cmp);
            let len = dist2(s.0, s.1);
            ts.dedup_by(|x, y| (*x - *y).abs() * len <= tol);
            let ids: Vec<usize> = ts
                .iter()
                .map(|&t| {
                    let joint = if t == 0.0 { Some(s.2) } else if t == 1.0 { Some(s.3) } else { None };
                    node_of(lerp2(s.0, s.1, t), joint, &mut nodes)
                })
                .collect();
            for w in ids.windows(2) {
                if w[0] != w[1] {
                    edges.entry((w[0].min(w[1]), w[0].max(w[1]))).or_insert(s.4);
                }
            }
        }
        // Adjacency without dangling edges.
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
        for &(a, b) in edges.keys() {
            adj[a].push(b);
            adj[b].push(a);
        }
        let mut stack: Vec<usize> = (0..nodes.len()).filter(|&k| adj[k].len() == 1).collect();
        while let Some(k) = stack.pop() {
            if adj[k].len() != 1 {
                continue;
            }
            let o = adj[k][0];
            adj[k].clear();
            adj[o].retain(|&x| x != k);
            if adj[o].len() == 1 {
                stack.push(o);
            }
        }
        for (k, list) in adj.iter_mut().enumerate() {
            let p = nodes[k].p;
            list.sort_by(|&a, &b| {
                let (pa, pb) = (nodes[a].p, nodes[b].p);
                (pa[1] - p[1]).atan2(pa[0] - p[0]).total_cmp(&(pb[1] - p[1]).atan2(pb[0] - p[0]))
            });
            list.dedup();
        }
        // Faces: from u→v turn as far left as possible at v.
        let mut seen: HashSet<(usize, usize)> = HashSet::new();
        let mut faces = Vec::new();
        let mut used = BTreeSet::new();
        for u in 0..nodes.len() {
            for &v in &adj[u] {
                if seen.contains(&(u, v)) {
                    continue;
                }
                let mut cycle = vec![u];
                let (mut a, mut b) = (u, v);
                let mut ok = true;
                loop {
                    seen.insert((a, b));
                    let around = &adj[b];
                    let idx = around.iter().position(|&x| x == a).unwrap_or(0);
                    let next = around[(idx + around.len() - 1) % around.len()];
                    (a, b) = (b, next);
                    if a == u && b == v {
                        break;
                    }
                    if cycle.len() > nodes.len() * 2 + 4 {
                        ok = false;
                        break;
                    }
                    cycle.push(a);
                }
                if !ok {
                    continue;
                }
                let poly: Vec<V2> = cycle.iter().map(|&k| nodes[k].p).collect();
                let area = signed_area(&poly);
                if area > tol * tol {
                    for k in 0..cycle.len() {
                        let (p, q) = (cycle[k], cycle[(k + 1) % cycle.len()]);
                        if let Some(f) = edges.get(&(p.min(q), p.max(q))) {
                            used.insert(*f);
                        }
                    }
                    faces.push((cycle, area));
                }
            }
        }
        Self { plane, nodes, faces, tol, used }
    }

    /// Number of bounded faces.
    pub fn len(&self) -> usize {
        self.faces.len()
    }

    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// The corner joints of face `k`.
    fn corners(&self, model: &Model, k: usize) -> Cell {
        let (cycle, _) = &self.faces[k];
        let distinct: HashSet<usize> = cycle.iter().copied().collect();
        let poly: Vec<V2> = cycle.iter().map(|&n| self.nodes[n].p).collect();
        let where_ = |p: V2| {
            let q = self.plane.to_3d(p);
            format!("({:.3}, {:.3}, {:.3})", q[0], q[1], q[2])
        };
        if distinct.len() != cycle.len() {
            return Err(format!("the cell near {} is not a simple polygon (frames meet it at one point only)", where_(poly[0])));
        }
        // Frames not connected to the boundary inside the cell.
        let inside: HashSet<usize> = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(n, node)| !distinct.contains(n) && contains(&poly, node.p) && boundary_distance(&poly, node.p) > self.tol)
            .map(|(n, _)| n)
            .collect();
        if !inside.is_empty() {
            return Err(format!("the cell near {} has frames inside that do not reach its sides", where_(poly[0])));
        }
        let n = cycle.len();
        let mut out = Vec::new();
        for i in 0..n {
            let (a, b, c) = (poly[(i + n - 1) % n], poly[i], poly[(i + 1) % n]);
            let ac = sub2(c, a);
            let len = dot2(ac, ac).sqrt();
            if len > 0.0 && cross2(ac, sub2(b, a)).abs() / len <= self.tol {
                continue;
            }
            let node = &self.nodes[cycle[i]];
            let joint = node.joint.or_else(|| model.joint_at(self.plane.to_3d(node.p), self.tol));
            match joint {
                Some(j) => out.push(j),
                None => {
                    return Err(format!(
                        "frames cross at {} without a joint: divide them at their intersection first",
                        where_(node.p)
                    ));
                }
            }
        }
        if out.len() < 3 { Err("the cell is degenerate".into()) } else { Ok(out) }
    }

    /// The cell around plane point `p` (the smallest face containing it).
    pub fn cell_around(&self, model: &Model, p: V3) -> Cell {
        let q = self.plane.to_2d(p);
        let best = (0..self.faces.len())
            .filter(|&k| contains(&self.faces[k].0.iter().map(|&n| self.nodes[n].p).collect::<Vec<_>>(), q))
            .min_by(|&a, &b| self.faces[a].1.total_cmp(&self.faces[b].1));
        match best {
            Some(k) => self.corners(model, k),
            None => Err("no closed cell of frames around this point".into()),
        }
    }

    /// Every cell of the graph.
    pub fn cells(&self, model: &Model) -> Vec<Cell> {
        (0..self.faces.len()).map(|k| self.corners(model, k)).collect()
    }
}

/// The cell of frames around `point` in the plane through it with normal
/// `normal` (all frames of the model in that plane bound cells).
pub fn cell_at(model: &Model, point: V3, normal: V3) -> Cell {
    let plane = PlaneFrame::from_normal(point, normal).ok_or("the plane normal is zero")?;
    CellGraph::new(model, plane, model.frames.ids()).cell_around(model, point)
}

/// Every cell bounded by `frames`: level frames are grouped by elevation;
/// the rest (and level frames that bound no level cell) by the planes that
/// two frames sharing a joint span (sloped roofs). Returns the cells and
/// messages about the ones that could not be used.
pub fn cells_of_frames(model: &Model, frames: &BTreeSet<FrameId>) -> (Vec<Vec<JointId>>, Vec<String>) {
    let (lo, hi) = model.bounds();
    let tol = tolerance(model, norm3(sub3(hi, lo)));
    let ends = |f: FrameId| {
        let fr = &model.frames[f];
        (model.joints[fr.joint_i].position, model.joints[fr.joint_j].position)
    };
    let frames: Vec<FrameId> = frames.iter().copied().filter(|&f| model.frames.contains(f)).collect();
    let mut cells: Vec<Vec<JointId>> = Vec::new();
    let mut seen: HashSet<Vec<JointId>> = HashSet::new();
    let mut messages: Vec<String> = Vec::new();
    let mut add = |graph: &CellGraph, cells: &mut Vec<Vec<JointId>>, messages: &mut Vec<String>| {
        for c in graph.cells(model) {
            match c {
                Ok(c) => {
                    let mut key = c.clone();
                    key.sort();
                    if seen.insert(key) {
                        cells.push(c);
                    }
                }
                Err(e) => messages.push(e),
            }
        }
    };
    // Level frames by elevation.
    let mut levels: Vec<(f64, Vec<FrameId>)> = Vec::new();
    for &f in &frames {
        let (a, b) = ends(f);
        if (a[2] - b[2]).abs() > tol {
            continue;
        }
        match levels.iter_mut().find(|(z, _)| (*z - a[2]).abs() <= tol) {
            Some((_, list)) => list.push(f),
            None => levels.push((a[2], vec![f])),
        }
    }
    let mut used: BTreeSet<FrameId> = BTreeSet::new();
    for (z, list) in &levels {
        let Some(plane) = PlaneFrame::from_normal([0.0, 0.0, *z], [0.0, 0.0, 1.0]) else { continue };
        let g = CellGraph::new(model, plane, list.iter().copied());
        used.extend(g.used.iter().copied());
        add(&g, &mut cells, &mut messages);
    }
    // Other planes, spanned by two frames that share a joint.
    let mut rest: Vec<FrameId> = frames.iter().copied().filter(|f| !used.contains(f)).collect();
    while let Some(f) = rest.first().copied() {
        let fr = &model.frames[f];
        let (a, b) = ends(f);
        let plane = rest[1..].iter().find_map(|&g| {
            let gr = &model.frames[g];
            let shared = [gr.joint_i, gr.joint_j].iter().any(|j| *j == fr.joint_i || *j == fr.joint_j);
            if !shared {
                return None;
            }
            let (c, d) = ends(g);
            let n = cross3(sub3(b, a), sub3(d, c));
            (norm3(n) > 1e-6 * norm3(sub3(b, a)) * norm3(sub3(d, c))).then(|| PlaneFrame::from_normal(a, n)).flatten()
        });
        let Some(plane) = plane else {
            rest.remove(0);
            continue;
        };
        let in_plane: Vec<FrameId> = rest
            .iter()
            .copied()
            .filter(|&g| {
                let (c, d) = ends(g);
                plane.offset(c).abs() <= tol && plane.offset(d).abs() <= tol
            })
            .collect();
        let g = CellGraph::new(model, plane, in_plane.iter().copied());
        add(&g, &mut cells, &mut messages);
        rest.retain(|x| !in_plane.contains(x) && *x != f);
    }
    messages.sort();
    messages.dedup();
    (cells, messages)
}
