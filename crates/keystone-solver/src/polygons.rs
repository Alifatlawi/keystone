//! Plane polygons with holes: an area less its openings (or the part of a
//! load area under an opening) and triangles to draw or integrate them.
//!
//! [`split`] overlays a polygon and cutting polygons (openings) and returns
//! the faces inside the polygon, each with the cutters covering it;
//! [`difference`] and [`intersection`] keep the faces outside or inside the
//! cutters. [`triangulate`] covers a face with triangles by a constrained
//! Delaunay triangulation (the analysis mesher's), so concave outlines and
//! holes are handled.

use crate::analysis::area_mesh::{cdt::Cdt, planar};
use keystone_core::geometry::{P2, inside, point_segment, segment_intersection, signed_area};

/// A plane region: an outline and holes (each a closed polygon).
#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    pub outer: Vec<P2>,
    pub holes: Vec<Vec<P2>>,
}

impl Region {
    /// Area of the outline less the holes.
    pub fn area(&self) -> f64 {
        signed_area(&self.outer).abs() - self.holes.iter().map(|h| signed_area(h).abs()).sum::<f64>()
    }

    pub fn contains(&self, q: P2) -> bool {
        inside(q, &self.outer) && !self.holes.iter().any(|h| inside(q, h))
    }
}

/// The faces of polygon `a` overlaid with the polygons `cutters`, each with
/// the indices of the cutters that cover it. Points closer than `tol` are
/// merged.
pub fn split(a: &[P2], cutters: &[Vec<P2>], tol: f64) -> Vec<(Region, Vec<usize>)> {
    let polys: Vec<&[P2]> = std::iter::once(a).chain(cutters.iter().map(|c| c.as_slice())).filter(|p| p.len() >= 3).collect();
    if a.len() < 3 {
        return Vec::new();
    }
    let mut pts: Vec<P2> = Vec::new();
    let point = |p: P2, pts: &mut Vec<P2>| -> usize {
        if let Some(k) = pts.iter().position(|q| (q[0] - p[0]).hypot(q[1] - p[1]) <= tol) {
            return k;
        }
        pts.push(p);
        pts.len() - 1
    };
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for (i, p) in polys.iter().enumerate() {
        let n = p.len();
        for k in 0..n {
            let (s, e) = (p[k], p[(k + 1) % n]);
            let len = (e[0] - s[0]).hypot(e[1] - s[1]);
            if len <= tol {
                continue;
            }
            let mut ts = vec![0.0, 1.0];
            for (j, q) in polys.iter().enumerate() {
                if i == j {
                    continue;
                }
                let m = q.len();
                for l in 0..m {
                    let (c, d) = (q[l], q[(l + 1) % m]);
                    if let Some((t, _)) = segment_intersection(s, e, c, d) {
                        ts.push(t);
                    }
                    let (dist, t) = point_segment(c, s, e);
                    if dist <= tol {
                        ts.push(t);
                    }
                }
            }
            ts.sort_by(f64::total_cmp);
            let at = |t: f64| [s[0] + (e[0] - s[0]) * t, s[1] + (e[1] - s[1]) * t];
            let ids: Vec<usize> = ts.iter().map(|&t| point(at(t), &mut pts)).collect();
            for w in ids.windows(2) {
                if w[0] != w[1] {
                    edges.push((w[0], w[1]));
                }
            }
        }
    }
    let f = planar::faces(&pts, &edges);
    let to_pts = |l: &[usize]| -> Vec<P2> { l.iter().map(|&i| pts[i]).collect() };
    let mut out = Vec::new();
    for face in &f.faces {
        let q = planar::interior_point(&pts, face);
        if !inside(q, a) {
            continue;
        }
        let covered: Vec<usize> = cutters.iter().enumerate().filter(|(_, c)| c.len() >= 3 && inside(q, c)).map(|(k, _)| k).collect();
        out.push((Region { outer: to_pts(&face.outer), holes: face.holes.iter().map(|h| to_pts(h)).collect() }, covered));
    }
    out
}

/// Polygon `a` less the polygons `cutters`.
pub fn difference(a: &[P2], cutters: &[Vec<P2>], tol: f64) -> Vec<Region> {
    split(a, cutters, tol).into_iter().filter(|(_, c)| c.is_empty()).map(|(r, _)| r).collect()
}

/// The parts of polygon `a` covered by any of the polygons `cutters`.
pub fn intersection(a: &[P2], cutters: &[Vec<P2>], tol: f64) -> Vec<Region> {
    split(a, cutters, tol).into_iter().filter(|(_, c)| !c.is_empty()).map(|(r, _)| r).collect()
}

/// Triangles (counter-clockwise) covering a region; empty when it cannot
/// be triangulated (degenerate input).
pub fn triangulate(r: &Region) -> Vec<[P2; 3]> {
    if r.outer.len() < 3 {
        return Vec::new();
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in &r.outer {
        for d in 0..2 {
            lo[d] = lo[d].min(p[d]);
            hi[d] = hi[d].max(p[d]);
        }
    }
    let mut cdt = Cdt::new(lo, hi);
    let mut pos: std::collections::HashMap<u32, P2> = std::collections::HashMap::new();
    let mut loops: Vec<Vec<u32>> = Vec::new();
    for l in std::iter::once(&r.outer).chain(r.holes.iter()) {
        let v: Vec<u32> = l
            .iter()
            .map(|&p| {
                let k = cdt.insert(p);
                pos.entry(k).or_insert(p);
                k
            })
            .collect();
        loops.push(v);
    }
    for l in &loops {
        for k in 0..l.len() {
            let (a, b) = (l[k], l[(k + 1) % l.len()]);
            if a != b && cdt.constrain(a, b).is_err() {
                return Vec::new();
            }
        }
    }
    cdt.keep_inside(|c| r.contains(c));
    cdt.triangles().iter().filter_map(|(v, _, _)| Some([*pos.get(&v[0])?, *pos.get(&v[1])?, *pos.get(&v[2])?])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }

    fn tri_area(t: &[P2; 3]) -> f64 {
        0.5 * ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[1][1] - t[0][1]) * (t[2][0] - t[0][0]))
    }

    #[test]
    fn slab_less_openings_inside_across_and_at_the_edge() {
        let tol = 1e-9;
        let slab = rect(0.0, 0.0, 6.0, 4.0);
        // Inside: one face with a hole.
        let d = difference(&slab, &[rect(2.0, 1.0, 3.0, 3.0)], tol);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].holes.len(), 1);
        assert!((d[0].area() - 22.0).abs() < 1e-12);
        let t = triangulate(&d[0]);
        assert!((t.iter().map(tri_area).sum::<f64>() - 22.0).abs() < 1e-9);
        assert!(t.iter().all(|x| tri_area(x) > 0.0));
        // Across the edge: the slab outline changes.
        let d = difference(&slab, &[rect(5.0, 1.0, 7.0, 2.0)], tol);
        assert_eq!(d.len(), 1);
        assert!(d[0].holes.is_empty() && (d[0].area() - 23.0).abs() < 1e-12);
        let i = intersection(&slab, &[rect(5.0, 1.0, 7.0, 2.0)], tol);
        assert!((i.iter().map(Region::area).sum::<f64>() - 1.0).abs() < 1e-12);
        // At a corner, sharing two edges.
        let d = difference(&slab, &[rect(0.0, 0.0, 1.0, 1.0)], tol);
        assert!((d.iter().map(Region::area).sum::<f64>() - 23.0).abs() < 1e-12);
        // A strip across the whole slab cuts it in two.
        let d = difference(&slab, &[rect(2.0, -1.0, 3.0, 5.0)], tol);
        assert_eq!(d.len(), 2);
        assert!((d.iter().map(Region::area).sum::<f64>() - 20.0).abs() < 1e-12);
        // Concave L-shape triangulated.
        let l = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 2.0], [2.0, 2.0], [2.0, 4.0], [0.0, 4.0]];
        let r = Region { outer: l, holes: vec![] };
        assert!((triangulate(&r).iter().map(tri_area).sum::<f64>() - 12.0).abs() < 1e-9);
    }
}
