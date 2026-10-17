//! Curved frames: a frame object whose axis is a circular arc between its two
//! joints, in any plane.
//!
//! The arc is stored as the *rise vector* ([`FrameCurve::rise`]): from the
//! midpoint of the chord (joint i to joint j) to the midpoint of the arc. It
//! is a vector, so moving or copying a frame by a translation keeps the curve,
//! a rotation or mirror maps it like any other vector, and moving one joint
//! keeps the arc's bulge (the vector is re-projected normal to the new chord).
//!
//! For the analysis the arc is a chain of straight segments
//! ([`CurveSegments`]: a number, or a largest angle per segment), as SAP2000
//! approximates curved frame objects by "a series of linear segments" (CSI
//! knowledge base, *Curved frame objects*) and RFEM divides a member on an arc
//! by its FE mesh. The frame stays one object: loads are given along it,
//! results are reported along it. Positions along a curved frame (load
//! positions, output stations, its length) are measured along that chain of
//! segments, the shape that is analysed; the chain's length approaches the
//! arc's as the segments get shorter (a 90° arc in 18 segments of 5°, the
//! default, is 0.03 % shorter than the arc).
//!
//! **Local axes along the arc.** Local 1 of each segment runs along it. Local
//! 2 and 3 keep the same position relative to the curve on every segment: they
//! are found for the tangent at the middle of the arc by the usual rules (the
//! default vertical plane, the frame's angle and its advanced reference) and
//! then carried along the arc by its rotation about the arc's normal. A curved
//! beam in plan therefore has local 2 vertical everywhere and an arch in a
//! vertical plane has local 2 in its plane, pointing outwards at the crown, on
//! every segment (RFEM asks for curved members to be oriented "via a help
//! node" for the same reason: its default rule would turn the section where a
//! segment becomes vertical).

use super::axes::{AxesReference, V3, angle_for_axis2, effective_angle, frame_axes};
use serde::{Deserialize, Serialize};

/// How finely a curved frame is divided into straight segments for the
/// analysis (and drawn).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurveSegments {
    /// This number of segments of equal angle.
    Count(u32),
    /// As many segments of equal angle as needed for none to exceed this
    /// angle (degrees).
    MaxAngle(f64),
}

impl Default for CurveSegments {
    fn default() -> Self {
        Self::MaxAngle(DEFAULT_MAX_ANGLE)
    }
}

/// Default largest angle of a segment (degrees): chords then lie within
/// 0.1 % of the radius from the arc, the chain is 0.03 % shorter, and a
/// quarter-circle cantilever (18 segments) is within 0.2 % of the closed-form
/// deflection in its plane and 0.5 % out of it (tests/curved_frames.rs).
pub const DEFAULT_MAX_ANGLE: f64 = 5.0;
/// Most segments of one curved frame.
pub const MAX_SEGMENTS: usize = 360;

impl CurveSegments {
    /// Number of segments for an arc of `angle` radians (1 to [`MAX_SEGMENTS`]).
    pub fn count_for(&self, angle: f64) -> usize {
        let n = match *self {
            Self::Count(n) => n as usize,
            Self::MaxAngle(deg) if deg > 0.0 && deg.is_finite() => (angle.abs().to_degrees() / deg - 1e-9).ceil().max(1.0) as usize,
            Self::MaxAngle(_) => 1,
        };
        n.clamp(1, MAX_SEGMENTS)
    }

    /// The setting is usable (a count of at least 1, an angle in (0, 180]).
    pub fn validate(&self) -> Result<(), String> {
        match *self {
            Self::Count(n) if (1..=MAX_SEGMENTS as u32).contains(&n) => Ok(()),
            Self::Count(_) => Err(format!("the number of segments must be 1 to {MAX_SEGMENTS}")),
            Self::MaxAngle(a) if a.is_finite() && a > 0.0 && a <= 180.0 => Ok(()),
            Self::MaxAngle(_) => Err("the largest segment angle must be more than 0° and at most 180°".into()),
        }
    }
}

/// The circular arc of a curved frame (see the module documentation).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FrameCurve {
    /// From the midpoint of the chord to the midpoint of the arc (m).
    pub rise: V3,
    #[serde(default)]
    pub segments: CurveSegments,
}

/// A circular arc: `point(φ) = centre + radius·(cos φ·start + sin φ·side)`
/// for φ from 0 (joint i) to `angle` (joint j), `side = normal × start`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arc {
    pub centre: V3,
    pub radius: f64,
    /// Unit normal: the arc runs counter-clockwise about it.
    pub normal: V3,
    /// Unit vector from the centre to the start point.
    pub start: V3,
    /// Total angle (radians, 0 < angle < 2π).
    pub angle: f64,
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: V3) -> Option<V3> {
    let n = norm(a);
    (n > 0.0 && n.is_finite()).then(|| scale(a, 1.0 / n))
}
fn mid(a: V3, b: V3) -> V3 {
    scale(add(a, b), 0.5)
}

impl Arc {
    /// Unit vector in the plane, 90° ahead of `start`.
    pub fn side(&self) -> V3 {
        cross(self.normal, self.start)
    }

    pub fn point(&self, phi: f64) -> V3 {
        let (s, c) = phi.sin_cos();
        add(self.centre, scale(add(scale(self.start, c), scale(self.side(), s)), self.radius))
    }

    /// Unit tangent in the direction of travel at angle `phi`.
    pub fn tangent(&self, phi: f64) -> V3 {
        let (s, c) = phi.sin_cos();
        add(scale(self.start, -s), scale(self.side(), c))
    }

    /// Length of the arc.
    pub fn length(&self) -> f64 {
        self.radius * self.angle
    }

    /// Angle (0..2π) of `p` projected on the arc's plane, measured from the start.
    pub fn angle_of(&self, p: V3) -> f64 {
        let d = sub(p, self.centre);
        let a = dot(d, self.side()).atan2(dot(d, self.start));
        if a < 0.0 { a + std::f64::consts::TAU } else { a }
    }

    /// Distance of `p` from the arc (the nearest point of the arc, end points included).
    pub fn distance(&self, p: V3) -> f64 {
        let phi = self.angle_of(p);
        if phi <= self.angle {
            return norm(sub(p, self.point(phi)));
        }
        norm(sub(p, self.point(0.0))).min(norm(sub(p, self.point(self.angle))))
    }

    /// `n + 1` points at equal angles from start to end.
    pub fn points(&self, n: usize) -> Vec<V3> {
        let n = n.max(1);
        (0..=n).map(|k| self.point(self.angle * k as f64 / n as f64)).collect()
    }
}

impl FrameCurve {
    /// A curve with the given rise vector and the default segments.
    pub fn new(rise: V3) -> Self {
        Self { rise, segments: CurveSegments::default() }
    }

    /// The arc from `a` to `b`; `None` when the curve is flat (no rise normal
    /// to the chord, compared with the chord length) or `a` and `b` coincide.
    pub fn arc(&self, a: V3, b: V3) -> Option<Arc> {
        let c = sub(b, a);
        let len = norm(c);
        if len <= 0.0 || !len.is_finite() {
            return None;
        }
        let t = scale(c, 1.0 / len);
        let h = sub(self.rise, scale(t, dot(self.rise, t)));
        let s = norm(h);
        if s <= 1e-9 * len || !s.is_finite() {
            return None;
        }
        let hu = scale(h, 1.0 / s);
        let w = 0.5 * len;
        let radius = (w * w + s * s) / (2.0 * s);
        let centre = add(mid(a, b), scale(hu, s - radius));
        let start = unit(sub(a, centre))?;
        // The arc's midpoint is the apex `mid + h`; it is reached from the
        // start turning about the normal by half the arc's angle.
        let half = w.atan2(radius - s);
        let apex = unit(sub(add(mid(a, b), h), centre))?;
        let normal = unit(cross(start, apex)).or_else(|| unit(cross(start, sub(b, centre))))?;
        Some(Arc { centre, radius, normal, start, angle: 2.0 * half })
    }

    /// The curve of an arc, with the given segments.
    pub fn of_arc(arc: &Arc, segments: CurveSegments) -> Self {
        let (a, b) = (arc.point(0.0), arc.point(arc.angle));
        Self { rise: sub(arc.point(0.5 * arc.angle), mid(a, b)), segments }
    }

    /// The arc from `a` to `b` through `p` (any point of the circle through
    /// the three, between `a` and `b` on the arc); `None` when the three
    /// points are on one line or two of them coincide.
    pub fn through(a: V3, b: V3, p: V3, segments: CurveSegments) -> Option<Self> {
        let (u, v) = (sub(p, a), sub(b, a));
        let n = cross(u, v);
        let nn = dot(n, n);
        let scale_len = norm(u).max(norm(v));
        if nn.sqrt() <= 1e-9 * scale_len * scale_len || norm(sub(p, b)) <= 1e-12 * scale_len {
            return None;
        }
        // Circumcentre of a, p, b.
        let centre = add(a, scale(add(scale(cross(n, u), dot(v, v)), scale(cross(v, n), dot(u, u))), 0.5 / nn));
        let start = unit(sub(a, centre))?;
        let radius = norm(sub(a, centre));
        // Counter-clockwise about the normal from a, the arc meets p before b.
        let normal = unit(cross(u, v)).map(|x| scale(x, -1.0))?;
        let mut arc = Arc { centre, radius, normal, start, angle: 0.0 };
        let (tp, tb) = (arc.angle_of(p), arc.angle_of(b));
        if tp > tb {
            arc.normal = scale(arc.normal, -1.0);
            arc.angle = std::f64::consts::TAU - tb;
        } else {
            arc.angle = tb;
        }
        Some(Self::of_arc(&arc, segments))
    }

    /// The arc about `centre` from `a`, counter-clockwise about `normal`, to
    /// the direction of `q` (projected on the plane through `centre` normal to
    /// `normal`). Returns the curve and the arc's end point; `None` when `a`
    /// is at the centre, `q` is on the normal through it, or the arc would
    /// close a full circle.
    pub fn about_centre(centre: V3, a: V3, q: V3, normal: V3, segments: CurveSegments) -> Option<(Self, V3)> {
        let n = unit(normal)?;
        let r0 = sub(a, centre);
        let r0 = sub(r0, scale(n, dot(r0, n)));
        let radius = norm(r0);
        let start = unit(r0)?;
        let rq = sub(q, centre);
        let dir = unit(sub(rq, scale(n, dot(rq, n))))?;
        // `a` keeps its height along the normal: the arc lies in the plane through `a`.
        let centre = add(centre, scale(n, dot(sub(a, centre), n)));
        let mut arc = Arc { centre, radius, normal: n, start, angle: 0.0 };
        let angle = arc.angle_of(add(centre, dir));
        if !(1e-9..std::f64::consts::TAU - 1e-9).contains(&angle) {
            return None;
        }
        arc.angle = angle;
        Some((Self::of_arc(&arc, segments), arc.point(angle)))
    }

    /// Number of segments of the arc from `a` to `b` (1 when flat).
    pub fn segment_count(&self, a: V3, b: V3) -> usize {
        self.arc(a, b).map_or(1, |arc| self.segments.count_for(arc.angle))
    }

    /// The points of the chain of segments from `a` to `b` (`[a, b]` when flat).
    /// The ends are `a` and `b` exactly.
    pub fn points(&self, a: V3, b: V3) -> Vec<V3> {
        match self.arc(a, b) {
            None => vec![a, b],
            Some(arc) => {
                let mut p = arc.points(self.segments.count_for(arc.angle));
                let last = p.len() - 1;
                p[0] = a;
                p[last] = b;
                p
            }
        }
    }

    /// The curve after a linear map of vectors (rotation or mirror of the frame).
    pub fn mapped(&self, f: impl Fn(V3) -> V3) -> Self {
        Self { rise: f(self.rise), segments: self.segments }
    }

    /// The two curves of the parts of the arc `a → b` before and after angle
    /// `phi` (radians from `a`), with the point there. A count of segments is
    /// shared in proportion (at least one each); a largest angle is kept.
    pub fn split(&self, a: V3, b: V3, phi: f64) -> Option<(FrameCurve, FrameCurve, V3)> {
        let arc = self.arc(a, b)?;
        if !(phi > 0.0 && phi < arc.angle) {
            return None;
        }
        let first = Arc { angle: phi, ..arc };
        let p = arc.point(phi);
        let second = Arc { start: unit(sub(p, arc.centre))?, angle: arc.angle - phi, ..arc };
        let share = |part: f64| match self.segments {
            CurveSegments::Count(n) => CurveSegments::Count(((n as f64 * part / arc.angle).round() as u32).max(1)),
            s => s,
        };
        Some((Self::of_arc(&first, share(phi)), Self::of_arc(&second, share(arc.angle - phi)), p))
    }
}

/// Length of a chain of points.
pub fn chain_length(points: &[V3]) -> f64 {
    points.windows(2).map(|w| norm(sub(w[1], w[0]))).sum()
}

/// The rotation about local 1 (degrees) of each segment of a curved frame
/// (`points` from [`FrameCurve::points`]) so that local 2 and 3 keep their
/// place relative to the arc (see the module documentation). `angle` and
/// `reference` are the frame's.
pub fn segment_angles(arc: &Arc, points: &[V3], angle: f64, reference: Option<&AxesReference>) -> Vec<f64> {
    let half = 0.5 * arc.angle;
    let (m, t) = (arc.point(half), arc.tangent(half));
    let (pi, pj) = (sub(m, t), add(m, t));
    let effective = effective_angle(pi, pj, angle, reference);
    let Some([_, e2, _]) = frame_axes(pi, pj, effective) else { return vec![effective; points.len().saturating_sub(1)] };
    let n = arc.normal;
    let (cn, cr) = (dot(e2, n), dot(e2, cross(n, t)));
    points
        .windows(2)
        .map(|w| {
            let Some(tk) = unit(sub(w[1], w[0])) else { return effective };
            let e2k = add(scale(n, cn), scale(cross(n, tk), cr));
            angle_for_axis2(w[0], w[1], e2k).unwrap_or(effective)
        })
        .collect()
}

/// The frame angle that gives a curved frame's middle tangent local axis 2
/// along `e2` (its part normal to the tangent); `None` when `e2` is along the
/// tangent. Used to keep the orientation when a curved frame is rotated or
/// mirrored.
pub fn angle_for_middle_axis2(arc: &Arc, e2: V3) -> Option<f64> {
    let half = 0.5 * arc.angle;
    let (m, t) = (arc.point(half), arc.tangent(half));
    angle_for_axis2(sub(m, t), add(m, t), e2)
}

/// Local axis 2 at the middle of a curved frame (with its angle and reference).
pub fn middle_axis2(arc: &Arc, angle: f64, reference: Option<&AxesReference>) -> Option<V3> {
    let half = 0.5 * arc.angle;
    let (m, t) = (arc.point(half), arc.tangent(half));
    let (pi, pj) = (sub(m, t), add(m, t));
    frame_axes(pi, pj, effective_angle(pi, pj, angle, reference)).map(|a| a[1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    fn close(a: V3, b: V3, tol: f64) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() <= tol)
    }

    #[test]
    fn quarter_circle_through_three_points() {
        let r = 5.0;
        let (a, b) = ([r, 0.0, 0.0], [0.0, r, 0.0]);
        let p = [r * 0.6, r * 0.8, 0.0];
        let c = FrameCurve::through(a, b, p, CurveSegments::Count(9)).unwrap();
        let arc = c.arc(a, b).unwrap();
        assert!(close(arc.centre, [0.0; 3], 1e-12), "{:?}", arc.centre);
        assert!((arc.radius - r).abs() < 1e-12);
        assert!((arc.angle - FRAC_PI_2).abs() < 1e-12);
        assert!(close(arc.normal, [0.0, 0.0, 1.0], 1e-12));
        let pts = c.points(a, b);
        assert_eq!(pts.len(), 10);
        assert_eq!((pts[0], pts[9]), (a, b));
        for q in &pts {
            assert!((norm(*q) - r).abs() < 1e-12);
        }
        // The rise: from the chord midpoint (2.5, 2.5) to (r/√2, r/√2).
        let s = r / 2f64.sqrt();
        assert!(close(c.rise, [s - 2.5, s - 2.5, 0.0], 1e-12));
        // Chain length 2·n·R·sin(θ/2n).
        let chain = chain_length(&pts);
        assert!((chain - 18.0 * r * (FRAC_PI_2 / 18.0).sin()).abs() < 1e-12);
        assert!((arc.length() - chain) / arc.length() < 0.0013);
    }

    #[test]
    fn arcs_over_half_a_circle_and_the_other_way_round() {
        // Three quarters of a circle: from (r, 0) clockwise round to (0, r) through (0, -r).
        let r = 2.0;
        let (a, b) = ([r, 0.0, 1.0], [0.0, r, 1.0]);
        let c = FrameCurve::through(a, b, [0.0, -r, 1.0], CurveSegments::MaxAngle(10.0)).unwrap();
        let arc = c.arc(a, b).unwrap();
        assert!((arc.angle - 1.5 * PI).abs() < 1e-12, "{}", arc.angle);
        assert!(close(arc.normal, [0.0, 0.0, -1.0], 1e-12));
        assert!(close(arc.centre, [0.0, 0.0, 1.0], 1e-12));
        assert_eq!(c.segment_count(a, b), 27);
        // A half circle (rise = half the chord).
        let c = FrameCurve::new([0.0, 0.0, 3.0]);
        let arc = c.arc([0.0; 3], [6.0, 0.0, 0.0]).unwrap();
        assert!((arc.angle - PI).abs() < 1e-12 && (arc.radius - 3.0).abs() < 1e-12);
        assert!(close(arc.point(FRAC_PI_2), [3.0, 0.0, 3.0], 1e-12));
        // Collinear points and flat curves have no arc.
        assert!(FrameCurve::through([0.0; 3], [2.0, 0.0, 0.0], [1.0, 0.0, 0.0], Default::default()).is_none());
        assert!(FrameCurve::new([1.0, 0.0, 0.0]).arc([0.0; 3], [4.0, 0.0, 0.0]).is_none());
        assert_eq!(FrameCurve::new([1.0, 0.0, 0.0]).points([0.0; 3], [4.0, 0.0, 0.0]).len(), 2);
    }

    #[test]
    fn arc_about_a_centre() {
        // Centre at the origin, start (4, 0, 2), counter-clockwise about +Z to the direction of -Y.
        let (c, end) = FrameCurve::about_centre([0.0, 0.0, 0.0], [4.0, 0.0, 2.0], [0.0, -9.0, 0.0], [0.0, 0.0, 1.0], Default::default()).unwrap();
        assert!(close(end, [0.0, -4.0, 2.0], 1e-12), "{end:?}");
        let arc = c.arc([4.0, 0.0, 2.0], end).unwrap();
        assert!((arc.angle - 1.5 * PI).abs() < 1e-12);
        assert!(close(arc.centre, [0.0, 0.0, 2.0], 1e-12));
        assert!(close(arc.point(PI), [-4.0, 0.0, 2.0], 1e-12));
        assert!(FrameCurve::about_centre([0.0; 3], [4.0, 0.0, 0.0], [5.0, 0.0, 0.0], [0.0, 0.0, 1.0], Default::default()).is_none());
    }

    #[test]
    fn moving_a_joint_keeps_the_bulge_and_maps_follow_rotations() {
        let c = FrameCurve::new([0.0, 1.0, 0.0]);
        // The chord turned slightly: the rise is re-projected normal to it.
        let arc = c.arc([0.0; 3], [4.0, 0.4, 0.0]).unwrap();
        assert!(arc.radius > 2.0 && arc.angle < PI);
        // Rotating the frame and its rise by 90° about X gives an arch in XZ.
        let rot = |v: V3| [v[0], -v[2], v[1]];
        let m = c.mapped(rot);
        let arc = m.arc([0.0; 3], [4.0, 0.0, 0.0]).unwrap();
        assert!(close(arc.point(0.5 * arc.angle), [2.0, 0.0, 1.0], 1e-12));
    }

    #[test]
    fn split_keeps_the_circle() {
        let (a, b) = ([5.0, 0.0, 0.0], [0.0, 5.0, 0.0]);
        let c = FrameCurve::through(a, b, [3.0, 4.0, 0.0], CurveSegments::Count(9)).unwrap();
        let (c1, c2, p) = c.split(a, b, FRAC_PI_2 / 3.0).unwrap();
        assert!(close(p, [5.0 * (PI / 6.0).cos(), 2.5, 0.0], 1e-12));
        for (x, (s, e)) in [(c1, (a, p)), (c2, (p, b))] {
            let arc = x.arc(s, e).unwrap();
            assert!(close(arc.centre, [0.0; 3], 1e-9) && (arc.radius - 5.0).abs() < 1e-9);
        }
        assert_eq!((c1.segments, c2.segments), (CurveSegments::Count(3), CurveSegments::Count(6)));
    }

    #[test]
    fn local_axes_are_carried_along_the_arc() {
        // A curved beam in plan: local 2 vertical on every segment.
        let (a, b) = ([5.0, 0.0, 3.0], [0.0, 5.0, 3.0]);
        let c = FrameCurve::through(a, b, [3.0, 4.0, 3.0], CurveSegments::Count(6)).unwrap();
        let arc = c.arc(a, b).unwrap();
        let pts = c.points(a, b);
        for (w, ang) in pts.windows(2).zip(segment_angles(&arc, &pts, 0.0, None)) {
            let [_, e2, _] = frame_axes(w[0], w[1], ang).unwrap();
            assert!(close(e2, [0.0, 0.0, 1.0], 1e-12), "{e2:?}");
        }
        // A half-circle arch in XZ: local 2 points away from the centre on
        // every segment, also on the vertical-ish ones at the springings
        // (the default rule alone would flip it there).
        let c = FrameCurve::new([0.0, 0.0, 5.0]);
        let (a, b) = ([0.0; 3], [10.0, 0.0, 0.0]);
        let arc = c.arc(a, b).unwrap();
        let pts = c.points(a, b);
        let angles = segment_angles(&arc, &pts, 0.0, None);
        assert_eq!(angles.len(), 36);
        for (w, ang) in pts.windows(2).zip(angles) {
            let [_, e2, e3] = frame_axes(w[0], w[1], ang).unwrap();
            let out = unit(sub(mid(w[0], w[1]), arc.centre)).unwrap();
            assert!(dot(e2, out) > 1.0 - 1e-12, "{e2:?} {out:?}");
            assert!(close(e3, [0.0, -1.0, 0.0], 1e-12) || close(e3, [0.0, 1.0, 0.0], 1e-12));
            assert!(close(e3, [0.0, -1.0, 0.0], 1e-12), "local 3 keeps its side: {e3:?}");
        }
        // A frame angle of 90° turns every segment alike.
        let angles = segment_angles(&arc, &pts, 90.0, None);
        for (w, ang) in pts.windows(2).zip(angles) {
            let [_, e2, _] = frame_axes(w[0], w[1], ang).unwrap();
            assert!(close(e2, [0.0, -1.0, 0.0], 1e-12) || close(e2, [0.0, 1.0, 0.0], 1e-12), "{e2:?}");
        }
        assert!((angle_for_middle_axis2(&arc, [0.0, 0.0, 1.0]).unwrap()).abs() < 1e-9);
    }

    #[test]
    fn segment_settings() {
        assert_eq!(CurveSegments::MaxAngle(10.0).count_for(FRAC_PI_2), 9);
        assert_eq!(CurveSegments::MaxAngle(10.0).count_for(FRAC_PI_2 + 1e-3), 10);
        assert_eq!(CurveSegments::Count(0).count_for(1.0), 1);
        assert_eq!(CurveSegments::Count(5000).count_for(1.0), MAX_SEGMENTS);
        assert!(CurveSegments::Count(0).validate().is_err());
        assert!(CurveSegments::MaxAngle(0.0).validate().is_err());
        assert!(CurveSegments::MaxAngle(15.0).validate().is_ok());
    }
}
