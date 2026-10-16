//! Calculation trace (detailed check sheet) of the EN 1993-1-1 checks at one
//! point of a member.
//!
//! The trace is built from the result structures of the check driver
//! ([`SectionCheck`], [`SectionResistance`], [`MemberDetail`]), so every
//! result it shows is the number the check used. Intermediate quantities those
//! structures do not keep (Φ, the web ratio a, ρ, n, the Annex B ratios n_y and
//! n_z, …) are re-evaluated here with the same expressions as the engine; the
//! tests evaluate every recorded expression with its substituted inputs and
//! compare it with the recorded value.
//!
//! Conventions of the recorded steps:
//! * a value step with an empty expression is an input: a nationally
//!   determined parameter, a material or section property, a tabulated value
//!   or a value taken from the analysis;
//! * expressions use `·`, `/`, `+`, `−`, `²`, `^`, `√(…)`, `π`, `min(…)` and
//!   `max(…)`, with `{symbol}` placeholders for every input;
//! * values are SI (N, m, Pa); unbounded quantities (e.g. Mcr of a section
//!   that cannot buckle laterally) are explained in a note instead.

use crate::steel::en1993::buckling::{BucklingCurve, C1Method, MomentDiagram, flexural_curves, ltb_curve};
use crate::steel::en1993::check::{Ec3Classes, MemberDetail, span_containing};
use crate::steel::en1993::classify::{Ec3Classification, PartClass, PartKind, SectionClass};
use crate::steel::en1993::effective::{EffectiveProperties, k_sigma_outstand_root, k_sigma_outstand_tip};
use crate::steel::en1993::params::{Ec3Params, HollowSectionProcess, LtbMethod};
use crate::steel::en1993::resistance::{SectionCheck, SectionResistance, shear_area_moduli};
use crate::steel::section::{SteelSection, SteelShape};
use crate::common::trace::{CheckTrace, Comparison, TraceSection, TraceUnit as U};
use keystone_solver::FrameResult;

mod classification;
mod cross_section;
mod flexural;
mod lateral_torsional;
mod interaction;

use classification::*;
use cross_section::*;
use flexural::*;
use lateral_torsional::*;
use interaction::*;

/// Everything the sheet shows for one point.
pub(crate) struct PointInput<'a> {
    pub title: String,
    /// Result source, side and station in words.
    pub location: String,
    pub sec: &'a SteelSection,
    pub params: &'a Ec3Params,
    pub classes: &'a Ec3Classes,
    pub eff: Option<&'a EffectiveProperties>,
    pub length: f64,
    pub fr: &'a FrameResult,
    pub station: f64,
    /// [P, V2, V3, T, M2, M3] at the station.
    pub forces: [f64; 6],
    /// Classification for the actions at the station.
    pub classification: &'a Ec3Classification,
    pub res: &'a SectionResistance,
    pub check: &'a SectionCheck,
    pub member: &'a MemberDetail,
    /// Wy and Wz of the class under the segment design actions (6.3.3).
    pub member_w: (f64, f64),
}

const D: U = U::Dimensionless;

fn clause(c: &str) -> String {
    if c.is_empty() || c.starts_with("EN ") || c.starts_with("NCCI ") {
        c.to_string()
    } else {
        format!("EN 1993-1-1 {c}")
    }
}

/// Section builder that keeps the trace free of non-finite numbers (which do
/// not survive JSON) and prefixes clause references with the standard.
struct Sheet {
    s: TraceSection,
}

impl Sheet {
    fn new(heading: &str) -> Self {
        Self {
            s: TraceSection {
                heading: heading.into(),
                steps: Vec::new(),
            },
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn val(
        &mut self,
        c: &str,
        title: &str,
        symbol: &str,
        expression: &str,
        inputs: &[(&str, f64, U)],
        value: f64,
        unit: U,
    ) -> f64 {
        if value.is_finite() && inputs.iter().all(|i| i.1.is_finite()) {
            self.s
                .value(&clause(c), title, symbol, expression, inputs, value, unit);
        } else if value.is_finite() {
            // An unbounded input with a finite result: record the result as given.
            self.s
                .value(&clause(c), title, symbol, "", &[], value, unit);
        } else {
            self.note(format!("{title}: {symbol} is unbounded."));
        }
        value
    }

    fn given(&mut self, c: &str, title: &str, symbol: &str, value: f64, unit: U) -> f64 {
        self.val(c, title, symbol, "", &[], value, unit)
    }

    /// num/den as a value step, `value` being the engine's ratio.
    fn quotient(
        &mut self,
        c: &str,
        title: &str,
        symbol: &str,
        num: (&str, f64, U),
        den: (&str, f64, U),
        value: f64,
    ) -> f64 {
        if den.1 > 0.0 {
            let expr = format!("{{{}}}/{{{}}}", num.0, den.0);
            self.val(c, title, symbol, &expr, &[num, den], value, D)
        } else {
            self.given(c, title, symbol, value, D)
        }
    }

    fn check(&mut self, c: &str, title: &str, symbol: &str, value: f64) -> bool {
        let v = if value.is_finite() { value } else { f64::MAX };
        if !value.is_finite() {
            self.note(format!("{title}: the ratio is unbounded (no resistance)."));
        }
        self.s
            .check(&clause(c), title, symbol, v, Comparison::LessOrEqual, 1.0)
    }

    fn note(&mut self, text: impl Into<String>) {
        self.s.note(text);
    }
}

fn kn(v: f64) -> String {
    format!("{:.2} kN", v / 1e3)
}

fn knm(v: f64) -> String {
    format!("{:.2} kN·m", v / 1e3)
}

/// Section modulus and area symbols for a class.
fn names(class: SectionClass) -> (&'static str, &'static str, &'static str) {
    match class {
        SectionClass::Class1 | SectionClass::Class2 => ("Wpl,y", "Wpl,z", "A"),
        SectionClass::Class3 => ("Wel,y", "Wel,z", "A"),
        SectionClass::Class4 => ("Weff,y", "Weff,z", "Aeff"),
    }
}

/// Builds the trace for one point.
pub(crate) fn build(p: &PointInput) -> CheckTrace {
    let mut t = CheckTrace::for_edition(crate::steel::en1993::EDITION, p.title.clone());
    t.sections.push(basis(p));
    t.sections.push(properties(p));
    t.sections.push(forces(p));
    t.sections.push(classification(p));
    t.sections.push(cross_section(p));
    t.sections.push(flexural(p));
    t.sections.push(lateral_torsional(p));
    t.sections.push(interaction(p));
    t.sections.push(result(p));
    t
}

fn basis(p: &PointInput) -> TraceSection {
    let pr = p.params;
    let mut s = Sheet::new("Design basis and nationally determined parameters");
    s.note(format!("Point checked: {}.", p.location));
    s.note(
        "Values are recorded in SI units (N, m, Pa). Axis y-y is the major axis \
         (Keystone local 3, M3) and z-z the minor axis (local 2, M2); NEd is positive in \
         compression.",
    );
    s.given(
        "6.1(1)",
        "Partial factor, cross-sections (NDP)",
        "γM0",
        pr.gamma_m0,
        D,
    );
    s.given(
        "6.1(1)",
        "Partial factor, member instability (NDP)",
        "γM1",
        pr.gamma_m1,
        D,
    );
    s.given(
        "6.1(1)",
        "Partial factor, net section fracture (NDP)",
        "γM2",
        pr.gamma_m2,
        D,
    );
    s.given(
        "6.2.6(3)",
        "Shear area factor η (EN 1993-1-5 5.1(2) NDP)",
        "η",
        pr.shear_eta,
        D,
    );
    s.note(format!(
        "Lateral-torsional buckling method (NDP choice): {}.",
        pr.ltb_method.label()
    ));
    s.given(
        "6.3.2.3(1)",
        "Plateau slenderness λ̄LT,0 (NDP; also the 6.3.2.2(4) limit)",
        "λ̄LT,0",
        pr.lambda_lt_0,
        D,
    );
    if pr.ltb_method == LtbMethod::RolledSections {
        s.given("6.3.2.3(1)", "Factor β (NDP)", "β", pr.beta_lt, D);
        s.note(if pr.ltb_f_modification {
            "The modification factor f of 6.3.2.3(2) is applied (NDP choice)."
        } else {
            "The modification factor f of 6.3.2.3(2) is not applied (f = 1, NDP choice)."
        });
    }
    s.given("6.3.1.3", "Buckling length factor y-y", "ky", pr.k33, D);
    s.given("6.3.1.3", "Buckling length factor z-z", "kz", pr.k22, D);
    s.given(
        "6.3.2.2",
        "Length factor for LTB and torsion",
        "kLT",
        pr.kz,
        D,
    );
    s.given("", "Member length", "L", p.length, U::Length);
    s.s
}

fn properties(p: &PointInput) -> TraceSection {
    let sec = p.sec;
    let pp = &sec.props;
    let mut s = Sheet::new("Material, ε and section properties");
    s.given("3.2.1", "Yield strength", "fy", sec.fy, U::Stress);
    if sec.fu > 0.0 {
        s.given("3.2.1", "Ultimate strength", "fu", sec.fu, U::Stress);
    }
    s.given("3.2.6", "Modulus of elasticity", "E", sec.e, U::Stress);
    s.given("3.2.6", "Shear modulus", "G", sec.g, U::Stress);
    s.val(
        "5.5.2, Table 5.2",
        "Material factor",
        "ε",
        "√({235 MPa}/{fy})",
        &[("235 MPa", 235.0e6, U::Stress), ("fy", sec.fy, U::Stress)],
        p.classification.epsilon,
        D,
    );
    s.note(
        "Gross properties from the plate model of the shape (root fillets not modelled, r = 0).",
    );
    match sec.shape {
        SteelShape::I { d, bf, tf, tw } | SteelShape::Channel { d, bf, tf, tw } => {
            s.given("", "Depth", "h", d, U::Length);
            s.given("", "Flange width", "b", bf, U::Length);
            s.given("", "Flange thickness", "tf", tf, U::Length);
            s.given("", "Web thickness", "tw", tw, U::Length);
            s.val(
                "",
                "Web depth between flanges",
                "hw",
                "{h} − 2·{tf}",
                &[("h", d, U::Length), ("tf", tf, U::Length)],
                d - 2.0 * tf,
                U::Length,
            );
        }
        SteelShape::Tube { d, b, tf, tw, r } => {
            s.given("", "Depth (along local 2)", "h", d, U::Length);
            s.given("", "Width (along local 3)", "b", b, U::Length);
            s.given(
                "",
                "Thickness of the walls parallel to y-y",
                "tf",
                tf,
                U::Length,
            );
            s.given(
                "",
                "Thickness of the walls parallel to z-z",
                "tw",
                tw,
                U::Length,
            );
            if r > 0.0 {
                s.given("", "Outside corner radius", "ro", r, U::Length);
            }
        }
        SteelShape::Pipe { od, t } => {
            s.given("", "Outside diameter", "d", od, U::Length);
            s.given("", "Wall thickness", "t", t, U::Length);
        }
        SteelShape::Bar { d, b } => {
            s.given("", "Depth", "h", d, U::Length);
            s.given("", "Width", "b", b, U::Length);
        }
        SteelShape::Rod { d } => {
            s.given("", "Diameter", "d", d, U::Length);
        }
        SteelShape::Angle { .. } | SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. } => {
            s.note("Angles and tees are not covered by the EN 1993-1-1 checks.");
        }
    }
    s.given("", "Area", "A", pp.area, U::Area);
    s.given("", "Second moment of area y-y", "Iy", pp.i33, U::Inertia);
    s.given("", "Second moment of area z-z", "Iz", pp.i22, U::Inertia);
    s.given("", "Torsion constant", "It", pp.torsion, U::Inertia);
    if sec.cw > 0.0 {
        s.given("", "Warping constant", "Iw", sec.cw, U::Warping);
    }
    s.given(
        "",
        "Elastic modulus y-y",
        "Wel,y",
        pp.s33,
        U::SectionModulus,
    );
    s.given(
        "",
        "Elastic modulus z-z",
        "Wel,z",
        pp.s22,
        U::SectionModulus,
    );
    s.given(
        "",
        "Plastic modulus y-y",
        "Wpl,y",
        pp.z33,
        U::SectionModulus,
    );
    s.given(
        "",
        "Plastic modulus z-z",
        "Wpl,z",
        pp.z22,
        U::SectionModulus,
    );
    if let Some(e) = p.eff {
        s.note(
            "Class 4 effective properties (EN 1993-1-5 4.4): Aeff for uniform compression and \
             Weff for pure bending about each axis, found separately (6.2.2.5(4)).",
        );
        for r in &e.reductions {
            let lp = s.val(
                "EN 1993-1-5 4.4(2)",
                &format!("Plate slenderness, {}", r.element),
                "λ̄p",
                "({b̄}/{t})/(28.4·{ε}·√({kσ}))",
                &[
                    ("b̄", r.width, U::Length),
                    ("t", r.thickness, U::Length),
                    ("ε", p.classification.epsilon, D),
                    ("kσ", r.k_sigma, D),
                ],
                r.lambda_p,
                D,
            );
            s.given(
                "EN 1993-1-5 4.4",
                &format!(
                    "Reduction factor, {} (ψ = {:.3}, λ̄p = {:.3})",
                    r.element, r.psi, lp
                ),
                "ρ",
                r.rho,
                D,
            );
        }
        s.given("6.2.2.5", "Effective area", "Aeff", e.aeff, U::Area);
        s.given(
            "6.2.2.5",
            "Effective modulus y-y",
            "Weff,y",
            e.weff_y,
            U::SectionModulus,
        );
        s.given(
            "6.2.2.5",
            "Effective modulus z-z",
            "Weff,z",
            e.weff_z,
            U::SectionModulus,
        );
    }
    s.s
}

fn forces(p: &PointInput) -> TraceSection {
    let f = p.forces;
    let mut s = Sheet::new("Design forces at the point");
    s.note(format!("Analysis results at {}.", p.location));
    s.val(
        "",
        "Axial force (compression positive)",
        "NEd",
        "−{P}",
        &[("P", f[0], U::Force)],
        0.0 - f[0],
        U::Force,
    );
    s.val(
        "",
        "Moment about y-y",
        "My,Ed",
        "{M3}",
        &[("M3", f[5], U::Moment)],
        f[5],
        U::Moment,
    );
    s.val(
        "",
        "Moment about z-z",
        "Mz,Ed",
        "{M2}",
        &[("M2", f[4], U::Moment)],
        f[4],
        U::Moment,
    );
    s.val(
        "",
        "Shear along z (parallel to the web)",
        "Vz,Ed",
        "{V2}",
        &[("V2", f[1], U::Force)],
        f[1],
        U::Force,
    );
    s.val(
        "",
        "Shear along y",
        "Vy,Ed",
        "{V3}",
        &[("V3", f[2], U::Force)],
        f[2],
        U::Force,
    );
    if (p.member.point.station - p.station).abs() > 1e-9 * p.length.max(1.0) {
        s.note(format!(
            "The member verification uses the largest actions of its restraint segment, whose \
             representative point is x = {:.3} m.",
            p.member.point.station
        ));
    }
    if f[3] != 0.0 {
        s.given(
            "6.2.7",
            "Torsional moment (not checked)",
            "TEd",
            f[3],
            U::Moment,
        );
        s.note("Torsion is reported but not verified (6.2.7 is not implemented).");
    }
    s.s
}

fn result(p: &PointInput) -> TraceSection {
    let mut s = Sheet::new("Result at this point");
    let (u2, u3) = (p.check.ratio, p.member.ratio);
    let u = u2.max(u3);
    s.val(
        "6.2, 6.3",
        "Utilisation at this point",
        "u",
        "max({u6.2}, {u6.3})",
        &[("u6.2", u2, D), ("u6.3", u3, D)],
        u,
        D,
    );
    s.note(format!(
        "Governing: {} ({:.4}).",
        if u3 > u2 {
            &p.member.point.check
        } else {
            &p.check.clause
        },
        u
    ));
    s.check("6.2, 6.3", "Overall verification at this point", "u", u);
    s.s
}
