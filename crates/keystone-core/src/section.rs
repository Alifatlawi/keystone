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
            Self::General(_) => "General",
        }
    }

    /// Overall (depth, width) for drawing; general sections use an equivalent square.
    pub fn outline(&self) -> (f64, f64) {
        match *self {
            Self::Rectangle { depth, width } => (depth, width),
            Self::Circle { diameter } | Self::Pipe { diameter, .. } => (diameter, diameter),
            Self::Tube { depth, width, .. } | Self::Angle { depth, width, .. } => (depth, width),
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
            Self::Circle { .. } | Self::Pipe { .. } | Self::General(_) => Vec::new(),
        }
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

    #[test]
    fn tube_matches_difference_of_rectangles() {
        let p = SectionShape::Tube { depth: 0.2, width: 0.1, flange_thickness: 0.01, web_thickness: 0.01 }
            .properties();
        let i33 = (0.1 * 0.2f64.powi(3) - 0.08 * 0.18f64.powi(3)) / 12.0;
        assert!(close(p.i33, i33, 1e-12));
    }
}
