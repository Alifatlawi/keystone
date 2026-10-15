//! Steel section data used by the checks and local-buckling classification
//! (AISC 360-16 B4.1, Tables B4.1a and B4.1b).
//!
//! Element widths follow the B4.1 definitions with the simplifications that
//! the Keystone shapes imply: rolled I and channel shapes have no fillets, so
//! the web height `h` is the clear distance `d − 2·tf`; rectangular HSS have
//! no modelled corner radius, so each flat width is the outside dimension less
//! three times that wall's thickness (the B4.1(b) rule for an unknown corner
//! radius). Thicknesses are taken as given (no 0.93 design-thickness factor).
//! Angles, tees and double angles have no root fillets or toe radii; leg and
//! stem widths are the full nominal dimensions, as Table B4.1 defines them.

use crate::strength::Tr;
use crate::trace::{TraceSection, TraceUnit};
use keystone_core::{Material, SectionProperties, SectionShape};
use serde::Serialize;

use TraceUnit as U;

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
    pub(crate) fn compression(element: &'static str, ratio: f64, lambda_r: f64) -> Self {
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

    pub(crate) fn flexure(element: &'static str, ratio: f64, lambda_p: f64, lambda_r: f64) -> Self {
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
            SectionShape::Angle {
                depth,
                width,
                flange_thickness,
                web_thickness,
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
            } => Self::DoubleAngle {
                d: depth,
                b: width,
                tf: flange_thickness,
                tw: web_thickness,
                s: separation,
            },
            SectionShape::General(_) => {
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
        self.classify_with(&mut Tr::off())
    }

    /// [`Self::classify`] that also records each element's slenderness, its
    /// limits and its class in `trace`.
    pub fn classify_traced(&self, trace: &mut TraceSection) -> Classification {
        self.classify_with(&mut Tr::on(trace))
    }

    pub(crate) fn classify_with(&self, tr: &mut Tr) -> Classification {
        let r = self.root_e_fy();
        let e_fy = self.e / self.fy;
        let ef = [("E", self.e, U::Stress), ("Fy", self.fy, U::Stress)];
        // λ = coefficient·√(E/Fy) for the rectangular-element limits.
        let limit = |tr: &mut Tr, clause: &str, title: &str, symbol: &str, coefficient: f64| {
            if tr.is_on() {
                tr.value(
                    clause,
                    title,
                    symbol,
                    &format!("{coefficient}·√({{E}}/{{Fy}})"),
                    &ef,
                    coefficient * r,
                    U::Dimensionless,
                )
            } else {
                coefficient * r
            }
        };
        let mut c = Classification {
            compression: Vec::new(),
            flexure_33: Vec::new(),
            flexure_22: Vec::new(),
        };
        match self.shape {
            SteelShape::I { bf, tf, tw, d } | SteelShape::Channel { bf, tf, tw, d } => {
                // I-shape flange outstand is half the flange width; a channel
                // flange projects its full width from the web.
                let b = if matches!(self.shape, SteelShape::I { .. }) {
                    tr.value(
                        "B4.1",
                        "Flange outstand, half the flange width",
                        "b",
                        "{bf}/2",
                        &[("bf", bf, U::Length)],
                        bf / 2.0,
                        U::Length,
                    )
                } else {
                    tr.value(
                        "B4.1",
                        "Channel flange width, measured from the web",
                        "b",
                        "{bf}",
                        &[("bf", bf, U::Length)],
                        bf,
                        U::Length,
                    )
                };
                let lf = tr.value(
                    "B4.1",
                    "Flange width-to-thickness ratio",
                    "λf",
                    "{b}/{tf}",
                    &[("b", b, U::Length), ("tf", tf, U::Length)],
                    b / tf,
                    U::Dimensionless,
                );
                let h = tr.value(
                    "B4.1",
                    "Clear web height (no root fillets modelled)",
                    "h",
                    "{d} − 2·{tf}",
                    &[("d", d, U::Length), ("tf", tf, U::Length)],
                    self.web_height(),
                    U::Length,
                );
                let lw = tr.value(
                    "B4.1",
                    "Web height-to-thickness ratio",
                    "λw",
                    "{h}/{tw}",
                    &[("h", h, U::Length), ("tw", tw, U::Length)],
                    h / tw,
                    U::Dimensionless,
                );
                // Table B4.1a: unstiffened rolled flange 0.56√(E/Fy); web 1.49√(E/Fy).
                let lrf_c = limit(
                    tr,
                    "Table B4.1a",
                    "Flange limit, axial compression",
                    "λr,f(c)",
                    0.56,
                );
                let lrw_c = limit(
                    tr,
                    "Table B4.1a",
                    "Web limit, axial compression",
                    "λr,w(c)",
                    1.49,
                );
                // Table B4.1b: rolled flange 0.38 / 1.0 √(E/Fy); web 3.76 / 5.70 √(E/Fy).
                let lpf = limit(
                    tr,
                    "Table B4.1b",
                    "Flange compact limit, flexure",
                    "λp,f",
                    0.38,
                );
                let lrf = limit(
                    tr,
                    "Table B4.1b",
                    "Flange noncompact limit, flexure",
                    "λr,f",
                    1.0,
                );
                let lpw = limit(
                    tr,
                    "Table B4.1b",
                    "Web compact limit, flexure",
                    "λp,w",
                    3.76,
                );
                let lrw = limit(
                    tr,
                    "Table B4.1b",
                    "Web noncompact limit, flexure",
                    "λr,w",
                    5.70,
                );
                c.compression
                    .push(ElementSlenderness::compression("flange", lf, lrf_c));
                c.compression
                    .push(ElementSlenderness::compression("web", lw, lrw_c));
                c.flexure_33
                    .push(ElementSlenderness::flexure("flange", lf, lpf, lrf));
                c.flexure_33
                    .push(ElementSlenderness::flexure("web", lw, lpw, lrw));
                c.flexure_22
                    .push(ElementSlenderness::flexure("flange", lf, lpf, lrf));
            }
            SteelShape::Tube { d, b, tf, tw } => {
                let (b_flat, h_flat) = self.tube_flats();
                tr.note(|| {
                    "No corner radius is modelled: each flat width is the outside dimension \
                     less three wall thicknesses."
                        .into()
                });
                let b_flat = tr.value(
                    "B4.1",
                    "Flat width of the walls parallel to axis 3",
                    "b'",
                    "{b} − 3·{tf}",
                    &[("b", b, U::Length), ("tf", tf, U::Length)],
                    b_flat,
                    U::Length,
                );
                let h_flat = tr.value(
                    "B4.1",
                    "Flat width of the walls parallel to axis 2",
                    "h'",
                    "{d} − 3·{tw}",
                    &[("d", d, U::Length), ("tw", tw, U::Length)],
                    h_flat,
                    U::Length,
                );
                let l3 = tr.value(
                    "B4.1",
                    "Slenderness of the walls parallel to axis 3",
                    "b'/tf",
                    "{b'}/{tf}",
                    &[("b'", b_flat, U::Length), ("tf", tf, U::Length)],
                    b_flat / tf,
                    U::Dimensionless,
                ); // walls parallel to local 3
                let l2 = tr.value(
                    "B4.1",
                    "Slenderness of the walls parallel to axis 2",
                    "h'/tw",
                    "{h'}/{tw}",
                    &[("h'", h_flat, U::Length), ("tw", tw, U::Length)],
                    h_flat / tw,
                    U::Dimensionless,
                ); // walls parallel to local 2
                // Table B4.1a: HSS walls 1.40√(E/Fy).
                let lr_c = limit(
                    tr,
                    "Table B4.1a",
                    "Wall limit, axial compression",
                    "λr(c)",
                    1.40,
                );
                // Table B4.1b: HSS flanges 1.12 / 1.40 √(E/Fy); HSS webs 2.42 / 5.70 √(E/Fy).
                let lpf = limit(
                    tr,
                    "Table B4.1b",
                    "Flange compact limit, flexure",
                    "λp,f",
                    1.12,
                );
                let lrf = limit(
                    tr,
                    "Table B4.1b",
                    "Flange noncompact limit, flexure",
                    "λr,f",
                    1.40,
                );
                let lpw = limit(
                    tr,
                    "Table B4.1b",
                    "Web compact limit, flexure",
                    "λp,w",
                    2.42,
                );
                let lrw = limit(
                    tr,
                    "Table B4.1b",
                    "Web noncompact limit, flexure",
                    "λr,w",
                    5.70,
                );
                tr.note(|| {
                    "For bending about axis 3 the walls parallel to axis 3 act as flanges and \
                     the others as webs; for axis 2 the roles swap."
                        .into()
                });
                c.compression
                    .push(ElementSlenderness::compression("flange", l3, lr_c));
                c.compression
                    .push(ElementSlenderness::compression("web", l2, lr_c));
                // For M3 the walls parallel to 3 are the flanges; for M2 the roles swap.
                c.flexure_33
                    .push(ElementSlenderness::flexure("flange", l3, lpf, lrf));
                c.flexure_33
                    .push(ElementSlenderness::flexure("web", l2, lpw, lrw));
                c.flexure_22
                    .push(ElementSlenderness::flexure("flange", l2, lpf, lrf));
                c.flexure_22
                    .push(ElementSlenderness::flexure("web", l3, lpw, lrw));
            }
            SteelShape::Pipe { od, t } => {
                let l = tr.value(
                    "B4.1",
                    "Diameter-to-thickness ratio",
                    "D/t",
                    "{D}/{t}",
                    &[("D", od, U::Length), ("t", t, U::Length)],
                    od / t,
                    U::Dimensionless,
                );
                let lim = |tr: &mut Tr, clause: &str, title: &str, symbol: &str, k: f64| {
                    if tr.is_on() {
                        tr.value(
                            clause,
                            title,
                            symbol,
                            &format!("{k}·{{E}}/{{Fy}}"),
                            &ef,
                            k * e_fy,
                            U::Dimensionless,
                        )
                    } else {
                        k * e_fy
                    }
                };
                // Table B4.1a: 0.11E/Fy; Table B4.1b: 0.07E/Fy and 0.31E/Fy.
                let lr_c = lim(
                    tr,
                    "Table B4.1a",
                    "Wall limit, axial compression",
                    "λr(c)",
                    0.11,
                );
                let lp = lim(tr, "Table B4.1b", "Wall compact limit, flexure", "λp", 0.07);
                let lr = lim(
                    tr,
                    "Table B4.1b",
                    "Wall noncompact limit, flexure",
                    "λr",
                    0.31,
                );
                c.compression
                    .push(ElementSlenderness::compression("wall", l, lr_c));
                c.flexure_33
                    .push(ElementSlenderness::flexure("wall", l, lp, lr));
                c.flexure_22
                    .push(ElementSlenderness::flexure("wall", l, lp, lr));
            }
            SteelShape::Bar { .. } | SteelShape::Rod { .. } => {
                tr.note(|| "Solid section: local buckling does not apply.".into());
            }
            SteelShape::Angle { .. } | SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. } => {
                crate::angles::classify(self, &mut c, tr);
            }
        }
        if tr.is_on() {
            for (list, context) in [
                (&c.compression, "axial compression"),
                (&c.flexure_33, "bending about axis 3"),
                (&c.flexure_22, "bending about axis 2"),
            ] {
                for el in list {
                    tr.note(|| class_note(el, context));
                }
            }
        }
        c
    }

    /// Records the material and gross section properties the checks use.
    pub fn trace_properties(&self, trace: &mut TraceSection) {
        let tr = &mut Tr::on(trace);
        let p = &self.props;
        tr.note(|| {
            "Gross properties are computed from the shape dimensions (no fillets, no \
             stiffness modifiers). Axis 3 is the major axis of I-shapes and channels (x), \
             axis 2 the minor axis (y)."
                .into()
        });
        tr.given("Modulus of elasticity", "E", self.e, U::Stress);
        tr.given("Shear modulus", "G", self.g, U::Stress);
        tr.given("Specified minimum yield stress", "Fy", self.fy, U::Stress);
        if self.fu > 0.0 {
            tr.given(
                "Specified minimum tensile strength",
                "Fu",
                self.fu,
                U::Stress,
            );
        }
        match self.shape {
            SteelShape::I { d, bf, tf, tw } | SteelShape::Channel { d, bf, tf, tw } => {
                tr.given("Overall depth", "d", d, U::Length);
                tr.given("Flange width", "bf", bf, U::Length);
                tr.given("Flange thickness", "tf", tf, U::Length);
                tr.given("Web thickness", "tw", tw, U::Length);
            }
            SteelShape::Tube { d, b, tf, tw } => {
                tr.given("Outside depth along axis 2", "d", d, U::Length);
                tr.given("Outside width along axis 3", "b", b, U::Length);
                tr.given(
                    "Thickness of the walls parallel to axis 3",
                    "tf",
                    tf,
                    U::Length,
                );
                tr.given(
                    "Thickness of the walls parallel to axis 2",
                    "tw",
                    tw,
                    U::Length,
                );
            }
            SteelShape::Pipe { od, t } => {
                tr.given("Outside diameter", "D", od, U::Length);
                tr.given("Wall thickness", "t", t, U::Length);
            }
            SteelShape::Bar { d, b } => {
                tr.given("Depth along axis 2", "d", d, U::Length);
                tr.given("Width along axis 3", "b", b, U::Length);
            }
            SteelShape::Rod { d } => {
                tr.given("Diameter", "d", d, U::Length);
            }
            SteelShape::Angle { d, b, tv, th } => {
                tr.given("Leg along axis 2", "d", d, U::Length);
                tr.given("Thickness of the leg along axis 2", "t2", tv, U::Length);
                tr.given("Leg along axis 3", "b", b, U::Length);
                tr.given("Thickness of the leg along axis 3", "t3", th, U::Length);
            }
            SteelShape::Tee { d, bf, tf, tw } => {
                tr.given("Overall depth", "d", d, U::Length);
                tr.given("Flange width", "bf", bf, U::Length);
                tr.given("Flange thickness", "tf", tf, U::Length);
                tr.given("Stem thickness", "tw", tw, U::Length);
            }
            SteelShape::DoubleAngle { d, b, tf, tw, s } => {
                tr.given("Web leg (back to back, along axis 2)", "d", d, U::Length);
                tr.given("Web leg thickness", "tw", tw, U::Length);
                tr.given("Flange leg (outstanding, along axis 3)", "b", b, U::Length);
                tr.given("Flange leg thickness", "tf", tf, U::Length);
                tr.given("Separation of the angles", "s", s, U::Length);
            }
        }
        tr.given("Gross area", "A", p.area, U::Area);
        tr.given("Moment of inertia about axis 3", "I33", p.i33, U::Inertia);
        tr.given("Moment of inertia about axis 2", "I22", p.i22, U::Inertia);
        tr.given(
            "Elastic section modulus about axis 3",
            "S33",
            p.s33,
            U::SectionModulus,
        );
        tr.given(
            "Elastic section modulus about axis 2",
            "S22",
            p.s22,
            U::SectionModulus,
        );
        tr.given(
            "Plastic section modulus about axis 3",
            "Z33",
            p.z33,
            U::SectionModulus,
        );
        tr.given(
            "Plastic section modulus about axis 2",
            "Z22",
            p.z22,
            U::SectionModulus,
        );
        tr.given("Torsional constant", "J", p.torsion, U::Inertia);
        let area = [("A", p.area, U::Area)];
        tr.value(
            "",
            "Radius of gyration about axis 3",
            "r33",
            "√({I33}/{A})",
            &[("I33", p.i33, U::Inertia), area[0]],
            self.r33(),
            U::Length,
        );
        tr.value(
            "",
            "Radius of gyration about axis 2",
            "r22",
            "√({I22}/{A})",
            &[("I22", p.i22, U::Inertia), area[0]],
            self.r22(),
            U::Length,
        );
        match self.shape {
            SteelShape::I { d, tf, .. } => {
                tr.value(
                    "",
                    "Warping constant of a doubly symmetric I-shape",
                    "Cw",
                    "{I22}·({d} − {tf})²/4",
                    &[
                        ("I22", p.i22, U::Inertia),
                        ("d", d, U::Length),
                        ("tf", tf, U::Length),
                    ],
                    self.cw,
                    U::Warping,
                );
            }
            SteelShape::Channel { .. } => {
                tr.note(|| {
                    "Channel warping constant and shear-centre offset from thin-walled theory \
                     on the plate centrelines."
                        .into()
                });
                tr.given("Warping constant", "Cw", self.cw, U::Warping);
                tr.given(
                    "Centroid to shear centre distance along axis 3",
                    "xo",
                    self.xo,
                    U::Length,
                );
            }
            SteelShape::Bar { .. } | SteelShape::Rod { .. } => {
                tr.given("Shear area along axis 2", "As2", p.as2, U::Area);
                tr.given("Shear area along axis 3", "As3", p.as3, U::Area);
            }
            SteelShape::Angle { .. } | SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. } => {
                crate::angles::trace_geometry(self, tr);
            }
            _ => {}
        }
        if matches!(
            self.shape,
            SteelShape::I { .. } | SteelShape::Channel { .. }
        ) {
            tr.value(
                "F2-7",
                "Effective radius of gyration for lateral-torsional buckling",
                "rts",
                "√(√({I22}·{Cw})/{S33})",
                &[
                    ("I22", p.i22, U::Inertia),
                    ("Cw", self.cw, U::Warping),
                    ("S33", p.s33, U::SectionModulus),
                ],
                ((p.i22 * self.cw).sqrt() / p.s33).sqrt(),
                U::Length,
            );
        }
    }
}

/// One line per classified element, e.g. "Flange, bending about axis 3:
/// λ = 6.25 ≤ λp = 9.15, compact."
fn class_note(el: &ElementSlenderness, context: &str) -> String {
    let mut name = el.element.to_string();
    name[..1].make_ascii_uppercase();
    let class = el.class.label().to_lowercase();
    match (el.class, el.lambda_p) {
        (ElementClass::Compact, Some(lp)) => {
            format!(
                "{name}, {context}: λ = {:.2} ≤ λp = {lp:.2}, {class}.",
                el.ratio
            )
        }
        (ElementClass::Noncompact, Some(lp)) => format!(
            "{name}, {context}: λp = {lp:.2} < λ = {:.2} ≤ λr = {:.2}, {class}.",
            el.ratio, el.lambda_r
        ),
        (ElementClass::Slender, _) => format!(
            "{name}, {context}: λ = {:.2} > λr = {:.2}, {class}.",
            el.ratio, el.lambda_r
        ),
        _ => format!(
            "{name}, {context}: λ = {:.2} ≤ λr = {:.2}, {class}.",
            el.ratio, el.lambda_r
        ),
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
        };
        assert!(SteelShape::from_shape(&angle).unwrap().is_angle_or_tee());
    }
}
