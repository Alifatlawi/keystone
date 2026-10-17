//! H2 for shapes other than single angles (AISC 360-16 / 360-22 H2:
//! "It is permitted to use the provisions of this Section for any shape in
//! lieu of the provisions of Section H1"), chosen per member with
//! [`crate::steel::aisc360::params::InteractionMethod::H2`]. Single angles
//! always use H2 ([`crate::steel::aisc360::angles::h2_interaction`]).
//!
//! H2-1, |fra/Fca + frbw/Fcbw + frbz/Fcbz| ≤ 1.0, is evaluated at the
//! critical points of the section, "considering the sense of the flexural
//! stresses" (H2): the corners of I-shapes, channels, rectangular HSS and
//! bars, the flange tips and stem (web-leg) tips of tees and double angles,
//! and for round shapes the point of the resultant moment. The local axes of
//! these shapes are principal axes. With Fcb = Mc/S at each point (Chapter F
//! strength for the sense of the moment, S of the point), every flexural
//! term is ±Mr/Mc, signed by the stress at the point; fra/Fca = Pr/Pc with Pc
//! for tension or compression, tension positive. Positive M3 compresses the
//! +2 side and positive M2 stretches the +3 side, as in the analysis.

use crate::steel::aisc360::interaction::Interaction;
use crate::steel::aisc360::Tr;
use crate::steel::section::{SteelSection, SteelShape};
use crate::common::trace::{TraceSection, TraceUnit};

use TraceUnit as U;

fn quotient(demand: f64, capacity: f64) -> f64 {
    if demand == 0.0 {
        0.0
    } else if capacity > 0.0 {
        demand / capacity
    } else {
        f64::INFINITY
    }
}

/// Critical points (y along 2, z along 3, from the centroid) with a name,
/// or `None` for round shapes.
fn points(sec: &SteelSection) -> Option<Vec<(&'static str, [f64; 2])>> {
    Some(match sec.shape {
        SteelShape::I { d, bf, .. } => corners(d, bf),
        SteelShape::Tube { d, b, .. } => corners(d, b),
        SteelShape::Bar { d, b } => corners(d, b),
        SteelShape::Channel { d, bf, tf, tw } => {
            let area = 2.0 * bf * tf + (d - 2.0 * tf) * tw;
            let x_bar = (2.0 * bf * tf * bf / 2.0 + (d - 2.0 * tf) * tw * tw / 2.0) / area;
            vec![
                ("top of the web (back)", [d / 2.0, -x_bar]),
                ("top flange tip", [d / 2.0, bf - x_bar]),
                ("bottom of the web (back)", [-d / 2.0, -x_bar]),
                ("bottom flange tip", [-d / 2.0, bf - x_bar]),
            ]
        }
        SteelShape::Tee { d, bf, tw, .. } => {
            let yc = crate::steel::aisc360::angles::symmetric_geometry(sec).yc;
            vec![
                ("flange tip, −3 side", [d - yc, -bf / 2.0]),
                ("flange tip, +3 side", [d - yc, bf / 2.0]),
                ("stem tip, −3 face", [-yc, -tw / 2.0]),
                ("stem tip, +3 face", [-yc, tw / 2.0]),
            ]
        }
        SteelShape::DoubleAngle { d, b, tw, s, .. } => {
            let yc = crate::steel::aisc360::angles::symmetric_geometry(sec).yc;
            vec![
                ("flange-leg tip, −3 side", [d - yc, -(s / 2.0 + b)]),
                ("flange-leg tip, +3 side", [d - yc, s / 2.0 + b]),
                ("web-leg tip, −3 side", [-yc, -(s / 2.0 + tw)]),
                ("web-leg tip, +3 side", [-yc, s / 2.0 + tw]),
            ]
        }
        SteelShape::Pipe { .. } | SteelShape::Rod { .. } => return None,
        SteelShape::Angle { .. } => unreachable!("single angles use angles::h2_interaction"),
    })
}

fn corners(d: f64, b: f64) -> Vec<(&'static str, [f64; 2])> {
    vec![
        ("corner +2/−3", [d / 2.0, -b / 2.0]),
        ("corner +2/+3", [d / 2.0, b / 2.0]),
        ("corner −2/−3", [-d / 2.0, -b / 2.0]),
        ("corner −2/+3", [-d / 2.0, b / 2.0]),
    ]
}

/// H2-1 for any shape but a single angle. `pr` is the axial force (tension
/// positive) and `pc` the available strength for its sign; `m33`, `m22` the
/// signed moments and `mc33`, `mc22` the available flexural strengths for
/// their senses.
#[allow(clippy::too_many_arguments)]
pub fn h2_general(sec: &SteelSection, pr: f64, pc: f64, m33: f64, mc33: f64, m22: f64, mc22: f64) -> Interaction {
    h2_general_with(sec, pr, pc, m33, mc33, m22, mc22, &mut Tr::off())
}

/// [`h2_general`] that also records the calculation in `trace`.
#[allow(clippy::too_many_arguments)]
pub fn h2_general_traced(sec: &SteelSection, pr: f64, pc: f64, m33: f64, mc33: f64, m22: f64, mc22: f64, trace: &mut TraceSection) -> Interaction {
    h2_general_with(sec, pr, pc, m33, mc33, m22, mc22, &mut Tr::on(trace))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn h2_general_with(sec: &SteelSection, pr: f64, pc: f64, m33: f64, mc33: f64, m22: f64, mc22: f64, tr: &mut Tr) -> Interaction {
    tr.note(|| {
        "H2 (permitted for any shape in lieu of H1): the stress ratios are combined with their signs \
         at the critical points of the section (tension positive); with Fcb = Mc/S at each point every \
         flexural term is ±Mr/Mc."
            .into()
    });
    let axial = tr.value(
        "H2",
        "Axial term (tension positive)",
        "fra/Fca",
        "{Pr}/{Pc}",
        &[("Pr", pr, U::Force), ("Pc", pc, U::Force)],
        if pr == 0.0 { 0.0 } else { quotient(pr.abs(), pc) * pr.signum() },
        U::Dimensionless,
    );
    let r33 = tr.value("H2", "Flexural term about axis 3", "Mr33/Mc33", "|{Mr33}|/{Mc33}", &[("Mr33", m33, U::Moment), ("Mc33", mc33, U::Moment)], quotient(m33.abs(), mc33), U::Dimensionless);
    let r22 = tr.value("H2", "Flexural term about axis 2", "Mr22/Mc22", "|{Mr22}|/{Mc22}", &[("Mr22", m22, U::Moment), ("Mc22", mc22, U::Moment)], quotient(m22.abs(), mc22), U::Dimensionless);
    let sgn = |v: f64| if v == 0.0 { 0.0 } else { v.signum() };
    let mut ratio: f64 = 0.0;
    match points(sec) {
        Some(pts) => {
            for (name, p) in pts {
                // σ from M3 ∝ −y, from M2 ∝ +z.
                let s3 = sgn(m33) * -sgn(p[0]);
                let s2 = sgn(m22) * sgn(p[1]);
                let f = axial + s3 * r33 + s2 * r22;
                if tr.is_on() {
                    tr.value(
                        "H2-1",
                        &format!("Combined stress ratio at the {name}"),
                        &format!("f({name})"),
                        &format!("{{fra/Fca}} {} {{Mr33/Mc33}} {} {{Mr22/Mc22}}", if s3 < 0.0 { "−" } else { "+" }, if s2 < 0.0 { "−" } else { "+" }),
                        &[("fra/Fca", axial, U::Dimensionless), ("Mr33/Mc33", r33 * s3.abs(), U::Dimensionless), ("Mr22/Mc22", r22 * s2.abs(), U::Dimensionless)],
                        f,
                        U::Dimensionless,
                    );
                }
                ratio = ratio.max(f.abs());
            }
        }
        None => {
            tr.note(|| {
                "Round section: the flexural stresses of the two axes peak together at the point of the \
                 resultant moment, with the same strength about every axis."
                    .into()
            });
            let rm = tr.value(
                "H2-1",
                "Flexural term of the resultant moment",
                "Mr/Mc",
                "√({Mr33/Mc33}² + {Mr22/Mc22}²)",
                &[("Mr33/Mc33", r33, U::Dimensionless), ("Mr22/Mc22", r22, U::Dimensionless)],
                r33.hypot(r22),
                U::Dimensionless,
            );
            ratio = axial.abs() + rm;
        }
    }
    let ratio = tr.value("H2-1", "Largest combined stress ratio", "ratio(H2)", "max|f|", &[], ratio, U::Dimensionless);
    Interaction { axial: axial.abs(), flexure_33: r33, flexure_22: r22, ratio, equation: "H2-1" }
}
