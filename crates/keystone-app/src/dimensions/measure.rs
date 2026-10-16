//! Tools › Measure: distance (with ΔX, ΔY, ΔZ), the angle between three
//! points and the area of a picked polygon. Results go to the status bar and
//! the Measure window; nothing is saved.

use keystone_core::{Quantity, UnitSystem};

/// What the measure tool measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureKind {
    Distance,
    Angle,
    Area,
}

impl MeasureKind {
    pub const ALL: [MeasureKind; 3] = [Self::Distance, Self::Angle, Self::Area];

    pub fn label(self) -> &'static str {
        match self {
            Self::Distance => "distance",
            Self::Angle => "angle",
            Self::Area => "area",
        }
    }

    /// Points that complete a measurement (`None`: the area, finished by the user).
    pub fn needed(self) -> Option<usize> {
        match self {
            Self::Distance => Some(2),
            Self::Angle => Some(3),
            Self::Area => None,
        }
    }

    pub(crate) fn prompt(self, n: usize) -> String {
        match (self, n) {
            (Self::Distance, 0) => "pick the first point".into(),
            (Self::Distance, _) => "pick the second point".into(),
            (Self::Angle, 0) => "pick a point on the first arm".into(),
            (Self::Angle, 1) => "pick the vertex".into(),
            (Self::Angle, _) => "pick a point on the second arm".into(),
            (Self::Area, n) if n >= 3 => format!("pick corner {} (Enter, right-click or the first corner finishes)", n + 1),
            (Self::Area, n) => format!("pick corner {}", n + 1),
        }
    }
}

/// Length and components of the vector from `a` to `b`.
pub fn distance(a: [f64; 3], b: [f64; 3]) -> (f64, [f64; 3]) {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(), d)
}

/// Angle at `v` between the arms to `a` and `b`, in degrees (0–180;
/// `None` when an arm has no length).
pub fn angle_deg(a: [f64; 3], v: [f64; 3], b: [f64; 3]) -> Option<f64> {
    let (la, u) = distance(v, a);
    let (lb, w) = distance(v, b);
    if la < 1e-12 || lb < 1e-12 {
        return None;
    }
    // atan2 of |u × w| and u · w: accurate also near 0° and 180°.
    let cross = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
    let c = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
    let d = u[0] * w[0] + u[1] * w[1] + u[2] * w[2];
    Some(c.atan2(d).to_degrees())
}

/// Area of a planar polygon in space (Newell's method; any orientation).
pub fn polygon_area(pts: &[[f64; 3]]) -> f64 {
    let n = pts.len();
    if n < 3 {
        return 0.0;
    }
    let mut s = [0.0f64; 3];
    for k in 0..n {
        let (p, q) = (pts[k], pts[(k + 1) % n]);
        s[0] += (p[1] - q[1]) * (p[2] + q[2]);
        s[1] += (p[2] - q[2]) * (p[0] + q[0]);
        s[2] += (p[0] - q[0]) * (p[1] + q[1]);
    }
    0.5 * (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt()
}

/// Length around the points (closed: back to the first).
pub fn perimeter(pts: &[[f64; 3]], closed: bool) -> f64 {
    let n = pts.len();
    let segs = if closed { n } else { n.saturating_sub(1) };
    (0..segs).map(|k| distance(pts[k], pts[(k + 1) % n]).0).sum()
}

/// An area in the display unit² with the decimals of lengths ("24.000 m²").
fn area_text(units: &UnitSystem, a: f64) -> String {
    let decimals = units.decimals_of(keystone_core::units::UnitCategory::Length) as usize;
    format!("{} {}", keystone_core::units::fmt_fixed(units.to_display(Quantity::Area, a), decimals), Quantity::Area.label(units))
}

/// A finished measurement.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    pub kind: MeasureKind,
    pub points: Vec<[f64; 3]>,
}

impl Measurement {
    /// The result as lines of text with units, e.g. "Distance 6.708 m",
    /// "ΔX 6.000 m", ….
    pub fn lines(&self, units: &UnitSystem) -> Vec<String> {
        let len = |v: f64| units.format_with_unit(Quantity::Length, v);
        let p = &self.points;
        match self.kind {
            MeasureKind::Distance if p.len() >= 2 => {
                let (l, d) = distance(p[0], p[1]);
                let horizontal = (d[0] * d[0] + d[1] * d[1]).sqrt();
                vec![
                    format!("Distance {}", len(l)),
                    format!("ΔX {}", len(d[0])),
                    format!("ΔY {}", len(d[1])),
                    format!("ΔZ {}", len(d[2])),
                    format!("Horizontal {}", len(horizontal)),
                ]
            }
            MeasureKind::Angle if p.len() >= 3 => match angle_deg(p[0], p[1], p[2]) {
                Some(a) => vec![format!("Angle {}°", keystone_core::units::fmt_fixed(a, 2)), format!("Supplement {}°", keystone_core::units::fmt_fixed(180.0 - a, 2))],
                None => vec!["Angle undefined: a point is on the vertex".into()],
            },
            MeasureKind::Area if p.len() >= 3 => vec![
                format!("Area {}", area_text(units, polygon_area(p))),
                format!("Perimeter {}", len(perimeter(p, true))),
                format!("{} corners", p.len()),
            ],
            // Partial measurements (while picking).
            MeasureKind::Area | MeasureKind::Angle if p.len() >= 2 => vec![format!("Length {}", len(perimeter(p, false)))],
            _ => vec![],
        }
    }

    /// The main result for labels: "6.708 m", "45.00°", "24.000 m²".
    pub fn label(&self, units: &UnitSystem) -> String {
        let p = &self.points;
        match self.kind {
            MeasureKind::Distance if p.len() >= 2 => units.format_with_unit(Quantity::Length, distance(p[0], p[1]).0),
            MeasureKind::Angle if p.len() >= 3 => angle_deg(p[0], p[1], p[2]).map_or_else(String::new, |a| format!("{}°", keystone_core::units::fmt_fixed(a, 2))),
            MeasureKind::Area if p.len() >= 3 => area_text(units, polygon_area(p)),
            _ => self.lines(units).first().cloned().unwrap_or_default(),
        }
    }

    /// One line for the status bar.
    pub fn summary(&self, units: &UnitSystem) -> String {
        let lines = self.lines(units);
        match lines.split_first() {
            Some((first, rest)) if !rest.is_empty() => format!("{first} ({})", rest.join(", ")),
            Some((first, _)) => first.clone(),
            None => String::new(),
        }
    }
}
