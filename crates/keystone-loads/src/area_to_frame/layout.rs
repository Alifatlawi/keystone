//! The layout of a load area: its polygon in the plane (counter-clockwise,
//! collinear corners removed), its sides, and along each side the stretches
//! carried by a frame or by no frame.

use super::geometry::*;
use keystone_core::{FrameId, JointId, LoadArea, Model};

/// A frame lying along a side: the side coordinates of its joints i and j.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameOnSide {
    pub frame: FrameId,
    pub s_i: f64,
    pub s_j: f64,
}

impl FrameOnSide {
    /// Relative position on the frame (0 = joint i, 1 = joint j) of side
    /// coordinate `s`.
    pub fn relative(&self, s: f64) -> f64 {
        ((s - self.s_i) / (self.s_j - self.s_i)).clamp(0.0, 1.0)
    }

    pub fn length(&self) -> f64 {
        (self.s_j - self.s_i).abs()
    }
}

/// A part of a side between two joints, carried by one frame or by none.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    pub s0: f64,
    pub s1: f64,
    pub frame: Option<FrameOnSide>,
    /// Joints at `s0` and `s1` (corners or frame ends).
    pub j0: JointId,
    pub j1: JointId,
}

/// One side of the polygon (corners `a` → `b`, counter-clockwise, so the
/// area is on the left).
#[derive(Debug, Clone, PartialEq)]
pub struct Side {
    pub a: V2,
    pub b: V2,
    pub a3: V3,
    pub b3: V3,
    pub length: f64,
    /// Unit direction and inward unit normal in the plane.
    pub dir: V2,
    pub inward: V2,
    pub stretches: Vec<Stretch>,
}

impl Side {
    /// Side coordinate of a plane point.
    pub fn s(&self, p: V2) -> f64 {
        dot2(sub2(p, self.a), self.dir)
    }

    /// Distance of a plane point from the side's line (positive inside).
    pub fn t(&self, p: V2) -> f64 {
        dot2(sub2(p, self.a), self.inward)
    }

    pub fn point(&self, s: f64) -> V2 {
        [self.a[0] + self.dir[0] * s, self.a[1] + self.dir[1] * s]
    }

    pub fn is_supported(&self) -> bool {
        self.stretches.iter().all(|s| s.frame.is_some())
    }

    pub fn unsupported_length(&self) -> f64 {
        self.stretches.iter().filter(|s| s.frame.is_none()).map(|s| s.s1 - s.s0).sum()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub plane: PlaneFrame,
    /// Corners in the plane, counter-clockwise, without collinear corners.
    pub poly: Vec<V2>,
    pub sides: Vec<Side>,
    /// True area, m².
    pub area: f64,
    /// Largest distance between two corners, m.
    pub size: f64,
    /// Geometric tolerance, m.
    pub tol: f64,
    pub convex: bool,
}

/// Geometric tolerance for a load area of size `size` in `model`.
pub fn tolerance(model: &Model, size: f64) -> f64 {
    (model.merge_tolerance() * 10.0).max(1e-7 * size).max(1e-9)
}

impl Layout {
    /// Builds the layout of `area`; frames lying along its sides (both ends
    /// on the side's line, overlapping the side) carry it.
    pub fn new(model: &Model, area: &LoadArea) -> Result<Self, String> {
        let mut joints = area.joints.clone();
        let mut pts3 = Vec::with_capacity(joints.len());
        for &j in &joints {
            pts3.push(model.joints.get(j).ok_or("a corner joint is missing")?.position);
        }
        if pts3.len() < 3 {
            return Err("it needs at least three corners".into());
        }
        let size = pts3.iter().flat_map(|a| pts3.iter().map(move |b| norm3(sub3(*a, *b)))).fold(0.0, f64::max);
        let tol = tolerance(model, size);
        let plane = PlaneFrame::of_polygon(&pts3).ok_or("its corners are on one line")?;
        let warp = pts3.iter().map(|p| plane.offset(*p).abs()).fold(0.0, f64::max);
        if warp > 1e-3 * size + tol {
            return Err(format!("its corners are not in one plane (out of plane by {warp:.3} m)"));
        }
        let mut poly: Vec<V2> = pts3.iter().map(|p| plane.to_2d(*p)).collect();
        if signed_area(&poly) < 0.0 {
            poly.reverse();
            joints.reverse();
        }
        // Drop repeated and collinear corners (they lie on a side).
        let mut k = 0;
        while poly.len() >= 3 && k < poly.len() {
            let n = poly.len();
            let (a, b, c) = (poly[(k + n - 1) % n], poly[k], poly[(k + 1) % n]);
            let ab = sub2(b, a);
            let ac = sub2(c, a);
            let len = dot2(ac, ac).sqrt();
            let off = if len > 0.0 { cross2(ac, ab).abs() / len } else { dist2(a, b) };
            let between = dot2(ab, ac) >= 0.0 && dot2(sub2(c, b), ac) >= 0.0;
            if dist2(a, b) <= tol || (off <= tol && between) {
                poly.remove(k);
                joints.remove(k);
                k = k.saturating_sub(1);
            } else {
                k += 1;
            }
        }
        if poly.len() < 3 {
            return Err("its corners are on one line".into());
        }
        if !is_simple(&poly) {
            return Err("its sides cross each other".into());
        }
        let area = signed_area(&poly);
        if area <= tol * size {
            return Err("its area is zero".into());
        }
        let convex = is_convex(&poly, 1e-9);
        let n = poly.len();
        let mut sides = Vec::with_capacity(n);
        for k in 0..n {
            let (a, b) = (poly[k], poly[(k + 1) % n]);
            let length = dist2(a, b);
            let dir = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
            let (a3, b3) = (plane.to_3d(a), plane.to_3d(b));
            let stretches = stretches(model, a3, b3, length, joints[k], joints[(k + 1) % n], tol);
            sides.push(Side { a, b, a3, b3, length, dir, inward: [-dir[1], dir[0]], stretches });
        }
        Ok(Self { plane, poly, sides, area, size, tol, convex })
    }

    /// The polygon corners in space.
    pub fn corners3(&self) -> Vec<V3> {
        self.poly.iter().map(|p| self.plane.to_3d(*p)).collect()
    }
}

/// The stretches of a side `a3` → `b3` (corner joints `ja`, `jb`): every
/// frame with both ends on the side's line that overlaps the side carries
/// its part; where frames overlap, the one with the lowest id carries it.
fn stretches(model: &Model, a3: V3, b3: V3, length: f64, ja: JointId, jb: JointId, tol: f64) -> Vec<Stretch> {
    let d = [(b3[0] - a3[0]) / length, (b3[1] - a3[1]) / length, (b3[2] - a3[2]) / length];
    let on_line = |p: V3| {
        let v = sub3(p, a3);
        let s = dot3(v, d);
        let off = norm3([v[0] - s * d[0], v[1] - s * d[1], v[2] - s * d[2]]);
        (off <= tol).then_some(s)
    };
    let mut frames: Vec<FrameOnSide> = Vec::new();
    let mut breaks: Vec<(f64, JointId)> = vec![(0.0, ja), (length, jb)];
    for (id, f) in model.frames.iter() {
        // A curved frame does not run along a straight side (its arc leaves it).
        if model.frame_is_curved(id) {
            continue;
        }
        let (Some(pi), Some(pj)) = (model.joints.get(f.joint_i), model.joints.get(f.joint_j)) else { continue };
        let (Some(s_i), Some(s_j)) = (on_line(pi.position), on_line(pj.position)) else { continue };
        let (lo, hi) = (s_i.min(s_j), s_i.max(s_j));
        if hi - lo <= tol || hi.min(length) - lo.max(0.0) <= tol {
            continue;
        }
        frames.push(FrameOnSide { frame: id, s_i, s_j });
        for (s, j) in [(s_i, f.joint_i), (s_j, f.joint_j)] {
            if s > tol && s < length - tol {
                breaks.push((s, j));
            }
        }
    }
    breaks.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut points: Vec<(f64, JointId)> = Vec::new();
    for b in breaks {
        match points.last() {
            Some(last) if b.0 - last.0 <= tol => {
                // The corner keeps its joint at the end of the side.
                if b.1 == jb {
                    *points.last_mut().unwrap() = (length, jb);
                }
            }
            _ => points.push(b),
        }
    }
    if let Some(last) = points.last_mut() {
        *last = (length, jb);
    }
    let mut out: Vec<Stretch> = Vec::new();
    for w in points.windows(2) {
        let (s0, s1) = (w[0].0, w[1].0);
        let mid = 0.5 * (s0 + s1);
        let frame = frames.iter().filter(|f| f.s_i.min(f.s_j) <= mid && mid <= f.s_i.max(f.s_j)).min_by_key(|f| f.frame).copied();
        match out.last_mut() {
            Some(prev) if prev.frame.map(|f| f.frame) == frame.map(|f| f.frame) => {
                prev.s1 = s1;
                prev.j1 = w[1].1;
            }
            _ => out.push(Stretch { s0, s1, frame, j0: w[0].1, j1: w[1].1 }),
        }
    }
    out
}
