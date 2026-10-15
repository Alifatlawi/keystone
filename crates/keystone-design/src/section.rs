//! Steel section data used by the checks and local-buckling classification
//! (AISC 360-16 B4.1, Tables B4.1a and B4.1b).
//!
//! Element widths follow the B4.1 definitions with the simplifications that
//! the Keystone shapes imply: rolled I and channel shapes have no fillets, so
//! the web height `h` is the clear distance `d − 2·tf`; rectangular HSS have
//! no modelled corner radius, so each flat width is the outside dimension less
//! three times that wall's thickness (the B4.1(b) rule for an unknown corner
//! radius). Thicknesses are taken as given (no 0.93 design-thickness factor).

use keystone_core::{Material, SectionProperties, SectionShape};
use serde::Serialize;

/// Local-buckling class of one plate element. Flexure uses compact /
/// noncompact / slender; axial compression uses nonslender / slender.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ElementClass {
    Compact,
    Noncompact,
    Slender,
    Nonslender,
}

impl ElementClass {
    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Noncompact => "Noncompact",
            Self::Slender => "Slender",
            Self::Nonslender => "Nonslender",
        }
    }
}

/// Width-to-thickness ratio of one element and its limits.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ElementSlenderness {
    /// "flange", "web", "wall".
    pub element: &'static str,
    /// The ratio being classified (b/t, h/tw or D/t).
    pub ratio: f64,
    /// Compact limit λp (flexure only).
    pub lambda_p: Option<f64>,
    /// Noncompact (flexure) or nonslender (compression) limit λr.
    pub lambda_r: f64,
    pub class: ElementClass,
}

impl ElementSlenderness {
    fn compression(element: &'static str, ratio: f64, lambda_r: f64) -> Self {
        let class = if ratio <= lambda_r {
            ElementClass::Nonslender
        } else {
            ElementClass::Slender
        };
        Self {
            element,
            ratio,
            lambda_p: None,
            lambda_r,
            class,
        }
    }

    fn flexure(element: &'static str, ratio: f64, lambda_p: f64, lambda_r: f64) -> Self {
        let class = if ratio <= lambda_p {
            ElementClass::Compact
        } else if ratio <= lambda_r {
            ElementClass::Noncompact
        } else {
            ElementClass::Slender
        };
        Self {
            element,
            ratio,
            lambda_p: Some(lambda_p),
            lambda_r,
            class,
        }
    }
}

/// Section classification for axial compression and flexure about each local axis.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Classification {
    pub compression: Vec<ElementSlenderness>,
    /// Bending about local 3 (M3).
    pub flexure_33: Vec<ElementSlenderness>,
    /// Bending about local 2 (M2).
    pub flexure_22: Vec<ElementSlenderness>,
}

impl Classification {
    pub fn has_slender_compression_element(&self) -> bool {
        self.compression
            .iter()
            .any(|e| e.class == ElementClass::Slender)
    }

    /// Worst flexural class about local 3 (Compact for solid sections).
    pub fn flexure_33_class(&self) -> ElementClass {
        worst(&self.flexure_33)
    }

    pub fn flexure_22_class(&self) -> ElementClass {
        worst(&self.flexure_22)
    }

    pub fn compression_class(&self) -> ElementClass {
        if self.has_slender_compression_element() {
            ElementClass::Slender
        } else {
            ElementClass::Nonslender
        }
    }

    pub(crate) fn element(list: &[ElementSlenderness], name: &str) -> Option<ElementSlenderness> {
        list.iter().find(|e| e.element == name).cloned()
    }
}

fn worst(list: &[ElementSlenderness]) -> ElementClass {
    let rank = |c: ElementClass| match c {
        ElementClass::Compact | ElementClass::Nonslender => 0,
        ElementClass::Noncompact => 1,
        ElementClass::Slender => 2,
    };
    list.iter()
        .map(|e| e.class)
        .max_by_key(|&c| rank(c))
        .unwrap_or(ElementClass::Compact)
}

/// Shapes covered by the steel checks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SteelShape {
    /// Doubly symmetric rolled I-shape (web along local 2).
    I { d: f64, bf: f64, tf: f64, tw: f64 },
    /// Rolled channel (web along local 2, flanges towards +3).
    Channel { d: f64, bf: f64, tf: f64, tw: f64 },
    /// Rectangular HSS: `d` along local 2, `b` along local 3; `tf` is the
    /// thickness of the walls parallel to local 3, `tw` of the walls parallel to 2.
    Tube { d: f64, b: f64, tf: f64, tw: f64 },
    /// Round HSS.
    Pipe { od: f64, t: f64 },
    /// Solid rectangular bar (`d` along local 2).
    Bar { d: f64, b: f64 },
    /// Solid round bar.
    Rod { d: f64 },
}

impl SteelShape {
    pub fn from_shape(shape: &SectionShape) -> Result<Self, String> {
        Ok(match *shape {
            SectionShape::ISection {
                depth,
                flange_width,
                flange_thickness,
                web_thickness,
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
            } => Self::Tube {
                d: depth,
                b: width,
                tf: flange_thickness,
                tw: web_thickness,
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
            SectionShape::Tee { .. } | SectionShape::Angle { .. } | SectionShape::General(_) => {
                return Err(format!(
                    "{} sections are not supported by the AISC 360-16 steel checks",
                    shape.kind_label()
                ));
            }
        })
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
            SteelShape::Tube { d, b, tf, tw } => {
                ((b - 3.0 * tf).max(1e-9), (d - 3.0 * tw).max(1e-9))
            }
            _ => (0.0, 0.0),
        }
    }

    /// Local-buckling classification (Tables B4.1a and B4.1b).
    pub fn classify(&self) -> Classification {
        let r = self.root_e_fy();
        let e_fy = self.e / self.fy;
        let mut c = Classification {
            compression: Vec::new(),
            flexure_33: Vec::new(),
            flexure_22: Vec::new(),
        };
        match self.shape {
            SteelShape::I { bf, tf, tw, .. } | SteelShape::Channel { bf, tf, tw, .. } => {
                // I-shape flange outstand is half the flange width; a channel
                // flange projects its full width from the web.
                let b = if matches!(self.shape, SteelShape::I { .. }) {
                    bf / 2.0
                } else {
                    bf
                };
                let lf = b / tf;
                let lw = self.web_height() / tw;
                // Table B4.1a: unstiffened rolled flange 0.56√(E/Fy); web 1.49√(E/Fy).
                c.compression
                    .push(ElementSlenderness::compression("flange", lf, 0.56 * r));
                c.compression
                    .push(ElementSlenderness::compression("web", lw, 1.49 * r));
                // Table B4.1b: rolled flange 0.38 / 1.0 √(E/Fy); web 3.76 / 5.70 √(E/Fy).
                c.flexure_33
                    .push(ElementSlenderness::flexure("flange", lf, 0.38 * r, 1.0 * r));
                c.flexure_33
                    .push(ElementSlenderness::flexure("web", lw, 3.76 * r, 5.70 * r));
                c.flexure_22
                    .push(ElementSlenderness::flexure("flange", lf, 0.38 * r, 1.0 * r));
            }
            SteelShape::Tube { tf, tw, .. } => {
                let (b_flat, h_flat) = self.tube_flats();
                let l3 = b_flat / tf; // walls parallel to local 3
                let l2 = h_flat / tw; // walls parallel to local 2
                // Table B4.1a: HSS walls 1.40√(E/Fy).
                c.compression
                    .push(ElementSlenderness::compression("flange", l3, 1.40 * r));
                c.compression
                    .push(ElementSlenderness::compression("web", l2, 1.40 * r));
                // Table B4.1b: HSS flanges 1.12 / 1.40 √(E/Fy); HSS webs 2.42 / 5.70 √(E/Fy).
                // For M3 the walls parallel to 3 are the flanges; for M2 the roles swap.
                c.flexure_33.push(ElementSlenderness::flexure(
                    "flange",
                    l3,
                    1.12 * r,
                    1.40 * r,
                ));
                c.flexure_33
                    .push(ElementSlenderness::flexure("web", l2, 2.42 * r, 5.70 * r));
                c.flexure_22.push(ElementSlenderness::flexure(
                    "flange",
                    l2,
                    1.12 * r,
                    1.40 * r,
                ));
                c.flexure_22
                    .push(ElementSlenderness::flexure("web", l3, 2.42 * r, 5.70 * r));
            }
            SteelShape::Pipe { od, t } => {
                let l = od / t;
                // Table B4.1a: 0.11E/Fy; Table B4.1b: 0.07E/Fy and 0.31E/Fy.
                c.compression
                    .push(ElementSlenderness::compression("wall", l, 0.11 * e_fy));
                c.flexure_33.push(ElementSlenderness::flexure(
                    "wall",
                    l,
                    0.07 * e_fy,
                    0.31 * e_fy,
                ));
                c.flexure_22.push(ElementSlenderness::flexure(
                    "wall",
                    l,
                    0.07 * e_fy,
                    0.31 * e_fy,
                ));
            }
            SteelShape::Bar { .. } | SteelShape::Rod { .. } => {}
        }
        c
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
        let angle = SectionShape::Angle {
            depth: 0.1,
            width: 0.1,
            flange_thickness: 0.01,
            web_thickness: 0.01,
        };
        assert!(
            SteelShape::from_shape(&angle)
                .unwrap_err()
                .contains("Angle")
        );
    }
}
