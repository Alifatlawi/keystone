//! Plane polygons: the plane of a polygon of joints, 2D polygon tests and the
//! exact area (and first moments) of the overlap of two simple polygons.
//!
//! Used by area objects and openings (which areas an opening cuts, the net
//! area of an area with openings), by the model check and by the load
//! checks. The meshing, display triangulation and polygon booleans with
//! holes live in `keystone_solver::polygons`.

/// A point in a plane.
pub type P2 = [f64; 2];
/// A point in space.
pub type P3 = [f64; 3];

fn sub3(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot3(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit3(a: P3) -> Option<P3> {
    let l = dot3(a, a).sqrt();
    (l > 0.0 && l.is_finite()).then(|| [a[0] / l, a[1] / l, a[2] / l])
}

/// The mean plane of a polygon (Newell's normal through the centroid of its
/// corners) with in-plane axes: `e1` along global X projected on the plane
/// (global Y for planes normal to X), `e2 = n × e1`. The polygon is
/// counter-clockwise in these axes when seen from +`n`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PolygonPlane {
    pub origin: P3,
    pub e1: P3,
    pub e2: P3,
    pub n: P3,
}

impl PolygonPlane {
    /// `None` for fewer than three points or a polygon without area.
    pub fn of_polygon(points: &[P3]) -> Option<Self> {
        let k = points.len();
        if k < 3 {
            return None;
        }
        let mut nn = [0.0; 3];
        let mut c = [0.0; 3];
        for i in 0..k {
            let (a, b) = (points[i], points[(i + 1) % k]);
            nn[0] += (a[1] - b[1]) * (a[2] + b[2]);
            nn[1] += (a[2] - b[2]) * (a[0] + b[0]);
            nn[2] += (a[0] - b[0]) * (a[1] + b[1]);
            for d in 0..3 {
                c[d] += a[d] / k as f64;
            }
        }
        let n = unit3(nn)?;
        Some(Self::with_normal(c, n))
    }

    /// The plane through `origin` with unit normal `n`.
    pub fn with_normal(origin: P3, n: P3) -> Self {
        let x = if n[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
        let d = dot3(x, n);
        let e1 = unit3([x[0] - d * n[0], x[1] - d * n[1], x[2] - d * n[2]]).unwrap_or([1.0, 0.0, 0.0]);
        let e2 = cross3(n, e1);
        Self { origin, e1, e2, n }
    }

    pub fn to2(&self, p: P3) -> P2 {
        let d = sub3(p, self.origin);
        [dot3(d, self.e1), dot3(d, self.e2)]
    }

    pub fn to3(&self, q: P2) -> P3 {
        std::array::from_fn(|k| self.origin[k] + self.e1[k] * q[0] + self.e2[k] * q[1])
    }

    /// Signed distance of `p` from the plane.
    pub fn height(&self, p: P3) -> f64 {
        dot3(sub3(p, self.origin), self.n)
    }
}

/// Twice the signed area (positive counter-clockwise).
fn twice_area(poly: &[P2]) -> f64 {
    let n = poly.len();
    (0..n).map(|k| poly[k][0] * poly[(k + 1) % n][1] - poly[(k + 1) % n][0] * poly[k][1]).sum()
}

/// Signed area of a polygon (positive counter-clockwise).
pub fn signed_area(poly: &[P2]) -> f64 {
    0.5 * twice_area(poly)
}

/// Signed area and centroid of a polygon (the centroid of the corners for a
/// polygon without area).
pub fn area_centroid(poly: &[P2]) -> (f64, P2) {
    let n = poly.len();
    let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
    for k in 0..n {
        let (p, q) = (poly[k], poly[(k + 1) % n]);
        let c = p[0] * q[1] - q[0] * p[1];
        a += c;
        cx += (p[0] + q[0]) * c;
        cy += (p[1] + q[1]) * c;
    }
    if a.abs() <= f64::MIN_POSITIVE || n == 0 {
        let m = n.max(1) as f64;
        return (0.0, [poly.iter().map(|p| p[0]).sum::<f64>() / m, poly.iter().map(|p| p[1]).sum::<f64>() / m]);
    }
    (0.5 * a, [cx / (3.0 * a), cy / (3.0 * a)])
}

/// Even-odd point in polygon test.
pub fn inside(p: P2, poly: &[P2]) -> bool {
    let n = poly.len();
    let mut c = false;
    for k in 0..n {
        let (a, b) = (poly[k], poly[(k + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            c = !c;
        }
    }
    c
}

/// Distance from `p` to segment a–b and the parameter of the nearest point.
pub fn point_segment(p: P2, a: P2, b: P2) -> (f64, f64) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let q = [a[0] + d[0] * t, a[1] + d[1] * t];
    (((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt(), t)
}

/// Distance from `p` to the boundary of `poly`.
pub fn boundary_distance(p: P2, poly: &[P2]) -> f64 {
    let n = poly.len();
    (0..n).map(|k| point_segment(p, poly[k], poly[(k + 1) % n]).0).fold(f64::INFINITY, f64::min)
}

/// Parameters (t on a–b, u on c–d) of the crossing of two segments that are
/// not parallel, when it lies on both (0..=1).
pub fn segment_intersection(a: P2, b: P2, c: P2, d: P2) -> Option<(f64, f64)> {
    let r = [b[0] - a[0], b[1] - a[1]];
    let s = [d[0] - c[0], d[1] - c[1]];
    let den = r[0] * s[1] - r[1] * s[0];
    let scale = (r[0].hypot(r[1]) * s[0].hypot(s[1])).max(f64::MIN_POSITIVE);
    if den.abs() <= 1e-12 * scale {
        return None;
    }
    let q = [c[0] - a[0], c[1] - a[1]];
    let t = (q[0] * s[1] - q[1] * s[0]) / den;
    let u = (q[0] * r[1] - q[1] * r[0]) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some((t, u))
}

/// True when no two edges of the polygon cross or touch except neighbours at
/// their shared corner (and no corner lies on another edge).
pub fn is_simple(poly: &[P2], tol: f64) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        for j in i + 1..n {
            let (c, d) = (poly[j], poly[(j + 1) % n]);
            let adjacent = j == i + 1 || (i == 0 && j == n - 1);
            if adjacent {
                // Neighbours must not fold back onto each other: the far end
                // of one may not lie on the other.
                let (far_i, far_j) = if j == i + 1 { (a, d) } else { (b, c) };
                if point_segment(far_j, a, b).0 <= tol || point_segment(far_i, c, d).0 <= tol {
                    return false;
                }
                continue;
            }
            if segment_intersection(a, b, c, d).is_some() {
                return false;
            }
            if point_segment(c, a, b).0 <= tol || point_segment(d, a, b).0 <= tol || point_segment(a, c, d).0 <= tol || point_segment(b, c, d).0 <= tol {
                return false;
            }
        }
    }
    true
}

/// Area and first moments (∫x dA, ∫y dA) of the overlap of two simple
/// polygons (either orientation; convex or not), exactly: by Green's theorem
/// over the boundary of the overlap, which is made of the parts of each
/// polygon's edges lying inside the other (edges shared in the same
/// direction counted once, in opposite directions not at all).
pub fn overlap_moments(a: &[P2], b: &[P2], tol: f64) -> (f64, f64, f64) {
    if a.len() < 3 || b.len() < 3 {
        return (0.0, 0.0, 0.0);
    }
    let ccw = |p: &[P2]| -> Vec<P2> {
        let mut v = p.to_vec();
        if twice_area(&v) < 0.0 {
            v.reverse();
        }
        v
    };
    let (a, b) = (ccw(a), ccw(b));
    let (mut area, mut mx, mut my) = (0.0, 0.0, 0.0);
    let mut add = |p: P2, q: P2| {
        let c = p[0] * q[1] - q[0] * p[1];
        area += 0.5 * c;
        mx += (p[0] + q[0]) * c / 6.0;
        my += (p[1] + q[1]) * c / 6.0;
    };
    for (this, other, first) in [(&a, &b, true), (&b, &a, false)] {
        let n = this.len();
        let m = other.len();
        for k in 0..n {
            let (p, q) = (this[k], this[(k + 1) % n]);
            let len = (q[0] - p[0]).hypot(q[1] - p[1]);
            if len <= 0.0 {
                continue;
            }
            let mut ts = vec![0.0, 1.0];
            for j in 0..m {
                let (c, d) = (other[j], other[(j + 1) % m]);
                if let Some((t, _)) = segment_intersection(p, q, c, d) {
                    ts.push(t);
                }
                let (dist, t) = point_segment(c, p, q);
                if dist <= tol {
                    ts.push(t);
                }
            }
            ts.sort_by(f64::total_cmp);
            for w in ts.windows(2) {
                if (w[1] - w[0]) * len <= tol * 1e-3 {
                    continue;
                }
                let lerp = |t: f64| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
                let mid = lerp(0.5 * (w[0] + w[1]));
                // On the other polygon's boundary?
                let on = (0..m).find(|&j| point_segment(mid, other[j], other[(j + 1) % m]).0 <= tol);
                let keep = match on {
                    Some(j) => {
                        let (c, d) = (other[j], other[(j + 1) % m]);
                        first && (q[0] - p[0]) * (d[0] - c[0]) + (q[1] - p[1]) * (d[1] - c[1]) > 0.0
                    }
                    None => inside(mid, other),
                };
                if keep {
                    add(lerp(w[0]), lerp(w[1]));
                }
            }
        }
    }
    (area, mx, my)
}

/// Why the polygon `points` cannot be an area or an opening (`None` when it
/// can): fewer than 3 distinct corners, not plane within the tolerance, edges
/// crossing or touching, or no area. Concave polygons are allowed.
pub fn polygon_problem(model: &crate::Model, points: &[[f64; 3]]) -> Option<String> {
    let tol = model.merge_tolerance();
    let mut distinct: Vec<[f64; 3]> = Vec::new();
    for p in points {
        if distinct.iter().any(|q| crate::distance(*p, *q) <= tol) {
            return Some("two corners are at the same point".into());
        }
        distinct.push(*p);
    }
    if points.len() < 3 {
        return Some("it needs at least 3 corners".into());
    }
    let Some(plane) = PolygonPlane::of_polygon(points) else {
        // No mean normal: on one line, or a symmetric bow tie.
        let d = |p: [f64; 3], q: [f64; 3]| [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
        let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let a = d(points[0], points[1]);
        let n = points[2..].iter().map(|&p| cross(a, d(points[0], p))).find(|n| n.iter().map(|x| x * x).sum::<f64>().sqrt() > tol * tol);
        return Some(match n {
            Some(n) => {
                let l = n.iter().map(|x| x * x).sum::<f64>().sqrt();
                let plane = PolygonPlane::with_normal(points[0], n.map(|x| x / l));
                let poly: Vec<P2> = points.iter().map(|p| plane.to2(*p)).collect();
                if is_simple(&poly, tol) { "it has no area".into() } else { "its edges cross or touch each other".into() }
            }
            None => "the corners are on one line".into(),
        });
    };
    let size = points.iter().flat_map(|a| points.iter().map(move |b| crate::distance(*a, *b))).fold(0.0, f64::max);
    let off = points.iter().map(|p| plane.height(*p).abs()).fold(0.0, f64::max);
    if off > tol.max(1e-6 * size) {
        return Some(format!("the corners are not in one plane (one is {off:.3} m out of it)"));
    }
    let poly: Vec<P2> = points.iter().map(|p| plane.to2(*p)).collect();
    if !is_simple(&poly, tol) {
        return Some("its edges cross or touch each other".into());
    }
    if signed_area(&poly).abs() <= tol * tol {
        return Some("it has no area".into());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }

    #[test]
    fn overlap_of_rectangles_and_concave_polygons() {
        let tol = 1e-9;
        // Partial overlap: [1, 3] × [1, 2].
        let (a, mx, my) = overlap_moments(&rect(0.0, 0.0, 3.0, 2.0), &rect(1.0, 1.0, 5.0, 4.0), tol);
        assert!((a - 2.0).abs() < 1e-12 && (mx / a - 2.0).abs() < 1e-12 && (my / a - 1.5).abs() < 1e-12);
        // Contained, either order and orientation.
        let mut inner = rect(1.0, 0.5, 2.0, 1.5);
        assert!((overlap_moments(&rect(0.0, 0.0, 3.0, 2.0), &inner, tol).0 - 1.0).abs() < 1e-12);
        inner.reverse();
        assert!((overlap_moments(&inner, &rect(0.0, 0.0, 3.0, 2.0), tol).0 - 1.0).abs() < 1e-12);
        // Sharing edges (an opening at the corner of a slab).
        assert!((overlap_moments(&rect(0.0, 0.0, 3.0, 2.0), &rect(0.0, 0.0, 1.0, 1.0), tol).0 - 1.0).abs() < 1e-12);
        assert!((overlap_moments(&rect(0.0, 0.0, 3.0, 2.0), &rect(0.0, 0.0, 3.0, 2.0), tol).0 - 6.0).abs() < 1e-12);
        // Touching along an edge only: no overlap.
        assert!(overlap_moments(&rect(0.0, 0.0, 3.0, 2.0), &rect(3.0, 0.0, 4.0, 2.0), tol).0.abs() < 1e-12);
        // L-shape and a square over its notch: the overlap is the square's part in the L.
        let l = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 2.0], [2.0, 2.0], [2.0, 4.0], [0.0, 4.0]];
        let (a, mx, my) = overlap_moments(&l, &rect(1.0, 1.0, 3.0, 3.0), tol);
        assert!((a - 3.0).abs() < 1e-12, "{a}");
        // Three unit squares centred at (1.5,1.5), (2.5,1.5), (1.5,2.5).
        assert!((mx - (1.5 + 2.5 + 1.5)).abs() < 1e-12 && (my - (1.5 + 1.5 + 2.5)).abs() < 1e-12);
    }

    #[test]
    fn simple_polygons_and_planes() {
        let tol = 1e-9;
        assert!(is_simple(&rect(0.0, 0.0, 1.0, 1.0), tol));
        assert!(!is_simple(&[[0.0, 0.0], [1.0, 1.0], [1.0, 0.0], [0.0, 1.0]], tol), "bow tie");
        assert!(!is_simple(&[[0.0, 0.0], [2.0, 0.0], [1.0, 0.0], [1.0, 1.0]], tol), "folds back");
        let pts = [[0.0, 0.0, 3.0], [2.0, 0.0, 3.0], [2.0, 1.0, 3.0], [0.0, 1.0, 3.0]];
        let p = PolygonPlane::of_polygon(&pts).unwrap();
        assert!((p.n[2] - 1.0).abs() < 1e-12);
        let q: Vec<P2> = pts.iter().map(|&x| p.to2(x)).collect();
        assert!((signed_area(&q) - 2.0).abs() < 1e-12);
        assert!(p.height([5.0, 5.0, 3.5]) - 0.5 < 1e-12);
        let back = p.to3(q[2]);
        assert!((0..3).all(|k| (back[k] - pts[2][k]).abs() < 1e-12));
    }
}
