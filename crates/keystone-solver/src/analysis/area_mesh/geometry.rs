//! Plane and polygon geometry for the area mesher.

pub(crate) type P2 = [f64; 2];
pub(crate) type P3 = [f64; 3];

pub(crate) fn sub3(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn dot3(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn cross3(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub(crate) fn norm3(a: P3) -> f64 {
    dot3(a, a).sqrt()
}

pub(crate) fn lerp3(a: P3, b: P3, t: f64) -> P3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

pub(crate) fn dist3(a: P3, b: P3) -> f64 {
    norm3(sub3(a, b))
}

pub(crate) fn sub2(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

pub(crate) fn dist2(a: P2, b: P2) -> f64 {
    let d = sub2(a, b);
    (d[0] * d[0] + d[1] * d[1]).sqrt()
}

pub(crate) fn lerp2(a: P2, b: P2, t: f64) -> P2 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// Twice the signed area of triangle (a, b, c): positive when counter-clockwise.
pub(crate) fn orient(a: P2, b: P2, c: P2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Signed area of a polygon (positive when counter-clockwise).
pub(crate) fn signed_area(poly: &[P2]) -> f64 {
    let n = poly.len();
    (0..n).map(|k| {
        let (a, b) = (poly[k], poly[(k + 1) % n]);
        a[0] * b[1] - b[0] * a[1]
    })
    .sum::<f64>()
        / 2.0
}

/// Distance from `p` to segment `a`–`b`, and the parameter of the closest point.
pub(crate) fn point_segment(p: P2, a: P2, b: P2) -> (f64, f64) {
    let ab = sub2(b, a);
    let len2 = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if len2 > 0.0 { (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (dist2(p, lerp2(a, b, t)), t)
}

/// Even–odd point in polygon test (points on the boundary may go either way).
pub(crate) fn inside(p: P2, poly: &[P2]) -> bool {
    let n = poly.len();
    let mut c = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0];
            if p[0] < x {
                c = !c;
            }
        }
        j = i;
    }
    c
}

/// Distance from `p` to the boundary of `poly`.
pub(crate) fn boundary_distance(p: P2, poly: &[P2]) -> f64 {
    let n = poly.len();
    (0..n).map(|k| point_segment(p, poly[k], poly[(k + 1) % n]).0).fold(f64::INFINITY, f64::min)
}

/// Parameters (t along a–b, u along c–d) of the proper intersection of two
/// segments, if they cross (parallel segments never do).
pub(crate) fn segment_intersection(a: P2, b: P2, c: P2, d: P2) -> Option<(f64, f64)> {
    let r = sub2(b, a);
    let s = sub2(d, c);
    let den = r[0] * s[1] - r[1] * s[0];
    let scale = (r[0] * r[0] + r[1] * r[1]).sqrt() * (s[0] * s[0] + s[1] * s[1]).sqrt();
    if den.abs() <= 1e-12 * scale {
        return None;
    }
    let q = sub2(c, a);
    let t = (q[0] * s[1] - q[1] * s[0]) / den;
    let u = (q[0] * r[1] - q[1] * r[0]) / den;
    Some((t, u))
}

/// True when the polygon's edges do not cross or touch except at shared corners.
pub(crate) fn is_simple(poly: &[P2], tol: f64) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if dist2(a, b) <= tol {
            return false;
        }
        for j in i + 1..n {
            let adjacent = j == i + 1 || (i == 0 && j == n - 1);
            let (c, d) = (poly[j], poly[(j + 1) % n]);
            if adjacent {
                // Adjacent edges must not fold back onto each other.
                let shared = if j == i + 1 { b } else { a };
                let (other_ab, other_cd) = if j == i + 1 { (a, d) } else { (b, c) };
                let (d1, _) = point_segment(other_cd, shared, other_ab);
                let (d2, _) = point_segment(other_ab, shared, other_cd);
                if d1 <= tol || d2 <= tol {
                    return false;
                }
                continue;
            }
            if let Some((t, u)) = segment_intersection(a, b, c, d) {
                if (-1e-12..=1.0 + 1e-12).contains(&t) && (-1e-12..=1.0 + 1e-12).contains(&u) {
                    return false;
                }
            }
            if point_segment(c, a, b).0 <= tol || point_segment(a, c, d).0 <= tol {
                return false;
            }
        }
    }
    true
}

/// Interior angle (radians) at each vertex of a counter-clockwise polygon.
pub(crate) fn interior_angles(poly: &[P2]) -> Vec<f64> {
    let n = poly.len();
    (0..n)
        .map(|k| {
            let p = poly[(k + n - 1) % n];
            let c = poly[k];
            let q = poly[(k + 1) % n];
            let (u, v) = (sub2(q, c), sub2(p, c));
            let cross = u[0] * v[1] - u[1] * v[0];
            let dot = u[0] * v[0] + u[1] * v[1];
            let a = cross.atan2(dot);
            if a < 0.0 { a + 2.0 * std::f64::consts::PI } else { a }
        })
        .collect()
}

/// Intervals (parameters along the infinite line `p + s·d`) that lie inside
/// `poly`, each at least `min_len` long.
pub(crate) fn clip_line(p: P2, d: P2, poly: &[P2], min_len: f64) -> Vec<(f64, f64)> {
    let n = poly.len();
    let dl = (d[0] * d[0] + d[1] * d[1]).sqrt();
    let mut ts: Vec<f64> = Vec::new();
    for k in 0..n {
        let (a, b) = (poly[k], poly[(k + 1) % n]);
        // Intersection of the line with segment a–b (including its ends).
        let s = sub2(b, a);
        let den = d[0] * s[1] - d[1] * s[0];
        if den.abs() <= 1e-12 * dl * (s[0] * s[0] + s[1] * s[1]).sqrt() {
            continue;
        }
        let q = sub2(a, p);
        let t = (q[0] * s[1] - q[1] * s[0]) / den;
        let u = (q[0] * d[1] - q[1] * d[0]) / den;
        if (-1e-9..=1.0 + 1e-9).contains(&u) {
            ts.push(t);
        }
    }
    ts.sort_by(|a, b| a.total_cmp(b));
    ts.dedup_by(|a, b| (*a - *b).abs() * dl <= 1e-9 * dl.max(1.0));
    let mut out = Vec::new();
    for w in ts.windows(2) {
        let (t0, t1) = (w[0], w[1]);
        if (t1 - t0) * dl < min_len {
            continue;
        }
        let m = 0.5 * (t0 + t1);
        if inside([p[0] + d[0] * m, p[1] + d[1] * m], poly) {
            out.push((t0, t1));
        }
    }
    out
}

/// A plane with an orthonormal frame (e1, e2 in the plane, n normal).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Plane {
    pub origin: P3,
    pub e1: P3,
    pub e2: P3,
    pub n: P3,
}

impl Plane {
    /// The mean plane of a polygon (Newell's normal, through the centroid of
    /// the corners) with e1 along its longest edge. `None` when degenerate.
    pub fn of_polygon(points: &[P3]) -> Option<Plane> {
        let n = points.len();
        let mut nrm = [0.0; 3];
        let mut c = [0.0; 3];
        for k in 0..n {
            let (a, b) = (points[k], points[(k + 1) % n]);
            nrm[0] += (a[1] - b[1]) * (a[2] + b[2]);
            nrm[1] += (a[2] - b[2]) * (a[0] + b[0]);
            nrm[2] += (a[0] - b[0]) * (a[1] + b[1]);
            for i in 0..3 {
                c[i] += a[i] / n as f64;
            }
        }
        let len = norm3(nrm);
        if !(len > 0.0) {
            return None;
        }
        let nn = [nrm[0] / len, nrm[1] / len, nrm[2] / len];
        let longest = (0..n).max_by(|&i, &j| dist3(points[i], points[(i + 1) % n]).total_cmp(&dist3(points[j], points[(j + 1) % n])))?;
        let dir = sub3(points[(longest + 1) % n], points[longest]);
        let along = sub3(dir, [nn[0] * dot3(dir, nn), nn[1] * dot3(dir, nn), nn[2] * dot3(dir, nn)]);
        let l = norm3(along);
        if !(l > 0.0) {
            return None;
        }
        let e1 = [along[0] / l, along[1] / l, along[2] / l];
        let e2 = cross3(nn, e1);
        Some(Plane { origin: c, e1, e2, n: nn })
    }

    pub fn to2(&self, p: P3) -> P2 {
        let d = sub3(p, self.origin);
        [dot3(d, self.e1), dot3(d, self.e2)]
    }

    pub fn to3(&self, q: P2) -> P3 {
        std::array::from_fn(|i| self.origin[i] + self.e1[i] * q[0] + self.e2[i] * q[1])
    }

    /// Signed distance of `p` from the plane.
    pub fn height(&self, p: P3) -> f64 {
        dot3(sub3(p, self.origin), self.n)
    }
}

/// Bilinear point of a quadrilateral (corners in order) at (u, v) ∈ [0, 1]²,
/// evaluated as the analysis-time and edit-time dividers do: along edge 0–1
/// and edge 3–2 by u, then between them by v.
pub(crate) fn bilinear3(c: &[P3; 4], u: f64, v: f64) -> P3 {
    lerp3(lerp3(c[0], c[1], u), lerp3(c[3], c[2], u), v)
}

pub(crate) fn bilinear2(c: &[P2; 4], u: f64, v: f64) -> P2 {
    lerp2(lerp2(c[0], c[1], u), lerp2(c[3], c[2], u), v)
}

/// Parameters (u, v) of `p` in the bilinear map of quadrilateral `c` (Newton).
pub(crate) fn inverse_bilinear(c: &[P2; 4], p: P2) -> P2 {
    let (mut u, mut v) = (0.5, 0.5);
    for _ in 0..30 {
        let q = bilinear2(c, u, v);
        let r = sub2(q, p);
        // Derivatives.
        let du = sub2(lerp2(c[1], c[2], v), lerp2(c[0], c[3], v));
        let dv = sub2(lerp2(c[3], c[2], u), lerp2(c[0], c[1], u));
        let det = du[0] * dv[1] - du[1] * dv[0];
        if det.abs() < 1e-300 {
            break;
        }
        let su = (r[0] * dv[1] - r[1] * dv[0]) / det;
        let sv = (du[0] * r[1] - du[1] * r[0]) / det;
        u -= su;
        v -= sv;
        if su.abs() + sv.abs() < 1e-14 {
            break;
        }
    }
    [u, v]
}

/// Mean value coordinates of `p` with respect to the polygon `poly` (any
/// simple polygon; weights sum to 1 and reproduce linear functions). A point
/// on a vertex or an edge gets the obvious weights.
pub(crate) fn mean_value_weights(p: P2, poly: &[P2]) -> Vec<f64> {
    let n = poly.len();
    let mut w = vec![0.0; n];
    let s: Vec<P2> = poly.iter().map(|&v| sub2(v, p)).collect();
    let r: Vec<f64> = s.iter().map(|v| (v[0] * v[0] + v[1] * v[1]).sqrt()).collect();
    let scale = r.iter().cloned().fold(0.0, f64::max).max(1e-300);
    for k in 0..n {
        if r[k] <= 1e-12 * scale {
            w[k] = 1.0;
            return w;
        }
    }
    let mut tan_half = vec![0.0; n];
    for k in 0..n {
        let j = (k + 1) % n;
        let cross = s[k][0] * s[j][1] - s[k][1] * s[j][0];
        let dot = s[k][0] * s[j][0] + s[k][1] * s[j][1];
        if cross.abs() <= 1e-12 * r[k] * r[j] && dot < 0.0 {
            // On edge k–j: linear interpolation along it.
            w[k] = r[j] / (r[k] + r[j]);
            w[j] = r[k] / (r[k] + r[j]);
            return w;
        }
        tan_half[k] = cross / (r[k] * r[j] + dot);
    }
    let mut sum = 0.0;
    for k in 0..n {
        let prev = (k + n - 1) % n;
        w[k] = (tan_half[prev] + tan_half[k]) / r[k];
        sum += w[k];
    }
    w.iter_mut().for_each(|x| *x /= sum);
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_line_through_l_shape() {
        let l = [[0.0, 0.0], [4.0, 0.0], [4.0, 2.0], [2.0, 2.0], [2.0, 4.0], [0.0, 4.0]];
        // y = 3 crosses only the upper arm: x from 0 to 2.
        let iv = clip_line([0.0, 3.0], [1.0, 0.0], &l, 1e-9);
        assert_eq!(iv.len(), 1);
        assert!((iv[0].0 - 0.0).abs() < 1e-12 && (iv[0].1 - 2.0).abs() < 1e-12, "{iv:?}");
        // x = 1 crosses the whole height.
        let iv = clip_line([1.0, -5.0], [0.0, 1.0], &l, 1e-9);
        assert_eq!(iv.len(), 1);
        assert!((iv[0].1 - iv[0].0 - 4.0).abs() < 1e-12);
        assert!(is_simple(&l, 1e-9));
        assert!(!is_simple(&[[0.0, 0.0], [1.0, 1.0], [1.0, 0.0], [0.0, 1.0]], 1e-9));
    }

    #[test]
    fn mean_value_coordinates_reproduce_linear_functions() {
        let l = [[0.0, 0.0], [4.0, 0.0], [4.0, 2.0], [2.0, 2.0], [2.0, 4.0], [0.0, 4.0]];
        for p in [[1.0, 1.0], [3.0, 1.5], [0.5, 3.5], [2.0, 1.0], [4.0, 1.0]] {
            let w = mean_value_weights(p, &l);
            let s: f64 = w.iter().sum();
            let x: f64 = w.iter().zip(&l).map(|(w, v)| w * v[0]).sum();
            let y: f64 = w.iter().zip(&l).map(|(w, v)| w * v[1]).sum();
            assert!((s - 1.0).abs() < 1e-12 && (x - p[0]).abs() < 1e-12 && (y - p[1]).abs() < 1e-12, "{p:?}: {w:?}");
        }
    }

    #[test]
    fn inverse_bilinear_round_trip() {
        let c = [[0.0, 0.0], [3.0, 0.4], [3.5, 2.5], [-0.2, 2.0]];
        for (u, v) in [(0.2, 0.3), (0.9, 0.1), (0.5, 0.5), (0.0, 1.0)] {
            let p = bilinear2(&c, u, v);
            let q = inverse_bilinear(&c, p);
            assert!((q[0] - u).abs() < 1e-12 && (q[1] - v).abs() < 1e-12, "{q:?}");
        }
    }
}
