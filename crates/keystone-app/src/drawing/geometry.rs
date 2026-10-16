//! Planes, segments and screen-space helpers of the drawing aids.

use super::*;

pub(crate) fn v3(p: [f64; 3]) -> DVec3 {
    DVec3::from_array(p)
}

/// A plane with an origin and orthonormal in-plane axes `u`, `v` (normal `u × v`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plane {
    pub origin: DVec3,
    pub u: DVec3,
    pub v: DVec3,
}

impl Plane {
    /// The plane where coordinate `axis` equals `value`: XY (axis 2), XZ (1) or YZ (0).
    pub fn axis_aligned(axis: usize, value: f64) -> Self {
        let mut origin = DVec3::ZERO;
        origin[axis.min(2)] = value;
        let (u, v) = match axis {
            2 => (DVec3::X, DVec3::Y),
            1 => (DVec3::X, DVec3::Z),
            _ => (DVec3::Y, DVec3::Z),
        };
        Self { origin, u, v }
    }

    /// The plane through three points; `None` when they are (nearly) on one line.
    pub fn through(p: [[f64; 3]; 3]) -> Option<Self> {
        let (a, b, c) = (v3(p[0]), v3(p[1]), v3(p[2]));
        let u = (b - a).try_normalize()?;
        let n = u.cross(c - a);
        if n.length() <= 1e-9 * (b - a).length().max((c - a).length()).max(1.0) {
            return None;
        }
        let n = n.normalize();
        Some(Self { origin: a, u, v: n.cross(u) })
    }

    pub fn normal(&self) -> DVec3 {
        self.u.cross(self.v)
    }

    /// Where `ray` meets the plane; with `forward_only`, only in front of its origin.
    pub fn intersect(&self, ray: &Ray, forward_only: bool) -> Option<DVec3> {
        let n = self.normal();
        let den = n.dot(ray.dir);
        if den.abs() < 1e-9 {
            return None;
        }
        let t = n.dot(self.origin - ray.origin) / den;
        if forward_only && t <= 0.0 {
            return None;
        }
        // Remove the rounding error across the plane.
        let p = ray.at(t);
        Some(p - n * n.dot(p - self.origin))
    }

    /// In-plane coordinates of `p`.
    pub fn local(&self, p: DVec3) -> (f64, f64) {
        let d = p - self.origin;
        (d.dot(self.u), d.dot(self.v))
    }

    pub fn point(&self, a: f64, b: f64) -> DVec3 {
        self.origin + self.u * a + self.v * b
    }

    /// `p` with its in-plane coordinates rounded to multiples of `step`.
    pub fn round(&self, p: DVec3, step: f64) -> DVec3 {
        if step <= 0.0 {
            return p;
        }
        let (a, b) = self.local(p);
        let off = self.normal() * self.normal().dot(p - self.origin);
        self.point((a / step).round() * step, (b / step).round() * step) + off
    }
}

pub fn midpoint(a: DVec3, b: DVec3) -> DVec3 {
    (a + b) * 0.5
}

/// Point where the segments `a`-`b` and `c`-`d` meet (their closest points
/// closer than `tol`), within both segments.
pub fn segment_intersection(a: DVec3, b: DVec3, c: DVec3, d: DVec3, tol: f64) -> Option<DVec3> {
    let (u, v, w) = (b - a, d - c, a - c);
    let (aa, bb, cc, dd, ee) = (u.dot(u), u.dot(v), v.dot(v), u.dot(w), v.dot(w));
    let den = aa * cc - bb * bb;
    if den <= 1e-12 * aa * cc {
        return None;
    }
    let t = (bb * ee - cc * dd) / den;
    let s = (aa * ee - bb * dd) / den;
    let eps = 1e-9;
    if !(-eps..=1.0 + eps).contains(&t) || !(-eps..=1.0 + eps).contains(&s) {
        return None;
    }
    let (x, y) = (a + u * t, c + v * s);
    ((x - y).length() <= tol.max(1e-9)).then_some(x)
}

/// Foot of the perpendicular from `p` onto the segment `a`-`b` (`None` when it falls outside).
pub fn perpendicular_foot(p: DVec3, a: DVec3, b: DVec3) -> Option<DVec3> {
    let ab = b - a;
    let len2 = ab.length_squared();
    if len2 <= 0.0 {
        return None;
    }
    let t = (p - a).dot(ab) / len2;
    (-1e-9..=1.0 + 1e-9).contains(&t).then(|| a + ab * t.clamp(0.0, 1.0))
}

/// Point of the segment `a`-`b` closest to the ray (the pointer line).
pub fn closest_on_segment(ray: &Ray, a: DVec3, b: DVec3) -> DVec3 {
    let e = b - a;
    let w = ray.origin - a;
    let (aa, bb, cc, dd, ee) = (ray.dir.dot(ray.dir), ray.dir.dot(e), e.dot(e), ray.dir.dot(w), e.dot(w));
    if cc <= 0.0 {
        return a;
    }
    let den = aa * cc - bb * bb;
    let t = if den.abs() <= 1e-12 * aa * cc { ee / cc } else { (aa * ee - bb * dd) / den };
    a + e * t.clamp(0.0, 1.0)
}

/// `p` moved onto the nearest direction from `from` that is a multiple of
/// `step_deg` in the plane's axes, keeping the distance along that direction.
pub fn constrain_direction(plane: &Plane, from: DVec3, p: DVec3, step_deg: f64) -> DVec3 {
    let d = p - from;
    let (du, dv) = (d.dot(plane.u), d.dot(plane.v));
    if du == 0.0 && dv == 0.0 {
        return from;
    }
    let step = step_deg.to_radians();
    let angle = (dv.atan2(du) / step).round() * step;
    let dir = plane.u * angle.cos() + plane.v * angle.sin();
    from + dir * d.dot(dir)
}

/// In-plane angle (degrees, -180..180) of the direction `from` → `to`.
pub fn plane_angle(plane: &Plane, from: DVec3, to: DVec3) -> f64 {
    let d = to - from;
    let a = d.dot(plane.v).atan2(d.dot(plane.u)).to_degrees();
    if a.abs() < 1e-9 { 0.0 } else { a }
}

/// Screen distance from `p` to the segment `a`-`b`.
pub fn segment_distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    (a + ab * t).distance(p)
}

/// The part of the screen segment `a`-`b` inside `r` (Liang–Barsky).
pub fn clip_segment(a: Pos2, b: Pos2, r: Rect) -> Option<(Pos2, Pos2)> {
    let d = b - a;
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (p, q) in [(-d.x, a.x - r.min.x), (d.x, r.max.x - a.x), (-d.y, a.y - r.min.y), (d.y, r.max.y - a.y)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                return None;
            }
        }
    }
    Some((a + d * t0, a + d * t1))
}
