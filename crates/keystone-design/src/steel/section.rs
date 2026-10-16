//! Steel section data shared by the steel design codes: the shapes the
//! checks cover and the section with its material data.
//!
//! Element widths follow the AISC 360-16 B4.1 definitions with the
//! simplifications that the Keystone shapes imply: the web height `h` of
//! rolled I and channel shapes is the clear distance `d − 2·tf`, also when
//! the shape has a root radius (conservative: AISC takes d − 2k; the fillets
//! enter only through the section properties A, I, S, Z, J); each flat width of a rectangular HSS is the outside dimension
//! less three times that wall's thickness (the B4.1(b) rule for an unknown
//! corner radius, which is also how the AISC Manual tabulates b/t and h/t,
//! and the c = b − 3t of EN 1993-1-1 Table 5.2), whatever the corner radius
//! of the shape: the radius only enters through the section properties (A,
//! I, S, Z, J), which the checks take from the shape. Thicknesses are taken
//! as given (no 0.93 design-thickness factor: give the design wall thickness). Leg and stem
//! widths of angles, tees and double angles are the full nominal dimensions,
//! as Table B4.1 defines them (a root radius enters only the properties).
//! Asymmetric I and double channel shapes are not covered yet.

use keystone_core::{Material, SectionProperties, SectionShape};

/// Shapes covered by the steel checks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SteelShape {
    /// Doubly symmetric rolled I-shape (web along local 2).
    I { d: f64, bf: f64, tf: f64, tw: f64 },
    /// Rolled channel (web along local 2, flanges towards +3).
    Channel { d: f64, bf: f64, tf: f64, tw: f64 },
    /// Rectangular HSS: `d` along local 2, `b` along local 3; `tf` is the
    /// thickness of the walls parallel to local 3, `tw` of the walls parallel
    /// to 2; `r` the outside corner radius (0 = square corners), shown in
    /// the calculations but not used in the flat widths.
    Tube { d: f64, b: f64, tf: f64, tw: f64, r: f64 },
    /// Round HSS.
    Pipe { od: f64, t: f64 },
    /// Solid rectangular bar (`d` along local 2).
    Bar { d: f64, b: f64 },
    /// Solid round bar.
    Rod { d: f64 },
    /// Single angle: leg `d` along local 2 (thickness `tv`), leg `b` along
    /// local 3 (thickness `th`), heel at the corner of the two.
    Angle { d: f64, b: f64, tv: f64, th: f64 },
    /// Tee: flange (`bf` × `tf`) at the +2 end, stem along local 2; `d` is
    /// the overall depth. Symmetric about local 2.
    Tee { d: f64, bf: f64, tf: f64, tw: f64 },
    /// Two angles back to back (see `SectionShape::DoubleAngle`): web legs
    /// `d` × `tw` along local 2, `s` apart; flange legs `b` × `tf` at the +2
    /// end. Symmetric about local 2.
    DoubleAngle { d: f64, b: f64, tf: f64, tw: f64, s: f64 },
}

impl SteelShape {
    pub fn from_shape(shape: &SectionShape) -> Result<Self, String> {
        Ok(match *shape {
            // One standard shape counts as that shape; anything else is refused.
            SectionShape::Designed(_) => {
                return match shape.design_shape() {
                    std::borrow::Cow::Owned(s) => Self::from_shape(&s),
                    std::borrow::Cow::Borrowed(_) => Err(crate::common::designed_refusal("steel code checks")),
                };
            }
            SectionShape::ISection {
                depth,
                flange_width,
                flange_thickness,
                web_thickness,
                ..
            } => Self::I {
                d: depth,
                bf: flange_width,
                tf: flange_thickness,
                tw: web_thickness,
            },
            SectionShape::Channel {
                depth,
                flange_width,
                flange_thickness,
                web_thickness,
                ..
            } => Self::Channel {
                d: depth,
                bf: flange_width,
                tf: flange_thickness,
                tw: web_thickness,
            },
            SectionShape::Tube {
                depth,
                width,
                flange_thickness,
                web_thickness,
                corner_radius,
            } => Self::Tube {
                d: depth,
                b: width,
                tf: flange_thickness,
                tw: web_thickness,
                r: corner_radius,
            },
            SectionShape::Pipe {
                diameter,
                thickness,
            } => Self::Pipe {
                od: diameter,
                t: thickness,
            },
            SectionShape::Rectangle { depth, width } => Self::Bar { d: depth, b: width },
            SectionShape::Circle { diameter } => Self::Rod { d: diameter },
            SectionShape::Angle {
                depth,
                width,
                flange_thickness,
                web_thickness,
                ..
            } => Self::Angle {
                d: depth,
                b: width,
                tv: web_thickness,
                th: flange_thickness,
            },
            SectionShape::Tee {
                depth,
                flange_width,
                flange_thickness,
                web_thickness,
                ..
            } => Self::Tee {
                d: depth,
                bf: flange_width,
                tf: flange_thickness,
                tw: web_thickness,
            },
            SectionShape::DoubleAngle {
                depth,
                width,
                flange_thickness,
                web_thickness,
                separation,
                ..
            } => Self::DoubleAngle {
                d: depth,
                b: width,
                tf: flange_thickness,
                tw: web_thickness,
                s: separation,
            },
            SectionShape::AsymmetricI { .. } | SectionShape::DoubleChannel { .. } | SectionShape::General(_) => {
                return Err(format!(
                    "{} sections are not supported by the AISC 360-16 steel checks",
                    shape.kind_label()
                ));
            }
        })
    }

    /// Single angles, tees and double angles (AISC 360-16 only).
    pub fn is_angle_or_tee(&self) -> bool {
        matches!(
            self,
            Self::Angle { .. } | Self::Tee { .. } | Self::DoubleAngle { .. }
        )
    }

    /// Nominal thickness of the thickest element (plate, wall, leg; the
    /// smaller side of a flat bar, the diameter of a round bar): the
    /// thickness that selects the yield strength of a grade whose strength
    /// falls with thickness (EN 1993-1-1 Table 3.1).
    pub fn max_thickness(&self) -> f64 {
        match *self {
            Self::I { tf, tw, .. } | Self::Channel { tf, tw, .. } | Self::Tee { tf, tw, .. } => tf.max(tw),
            Self::Tube { tf, tw, .. } | Self::DoubleAngle { tf, tw, .. } => tf.max(tw),
            Self::Pipe { t, .. } => t,
            Self::Bar { d, b } => d.min(b),
            Self::Rod { d } => d,
            Self::Angle { tv, th, .. } => tv.max(th),
        }
    }
}

/// A steel section with the material data the checks need. SI units.
#[derive(Debug, Clone, PartialEq)]
pub struct SteelSection {
    pub shape: SteelShape,
    /// Gross properties from the shape dimensions (no stiffness modifiers).
    pub props: SectionProperties,
    pub fy: f64,
    pub fu: f64,
    pub e: f64,
    /// Shear modulus.
    pub g: f64,
    /// Warping constant (I-shapes and channels; 0 otherwise).
    pub cw: f64,
    /// Shear-centre offset from the centroid along local 3 (channels; 0 otherwise).
    pub xo: f64,
}

impl SteelSection {
    pub fn new(shape: &SectionShape, material: &Material) -> Result<Self, String> {
        // A Section Designer section that is one standard shape is checked
        // as that shape, with the shape's own properties.
        let standard = shape.design_shape();
        let shape: &SectionShape = &standard;
        shape.validate()?;
        let steel = SteelShape::from_shape(shape)?;
        if !(material.fy > 0.0) {
            return Err(format!(
                "material '{}' has no yield stress Fy",
                material.name
            ));
        }
        if !(material.e > 0.0) {
            return Err(format!(
                "material '{}' has no modulus of elasticity",
                material.name
            ));
        }
        let props = shape.properties();
        let (cw, xo) = match steel {
            // Doubly symmetric I: Cw = Iy·ho²/4 with ho the flange centroid distance.
            SteelShape::I { d, tf, .. } => (props.i22 * (d - tf).powi(2) / 4.0, 0.0),
            SteelShape::Channel { d, bf, tf, tw } => channel_warping(d, bf, tf, tw, props.area),
            _ => (0.0, 0.0),
        };
        Ok(Self {
            shape: steel,
            props,
            fy: material.fy,
            fu: material.fu,
            e: material.e,
            g: material.shear_modulus(),
            cw,
            xo,
        })
    }

    pub fn area(&self) -> f64 {
        self.props.area
    }

    /// Radius of gyration about local 3.
    pub fn r33(&self) -> f64 {
        (self.props.i33 / self.props.area).sqrt()
    }

    /// Radius of gyration about local 2.
    pub fn r22(&self) -> f64 {
        (self.props.i22 / self.props.area).sqrt()
    }

    /// √(E/Fy), the recurring slenderness scale.
    pub(crate) fn root_e_fy(&self) -> f64 {
        (self.e / self.fy).sqrt()
    }

    /// Clear web height h for I-shapes and channels.
    pub(crate) fn web_height(&self) -> f64 {
        match self.shape {
            SteelShape::I { d, tf, .. } | SteelShape::Channel { d, tf, .. } => d - 2.0 * tf,
            _ => 0.0,
        }
    }

    /// Flat widths of a rectangular HSS: (walls parallel to 3 of thickness tf,
    /// walls parallel to 2 of thickness tw).
    pub(crate) fn tube_flats(&self) -> (f64, f64) {
        match self.shape {
            SteelShape::Tube { d, b, tf, tw, .. } => {
                ((b - 3.0 * tf).max(1e-9), (d - 3.0 * tw).max(1e-9))
            }
            _ => (0.0, 0.0),
        }
    }
}

/// Warping constant and shear-centre offset of a channel from thin-walled
/// theory on the plate centrelines (b' = bf − tw/2, h' = d − tf). Returns
/// (Cw, xo) with xo the centroid-to-shear-centre distance.
fn channel_warping(d: f64, bf: f64, tf: f64, tw: f64, area: f64) -> (f64, f64) {
    let b = bf - tw / 2.0;
    let h = d - tf;
    let denom = 6.0 * b * tf + h * tw;
    // Shear centre lies outside the web, e from the web centreline.
    let e = 3.0 * b * b * tf / denom;
    let cw = tf * b.powi(3) * h * h / 12.0 * (3.0 * b * tf + 2.0 * h * tw) / denom;
    // Centroid measured from the back of the web.
    let x_bar = (2.0 * bf * tf * bf / 2.0 + (d - 2.0 * tf) * tw * tw / 2.0) / area;
    (cw, x_bar + e - tw / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_shear_centre_and_warping() {
        // Centreline dims b' = 0.075 − 0.004 = 0.071, h' = 0.2 − 0.011 = 0.189.
        // 6b'tf + h'tw = 6·0.071·0.011 + 0.189·0.008 = 0.004686 + 0.001512 = 0.006198
        // e = 3·0.071²·0.011/0.006198 = 1.66353e-4/0.006198 = 0.026840 m
        // Cw = 0.011·0.071³·0.189²/12 · (3·0.071·0.011 + 2·0.189·0.008)/0.006198
        //    = 0.011·3.57911e-4·0.035721/12 · (0.002343 + 0.003024)/0.006198
        //    = 1.17195e-8 · 0.865925 = 1.01482e-8 m⁶
        let shape = SectionShape::Channel {
            depth: 0.2,
            flange_width: 0.075,
            flange_thickness: 0.011,
            web_thickness: 0.008,
            root_radius: 0.0,
        };
        let area = shape.properties().area;
        let (cw, xo) = channel_warping(0.2, 0.075, 0.011, 0.008, area);
        assert!((cw - 1.01482e-8).abs() < 1e-4 * 1.01482e-8, "{cw}");
        // A = 2·0.075·0.011 + 0.178·0.008 = 0.00165 + 0.001424 = 0.003074
        // x̄ = (0.00165·0.0375 + 0.001424·0.004)/0.003074 = 6.7571e-5/0.003074 = 0.021982
        // xo = 0.021982 + 0.026840 − 0.004 = 0.044822
        assert!((xo - 0.044822).abs() < 2e-6, "{xo}");
    }

    #[test]
    fn unsupported_shapes_are_reported() {
        let general = SectionShape::General(SectionProperties {
            area: 0.01,
            i33: 1e-4,
            i22: 1e-5,
            torsion: 1e-6,
            ..Default::default()
        });
        assert!(
            SteelShape::from_shape(&general)
                .unwrap_err()
                .contains("General")
        );
        let angle = SectionShape::Angle {
            depth: 0.1,
            width: 0.1,
            flange_thickness: 0.01,
            web_thickness: 0.01,
            root_radius: 0.0,
        };
        assert!(SteelShape::from_shape(&angle).unwrap().is_angle_or_tee());
    }
}
