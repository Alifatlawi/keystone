//! Faces of a plane graph: the regions a set of non-crossing segments
//! divides the plane into, with holes.
//!
//! Every edge is walked once in each direction, always turning as far right
//! as possible at each vertex, so each walk goes around one face with the
//! face on its left: bounded faces counter-clockwise, the outside of each
//! connected piece clockwise. Edges with the same face on both sides
//! (dangling lines, bridges between separate loops) are taken out and
//! reported as *loose* edges (constraints of the face they lie in), and the
//! walk is repeated. The clockwise outline of a piece that lies inside a
//! bounded face of another piece is a hole of the smallest such face.

use super::geometry::{P2, dist2, inside, lerp2, point_segment, signed_area, sub2};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// A bounded face: its outline (counter-clockwise) and holes (clockwise),
/// as point indices.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Face {
    pub outer: Vec<usize>,
    pub holes: Vec<Vec<usize>>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Faces {
    pub faces: Vec<Face>,
    /// Edges with the same face on both sides.
    pub loose: Vec<(usize, usize)>,
}

fn key(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

/// Closed walks around the faces of the graph with edges `set`.
fn walks(pts: &[P2], set: &BTreeSet<(usize, usize)>) -> Vec<Vec<usize>> {
    let mut around: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &(a, b) in set {
        around.entry(a).or_default().push(b);
        around.entry(b).or_default().push(a);
    }
    for (&v, list) in around.iter_mut() {
        let angle = |w: usize| {
            let d = sub2(pts[w], pts[v]);
            d[1].atan2(d[0])
        };
        list.sort_by(|&x, &y| angle(x).total_cmp(&angle(y)).then(x.cmp(&y)));
    }
    let mut used: HashSet<(usize, usize)> = HashSet::new();
    let mut out = Vec::new();
    for &(a, b) in set {
        for start in [(a, b), (b, a)] {
            if used.contains(&start) {
                continue;
            }
            let mut walk = Vec::new();
            let (mut u, mut v) = start;
            loop {
                used.insert((u, v));
                walk.push(u);
                let list = &around[&v];
                let pos = list.iter().position(|&w| w == u).expect("edge in both lists");
                let w = list[(pos + list.len() - 1) % list.len()];
                u = v;
                v = w;
                if (u, v) == start || walk.len() > 4 * set.len() + 4 {
                    break;
                }
            }
            out.push(walk);
        }
    }
    out
}

/// The faces of the graph of points `pts` and edges `edges` (which must not
/// cross; edges may touch only at their end points).
pub(crate) fn faces(pts: &[P2], edges: &[(usize, usize)]) -> Faces {
    let mut set: BTreeSet<(usize, usize)> = edges.iter().filter(|e| e.0 != e.1).map(|&(a, b)| key(a, b)).collect();
    let mut loose = Vec::new();
    let loops = loop {
        let loops = walks(pts, &set);
        let mut bad: BTreeSet<(usize, usize)> = BTreeSet::new();
        for l in &loops {
            let mut seen: HashSet<(usize, usize)> = HashSet::new();
            for k in 0..l.len() {
                let (u, v) = (l[k], l[(k + 1) % l.len()]);
                if seen.contains(&(v, u)) {
                    bad.insert(key(u, v));
                }
                seen.insert((u, v));
            }
        }
        if bad.is_empty() {
            break loops;
        }
        for e in bad {
            set.remove(&e);
            loose.push(e);
        }
    };
    let poly = |l: &[usize]| -> Vec<P2> { l.iter().map(|&i| pts[i]).collect() };
    let mut faces: Vec<(Face, f64, Vec<P2>)> = Vec::new();
    let mut outlines: Vec<Vec<usize>> = Vec::new();
    for l in loops {
        let a = signed_area(&poly(&l));
        if a > 0.0 {
            let p = poly(&l);
            faces.push((Face { outer: l, holes: Vec::new() }, a, p));
        } else {
            outlines.push(l);
        }
    }
    for l in outlines {
        let own: HashSet<usize> = l.iter().copied().collect();
        let q = pts[l[0]];
        let host = faces
            .iter()
            .enumerate()
            .filter(|(_, (f, _, p))| !f.outer.iter().any(|v| own.contains(v)) && inside(q, p))
            .min_by(|x, y| x.1 .1.total_cmp(&y.1 .1))
            .map(|(k, _)| k);
        if let Some(k) = host {
            faces[k].0.holes.push(l);
        }
    }
    Faces { faces: faces.into_iter().map(|f| f.0).collect(), loose }
}

/// A point strictly inside `face` (off its holes): just to the left of the
/// middle of its longest outline edge, nearer to it than to any other edge.
pub(crate) fn interior_point(pts: &[P2], face: &Face) -> P2 {
    let n = face.outer.len();
    let k = (0..n)
        .max_by(|&i, &j| {
            let li = dist2(pts[face.outer[i]], pts[face.outer[(i + 1) % n]]);
            let lj = dist2(pts[face.outer[j]], pts[face.outer[(j + 1) % n]]);
            li.total_cmp(&lj)
        })
        .unwrap_or(0);
    let (a, b) = (pts[face.outer[k]], pts[face.outer[(k + 1) % n]]);
    let len = dist2(a, b).max(1e-300);
    let m = lerp2(a, b, 0.5);
    let normal = [-(b[1] - a[1]) / len, (b[0] - a[0]) / len];
    let mut d = 0.5 * len;
    for (li, l) in std::iter::once(&face.outer).chain(face.holes.iter()).enumerate() {
        let c = l.len();
        for i in 0..c {
            if li == 0 && i == k {
                continue;
            }
            d = d.min(point_segment(m, pts[l[i]], pts[l[(i + 1) % c]]).0);
        }
    }
    let s = 0.5 * d;
    [m[0] + normal[0] * s, m[1] + normal[1] * s]
}

/// True when `q` is inside the face (inside its outline, outside its holes).
pub(crate) fn face_contains(pts: &[P2], face: &Face, q: P2) -> bool {
    let poly = |l: &[usize]| -> Vec<P2> { l.iter().map(|&i| pts[i]).collect() };
    inside(q, &poly(&face.outer)) && !face.holes.iter().any(|h| inside(q, &poly(h)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn square_with_a_hole_a_dangling_line_and_a_bridge() {
        // Outer square 0-3, inner square 4-7, a bridge 0–4, a dangling line 2–8.
        let pts = vec![
            [0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0],
            [4.0, 4.0], [6.0, 4.0], [6.0, 6.0], [4.0, 6.0],
            [8.0, 8.0],
        ];
        let mut edges: Vec<(usize, usize)> = (0..4).map(|k| (k, (k + 1) % 4)).collect();
        edges.extend((0..4).map(|k| (4 + k, 4 + (k + 1) % 4)));
        edges.push((0, 4));
        edges.push((2, 8));
        let f = faces(&pts, &edges);
        assert_eq!(f.faces.len(), 2, "{f:?}");
        let mut loose = f.loose.clone();
        loose.sort();
        assert_eq!(loose, vec![(0, 4), (2, 8)]);
        let outer = f.faces.iter().find(|x| x.outer.contains(&0)).unwrap();
        assert_eq!(outer.holes.len(), 1);
        let inner = f.faces.iter().find(|x| x.outer.contains(&5)).unwrap();
        assert!(inner.holes.is_empty());
        let q = interior_point(&pts, outer);
        assert!(face_contains(&pts, outer, q) && !face_contains(&pts, inner, q));
        let q = interior_point(&pts, inner);
        assert!(face_contains(&pts, inner, q) && !face_contains(&pts, outer, q));
    }

    #[test]
    fn a_line_across_splits_a_face() {
        let pts = vec![[0.0, 0.0], [2.0, 0.0], [4.0, 0.0], [4.0, 2.0], [2.0, 2.0], [0.0, 2.0]];
        let mut edges: Vec<(usize, usize)> = (0..6).map(|k| (k, (k + 1) % 6)).collect();
        edges.push((1, 4));
        let f = faces(&pts, &edges);
        assert_eq!(f.faces.len(), 2);
        assert!(f.loose.is_empty());
        let total: f64 = f.faces.iter().map(|x| signed_area(&x.outer.iter().map(|&i| pts[i]).collect::<Vec<_>>())).sum();
        assert!((total - 8.0).abs() < 1e-12);
    }
}
