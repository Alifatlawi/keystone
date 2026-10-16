//! Frame cross-sections and their geometric properties.
//!
//! Local axis convention: the section depth runs along local axis 2 and the
//! width along local axis 3. `i33` is the moment of inertia for bending in the
//! 1-2 plane (major axis for an I-section with a vertical web).

use crate::ids::{MaterialId, Named};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct SectionProperties {
    pub area: f64,
    /// St. Venant torsional constant.
    pub torsion: f64,
    pub i33: f64,
    pub i22: f64,
    /// Shear area for shear along local 2 (0 = ignore shear deformation).
    pub as2: f64,
    /// Shear area for shear along local 3.
    pub as3: f64,
    pub s33: f64,
    pub s22: f64,
    pub z33: f64,
    pub z22: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SectionShape {
    Rectangle { depth: f64, width: f64 },
    Circle { diameter: f64 },
    Pipe { diameter: f64, thickness: f64 },
    /// Rectangular hollow section.
    Tube { depth: f64, width: f64, flange_thickness: f64, web_thickness: f64 },
    /// Doubly symmetric I/H/W section.
    ISection { depth: f64, flange_width: f64, flange_thickness: f64, web_thickness: f64 },
    Channel { depth: f64, flange_width: f64, flange_thickness: f64, web_thickness: f64 },
    Tee { depth: f64, flange_width: f64, flange_thickness: f64, web_thickness: f64 },
    /// Single angle: vertical leg `depth` (thickness `web_thickness`), horizontal
    /// leg `width` (thickness `flange_thickness`). Properties use geometric axes.
    Angle { depth: f64, width: f64, flange_thickness: f64, web_thickness: f64 },
    /// Two equal angles back to back, symmetric about local axis 2: the
    /// back-to-back legs (`depth`, thickness `web_thickness`) run along local 2
    /// with `separation` between them (gusset or spacer); the outstanding legs
    /// (`width` each, thickness `flange_thickness`) lie at the +2 end, like the
    /// flange of a tee. Properties are for the pair acting together.
    DoubleAngle { depth: f64, width: f64, flange_thickness: f64, web_thickness: f64, separation: f64 },
    General(SectionProperties),
}

impl SectionShape {
    pub fn kind_label(&self) -> &'static str {
        match self {
            Self::Rectangle { .. } => "Rectangle",
            Self::Circle { .. } => "Circle",
            Self::Pipe { .. } => "Pipe",
            Self::Tube { .. } => "Tube",
            Self::ISection { .. } => "I / Wide Flange",
            Self::Channel { .. } => "Channel",
            Self::Tee { .. } => "Tee",
            Self::Angle { .. } => "Angle",
            Self::DoubleAngle { .. } => "Double angle",
            Self::General(_) => "General",
        }
    }

    /// Overall (depth, width) for drawing; general sections use an equivalent square.
    pub fn outline(&self) -> (f64, f64) {
        match *self {
            Self::Rectangle { depth, width } => (depth, width),
            Self::Circle { diameter } | Self::Pipe { diameter, .. } => (diameter, diameter),
            Self::Tube { depth, width, .. } | Self::Angle { depth, width, .. } => (depth, width),
            Self::DoubleAngle { depth, width, separation, .. } => (depth, 2.0 * width + separation),
            Self::ISection { depth, flange_width, .. }
            | Self::Channel { depth, flange_width, .. }
            | Self::Tee { depth, flange_width, .. } => (depth, flange_width),
            Self::General(p) => {
                let s = p.area.max(0.0).sqrt();
                (s, s)
            }
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let pos = |v: f64, what: &str| {
            if v > 0.0 && v.is_finite() { Ok(()) } else { Err(format!("{what} must be positive")) }
        };
        match *self {
            Self::Rectangle { depth, width } => {
                pos(depth, "depth")?;
                pos(width, "width")
            }
            Self::Circle { diameter } => pos(diameter, "diameter"),
            Self::Pipe { diameter, thickness } => {
                pos(diameter, "diameter")?;
                pos(thickness, "thickness")?;
                if 2.0 * thickness >= diameter {
                    return Err("wall thickness must be less than half the diameter".into());
                }
                Ok(())
            }
            Self::Tube { depth, width, flange_thickness: tf, web_thickness: tw } => {
                pos(depth, "depth")?;
                pos(width, "width")?;
                pos(tf, "flange thickness")?;
                pos(tw, "web thickness")?;
                if 2.0 * tf >= depth || 2.0 * tw >= width {
                    return Err("wall thicknesses too large for the outer dimensions".into());
                }
                Ok(())
            }
            Self::ISection { depth, flange_width, flange_thickness: tf, web_thickness: tw }
            | Self::Channel { depth, flange_width, flange_thickness: tf, web_thickness: tw } => {
                pos(depth, "depth")?;
                pos(flange_width, "flange width")?;
                pos(tf, "flange thickness")?;
                pos(tw, "web thickness")?;
                if 2.0 * tf >= depth || tw > flange_width {
                    return Err("plate thicknesses too large for the outer dimensions".into());
                }
                Ok(())
            }
            Self::Tee { depth, flange_width, flange_thickness: tf, web_thickness: tw } => {
                pos(depth, "depth")?;
                pos(flange_width, "flange width")?;
                pos(tf, "flange thickness")?;
                pos(tw, "web thickness")?;
                if tf >= depth || tw > flange_width {
                    return Err("plate thicknesses too large for the outer dimensions".into());
                }
                Ok(())
            }
            Self::Angle { depth, width, flange_thickness: tf, web_thickness: tw } => {
                pos(depth, "depth")?;
                pos(width, "width")?;
                pos(tf, "flange thickness")?;
                pos(tw, "web thickness")?;
                if tf >= depth || tw >= width {
                    return Err("leg thicknesses too large for the leg lengths".into());
                }
                Ok(())
            }
            Self::DoubleAngle { depth, width, flange_thickness: tf, web_thickness: tw, separation } => {
                pos(depth, "depth")?;
                pos(width, "width")?;
                pos(tf, "flange thickness")?;
                pos(tw, "web thickness")?;
                if tf >= depth || tw >= width {
                    return Err("leg thicknesses too large for the leg lengths".into());
                }
                if !(separation >= 0.0 && separation.is_finite()) {
                    return Err("separation must be zero or positive".into());
                }
                Ok(())
            }
            Self::General(p) => {
                pos(p.area, "area")?;
                pos(p.i33, "I33")?;
                pos(p.i22, "I22")?;
                pos(p.torsion, "torsional constant")
            }
        }
    }

    /// Geometric properties computed from the dimensions.
    pub fn properties(&self) -> SectionProperties {
        match *self {
            Self::General(p) => p,
            Self::Circle { diameter: d } => {
                let a = PI * d * d / 4.0;
                let i = PI * d.powi(4) / 64.0;
                SectionProperties {
                    area: a,
                    torsion: 2.0 * i,
                    i33: i,
                    i22: i,
                    as2: 0.9 * a,
                    as3: 0.9 * a,
                    s33: i / (d / 2.0),
                    s22: i / (d / 2.0),
                    z33: d.powi(3) / 6.0,
                    z22: d.powi(3) / 6.0,
                }
            }
            Self::Pipe { diameter: d, thickness: t } => {
                let ro = d / 2.0;
                let ri = ro - t;
                let a = PI * (ro * ro - ri * ri);
                let i = PI * (ro.powi(4) - ri.powi(4)) / 4.0;
                let z = 4.0 / 3.0 * (ro.powi(3) - ri.powi(3));
                SectionProperties {
                    area: a,
                    torsion: 2.0 * i,
                    i33: i,
                    i22: i,
                    as2: 0.5 * a,
                    as3: 0.5 * a,
                    s33: i / ro,
                    s22: i / ro,
                    z33: z,
                    z22: z,
                }
            }
            _ => {
                let rects = self.rectangles();
                let mut p = RectSet(&rects).properties();
                match *self {
                    Self::Rectangle { depth, width } => {
                        let (long, short) = if depth >= width { (depth, width) } else { (width, depth) };
                        let r = short / long;
                        p.torsion =
                            long * short.powi(3) * (1.0 / 3.0 - 0.21 * r * (1.0 - r.powi(4) / 12.0));
                        p.as2 = 5.0 / 6.0 * p.area;
                        p.as3 = 5.0 / 6.0 * p.area;
                    }
                    Self::Tube { depth: d, width: b, flange_thickness: tf, web_thickness: tw } => {
                        // Bredt's formula on the wall centreline.
                        let bm = b - tw;
                        let dm = d - tf;
                        p.torsion = 2.0 * tf * tw * bm * bm * dm * dm / (bm * tw + dm * tf);
                        p.as2 = 2.0 * d * tw;
                        p.as3 = 2.0 * b * tf;
                    }
                    Self::ISection { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw }
                    | Self::Channel { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw } => {
                        p.torsion = (2.0 * b * tf.powi(3) + (d - tf) * tw.powi(3)) / 3.0;
                        p.as2 = d * tw;
                        p.as3 = 5.0 / 3.0 * b * tf;
                    }
                    Self::Tee { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw } => {
                        p.torsion = (b * tf.powi(3) + (d - tf / 2.0) * tw.powi(3)) / 3.0;
                        p.as2 = d * tw;
                        p.as3 = 5.0 / 6.0 * b * tf;
                    }
                    Self::Angle { depth: d, width: b, flange_thickness: tf, web_thickness: tw } => {
                        p.torsion = ((d - tf / 2.0) * tw.powi(3) + (b - tw / 2.0) * tf.powi(3)) / 3.0;
                        p.as2 = d * tw;
                        p.as3 = b * tf;
                    }
                    Self::DoubleAngle { depth: d, width: b, flange_thickness: tf, web_thickness: tw, .. } => {
                        p.torsion = 2.0 * ((d - tf / 2.0) * tw.powi(3) + (b - tw / 2.0) * tf.powi(3)) / 3.0;
                        p.as2 = 2.0 * d * tw;
                        p.as3 = 2.0 * b * tf;
                    }
                    _ => unreachable!(),
                }
                p
            }
        }
    }

    /// Decomposition into non-overlapping rectangles (y along local 2, z along local 3).
    fn rectangles(&self) -> Vec<Rect> {
        match *self {
            Self::Rectangle { depth: d, width: b } => vec![Rect::new(0.0, d, 0.0, b)],
            Self::Tube { depth: d, width: b, flange_thickness: tf, web_thickness: tw } => vec![
                Rect::new(0.0, tf, 0.0, b),
                Rect::new(d - tf, d, 0.0, b),
                Rect::new(tf, d - tf, 0.0, tw),
                Rect::new(tf, d - tf, b - tw, b),
            ],
            Self::ISection { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw } => {
                let z0 = (b - tw) / 2.0;
                vec![
                    Rect::new(0.0, tf, 0.0, b),
                    Rect::new(d - tf, d, 0.0, b),
                    Rect::new(tf, d - tf, z0, z0 + tw),
                ]
            }
            Self::Channel { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw } => vec![
                Rect::new(0.0, tf, 0.0, b),
                Rect::new(d - tf, d, 0.0, b),
                Rect::new(tf, d - tf, 0.0, tw),
            ],
            Self::Tee { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw } => {
                let z0 = (b - tw) / 2.0;
                vec![Rect::new(d - tf, d, 0.0, b), Rect::new(0.0, d - tf, z0, z0 + tw)]
            }
            Self::Angle { depth: d, width: b, flange_thickness: tf, web_thickness: tw } => {
                vec![Rect::new(0.0, d, 0.0, tw), Rect::new(0.0, tf, tw, b)]
            }
            Self::DoubleAngle { depth: d, width: b, flange_thickness: tf, web_thickness: tw, separation: s } => {
                let r = b + s; // start of the right-hand angle's back leg
                vec![
                    Rect::new(0.0, d, b - tw, b),
                    Rect::new(d - tf, d, 0.0, b - tw),
                    Rect::new(0.0, d, r, r + tw),
                    Rect::new(d - tf, d, r + tw, r + b),
                ]
            }
            Self::Circle { .. } | Self::Pipe { .. } | Self::General(_) => Vec::new(),
        }
    }
}

/// Cross-section outline for drawing, in local (2, 3) coordinates: each point
/// is `[y, z]` with y along local axis 2 (depth) and z along local axis 3
/// (width), measured from the centroid.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionProfile {
    /// First loop is the outer boundary (counter-clockwise in the y-z plane,
    /// i.e. seen looking back along local axis 1); further loops are holes
    /// (clockwise), except that a double angle has two counter-clockwise
    /// outer loops (one per angle).
    pub loops: Vec<Vec<[f64; 2]>>,
    /// True when the loops approximate a curve (shade with smooth normals).
    pub smooth: bool,
}

impl SectionProfile {
    /// Signed area of one loop (shoelace; positive when counter-clockwise).
    pub fn loop_area(points: &[[f64; 2]]) -> f64 {
        let n = points.len();
        (0..n)
            .map(|i| {
                let (a, b) = (points[i], points[(i + 1) % n]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f64>()
            / 2.0
    }

    /// Net area (holes subtract, given their clockwise orientation).
    pub fn area(&self) -> f64 {
        self.loops.iter().map(|l| Self::loop_area(l)).sum()
    }

    /// Area centroid `[y, z]` of the net region.
    pub fn centroid(&self) -> [f64; 2] {
        let (mut a, mut cy, mut cz) = (0.0, 0.0, 0.0);
        for l in &self.loops {
            let n = l.len();
            for i in 0..n {
                let (p, q) = (l[i], l[(i + 1) % n]);
                let c = p[0] * q[1] - q[0] * p[1];
                a += c / 2.0;
                cy += (p[0] + q[0]) * c / 6.0;
                cz += (p[1] + q[1]) * c / 6.0;
            }
        }
        if a == 0.0 { [0.0, 0.0] } else { [cy / a, cz / a] }
    }

    /// Bounds `([y_min, z_min], [y_max, z_max])` of all loops.
    pub fn bounds(&self) -> ([f64; 2], [f64; 2]) {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for p in self.loops.iter().flatten() {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        if lo[0].is_finite() { (lo, hi) } else { ([0.0; 2], [0.0; 2]) }
    }
}

/// Default number of segments used for round sections.
pub const PROFILE_SEGMENTS: usize = 24;

/// Orients a loop: counter-clockwise when `ccw`, clockwise otherwise.
fn oriented(mut points: Vec<[f64; 2]>, ccw: bool) -> Vec<[f64; 2]> {
    if (SectionProfile::loop_area(&points) > 0.0) != ccw {
        points.reverse();
    }
    points
}

fn circle_loop(radius: f64, segments: usize) -> Vec<[f64; 2]> {
    (0..segments)
        .map(|i| {
            let (s, c) = (2.0 * PI * i as f64 / segments as f64).sin_cos();
            [radius * c, radius * s]
        })
        .collect()
}

fn rect_loop(y0: f64, y1: f64, z0: f64, z1: f64) -> Vec<[f64; 2]> {
    vec![[y0, z0], [y1, z0], [y1, z1], [y0, z1]]
}

impl SectionShape {
    /// Drawing outline with round shapes split into [`PROFILE_SEGMENTS`] segments.
    pub fn profile(&self) -> SectionProfile {
        self.profile_with_segments(PROFILE_SEGMENTS)
    }

    /// Drawing outline centred on the centroid. Plates are laid out exactly as
    /// for the section properties; general sections are drawn as the rectangle
    /// with the same area and I33.
    pub fn profile_with_segments(&self, segments: usize) -> SectionProfile {
        let n = segments.max(3);
        let (loops, smooth) = match *self {
            Self::Circle { diameter } => (vec![circle_loop(diameter / 2.0, n)], true),
            Self::Pipe { diameter, thickness } => {
                let ro = diameter / 2.0;
                (vec![circle_loop(ro, n), oriented(circle_loop(ro - thickness, n), false)], true)
            }
            Self::General(p) => {
                let (d, b) = if p.area > 0.0 && p.i33 > 0.0 {
                    let d = (12.0 * p.i33 / p.area).sqrt();
                    (d, p.area / d)
                } else if p.area > 0.0 {
                    (p.area.sqrt(), p.area.sqrt())
                } else {
                    (0.1, 0.1)
                };
                (vec![rect_loop(-d / 2.0, d / 2.0, -b / 2.0, b / 2.0)], false)
            }
            Self::Rectangle { depth: d, width: b } => (vec![rect_loop(0.0, d, 0.0, b)], false),
            Self::Tube { depth: d, width: b, flange_thickness: tf, web_thickness: tw } => {
                (vec![rect_loop(0.0, d, 0.0, b), oriented(rect_loop(tf, d - tf, tw, b - tw), false)], false)
            }
            Self::ISection { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw } => {
                let (z0, z1) = ((b - tw) / 2.0, (b + tw) / 2.0);
                let outline = vec![
                    [0.0, 0.0],
                    [tf, 0.0],
                    [tf, z0],
                    [d - tf, z0],
                    [d - tf, 0.0],
                    [d, 0.0],
                    [d, b],
                    [d - tf, b],
                    [d - tf, z1],
                    [tf, z1],
                    [tf, b],
                    [0.0, b],
                ];
                (vec![outline], false)
            }
            Self::Channel { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw } => {
                let outline = vec![[0.0, 0.0], [d, 0.0], [d, b], [d - tf, b], [d - tf, tw], [tf, tw], [tf, b], [0.0, b]];
                (vec![outline], false)
            }
            Self::Tee { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw } => {
                let (z0, z1) = ((b - tw) / 2.0, (b + tw) / 2.0);
                let outline =
                    vec![[0.0, z0], [d - tf, z0], [d - tf, 0.0], [d, 0.0], [d, b], [d - tf, b], [d - tf, z1], [0.0, z1]];
                (vec![outline], false)
            }
            Self::Angle { depth: d, width: b, flange_thickness: tf, web_thickness: tw } => {
                let outline = vec![[0.0, 0.0], [d, 0.0], [d, tw], [tf, tw], [tf, b], [0.0, b]];
                (vec![outline], false)
            }
            Self::DoubleAngle { depth: d, width: b, flange_thickness: tf, web_thickness: tw, separation: s } => {
                // Two separate outlines (both counter-clockwise), mirrored about
                // the centre of the gap.
                let left = vec![[0.0, b - tw], [0.0, b], [d, b], [d, 0.0], [d - tf, 0.0], [d - tf, b - tw]];
                let w = 2.0 * b + s;
                let right: Vec<[f64; 2]> = left.iter().rev().map(|p| [p[0], w - p[1]]).collect();
                (vec![oriented(left, true), oriented(right, true)], false)
            }
        };
        let mut profile = SectionProfile { loops, smooth };
        if let Some(outer) = profile.loops.first_mut() {
            *outer = oriented(std::mem::take(outer), true);
        }
        let c = profile.centroid();
        for p in profile.loops.iter_mut().flatten() {
            p[0] -= c[0];
            p[1] -= c[1];
        }
        profile
    }
}

#[derive(Debug, Clone, Copy)]
struct Rect {
    y0: f64,
    y1: f64,
    z0: f64,
    z1: f64,
}

impl Rect {
    fn new(y0: f64, y1: f64, z0: f64, z1: f64) -> Self {
        Self { y0, y1, z0, z1 }
    }
    fn area(&self) -> f64 {
        (self.y1 - self.y0) * (self.z1 - self.z0)
    }
}

struct RectSet<'a>(&'a [Rect]);

impl RectSet<'_> {
    fn properties(&self) -> SectionProperties {
        let rs = self.0;
        let area: f64 = rs.iter().map(Rect::area).sum();
        let yc = rs.iter().map(|r| r.area() * (r.y0 + r.y1) / 2.0).sum::<f64>() / area;
        let zc = rs.iter().map(|r| r.area() * (r.z0 + r.z1) / 2.0).sum::<f64>() / area;
        let mut i33 = 0.0;
        let mut i22 = 0.0;
        for r in rs {
            let h = r.y1 - r.y0;
            let b = r.z1 - r.z0;
            let dy = (r.y0 + r.y1) / 2.0 - yc;
            let dz = (r.z0 + r.z1) / 2.0 - zc;
            i33 += b * h.powi(3) / 12.0 + r.area() * dy * dy;
            i22 += h * b.powi(3) / 12.0 + r.area() * dz * dz;
        }
        let ymin = rs.iter().map(|r| r.y0).fold(f64::INFINITY, f64::min);
        let ymax = rs.iter().map(|r| r.y1).fold(f64::NEG_INFINITY, f64::max);
        let zmin = rs.iter().map(|r| r.z0).fold(f64::INFINITY, f64::min);
        let zmax = rs.iter().map(|r| r.z1).fold(f64::NEG_INFINITY, f64::max);
        let cy = (ymax - yc).max(yc - ymin);
        let cz = (zmax - zc).max(zc - zmin);
        SectionProperties {
            area,
            torsion: 0.0,
            i33,
            i22,
            as2: 0.0,
            as3: 0.0,
            s33: i33 / cy,
            s22: i22 / cz,
            z33: plastic_modulus(rs, |r| (r.y0, r.y1, r.z1 - r.z0), area),
            z22: plastic_modulus(rs, |r| (r.z0, r.z1, r.y1 - r.y0), area),
        }
    }
}

/// Plastic section modulus about the equal-area axis. `span` maps a rectangle to
/// (lower, upper, breadth) measured perpendicular to the bending axis.
fn plastic_modulus(rs: &[Rect], span: impl Fn(&Rect) -> (f64, f64, f64), area: f64) -> f64 {
    let area_below = |a: f64| -> f64 {
        rs.iter()
            .map(|r| {
                let (lo, hi, b) = span(r);
                (a.clamp(lo, hi) - lo) * b
            })
            .sum()
    };
    let lo = rs.iter().map(|r| span(r).0).fold(f64::INFINITY, f64::min);
    let hi = rs.iter().map(|r| span(r).1).fold(f64::NEG_INFINITY, f64::max);
    let (mut a, mut b) = (lo, hi);
    for _ in 0..200 {
        let m = 0.5 * (a + b);
        if area_below(m) < area / 2.0 { a = m } else { b = m }
    }
    let axis = 0.5 * (a + b);
    rs.iter()
        .map(|r| {
            let (lo, hi, b) = span(r);
            let below = (axis.clamp(lo, hi) - lo) * b;
            let below_arm = axis - (lo + axis.clamp(lo, hi)) / 2.0;
            let above = (hi - axis.clamp(lo, hi)) * b;
            let above_arm = (axis.clamp(lo, hi) + hi) / 2.0 - axis;
            below * below_arm + above * above_arm
        })
        .sum()
}

/// Stiffness / mass / weight multipliers applied to a section's properties.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PropertyModifiers {
    pub area: f64,
    pub as2: f64,
    pub as3: f64,
    pub torsion: f64,
    pub i22: f64,
    pub i33: f64,
    pub mass: f64,
    pub weight: f64,
}

impl Default for PropertyModifiers {
    fn default() -> Self {
        Self { area: 1.0, as2: 1.0, as3: 1.0, torsion: 1.0, i22: 1.0, i33: 1.0, mass: 1.0, weight: 1.0 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameSection {
    pub name: String,
    pub material: MaterialId,
    pub shape: SectionShape,
    #[serde(default)]
    pub modifiers: PropertyModifiers,
}

impl Named for FrameSection {
    fn name(&self) -> &str {
        &self.name
    }
}

impl FrameSection {
    pub fn new(name: impl Into<String>, material: MaterialId, shape: SectionShape) -> Self {
        Self { name: name.into(), material, shape, modifiers: PropertyModifiers::default() }
    }

    pub fn properties(&self) -> SectionProperties {
        self.shape.properties()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * b.abs().max(1e-30)
    }

    #[test]
    fn rectangle() {
        let p = SectionShape::Rectangle { depth: 0.5, width: 0.3 }.properties();
        assert!(close(p.area, 0.15, 1e-12));
        assert!(close(p.i33, 0.3 * 0.5f64.powi(3) / 12.0, 1e-12));
        assert!(close(p.i22, 0.5 * 0.3f64.powi(3) / 12.0, 1e-12));
        assert!(close(p.z33, 0.3 * 0.25 / 4.0, 1e-9));
        assert!(close(p.s33, 0.3 * 0.25 / 6.0, 1e-12));
    }

    #[test]
    fn i_section() {
        let (d, b, tf, tw) = (0.3, 0.15, 0.0107, 0.0071);
        let p = SectionShape::ISection { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw }
            .properties();
        let i33 = (b * d.powi(3) - (b - tw) * (d - 2.0 * tf).powi(3)) / 12.0;
        let i22 = (2.0 * tf * b.powi(3) + (d - 2.0 * tf) * tw.powi(3)) / 12.0;
        let z33 = b * tf * (d - tf) + tw * (d - 2.0 * tf).powi(2) / 4.0;
        assert!(close(p.i33, i33, 1e-12));
        assert!(close(p.i22, i22, 1e-12));
        assert!(close(p.z33, z33, 1e-9));
    }

    fn profile_shapes() -> Vec<SectionShape> {
        vec![
            SectionShape::Rectangle { depth: 0.5, width: 0.3 },
            SectionShape::Tube { depth: 0.2, width: 0.1, flange_thickness: 0.01, web_thickness: 0.008 },
            SectionShape::ISection { depth: 0.3, flange_width: 0.15, flange_thickness: 0.0107, web_thickness: 0.0071 },
            SectionShape::Channel { depth: 0.2, flange_width: 0.075, flange_thickness: 0.0115, web_thickness: 0.0085 },
            SectionShape::Tee { depth: 0.15, flange_width: 0.15, flange_thickness: 0.014, web_thickness: 0.01 },
            SectionShape::Angle { depth: 0.1, width: 0.075, flange_thickness: 0.008, web_thickness: 0.01 },
            SectionShape::DoubleAngle { depth: 0.1, width: 0.075, flange_thickness: 0.008, web_thickness: 0.009, separation: 0.01 },
            SectionShape::Circle { diameter: 0.4 },
            SectionShape::Pipe { diameter: 0.2191, thickness: 0.0082 },
        ]
    }

    #[test]
    fn profile_area_and_centroid_match_properties() {
        for shape in profile_shapes() {
            let prof = shape.profile();
            let (d, b) = shape.outline();
            let size = d.max(b);
            assert!(SectionProfile::loop_area(&prof.loops[0]) > 0.0, "{shape:?}: outer loop not CCW");
            let holes = if matches!(shape, SectionShape::DoubleAngle { .. }) { &prof.loops[2..] } else { &prof.loops[1..] };
            for hole in holes {
                assert!(SectionProfile::loop_area(hole) < 0.0, "{shape:?}: hole not CW");
            }
            let area = prof.area();
            let n = PROFILE_SEGMENTS as f64;
            let polygon_factor = n / 2.0 * (2.0 * PI / n).sin();
            match shape {
                SectionShape::Circle { diameter } => {
                    let poly = polygon_factor * (diameter / 2.0).powi(2);
                    assert!(close(area, poly, 1e-12), "{shape:?}: {area} vs {poly}");
                    assert!(close(area, shape.properties().area, 0.02));
                    assert!(prof.smooth);
                }
                SectionShape::Pipe { diameter, thickness } => {
                    let poly = polygon_factor * ((diameter / 2.0).powi(2) - (diameter / 2.0 - thickness).powi(2));
                    assert!(close(area, poly, 1e-12), "{shape:?}: {area} vs {poly}");
                    assert!(prof.smooth);
                }
                _ => {
                    assert!(close(area, shape.properties().area, 1e-9), "{shape:?}: {area}");
                    assert!(!prof.smooth);
                }
            }
            let c = prof.centroid();
            assert!(c[0].abs() <= 1e-9 * size && c[1].abs() <= 1e-9 * size, "{shape:?}: centroid {c:?}");
            let (lo, hi) = prof.bounds();
            assert!(close(hi[0] - lo[0], d, 1e-9) && close(hi[1] - lo[1], b, 1e-9), "{shape:?}: bounds");
        }
    }

    #[test]
    fn profile_second_moments_match_properties() {
        // Polygon second moments about the centroid confirm the plate layout and
        // orientation (y along local 2, z along local 3).
        for shape in profile_shapes().into_iter().take(7) {
            let prof = shape.profile();
            let (mut iyy, mut izz) = (0.0, 0.0);
            for l in &prof.loops {
                for i in 0..l.len() {
                    let (p, q) = (l[i], l[(i + 1) % l.len()]);
                    let c = p[0] * q[1] - q[0] * p[1];
                    iyy += (p[0] * p[0] + p[0] * q[0] + q[0] * q[0]) * c / 12.0;
                    izz += (p[1] * p[1] + p[1] * q[1] + q[1] * q[1]) * c / 12.0;
                }
            }
            let props = shape.properties();
            // ∫y² dA is bending about axis 3 (I33); ∫z² dA about axis 2 (I22).
            assert!(close(iyy, props.i33, 1e-9), "{shape:?}: {iyy} vs {}", props.i33);
            assert!(close(izz, props.i22, 1e-9), "{shape:?}: {izz} vs {}", props.i22);
        }
    }

    #[test]
    fn general_profile_is_equivalent_rectangle() {
        let props = SectionShape::Rectangle { depth: 0.6, width: 0.25 }.properties();
        let prof = SectionShape::General(props).profile();
        assert!(!prof.smooth);
        let (lo, hi) = prof.bounds();
        assert!(close(hi[0] - lo[0], 0.6, 1e-12));
        assert!(close(hi[1] - lo[1], 0.25, 1e-12));
        assert!(close(prof.area(), props.area, 1e-12));
    }

    #[test]
    fn double_angle_is_two_angles() {
        // 2L 100x75x8 (long legs back to back, 10 mm gap): each angle has a
        // 100 mm back leg (t = 8) and a 75 mm outstanding leg (t = 8).
        // A = 2·(0.1·0.008 + 0.067·0.008) = 2·0.001336 = 0.002672 m².
        let (d, b, t, s) = (0.1, 0.075, 0.008, 0.01);
        let pair = SectionShape::DoubleAngle { depth: d, width: b, flange_thickness: t, web_thickness: t, separation: s };
        let single = SectionShape::Angle { depth: d, width: b, flange_thickness: t, web_thickness: t };
        let (p2, p1) = (pair.properties(), single.properties());
        assert!(close(p2.area, 0.002672, 1e-12));
        // Same I33 per angle (the axis is parallel to the outstanding legs).
        assert!(close(p2.i33, 2.0 * p1.i33, 1e-9));
        // I22 by the parallel-axis theorem: each angle's centroid sits
        // s/2 + z̄ from the axis of symmetry, z̄ measured from the back of the leg.
        let zbar = (d * t * t / 2.0 + (b - t) * t * (t + (b - t) / 2.0)) / p1.area;
        let i22 = 2.0 * (p1.i22 + p1.area * (s / 2.0 + zbar).powi(2));
        assert!(close(p2.i22, i22, 1e-9), "{} vs {i22}", p2.i22);
        assert!(close(p2.torsion, 2.0 * p1.torsion, 1e-12));
        assert_eq!(pair.outline(), (d, 2.0 * b + s));
    }

    #[test]
    fn tube_matches_difference_of_rectangles() {
        let p = SectionShape::Tube { depth: 0.2, width: 0.1, flange_thickness: 0.01, web_thickness: 0.01 }
            .properties();
        let i33 = (0.1 * 0.2f64.powi(3) - 0.08 * 0.18f64.powi(3)) / 12.0;
        assert!(close(p.i33, i33, 1e-12));
    }
}
