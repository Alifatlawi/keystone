//! Local-buckling classification of steel sections (AISC 360-16 B4.1,
//! Tables B4.1a and B4.1b).
//!
//! Element widths: see [`crate::steel::section`].

use super::trace::Tr;
use crate::steel::section::{SteelSection, SteelShape};
use crate::common::trace::{TraceSection, TraceUnit};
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

impl SteelSection {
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
        if tr.spec().is_22() && !matches!(self.shape, SteelShape::Bar { .. } | SteelShape::Rod { .. }) {
            // AISC 360-22 B4.1: the limits of Table B4.1b presume flanges continuously
            // connected to the web(s); the limits themselves are those of 360-16.
            tr.note(|| {
                "Table B4.1b applies to flanges continuously connected to the web or webs (B4.1), \
                 as in the rolled, welded and hollow shapes Keystone models."
                    .into()
            });
        }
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
            SteelShape::Tube { d, b, tf, tw, r } => {
                let (b_flat, h_flat) = self.tube_flats();
                tr.note(|| {
                    if r > 0.0 {
                        "Each flat width is the outside dimension less three wall thicknesses \
                         (B4.1(b), as the AISC Manual tabulates b/t and h/t); the corner radius \
                         enters through the section properties only."
                            .into()
                    } else {
                        "No corner radius is modelled: each flat width is the outside dimension \
                         less three wall thicknesses."
                            .into()
                    }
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
                if tr.spec().is_22() {
                    tr.note(|| {
                        "Round HSS: the width is the outside diameter D and the thickness the design \
                         wall thickness (B4.1b(g)); give the design wall thickness as t."
                            .into()
                    });
                }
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
                crate::steel::aisc360::angles::classify(self, &mut c, tr);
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
