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
/// implicitly, any shape, self-intersections counted even-odd).
#[derive(Debug, Clone, PartialEq)]
pub enum Region {
    Rect(Rect),
    Polygon(Vec<Pos2>),
}

impl Region {
    /// True when `p` lies inside (the boundary of a box counts as inside).
    pub fn contains(&self, p: Pos2) -> bool {
        match self {
            Region::Rect(r) => r.contains(p),
            Region::Polygon(poly) => point_in_polygon(p, poly),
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
        }
    }

    /// True when the segment `a`–`b` crosses the outline of a lasso or
    /// polygon (always false for a box, which is convex).
    pub fn crosses_outline(&self, a: Pos2, b: Pos2) -> bool {
        match self {
            Region::Rect(_) => false,
            Region::Polygon(poly) => {
                let n = poly.len();
                n >= 3 && (0..n).any(|k| segments_cross(a, b, poly[k], poly[(k + 1) % n]))
            }
        }
    }

    /// A point of the region (to test whether the whole region lies inside
    /// an outline it does not cross).
    pub fn sample(&self) -> Option<Pos2> {
        match self {
            Region::Rect(r) => Some(r.center()),
            Region::Polygon(poly) => poly.first().copied(),
        }
    }

    /// False for a polygon of fewer than three distinct points or no area.
    pub fn is_usable(&self) -> bool {
        match self {
            Region::Rect(_) => true,
            Region::Polygon(poly) => poly.len() >= 3 && signed_area(poly).abs() > 1.0,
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
    fn rectangle_region_matches_the_box_rules() {
        let r = Region::Rect(Rect::from_min_max(pos2(0.0, 0.0), pos2(10.0, 10.0)));
        assert!(r.contains(pos2(10.0, 10.0)));
        assert!(r.touches_segment(pos2(-5.0, 5.0), pos2(15.0, 5.0)));
        assert!(!r.touches_segment(pos2(-5.0, 15.0), pos2(15.0, 12.0)));
        assert_eq!(r.sample(), Some(pos2(5.0, 5.0)));
    }
}
