//! Plane and polygon geometry for load distribution: a plane frame that maps
//! the load area into 2D, polygon area and centroid, half-plane clipping
//! (Sutherland–Hodgman), convexity, point-in-polygon and segment distance.

pub type V2 = [f64; 2];
pub type V3 = [f64; 3];

pub fn sub3(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn dot3(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross3(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn norm3(a: V3) -> f64 {
    dot3(a, a).sqrt()
}

pub fn unit3(a: V3) -> Option<V3> {
    let n = norm3(a);
    (n > 1e-300).then(|| [a[0] / n, a[1] / n, a[2] / n])
}

pub fn sub2(a: V2, b: V2) -> V2 {
    [a[0] - b[0], a[1] - b[1]]
}

pub fn dot2(a: V2, b: V2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

pub fn cross2(a: V2, b: V2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

pub fn lerp2(a: V2, b: V2, t: f64) -> V2 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

pub fn dist2(a: V2, b: V2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// A plane with orthonormal in-plane axes: `e1` is global X projected onto
/// the plane (global Y when the plane is nearly perpendicular to X), `e2 =
/// n × e1`; `n` is the unit normal, pointing up unless the plane is vertical.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaneFrame {
    pub origin: V3,
    pub e1: V3,
    pub e2: V3,
    pub n: V3,
}

impl PlaneFrame {
    /// The plane through `origin` with normal `normal` (any length, any sign:
    /// it is turned upward).
    pub fn from_normal(origin: V3, normal: V3) -> Option<Self> {
        let mut n = unit3(normal)?;
        if n[2] < -1e-9 {
            n = [-n[0], -n[1], -n[2]];
        }
        let project = |a: V3| {
            let d = dot3(a, n);
            [a[0] - d * n[0], a[1] - d * n[1], a[2] - d * n[2]]
        };
        let x = project([1.0, 0.0, 0.0]);
        let e1 = if norm3(x) > 0.1 { unit3(x)? } else { unit3(project([0.0, 1.0, 0.0]))? };
        let e2 = cross3(n, e1);
        Some(Self { origin, e1, e2, n })
    }

    /// The best-fit plane of a polygon (Newell's normal through the centroid
    /// of its corners).
    pub fn of_polygon(points: &[V3]) -> Option<Self> {
        if points.len() < 3 {
            return None;
        }
        let mut s = [0.0; 3];
        let mut c = [0.0; 3];
        for (k, a) in points.iter().enumerate() {
            let b = points[(k + 1) % points.len()];
            s[0] += (a[1] - b[1]) * (a[2] + b[2]);
            s[1] += (a[2] - b[2]) * (a[0] + b[0]);
            s[2] += (a[0] - b[0]) * (a[1] + b[1]);
            for i in 0..3 {
                c[i] += a[i] / points.len() as f64;
            }
        }
        Self::from_normal(c, s)
    }

    pub fn to_2d(&self, p: V3) -> V2 {
        let d = sub3(p, self.origin);
        [dot3(d, self.e1), dot3(d, self.e2)]
    }

    pub fn to_3d(&self, q: V2) -> V3 {
        std::array::from_fn(|i| self.origin[i] + q[0] * self.e1[i] + q[1] * self.e2[i])
    }

    /// Signed distance of `p` from the plane.
    pub fn offset(&self, p: V3) -> f64 {
        dot3(sub3(p, self.origin), self.n)
    }

    /// A direction in the plane at `angle` degrees from `e1` towards `e2`.
    pub fn direction(&self, angle_deg: f64) -> V3 {
        let (s, c) = angle_deg.to_radians().sin_cos();
        std::array::from_fn(|i| c * self.e1[i] + s * self.e2[i])
    }
}

/// Signed area (positive counter-clockwise).
pub fn signed_area(poly: &[V2]) -> f64 {
    let n = poly.len();
    (0..n).map(|k| cross2(poly[k], poly[(k + 1) % n])).sum::<f64>() * 0.5
}

/// Area and centroid; the centroid of a degenerate polygon is the mean of
/// its points.
pub fn area_centroid(poly: &[V2]) -> (f64, V2) {
    let n = poly.len();
    if n == 0 {
        return (0.0, [0.0; 2]);
    }
    // Relative to the first point for accuracy far from the origin.
    let o = poly[0];
    let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
    for k in 0..n {
        let p = sub2(poly[k], o);
        let q = sub2(poly[(k + 1) % n], o);
        let w = cross2(p, q);
        a += w;
        cx += (p[0] + q[0]) * w;
        cy += (p[1] + q[1]) * w;
    }
    if a.abs() < 1e-300 {
        let m = poly.iter().fold([0.0; 2], |s, p| [s[0] + p[0] / n as f64, s[1] + p[1] / n as f64]);
        return (0.0, m);
    }
    (a * 0.5, [o[0] + cx / (3.0 * a), o[1] + cy / (3.0 * a)])
}

/// Clips a polygon to the half-plane `f(x) <= 0` of an affine function `f`
/// (Sutherland–Hodgman). The subject may be concave; the result then can
/// have zero-width bridges, which do not change its area or centroid.
pub fn clip(poly: &[V2], f: impl Fn(V2) -> f64) -> Vec<V2> {
    let n = poly.len();
    let mut out = Vec::with_capacity(n + 4);
    for k in 0..n {
        let (p, q) = (poly[k], poly[(k + 1) % n]);
        let (fp, fq) = (f(p), f(q));
        if fp <= 0.0 {
            out.push(p);
        }
        if (fp < 0.0 && fq > 0.0) || (fp > 0.0 && fq < 0.0) {
            out.push(lerp2(p, q, fp / (fp - fq)));
        }
    }
    out
}

/// True when the counter-clockwise polygon has no reflex corner (collinear
/// corners allowed).
pub fn is_convex(poly: &[V2], tol: f64) -> bool {
    let n = poly.len();
    (0..n).all(|k| {
        let (a, b, c) = (poly[(k + n - 1) % n], poly[k], poly[(k + 1) % n]);
        let (u, v) = (sub2(b, a), sub2(c, b));
        cross2(u, v) >= -tol * dot2(u, u).sqrt().max(dot2(v, v).sqrt())
    })
}

/// Point in polygon (even-odd rule).
pub fn contains(poly: &[V2], p: V2) -> bool {
    let n = poly.len();
    let mut inside = false;
    for k in 0..n {
        let (a, b) = (poly[k], poly[(k + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// Distance from `p` to the boundary of a polygon.
pub fn boundary_distance(poly: &[V2], p: V2) -> f64 {
    let n = poly.len();
    (0..n).map(|k| segment_foot(p, poly[k], poly[(k + 1) % n]).1).fold(f64::INFINITY, f64::min)
}

/// Nearest point of segment `a`–`b` to `p`: (parameter 0..1, distance).
pub fn segment_foot(p: V2, a: V2, b: V2) -> (f64, f64) {
    let d = sub2(b, a);
    let len2 = dot2(d, d);
    let t = if len2 > 0.0 { (dot2(sub2(p, a), d) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (t, dist2(p, lerp2(a, b, t)))
}

/// Intersection of segments `a`–`b` and `c`–`d` as parameters on both, when
/// they cross (end points included) and are not parallel.
pub fn segment_intersection(a: V2, b: V2, c: V2, d: V2) -> Option<(f64, f64)> {
    let r = sub2(b, a);
    let s = sub2(d, c);
    let den = cross2(r, s);
    if den.abs() <= 1e-14 * dot2(r, r).sqrt() * dot2(s, s).sqrt() {
        return None;
    }
    let ca = sub2(c, a);
    let t = cross2(ca, s) / den;
    let u = cross2(ca, r) / den;
    let eps = 1e-12;
    ((-eps..=1.0 + eps).contains(&t) && (-eps..=1.0 + eps).contains(&u)).then_some((t.clamp(0.0, 1.0), u.clamp(0.0, 1.0)))
}

/// True when no two non-adjacent edges of the polygon touch.
pub fn is_simple(poly: &[V2]) -> bool {
    let n = poly.len();
    for i in 0..n {
        for j in i + 1..n {
            let adjacent = j == i + 1 || (i == 0 && j == n - 1);
            if adjacent {
                continue;
            }
            if segment_intersection(poly[i], poly[(i + 1) % n], poly[j], poly[(j + 1) % n]).is_some() {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plane_frame_and_polygon_basics() {
        let f = PlaneFrame::of_polygon(&[[0.0, 0.0, 3.0], [4.0, 0.0, 3.0], [4.0, 2.0, 3.0], [0.0, 2.0, 3.0]]).unwrap();
        assert!((f.n[2] - 1.0).abs() < 1e-12 && (f.e1[0] - 1.0).abs() < 1e-12 && (f.e2[1] - 1.0).abs() < 1e-12);
        // Clockwise input still gives the upward normal.
        let g = PlaneFrame::of_polygon(&[[0.0, 0.0, 3.0], [0.0, 2.0, 3.0], [4.0, 2.0, 3.0], [4.0, 0.0, 3.0]]).unwrap();
        assert_eq!(f.n, g.n);
        let sq = [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
        assert_eq!(area_centroid(&sq), (4.0, [1.0, 1.0]));
        let half = clip(&sq, |p| p[0] - 0.5);
        assert!((area_centroid(&half).0 - 1.0).abs() < 1e-12);
        assert!(is_convex(&sq, 1e-9) && contains(&sq, [1.0, 1.9]) && !contains(&sq, [2.1, 1.0]));
        let ell = [[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0]];
        assert!(!is_convex(&ell, 1e-9) && is_simple(&ell));
        assert!(!is_simple(&[[0.0, 0.0], [1.0, 1.0], [1.0, 0.0], [0.0, 1.0]]));
    }
}
