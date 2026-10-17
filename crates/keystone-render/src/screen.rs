//! Minimal screen-space geometry (logical pixels, y down) for box, lasso and
//! polygon selection, so picking does not depend on a UI toolkit.

/// A point on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pos2 {
    pub x: f32,
    pub y: f32,
}

pub const fn pos2(x: f32, y: f32) -> Pos2 {
    Pos2 { x, y }
}

/// An axis-aligned screen rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub min: Pos2,
    pub max: Pos2,
}

impl Rect {
    pub const fn from_min_max(min: Pos2, max: Pos2) -> Self {
        Self { min, max }
    }

    pub fn contains(&self, p: Pos2) -> bool {
        self.min.x <= p.x && p.x <= self.max.x && self.min.y <= p.y && p.y <= self.max.y
    }

    pub fn center(&self) -> Pos2 {
        pos2((self.min.x + self.max.x) / 2.0, (self.min.y + self.max.y) / 2.0)
    }
}

/// The region of a selection: a box, or a lasso or polygon outline (closed
/// implicitly, any shape, self-intersections counted even-odd), or several
/// outlines counted together even-odd (a ring: the outer and the inner circle).
#[derive(Debug, Clone, PartialEq)]
pub enum Region {
    Rect(Rect),
    Polygon(Vec<Pos2>),
    Outlines(Vec<Vec<Pos2>>),
}

/// Number of points of an ellipse or circle outline.
pub const CURVE_POINTS: usize = 72;

/// A selection shape given by three clicked points (RFEM's rhomboid, ellipse
/// and circular ring selections; the RFEM manual names the shapes but not
/// how they are clicked, so the clicks are Keystone's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickShape {
    /// A parallelogram: two corners of one side, then a corner of the
    /// opposite side (the fourth corner completes it).
    Rhomboid,
    /// The centre, the end of the first semi-axis (its direction and length),
    /// then a point at the distance of the second semi-axis from the first.
    Ellipse,
    /// The centre, then a point on each circle (inner and outer, either order).
    Ring,
}

impl ClickShape {
    /// The region of the three points `p` (`None` for fewer points), and
    /// whether it selects crossing objects: as for the box, a shape whose
    /// first side or radius is drawn to the left is a crossing selection,
    /// to the right a window (objects wholly inside).
    pub fn region(self, p: &[Pos2]) -> Option<(Region, bool)> {
        if p.len() < 3 {
            return None;
        }
        let (a, b, c) = (p[0], p[1], p[2]);
        let crossing = b.x < a.x;
        let region = match self {
            ClickShape::Rhomboid => Region::Polygon(rhomboid(a, b, c).to_vec()),
            ClickShape::Ellipse => Region::Polygon(ellipse(a, b, c)),
            ClickShape::Ring => {
                let (r1, r2) = (dist(a, b), dist(a, c));
                Region::Outlines(vec![circle(a, r1.max(r2)), circle(a, r1.min(r2))])
            }
        };
        Some((region, crossing))
    }

    /// The outlines drawn while the shape is clicked: the points so far and
    /// the pointer (`at`) as the next point.
    pub fn preview(self, p: &[Pos2], at: Pos2) -> Vec<Vec<Pos2>> {
        match (self, p.len()) {
            (_, 0) => Vec::new(),
            (ClickShape::Ring, 1) => vec![circle(p[0], dist(p[0], at))],
            (ClickShape::Ring, _) => vec![circle(p[0], dist(p[0], p[1])), circle(p[0], dist(p[0], at))],
            (ClickShape::Ellipse, 1) => vec![circle(p[0], dist(p[0], at))],
            (_, 1) => vec![vec![p[0], at]],
            (_, _) => match self.region(&[p[0], p[1], at]) {
                Some((Region::Polygon(poly), _)) => vec![poly],
                Some((Region::Outlines(o), _)) => o,
                _ => Vec::new(),
            },
        }
    }
}

fn dist(a: Pos2, b: Pos2) -> f32 {
    ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt()
}

/// The parallelogram with corners `a`, `b`, `c` and `a + (c − b)`.
pub fn rhomboid(a: Pos2, b: Pos2, c: Pos2) -> [Pos2; 4] {
    [a, b, c, pos2(a.x + c.x - b.x, a.y + c.y - b.y)]
}

/// A circle of `r` around `c` as an outline.
pub fn circle(c: Pos2, r: f32) -> Vec<Pos2> {
    (0..CURVE_POINTS)
        .map(|k| {
            let t = k as f32 / CURVE_POINTS as f32 * std::f32::consts::TAU;
            pos2(c.x + r * t.cos(), c.y + r * t.sin())
        })
        .collect()
}

/// The ellipse around `c` with the first semi-axis from `c` to `a` and the
/// second as long as the distance of `b` from the first axis's line.
pub fn ellipse(c: Pos2, a: Pos2, b: Pos2) -> Vec<Pos2> {
    let (ux, uy) = (a.x - c.x, a.y - c.y);
    let l = (ux * ux + uy * uy).sqrt();
    if l <= 0.0 {
        return vec![c];
    }
    // Unit normal to the first axis and the second semi-axis length.
    let (nx, ny) = (-uy / l, ux / l);
    let r2 = ((b.x - c.x) * nx + (b.y - c.y) * ny).abs();
    (0..CURVE_POINTS)
        .map(|k| {
            let t = k as f32 / CURVE_POINTS as f32 * std::f32::consts::TAU;
            let (ct, st) = (t.cos(), t.sin());
            pos2(c.x + ux * ct + nx * r2 * st, c.y + uy * ct + ny * r2 * st)
        })
        .collect()
}

/// Even-odd containment over several outlines.
fn in_outlines(p: Pos2, outlines: &[Vec<Pos2>]) -> bool {
    outlines.iter().filter(|o| point_in_polygon(p, o)).count() % 2 == 1
}

/// True when the segment `a`–`b` crosses an edge of an outline.
fn crosses_poly(a: Pos2, b: Pos2, poly: &[Pos2]) -> bool {
    let n = poly.len();
    n >= 3 && (0..n).any(|k| segments_cross(a, b, poly[k], poly[(k + 1) % n]))
}

impl Region {
    /// True when `p` lies inside (the boundary of a box counts as inside).
    pub fn contains(&self, p: Pos2) -> bool {
        match self {
            Region::Rect(r) => r.contains(p),
            Region::Polygon(poly) => point_in_polygon(p, poly),
            Region::Outlines(o) => in_outlines(p, o),
        }
    }

    /// True when the segment `a`–`b` has a point inside the region or
    /// crosses its outline.
    pub fn touches_segment(&self, a: Pos2, b: Pos2) -> bool {
        match self {
            Region::Rect(r) => segment_touches_rect(a, b, *r),
            Region::Polygon(poly) => {
                if poly.len() < 3 {
                    return false;
                }
                if point_in_polygon(a, poly) || point_in_polygon(b, poly) {
                    return true;
                }
                let n = poly.len();
                (0..n).any(|k| segments_cross(a, b, poly[k], poly[(k + 1) % n]))
            }
            Region::Outlines(o) => in_outlines(a, o) || in_outlines(b, o) || o.iter().any(|poly| crosses_poly(a, b, poly)),
        }
    }

    /// True when the segment `a`–`b` crosses the outline of a lasso or
    /// polygon (always false for a box, which is convex).
    pub fn crosses_outline(&self, a: Pos2, b: Pos2) -> bool {
        match self {
            Region::Rect(_) => false,
            Region::Polygon(poly) => crosses_poly(a, b, poly),
            Region::Outlines(o) => o.iter().any(|poly| crosses_poly(a, b, poly)),
        }
    }

    /// A point of the region (to test whether the whole region lies inside
    /// an outline it does not cross).
    pub fn sample(&self) -> Option<Pos2> {
        match self {
            Region::Rect(r) => Some(r.center()),
            Region::Polygon(poly) => poly.first().copied(),
            Region::Outlines(o) => o.first().and_then(|p| p.first().copied()),
        }
    }

    /// False for a polygon of fewer than three distinct points or no area.
    pub fn is_usable(&self) -> bool {
        match self {
            Region::Rect(_) => true,
            Region::Polygon(poly) => poly.len() >= 3 && signed_area(poly).abs() > 1.0,
            Region::Outlines(o) => {
                let areas: Vec<f32> = o.iter().map(|p| signed_area(p).abs()).collect();
                // A ring needs an area between its circles too.
                o.iter().all(|p| p.len() >= 3) && areas.first().is_some_and(|&a| a - areas.iter().skip(1).sum::<f32>() > 1.0)
            }
        }
    }
}

/// The signed area of a closed outline in square pixels; with
/// y pointing down, positive means the outline runs clockwise on screen.
pub fn signed_area(poly: &[Pos2]) -> f32 {
    let n = poly.len();
    if n < 3 {
        return 0.0;
    }
    let mut s = 0.0f64;
    for k in 0..n {
        let (a, b) = (poly[k], poly[(k + 1) % n]);
        s += a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64;
    }
    (s / 2.0) as f32
}

/// True when the outline runs clockwise on screen. Lasso and polygon
/// selections follow the CAD convention: clockwise is a window (objects fully
/// inside), counter-clockwise a crossing selection (objects touching too).
pub fn is_clockwise(poly: &[Pos2]) -> bool {
    signed_area(poly) > 0.0
}

/// Even-odd point in polygon test.
pub fn point_in_polygon(p: Pos2, poly: &[Pos2]) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}

/// True when the segments `a`–`b` and `c`–`d` share a point.
pub fn segments_cross(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> bool {
    let cross = |o: Pos2, p: Pos2, q: Pos2| (p.x as f64 - o.x as f64) * (q.y as f64 - o.y as f64) - (p.y as f64 - o.y as f64) * (q.x as f64 - o.x as f64);
    // `q` (collinear with `o`–`p`) lies within the segment's bounds.
    let on = |o: Pos2, p: Pos2, q: Pos2| q.x >= o.x.min(p.x) && q.x <= o.x.max(p.x) && q.y >= o.y.min(p.y) && q.y <= o.y.max(p.y);
    let (d1, d2, d3, d4) = (cross(c, d, a), cross(c, d, b), cross(a, b, c), cross(a, b, d));
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0)) {
        return true;
    }
    (d1 == 0.0 && on(c, d, a)) || (d2 == 0.0 && on(c, d, b)) || (d3 == 0.0 && on(a, b, c)) || (d4 == 0.0 && on(a, b, d))
}

/// True when the segment `a`–`b` has a point in the rectangle.
pub fn segment_touches_rect(a: Pos2, b: Pos2, r: Rect) -> bool {
    if r.contains(a) || r.contains(b) {
        return true;
    }
    // Liang–Barsky clip of the segment against the rectangle.
    let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [
        (-dx, (a.x - r.min.x) as f64),
        (dx, (r.max.x - a.x) as f64),
        (-dy, (a.y - r.min.y) as f64),
        (dy, (r.max.y - a.y) as f64),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 { t0 = t0.max(t) } else { t1 = t1.min(t) }
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(cw: bool) -> Vec<Pos2> {
        // Clockwise on screen (y down): left-top, right-top, right-bottom, left-bottom.
        let mut v = vec![pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 10.0), pos2(0.0, 10.0)];
        if !cw {
            v.reverse();
        }
        v
    }

    #[test]
    fn orientation_on_screen() {
        assert!(is_clockwise(&square(true)));
        assert!(!is_clockwise(&square(false)));
        assert_eq!(signed_area(&square(true)), 100.0);
        assert!(!Region::Polygon(vec![pos2(0.0, 0.0), pos2(5.0, 5.0)]).is_usable());
    }

    #[test]
    fn polygon_contains_and_touches() {
        // An L-shaped outline: the notch (top right) is outside.
        let l = Region::Polygon(vec![pos2(0.0, 0.0), pos2(4.0, 0.0), pos2(4.0, 6.0), pos2(10.0, 6.0), pos2(10.0, 10.0), pos2(0.0, 10.0)]);
        assert!(l.contains(pos2(2.0, 2.0)));
        assert!(l.contains(pos2(8.0, 8.0)));
        assert!(!l.contains(pos2(8.0, 2.0)), "in the notch");
        // A segment inside the notch touches nothing; one through the notch's edge does.
        assert!(!l.touches_segment(pos2(6.0, 1.0), pos2(9.0, 4.0)));
        assert!(l.touches_segment(pos2(6.0, 1.0), pos2(6.0, 8.0)));
        // A segment crossing the whole outline without an end inside.
        assert!(l.touches_segment(pos2(-5.0, 8.0), pos2(15.0, 8.0)));
        assert!(!l.touches_segment(pos2(-5.0, -1.0), pos2(15.0, -1.0)));
        // Touching at a corner counts.
        assert!(segments_cross(pos2(4.0, -2.0), pos2(4.0, 0.0), pos2(0.0, 0.0), pos2(4.0, 0.0)));
    }

    #[test]
    fn rhomboid_ellipse_and_ring_regions() {
        // Rhomboid: a parallelogram leaning right; drawn left to right a window.
        let (r, crossing) = ClickShape::Rhomboid.region(&[pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(15.0, 10.0)]).unwrap();
        assert!(!crossing);
        assert_eq!(r, Region::Polygon(vec![pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(15.0, 10.0), pos2(5.0, 10.0)]));
        assert!(r.contains(pos2(12.0, 8.0)), "inside the leaning part");
        assert!(!r.contains(pos2(1.0, 8.0)), "outside the leaning side");
        let (_, crossing) = ClickShape::Rhomboid.region(&[pos2(10.0, 0.0), pos2(0.0, 0.0), pos2(-5.0, 10.0)]).unwrap();
        assert!(crossing, "first side drawn to the left");
        assert!(ClickShape::Rhomboid.region(&[pos2(0.0, 0.0), pos2(1.0, 0.0)]).is_none());

        // Ellipse: semi-axes 20 (along x) and 5.
        let (e, _) = ClickShape::Ellipse.region(&[pos2(50.0, 50.0), pos2(70.0, 50.0), pos2(40.0, 55.0)]).unwrap();
        assert!(e.contains(pos2(68.0, 50.0)) && e.contains(pos2(50.0, 54.0)));
        assert!(!e.contains(pos2(50.0, 56.0)) && !e.contains(pos2(66.0, 54.0)), "outside x²/400 + y²/25 = 1");
        // A segment through the ellipse without an end inside touches it.
        assert!(e.touches_segment(pos2(50.0, 30.0), pos2(50.0, 70.0)));
        assert!(e.is_usable());

        // Ring: radii 10 and 20 (clicked in either order).
        let (ring, crossing) = ClickShape::Ring.region(&[pos2(0.0, 0.0), pos2(-20.0, 0.0), pos2(10.0, 0.0)]).unwrap();
        assert!(crossing, "first radius to the left");
        assert!(ring.contains(pos2(15.0, 0.0)) && ring.contains(pos2(0.0, -15.0)));
        assert!(!ring.contains(pos2(0.0, 0.0)), "the hole");
        assert!(!ring.contains(pos2(25.0, 0.0)));
        // A segment in the annulus is inside; one through the hole crosses the outline.
        assert!(!ring.crosses_outline(pos2(14.0, 2.0), pos2(14.0, -2.0)));
        assert!(ring.crosses_outline(pos2(15.0, 0.0), pos2(-15.0, 0.0)));
        assert!(ring.touches_segment(pos2(-5.0, 0.0), pos2(5.0, 0.0)) == false, "wholly in the hole");
        assert!(ring.is_usable());
        let (same, _) = ClickShape::Ring.region(&[pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 0.0)]).unwrap();
        assert!(!same.is_usable(), "no area between equal circles");

        // Previews: a line, then the shape through the pointer.
        assert_eq!(ClickShape::Rhomboid.preview(&[pos2(0.0, 0.0)], pos2(5.0, 0.0)), vec![vec![pos2(0.0, 0.0), pos2(5.0, 0.0)]]);
        assert_eq!(ClickShape::Ring.preview(&[pos2(0.0, 0.0), pos2(5.0, 0.0)], pos2(9.0, 0.0)).len(), 2);
        assert_eq!(ClickShape::Ellipse.preview(&[pos2(0.0, 0.0), pos2(5.0, 0.0)], pos2(0.0, 2.0))[0].len(), CURVE_POINTS);
    }

    #[test]
    fn rectangle_region_matches_the_box_rules() {
        let r = Region::Rect(Rect::from_min_max(pos2(0.0, 0.0), pos2(10.0, 10.0)));
        assert!(r.contains(pos2(10.0, 10.0)));
        assert!(r.touches_segment(pos2(-5.0, 5.0), pos2(15.0, 5.0)));
        assert!(!r.touches_segment(pos2(-5.0, 15.0), pos2(15.0, 12.0)));
        assert_eq!(r.sample(), Some(pos2(5.0, 5.0)));
    }
}
