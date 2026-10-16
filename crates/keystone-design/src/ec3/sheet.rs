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

use crate::ec3::buckling::{BucklingCurve, C1Method, MomentDiagram, flexural_curves, ltb_curve};
use crate::ec3::check::{Ec3Classes, MemberDetail, span_containing};
use crate::ec3::classify::{Ec3Classification, PartClass, PartKind, SectionClass};
use crate::ec3::effective::{EffectiveProperties, k_sigma_outstand_root, k_sigma_outstand_tip};
use crate::ec3::params::{Ec3Params, HollowSectionProcess, LtbMethod};
use crate::ec3::resistance::{SectionCheck, SectionResistance, shear_area_moduli};
use crate::section::{SteelSection, SteelShape};
use crate::trace::{CheckTrace, Comparison, TraceSection, TraceUnit as U};
use keystone_solver::FrameResult;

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
    let mut t = CheckTrace::new(p.title.clone());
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
        SteelShape::Tube { d, b, tf, tw } => {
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

/// Classification width and thickness of a part.
fn part_geometry(sec: &SteelSection, part: &PartClass) -> Option<(f64, f64)> {
    match (sec.shape, part.element) {
        (SteelShape::I { bf, tf, tw, .. }, "flange outstand") => Some(((bf - tw) / 2.0, tf)),
        (SteelShape::Channel { bf, tf, tw, .. }, "flange outstand") => Some((bf - tw, tf)),
        (SteelShape::I { d, tf, tw, .. } | SteelShape::Channel { d, tf, tw, .. }, "web") => {
            Some((d - 2.0 * tf, tw))
        }
        (SteelShape::Tube { tf, .. }, "flange") => Some((sec.tube_flats().0, tf)),
        (SteelShape::Tube { tw, .. }, "web") => Some((sec.tube_flats().1, tw)),
        (SteelShape::Pipe { od, t }, "wall") => Some((od, t)),
        _ => None,
    }
}

fn classification(p: &PointInput) -> TraceSection {
    let c = p.classification;
    let eps = c.epsilon;
    let mut s = Sheet::new("Cross-section classification (5.5, Table 5.2)");
    s.note(
        "Parts are classified for the combination of NEd, My,Ed and Mz,Ed at this point. \
         Internal parts use the plastic compressed fraction α (from the plastic neutral axis \
         of the section loaded in proportion to the actions) for the class 1 and 2 limits and \
         the elastic stress ratio ψ for the class 3 limit; outstands use kσ of EN 1993-1-5 \
         Table 4.2 when the stress varies. The least favourable sign of each moment is kept.",
    );
    if c.parts.is_empty() {
        s.note(match p.sec.shape {
            SteelShape::Bar { .. } | SteelShape::Rod { .. } => {
                "Solid section: no local buckling, Class 1."
            }
            _ => "No part is in compression at this point: Class 1.",
        });
    }
    let eps_in = ("ε", eps, D);
    for part in &c.parts {
        let el = part.element;
        let ct_sym = if part.kind == PartKind::CircularHollow {
            "d/t"
        } else {
            "c/t"
        };
        match part_geometry(p.sec, part) {
            Some((w, th)) => {
                let wsym = if part.kind == PartKind::CircularHollow {
                    "d"
                } else {
                    "c"
                };
                let expr = format!("{{{wsym}}}/{{t}}");
                s.val(
                    "Table 5.2",
                    &format!("Slenderness of the {el}"),
                    ct_sym,
                    &expr,
                    &[(wsym, w, U::Length), ("t", th, U::Length)],
                    part.c_t,
                    D,
                );
            }
            None => {
                s.given(
                    "Table 5.2",
                    &format!("Slenderness of the {el}"),
                    ct_sym,
                    part.c_t,
                    D,
                );
            }
        }
        let [l1, l2, l3] = part.limits;
        match part.kind {
            PartKind::Internal => {
                s.given(
                    "Table 5.2",
                    &format!("Plastic compressed fraction of the {el}"),
                    "α",
                    part.alpha,
                    D,
                );
                s.given(
                    "Table 5.2",
                    &format!("Elastic stress ratio of the {el}"),
                    "ψ",
                    part.psi,
                    D,
                );
                let a_in = ("α", part.alpha, D);
                if part.alpha > 0.5 {
                    s.val(
                        "Table 5.2",
                        "Class 1 limit (α > 0.5)",
                        "limit 1",
                        "396·{ε}/(13·{α} − 1)",
                        &[eps_in, a_in],
                        l1,
                        D,
                    );
                    s.val(
                        "Table 5.2",
                        "Class 2 limit (α > 0.5)",
                        "limit 2",
                        "456·{ε}/(13·{α} − 1)",
                        &[eps_in, a_in],
                        l2,
                        D,
                    );
                } else {
                    s.val(
                        "Table 5.2",
                        "Class 1 limit (α ≤ 0.5)",
                        "limit 1",
                        "36·{ε}/{α}",
                        &[eps_in, a_in],
                        l1,
                        D,
                    );
                    s.val(
                        "Table 5.2",
                        "Class 2 limit (α ≤ 0.5)",
                        "limit 2",
                        "41.5·{ε}/{α}",
                        &[eps_in, a_in],
                        l2,
                        D,
                    );
                }
                let psi_in = ("ψ", part.psi, D);
                if part.psi > -1.0 {
                    s.val(
                        "Table 5.2",
                        "Class 3 limit (ψ > −1)",
                        "limit 3",
                        "42·{ε}/(0.67 + 0.33·{ψ})",
                        &[eps_in, psi_in],
                        l3,
                        D,
                    );
                } else {
                    s.val(
                        "Table 5.2",
                        "Class 3 limit (ψ ≤ −1)",
                        "limit 3",
                        "62·{ε}·(1 − {ψ})·√(−{ψ})",
                        &[eps_in, psi_in],
                        l3,
                        D,
                    );
                }
            }
            PartKind::Outstand => {
                s.val(
                    "Table 5.2",
                    "Class 1 limit (outstand)",
                    "limit 1",
                    "9·{ε}",
                    &[eps_in],
                    l1,
                    D,
                );
                s.val(
                    "Table 5.2",
                    "Class 2 limit (outstand)",
                    "limit 2",
                    "10·{ε}",
                    &[eps_in],
                    l2,
                    D,
                );
                if (l3 - 14.0 * eps).abs() <= 1e-12 * l3 {
                    s.note(format!("The {el} is in uniform compression (ψ = 1)."));
                    s.val(
                        "Table 5.2",
                        "Class 3 limit (uniform compression)",
                        "limit 3",
                        "14·{ε}",
                        &[eps_in],
                        l3,
                        D,
                    );
                } else {
                    let (k_tip, k_root) = (
                        k_sigma_outstand_tip(part.psi),
                        k_sigma_outstand_root(part.psi),
                    );
                    let tip = (21.0 * eps * k_tip.sqrt() - l3).abs()
                        <= (21.0 * eps * k_root.sqrt() - l3).abs();
                    let k = if tip { k_tip } else { k_root };
                    s.note(format!(
                        "Stress varies across the {el} (ψ = {:.3}); the larger compression is at the {} edge, \
                         so kσ comes from EN 1993-1-5 Table 4.2 for that case.",
                        part.psi,
                        if tip { "free" } else { "supported" }
                    ));
                    s.given("EN 1993-1-5 Table 4.2", "Buckling factor", "kσ", k, D);
                    s.val(
                        "Table 5.2",
                        "Class 3 limit (stress gradient)",
                        "limit 3",
                        "21·{ε}·√({kσ})",
                        &[eps_in, ("kσ", k, D)],
                        l3,
                        D,
                    );
                }
            }
            PartKind::CircularHollow => {
                s.val(
                    "Table 5.2",
                    "Class 1 limit (CHS)",
                    "limit 1",
                    "50·{ε}²",
                    &[eps_in],
                    l1,
                    D,
                );
                s.val(
                    "Table 5.2",
                    "Class 2 limit (CHS)",
                    "limit 2",
                    "70·{ε}²",
                    &[eps_in],
                    l2,
                    D,
                );
                s.val(
                    "Table 5.2",
                    "Class 3 limit (CHS)",
                    "limit 3",
                    "90·{ε}²",
                    &[eps_in],
                    l3,
                    D,
                );
            }
        }
        let r = part.c_t;
        let why = match part.class {
            SectionClass::Class1 => format!("{ct_sym} = {r:.2} ≤ {l1:.2}"),
            SectionClass::Class2 => format!("{l1:.2} < {ct_sym} = {r:.2} ≤ {l2:.2}"),
            SectionClass::Class3 => format!("{l2:.2} < {ct_sym} = {r:.2} ≤ {l3:.2}"),
            SectionClass::Class4 => format!("{ct_sym} = {r:.2} > {l3:.2}"),
        };
        s.note(format!("{el}: {why} → {}.", part.class.label()));
    }
    s.note(format!(
        "Section class at this point: {} (the least favourable compression part, 5.5.2(6)).",
        c.class.label()
    ));
    let k = p.classes;
    s.note(format!(
        "Classes under single actions: compression {}, bending y-y {}, bending z-z {}. The \
         class in pure bending about y-y fixes Wy for lateral-torsional buckling; the class \
         under the segment design actions is used in 6.3.3.",
        k.compression.class.label(),
        k.bending_y.class.label(),
        k.bending_z.class.label()
    ));
    s.s
}

fn shear_area(s: &mut Sheet, p: &PointInput) {
    let sec = p.sec;
    let a = ("A", sec.props.area, U::Area);
    let eta = ("η", p.params.shear_eta, D);
    let res = p.res;
    let c = "6.2.6(3)";
    match sec.shape {
        SteelShape::I { d, bf, tf, tw } => {
            let hw = ("hw", d - 2.0 * tf, U::Length);
            let (b, tf_, tw_) = (
                ("b", bf, U::Length),
                ("tf", tf, U::Length),
                ("tw", tw, U::Length),
            );
            s.note("Rolled I/H section with r = 0: shear area for Vz from 6.2.6(3)(a); for Vy the two flanges.");
            s.val(
                c,
                "Shear area for Vz",
                "Av,z",
                "max({A} − 2·{b}·{tf} + {tw}·{tf}, {η}·{hw}·{tw})",
                &[a, b, tf_, tw_, eta, hw],
                res.av_2,
                U::Area,
            );
            s.val(
                c,
                "Shear area for Vy",
                "Av,y",
                "{A} − {hw}·{tw}",
                &[a, hw, tw_],
                res.av_3,
                U::Area,
            );
        }
        SteelShape::Channel { d, bf, tf, tw } => {
            let hw = ("hw", d - 2.0 * tf, U::Length);
            let (b, tf_, tw_) = (
                ("b", bf, U::Length),
                ("tf", tf, U::Length),
                ("tw", tw, U::Length),
            );
            s.note("Rolled channel with r = 0: shear area for Vz from 6.2.6(3)(b); for Vy the two flanges.");
            s.val(
                c,
                "Shear area for Vz",
                "Av,z",
                "{A} − 2·{b}·{tf} + {tw}·{tf}",
                &[a, b, tf_, tw_],
                res.av_2,
                U::Area,
            );
            s.val(
                c,
                "Shear area for Vy",
                "Av,y",
                "{A} − {hw}·{tw}",
                &[a, hw, tw_],
                res.av_3,
                U::Area,
            );
        }
        SteelShape::Tube { d, b, tf, tw } => {
            let (h_, b_) = (("h", d, U::Length), ("b", b, U::Length));
            if (tf - tw).abs() <= 1e-9 * tf.max(tw) {
                s.note("RHS of uniform thickness: 6.2.6(3)(f).");
                s.val(
                    c,
                    "Shear area for Vz",
                    "Av,z",
                    "{A}·{h}/({b} + {h})",
                    &[a, h_, b_],
                    res.av_2,
                    U::Area,
                );
                s.val(
                    c,
                    "Shear area for Vy",
                    "Av,y",
                    "{A}·{b}/({b} + {h})",
                    &[a, h_, b_],
                    res.av_3,
                    U::Area,
                );
            } else {
                let hw = ("hw", d - 2.0 * tf, U::Length);
                let tw_ = ("tw", tw, U::Length);
                s.note("RHS with unequal walls: the webs carry Vz, the rest of the section Vy.");
                s.val(
                    c,
                    "Shear area for Vz",
                    "Av,z",
                    "{η}·2·{hw}·{tw}",
                    &[eta, hw, tw_],
                    res.av_2,
                    U::Area,
                );
                s.val(
                    c,
                    "Shear area for Vy",
                    "Av,y",
                    "max({A} − 2·{hw}·{tw}, 0)",
                    &[a, hw, tw_],
                    res.av_3,
                    U::Area,
                );
            }
        }
        SteelShape::Pipe { .. } => {
            s.note("Circular hollow section: 6.2.6(3)(g).");
            s.val(
                c,
                "Shear area for Vz",
                "Av,z",
                "2·{A}/π",
                &[a],
                res.av_2,
                U::Area,
            );
            s.val(
                c,
                "Shear area for Vy",
                "Av,y",
                "2·{A}/π",
                &[a],
                res.av_3,
                U::Area,
            );
        }
        SteelShape::Angle { .. } | SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. } => {
            s.note("Angles and tees are not covered by the EN 1993-1-1 checks.");
        }
        SteelShape::Bar { .. } | SteelShape::Rod { .. } => {
            s.note("Solid section: the whole area is effective in shear (6.2.6(3)(i)).");
            s.val(
                c,
                "Shear area for Vz",
                "Av,z",
                "{A}",
                &[a],
                res.av_2,
                U::Area,
            );
            s.val(
                c,
                "Shear area for Vy",
                "Av,y",
                "{A}",
                &[a],
                res.av_3,
                U::Area,
            );
        }
    }
    // 6.2.6(6) scope: no shear buckling check needed.
    let webs: Vec<(&str, f64, f64)> = match sec.shape {
        SteelShape::I { d, tf, tw, .. } | SteelShape::Channel { d, tf, tw, .. } => {
            vec![("web", d - 2.0 * tf, tw)]
        }
        SteelShape::Tube { d, b, tf, tw } => {
            vec![("webs", d - 2.0 * tf, tw), ("flanges", b - 2.0 * tw, tf)]
        }
        _ => Vec::new(),
    };
    if !webs.is_empty() {
        let eps = p.classification.epsilon;
        let lim = s.val(
            "6.2.6(6)",
            "Web slenderness below which shear buckling is not checked",
            "72ε/η",
            "72·{ε}/{η}",
            &[("ε", eps, D), eta],
            72.0 * eps / p.params.shear_eta,
            D,
        );
        for (name, h, t) in webs {
            let r = s.val(
                "6.2.6(6)",
                &format!("Slenderness of the {name}"),
                "hw/t",
                "{hw}/{t}",
                &[("hw", h, U::Length), ("t", t, U::Length)],
                h / t,
                D,
            );
            s.note(format!(
                "{name}: hw/t = {r:.2} ≤ {lim:.2}, so no shear buckling verification is needed."
            ));
        }
    }
}

fn cross_section(p: &PointInput) -> TraceSection {
    let sec = p.sec;
    let pr = p.params;
    let res = p.res;
    let chk = p.check;
    let f = p.forces;
    let n_ed = -f[0];
    let (my, mz) = (f[5].abs(), f[4].abs());
    let (v2, v3) = (f[1].abs(), f[2].abs());
    let class = res.class;
    let plastic = class.is_plastic();
    let (wy_s, wz_s, a_s) = names(class);
    let a = sec.props.area;
    let fy = ("fy", sec.fy, U::Stress);
    let gm0 = ("γM0", pr.gamma_m0, D);
    let mut s = Sheet::new("Cross-section resistance (6.2)");
    s.note(format!(
        "{} cross-section: {}.",
        class.label(),
        match class {
            SectionClass::Class1 | SectionClass::Class2 => "plastic resistances (Wpl)",
            SectionClass::Class3 => "elastic resistances (Wel)",
            SectionClass::Class4 => "effective-section resistances (Aeff, Weff)",
        }
    ));
    // Axial.
    let npl = s.val(
        "6.2.3(2)",
        "Plastic resistance of the gross section (6.6)",
        "Npl,Rd",
        "{A}·{fy}/{γM0}",
        &[("A", a, U::Area), fy, gm0],
        res.npl_rd,
        U::Force,
    );
    if n_ed > 0.0 {
        let expr = format!("{{{a_s}}}·{{fy}}/{{γM0}}");
        let eq = if class == SectionClass::Class4 {
            "(6.11)"
        } else {
            "(6.10)"
        };
        s.val(
            "6.2.4(2)",
            &format!("Compression resistance {eq}"),
            "Nc,Rd",
            &expr,
            &[(a_s, res.area_c, U::Area), fy, gm0],
            res.nc_rd,
            U::Force,
        );
        s.quotient(
            "6.2.4(1)",
            "Compression ratio (6.9)",
            "NEd/Nc,Rd",
            ("NEd", n_ed, U::Force),
            ("Nc,Rd", res.nc_rd, U::Force),
            chk.axial,
        );
        s.check("6.2.4(1)", "Compression (6.9)", "NEd/Nc,Rd", chk.axial);
    } else if n_ed < 0.0 {
        if sec.fu > 0.0 {
            s.val(
                "6.2.3(2)",
                "Net area",
                "Anet",
                "{Anet/A}·{A}",
                &[("Anet/A", pr.net_area_ratio, D), ("A", a, U::Area)],
                pr.net_area_ratio * a,
                U::Area,
            );
            s.val(
                "6.2.3(2)",
                "Ultimate resistance of the net section (6.7)",
                "Nu,Rd",
                "0.9·{Anet}·{fu}/{γM2}",
                &[
                    ("Anet", pr.net_area_ratio * a, U::Area),
                    ("fu", sec.fu, U::Stress),
                    ("γM2", pr.gamma_m2, D),
                ],
                res.nu_rd,
                U::Force,
            );
            s.val(
                "6.2.3(2)",
                "Tension resistance",
                "Nt,Rd",
                "min({Npl,Rd}, {Nu,Rd})",
                &[("Npl,Rd", npl, U::Force), ("Nu,Rd", res.nu_rd, U::Force)],
                res.nt_rd,
                U::Force,
            );
        } else {
            s.note("No ultimate strength fu given: the net-section check (6.7) is skipped and Nt,Rd = Npl,Rd.");
            s.given(
                "6.2.3(2)",
                "Tension resistance",
                "Nt,Rd",
                res.nt_rd,
                U::Force,
            );
        }
        s.quotient(
            "6.2.3(1)",
            "Tension ratio (6.5)",
            "NEd/Nt,Rd",
            ("|NEd|", -n_ed, U::Force),
            ("Nt,Rd", res.nt_rd, U::Force),
            chk.axial,
        );
        s.check("6.2.3(1)", "Tension (6.5)", "NEd/Nt,Rd", chk.axial);
    } else {
        s.note("No axial force at this point.");
    }
    // Bending.
    let eqb = match class {
        SectionClass::Class1 | SectionClass::Class2 => "(6.13)",
        SectionClass::Class3 => "(6.14)",
        SectionClass::Class4 => "(6.15)",
    };
    let exy = format!("{{{wy_s}}}·{{fy}}/{{γM0}}");
    let exz = format!("{{{wz_s}}}·{{fy}}/{{γM0}}");
    s.val(
        "6.2.5(2)",
        &format!("Bending resistance y-y {eqb}"),
        "Mc,y,Rd",
        &exy,
        &[(wy_s, res.w_y, U::SectionModulus), fy, gm0],
        res.mc_y_rd,
        U::Moment,
    );
    s.val(
        "6.2.5(2)",
        &format!("Bending resistance z-z {eqb}"),
        "Mc,z,Rd",
        &exz,
        &[(wz_s, res.w_z, U::SectionModulus), fy, gm0],
        res.mc_z_rd,
        U::Moment,
    );
    // Shear.
    shear_area(&mut s, p);
    let ev = "{Av}·{fy}/(√(3)·{γM0})";
    s.val(
        "6.2.6(2)",
        "Plastic shear resistance for Vz (6.18)",
        "Vpl,z,Rd",
        ev,
        &[("Av", res.av_2, U::Area), fy, gm0],
        res.vpl_2_rd,
        U::Force,
    );
    s.val(
        "6.2.6(2)",
        "Plastic shear resistance for Vy (6.18)",
        "Vpl,y,Rd",
        ev,
        &[("Av", res.av_3, U::Area), fy, gm0],
        res.vpl_3_rd,
        U::Force,
    );
    s.quotient(
        "6.2.6(1)",
        "Shear ratio z (6.17)",
        "Vz,Ed/Vpl,z,Rd",
        ("Vz,Ed", v2, U::Force),
        ("Vpl,z,Rd", res.vpl_2_rd, U::Force),
        chk.shear_2,
    );
    s.check("6.2.6(1)", "Shear Vz (6.17)", "Vz,Ed/Vpl,z,Rd", chk.shear_2);
    s.quotient(
        "6.2.6(1)",
        "Shear ratio y (6.17)",
        "Vy,Ed/Vpl,y,Rd",
        ("Vy,Ed", v3, U::Force),
        ("Vpl,y,Rd", res.vpl_3_rd, U::Force),
        chk.shear_3,
    );
    s.check("6.2.6(1)", "Shear Vy (6.17)", "Vy,Ed/Vpl,y,Rd", chk.shear_3);

    // 6.2.8 bending and shear.
    let (wv_y, wv_z) = shear_area_moduli(sec, plastic, res.w_y, res.w_z);
    let fy_m0 = sec.fy / pr.gamma_m0;
    for (dir, axis, u, rho, w, wv, mc, mv, wname) in [
        (
            "z",
            "y",
            chk.shear_2,
            chk.rho_2,
            res.w_y,
            wv_y,
            res.mc_y_rd,
            chk.mv_y_rd,
            wy_s,
        ),
        (
            "y",
            "z",
            chk.shear_3,
            chk.rho_3,
            res.w_z,
            wv_z,
            res.mc_z_rd,
            chk.mv_z_rd,
            wz_s,
        ),
    ] {
        let mv_sym = format!("M{axis},V,Rd");
        if rho == 0.0 {
            s.note(format!(
                "V{dir},Ed = {:.3}·Vpl,{dir},Rd ≤ 0.5·Vpl,{dir},Rd: no reduction of the bending \
                 resistance about {axis}-{axis} for shear (6.2.8(2)), ρ{dir} = 0, {mv_sym} = Mc,{axis},Rd.",
                u
            ));
            s.val(
                "6.2.8(2)",
                &format!("Bending resistance {axis}-{axis} with shear"),
                &mv_sym,
                &format!("{{Mc,{axis},Rd}}"),
                &[(&format!("Mc,{axis},Rd"), mc, U::Moment)],
                mv,
                U::Moment,
            );
        } else {
            let rsym = format!("ρ{dir}");
            let ratio_sym = format!("V{dir},Ed/Vpl,{dir},Rd");
            s.note(format!("V{dir},Ed exceeds half of Vpl,{dir},Rd: the yield strength of the shear area is reduced to (1 − ρ)·fy (6.2.8(3))."));
            let rexpr = format!("min((2·{{{ratio_sym}}} − 1)², 1)");
            s.val(
                "6.2.8(3)",
                "Shear reduction factor",
                &rsym,
                &rexpr,
                &[(&ratio_sym, u, D)],
                rho,
                D,
            );
            let wvs = format!("Wv,{axis}");
            s.given(
                "6.2.8(5)",
                &format!("Part of {wname} provided by the shear area"),
                &wvs,
                wv,
                U::SectionModulus,
            );
            let mexpr = format!("({{{wname}}} − {{{rsym}}}·{{{wvs}}})·{{fy}}/{{γM0}}");
            s.val(
                "6.2.8(5)",
                &format!("Bending resistance {axis}-{axis} reduced for shear"),
                &mv_sym,
                &mexpr,
                &[
                    (wname, w, U::SectionModulus),
                    (&rsym, rho, D),
                    (&wvs, wv, U::SectionModulus),
                    fy,
                    gm0,
                ],
                mv,
                U::Moment,
            );
        }
    }

    // 6.2.9 / 6.2.10 axial ratio n.
    let area_n = if n_ed > 0.0 { res.area_c } else { a };
    let area_sym = if n_ed > 0.0 { a_s } else { "A" };
    let n_area = (area_n - chk.rho_2 * res.av_2 - chk.rho_3 * res.av_3).max(0.0);
    let n_rd_v = n_area * fy_m0;
    let n = if n_ed == 0.0 {
        0.0
    } else {
        n_ed.abs() / n_rd_v
    };
    if n_ed != 0.0 {
        if chk.rho_2 > 0.0 || chk.rho_3 > 0.0 {
            s.note("High shear: the axial resistance is taken on the area left after removing ρ·Av in each shear direction (6.2.10(3)).");
            let expr = format!("max({{{area_sym}}} − {{ρz}}·{{Av,z}} − {{ρy}}·{{Av,y}}, 0)");
            s.val(
                "6.2.10(3)",
                "Area for the axial resistance",
                "AN",
                &expr,
                &[
                    (area_sym, area_n, U::Area),
                    ("ρz", chk.rho_2, D),
                    ("Av,z", res.av_2, U::Area),
                    ("ρy", chk.rho_3, D),
                    ("Av,y", res.av_3, U::Area),
                ],
                n_area,
                U::Area,
            );
            s.val(
                "6.2.9",
                "Axial ratio",
                "n",
                "{NEd}/({AN}·{fy}/{γM0})",
                &[
                    ("NEd", n_ed.abs(), U::Force),
                    ("AN", n_area, U::Area),
                    fy,
                    gm0,
                ],
                n,
                D,
            );
        } else {
            let expr = format!("{{NEd}}/({{{area_sym}}}·{{fy}}/{{γM0}})");
            s.val(
                "6.2.9",
                "Axial ratio",
                "n",
                &expr,
                &[
                    ("NEd", n_ed.abs(), U::Force),
                    (area_sym, area_n, U::Area),
                    fy,
                    gm0,
                ],
                n,
                D,
            );
        }
    }

    // Bending (with axial force).
    let my_in = ("My,Ed", my, U::Moment);
    let mz_in = ("Mz,Ed", mz, U::Moment);
    let mvy = ("My,V,Rd", chk.mv_y_rd, U::Moment);
    let mvz = ("Mz,V,Rd", chk.mv_z_rd, U::Moment);
    let n_in = ("n", n, D);
    let lin = |s: &mut Sheet, c: &str, title: &str| {
        let mut expr = String::new();
        let mut inputs = vec![];
        if n_ed != 0.0 {
            expr.push_str("{n}");
            inputs.push(n_in);
        }
        for (m, mv) in [(my_in, mvy), (mz_in, mvz)] {
            if m.1 != 0.0 && mv.1 > 0.0 {
                if !expr.is_empty() {
                    expr.push_str(" + ");
                }
                expr.push_str(&format!("{{{}}}/{{{}}}", m.0, mv.0));
                inputs.push(m);
                inputs.push(mv);
            }
        }
        if expr.is_empty() {
            expr.push('0');
        }
        s.val(c, title, "Σ", &expr, &inputs, chk.bending, D);
    };
    let bending_clause;
    if !plastic {
        bending_clause = if class == SectionClass::Class3 {
            "6.2.9.2"
        } else {
            "6.2.9.3"
        };
        s.note(format!(
            "{}: elastic verification by summing the extreme-fibre stresses, \
             NEd/N(eff),Rd + My,Ed/M(eff),y,Rd + Mz,Ed/M(eff),z,Rd ≤ 1 (eN = 0 for the doubly \
             symmetric shapes covered).",
            class.label()
        ));
        if n_ed != 0.0 {
            s.val(
                bending_clause,
                "Moment resistance y-y left by the axial force",
                "MN,y,Rd",
                "{My,V,Rd}·max(1 − {n}, 0)",
                &[mvy, n_in],
                chk.mn_y_rd,
                U::Moment,
            );
            s.val(
                bending_clause,
                "Moment resistance z-z left by the axial force",
                "MN,z,Rd",
                "{Mz,V,Rd}·max(1 − {n}, 0)",
                &[mvz, n_in],
                chk.mn_z_rd,
                U::Moment,
            );
        }
        lin(&mut s, bending_clause, "Combined stress ratio (6.42 form)");
    } else if n >= 1.0 {
        bending_clause = "6.2.1(7)";
        s.note("NEd reaches the plastic axial resistance: the conservative linear sum of 6.2.1(7) is used.");
        lin(&mut s, bending_clause, "Linear interaction (6.2)");
    } else {
        bending_clause = "6.2.9.1";
        match sec.shape {
            SteelShape::I { d, bf, tf, tw } => {
                let hw = d - 2.0 * tf;
                let aa = s.val(
                    "6.2.9.1(5)",
                    "Web area ratio",
                    "a",
                    "min(({A} − 2·{b}·{tf})/{A}, 0.5)",
                    &[
                        ("A", a, U::Area),
                        ("b", bf, U::Length),
                        ("tf", tf, U::Length),
                    ],
                    ((a - 2.0 * bf * tf) / a).min(0.5),
                    D,
                );
                let n_abs = n_ed.abs();
                if n_ed != 0.0 {
                    let l1 = s.val(
                        "6.2.9.1(4)",
                        "Axial limit for y-y, quarter of Npl,Rd (6.33)",
                        "0.25·Npl,Rd",
                        "0.25·{Npl,Rd}",
                        &[("Npl,Rd", res.npl_rd, U::Force)],
                        0.25 * res.npl_rd,
                        U::Force,
                    );
                    let l2 = s.val(
                        "6.2.9.1(4)",
                        "Axial limit for y-y, half the web (6.34)",
                        "0.5·hw·tw·fy/γM0",
                        "0.5·{hw}·{tw}·{fy}/{γM0}",
                        &[("hw", hw, U::Length), ("tw", tw, U::Length), fy, gm0],
                        0.5 * hw * tw * fy_m0,
                        U::Force,
                    );
                    let l3 = s.val(
                        "6.2.9.1(4)",
                        "Axial limit for z-z, the web (6.35)",
                        "hw·tw·fy/γM0",
                        "{hw}·{tw}·{fy}/{γM0}",
                        &[("hw", hw, U::Length), ("tw", tw, U::Length), fy, gm0],
                        hw * tw * fy_m0,
                        U::Force,
                    );
                    if n_abs <= l1 && n_abs <= l2 {
                        s.note(format!("NEd = {} does not exceed {} or {}: no reduction of the y-y plastic moment.", kn(n_abs), kn(l1), kn(l2)));
                        s.val(
                            "6.2.9.1(4)",
                            "Reduced moment resistance y-y",
                            "MN,y,Rd",
                            "{My,V,Rd}",
                            &[mvy],
                            chk.mn_y_rd,
                            U::Moment,
                        );
                    } else {
                        s.note(format!(
                            "NEd = {} exceeds {}: the y-y plastic moment is reduced (6.36).",
                            kn(n_abs),
                            if n_abs > l1 {
                                format!("0.25·Npl,Rd = {}", kn(l1))
                            } else {
                                format!("0.5·hw·tw·fy/γM0 = {}", kn(l2))
                            }
                        ));
                        s.val(
                            "6.2.9.1(5)",
                            "Reduced moment resistance y-y (6.36)",
                            "MN,y,Rd",
                            "{My,V,Rd}·min((1 − {n})/(1 − 0.5·{a}), 1)",
                            &[mvy, n_in, ("a", aa, D)],
                            chk.mn_y_rd,
                            U::Moment,
                        );
                    }
                    if n_abs <= l3 || n <= aa {
                        s.note(format!(
                            "NEd = {} ≤ {} (or n ≤ a): no reduction of the z-z plastic moment.",
                            kn(n_abs),
                            kn(l3)
                        ));
                        s.val(
                            "6.2.9.1(4)",
                            "Reduced moment resistance z-z",
                            "MN,z,Rd",
                            "{Mz,V,Rd}",
                            &[mvz],
                            chk.mn_z_rd,
                            U::Moment,
                        );
                    } else {
                        s.val(
                            "6.2.9.1(5)",
                            "Reduced moment resistance z-z (6.38)",
                            "MN,z,Rd",
                            "{Mz,V,Rd}·(1 − (({n} − {a})/(1 − {a}))²)",
                            &[mvz, n_in, ("a", aa, D)],
                            chk.mn_z_rd,
                            U::Moment,
                        );
                    }
                } else {
                    s.note("No axial force: MN,Rd = MV,Rd about both axes.");
                    s.val(
                        "6.2.9.1(4)",
                        "Reduced moment resistance y-y",
                        "MN,y,Rd",
                        "{My,V,Rd}",
                        &[mvy],
                        chk.mn_y_rd,
                        U::Moment,
                    );
                    s.val(
                        "6.2.9.1(4)",
                        "Reduced moment resistance z-z",
                        "MN,z,Rd",
                        "{Mz,V,Rd}",
                        &[mvz],
                        chk.mn_z_rd,
                        U::Moment,
                    );
                }
                let al = s.given("6.2.9.1(6)", "Biaxial exponent α (I/H)", "α", 2.0, D);
                let be = s.val(
                    "6.2.9.1(6)",
                    "Biaxial exponent β (I/H)",
                    "β",
                    "max(5·{n}, 1)",
                    &[n_in],
                    (5.0 * n).max(1.0),
                    D,
                );
                biaxial_steps(&mut s, my_in, mz_in, chk, al, be, n, false);
            }
            SteelShape::Tube { d, b, tf, tw } => {
                let aw = s.val(
                    "6.2.9.1(5)",
                    "Web area ratio",
                    "aw",
                    "min(({A} − 2·{b}·{tf})/{A}, 0.5)",
                    &[
                        ("A", a, U::Area),
                        ("b", b, U::Length),
                        ("tf", tf, U::Length),
                    ],
                    ((a - 2.0 * b * tf) / a).min(0.5),
                    D,
                );
                let af = s.val(
                    "6.2.9.1(5)",
                    "Flange area ratio",
                    "af",
                    "min(({A} − 2·{h}·{tw})/{A}, 0.5)",
                    &[
                        ("A", a, U::Area),
                        ("h", d, U::Length),
                        ("tw", tw, U::Length),
                    ],
                    ((a - 2.0 * d * tw) / a).min(0.5),
                    D,
                );
                s.val(
                    "6.2.9.1(5)",
                    "Reduced moment resistance y-y (6.39)",
                    "MN,y,Rd",
                    "{My,V,Rd}·min((1 − {n})/(1 − 0.5·{aw}), 1)",
                    &[mvy, n_in, ("aw", aw, D)],
                    chk.mn_y_rd,
                    U::Moment,
                );
                s.val(
                    "6.2.9.1(5)",
                    "Reduced moment resistance z-z (6.40)",
                    "MN,z,Rd",
                    "{Mz,V,Rd}·min((1 − {n})/(1 − 0.5·{af}), 1)",
                    &[mvz, n_in, ("af", af, D)],
                    chk.mn_z_rd,
                    U::Moment,
                );
                let den = 1.0 - 1.13 * n * n;
                let e = if den > 0.0 {
                    s.val(
                        "6.2.9.1(6)",
                        "Biaxial exponent α = β (RHS)",
                        "α",
                        "min(1.66/(1 − 1.13·{n}²), 6)",
                        &[n_in],
                        (1.66 / den).min(6.0),
                        D,
                    )
                } else {
                    s.given(
                        "6.2.9.1(6)",
                        "Biaxial exponent α = β (RHS, upper limit)",
                        "α",
                        6.0,
                        D,
                    )
                };
                biaxial_steps(&mut s, my_in, mz_in, chk, e, e, n, false);
            }
            SteelShape::Pipe { .. } => {
                s.note("Circular hollow section: MN,Rd = Mpl,Rd·(1 − n^1.7), the two moments combined as a vector.");
                s.val(
                    "6.2.9.1",
                    "Reduced moment resistance y-y",
                    "MN,y,Rd",
                    "{My,V,Rd}·(1 − {n}^1.7)",
                    &[mvy, n_in],
                    chk.mn_y_rd,
                    U::Moment,
                );
                s.val(
                    "6.2.9.1",
                    "Reduced moment resistance z-z",
                    "MN,z,Rd",
                    "{Mz,V,Rd}·(1 − {n}^1.7)",
                    &[mvz, n_in],
                    chk.mn_z_rd,
                    U::Moment,
                );
                biaxial_steps(&mut s, my_in, mz_in, chk, 2.0, 2.0, n, true);
            }
            SteelShape::Bar { .. } => {
                s.note("Solid rectangle: MN,Rd = Mpl,Rd·(1 − n²); the two moment ratios are added (conservative).");
                s.val(
                    "6.2.9.1",
                    "Reduced moment resistance y-y",
                    "MN,y,Rd",
                    "{My,V,Rd}·(1 − {n}²)",
                    &[mvy, n_in],
                    chk.mn_y_rd,
                    U::Moment,
                );
                s.val(
                    "6.2.9.1",
                    "Reduced moment resistance z-z",
                    "MN,z,Rd",
                    "{Mz,V,Rd}·(1 − {n}²)",
                    &[mvz, n_in],
                    chk.mn_z_rd,
                    U::Moment,
                );
                let uy = uratio(
                    &mut s,
                    "6.2.9.1",
                    "y",
                    my_in,
                    ("MN,y,Rd", chk.mn_y_rd, U::Moment),
                );
                let uz = uratio(
                    &mut s,
                    "6.2.9.1",
                    "z",
                    mz_in,
                    ("MN,z,Rd", chk.mn_z_rd, U::Moment),
                );
                s.val(
                    "6.2.9.1",
                    "Bending and axial force ratio",
                    "Σ",
                    "max({uy} + {uz}, {n})",
                    &[("uy", uy, D), ("uz", uz, D), n_in],
                    chk.bending,
                    D,
                );
            }
            SteelShape::Channel { .. }
            | SteelShape::Rod { .. }
            | SteelShape::Angle { .. }
            | SteelShape::Tee { .. }
            | SteelShape::DoubleAngle { .. } => {
                s.note("No reduced plastic moment formula for this shape: the conservative linear sum of 6.2.1(7) is used.");
                s.val(
                    "6.2.1(7)",
                    "Moment resistance y-y left by the axial force",
                    "MN,y,Rd",
                    "{My,V,Rd}·(1 − {n})",
                    &[mvy, n_in],
                    chk.mn_y_rd,
                    U::Moment,
                );
                s.val(
                    "6.2.1(7)",
                    "Moment resistance z-z left by the axial force",
                    "MN,z,Rd",
                    "{Mz,V,Rd}·(1 − {n})",
                    &[mvz, n_in],
                    chk.mn_z_rd,
                    U::Moment,
                );
                lin(&mut s, "6.2.1(7)", "Linear interaction");
            }
        }
    }
    s.check(
        bending_clause,
        "Bending with axial force and shear",
        "Σ",
        chk.bending,
    );
    s.val(
        "6.2",
        &format!("Cross-section utilisation (governing: {})", chk.clause),
        "u6.2",
        "max({axial}, {shear z}, {shear y}, {bending})",
        &[
            ("axial", chk.axial, D),
            ("shear z", chk.shear_2, D),
            ("shear y", chk.shear_3, D),
            ("bending", chk.bending, D),
        ],
        chk.ratio,
        D,
    );
    s.check(
        "6.2",
        &format!("Cross-section verification ({})", chk.clause),
        "u6.2",
        chk.ratio,
    );
    s.s
}

/// Ratio M/MN with the engine's convention (zero demand gives zero).
fn uratio(s: &mut Sheet, c: &str, axis: &str, m: (&str, f64, U), mn: (&str, f64, U)) -> f64 {
    let sym = format!("u{axis}");
    let v = if m.1 == 0.0 {
        0.0
    } else if mn.1 > 0.0 {
        m.1 / mn.1
    } else {
        f64::INFINITY
    };
    if m.1 == 0.0 {
        s.given(
            c,
            &format!("Bending ratio {axis}-{axis} (no moment)"),
            &sym,
            0.0,
            D,
        );
    } else {
        s.quotient(c, &format!("Bending ratio {axis}-{axis}"), &sym, m, mn, v);
    }
    v
}

#[allow(clippy::too_many_arguments)]
fn biaxial_steps(
    s: &mut Sheet,
    my_in: (&str, f64, U),
    mz_in: (&str, f64, U),
    chk: &SectionCheck,
    alpha: f64,
    beta: f64,
    n: f64,
    vector: bool,
) {
    let c = "6.2.9.1(6)";
    let uy = uratio(s, c, "y", my_in, ("MN,y,Rd", chk.mn_y_rd, U::Moment));
    let uz = uratio(s, c, "z", mz_in, ("MN,z,Rd", chk.mn_z_rd, U::Moment));
    let n_in = ("n", n, D);
    if vector {
        s.val(
            c,
            "Bending and axial force ratio (vector sum)",
            "Σ",
            "max(√({uy}² + {uz}²), {n})",
            &[("uy", uy, D), ("uz", uz, D), n_in],
            chk.bending,
            D,
        );
        return;
    }
    let lhs = s.val(
        c,
        "Biaxial criterion (6.41)",
        "(6.41)",
        "{uy}^{α} + {uz}^{β}",
        &[
            ("uy", uy, D),
            ("α", alpha, D),
            ("uz", uz, D),
            ("β", beta, D),
        ],
        uy.powf(alpha) + uz.powf(beta),
        D,
    );
    s.note("The ratio reported is the larger of the single-axis ratios, the left-hand side of (6.41) and n, so it reaches 1 exactly when (6.41) is violated.");
    s.val(
        c,
        "Bending and axial force ratio",
        "Σ",
        "max({uy}, {uz}, {(6.41)}, {n})",
        &[("uy", uy, D), ("uz", uz, D), ("(6.41)", lhs, D), n_in],
        chk.bending,
        D,
    );
}

fn flexural_curve_reason(sec: &SteelSection, process: HollowSectionProcess) -> String {
    let (cy, cz) = flexural_curves(sec, process);
    let s460 = sec.fy >= 460.0e6;
    let grade = if s460 {
        "fy ≥ 460 MPa (S460 column)"
    } else {
        "fy < 460 MPa"
    };
    let what = match sec.shape {
        SteelShape::I { d, bf, tf, .. } => format!(
            "rolled I/H section with h/b = {:.2} ({} 1.2) and tf = {:.1} mm, {grade}",
            d / bf,
            if d / bf > 1.2 { ">" } else { "≤" },
            tf * 1e3
        ),
        SteelShape::Tube { .. } | SteelShape::Pipe { .. } => match process {
            HollowSectionProcess::HotFinished => format!("hot-finished hollow section, {grade}"),
            HollowSectionProcess::ColdFormed => "cold-formed hollow section".into(),
        },
        SteelShape::Channel { .. } => "channel (U) section".into(),
        SteelShape::Bar { .. } | SteelShape::Rod { .. } => "solid section".into(),
        SteelShape::Angle { .. } | SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. } => {
            "angle or tee (not covered)".into()
        }
    };
    format!(
        "Table 6.2: {what} → curve {} about y-y and {} about z-z.",
        cy.label(),
        cz.label()
    )
}

/// Steps of the reduction factor (6.49) on one curve; returns χ.
#[allow(clippy::too_many_arguments)]
fn chi_steps(
    s: &mut Sheet,
    c: &str,
    axis: &str,
    area_sym: &str,
    area: f64,
    fy: f64,
    ncr: f64,
    curve: BucklingCurve,
    lambda: f64,
    chi: f64,
) {
    let ncr_sym = format!("Ncr,{axis}");
    let lsym = format!("λ̄{axis}");
    if ncr.is_finite() {
        let expr = format!("√({{{area_sym}}}·{{fy}}/{{{ncr_sym}}})");
        s.val(
            "6.3.1.2(1)",
            &format!("Non-dimensional slenderness {axis} (6.50)"),
            &lsym,
            &expr,
            &[
                (area_sym, area, U::Area),
                ("fy", fy, U::Stress),
                (&ncr_sym, ncr, U::Force),
            ],
            lambda,
            D,
        );
    } else {
        s.note(format!(
            "Buckling length zero for {axis}: Ncr unbounded, λ̄{axis} = 0, χ{axis} = 1."
        ));
        s.given(
            "6.3.1.2(1)",
            &format!("Non-dimensional slenderness {axis}"),
            &lsym,
            lambda,
            D,
        );
    }
    let asym = format!("α{axis}");
    s.given(
        "6.3.1.2(2), Table 6.1",
        &format!("Imperfection factor, curve {}", curve.label()),
        &asym,
        curve.alpha(),
        D,
    );
    let chi_sym = format!("χ{axis}");
    if lambda > 0.0 {
        let phi = 0.5 * (1.0 + curve.alpha() * (lambda - 0.2) + lambda * lambda);
        let psym = format!("Φ{axis}");
        let pexpr = format!("0.5·[1 + {{{asym}}}·({{{lsym}}} − 0.2) + {{{lsym}}}²]");
        s.val(
            "6.3.1.2(1)",
            &format!("Buckling curve parameter {axis}"),
            &psym,
            &pexpr,
            &[(&asym, curve.alpha(), D), (&lsym, lambda, D)],
            phi,
            D,
        );
        let cexpr = format!("min(1/({{{psym}}} + √({{{psym}}}² − {{{lsym}}}²)), 1)");
        s.val(
            c,
            &format!("Reduction factor {axis} (6.49)"),
            &chi_sym,
            &cexpr,
            &[(&psym, phi, D), (&lsym, lambda, D)],
            chi,
            D,
        );
        if lambda <= 0.2 {
            s.note(format!(
                "λ̄{axis} ≤ 0.2: on the plateau of the curve, χ{axis} = 1."
            ));
        }
    } else {
        s.given(c, &format!("Reduction factor {axis}"), &chi_sym, chi, D);
    }
}

fn flexural(p: &PointInput) -> TraceSection {
    let sec = p.sec;
    let pr = p.params;
    let m = p.member;
    let fb = &m.buckling;
    let pp = &sec.props;
    let e = ("E", sec.e, U::Stress);
    let mut s = Sheet::new("Flexural and torsional buckling (6.3.1)");
    s.note(format!(
        "Member stability is verified for the lateral-torsional restraint segment {:.3} m to {:.3} m, \
         with the largest compression and moments in the segment.",
        m.segment.0, m.segment.1
    ));
    let n_ed = s.given(
        "6.3.1.1",
        "Largest compression in the segment",
        "NEd",
        m.n_ed,
        U::Force,
    );
    let l = ("L", p.length, U::Length);
    s.val(
        "6.3.1.3",
        "Buckling length y-y",
        "Lcr,y",
        "{ky}·{Ly/L}·{L}",
        &[
            ("ky", pr.k33, D),
            ("Ly/L", pr.unbraced_length_ratio_major, D),
            l,
        ],
        fb.lcr_y,
        U::Length,
    );
    s.val(
        "6.3.1.3",
        "Buckling length z-z",
        "Lcr,z",
        "{kz}·{Lz/L}·{L}",
        &[
            ("kz", pr.k22, D),
            ("Lz/L", pr.unbraced_length_ratio_minor, D),
            l,
        ],
        fb.lcr_z,
        U::Length,
    );
    s.note(flexural_curve_reason(sec, pr.hollow_process));
    let area_sym = if (fb.area - pp.area).abs() > 1e-12 * pp.area {
        "Aeff"
    } else {
        "A"
    };
    if area_sym == "Aeff" {
        s.note("Class 4 in compression: the slendernesses use Aeff (6.51).");
    }
    for (axis, lcr, i_sym, i, ncr, curve, lambda, chi) in [
        (
            "y",
            fb.lcr_y,
            "Iy",
            pp.i33,
            fb.ncr_y,
            fb.curve_y,
            fb.lambda_y,
            fb.chi_y,
        ),
        (
            "z",
            fb.lcr_z,
            "Iz",
            pp.i22,
            fb.ncr_z,
            fb.curve_z,
            fb.lambda_z,
            fb.chi_z,
        ),
    ] {
        let lsym = format!("Lcr,{axis}");
        let expr = format!("π²·{{E}}·{{{i_sym}}}/{{{lsym}}}²");
        if lcr > 0.0 {
            s.val(
                "6.3.1.2",
                &format!("Elastic critical force {axis}-{axis}"),
                &format!("Ncr,{axis}"),
                &expr,
                &[e, (i_sym, i, U::Inertia), (&lsym, lcr, U::Length)],
                ncr,
                U::Force,
            );
        }
        chi_steps(
            &mut s,
            "6.3.1.2(1)",
            axis,
            area_sym,
            fb.area,
            sec.fy,
            ncr,
            curve,
            lambda,
            chi,
        );
    }
    if let (Some(ncr_t), Some(lambda_t), Some(chi_t)) = (fb.ncr_t, fb.lambda_t, fb.chi_t) {
        let lt = ("Lcr,T", fb.lcr_t, U::Length);
        s.val(
            "6.3.1.4",
            "Buckling length for torsion",
            "Lcr,T",
            "{kLT}·{L_LT}",
            &[
                ("kLT", pr.kz, D),
                (
                    "L_LT",
                    p.params.unbraced_length_ratio_ltb * p.length,
                    U::Length,
                ),
            ],
            fb.lcr_t,
            U::Length,
        );
        let base = [
            ("G", sec.g, U::Stress),
            ("It", pp.torsion, U::Inertia),
            e,
            ("Iw", sec.cw, U::Warping),
            lt,
        ];
        let (sym, title) = match sec.shape {
            SteelShape::Channel { .. } => {
                s.note("Channel: singly symmetric, so torsional and y-y flexural buckling interact (torsional-flexural buckling, 6.3.1.4).");
                let i0 = sec.xo * sec.xo + (pp.i33 + pp.i22) / pp.area;
                let i0 = s.val(
                    "6.3.1.4",
                    "Polar radius of gyration about the shear centre, squared",
                    "i0²",
                    "{y0}² + ({Iy} + {Iz})/{A}",
                    &[
                        ("y0", sec.xo, U::Length),
                        ("Iy", pp.i33, U::Inertia),
                        ("Iz", pp.i22, U::Inertia),
                        ("A", pp.area, U::Area),
                    ],
                    i0,
                    U::Area,
                );
                let nt = (sec.g * pp.torsion
                    + std::f64::consts::PI.powi(2) * sec.e * sec.cw / (fb.lcr_t * fb.lcr_t))
                    / i0;
                let mut inputs = base.to_vec();
                inputs.push(("i0²", i0, U::Area));
                let nt = if fb.lcr_t > 0.0 {
                    s.val(
                        "6.3.1.4",
                        "Elastic critical force, torsional",
                        "Ncr,T",
                        "({G}·{It} + π²·{E}·{Iw}/{Lcr,T}²)/{i0²}",
                        &inputs,
                        nt,
                        U::Force,
                    )
                } else {
                    f64::INFINITY
                };
                let beta = s.val(
                    "6.3.1.4",
                    "Shear-centre factor",
                    "βTF",
                    "1 − {y0}²/{i0²}",
                    &[("y0", sec.xo, U::Length), ("i0²", i0, U::Area)],
                    1.0 - sec.xo * sec.xo / i0,
                    D,
                );
                if nt.is_finite() && fb.ncr_y.is_finite() {
                    s.val("6.3.1.4", "Elastic critical force, torsional-flexural", "Ncr,TF", "({Ncr,y} + {Ncr,T})/(2·{βTF})·(1 − √(1 − 4·{βTF}·{Ncr,y}·{Ncr,T}/({Ncr,y} + {Ncr,T})²))", &[("Ncr,y", fb.ncr_y, U::Force), ("Ncr,T", nt, U::Force), ("βTF", beta, D)], ncr_t, U::Force);
                } else {
                    s.val(
                        "6.3.1.4",
                        "Elastic critical force, torsional-flexural",
                        "Ncr,TF",
                        "min({Ncr,y}, {Ncr,T})",
                        &[("Ncr,y", fb.ncr_y, U::Force), ("Ncr,T", nt, U::Force)],
                        ncr_t,
                        U::Force,
                    );
                }
                ("TF", "torsional-flexural")
            }
            _ => {
                s.note("Doubly symmetric I/H section: pure torsional buckling about the shear centre (6.3.1.4).");
                let mut inputs = base.to_vec();
                inputs.extend([
                    ("A", pp.area, U::Area),
                    ("Iy", pp.i33, U::Inertia),
                    ("Iz", pp.i22, U::Inertia),
                ]);
                if fb.lcr_t > 0.0 {
                    s.val(
                        "6.3.1.4",
                        "Elastic critical force, torsional",
                        "Ncr,T",
                        "({G}·{It} + π²·{E}·{Iw}/{Lcr,T}²)·{A}/({Iy} + {Iz})",
                        &inputs,
                        ncr_t,
                        U::Force,
                    );
                }
                ("T", "torsional")
            }
        };
        s.note(format!(
            "The {title} slenderness uses the z-z buckling curve (6.3.1.4(2))."
        ));
        let ncr_sym = format!("Ncr,{sym}");
        let lsym = format!("λ̄{sym}");
        if ncr_t.is_finite() {
            let expr = format!("√({{{area_sym}}}·{{fy}}/{{{ncr_sym}}})");
            s.val(
                "6.3.1.4(2)",
                &format!("Non-dimensional slenderness, {title} (6.52)"),
                &lsym,
                &expr,
                &[
                    (area_sym, fb.area, U::Area),
                    ("fy", sec.fy, U::Stress),
                    (&ncr_sym, ncr_t, U::Force),
                ],
                lambda_t,
                D,
            );
        } else {
            s.given(
                "6.3.1.4(2)",
                &format!("Non-dimensional slenderness, {title}"),
                &lsym,
                lambda_t,
                D,
            );
        }
        let curve = fb.curve_z;
        let asym = format!("α{sym}");
        s.given(
            "Table 6.1",
            &format!("Imperfection factor, curve {}", curve.label()),
            &asym,
            curve.alpha(),
            D,
        );
        if lambda_t > 0.0 {
            let phi = 0.5 * (1.0 + curve.alpha() * (lambda_t - 0.2) + lambda_t * lambda_t);
            let psym = format!("Φ{sym}");
            s.val(
                "6.3.1.2(1)",
                &format!("Buckling curve parameter, {title}"),
                &psym,
                &format!("0.5·[1 + {{{asym}}}·({{{lsym}}} − 0.2) + {{{lsym}}}²]"),
                &[(&asym, curve.alpha(), D), (&lsym, lambda_t, D)],
                phi,
                D,
            );
            s.val(
                "6.3.1.2(1)",
                &format!("Reduction factor, {title}"),
                &format!("χ{sym}"),
                &format!("min(1/({{{psym}}} + √({{{psym}}}² − {{{lsym}}}²)), 1)"),
                &[(&psym, phi, D), (&lsym, lambda_t, D)],
                chi_t,
                D,
            );
        } else {
            s.given(
                "6.3.1.2(1)",
                &format!("Reduction factor, {title}"),
                &format!("χ{sym}"),
                chi_t,
                D,
            );
        }
        let tsym = format!("χ{sym}");
        s.val(
            "6.3.1.1",
            "Governing reduction factor",
            "χ",
            &format!("min({{χy}}, {{χz}}, {{{tsym}}})"),
            &[("χy", fb.chi_y, D), ("χz", fb.chi_z, D), (&tsym, chi_t, D)],
            fb.chi,
            D,
        );
    } else {
        s.note("Closed or solid section: torsional buckling does not govern and is not checked (6.3.1.4(1)).");
        s.val(
            "6.3.1.1",
            "Governing reduction factor",
            "χ",
            "min({χy}, {χz})",
            &[("χy", fb.chi_y, D), ("χz", fb.chi_z, D)],
            fb.chi,
            D,
        );
    }
    s.note(format!("Governing mode: {}.", fb.mode));
    let expr = format!("{{χ}}·{{{area_sym}}}·{{fy}}/{{γM1}}");
    let nb = s.val(
        "6.3.1.1(3)",
        "Buckling resistance (6.47)",
        "Nb,Rd",
        &expr,
        &[
            ("χ", fb.chi, D),
            (area_sym, fb.area, U::Area),
            ("fy", sec.fy, U::Stress),
            ("γM1", pr.gamma_m1, D),
        ],
        fb.nb_rd,
        U::Force,
    );
    if m.n_ed > 0.0 {
        s.quotient(
            "6.3.1.1(1)",
            "Buckling ratio (6.46)",
            "NEd/Nb,Rd",
            ("NEd", n_ed, U::Force),
            ("Nb,Rd", nb, U::Force),
            m.ratio_buckling,
        );
        s.check(
            "6.3.1.1(1)",
            &format!("Compression buckling (6.46), {}", fb.mode),
            "NEd/Nb,Rd",
            m.ratio_buckling,
        );
    } else {
        s.note("No compression in the segment: the buckling verification (6.46) is not required.");
    }
    s.s
}

fn ltb_curve_reason(sec: &SteelSection, method: LtbMethod, curve: BucklingCurve) -> String {
    let table = match method {
        LtbMethod::General => "Table 6.4",
        LtbMethod::RolledSections => "Table 6.5",
    };
    match sec.shape {
        SteelShape::I { d, bf, .. } => format!(
            "{table}: rolled I/H section with h/b = {:.2} ({} 2) → curve {}.",
            d / bf,
            if d / bf <= 2.0 { "≤" } else { ">" },
            curve.label()
        ),
        _ => format!("{table}: other cross-sections → curve {}.", curve.label()),
    }
}

fn lateral_torsional(p: &PointInput) -> TraceSection {
    let sec = p.sec;
    let pr = p.params;
    let pp = &sec.props;
    let m = p.member;
    let lt = &m.ltb;
    let (a, b) = m.segment;
    let mut s = Sheet::new("Lateral-torsional buckling (6.3.2)");
    let my_ed = s.given(
        "6.3.2.1",
        "Largest moment about y-y in the segment",
        "My,Ed",
        m.my_ed,
        U::Moment,
    );
    s.val(
        "6.3.2.2",
        "Segment length between restraints",
        "L_LT",
        "{xb} − {xa}",
        &[("xb", b, U::Length), ("xa", a, U::Length)],
        lt.length,
        U::Length,
    );
    s.val(
        "6.3.2.2",
        "Effective length for LTB",
        "Lcr,LT",
        "{kLT}·{L_LT}",
        &[("kLT", pr.kz, D), ("L_LT", lt.length, U::Length)],
        lt.lcr,
        U::Length,
    );
    let m3: Vec<f64> = p.fr.forces.iter().map(|f| f[5]).collect();
    let diag = MomentDiagram::of(&p.fr.stations, &m3, a, b);
    s.given(
        "6.3.2.2",
        "Moment at the segment start",
        "M,a",
        diag.m_a,
        U::Moment,
    );
    s.given(
        "6.3.2.2",
        "Moment at the segment end",
        "M,b",
        diag.m_b,
        U::Moment,
    );
    let [q1, q2, q3] = diag.quarter;
    s.given("6.3.2.2", "|M| at the quarter point", "M¼", q1, U::Moment);
    s.given("6.3.2.2", "|M| at mid-segment", "M½", q2, U::Moment);
    s.given(
        "6.3.2.2",
        "|M| at the three-quarter point",
        "M¾",
        q3,
        U::Moment,
    );
    s.given(
        "6.3.2.2",
        "Largest |M| in the segment",
        "Mmax",
        diag.m_max,
        U::Moment,
    );
    match pr.c1 {
        Some(c1) => {
            s.note("C1 method: specified in the design parameters; kc = 1/√C1.");
            s.given(
                "6.3.2.2",
                "Equivalent uniform moment factor (specified)",
                "C1",
                c1,
                D,
            );
        }
        None => {
            let f = diag.c1_factor();
            let qp_expr = "1/√(({Mmax}² + 5·{M¼}² + 10·{M½}² + 5·{M¾}²)/(21·{Mmax}²))";
            let qp_inputs = [
                ("Mmax", diag.m_max, U::Moment),
                ("M¼", q1, U::Moment),
                ("M½", q2, U::Moment),
                ("M¾", q3, U::Moment),
            ];
            match f.method {
                C1Method::NoMoment | C1Method::Specified => {
                    s.note("C1 method: no moment in the segment, C1 = 1.");
                    s.given(
                        "6.3.2.2",
                        "Equivalent uniform moment factor (no moment)",
                        "C1",
                        lt.c1,
                        D,
                    );
                }
                C1Method::PublishedLinear => {
                    s.note(
                        "C1 method: published values for a linear moment diagram (ends free to \
                         warp and rotate laterally, k = 1), NCCI SN003b-EN-EU Table 3.1, \
                         interpolated linearly in ψ.",
                    );
                    s.given("6.3.2.2", "End moment ratio", "ψ", f.psi, D);
                    s.given(
                        "NCCI SN003b Table 3.1",
                        "Equivalent uniform moment factor (linear diagram)",
                        "C1",
                        lt.c1,
                        D,
                    );
                }
                C1Method::QuarterPoint | C1Method::QuarterPointCapped => {
                    s.note(
                        "C1 method: quarter-point expression for ends free to warp and rotate \
                         laterally (after López, Yong and Serna, 2006), limited so that it does \
                         not exceed the published linear value for the same end moments \
                         (NCCI SN003b-EN-EU Table 3.1).",
                    );
                    let qp = s.val(
                        "6.3.2.2",
                        "Quarter-point factor",
                        "C1,qp",
                        qp_expr,
                        &qp_inputs,
                        f.quarter_point,
                        D,
                    );
                    s.given("6.3.2.2", "End moment ratio", "ψ", f.psi, D);
                    let lin = s.given(
                        "NCCI SN003b Table 3.1",
                        "Published C1 of the linear diagram between the end moments",
                        "C1,lin",
                        f.published,
                        D,
                    );
                    let chord = s.given(
                        "6.3.2.2",
                        "Quarter-point factor of that linear diagram",
                        "C1,qp,lin",
                        f.chord_quarter_point,
                        D,
                    );
                    s.val(
                        "6.3.2.2",
                        "Equivalent uniform moment factor",
                        "C1",
                        "{C1,qp}·min(1, {C1,lin}/{C1,qp,lin})",
                        &[("C1,qp", qp, D), ("C1,lin", lin, D), ("C1,qp,lin", chord, D)],
                        lt.c1,
                        D,
                    );
                }
            }
        }
    }
    let (wy_s, _, _) = names(p.classes.bending_y.class);
    s.note(format!(
        "Wy follows the class in pure bending about y-y ({}).",
        p.classes.bending_y.class.label()
    ));
    let wy = s.given(
        "6.3.2.2(1)",
        "Section modulus for LTB",
        wy_s,
        lt.w_y,
        U::SectionModulus,
    );
    let fy = ("fy", sec.fy, U::Stress);
    if lt.susceptible {
        s.note(
            "Mcr for a doubly symmetric section loaded through its shear centre, with free \
             warping and lateral rotation at the restraints.",
        );
        let mcr = s.val(
            "6.3.2.2(2)",
            "Elastic critical moment",
            "Mcr",
            "{C1}·π²·{E}·{Iz}/{Lcr,LT}²·√({Iw}/{Iz} + {Lcr,LT}²·{G}·{It}/(π²·{E}·{Iz}))",
            &[
                ("C1", lt.c1, D),
                ("E", sec.e, U::Stress),
                ("Iz", pp.i22, U::Inertia),
                ("Lcr,LT", lt.lcr, U::Length),
                ("Iw", sec.cw, U::Warping),
                ("G", sec.g, U::Stress),
                ("It", pp.torsion, U::Inertia),
            ],
            lt.mcr,
            U::Moment,
        );
        let expr = format!("√({{{wy_s}}}·{{fy}}/{{Mcr}})");
        s.val(
            "6.3.2.2(1)",
            "Non-dimensional slenderness for LTB (6.56)",
            "λ̄LT",
            &expr,
            &[(wy_s, wy, U::SectionModulus), fy, ("Mcr", mcr, U::Moment)],
            lt.lambda_lt,
            D,
        );
    } else {
        let why = if !matches!(
            sec.shape,
            SteelShape::I { .. }
                | SteelShape::Channel { .. }
                | SteelShape::Tube { .. }
                | SteelShape::Bar { .. }
        ) {
            "circular sections do not buckle laterally"
        } else if pp.i33 <= pp.i22 {
            "Iy ≤ Iz: bending about the weaker (or an equal) axis does not cause LTB"
        } else {
            "the segment is continuously restrained (Lcr,LT = 0)"
        };
        s.note(format!("Not susceptible to lateral-torsional buckling: {why}; Mcr is unbounded, λ̄LT = 0, χLT = 1."));
        s.given(
            "6.3.2.2(1)",
            "Non-dimensional slenderness for LTB",
            "λ̄LT",
            lt.lambda_lt,
            D,
        );
    }
    let (curve, method) = ltb_curve(sec, pr.ltb_method);
    debug_assert_eq!((curve, method), (lt.curve, lt.method));
    s.note(ltb_curve_reason(sec, lt.method, lt.curve));
    let alpha = s.given(
        "6.3.2.2(2), Table 6.3",
        &format!("Imperfection factor, curve {}", lt.curve.label()),
        "αLT",
        lt.curve.alpha(),
        D,
    );
    let l = lt.lambda_lt;
    let l_in = ("λ̄LT", l, D);
    let l0 = pr.lambda_lt_0;
    match lt.method {
        LtbMethod::General => {
            s.note("General case 6.3.2.2 (buckling curves of Table 6.4); f = 1 and χLT,mod = χLT.");
            if l <= l0 {
                s.note(format!("λ̄LT = {l:.3} ≤ λ̄LT,0 = {l0:.3}: lateral-torsional buckling may be ignored (6.3.2.2(4)), χLT = 1."));
                s.given("6.3.2.2(4)", "LTB reduction factor", "χLT", lt.chi_lt, D);
            } else {
                let phi = 0.5 * (1.0 + alpha * (l - 0.2) + l * l);
                s.val(
                    "6.3.2.2(1)",
                    "LTB curve parameter",
                    "ΦLT",
                    "0.5·[1 + {αLT}·({λ̄LT} − 0.2) + {λ̄LT}²]",
                    &[("αLT", alpha, D), l_in],
                    phi,
                    D,
                );
                s.val(
                    "6.3.2.2(1)",
                    "LTB reduction factor (6.56)",
                    "χLT",
                    "min(1/({ΦLT} + √({ΦLT}² − {λ̄LT}²)), 1)",
                    &[("ΦLT", phi, D), l_in],
                    lt.chi_lt,
                    D,
                );
            }
            s.val(
                "6.3.2.2",
                "Reduction factor used",
                "χLT,mod",
                "{χLT}",
                &[("χLT", lt.chi_lt, D)],
                lt.chi_lt_mod,
                D,
            );
        }
        LtbMethod::RolledSections => {
            s.note("Rolled-section method 6.3.2.3 (Table 6.5 curves, plateau λ̄LT,0 and factor β).");
            let beta = ("β", pr.beta_lt, D);
            let l0_in = ("λ̄LT,0", l0, D);
            if l <= l0 {
                s.note(format!(
                    "λ̄LT = {l:.3} ≤ λ̄LT,0 = {l0:.3}: χLT = 1 (6.3.2.3(1))."
                ));
                s.given("6.3.2.3(1)", "LTB reduction factor", "χLT", lt.chi_lt, D);
            } else {
                let phi = 0.5 * (1.0 + alpha * (l - l0) + pr.beta_lt * l * l);
                s.val(
                    "6.3.2.3(1)",
                    "LTB curve parameter",
                    "ΦLT",
                    "0.5·[1 + {αLT}·({λ̄LT} − {λ̄LT,0}) + {β}·{λ̄LT}²]",
                    &[("αLT", alpha, D), l_in, l0_in, beta],
                    phi,
                    D,
                );
                s.val(
                    "6.3.2.3(1)",
                    "LTB reduction factor (6.57)",
                    "χLT",
                    "min(1/({ΦLT} + √({ΦLT}² − {β}·{λ̄LT}²)), 1, 1/{λ̄LT}²)",
                    &[("ΦLT", phi, D), beta, l_in],
                    lt.chi_lt,
                    D,
                );
            }
            // kc
            if pr.c1.is_some() || diag.m_s.is_some() {
                if pr.c1.is_none() {
                    s.note("The moment diagram is not linear: kc = 1/√C1.");
                }
                s.val(
                    "6.3.2.3(2)",
                    "Correction factor",
                    "kc",
                    "1/√({C1})",
                    &[("C1", lt.c1, D)],
                    lt.kc,
                    D,
                );
            } else {
                let (_, psi) = diag.end_ratio();
                s.note("Linear moment diagram: kc from Table 6.6.");
                s.given("Table 6.6", "End moment ratio", "ψ", psi, D);
                s.val(
                    "6.3.2.3(2), Table 6.6",
                    "Correction factor",
                    "kc",
                    "1/(1.33 − 0.33·{ψ})",
                    &[("ψ", psi, D)],
                    lt.kc,
                    D,
                );
            }
            if pr.ltb_f_modification {
                s.val(
                    "6.3.2.3(2)",
                    "Modification factor (6.58)",
                    "f",
                    "min(1 − 0.5·(1 − {kc})·[1 − 2·({λ̄LT} − 0.8)²], 1)",
                    &[("kc", lt.kc, D), l_in],
                    lt.f,
                    D,
                );
            } else {
                s.given(
                    "6.3.2.3(2)",
                    "Modification factor (not applied)",
                    "f",
                    lt.f,
                    D,
                );
            }
            if l > 0.0 {
                s.val(
                    "6.3.2.3(2)",
                    "Modified reduction factor",
                    "χLT,mod",
                    "min({χLT}/{f}, 1, 1/{λ̄LT}²)",
                    &[("χLT", lt.chi_lt, D), ("f", lt.f, D), l_in],
                    lt.chi_lt_mod,
                    D,
                );
            } else {
                s.val(
                    "6.3.2.3(2)",
                    "Modified reduction factor",
                    "χLT,mod",
                    "min({χLT}/{f}, 1)",
                    &[("χLT", lt.chi_lt, D), ("f", lt.f, D)],
                    lt.chi_lt_mod,
                    D,
                );
            }
        }
    }
    let expr = format!("{{χLT,mod}}·{{{wy_s}}}·{{fy}}/{{γM1}}");
    let mb = s.val(
        "6.3.2.1(3)",
        "Buckling resistance moment (6.55)",
        "Mb,Rd",
        &expr,
        &[
            ("χLT,mod", lt.chi_lt_mod, D),
            (wy_s, wy, U::SectionModulus),
            fy,
            ("γM1", pr.gamma_m1, D),
        ],
        lt.mb_rd,
        U::Moment,
    );
    if m.my_ed > 0.0 {
        s.quotient(
            "6.3.2.1(1)",
            "LTB ratio (6.54)",
            "My,Ed/Mb,Rd",
            ("My,Ed", my_ed, U::Moment),
            ("Mb,Rd", mb, U::Moment),
            m.ratio_ltb,
        );
        s.check(
            "6.3.2.1(1)",
            "Lateral-torsional buckling (6.54)",
            "My,Ed/Mb,Rd",
            m.ratio_ltb,
        );
    } else {
        s.note("No moment about y-y in the segment: the LTB verification (6.54) is not required.");
    }
    s.s
}

/// Table B.3 steps for one Cm factor; returns the value from the engine.
fn cm_steps(
    s: &mut Sheet,
    name: &str,
    what: &str,
    diag: &MomentDiagram,
    span: (f64, f64),
    value: f64,
) {
    let c = "Annex B, Table B.3";
    let sym = format!("Cm{name}");
    let (mh, psi) = diag.end_ratio();
    s.note(format!(
        "{sym}: moment diagram {what} over {:.3} m to {:.3} m, larger end moment Mh = {}, ψ = {:.3}{}.",
        span.0,
        span.1,
        knm(mh),
        psi,
        match diag.m_s {
            None => ", linear (no transverse load)".to_string(),
            Some(ms) => format!(", transverse load with Ms = {} (uniform-load expressions used; they are never below the point-load ones)", knm(ms)),
        }
    ));
    let psym = format!("ψ{name}");
    s.given(c, &format!("End moment ratio for {sym}"), &psym, psi, D);
    let p_in = (psym.as_str(), psi, D);
    match diag.m_s {
        None => {
            let expr = format!("min(max(0.6 + 0.4·{{{psym}}}, 0.4), 1)");
            s.val(
                c,
                &format!("Equivalent moment factor {sym} (linear diagram)"),
                &sym,
                &expr,
                &[p_in],
                value,
                D,
            );
        }
        Some(ms) => {
            if mh != 0.0 && mh.abs() >= ms.abs() {
                let asym = format!("αs,{name}");
                let a_s = s.val(
                    c,
                    "Ratio Ms/Mh",
                    &asym,
                    "{Ms}/{Mh}",
                    &[("Ms", ms, U::Moment), ("Mh", mh, U::Moment)],
                    ms / mh,
                    D,
                );
                let body = if a_s >= 0.0 {
                    format!("0.2 + 0.8·{{{asym}}}")
                } else if psi >= 0.0 {
                    format!("0.1 − 0.8·{{{asym}}}")
                } else {
                    format!("0.1·(1 − {{{psym}}}) − 0.8·{{{asym}}}")
                };
                let expr = format!("min(max({body}, 0.4), 1)");
                s.val(
                    c,
                    &format!("Equivalent moment factor {sym} (|Mh| ≥ |Ms|)"),
                    &sym,
                    &expr,
                    &[(&asym, a_s, D), p_in],
                    value,
                    D,
                );
            } else {
                let asym = format!("αh,{name}");
                let a_h = if ms != 0.0 {
                    s.val(
                        c,
                        "Ratio Mh/Ms",
                        &asym,
                        "{Mh}/{Ms}",
                        &[("Mh", mh, U::Moment), ("Ms", ms, U::Moment)],
                        mh / ms,
                        D,
                    )
                } else {
                    s.given(c, "Ratio Mh/Ms", &asym, 0.0, D)
                };
                let body = if a_h >= 0.0 || psi >= 0.0 {
                    format!("0.95 + 0.05·{{{asym}}}")
                } else {
                    format!("0.95 + 0.05·{{{asym}}}·(1 + 2·{{{psym}}})")
                };
                let expr = format!("min(max({body}, 0.4), 1)");
                s.val(
                    c,
                    &format!("Equivalent moment factor {sym} (|Ms| > |Mh|)"),
                    &sym,
                    &expr,
                    &[(&asym, a_h, D), p_in],
                    value,
                    D,
                );
            }
        }
    }
}

fn interaction(p: &PointInput) -> TraceSection {
    let sec = p.sec;
    let pr = p.params;
    let m = p.member;
    let fb = &m.buckling;
    let mut s = Sheet::new("Bending and axial compression (6.3.3, Annex B)");
    let class = m.point.class;
    let (wy_s, wz_s, _) = names(class);
    let (wy, wz) = p.member_w;
    let fy = ("fy", sec.fy, U::Stress);
    let gm1 = ("γM1", pr.gamma_m1, D);
    s.note(format!(
        "Class under the segment design actions (NEd = {}, My,Ed = {}, Mz,Ed = {}): {}.",
        kn(m.n_ed),
        knm(m.my_ed),
        knm(m.mz_ed),
        class.label()
    ));
    let my_rk = ("My,Rk", wy * sec.fy, U::Moment);
    let mz_rk = ("Mz,Rk", wz * sec.fy, U::Moment);
    if let Some(bc) = &m.interaction {
        s.note("Interaction factors by Annex B (Method 2).");
        let ny_ed = s.given("6.3.3", "Design compression", "NEd", bc.n_ed, U::Force);
        let my_ed = s.given(
            "6.3.3",
            "Design moment y-y (largest in the segment)",
            "My,Ed",
            bc.my_ed,
            U::Moment,
        );
        let mz_ed = s.given(
            "6.3.3",
            "Design moment z-z (largest in the segment)",
            "Mz,Ed",
            bc.mz_ed,
            U::Moment,
        );
        let area_sym = if (fb.area - sec.props.area).abs() > 1e-12 * sec.props.area {
            "Aeff"
        } else {
            "A"
        };
        let nrk = s.val(
            "6.3.3(4), Table 6.7",
            "Characteristic axial resistance",
            "NRk",
            &format!("{{{area_sym}}}·{{fy}}"),
            &[(area_sym, fb.area, U::Area), fy],
            bc.n_rk,
            U::Force,
        );
        s.val(
            "6.3.3(4), Table 6.7",
            "Characteristic moment resistance y-y",
            "My,Rk",
            &format!("{{{wy_s}}}·{{fy}}"),
            &[(wy_s, wy, U::SectionModulus), fy],
            bc.my_rk,
            U::Moment,
        );
        s.val(
            "6.3.3(4), Table 6.7",
            "Characteristic moment resistance z-z",
            "Mz,Rk",
            &format!("{{{wz_s}}}·{{fy}}"),
            &[(wz_s, wz, U::SectionModulus), fy],
            bc.mz_rk,
            U::Moment,
        );
        s.note("ΔMy,Ed = ΔMz,Ed = 0: the shapes covered are doubly symmetric (no shift of the effective centroid).");
        // Table choice.
        let open = matches!(sec.shape, SteelShape::I { .. } | SteelShape::Channel { .. });
        if bc.table == "B.2" {
            s.note("Open I/H or channel section free to twist and susceptible to lateral-torsional buckling: Table B.2 applies (kzy for torsional deformations, χLT in (6.61) and (6.62)).");
        } else if !open {
            s.note("Hollow or solid section, torsionally stiff: not susceptible to torsional deformations, so Table B.1 applies with χLT = 1.");
        } else {
            s.note("The section cannot deform laterally-torsionally here (restrained or bent about its weaker axis): Table B.1 applies with χLT = 1.");
        }
        if fb.chi_t.is_some_and(|ct| ct < fb.chi_z) {
            s.note("Torsional buckling governs over z-z flexural buckling, so its χ replaces χz in (6.62) (conservative).");
        }
        let chi_y = s.given(
            "6.3.1",
            "Flexural buckling reduction y-y",
            "χy",
            bc.chi_y,
            D,
        );
        let chi_z = s.given("6.3.1", "Buckling reduction for (6.62)", "χz", bc.chi_z, D);
        let chi_lt = s.given("6.3.2", "LTB reduction used in 6.3.3", "χLT", bc.chi_lt, D);
        let ly = s.given("6.3.1.2", "Slenderness y-y", "λ̄y", fb.lambda_y, D);
        let lz = s.given("6.3.1.2", "Slenderness z-z", "λ̄z", fb.lambda_z, D);
        // Cm factors.
        let length = p.length;
        let x = m.point.station;
        let span_y = span_containing(x, length, pr.unbraced_length_ratio_major * length);
        let span_z = span_containing(x, length, pr.unbraced_length_ratio_minor * length);
        let col = |k: usize| p.fr.forces.iter().map(|f| f[k]).collect::<Vec<f64>>();
        let (m2, m3) = (col(4), col(5));
        cm_steps(
            &mut s,
            "y",
            "of My (y-y buckling span)",
            &MomentDiagram::of(&p.fr.stations, &m3, span_y.0, span_y.1),
            span_y,
            bc.cmy,
        );
        cm_steps(
            &mut s,
            "z",
            "of Mz (z-z buckling span)",
            &MomentDiagram::of(&p.fr.stations, &m2, span_z.0, span_z.1),
            span_z,
            bc.cmz,
        );
        cm_steps(
            &mut s,
            "LT",
            "of My (LT restraint segment)",
            &MomentDiagram::of(&p.fr.stations, &m3, m.segment.0, m.segment.1),
            m.segment,
            bc.cmlt,
        );
        let (cmy, cmz, cmlt) = (("Cmy", bc.cmy, D), ("Cmz", bc.cmz, D), ("CmLT", bc.cmlt, D));
        let n_in = ("NEd", ny_ed, U::Force);
        let ny = s.val(
            "Annex B",
            "Axial ratio for y-y buckling",
            "ny",
            "{NEd}/({χy}·{NRk}/{γM1})",
            &[n_in, ("χy", chi_y, D), ("NRk", nrk, U::Force), gm1],
            bc.n_ed / (bc.chi_y * bc.n_rk / pr.gamma_m1),
            D,
        );
        let nz = s.val(
            "Annex B",
            "Axial ratio for z-z buckling",
            "nz",
            "{NEd}/({χz}·{NRk}/{γM1})",
            &[n_in, ("χz", chi_z, D), ("NRk", nrk, U::Force), gm1],
            bc.n_ed / (bc.chi_z * bc.n_rk / pr.gamma_m1),
            D,
        );
        let (ny_in, nz_in, ly_in, lz_in) =
            (("ny", ny, D), ("nz", nz, D), ("λ̄y", ly, D), ("λ̄z", lz, D));
        let hollow = matches!(sec.shape, SteelShape::Tube { .. } | SteelShape::Pipe { .. });
        let tb1 = "Annex B, Table B.1";
        if class.is_plastic() {
            s.note("Class 1 or 2: plastic expressions of Table B.1.");
            s.val(
                tb1,
                "Interaction factor kyy",
                "kyy",
                "{Cmy}·min(1 + ({λ̄y} − 0.2)·{ny}, 1 + 0.8·{ny})",
                &[cmy, ly_in, ny_in],
                bc.kyy,
                D,
            );
            if hollow {
                s.note("Hollow section: the RHS form of kzz is used.");
                s.val(
                    tb1,
                    "Interaction factor kzz",
                    "kzz",
                    "{Cmz}·min(1 + ({λ̄z} − 0.2)·{nz}, 1 + 0.8·{nz})",
                    &[cmz, lz_in, nz_in],
                    bc.kzz,
                    D,
                );
            } else {
                s.val(
                    tb1,
                    "Interaction factor kzz",
                    "kzz",
                    "{Cmz}·min(1 + (2·{λ̄z} − 0.6)·{nz}, 1 + 1.4·{nz})",
                    &[cmz, lz_in, nz_in],
                    bc.kzz,
                    D,
                );
            }
            s.val(
                tb1,
                "Interaction factor kyz",
                "kyz",
                "0.6·{kzz}",
                &[("kzz", bc.kzz, D)],
                bc.kyz,
                D,
            );
        } else {
            s.note("Class 3 or 4: elastic expressions of Table B.1.");
            s.val(
                tb1,
                "Interaction factor kyy",
                "kyy",
                "{Cmy}·min(1 + 0.6·{λ̄y}·{ny}, 1 + 0.6·{ny})",
                &[cmy, ly_in, ny_in],
                bc.kyy,
                D,
            );
            s.val(
                tb1,
                "Interaction factor kzz",
                "kzz",
                "{Cmz}·min(1 + 0.6·{λ̄z}·{nz}, 1 + 0.6·{nz})",
                &[cmz, lz_in, nz_in],
                bc.kzz,
                D,
            );
            s.val(
                tb1,
                "Interaction factor kyz",
                "kyz",
                "{kzz}",
                &[("kzz", bc.kzz, D)],
                bc.kyz,
                D,
            );
        }
        if bc.table == "B.2" {
            let tb2 = "Annex B, Table B.2";
            let ins = [lz_in, nz_in, cmlt];
            if class.is_plastic() {
                if lz < 0.4 {
                    s.note("λ̄z < 0.4: kzy is the smaller of 0.6 + λ̄z and the general expression.");
                    s.val(
                        tb2,
                        "Interaction factor kzy",
                        "kzy",
                        "min(0.6 + {λ̄z}, 1 − 0.1·{λ̄z}·{nz}/({CmLT} − 0.25))",
                        &ins,
                        bc.kzy,
                        D,
                    );
                } else {
                    s.val(
                        tb2,
                        "Interaction factor kzy",
                        "kzy",
                        "max(1 − 0.1·{λ̄z}·{nz}/({CmLT} − 0.25), 1 − 0.1·{nz}/({CmLT} − 0.25))",
                        &ins,
                        bc.kzy,
                        D,
                    );
                }
            } else {
                s.val(
                    tb2,
                    "Interaction factor kzy",
                    "kzy",
                    "max(1 − 0.05·{λ̄z}·{nz}/({CmLT} − 0.25), 1 − 0.05·{nz}/({CmLT} − 0.25))",
                    &ins,
                    bc.kzy,
                    D,
                );
            }
        } else if class.is_plastic() {
            s.val(
                tb1,
                "Interaction factor kzy",
                "kzy",
                "0.6·{kyy}",
                &[("kyy", bc.kyy, D)],
                bc.kzy,
                D,
            );
        } else {
            s.val(
                tb1,
                "Interaction factor kzy",
                "kzy",
                "0.8·{kyy}",
                &[("kyy", bc.kyy, D)],
                bc.kzy,
                D,
            );
        }
        let common = |k1: (&'static str, f64), k2: (&'static str, f64), n: (&'static str, f64)| {
            vec![
                (n.0, n.1, D),
                (k1.0, k1.1, D),
                (k2.0, k2.1, D),
                ("My,Ed", my_ed, U::Moment),
                ("Mz,Ed", mz_ed, U::Moment),
                ("χLT", chi_lt, D),
                my_rk,
                mz_rk,
                gm1,
            ]
        };
        s.val(
            "6.3.3(4)",
            "Interaction, y-y buckling (6.61)",
            "(6.61)",
            "{ny} + {kyy}·{My,Ed}/({χLT}·{My,Rk}/{γM1}) + {kyz}·{Mz,Ed}/({Mz,Rk}/{γM1})",
            &common(("kyy", bc.kyy), ("kyz", bc.kyz), ("ny", ny)),
            bc.eq_6_61,
            D,
        );
        s.check(
            "6.3.3(4)",
            "Member interaction (6.61)",
            "(6.61)",
            bc.eq_6_61,
        );
        s.val(
            "6.3.3(4)",
            "Interaction, z-z buckling (6.62)",
            "(6.62)",
            "{nz} + {kzy}·{My,Ed}/({χLT}·{My,Rk}/{γM1}) + {kzz}·{Mz,Ed}/({Mz,Rk}/{γM1})",
            &common(("kzy", bc.kzy), ("kzz", bc.kzz), ("nz", nz)),
            bc.eq_6_62,
            D,
        );
        s.check(
            "6.3.3(4)",
            "Member interaction (6.62)",
            "(6.62)",
            bc.eq_6_62,
        );
    } else if m.mz_ed > 0.0 {
        s.note("No compression in the segment: lateral-torsional buckling about y-y is added linearly to the z-z bending ratio.");
        let mz = s.given(
            "6.3.2",
            "Largest moment z-z in the segment",
            "Mz,Ed",
            m.mz_ed,
            U::Moment,
        );
        s.val(
            "6.3.3",
            "Characteristic moment resistance z-z",
            "Mz,Rk",
            &format!("{{{wz_s}}}·{{fy}}"),
            &[(wz_s, wz, U::SectionModulus), fy],
            mz_rk.1,
            U::Moment,
        );
        s.val(
            "6.3.2",
            "Bending ratio with LTB",
            "Σ",
            "{My,Ed/Mb,Rd} + {Mz,Ed}/({Mz,Rk}/{γM1})",
            &[
                ("My,Ed/Mb,Rd", m.ratio_ltb, D),
                ("Mz,Ed", mz, U::Moment),
                mz_rk,
                gm1,
            ],
            m.ratio_bending,
            D,
        );
        s.check(
            "6.3.2",
            "Biaxial bending with LTB (linear sum)",
            "Σ",
            m.ratio_bending,
        );
    } else {
        s.note("No compression and no z-z moment in the segment: 6.3.3 is not required; the LTB verification covers the member.");
    }
    let mut inputs = vec![
        ("NEd/Nb,Rd", m.ratio_buckling, D),
        ("My,Ed/Mb,Rd", m.ratio_ltb, D),
    ];
    let mut expr = String::from("max({NEd/Nb,Rd}, {My,Ed/Mb,Rd}");
    if let Some(bc) = &m.interaction {
        inputs.extend([("(6.61)", bc.eq_6_61, D), ("(6.62)", bc.eq_6_62, D)]);
        expr.push_str(", {(6.61)}, {(6.62)}");
    } else if m.mz_ed > 0.0 {
        inputs.push(("Σ", m.ratio_bending, D));
        expr.push_str(", {Σ}");
    }
    expr.push(')');
    s.val(
        "6.3",
        &format!(
            "Member stability utilisation (governing: {})",
            m.point.check
        ),
        "u6.3",
        &expr,
        &inputs,
        m.ratio,
        D,
    );
    s.check(
        "6.3",
        &format!("Member stability verification ({})", m.point.check),
        "u6.3",
        m.ratio,
    );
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
