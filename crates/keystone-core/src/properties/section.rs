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
    /// Rectangular hollow section. `corner_radius` is the outside corner
    /// radius (0 = square corners, the default, also for files written before
    /// it existed); the inside radius follows from it ([`tube_inner_radius`]).
    Tube {
        depth: f64,
        width: f64,
        flange_thickness: f64,
        web_thickness: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        corner_radius: f64,
    },
    /// Doubly symmetric I/H/W section. `root_radius` is the radius of the
    /// four web-to-flange fillets of a rolled section (0 = plates only, the
    /// default, also for files written before it existed; see
    /// [`SectionShape::fillets`]).
    ISection {
        depth: f64,
        flange_width: f64,
        flange_thickness: f64,
        web_thickness: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        root_radius: f64,
    },
    /// Channel, web along local 2 at the −3 side, flanges towards +3;
    /// `root_radius` as for [`SectionShape::ISection`] (two fillets).
    Channel {
        depth: f64,
        flange_width: f64,
        flange_thickness: f64,
        web_thickness: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        root_radius: f64,
    },
    /// Tee, flange at the +2 end; `root_radius` of the two stem fillets.
    Tee {
        depth: f64,
        flange_width: f64,
        flange_thickness: f64,
        web_thickness: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        root_radius: f64,
    },
    /// Single angle: vertical leg `depth` (thickness `web_thickness`), horizontal
    /// leg `width` (thickness `flange_thickness`). Properties use geometric axes.
    /// `root_radius`: the fillet between the legs (toe radii are not modelled).
    Angle {
        depth: f64,
        width: f64,
        flange_thickness: f64,
        web_thickness: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        root_radius: f64,
    },
    /// Two equal angles back to back, symmetric about local axis 2: the
    /// back-to-back legs (`depth`, thickness `web_thickness`) run along local 2
    /// with `separation` between them (gusset or spacer); the outstanding legs
    /// (`width` each, thickness `flange_thickness`) lie at the +2 end, like the
    /// flange of a tee. Properties are for the pair acting together.
    DoubleAngle {
        depth: f64,
        width: f64,
        flange_thickness: f64,
        web_thickness: f64,
        separation: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        root_radius: f64,
    },
    /// Welded I with unequal flanges (mono-symmetric about local 2): the top
    /// flange at the +2 end, the bottom one at the −2 end, the web centred on
    /// the wider flange. Plates only (no fillets).
    AsymmetricI {
        depth: f64,
        top_flange_width: f64,
        top_flange_thickness: f64,
        bottom_flange_width: f64,
        bottom_flange_thickness: f64,
        web_thickness: f64,
    },
    /// Two equal channels back to back (webs facing each other, `separation`
    /// apart), symmetric about local 2 and 3; properties for the pair acting
    /// together.
    DoubleChannel {
        depth: f64,
        flange_width: f64,
        flange_thickness: f64,
        web_thickness: f64,
        separation: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        root_radius: f64,
    },
    General(SectionProperties),
    /// Built in the Section Designer: polygons and placed standard shapes,
    /// openings, several materials, reinforcing bars (see
    /// [`super::designer`]); its properties are computed when it is applied
    /// and stored with it.
    Designed(Box<super::designer::DesignedSection>),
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
            Self::AsymmetricI { .. } => "Asymmetric I",
            Self::DoubleChannel { .. } => "Double channel",
            Self::General(_) => "General",
            Self::Designed(_) => "Section Designer",
        }
    }

    /// Overall (depth, width) for drawing; general sections use an equivalent square.
    pub fn outline(&self) -> (f64, f64) {
        match *self {
            Self::Rectangle { depth, width } => (depth, width),
            Self::Circle { diameter } | Self::Pipe { diameter, .. } => (diameter, diameter),
            Self::Tube { depth, width, .. } | Self::Angle { depth, width, .. } => (depth, width),
            Self::DoubleAngle { depth, width, separation, .. } => (depth, 2.0 * width + separation),
            Self::DoubleChannel { depth, flange_width, separation, .. } => (depth, 2.0 * flange_width + separation),
            Self::AsymmetricI { depth, top_flange_width, bottom_flange_width, .. } => {
                (depth, top_flange_width.max(bottom_flange_width))
            }
            Self::ISection { depth, flange_width, .. }
            | Self::Channel { depth, flange_width, .. }
            | Self::Tee { depth, flange_width, .. } => (depth, flange_width),
            Self::General(p) => {
                let s = p.area.max(0.0).sqrt();
                (s, s)
            }
            Self::Designed(ref d) => {
                let (lo, hi) = d.bounds();
                (hi[0] - lo[0], hi[1] - lo[1])
            }
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let pos = |v: f64, what: &str| {
            if v > 0.0 && v.is_finite() { Ok(()) } else { Err(format!("{what} must be positive")) }
        };
        let non_negative = |v: f64, what: &str| {
            if v >= 0.0 && v.is_finite() { Ok(()) } else { Err(format!("{what} must be zero or positive")) }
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
            Self::Tube { depth, width, flange_thickness: tf, web_thickness: tw, corner_radius: ro } => {
                pos(depth, "depth")?;
                pos(width, "width")?;
                pos(tf, "flange thickness")?;
                pos(tw, "web thickness")?;
                if 2.0 * tf >= depth || 2.0 * tw >= width {
                    return Err("wall thicknesses too large for the outer dimensions".into());
                }
                if !(ro >= 0.0 && ro.is_finite()) {
                    return Err("corner radius must be zero or positive".into());
                }
                let ri = tube_inner_radius(ro, tf, tw);
                if 2.0 * ro > depth.min(width) || 2.0 * ri > (depth - 2.0 * tf).min(width - 2.0 * tw) {
                    return Err("corner radius too large for the outer dimensions".into());
                }
                Ok(())
            }
            Self::ISection { depth, flange_width, flange_thickness: tf, web_thickness: tw, root_radius: r }
            | Self::Channel { depth, flange_width, flange_thickness: tf, web_thickness: tw, root_radius: r }
            | Self::DoubleChannel { depth, flange_width, flange_thickness: tf, web_thickness: tw, root_radius: r, .. } => {
                pos(depth, "depth")?;
                pos(flange_width, "flange width")?;
                pos(tf, "flange thickness")?;
                pos(tw, "web thickness")?;
                if 2.0 * tf >= depth || tw > flange_width {
                    return Err("plate thicknesses too large for the outer dimensions".into());
                }
                if let Self::DoubleChannel { separation, .. } = *self {
                    non_negative(separation, "separation")?;
                }
                non_negative(r, "root radius")?;
                // Room for the fillets between the flanges and beside the web.
                let beside = if matches!(self, Self::ISection { .. }) { (flange_width - tw) / 2.0 } else { flange_width - tw };
                if 2.0 * r > depth - 2.0 * tf || r > beside {
                    return Err("root radius too large for the plates".into());
                }
                Ok(())
            }
            Self::Tee { depth, flange_width, flange_thickness: tf, web_thickness: tw, root_radius: r } => {
                pos(depth, "depth")?;
                pos(flange_width, "flange width")?;
                pos(tf, "flange thickness")?;
                pos(tw, "web thickness")?;
                if tf >= depth || tw > flange_width {
                    return Err("plate thicknesses too large for the outer dimensions".into());
                }
                non_negative(r, "root radius")?;
                if r > depth - tf || r > (flange_width - tw) / 2.0 {
                    return Err("root radius too large for the plates".into());
                }
                Ok(())
            }
            Self::Angle { depth, width, flange_thickness: tf, web_thickness: tw, root_radius: r }
            | Self::DoubleAngle { depth, width, flange_thickness: tf, web_thickness: tw, root_radius: r, .. } => {
                pos(depth, "depth")?;
                pos(width, "width")?;
                pos(tf, "flange thickness")?;
                pos(tw, "web thickness")?;
                if tf >= depth || tw >= width {
                    return Err("leg thicknesses too large for the leg lengths".into());
                }
                if let Self::DoubleAngle { separation, .. } = *self {
                    non_negative(separation, "separation")?;
                }
                non_negative(r, "root radius")?;
                if r > depth - tf || r > width - tw {
                    return Err("root radius too large for the legs".into());
                }
                Ok(())
            }
            Self::AsymmetricI {
                depth,
                top_flange_width: bt,
                top_flange_thickness: tt,
                bottom_flange_width: bb,
                bottom_flange_thickness: tb,
                web_thickness: tw,
            } => {
                pos(depth, "depth")?;
                pos(bt, "top flange width")?;
                pos(tt, "top flange thickness")?;
                pos(bb, "bottom flange width")?;
                pos(tb, "bottom flange thickness")?;
                pos(tw, "web thickness")?;
                if tt + tb >= depth || tw > bt.min(bb) {
                    return Err("plate thicknesses too large for the outer dimensions".into());
                }
                Ok(())
            }
            Self::General(p) => {
                pos(p.area, "area")?;
                pos(p.i33, "I33")?;
                pos(p.i22, "I22")?;
                pos(p.torsion, "torsional constant")
            }
            Self::Designed(ref d) => d.validate(),
        }
    }

    /// Root fillet radius of a rolled shape (0 for the other shapes).
    pub fn root_radius(&self) -> f64 {
        match *self {
            Self::ISection { root_radius, .. }
            | Self::Channel { root_radius, .. }
            | Self::Tee { root_radius, .. }
            | Self::Angle { root_radius, .. }
            | Self::DoubleAngle { root_radius, .. }
            | Self::DoubleChannel { root_radius, .. } => root_radius,
            _ => 0.0,
        }
    }

    /// The root radius field of a rolled shape, for editing.
    pub fn root_radius_mut(&mut self) -> Option<&mut f64> {
        match self {
            Self::ISection { root_radius, .. }
            | Self::Channel { root_radius, .. }
            | Self::Tee { root_radius, .. }
            | Self::Angle { root_radius, .. }
            | Self::DoubleAngle { root_radius, .. }
            | Self::DoubleChannel { root_radius, .. } => Some(root_radius),
            _ => None,
        }
    }

    /// Product of inertia I23 = ∫ y·z dA about the centroid in the local
    /// 2–3 axes: non-zero only for a Section Designer section whose
    /// principal axes are not the local axes (the frame element then bends
    /// about its principal axes). The parametric angle keeps its geometric
    /// axes (0 here), as before Section Designer sections existed.
    pub fn product_of_inertia(&self) -> f64 {
        match self {
            Self::Designed(d) => d.computed.i23,
            _ => 0.0,
        }
    }

    /// The area that gives the mass per length with the section material's
    /// density: the area, except for a designed section with parts of other
    /// densities (Σ ρ_part/ρ·A_part).
    pub fn mass_area(&self) -> f64 {
        match self {
            Self::Designed(d) => d.computed.mass_area,
            _ => self.properties().area,
        }
    }

    /// As [`SectionShape::mass_area`] with the unit weights (self weight).
    pub fn weight_area(&self) -> f64 {
        match self {
            Self::Designed(d) => d.computed.weight_area,
            _ => self.properties().area,
        }
    }

    /// The shape design codes see: a Section Designer section that is just
    /// one standard shape (no rotation, mirror, openings, bars or other
    /// materials) counts as that shape; every other shape is itself.
    pub fn design_shape(&self) -> std::borrow::Cow<'_, SectionShape> {
        match self {
            Self::Designed(d) => match d.as_standard_shape() {
                Some(s) => std::borrow::Cow::Owned(s),
                None => std::borrow::Cow::Borrowed(self),
            },
            _ => std::borrow::Cow::Borrowed(self),
        }
    }

    /// Geometric properties computed from the dimensions.
    ///
    /// Rolled shapes with a root radius include their fillets in A, I, S
    /// and Z exactly ([`Fillet`]: each is an r × r square less a quarter
    /// disc), and in J by the closed forms for fillet junctions (see
    /// [`fillet_torsion`]). With a root radius of 0 the properties are the
    /// plate formulas, bit for bit as before the radius existed.
    pub fn properties(&self) -> SectionProperties {
        match *self {
            Self::General(p) => p,
            Self::Designed(ref d) => d.section_properties(),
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
            Self::Tube { depth, width, flange_thickness, web_thickness, corner_radius } if corner_radius > 0.0 => {
                rounded_tube_properties(depth, width, flange_thickness, web_thickness, corner_radius)
            }
            _ => {
                let rects = self.rectangles();
                let fillets = self.fillets();
                let mut p = if fillets.is_empty() {
                    RectSet(&rects).properties()
                } else {
                    PartSet { rects: &rects, fillets: &fillets }.properties()
                };
                match *self {
                    Self::Rectangle { depth, width } => {
                        let (long, short) = if depth >= width { (depth, width) } else { (width, depth) };
                        let r = short / long;
                        p.torsion =
                            long * short.powi(3) * (1.0 / 3.0 - 0.21 * r * (1.0 - r.powi(4) / 12.0));
                        p.as2 = 5.0 / 6.0 * p.area;
                        p.as3 = 5.0 / 6.0 * p.area;
                    }
                    Self::Tube { depth: d, width: b, flange_thickness: tf, web_thickness: tw, .. } => {
                        // Square corners (rounded ones are handled above).
                        // Bredt's formula on the wall centreline.
                        let bm = b - tw;
                        let dm = d - tf;
                        p.torsion = 2.0 * tf * tw * bm * bm * dm * dm / (bm * tw + dm * tf);
                        p.as2 = 2.0 * d * tw;
                        p.as3 = 2.0 * b * tf;
                    }
                    // Shear areas are those of the plates (fillets ignored);
                    // J uses the fillet junction formulas when r > 0.
                    Self::ISection { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, root_radius: r }
                    | Self::Channel { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, root_radius: r } => {
                        p.torsion = if r > 0.0 {
                            let kind = if matches!(self, Self::ISection { .. }) { Junctions::I } else { Junctions::Channel };
                            fillet_torsion(kind, d, b, tf, tw, r)
                        } else {
                            (2.0 * b * tf.powi(3) + (d - tf) * tw.powi(3)) / 3.0
                        };
                        p.as2 = d * tw;
                        p.as3 = 5.0 / 3.0 * b * tf;
                    }
                    Self::DoubleChannel { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, root_radius: r, .. } => {
                        p.torsion = 2.0
                            * if r > 0.0 {
                                fillet_torsion(Junctions::Channel, d, b, tf, tw, r)
                            } else {
                                (2.0 * b * tf.powi(3) + (d - tf) * tw.powi(3)) / 3.0
                            };
                        p.as2 = 2.0 * d * tw;
                        p.as3 = 10.0 / 3.0 * b * tf;
                    }
                    Self::AsymmetricI {
                        depth: d,
                        top_flange_width: bt,
                        top_flange_thickness: tt,
                        bottom_flange_width: bb,
                        bottom_flange_thickness: tb,
                        web_thickness: tw,
                    } => {
                        // As the I section: web length between flange centre lines.
                        p.torsion = (bt * tt.powi(3) + bb * tb.powi(3) + (d - (tt + tb) / 2.0) * tw.powi(3)) / 3.0;
                        p.as2 = d * tw;
                        p.as3 = 5.0 / 6.0 * (bt * tt + bb * tb);
                    }
                    Self::Tee { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, root_radius: r } => {
                        p.torsion = if r > 0.0 {
                            fillet_torsion(Junctions::Tee, d, b, tf, tw, r)
                        } else {
                            (b * tf.powi(3) + (d - tf / 2.0) * tw.powi(3)) / 3.0
                        };
                        p.as2 = d * tw;
                        p.as3 = 5.0 / 6.0 * b * tf;
                    }
                    Self::Angle { depth: d, width: b, flange_thickness: tf, web_thickness: tw, root_radius: r } => {
                        p.torsion = if r > 0.0 {
                            fillet_torsion(Junctions::Angle, d, b, tf, tw, r)
                        } else {
                            ((d - tf / 2.0) * tw.powi(3) + (b - tw / 2.0) * tf.powi(3)) / 3.0
                        };
                        p.as2 = d * tw;
                        p.as3 = b * tf;
                    }
                    Self::DoubleAngle { depth: d, width: b, flange_thickness: tf, web_thickness: tw, root_radius: r, .. } => {
                        p.torsion = if r > 0.0 {
                            2.0 * fillet_torsion(Junctions::Angle, d, b, tf, tw, r)
                        } else {
                            2.0 * ((d - tf / 2.0) * tw.powi(3) + (b - tw / 2.0) * tf.powi(3)) / 3.0
                        };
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
            // Square corners only: rounded tubes use `rounded_tube_properties`.
            Self::Tube { depth: d, width: b, flange_thickness: tf, web_thickness: tw, .. } => vec![
                Rect::new(0.0, tf, 0.0, b),
                Rect::new(d - tf, d, 0.0, b),
                Rect::new(tf, d - tf, 0.0, tw),
                Rect::new(tf, d - tf, b - tw, b),
            ],
            Self::ISection { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, .. } => {
                let z0 = (b - tw) / 2.0;
                vec![
                    Rect::new(0.0, tf, 0.0, b),
                    Rect::new(d - tf, d, 0.0, b),
                    Rect::new(tf, d - tf, z0, z0 + tw),
                ]
            }
            Self::AsymmetricI {
                depth: d,
                top_flange_width: bt,
                top_flange_thickness: tt,
                bottom_flange_width: bb,
                bottom_flange_thickness: tb,
                web_thickness: tw,
            } => {
                let w = bt.max(bb);
                let (zt, zb, zw) = ((w - bt) / 2.0, (w - bb) / 2.0, (w - tw) / 2.0);
                vec![Rect::new(0.0, tb, zb, zb + bb), Rect::new(d - tt, d, zt, zt + bt), Rect::new(tb, d - tt, zw, zw + tw)]
            }
            Self::Channel { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, .. } => vec![
                Rect::new(0.0, tf, 0.0, b),
                Rect::new(d - tf, d, 0.0, b),
                Rect::new(tf, d - tf, 0.0, tw),
            ],
            Self::DoubleChannel { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, separation: s, .. } => {
                let r = b + s; // back of the right-hand channel's web
                vec![
                    Rect::new(0.0, tf, 0.0, b),
                    Rect::new(d - tf, d, 0.0, b),
                    Rect::new(tf, d - tf, b - tw, b),
                    Rect::new(0.0, tf, r, r + b),
                    Rect::new(d - tf, d, r, r + b),
                    Rect::new(tf, d - tf, r, r + tw),
                ]
            }
            Self::Tee { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, .. } => {
                let z0 = (b - tw) / 2.0;
                vec![Rect::new(d - tf, d, 0.0, b), Rect::new(0.0, d - tf, z0, z0 + tw)]
            }
            Self::Angle { depth: d, width: b, flange_thickness: tf, web_thickness: tw, .. } => {
                vec![Rect::new(0.0, d, 0.0, tw), Rect::new(0.0, tf, tw, b)]
            }
            Self::DoubleAngle { depth: d, width: b, flange_thickness: tf, web_thickness: tw, separation: s, .. } => {
                let r = b + s; // start of the right-hand angle's back leg
                vec![
                    Rect::new(0.0, d, b - tw, b),
                    Rect::new(d - tf, d, 0.0, b - tw),
                    Rect::new(0.0, d, r, r + tw),
                    Rect::new(d - tf, d, r + tw, r + b),
                ]
            }
            Self::Circle { .. } | Self::Pipe { .. } | Self::General(_) | Self::Designed(_) => Vec::new(),
        }
    }

    /// The root fillets of a rolled shape, laid out with [`Self::rectangles`]
    /// (none when the root radius is 0).
    fn fillets(&self) -> Vec<Fillet> {
        let r = self.root_radius();
        if r <= 0.0 {
            return Vec::new();
        }
        let f = |y, z, sy, sz| Fillet { y, z, sy, sz, r };
        match *self {
            Self::ISection { depth: d, flange_width: b, web_thickness: tw, flange_thickness: tf, .. } => {
                let (z0, z1) = ((b - tw) / 2.0, (b + tw) / 2.0);
                vec![f(tf, z0, 1.0, -1.0), f(tf, z1, 1.0, 1.0), f(d - tf, z0, -1.0, -1.0), f(d - tf, z1, -1.0, 1.0)]
            }
            Self::Channel { depth: d, flange_thickness: tf, web_thickness: tw, .. } => {
                vec![f(tf, tw, 1.0, 1.0), f(d - tf, tw, -1.0, 1.0)]
            }
            Self::DoubleChannel { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, separation: s, .. } => {
                let (zl, zr) = (b - tw, b + s + tw);
                vec![f(tf, zl, 1.0, -1.0), f(d - tf, zl, -1.0, -1.0), f(tf, zr, 1.0, 1.0), f(d - tf, zr, -1.0, 1.0)]
            }
            Self::Tee { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, .. } => {
                let (z0, z1) = ((b - tw) / 2.0, (b + tw) / 2.0);
                vec![f(d - tf, z0, -1.0, -1.0), f(d - tf, z1, -1.0, 1.0)]
            }
            Self::Angle { flange_thickness: tf, web_thickness: tw, .. } => vec![f(tf, tw, 1.0, 1.0)],
            Self::DoubleAngle { depth: d, width: b, flange_thickness: tf, web_thickness: tw, separation: s, .. } => {
                vec![f(d - tf, b - tw, -1.0, -1.0), f(d - tf, b + s + tw, -1.0, 1.0)]
            }
            _ => Vec::new(),
        }
    }
}

/// A root fillet: the material between two plates meeting at a right angle
/// at (`y`, `z`) and an arc of radius `r` tangent to both, i.e. an r × r
/// square less a quarter disc. The square lies on the side (`sy`, `sz`)
/// (each ±1) of the corner, its arc centred at (y + sy·r, z + sz·r).
///
/// Closed forms (corner at the origin, legs along the axes): area
/// A = (1 − π/4)·r²; centroid c = (10 − 3π)/(12 − 3π)·r ≈ 0.2234·r from the
/// corner along each leg; ∫u² dA about a leg = (1 − 5π/16)·r⁴. Across a leg,
/// at distance t from the corner, the fillet is w(t) = r − √(r² − (r − t)²)
/// wide, which gives the area and first moment up to a cut ([`Fillet::upto`])
/// for the plastic modulus.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fillet {
    y: f64,
    z: f64,
    sy: f64,
    sz: f64,
    r: f64,
}

impl Fillet {
    fn area(&self) -> f64 {
        (1.0 - PI / 4.0) * self.r * self.r
    }

    /// Distance of the centroid from the corner, along each leg.
    fn arm(&self) -> f64 {
        (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI) * self.r
    }

    /// Second moment about the fillet's own centroidal axis parallel to
    /// either leg (the fillet is symmetric about its diagonal).
    fn own_inertia(&self) -> f64 {
        (1.0 - 5.0 * PI / 16.0) * self.r.powi(4) - self.area() * self.arm().powi(2)
    }

    /// Area and first moment about the corner, ∫w dt and ∫t·w dt, of the
    /// part within `u` (0 ≤ u ≤ r) of the corner measured along one leg.
    fn upto(&self, u: f64) -> (f64, f64) {
        let r = self.r;
        let g = |s: f64| 0.5 * (s * (r * r - s * s).max(0.0).sqrt() + r * r * (s / r).clamp(-1.0, 1.0).asin());
        let h = |s: f64| -(r * r - s * s).max(0.0).powf(1.5) / 3.0;
        let dg = g(r) - g(r - u);
        let dh = h(r) - h(r - u);
        (r * u - dg, r * u * u / 2.0 - (r * dg - dh))
    }

    /// (corner coordinate, side) along local 2 (`axis` 0) or 3 (`axis` 1).
    fn along(&self, axis: usize) -> (f64, f64) {
        if axis == 0 { (self.y, self.sy) } else { (self.z, self.sz) }
    }

    fn centroid(&self, axis: usize) -> f64 {
        let (x0, s) = self.along(axis);
        x0 + s * self.arm()
    }

    /// Area of the fillet below the cut `a` along `axis`.
    fn area_below(&self, axis: usize, a: f64) -> f64 {
        let (x0, s) = self.along(axis);
        let (part, _) = self.upto((s * (a - x0)).clamp(0.0, self.r));
        if s > 0.0 { part } else { self.area() - part }
    }

    /// ∫|x − a| dA along `axis` (the fillet's share of the plastic modulus
    /// about the cut `a`).
    fn abs_moment(&self, axis: usize, a: f64) -> f64 {
        let (x0, s) = self.along(axis);
        let ta = s * (a - x0);
        let (f_c, m_c) = self.upto(ta.clamp(0.0, self.r));
        let (f_r, m_r) = self.upto(self.r);
        ta * f_c - m_c + (m_r - m_c) - ta * (f_r - f_c)
    }
}

/// Which plates meet at the fillets, for [`fillet_torsion`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Junctions {
    /// Two T junctions (web into the middle of each flange).
    I,
    /// One T junction.
    Tee,
    /// Two L junctions (web at the end of each flange).
    Channel,
    /// One L junction.
    Angle,
}

/// St. Venant torsion constant of a rolled shape with root fillets (radius
/// `r` > 0): the plates' J with end corrections, plus α·D⁴ per junction, D
/// being the diameter of the largest circle inscribed in the junction.
///
/// - T junctions (I, tee): El Darwish and Johnston (1965), the formula of
///   AISC Design Guide 9 (*Torsional Analysis of Structural Steel Members*)
///   for W shapes: J = 2·J1 + J2 + 2·α·D⁴ for an I, with
///   J1 = b·tf³·[1/3 − 0.21·(tf/b)·(1 − tf⁴/(12·b⁴))] per flange,
///   J2 = (d − 2·tf)·tw³/3,
///   α = −0.042 + 0.2204·tw/tf + 0.1355·r/tf − 0.0865·r·tw/tf² − 0.0725·tw²/tf²,
///   D = [(tf + r)² + tw·(r + tw/4)] / (2·r + tf).
///   A tee has one flange and one junction, and its stem (c = d − tf long)
///   one free end: J2 = c·tw³·[1/3 − 0.105·(tw/c)·(1 − tw⁴/(192·c⁴))].
/// - L junctions (angle, channel): Roark's *Formulas for Stress and Strain*
///   (L section): α = (t/t1)·(0.07 + 0.076·r/t1) with t ≤ t1 the two
///   thicknesses, D = 2·[(tf + tw + 3·r) − √(2·(2·r + tf)·(2·r + tw))]; the
///   angle's longer leg counts in full with two free ends (0.21), the other
///   from the corner with one (0.105); a channel's flanges count in full
///   with one free end each and its web between them.
///
/// Measured against the AISC Shapes Database v16.0 with r = kdes − tf
/// (`data/sections/README.md`): W shapes within 1.2 % (plates only: −19 %),
/// WT within 1.3 %, HP within 18 % (mean +3 %).
fn fillet_torsion(kind: Junctions, d: f64, b: f64, tf: f64, tw: f64, r: f64) -> f64 {
    let two_free =
        |len: f64, t: f64| len * t.powi(3) * (1.0 / 3.0 - 0.21 * (t / len) * (1.0 - t.powi(4) / (12.0 * len.powi(4))));
    let one_free =
        |len: f64, t: f64| len * t.powi(3) * (1.0 / 3.0 - 0.105 * (t / len) * (1.0 - t.powi(4) / (192.0 * len.powi(4))));
    let t_alpha = -0.042 + 0.2204 * tw / tf + 0.1355 * r / tf - 0.0865 * r * tw / (tf * tf) - 0.0725 * (tw / tf).powi(2);
    let t_d = ((tf + r).powi(2) + tw * (r + tw / 4.0)) / (2.0 * r + tf);
    let (t, t1) = (tf.min(tw), tf.max(tw));
    let l_alpha = t / t1 * (0.07 + 0.076 * r / t1);
    let l_d = 2.0 * ((tf + tw + 3.0 * r) - (2.0 * (2.0 * r + tf) * (2.0 * r + tw)).sqrt());
    match kind {
        Junctions::I => 2.0 * two_free(b, tf) + (d - 2.0 * tf) * tw.powi(3) / 3.0 + 2.0 * t_alpha * t_d.powi(4),
        Junctions::Tee => two_free(b, tf) + one_free(d - tf, tw) + t_alpha * t_d.powi(4),
        Junctions::Channel => 2.0 * one_free(b, tf) + (d - 2.0 * tf) * tw.powi(3) / 3.0 + 2.0 * l_alpha * l_d.powi(4),
        Junctions::Angle => {
            // d: vertical leg (thickness tw), b: horizontal leg (thickness tf).
            let ((la, ta), (lc, tc)) = if d >= b { ((d, tw), (b - tw, tf)) } else { ((b, tf), (d - tf, tw)) };
            two_free(la, ta) + one_free(lc, tc) + l_alpha * l_d.powi(4)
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

/// Rectangle with its corners rounded to radius `r`, counter-clockwise, each
/// quarter arc split into `quarter` segments; the plain rectangle when `r` is 0.
fn rounded_rect_loop(y0: f64, y1: f64, z0: f64, z1: f64, r: f64, quarter: usize) -> Vec<[f64; 2]> {
    if r <= 0.0 {
        return rect_loop(y0, y1, z0, z1);
    }
    // Arc centres in counter-clockwise order with the angle at which each
    // quarter starts (point = centre + r·(cos θ, sin θ), θ from +y towards +z).
    let corners = [
        ([y1 - r, z0 + r], -0.5 * PI),
        ([y1 - r, z1 - r], 0.0),
        ([y0 + r, z1 - r], 0.5 * PI),
        ([y0 + r, z0 + r], PI),
    ];
    let mut points: Vec<[f64; 2]> = Vec::with_capacity(4 * (quarter + 1));
    for (c, start) in corners {
        for k in 0..=quarter {
            let (s, cs) = (start + 0.5 * PI * k as f64 / quarter as f64).sin_cos();
            points.push([c[0] + r * cs, c[1] + r * s]);
        }
    }
    // A radius of half a side makes neighbouring arcs meet: drop the repeats.
    let same = |a: &[f64; 2], b: &[f64; 2]| (a[0] - b[0]).abs() <= 1e-12 * r && (a[1] - b[1]).abs() <= 1e-12 * r;
    points.dedup_by(|a, b| same(a, b));
    if points.len() > 1 && same(&points[0], &points[points.len() - 1]) {
        points.pop();
    }
    points
}

/// Replaces the right-angle corners `corners` (indices into `points`) by
/// fillet arcs of radius `r` tangent to both edges, each split into a
/// quarter of `segments` chords (a re-entrant corner gets a concave arc, the
/// root fillet of a rolled shape). The loop is returned unchanged when `r`
/// is 0.
fn round_corners(points: Vec<[f64; 2]>, corners: &[usize], r: f64, segments: usize) -> Vec<[f64; 2]> {
    if r <= 0.0 || corners.is_empty() {
        return points;
    }
    let quarter = (segments / 4).max(1);
    let n = points.len();
    let unit = |from: [f64; 2], to: [f64; 2]| {
        let (dy, dz) = (to[0] - from[0], to[1] - from[1]);
        let l = dy.hypot(dz);
        [dy / l, dz / l]
    };
    let mut out = Vec::with_capacity(n + corners.len() * quarter);
    for (i, &p) in points.iter().enumerate() {
        if !corners.contains(&i) {
            out.push(p);
            continue;
        }
        let ua = unit(p, points[(i + n - 1) % n]);
        let ub = unit(p, points[(i + 1) % n]);
        let c = [p[0] + r * (ua[0] + ub[0]), p[1] + r * (ua[1] + ub[1])];
        // From the tangent point on the incoming edge to the one on the outgoing edge.
        for k in 0..=quarter {
            let (s, cs) = (0.5 * PI * k as f64 / quarter as f64).sin_cos();
            out.push([c[0] - r * (ub[0] * cs + ua[0] * s), c[1] - r * (ub[1] * cs + ua[1] * s)]);
        }
    }
    out
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// Inside corner radius of a rectangular hollow section with outside radius
/// `ro`: `ro − (tf + tw)/2`, not below 0. With equal walls (`t`) the two arcs
/// are concentric (`ri = ro − t`, as rolled and cold-formed tubes are made);
/// with unequal walls the thickness round the corner goes from `tf` to `tw`
/// and is their mean at 45°.
pub fn tube_inner_radius(ro: f64, tf: f64, tw: f64) -> f64 {
    (ro - 0.5 * (tf + tw)).max(0.0)
}

/// Area, second moment ∫y² dA about the centre and plastic modulus
/// 2·∫_{y>0} y dA of an `h` × `b` rectangle (h along y) whose corners are
/// rounded to radius `r`, all exact. Each corner removes an r × r square and
/// adds back a quarter disc centred at yc = h/2 − r; with
/// ∫u dA = r³/3 and ∫u² dA = πr⁴/16 over a quarter disc (u from its centre):
///
/// - A = b·h − (4 − π)·r²
/// - I = b·h³/12 − 4·[r·((h/2)³ − yc³)/3 − (yc²·πr²/4 + 2·yc·r³/3 + πr⁴/16)]
/// - Z = b·h²/4 − 4·[r·((h/2)² − yc²)/2 − (yc·πr²/4 + r³/3)]
fn rounded_rect(h: f64, b: f64, r: f64) -> (f64, f64, f64) {
    let half = h / 2.0;
    let yc = half - r;
    let quarter_disc = PI * r * r / 4.0;
    let area = b * h - (4.0 - PI) * r * r;
    let i = b * h.powi(3) / 12.0
        - 4.0
            * (r * (half.powi(3) - yc.powi(3)) / 3.0
                - (yc * yc * quarter_disc + 2.0 * yc * r.powi(3) / 3.0 + PI * r.powi(4) / 16.0));
    let z = b * h * h / 4.0 - 4.0 * (r * (half * half - yc * yc) / 2.0 - (yc * quarter_disc + r.powi(3) / 3.0));
    (area, i, z)
}

/// Properties of a rectangular hollow section with rounded corners: the
/// rounded outer rectangle (`d` × `b`, radius `ro`) less the rounded inner one
/// (`d − 2tf` × `b − 2tw`, radius [`tube_inner_radius`]). Both are centred, so
/// A, I and Z are differences of [`rounded_rect`] values (Z is taken about
/// the axis of symmetry, which is the plastic neutral axis); S = I / (half
/// depth), the extreme fibre being on a flat wall.
///
/// J from Bredt's thin-walled formula J = 4·Am² / ∮ds/t on the wall mid-line:
/// a rounded rectangle (b − tw) × (d − tf) with radius rm = (ro + ri)/2, so
/// Am = (b − tw)(d − tf) − (4 − π)·rm² and ∮ds/t = 2(b − tw − 2rm)/tf +
/// 2(d − tf − 2rm)/tw + 2π·rm/t̄ (t̄ = (tf + tw)/2 round the corners). This is
/// how the AISC Manual computes the HSS torsional constant with its corner
/// radius of 2·t (AISC Shapes Database v16.0: all 525 rectangular HSS within
/// 0.5 %; A, I, S, Z within 1 %; `data/sections/README.md`).
///
/// Shear areas: those of the square-cornered tube (2·d·tw along 2, 2·b·tf
/// along 3) scaled by the ratio of the areas, i.e. reduced in proportion to
/// the material the rounding removes.
fn rounded_tube_properties(d: f64, b: f64, tf: f64, tw: f64, ro: f64) -> SectionProperties {
    let ri = tube_inner_radius(ro, tf, tw);
    let (di, bi) = (d - 2.0 * tf, b - 2.0 * tw);
    let (a_out, i33_out, z33_out) = rounded_rect(d, b, ro);
    let (a_in, i33_in, z33_in) = rounded_rect(di, bi, ri);
    let (_, i22_out, z22_out) = rounded_rect(b, d, ro);
    let (_, i22_in, z22_in) = rounded_rect(bi, di, ri);
    let area = a_out - a_in;
    let (i33, i22) = (i33_out - i33_in, i22_out - i22_in);

    let rm = 0.5 * (ro + ri);
    let (bm, dm) = (b - tw, d - tf);
    let am = bm * dm - (4.0 - PI) * rm * rm;
    let ds_over_t =
        2.0 * (bm - 2.0 * rm).max(0.0) / tf + 2.0 * (dm - 2.0 * rm).max(0.0) / tw + 2.0 * PI * rm / (0.5 * (tf + tw));

    let square_area = 2.0 * b * tf + 2.0 * di * tw;
    let shear_scale = area / square_area;
    SectionProperties {
        area,
        torsion: 4.0 * am * am / ds_over_t,
        i33,
        i22,
        as2: 2.0 * d * tw * shear_scale,
        as3: 2.0 * b * tf * shear_scale,
        s33: i33 / (d / 2.0),
        s22: i22 / (b / 2.0),
        z33: z33_out - z33_in,
        z22: z22_out - z22_in,
    }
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
        let mut profile = self.raw_profile(segments);
        // A designed section is centred on its elastic (transformed) centroid.
        let c = match self {
            Self::Designed(d) if d.computed.area > 0.0 => d.computed.centroid,
            _ => profile.centroid(),
        };
        for p in profile.loops.iter_mut().flatten() {
            p[0] -= c[0];
            p[1] -= c[1];
        }
        profile
    }

    /// Shear centre `[y, z]` (local 2, 3) measured from the centroid: the
    /// centroid for doubly symmetric shapes and general sections; thin-walled
    /// formulas on the plate centre lines for the others (channel:
    /// e = 3b'²t_f / (6b't_f + h't_w) behind the web; tee, angle and double
    /// angle: where the plate centre lines meet).
    pub fn shear_centre(&self) -> [f64; 2] {
        let raw = match *self {
            Self::Channel { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, .. } => {
                let (bp, hp) = (b - tw / 2.0, d - tf);
                let e = 3.0 * bp * bp * tf / (6.0 * bp * tf + hp * tw);
                [d / 2.0, tw / 2.0 - e]
            }
            // Mono-symmetric I: on the web, h0·It/(It + Ib) above the bottom
            // flange's centre line (It, Ib: each flange about the web axis).
            Self::AsymmetricI {
                depth: d,
                top_flange_width: bt,
                top_flange_thickness: tt,
                bottom_flange_width: bb,
                bottom_flange_thickness: tb,
                ..
            } => {
                let (it, ib) = (tt * bt.powi(3), tb * bb.powi(3));
                let h0 = d - (tt + tb) / 2.0;
                [tb / 2.0 + h0 * it / (it + ib), bt.max(bb) / 2.0]
            }
            Self::Tee { depth: d, flange_width: b, flange_thickness: tf, .. } => [d - tf / 2.0, b / 2.0],
            Self::Angle { flange_thickness: tf, web_thickness: tw, .. } => [tf / 2.0, tw / 2.0],
            Self::DoubleAngle { depth: d, width: b, flange_thickness: tf, separation: s, .. } => [d - tf / 2.0, b + s / 2.0],
            Self::Designed(ref d) => return d.computed.shear_centre,
            _ => return [0.0, 0.0],
        };
        let c = self.raw_profile(PROFILE_SEGMENTS).centroid();
        [raw[0] - c[0], raw[1] - c[1]]
    }

    /// The vector (local 2, 3) from cardinal point `cp` to the centroid: where
    /// the centroid sits when `cp` lies on the joint line. Box points use the
    /// bounds of the drawn outline ([`SectionShape::profile`]).
    pub fn centroid_from_cardinal(&self, cp: crate::model::CardinalPoint) -> [f64; 2] {
        use crate::model::CardinalPoint;
        match cp {
            CardinalPoint::Centroid => [0.0, 0.0],
            CardinalPoint::ShearCenter => {
                let s = self.shear_centre();
                [-s[0], -s[1]]
            }
            _ => {
                let (row, col) = cp.box_position().unwrap_or((0, 0));
                let (lo, hi) = self.profile().bounds();
                let at = |k: i8, i: usize| match k {
                    -1 => lo[i],
                    1 => hi[i],
                    _ => 0.5 * (lo[i] + hi[i]),
                };
                [-at(row, 0), -at(col, 1)]
            }
        }
    }

    /// The outline in the coordinates the shape is laid out in (not centred).
    fn raw_profile(&self, segments: usize) -> SectionProfile {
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
            Self::Designed(ref d) => (d.loops(n), false),
            Self::Rectangle { depth: d, width: b } => (vec![rect_loop(0.0, d, 0.0, b)], false),
            Self::Tube { depth: d, width: b, flange_thickness: tf, web_thickness: tw, corner_radius: ro } => {
                // Each corner arc gets a quarter of the segments of a circle.
                let quarter = (n / 4).max(1);
                let ri = tube_inner_radius(ro, tf, tw);
                let outer = rounded_rect_loop(0.0, d, 0.0, b, ro, quarter);
                let inner = rounded_rect_loop(tf, d - tf, tw, b - tw, ri, quarter);
                (vec![outer, oriented(inner, false)], false)
            }
            // Rolled shapes: the re-entrant corners listed after each outline
            // become fillet arcs when the root radius is positive.
            Self::ISection { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, root_radius: r } => {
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
                (vec![round_corners(outline, &[2, 3, 8, 9], r, n)], false)
            }
            Self::AsymmetricI {
                depth: d,
                top_flange_width: bt,
                top_flange_thickness: tt,
                bottom_flange_width: bb,
                bottom_flange_thickness: tb,
                web_thickness: tw,
            } => {
                let w = bt.max(bb);
                let (zt0, zt1, zb0, zb1) = ((w - bt) / 2.0, (w + bt) / 2.0, (w - bb) / 2.0, (w + bb) / 2.0);
                let (z0, z1) = ((w - tw) / 2.0, (w + tw) / 2.0);
                let outline = vec![
                    [0.0, zb0],
                    [tb, zb0],
                    [tb, z0],
                    [d - tt, z0],
                    [d - tt, zt0],
                    [d, zt0],
                    [d, zt1],
                    [d - tt, zt1],
                    [d - tt, z1],
                    [tb, z1],
                    [tb, zb1],
                    [0.0, zb1],
                ];
                (vec![outline], false)
            }
            Self::Channel { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, root_radius: r } => {
                let outline = vec![[0.0, 0.0], [d, 0.0], [d, b], [d - tf, b], [d - tf, tw], [tf, tw], [tf, b], [0.0, b]];
                (vec![round_corners(outline, &[4, 5], r, n)], false)
            }
            Self::DoubleChannel { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, separation: s, root_radius: r } => {
                // Two outlines (both counter-clockwise), mirrored about the gap.
                let left = vec![
                    [0.0, 0.0],
                    [0.0, b],
                    [d, b],
                    [d, 0.0],
                    [d - tf, 0.0],
                    [d - tf, b - tw],
                    [tf, b - tw],
                    [tf, 0.0],
                ];
                let left = oriented(round_corners(left, &[5, 6], r, n), true);
                let w = 2.0 * b + s;
                let right: Vec<[f64; 2]> = left.iter().rev().map(|p| [p[0], w - p[1]]).collect();
                (vec![left, oriented(right, true)], false)
            }
            Self::Tee { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, root_radius: r } => {
                let (z0, z1) = ((b - tw) / 2.0, (b + tw) / 2.0);
                let outline =
                    vec![[0.0, z0], [d - tf, z0], [d - tf, 0.0], [d, 0.0], [d, b], [d - tf, b], [d - tf, z1], [0.0, z1]];
                (vec![round_corners(outline, &[1, 6], r, n)], false)
            }
            Self::Angle { depth: d, width: b, flange_thickness: tf, web_thickness: tw, root_radius: r } => {
                let outline = vec![[0.0, 0.0], [d, 0.0], [d, tw], [tf, tw], [tf, b], [0.0, b]];
                (vec![round_corners(outline, &[3], r, n)], false)
            }
            Self::DoubleAngle { depth: d, width: b, flange_thickness: tf, web_thickness: tw, separation: s, root_radius: r } => {
                // Two separate outlines (both counter-clockwise), mirrored about
                // the centre of the gap.
                let left = vec![[0.0, b - tw], [0.0, b], [d, b], [d, 0.0], [d - tf, 0.0], [d - tf, b - tw]];
                let left = round_corners(left, &[5], r, n);
                let w = 2.0 * b + s;
                let right: Vec<[f64; 2]> = left.iter().rev().map(|p| [p[0], w - p[1]]).collect();
                (vec![oriented(left, true), oriented(right, true)], false)
            }
        };
        let mut profile = SectionProfile { loops, smooth };
        if let Some(outer) = profile.loops.first_mut() {
            *outer = oriented(std::mem::take(outer), true);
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

/// Rectangles and root fillets ([`RectSet`] with fillets; shapes without
/// fillets keep using [`RectSet`] so their properties stay bit-identical).
struct PartSet<'a> {
    rects: &'a [Rect],
    fillets: &'a [Fillet],
}

impl PartSet<'_> {
    fn properties(&self) -> SectionProperties {
        let (rs, fs) = (self.rects, self.fillets);
        let area: f64 = rs.iter().map(Rect::area).sum::<f64>() + fs.iter().map(Fillet::area).sum::<f64>();
        let first = |axis: usize| {
            rs.iter()
                .map(|r| r.area() * if axis == 0 { (r.y0 + r.y1) / 2.0 } else { (r.z0 + r.z1) / 2.0 })
                .sum::<f64>()
                + fs.iter().map(|f| f.area() * f.centroid(axis)).sum::<f64>()
        };
        let (yc, zc) = (first(0) / area, first(1) / area);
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
        for f in fs {
            i33 += f.own_inertia() + f.area() * (f.centroid(0) - yc).powi(2);
            i22 += f.own_inertia() + f.area() * (f.centroid(1) - zc).powi(2);
        }
        // Fillets lie inside the plates' bounding box.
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
            z33: self.plastic_modulus(0, area),
            z22: self.plastic_modulus(1, area),
        }
    }

    /// Plastic modulus about the equal-area axis perpendicular to `axis`
    /// (0: along local 2, bending about 3).
    fn plastic_modulus(&self, axis: usize, area: f64) -> f64 {
        let span = |r: &Rect| if axis == 0 { (r.y0, r.y1, r.z1 - r.z0) } else { (r.z0, r.z1, r.y1 - r.y0) };
        let area_below = |a: f64| -> f64 {
            self.rects
                .iter()
                .map(|r| {
                    let (lo, hi, b) = span(r);
                    (a.clamp(lo, hi) - lo) * b
                })
                .sum::<f64>()
                + self.fillets.iter().map(|f| f.area_below(axis, a)).sum::<f64>()
        };
        let lo = self.rects.iter().map(|r| span(r).0).fold(f64::INFINITY, f64::min);
        let hi = self.rects.iter().map(|r| span(r).1).fold(f64::NEG_INFINITY, f64::max);
        let (mut a, mut b) = (lo, hi);
        for _ in 0..200 {
            let m = 0.5 * (a + b);
            if area_below(m) < area / 2.0 { a = m } else { b = m }
        }
        let axis_at = 0.5 * (a + b);
        self.rects
            .iter()
            .map(|r| {
                let (lo, hi, b) = span(r);
                let c = axis_at.clamp(lo, hi);
                (c - lo) * b * (axis_at - (lo + c) / 2.0) + (hi - c) * b * ((c + hi) / 2.0 - axis_at)
            })
            .sum::<f64>()
            + self.fillets.iter().map(|f| f.abs_moment(axis, axis_at)).sum::<f64>()
    }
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
        Self::ONE
    }
}

impl PropertyModifiers {
    pub const ONE: Self = Self { area: 1.0, as2: 1.0, as3: 1.0, torsion: 1.0, i22: 1.0, i33: 1.0, mass: 1.0, weight: 1.0 };
    pub const LABELS: [&'static str; 8] = ["A", "As2", "As3", "J", "I22", "I33", "Mass", "Weight"];

    pub fn to_array(&self) -> [f64; 8] {
        [self.area, self.as2, self.as3, self.torsion, self.i22, self.i33, self.mass, self.weight]
    }

    pub fn from_array(v: [f64; 8]) -> Self {
        Self { area: v[0], as2: v[1], as3: v[2], torsion: v[3], i22: v[4], i33: v[5], mass: v[6], weight: v[7] }
    }

    /// Component-wise product (section modifiers times assigned ones).
    pub fn times(&self, other: &Self) -> Self {
        let (a, b) = (self.to_array(), other.to_array());
        Self::from_array(std::array::from_fn(|k| a[k] * b[k]))
    }

    pub fn is_one(&self) -> bool {
        *self == Self::ONE
    }

    /// Every factor finite and not negative.
    pub fn validate(&self) -> Result<(), String> {
        for (v, l) in self.to_array().iter().zip(Self::LABELS) {
            if !(v.is_finite() && *v >= 0.0) {
                return Err(format!("modifier {l} must be zero or positive"));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameSection {
    pub name: String,
    pub material: MaterialId,
    /// The shape (of a tapered section: the shape at joint i).
    pub shape: SectionShape,
    #[serde(default)]
    pub modifiers: PropertyModifiers,
    /// Non-prismatic (tapered) section: how the shape changes from `shape`
    /// at joint i along the member. Left out of files when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taper: Option<super::taper::Taper>,
}

impl Named for FrameSection {
    fn name(&self) -> &str {
        &self.name
    }
}

impl FrameSection {
    pub fn new(name: impl Into<String>, material: MaterialId, shape: SectionShape) -> Self {
        Self { name: name.into(), material, shape, modifiers: PropertyModifiers::default(), taper: None }
    }

    /// A tapered section starting with `shape` at joint i.
    pub fn tapered(name: impl Into<String>, material: MaterialId, shape: SectionShape, taper: super::taper::Taper) -> Self {
        Self { taper: Some(taper), ..Self::new(name, material, shape) }
    }

    /// The properties of `shape` (of a tapered section: at joint i; see
    /// [`FrameSection::properties_at`]).
    pub fn properties(&self) -> SectionProperties {
        self.shape.properties()
    }

    pub fn is_tapered(&self) -> bool {
        self.taper.is_some()
    }

    /// The taper laid out along a member of length `length` (`None` for a
    /// prismatic section).
    pub fn layout(&self, length: f64) -> Option<super::taper::TaperLayout> {
        self.taper.as_ref().map(|t| t.layout(&self.shape, length))
    }

    /// Properties at distance `x` from joint i of a member of length `length`.
    pub fn properties_at(&self, length: f64, x: f64) -> SectionProperties {
        match self.layout(length) {
            Some(l) => l.properties_at(x),
            None => self.properties(),
        }
    }

    /// The shape at joint j.
    pub fn end_shape(&self) -> &SectionShape {
        self.taper.as_ref().map_or(&self.shape, |t| t.end_shape(&self.shape))
    }

    /// Every shape the section uses (its own and the taper's segment ends
    /// and steps).
    pub fn shapes(&self) -> Vec<&SectionShape> {
        let mut out = vec![&self.shape];
        if let Some(t) = &self.taper {
            for s in &t.segments {
                out.extend(s.start.as_ref());
                out.push(&s.end);
            }
        }
        out
    }

    /// The shape and the taper.
    pub fn validate(&self) -> Result<(), String> {
        self.shape.validate()?;
        if let Some(t) = &self.taper {
            t.validate(&self.shape)?;
        }
        Ok(())
    }

    /// ∫ A dx along a member of length `length`.
    pub fn area_integral(&self, length: f64) -> f64 {
        match self.layout(length) {
            Some(l) => l.area_integral(),
            None => self.properties().area * length,
        }
    }
}

/// Where a frame section is used (Frame sections window: "used by N
/// members", the statistics RFEM shows on its Statistics tab).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SectionUsage {
    /// Frames assigned the section.
    pub members: usize,
    /// Their total length, m.
    pub length: f64,
    /// Nominal mass: section area × material mass density × length, kg
    /// (no property modifiers; what a steel schedule lists).
    pub mass: f64,
}

impl crate::model::Model {
    /// Frames using section `id`, their total length and nominal mass.
    pub fn section_usage(&self, id: crate::ids::SectionId) -> SectionUsage {
        let Some(section) = self.sections.get(id) else { return SectionUsage::default() };
        let density = self.materials.get(section.material).map_or(0.0, |m| m.unit_mass);
        let area = section.shape.mass_area();
        let mut usage = SectionUsage::default();
        let mut volume = 0.0;
        for (fid, f) in self.frames.iter() {
            if f.section == id {
                usage.members += 1;
                let l = self.frame_length(fid);
                usage.length += l;
                if section.is_tapered() {
                    volume += section.area_integral(l);
                }
            }
        }
        usage.mass = if section.is_tapered() { volume * density } else { area * density * usage.length };
        usage
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_usage_counts_members_length_and_mass() {
        use crate::Model;
        let mut m = Model::new("usage");
        let mat = m.materials.insert(crate::Material::concrete("C30", 30e6));
        let rho = m.materials[mat].unit_mass;
        let a = m.sections.insert(FrameSection::new("A", mat, SectionShape::Rectangle { depth: 0.4, width: 0.2 }));
        let b = m.sections.insert(FrameSection::new("B", mat, SectionShape::Circle { diameter: 0.3 }));
        m.add_frame_between([0.0, 0.0, 0.0], [3.0, 0.0, 0.0], a);
        m.add_frame_between([3.0, 0.0, 0.0], [3.0, 4.0, 0.0], a);
        m.add_frame_between([0.0, 0.0, 0.0], [0.0, 0.0, 2.5], b);
        let u = m.section_usage(a);
        assert_eq!(u.members, 2);
        assert!(close(u.length, 7.0, 1e-12));
        assert!(close(u.mass, 0.08 * rho * 7.0, 1e-12), "{}", u.mass);
        assert_eq!(m.section_usage(b).members, 1);
        // An unused section and a deleted one.
        let c = m.sections.insert(FrameSection::new("C", mat, SectionShape::Circle { diameter: 0.3 }));
        assert_eq!(m.section_usage(c), SectionUsage::default());
        m.delete_section(c);
        assert_eq!(m.section_usage(c), SectionUsage::default());
    }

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
        let p = SectionShape::ISection { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, root_radius: 0.0 }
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
            SectionShape::Tube { depth: 0.2, width: 0.1, flange_thickness: 0.01, web_thickness: 0.008, corner_radius: 0.0 },
            SectionShape::ISection { depth: 0.3, flange_width: 0.15, flange_thickness: 0.0107, web_thickness: 0.0071, root_radius: 0.0 },
            SectionShape::Channel { depth: 0.2, flange_width: 0.075, flange_thickness: 0.0115, web_thickness: 0.0085, root_radius: 0.0 },
            SectionShape::Tee { depth: 0.15, flange_width: 0.15, flange_thickness: 0.014, web_thickness: 0.01, root_radius: 0.0 },
            SectionShape::Angle { depth: 0.1, width: 0.075, flange_thickness: 0.008, web_thickness: 0.01, root_radius: 0.0 },
            SectionShape::DoubleAngle { depth: 0.1, width: 0.075, flange_thickness: 0.008, web_thickness: 0.009, separation: 0.01, root_radius: 0.0 },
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
        let pair = SectionShape::DoubleAngle { depth: d, width: b, flange_thickness: t, web_thickness: t, separation: s, root_radius: 0.0 };
        let single = SectionShape::Angle { depth: d, width: b, flange_thickness: t, web_thickness: t, root_radius: 0.0 };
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

    fn tube(d: f64, b: f64, tf: f64, tw: f64, r: f64) -> SectionShape {
        SectionShape::Tube { depth: d, width: b, flange_thickness: tf, web_thickness: tw, corner_radius: r }
    }

    #[test]
    fn tube_matches_difference_of_rectangles() {
        let p = tube(0.2, 0.1, 0.01, 0.01, 0.0).properties();
        let i33 = (0.1 * 0.2f64.powi(3) - 0.08 * 0.18f64.powi(3)) / 12.0;
        assert!(close(p.i33, i33, 1e-12));
    }

    /// Square-cornered tube properties as they were computed before the corner
    /// radius existed (four rectangles, Bredt on the centreline).
    fn square_tube_reference(d: f64, b: f64, tf: f64, tw: f64) -> SectionProperties {
        let rects = [
            Rect::new(0.0, tf, 0.0, b),
            Rect::new(d - tf, d, 0.0, b),
            Rect::new(tf, d - tf, 0.0, tw),
            Rect::new(tf, d - tf, b - tw, b),
        ];
        let mut p = RectSet(&rects).properties();
        let (bm, dm) = (b - tw, d - tf);
        p.torsion = 2.0 * tf * tw * bm * bm * dm * dm / (bm * tw + dm * tf);
        p.as2 = 2.0 * d * tw;
        p.as3 = 2.0 * b * tf;
        p
    }

    #[test]
    fn square_tube_is_unchanged_bit_for_bit() {
        for (d, b, tf, tw) in [(0.2, 0.1, 0.01, 0.008), (0.3, 0.3, 0.0125, 0.0125), (0.1016, 0.0508, 0.0044, 0.0044)] {
            let p = tube(d, b, tf, tw, 0.0).properties();
            assert_eq!(p, square_tube_reference(d, b, tf, tw));
            let prof = tube(d, b, tf, tw, 0.0).profile();
            assert_eq!(prof.loops.iter().map(Vec::len).collect::<Vec<_>>(), vec![4, 4]);
        }
    }

    #[test]
    fn rounded_rectangle_closed_forms() {
        // r = 0: the rectangle.
        let (a, i, z) = rounded_rect(0.3, 0.2, 0.0);
        assert!(close(a, 0.06, 1e-14) && close(i, 0.2 * 0.027 / 12.0, 1e-14) && close(z, 0.2 * 0.09 / 4.0, 1e-14));
        // r = h/2 = b/2: the circle (diameter 0.2).
        let (a, i, z) = rounded_rect(0.2, 0.2, 0.1);
        assert!(close(a, PI * 0.01, 1e-12));
        assert!(close(i, PI * 0.2f64.powi(4) / 64.0, 1e-12));
        assert!(close(z, 0.2f64.powi(3) / 6.0, 1e-12));
        // Stadium h = 0.2 (round ends at ±y), b = 0.5, r = 0.1: a 0.3 × 0.2
        // rectangle between two half discs. ∫y² over the rectangle is
        // 0.3·0.2³/12; the two half discs make a whole disc: π·0.2⁴/64.
        let (a, i, z) = rounded_rect(0.2, 0.5, 0.1);
        assert!(close(a, 0.06 + PI * 0.01, 1e-12));
        assert!(close(i, 0.3 * 0.008 / 12.0 + PI * 0.0016 / 64.0, 1e-12));
        assert!(close(z, 0.3 * 0.04 / 4.0 + 0.008 / 6.0, 1e-12));
        // Same stadium bent the other way: the half discs (centroid 4r/3π
        // from their diameter) sit 0.15 from the axis.
        let (_, i, z) = rounded_rect(0.5, 0.2, 0.1);
        let half = PI * 0.01 / 2.0;
        let ybar = 4.0 * 0.1 / (3.0 * PI);
        let i_half = (PI / 8.0 - 8.0 / (9.0 * PI)) * 1e-4 + half * (0.15 + ybar).powi(2);
        assert!(close(i, 0.2 * 0.027 / 12.0 + 2.0 * i_half, 1e-12), "{i}");
        assert!(close(z, 0.2 * 0.09 / 4.0 + 2.0 * half * (0.15 + ybar), 1e-12), "{z}");
    }

    #[test]
    fn rounded_tube_hand_calculation() {
        // 200 × 100 × 8 tube with outside radius 2t = 16 mm (inside 8 mm).
        // A = (0.2·0.1 − (4 − π)·0.016²) − (0.184·0.084 − (4 − π)·0.008²)
        //   = (0.02 − 2.19770e-4) − (0.015456 − 5.49425e-5) = 0.0043792 m²
        let p = tube(0.2, 0.1, 0.008, 0.008, 0.016).properties();
        let k = 4.0 - PI;
        let area = (0.02 - k * 0.016f64.powi(2)) - (0.184 * 0.084 - k * 0.008f64.powi(2));
        assert!(close(p.area, area, 1e-12));
        assert!(close(p.area, 0.004_379_17, 1e-5), "{}", p.area);
        // Bredt on the mid-line: 0.192 × 0.092, rm = 12 mm, t = 8 mm.
        // Am = 0.017664 − (4 − π)·1.44e-4 = 0.017540 3; p = 2(0.192 + 0.092) − 2(4 − π)·0.012
        let am = 0.192 * 0.092 - k * 0.012f64.powi(2);
        let perimeter = 2.0 * (0.192 + 0.092) - 2.0 * k * 0.012;
        assert!(close(p.torsion, 4.0 * am * am * 0.008 / perimeter, 1e-12));
        // The rounding takes material away: every property is below the
        // square-cornered value, S = I/(d/2) and the profile matches.
        let sq = tube(0.2, 0.1, 0.008, 0.008, 0.0).properties();
        for (r, s) in [(p.area, sq.area), (p.i33, sq.i33), (p.i22, sq.i22), (p.z33, sq.z33), (p.z22, sq.z22), (p.as2, sq.as2)] {
            assert!(r < s && r > 0.9 * s, "{r} vs {s}");
        }
        assert!(close(p.s33, p.i33 / 0.1, 1e-14) && close(p.s22, p.i22 / 0.05, 1e-14));
        assert!(close(p.as2 / sq.as2, p.area / sq.area, 1e-12));
        // A small radius tends to the square-cornered values.
        let tiny = tube(0.2, 0.1, 0.008, 0.008, 1e-7).properties();
        for (r, s) in [(tiny.area, sq.area), (tiny.i33, sq.i33), (tiny.z22, sq.z22), (tiny.torsion, sq.torsion)] {
            assert!(close(r, s, 1e-5), "{r} vs {s}");
        }
    }

    #[test]
    fn rounded_tube_matches_aisc_hss() {
        // AISC Shapes Database v16.0, HSS6X4X3/8 (tdes = 0.349 in, outside
        // corner radius 2·tdes): A = 6.18 in², Ix = 28.3, Iy = 14.9 in⁴,
        // Sx = 9.43, Sy = 7.47, Zx = 11.9, Zy = 8.94 in³, J = 32.8 in⁴. In inches.
        let t = 0.349;
        let p = tube(6.0, 4.0, t, t, 2.0 * t).properties();
        let pairs = [
            (p.area, 6.18),
            (p.i33, 28.3),
            (p.i22, 14.9),
            (p.s33, 9.43),
            (p.s22, 7.47),
            (p.z33, 11.9),
            (p.z22, 8.94),
            (p.torsion, 32.8),
        ];
        for (v, tab) in pairs {
            assert!(close(v, tab, 0.01), "{v} vs {tab}");
        }
    }

    #[test]
    fn rounded_tube_profile_matches_properties() {
        let shape = tube(0.2, 0.1, 0.01, 0.008, 0.02);
        let p = shape.properties();
        // A fine polygon converges on the exact values.
        let prof = shape.profile_with_segments(400);
        assert!(close(prof.area(), p.area, 1e-4), "{} vs {}", prof.area(), p.area);
        let (lo, hi) = prof.bounds();
        assert!(close(hi[0] - lo[0], 0.2, 1e-12) && close(hi[1] - lo[1], 0.1, 1e-12));
        let c = prof.centroid();
        assert!(c[0].abs() < 1e-12 && c[1].abs() < 1e-12);
        // Default drawing: 6 segments per corner, outer CCW, hole CW.
        let prof = shape.profile();
        assert_eq!(prof.loops[0].len(), 4 * (PROFILE_SEGMENTS / 4 + 1));
        assert!(SectionProfile::loop_area(&prof.loops[0]) > 0.0 && SectionProfile::loop_area(&prof.loops[1]) < 0.0);
        // Inscribed polygon: each quarter of n chords has area n/2·r²·sin(π/2n).
        let n = (PROFILE_SEGMENTS / 4) as f64;
        let poly = |h: f64, b: f64, r: f64| h * b - (4.0 - 2.0 * n * (PI / (2.0 * n)).sin()) * r * r;
        let ri = tube_inner_radius(0.02, 0.01, 0.008);
        let expected = poly(0.2, 0.1, 0.02) - poly(0.18, 0.084, ri);
        assert!(close(prof.area(), expected, 1e-12), "{} vs {expected}", prof.area());
        // A radius of half the width makes semicircular ends without repeated points.
        let ends = tube(0.2, 0.1, 0.01, 0.01, 0.05).profile();
        assert_eq!(ends.loops[0].len(), 4 * (PROFILE_SEGMENTS / 4 + 1) - 2);
    }

    #[test]
    fn corner_radius_validation_and_file_field() {
        assert!(tube(0.2, 0.1, 0.01, 0.01, 0.05).validate().is_ok());
        assert!(tube(0.2, 0.1, 0.01, 0.01, 0.051).validate().is_err());
        assert!(tube(0.2, 0.1, 0.01, 0.01, -0.001).validate().is_err());
        assert!(tube(0.2, 0.1, 0.01, 0.01, f64::NAN).validate().is_err());
        // Square corners write no field, and files without it read as square.
        let json = serde_json::to_string(&tube(0.2, 0.1, 0.01, 0.01, 0.0)).unwrap();
        assert!(!json.contains("corner_radius"), "{json}");
        let old = r#"{"Tube":{"depth":0.2,"width":0.1,"flange_thickness":0.01,"web_thickness":0.01}}"#;
        assert_eq!(serde_json::from_str::<SectionShape>(old).unwrap(), tube(0.2, 0.1, 0.01, 0.01, 0.0));
        let rounded = tube(0.2, 0.1, 0.01, 0.01, 0.02);
        let json = serde_json::to_string(&rounded).unwrap();
        assert!(json.contains("\"corner_radius\":0.02"), "{json}");
        assert_eq!(serde_json::from_str::<SectionShape>(&json).unwrap(), rounded);
    }

    // ---- Root fillets, asymmetric I, double channel ----

    fn i_shape(d: f64, b: f64, tf: f64, tw: f64, r: f64) -> SectionShape {
        SectionShape::ISection { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, root_radius: r }
    }

    /// The rolled shapes of `profile_shapes` with a root radius.
    fn filleted_shapes() -> Vec<SectionShape> {
        vec![
            i_shape(0.3, 0.15, 0.0107, 0.0071, 0.015),
            SectionShape::Channel { depth: 0.2, flange_width: 0.075, flange_thickness: 0.0115, web_thickness: 0.0085, root_radius: 0.011 },
            SectionShape::Tee { depth: 0.15, flange_width: 0.15, flange_thickness: 0.014, web_thickness: 0.01, root_radius: 0.012 },
            SectionShape::Angle { depth: 0.1, width: 0.075, flange_thickness: 0.008, web_thickness: 0.01, root_radius: 0.01 },
            SectionShape::DoubleAngle {
                depth: 0.1,
                width: 0.075,
                flange_thickness: 0.008,
                web_thickness: 0.009,
                separation: 0.01,
                root_radius: 0.01,
            },
            SectionShape::DoubleChannel {
                depth: 0.2,
                flange_width: 0.075,
                flange_thickness: 0.0115,
                web_thickness: 0.0085,
                separation: 0.012,
                root_radius: 0.011,
            },
        ]
    }

    /// Area, ∫y² dA and ∫z² dA about the centroid of a profile's loops.
    fn polygon_moments(prof: &SectionProfile) -> (f64, f64, f64) {
        let (mut a, mut iyy, mut izz) = (0.0, 0.0, 0.0);
        for l in &prof.loops {
            for i in 0..l.len() {
                let (p, q) = (l[i], l[(i + 1) % l.len()]);
                let c = p[0] * q[1] - q[0] * p[1];
                a += c / 2.0;
                iyy += (p[0] * p[0] + p[0] * q[0] + q[0] * q[0]) * c / 12.0;
                izz += (p[1] * p[1] + p[1] * q[1] + q[1] * q[1]) * c / 12.0;
            }
        }
        (a, iyy, izz)
    }

    /// Signed area and first moment ∫x dA (x = coordinate `k`) of the part of
    /// a loop with x below (`below`) or above the cut `a` (Sutherland–Hodgman).
    fn clipped(l: &[[f64; 2]], k: usize, a: f64, below: bool) -> (f64, f64) {
        let inside = |p: &[f64; 2]| if below { p[k] <= a } else { p[k] >= a };
        let mut out: Vec<[f64; 2]> = Vec::new();
        for i in 0..l.len() {
            let (p, q) = (l[i], l[(i + 1) % l.len()]);
            if inside(&p) {
                out.push(p);
            }
            if inside(&p) != inside(&q) {
                let t = (a - p[k]) / (q[k] - p[k]);
                out.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
            }
        }
        let (mut area, mut first) = (0.0, 0.0);
        for i in 0..out.len() {
            let (p, q) = (out[i], out[(i + 1) % out.len()]);
            let c = p[0] * q[1] - q[0] * p[1];
            area += c / 2.0;
            first += (p[k] + q[k]) * c / 6.0;
        }
        (area, first)
    }

    /// Plastic modulus of a polygon about the equal-area axis across coordinate `k`.
    fn polygon_plastic_modulus(prof: &SectionProfile, k: usize) -> f64 {
        let below = |a: f64| prof.loops.iter().map(|l| clipped(l, k, a, true)).fold((0.0, 0.0), |s, x| (s.0 + x.0, s.1 + x.1));
        let above = |a: f64| prof.loops.iter().map(|l| clipped(l, k, a, false)).fold((0.0, 0.0), |s, x| (s.0 + x.0, s.1 + x.1));
        let total = prof.area();
        let (lo, hi) = prof.bounds();
        let (mut a, mut b) = (lo[k], hi[k]);
        for _ in 0..100 {
            let m = 0.5 * (a + b);
            if below(m).0 < total / 2.0 { a = m } else { b = m }
        }
        let cut = 0.5 * (a + b);
        let (ab, mb) = below(cut);
        let (aa, ma) = above(cut);
        (cut * ab - mb) + (ma - cut * aa)
    }

    #[test]
    fn fillet_closed_forms() {
        let f = Fillet { y: 0.0, z: 0.0, sy: 1.0, sz: 1.0, r: 0.02 };
        let r: f64 = 0.02;
        assert!(close(f.area(), r * r * (4.0 - PI) / 4.0, 1e-14));
        assert!(close(f.arm(), 0.223_4 * r, 1e-3), "{}", f.arm() / r);
        // The whole fillet: area and first moment about the corner.
        let (a, m) = f.upto(r);
        assert!(close(a, f.area(), 1e-12) && close(m, f.area() * f.arm(), 1e-12), "{a} {m}");
        assert_eq!(f.upto(0.0), (0.0, 0.0));
        // ∫u² dA about a leg: (1 − 5π/16)·r⁴ = own + A·c².
        assert!(close(f.own_inertia() + f.area() * f.arm().powi(2), (1.0 - 5.0 * PI / 16.0) * r.powi(4), 1e-12));
        // A cut outside the fillet: ∫|x − a| dA = A·|x̄ − a|, on either side.
        for (side, cut) in [(1.0, -0.01), (1.0, 0.05), (-1.0, 0.01), (-1.0, -0.05)] {
            let g = Fillet { sy: side, ..f };
            let xbar = g.centroid(0);
            assert!(close(g.abs_moment(0, cut), g.area() * (xbar - cut).abs(), 1e-12), "{side} {cut}");
            let below = if cut > xbar { g.area() } else { 0.0 };
            assert!(close(g.area_below(0, cut), below, 1e-12) || (below == 0.0 && g.area_below(0, cut).abs() < 1e-18));
        }
        // A fine polygon of the fillet (square less quarter disc) agrees.
        let n = 2000;
        let mut poly = vec![[0.0, 0.0]];
        for k in 0..=n {
            let t = 0.5 * PI * k as f64 / n as f64;
            poly.push([r - r * t.sin(), r - r * t.cos()]);
        }
        let prof = SectionProfile { loops: vec![oriented(poly, true)], smooth: false };
        assert!(close(prof.area(), f.area(), 1e-6));
        let c = prof.centroid();
        assert!(close(c[0], f.arm(), 1e-5) && close(c[1], f.arm(), 1e-5), "{c:?}");
    }

    #[test]
    fn filleted_i_section_by_hand() {
        // IPE 300-like plates with r = 15 mm. Each fillet adds
        // Af = (1 − π/4)·r² at c = 0.2234·r from its corner.
        let (d, b, tf, tw, r) = (0.3, 0.15, 0.0107, 0.0071, 0.015);
        let plates = i_shape(d, b, tf, tw, 0.0).properties();
        let p = i_shape(d, b, tf, tw, r).properties();
        let f = Fillet { y: 0.0, z: 0.0, sy: 1.0, sz: 1.0, r };
        let (af, c, own) = (f.area(), f.arm(), f.own_inertia());
        // A = 5188.06 + 193.14 = 5381.20 mm².
        assert!(close(p.area, plates.area + 4.0 * af, 1e-12));
        assert!(close(p.area, 5381.2e-6, 1e-5), "{}", p.area);
        let ya = d / 2.0 - tf - c; // fillet centroid from the major axis
        let za = tw / 2.0 + c; // from the minor axis
        assert!(close(p.i33, plates.i33 + 4.0 * (own + af * ya * ya), 1e-12));
        assert!(close(p.i22, plates.i22 + 4.0 * (own + af * za * za), 1e-12));
        assert!(close(p.z33, plates.z33 + 4.0 * af * ya, 1e-9), "{} {}", p.z33, plates.z33 + 4.0 * af * ya);
        assert!(close(p.z22, plates.z22 + 4.0 * af * za, 1e-9));
        assert!(close(p.s33, p.i33 / (d / 2.0), 1e-12) && close(p.s22, p.i22 / (b / 2.0), 1e-12));
        // Shear areas stay those of the plates.
        assert_eq!((p.as2, p.as3), (plates.as2, plates.as3));
        // J by El Darwish and Johnston (AISC Design Guide 9), term by term.
        let j1 = b * tf.powi(3) * (1.0 / 3.0 - 0.21 * tf / b * (1.0 - tf.powi(4) / (12.0 * b.powi(4))));
        let j2 = (d - 2.0 * tf) * tw.powi(3) / 3.0;
        let alpha = -0.042 + 0.2204 * tw / tf + 0.1355 * r / tf - 0.0865 * r * tw / tf.powi(2) - 0.0725 * (tw / tf).powi(2);
        let dd = ((tf + r).powi(2) + tw * (r + tw / 4.0)) / (2.0 * r + tf);
        assert!(close(p.torsion, 2.0 * j1 + j2 + 2.0 * alpha * dd.powi(4), 1e-12));
        // IPE 300 is listed with It ≈ 20.1 cm⁴ by producers; plates only give 15.7.
        assert!(p.torsion > 1.25 * plates.torsion, "{} vs {}", p.torsion, plates.torsion);
    }

    #[test]
    fn filleted_shapes_match_a_fine_polygon() {
        for shape in filleted_shapes() {
            shape.validate().unwrap();
            let p = shape.properties();
            let prof = shape.profile_with_segments(4000);
            let (a, iyy, izz) = polygon_moments(&prof);
            assert!(close(a, p.area, 1e-6), "{shape:?}: A {a} vs {}", p.area);
            assert!(close(iyy, p.i33, 1e-6), "{shape:?}: I33 {iyy} vs {}", p.i33);
            assert!(close(izz, p.i22, 1e-6), "{shape:?}: I22 {izz} vs {}", p.i22);
            let z33 = polygon_plastic_modulus(&prof, 0);
            let z22 = polygon_plastic_modulus(&prof, 1);
            assert!(close(z33, p.z33, 1e-5), "{shape:?}: Z33 {z33} vs {}", p.z33);
            assert!(close(z22, p.z22, 1e-5), "{shape:?}: Z22 {z22} vs {}", p.z22);
            // Fillets add material: more than the plates alone.
            let mut plates = shape.clone();
            *plates.root_radius_mut().unwrap() = 0.0;
            let q = plates.properties();
            assert!(p.area > q.area && p.i33 > q.i33 && p.i22 > q.i22 && p.torsion > q.torsion, "{shape:?}");
            // Default drawing: outline bounds unchanged, outer loop CCW.
            let d = shape.profile();
            assert!(SectionProfile::loop_area(&d.loops[0]) > 0.0);
            let (lo, hi) = d.bounds();
            let (h, w) = shape.outline();
            assert!(close(hi[0] - lo[0], h, 1e-9) && close(hi[1] - lo[1], w, 1e-9));
        }
    }

    #[test]
    fn filleted_shapes_match_aisc_tabulated_values() {
        // AISC Shapes Database v16.0 (in, in², in³, in⁴), r = kdes − tf.
        // W18X50: d 18, bf 7.5, tf 0.57, tw 0.355, kdes 0.972.
        let p = i_shape(18.0, 7.5, 0.57, 0.355, 0.972 - 0.57).properties();
        for (v, tab, what) in [
            (p.area, 14.7, "A"),
            (p.i33, 800.0, "Ix"),
            (p.i22, 40.1, "Iy"),
            (p.torsion, 1.24, "J"),
            (p.s33, 88.9, "Sx"),
            (p.s22, 10.7, "Sy"),
            (p.z33, 101.0, "Zx"),
            (p.z22, 16.6, "Zy"),
        ] {
            assert!(close(v, tab, 0.01), "W18X50 {what}: {v} vs {tab}");
        }
        // Plates only: J is 4.4 % low (19 % on W40X149).
        let plates = i_shape(18.0, 7.5, 0.57, 0.355, 0.0).properties();
        assert!(plates.torsion / 1.24 - 1.0 < -0.04, "{}", plates.torsion);
        // W14X90: d 14, bf 14.5, tf 0.71, tw 0.44, kdes 1.31.
        let p = i_shape(14.0, 14.5, 0.71, 0.44, 1.31 - 0.71).properties();
        for (v, tab) in [(p.area, 26.5), (p.i33, 999.0), (p.i22, 362.0), (p.torsion, 4.06), (p.z33, 157.0), (p.z22, 75.6)] {
            assert!(close(v, tab, 0.01), "W14X90: {v} vs {tab}");
        }
        // WT9X25 (half a W18X50): A 7.34, Ix 53.5, Iy 20, J 0.619, Zx 13.8.
        let t = SectionShape::Tee { depth: 9.0, flange_width: 7.5, flange_thickness: 0.57, web_thickness: 0.355, root_radius: 0.402 };
        let p = t.properties();
        for (v, tab, what) in [(p.area, 7.34, "A"), (p.i33, 53.5, "Ix"), (p.i22, 20.0, "Iy"), (p.torsion, 0.619, "J"), (p.z33, 13.8, "Zx")] {
            assert!(close(v, tab, 0.015), "WT9X25 {what}: {v} vs {tab}");
        }
        // L4X4X1/2 with its root radius 3/8 (kdes − t): A 3.75, I 5.52, J 0.322.
        // The toe radii are not modelled, so A and I come out a little high.
        let l = SectionShape::Angle { depth: 4.0, width: 4.0, flange_thickness: 0.5, web_thickness: 0.5, root_radius: 0.375 };
        let p = l.properties();
        for (v, tab, tol) in [(p.area, 3.75, 0.02), (p.i33, 5.52, 0.03), (p.i22, 5.52, 0.03), (p.torsion, 0.322, 0.05)] {
            assert!(close(v, tab, tol), "L4X4X1/2: {v} vs {tab}");
        }
    }

    /// The plate formulas exactly as they were before the root radius existed.
    fn plates_reference(shape: &SectionShape) -> SectionProperties {
        let rects = shape.rectangles();
        let mut p = RectSet(&rects).properties();
        match *shape {
            SectionShape::ISection { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, .. }
            | SectionShape::Channel { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, .. } => {
                p.torsion = (2.0 * b * tf.powi(3) + (d - tf) * tw.powi(3)) / 3.0;
                p.as2 = d * tw;
                p.as3 = 5.0 / 3.0 * b * tf;
            }
            SectionShape::Tee { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, .. } => {
                p.torsion = (b * tf.powi(3) + (d - tf / 2.0) * tw.powi(3)) / 3.0;
                p.as2 = d * tw;
                p.as3 = 5.0 / 6.0 * b * tf;
            }
            SectionShape::Angle { depth: d, width: b, flange_thickness: tf, web_thickness: tw, .. } => {
                p.torsion = ((d - tf / 2.0) * tw.powi(3) + (b - tw / 2.0) * tf.powi(3)) / 3.0;
                p.as2 = d * tw;
                p.as3 = b * tf;
            }
            SectionShape::DoubleAngle { depth: d, width: b, flange_thickness: tf, web_thickness: tw, .. } => {
                p.torsion = 2.0 * ((d - tf / 2.0) * tw.powi(3) + (b - tw / 2.0) * tf.powi(3)) / 3.0;
                p.as2 = 2.0 * d * tw;
                p.as3 = 2.0 * b * tf;
            }
            _ => unreachable!(),
        }
        p
    }

    #[test]
    fn zero_root_radius_is_bit_identical() {
        for shape in profile_shapes().into_iter().skip(2).take(5) {
            assert_eq!(shape.root_radius(), 0.0);
            assert_eq!(shape.properties(), plates_reference(&shape), "{shape:?}");
            // The drawing keeps its plain outline (no arc points).
            let n: Vec<usize> = shape.profile().loops.iter().map(Vec::len).collect();
            assert!(n == vec![12] || n == vec![8] || n == vec![6] || n == vec![6, 6], "{shape:?}: {n:?}");
        }
        // Files: r = 0 is not written, files without it read as r = 0, and a
        // radius round-trips.
        let plain = i_shape(0.3, 0.15, 0.0107, 0.0071, 0.0);
        let json = serde_json::to_string(&plain).unwrap();
        assert!(!json.contains("root_radius"), "{json}");
        let old = r#"{"ISection":{"depth":0.3,"flange_width":0.15,"flange_thickness":0.0107,"web_thickness":0.0071}}"#;
        assert_eq!(serde_json::from_str::<SectionShape>(old).unwrap(), plain);
        let old = r#"{"DoubleAngle":{"depth":0.1,"width":0.1,"flange_thickness":0.01,"web_thickness":0.01,"separation":0.01}}"#;
        assert_eq!(serde_json::from_str::<SectionShape>(old).unwrap().root_radius(), 0.0);
        let rolled = i_shape(0.3, 0.15, 0.0107, 0.0071, 0.015);
        let json = serde_json::to_string(&rolled).unwrap();
        assert!(json.contains("\"root_radius\":0.015"), "{json}");
        assert_eq!(serde_json::from_str::<SectionShape>(&json).unwrap(), rolled);
    }

    #[test]
    fn root_radius_validation() {
        // I: the web must hold two fillets, the flange outstand one.
        assert!(i_shape(0.3, 0.15, 0.0107, 0.0071, 0.07).validate().is_ok());
        assert!(i_shape(0.3, 0.15, 0.0107, 0.0071, 0.0715).validate().is_err());
        assert!(i_shape(0.3, 0.15, 0.0107, 0.0071, -0.001).validate().is_err());
        assert!(i_shape(0.3, 0.15, 0.0107, 0.0071, f64::NAN).validate().is_err());
        let angle = |r| SectionShape::Angle { depth: 0.1, width: 0.05, flange_thickness: 0.01, web_thickness: 0.01, root_radius: r };
        assert!(angle(0.04).validate().is_ok());
        assert!(angle(0.041).validate().is_err());
        for s in [i_shape(0.3, 0.15, 0.0107, 0.0071, 0.0), angle(0.0)] {
            assert!(s.validate().is_ok());
        }
        assert!(SectionShape::Rectangle { depth: 1.0, width: 1.0 }.root_radius_mut().is_none());
    }

    fn asym(d: f64, bt: f64, tt: f64, bb: f64, tb: f64, tw: f64) -> SectionShape {
        SectionShape::AsymmetricI {
            depth: d,
            top_flange_width: bt,
            top_flange_thickness: tt,
            bottom_flange_width: bb,
            bottom_flange_thickness: tb,
            web_thickness: tw,
        }
    }

    #[test]
    fn asymmetric_i_section() {
        // Equal flanges: the I section.
        let (d, b, tf, tw) = (0.3, 0.15, 0.0107, 0.0071);
        let a = asym(d, b, tf, b, tf, tw).properties();
        let i = i_shape(d, b, tf, tw, 0.0).properties();
        for (x, y) in [(a.area, i.area), (a.i33, i.i33), (a.i22, i.i22), (a.z33, i.z33), (a.z22, i.z22), (a.torsion, i.torsion)] {
            assert!(close(x, y, 1e-12), "{x} vs {y}");
        }
        assert!(close(a.as3, i.as3, 1e-12) && close(a.as2, i.as2, 1e-12));
        let sc = asym(d, b, tf, b, tf, tw).shear_centre();
        assert!(sc[0].abs() < 1e-12 && sc[1].abs() < 1e-12, "{sc:?}");
        // Top flange 300 × 20, bottom 200 × 15, web 765 × 10 (d = 800 mm).
        let s = asym(0.8, 0.3, 0.02, 0.2, 0.015, 0.01);
        s.validate().unwrap();
        let p = s.properties();
        let (at, ab, aw) = (0.3 * 0.02, 0.2 * 0.015, 0.765 * 0.01);
        assert!(close(p.area, at + ab + aw, 1e-12));
        // Centroid from the bottom: (Ab·7.5 + Aw·(15 + 382.5) + At·790) / A mm.
        let yc = (ab * 0.0075 + aw * (0.015 + 0.3825) + at * 0.79) / p.area;
        let i33 = 0.3 * 0.02f64.powi(3) / 12.0
            + at * (0.79 - yc).powi(2)
            + 0.2 * 0.015f64.powi(3) / 12.0
            + ab * (0.0075 - yc).powi(2)
            + 0.01 * 0.765f64.powi(3) / 12.0
            + aw * (0.3975 - yc).powi(2);
        assert!(close(p.i33, i33, 1e-12));
        assert!(close(p.s33, i33 / yc.max(0.8 - yc), 1e-12));
        // Shear centre on the web, h0·It/(It + Ib) above the bottom flange's centre line.
        let (it, ib) = (0.02 * 0.3f64.powi(3), 0.015 * 0.2f64.powi(3));
        let ysc = 0.0075 + (0.8 - 0.0175) * it / (it + ib);
        let sc = s.shear_centre();
        assert!(close(sc[0], ysc - yc, 1e-9) && sc[1].abs() < 1e-12, "{sc:?}");
        // The drawing: true outline, centroid at the origin.
        let prof = s.profile();
        assert!(close(prof.area(), p.area, 1e-12));
        let (lo, hi) = prof.bounds();
        assert!(close(hi[0] - lo[0], 0.8, 1e-12) && close(hi[1] - lo[1], 0.3, 1e-12));
        let (_, iyy, izz) = polygon_moments(&prof);
        assert!(close(iyy, p.i33, 1e-9) && close(izz, p.i22, 1e-9));
        assert!(close(polygon_plastic_modulus(&prof, 0), p.z33, 1e-9));
        assert!(asym(0.3, 0.15, 0.2, 0.15, 0.1, 0.01).validate().is_err());
    }

    #[test]
    fn double_channel_is_two_channels() {
        let (d, b, tf, tw, s) = (0.2, 0.075, 0.0115, 0.0085, 0.012);
        for r in [0.0, 0.011] {
            let one = SectionShape::Channel { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw, root_radius: r };
            let two = SectionShape::DoubleChannel {
                depth: d,
                flange_width: b,
                flange_thickness: tf,
                web_thickness: tw,
                separation: s,
                root_radius: r,
            };
            two.validate().unwrap();
            let (p1, p2) = (one.properties(), two.properties());
            assert!(close(p2.area, 2.0 * p1.area, 1e-12));
            assert!(close(p2.i33, 2.0 * p1.i33, 1e-12));
            assert!(close(p2.z33, 2.0 * p1.z33, 1e-9));
            assert!(close(p2.torsion, 2.0 * p1.torsion, 1e-12));
            // I22 by parallel axes: each channel's centroid is s/2 + (b − x̄) from
            // the axis of symmetry, x̄ measured from the back of its web.
            let xbar = -one.profile_with_segments(400).loops[0].iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
            let i22 = 2.0 * (p1.i22 + p1.area * (s / 2.0 + xbar).powi(2));
            assert!(close(p2.i22, i22, 1e-5), "{} vs {i22}", p2.i22);
            assert_eq!(two.outline(), (d, 2.0 * b + s));
            assert_eq!(two.shear_centre(), [0.0, 0.0]);
            let prof = two.profile();
            assert_eq!(prof.loops.len(), 2);
            assert!(prof.loops.iter().all(|l| SectionProfile::loop_area(l) > 0.0));
        }
    }
}
