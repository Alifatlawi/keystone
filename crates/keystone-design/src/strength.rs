//! Nominal and available member strengths to AISC 360-16 chapters D, E, F and G.
//!
//! Each function returns the nominal strength together with the resistance
//! factor φ (LRFD) and safety factor Ω (ASD) of the governing limit state,
//! and an identifier of the equation or clause that produced it. Functions
//! return `Err` with a reason for cases outside the implemented scope instead
//! of returning an unconservative value.
//!
//! Every function has a `*_traced` variant that runs the same computation and
//! also records each intermediate quantity in a [`TraceSection`]: the traced
//! and untraced variants share one implementation, so their results are
//! identical.
//!
//! Single angles, tees and double angles are computed in [`crate::angles`];
//! the functions here dispatch to it.

use crate::params::DesignMethod;
use crate::section::{Classification, ElementClass, ElementSlenderness, SteelSection, SteelShape};
use crate::trace::{Comparison, TraceSection, TraceUnit};
use serde::Serialize;
use std::f64::consts::PI;

use TraceUnit as U;

// ---------------------------------------------------------------------------
// Optional trace sink
// ---------------------------------------------------------------------------

/// Optional trace sink threaded through the calculation functions. When off,
/// every method only returns its value, so instrumented code computes exactly
/// what it computed before.
pub(crate) struct Tr<'a>(Option<&'a mut TraceSection>);

impl<'a> Tr<'a> {
    pub(crate) fn off() -> Self {
        Self(None)
    }

    pub(crate) fn on(section: &'a mut TraceSection) -> Self {
        Self(Some(section))
    }

    pub(crate) fn is_on(&self) -> bool {
        self.0.is_some()
    }

    /// Records `symbol = expression = value` and returns `value`. Unbounded
    /// quantities (e.g. an elastic buckling stress with no buckling length)
    /// are recorded as a note instead, so a trace only holds finite numbers.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn value(
        &mut self,
        clause: &str,
        title: &str,
        symbol: &str,
        expression: &str,
        inputs: &[(&str, f64, TraceUnit)],
        value: f64,
        unit: TraceUnit,
    ) -> f64 {
        if let Some(s) = self.0.as_deref_mut() {
            if value.is_finite() && inputs.iter().all(|i| i.1.is_finite()) {
                s.value(clause, title, symbol, expression, inputs, value, unit);
            } else {
                s.note(format!("{symbol} ({title}) is unbounded for this member."));
            }
        }
        value
    }

    /// Records an input quantity (no formula).
    pub(crate) fn given(&mut self, title: &str, symbol: &str, value: f64, unit: TraceUnit) -> f64 {
        self.value("", title, symbol, "", &[], value, unit)
    }

    /// Records a free-text note; the text is only built when tracing.
    pub(crate) fn note(&mut self, text: impl FnOnce() -> String) {
        if let Some(s) = self.0.as_deref_mut() {
            s.note(text());
        }
    }

    pub(crate) fn check(
        &mut self,
        clause: &str,
        title: &str,
        symbol: &str,
        value: f64,
        limit: f64,
    ) {
        if let Some(s) = self.0.as_deref_mut() {
            s.check(clause, title, symbol, value, Comparison::LessOrEqual, limit);
        }
    }
}

/// Records the available strength φ·Rn (LRFD) or Rn/Ω (ASD) and returns it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn available_traced(
    tr: &mut Tr,
    method: DesignMethod,
    clause: &str,
    title: &str,
    symbol: &str,
    nominal_symbol: &str,
    nominal: f64,
    (phi_symbol, phi): (&str, f64),
    (omega_symbol, omega): (&str, f64),
    unit: TraceUnit,
) -> f64 {
    let available = method.available(nominal, phi, omega);
    if tr.is_on() {
        match method {
            DesignMethod::Lrfd => tr.value(
                clause,
                title,
                symbol,
                &format!("{{{phi_symbol}}}·{{{nominal_symbol}}}"),
                &[
                    (phi_symbol, phi, U::Dimensionless),
                    (nominal_symbol, nominal, unit),
                ],
                available,
                unit,
            ),
            DesignMethod::Asd => tr.value(
                clause,
                title,
                symbol,
                &format!("{{{nominal_symbol}}}/{{{omega_symbol}}}"),
                &[
                    (nominal_symbol, nominal, unit),
                    (omega_symbol, omega, U::Dimensionless),
                ],
                available,
                unit,
            ),
        };
    }
    available
}

/// Records `symbol = min(inputs…)` over the finite candidates.
pub(crate) fn min_traced(
    tr: &mut Tr,
    clause: &str,
    title: &str,
    symbol: &str,
    candidates: &[(&str, f64)],
    value: f64,
    unit: TraceUnit,
) {
    if !tr.is_on() {
        return;
    }
    let finite: Vec<(&str, f64, TraceUnit)> = candidates
        .iter()
        .filter(|c| c.1.is_finite())
        .map(|&(s, v)| (s, v, unit))
        .collect();
    let list = finite
        .iter()
        .map(|c| format!("{{{}}}", c.0))
        .collect::<Vec<_>>()
        .join(", ");
    let expression = if finite.len() == 1 {
        list
    } else {
        format!("min({list})")
    };
    tr.value(clause, title, symbol, &expression, &finite, value, unit);
}

/// Local axis about which a member bends. For single angles the flexural
/// checks use the principal axes: `Axis33` stands for the major principal
/// axis w and `Axis22` for the minor principal axis z (see [`crate::angles`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum BendingAxis {
    /// Bending about local 3 (moment M3).
    Axis33,
    /// Bending about local 2 (moment M2).
    Axis22,
}

/// Sign information of the moment for shapes whose flexural strength depends
/// on which side is in compression (tees, double angles, single angles).
/// Positive moments follow the analysis convention (positive M3 compresses
/// the +2 face); for single angles they are the principal moments Mw, Mz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MomentSense {
    /// Sign of the moment at the point: `Some(true)` positive, `Some(false)`
    /// negative, `None` unknown or zero (the weaker sense governs).
    pub at_point: Option<bool>,
    /// The unbraced segment has positive / negative moment somewhere.
    pub segment_positive: bool,
    pub segment_negative: bool,
}

impl MomentSense {
    /// Nothing known: both senses are checked and the weaker governs.
    pub const UNKNOWN: MomentSense = MomentSense { at_point: None, segment_positive: true, segment_negative: true };

    /// Sense of a moment diagram on the segment `[a, b]` (`stations`,
    /// `moments`) at the moment `at` of the point. Values within a small
    /// fraction of the largest moment of the diagram count as zero.
    pub fn of_segment(stations: &[f64], moments: &[f64], a: f64, b: f64, at: f64) -> Self {
        let scale = moments.iter().fold(at.abs(), |m, v| m.max(v.abs()));
        let tol = 1e-9 * scale.max(1e-300);
        let ends = [
            crate::interaction::interpolate(stations, moments, a),
            crate::interaction::interpolate(stations, moments, b),
        ];
        let inside = stations.iter().zip(moments).filter(|(x, _)| **x > a && **x < b).map(|(_, m)| *m);
        let (mut pos, mut neg) = (false, false);
        for m in ends.into_iter().chain(inside) {
            pos |= m > tol;
            neg |= m < -tol;
        }
        let at_point = if at > tol {
            Some(true)
        } else if at < -tol {
            Some(false)
        } else {
            None
        };
        Self { at_point, segment_positive: pos || at_point == Some(true), segment_negative: neg || at_point == Some(false) }
    }

    /// The same segment information with the point taken as `positive`.
    pub(crate) fn with_point(self, positive: bool) -> Self {
        Self {
            at_point: Some(positive),
            segment_positive: self.segment_positive || positive,
            segment_negative: self.segment_negative || !positive,
        }
    }
}

// ---------------------------------------------------------------------------
// Tension (chapter D)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TensionStrength {
    /// Yielding on the gross section, Fy·Ag (D2-1).
    pub pn_yield: f64,
    /// Rupture on the effective net section, Fu·Ae (D2-2).
    pub pn_rupture: f64,
    /// Governing nominal strength.
    pub nominal: f64,
    pub phi: f64,
    pub omega: f64,
    pub available: f64,
    pub equation: &'static str,
}

/// AISC 360-16 D2: the smaller available strength of gross yielding and net
/// rupture, with `net_area_ratio` = Ae/Ag (no separate shear lag factor).
pub fn tension(sec: &SteelSection, net_area_ratio: f64, method: DesignMethod) -> TensionStrength {
    tension_with(sec, net_area_ratio, 1.0, method, &mut Tr::off())
}

/// [`tension`] that also records the calculation in `trace`.
pub fn tension_traced(
    sec: &SteelSection,
    net_area_ratio: f64,
    method: DesignMethod,
    trace: &mut TraceSection,
) -> TensionStrength {
    tension_with(sec, net_area_ratio, 1.0, method, &mut Tr::on(trace))
}

/// [`tension`] with the effective net area Ae = U·An of D3: `net_area_ratio`
/// is An/Ag and `shear_lag` the factor U of Table D3.1.
pub fn tension_with_shear_lag(
    sec: &SteelSection,
    net_area_ratio: f64,
    shear_lag: f64,
    method: DesignMethod,
) -> TensionStrength {
    tension_with(sec, net_area_ratio, shear_lag, method, &mut Tr::off())
}

pub(crate) fn tension_with(
    sec: &SteelSection,
    net_area_ratio: f64,
    shear_lag: f64,
    method: DesignMethod,
    tr: &mut Tr,
) -> TensionStrength {
    let ag = sec.area();
    let pn_yield = tr.value(
        "D2-1",
        "Nominal strength for yielding of the gross section",
        "Pn,y",
        "{Fy}·{Ag}",
        &[("Fy", sec.fy, U::Stress), ("Ag", ag, U::Area)],
        sec.fy * ag,
        U::Force,
    );
    // A material without Fu cannot rupture-check; yielding alone then governs.
    let pn_rupture = if sec.fu > 0.0 && shear_lag != 1.0 {
        let ae = tr.value(
            "D3-1",
            "Effective net area with the shear lag factor",
            "Ae",
            "{U}·({An/Ag})·{Ag}",
            &[
                ("U", shear_lag, U::Dimensionless),
                ("An/Ag", net_area_ratio, U::Dimensionless),
                ("Ag", ag, U::Area),
            ],
            shear_lag * net_area_ratio * ag,
            U::Area,
        );
        tr.value(
            "D2-2",
            "Nominal strength for rupture of the effective net section",
            "Pn,r",
            "{Fu}·{Ae}",
            &[("Fu", sec.fu, U::Stress), ("Ae", ae, U::Area)],
            sec.fu * ae,
            U::Force,
        )
    } else if sec.fu > 0.0 {
        if sec.shape.is_angle_or_tee() {
            tr.note(|| {
                "Shear lag factor U = 1 (D3): enter U from Table D3.1 for angles and tees \
                 connected through one leg or the flange only."
                    .into()
            });
        }
        tr.value(
            "D2-2",
            "Nominal strength for rupture of the effective net section",
            "Pn,r",
            "{Fu}·({Ae/Ag})·{Ag}",
            &[
                ("Fu", sec.fu, U::Stress),
                ("Ae/Ag", net_area_ratio, U::Dimensionless),
                ("Ag", ag, U::Area),
            ],
            sec.fu * net_area_ratio * ag,
            U::Force,
        )
    } else {
        tr.note(|| {
            "The material has no tensile strength Fu, so only yielding of the gross section \
             is checked."
                .into()
        });
        f64::INFINITY
    };
    let yield_avail = method.available(pn_yield, 0.90, 1.67);
    let rupture_avail = method.available(pn_rupture, 0.75, 2.00);
    available_traced(
        tr,
        method,
        "D2",
        "Available strength for yielding",
        "Pc,y",
        "Pn,y",
        pn_yield,
        ("φt,y", 0.90),
        ("Ωt,y", 1.67),
        U::Force,
    );
    if pn_rupture.is_finite() {
        available_traced(
            tr,
            method,
            "D2",
            "Available strength for rupture",
            "Pc,r",
            "Pn,r",
            pn_rupture,
            ("φt,r", 0.75),
            ("Ωt,r", 2.00),
            U::Force,
        );
    }
    let out = if rupture_avail < yield_avail {
        tr.note(|| "Rupture of the net section gives the lower available strength (D2-2).".into());
        TensionStrength {
            pn_yield,
            pn_rupture,
            nominal: pn_rupture,
            phi: 0.75,
            omega: 2.00,
            available: rupture_avail,
            equation: "D2-2 tensile rupture",
        }
    } else {
        tr.note(|| {
            "Yielding of the gross section gives the lower available strength (D2-1).".into()
        });
        TensionStrength {
            pn_yield,
            pn_rupture,
            nominal: pn_yield,
            phi: 0.90,
            omega: 1.67,
            available: yield_avail,
            equation: "D2-1 tensile yielding",
        }
    };
    min_traced(
        tr,
        "D2",
        "Available tensile strength",
        "Pc",
        &[("Pc,y", yield_avail), ("Pc,r", rupture_avail)],
        out.available,
        U::Force,
    );
    out
}

// ---------------------------------------------------------------------------
// Compression (chapter E)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompressionStrength {
    /// Effective lengths for buckling about local 3, local 2, and for torsion.
    pub lc33: f64,
    pub lc22: f64,
    pub lcz: f64,
    /// Lc/r about local 3 and local 2.
    pub slenderness_33: f64,
    pub slenderness_22: f64,
    /// Elastic buckling stresses: flexural about 3 and 2 (E3-4), and the
    /// torsional / flexural-torsional value (E4) where it applies.
    pub fe_33: f64,
    pub fe_22: f64,
    pub fe_torsional: Option<f64>,
    /// Governing elastic buckling stress.
    pub fe: f64,
    /// Critical stress (E3-2 or E3-3).
    pub fcr: f64,
    /// Effective area (equals Ag unless an element is slender, E7).
    pub ae: f64,
    pub nominal: f64,
    pub phi: f64,
    pub omega: f64,
    pub available: f64,
    /// Buckling mode and equation, e.g. "E3 flexural buckling (E3-2)".
    pub equation: String,
}

pub(crate) fn euler_stress(e: f64, slenderness: f64) -> f64 {
    if slenderness > 0.0 {
        PI * PI * e / (slenderness * slenderness)
    } else {
        f64::INFINITY
    }
}

/// Critical stress from the elastic buckling stress: the inelastic branch
/// while Fy/Fe ≤ 2.25 (E3-2), the elastic branch beyond (E3-3).
pub fn critical_stress(fy: f64, fe: f64) -> (f64, &'static str) {
    critical_stress_with(fy, fe, &mut Tr::off())
}

pub(crate) fn critical_stress_with(fy: f64, fe: f64, tr: &mut Tr) -> (f64, &'static str) {
    let ratio = tr.value(
        "E3",
        "Ratio of the yield stress to the elastic buckling stress",
        "Fy/Fe",
        "{Fy}/{Fe}",
        &[("Fy", fy, U::Stress), ("Fe", fe, U::Stress)],
        fy / fe,
        U::Dimensionless,
    );
    if ratio <= 2.25 {
        tr.note(|| {
            format!(
                "Fy/Fe = {ratio:.3} does not exceed 2.25: the member buckles inelastically, \
                 so the inelastic branch (E3-2) gives Fcr."
            )
        });
        let fcr = tr.value(
            "E3-2",
            "Critical stress, inelastic buckling",
            "Fcr",
            "0.658^({Fy/Fe})·{Fy}",
            &[("Fy/Fe", ratio, U::Dimensionless), ("Fy", fy, U::Stress)],
            0.658f64.powf(ratio) * fy,
            U::Stress,
        );
        (fcr, "E3-2")
    } else {
        tr.note(|| {
            format!(
                "Fy/Fe = {ratio:.3} exceeds 2.25: the member buckles elastically, so the \
                 elastic branch (E3-3) gives Fcr."
            )
        });
        let fcr = tr.value(
            "E3-3",
            "Critical stress, elastic buckling",
            "Fcr",
            "0.877·{Fe}",
            &[("Fe", fe, U::Stress)],
            0.877 * fe,
            U::Stress,
        );
        (fcr, "E3-3")
    }
}

/// AISC 360-16 E3 / E4 / E7 compressive strength. `lc33`, `lc22` are the
/// effective lengths for flexural buckling about local 3 and 2, `lcz` for
/// torsional buckling.
pub fn compression(
    sec: &SteelSection,
    class: &Classification,
    lc33: f64,
    lc22: f64,
    lcz: f64,
    method: DesignMethod,
) -> Result<CompressionStrength, String> {
    compression_with(sec, class, lc33, lc22, lcz, method, None, &mut Tr::off())
}

/// [`compression`] of a single angle evaluated as a member of a truss or an
/// individual member loaded through one leg (E5), see [`crate::angles::AngleMember`].
/// Other shapes ignore `member`.
#[allow(clippy::too_many_arguments)]
pub fn compression_of_member(
    sec: &SteelSection,
    class: &Classification,
    lc33: f64,
    lc22: f64,
    lcz: f64,
    method: DesignMethod,
    member: crate::angles::AngleMember,
) -> Result<CompressionStrength, String> {
    compression_with(sec, class, lc33, lc22, lcz, method, Some(member), &mut Tr::off())
}

/// [`compression`] that also records the calculation in `trace`.
#[allow(clippy::too_many_arguments)]
pub fn compression_traced(
    sec: &SteelSection,
    class: &Classification,
    lc33: f64,
    lc22: f64,
    lcz: f64,
    method: DesignMethod,
    trace: &mut TraceSection,
) -> Result<CompressionStrength, String> {
    compression_with(sec, class, lc33, lc22, lcz, method, None, &mut Tr::on(trace))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn compression_with(
    sec: &SteelSection,
    class: &Classification,
    lc33: f64,
    lc22: f64,
    lcz: f64,
    method: DesignMethod,
    member: Option<crate::angles::AngleMember>,
    tr: &mut Tr,
) -> Result<CompressionStrength, String> {
    if matches!(sec.shape, SteelShape::Angle { .. }) {
        return crate::angles::angle_compression(sec, class, lc33, lc22, lcz, method, member, tr);
    }
    let p = &sec.props;
    let ag = p.area;
    let (e, fy) = (sec.e, sec.fy);
    let r33 = tr.value(
        "E2",
        "Radius of gyration about axis 3",
        "r33",
        "√({I33}/{A})",
        &[("I33", p.i33, U::Inertia), ("A", ag, U::Area)],
        sec.r33(),
        U::Length,
    );
    let r22 = tr.value(
        "E2",
        "Radius of gyration about axis 2",
        "r22",
        "√({I22}/{A})",
        &[("I22", p.i22, U::Inertia), ("A", ag, U::Area)],
        sec.r22(),
        U::Length,
    );
    let slenderness_33 = tr.value(
        "E2",
        "Slenderness for buckling about axis 3",
        "Lc33/r33",
        "{Lc33}/{r33}",
        &[("Lc33", lc33, U::Length), ("r33", r33, U::Length)],
        lc33 / r33,
        U::Dimensionless,
    );
    let slenderness_22 = tr.value(
        "E2",
        "Slenderness for buckling about axis 2",
        "Lc22/r22",
        "{Lc22}/{r22}",
        &[("Lc22", lc22, U::Length), ("r22", r22, U::Length)],
        lc22 / r22,
        U::Dimensionless,
    );
    let fe_33 = tr.value(
        "E3-4",
        "Elastic flexural buckling stress about axis 3",
        "Fe33",
        "π²·{E}/({Lc33/r33})²",
        &[
            ("E", e, U::Stress),
            ("Lc33/r33", slenderness_33, U::Dimensionless),
        ],
        euler_stress(e, slenderness_33),
        U::Stress,
    );
    let fe_22 = tr.value(
        "E3-4",
        "Elastic flexural buckling stress about axis 2",
        "Fe22",
        "π²·{E}/({Lc22/r22})²",
        &[
            ("E", e, U::Stress),
            ("Lc22/r22", slenderness_22, U::Dimensionless),
        ],
        euler_stress(e, slenderness_22),
        U::Stress,
    );

    // E4: torsional buckling of doubly symmetric I (E4-2) and
    // flexural-torsional buckling of channels (E4-5, with the axis of symmetry
    // being local 3 for a channel). Closed and solid sections are not
    // susceptible (E4 scope).
    let warping_term = |cw: f64| {
        if lcz > 0.0 {
            PI * PI * e * cw / (lcz * lcz)
        } else {
            f64::INFINITY
        }
    };
    let torsion_inputs = [
        ("E", e, U::Stress),
        ("Cw", sec.cw, U::Warping),
        ("Lcz", lcz, U::Length),
        ("G", sec.g, U::Stress),
        ("J", p.torsion, U::Inertia),
    ];
    let fe_torsional = match sec.shape {
        SteelShape::I { .. } => Some(tr.value(
            "E4-2",
            "Elastic torsional buckling stress (doubly symmetric member)",
            "Fe,t",
            "(π²·{E}·{Cw}/{Lcz}² + {G}·{J})/({I33} + {I22})",
            &[
                torsion_inputs[0],
                torsion_inputs[1],
                torsion_inputs[2],
                torsion_inputs[3],
                torsion_inputs[4],
                ("I33", p.i33, U::Inertia),
                ("I22", p.i22, U::Inertia),
            ],
            (warping_term(sec.cw) + sec.g * p.torsion) / (p.i33 + p.i22),
            U::Stress,
        )),
        SteelShape::Channel { .. } => {
            let ro2 = tr.value(
                "E4-9",
                "Polar radius of gyration about the shear centre, squared",
                "ro²",
                "{xo}² + ({I33} + {I22})/{A}",
                &[
                    ("xo", sec.xo, U::Length),
                    ("I33", p.i33, U::Inertia),
                    ("I22", p.i22, U::Inertia),
                    ("A", ag, U::Area),
                ],
                sec.xo * sec.xo + (p.i33 + p.i22) / ag,
                U::Area,
            );
            let h = tr.value(
                "E4-8",
                "Flexural constant",
                "H",
                "1 − {xo}²/{ro²}",
                &[("xo", sec.xo, U::Length), ("ro²", ro2, U::Area)],
                1.0 - sec.xo * sec.xo / ro2,
                U::Dimensionless,
            );
            let fez = tr.value(
                "E4-7",
                "Elastic torsional buckling stress about the shear centre",
                "Fez",
                "(π²·{E}·{Cw}/{Lcz}² + {G}·{J})/({A}·{ro²})",
                &[
                    torsion_inputs[0],
                    torsion_inputs[1],
                    torsion_inputs[2],
                    torsion_inputs[3],
                    torsion_inputs[4],
                    ("A", ag, U::Area),
                    ("ro²", ro2, U::Area),
                ],
                (warping_term(sec.cw) + sec.g * p.torsion) / (ag * ro2),
                U::Stress,
            );
            let fes = fe_33;
            tr.note(|| {
                "The channel's axis of symmetry is local 3, so Fe33 is the flexural buckling \
                 stress that couples with torsion."
                    .into()
            });
            if fez.is_infinite() || fes.is_infinite() {
                Some(fez.min(fes))
            } else {
                let sum = fes + fez;
                Some(tr.value(
                    "E4-5",
                    "Elastic flexural-torsional buckling stress",
                    "Fe,t",
                    "({Fe33} + {Fez})/(2·{H})·[1 − √(1 − 4·{Fe33}·{Fez}·{H}/({Fe33} + {Fez})²)]",
                    &[
                        ("Fe33", fes, U::Stress),
                        ("Fez", fez, U::Stress),
                        ("H", h, U::Dimensionless),
                    ],
                    sum / (2.0 * h) * (1.0 - (1.0 - 4.0 * fes * fez * h / (sum * sum)).sqrt()),
                    U::Stress,
                ))
            }
        }
        SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. } => {
            Some(crate::angles::singly_symmetric_fe(sec, fe_22, tr))
        }
        _ => {
            tr.note(|| {
                "Closed and solid sections are not prone to torsional buckling; only \
                 flexural buckling is considered."
                    .into()
            });
            None
        }
    };

    let mut fe = fe_33.min(fe_22);
    let mut mode = "E3 flexural buckling";
    if let Some(ft) = fe_torsional {
        if ft < fe {
            fe = ft;
            mode = match sec.shape {
                SteelShape::Channel { .. } | SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. } => {
                    "E4 flexural-torsional buckling"
                }
                _ => "E4 torsional buckling",
            };
        }
    }
    let mut candidates = vec![("Fe33", fe_33), ("Fe22", fe_22)];
    if let Some(ft) = fe_torsional {
        candidates.push(("Fe,t", ft));
    }
    min_traced(
        tr,
        "E3",
        "Governing elastic buckling stress",
        "Fe",
        &candidates,
        fe,
        U::Stress,
    );
    tr.note(|| format!("The lowest elastic buckling stress governs: {mode}."));
    let (fcr, branch) = if fe.is_infinite() {
        tr.note(|| "No buckling length: the critical stress equals the yield stress.".into());
        let fcr = tr.value(
            "E3",
            "Critical stress without buckling",
            "Fcr",
            "{Fy}",
            &[("Fy", fy, U::Stress)],
            fy,
            U::Stress,
        );
        (fcr, "E3-2")
    } else {
        critical_stress_with(fy, fe, tr)
    };

    let slender = class.has_slender_compression_element();
    let (ae, slender_note) = if slender {
        tr.note(|| {
            "At least one element is slender for axial compression, so the effective area \
             is used (E7)."
                .into()
        });
        (
            effective_area(sec, class, fcr, tr)?,
            ", E7 slender elements",
        )
    } else {
        tr.note(|| {
            "No element is slender for axial compression: the full area is effective.".into()
        });
        let ae = tr.value(
            "E3",
            "Effective area (full section)",
            "Ae",
            "{Ag}",
            &[("Ag", ag, U::Area)],
            ag,
            U::Area,
        );
        (ae, "")
    };
    let nominal = tr.value(
        if slender { "E7-1" } else { "E3-1" },
        "Nominal compressive strength",
        "Pn",
        "{Fcr}·{Ae}",
        &[("Fcr", fcr, U::Stress), ("Ae", ae, U::Area)],
        fcr * ae,
        U::Force,
    );
    let available = available_traced(
        tr,
        method,
        "E1",
        "Available compressive strength",
        "Pc",
        "Pn",
        nominal,
        ("φc", 0.90),
        ("Ωc", 1.67),
        U::Force,
    );
    Ok(CompressionStrength {
        lc33,
        lc22,
        lcz,
        slenderness_33,
        slenderness_22,
        fe_33,
        fe_22,
        fe_torsional,
        fe,
        fcr,
        ae,
        nominal,
        phi: 0.90,
        omega: 1.67,
        available,
        equation: format!("{mode} ({branch}{slender_note})"),
    })
}

/// E7.1 effective width of one slender element: unchanged while
/// λ ≤ λr·√(Fy/Fcr) (E7-2), otherwise reduced by E7-3 with the elastic local
/// buckling stress Fel = (c2·λr/λ)²·Fy (E7-5). `c1`, `c2` are the imperfection
/// adjustment factors of Table E7.1.
pub fn effective_width(b: f64, t: f64, lambda_r: f64, c1: f64, c2: f64, fy: f64, fcr: f64) -> f64 {
    effective_width_with(b, t, lambda_r, (c1, c2), fy, fcr, "", &mut Tr::off())
}

/// [`effective_width`] with trace symbols suffixed by `tag` (e.g. "f", "w").
#[allow(clippy::too_many_arguments)]
pub(crate) fn effective_width_with(
    b: f64,
    t: f64,
    lambda_r: f64,
    (c1, c2): (f64, f64),
    fy: f64,
    fcr: f64,
    tag: &str,
    tr: &mut Tr,
) -> f64 {
    let lambda = b / t;
    let limit = lambda_r * (fy / fcr).sqrt();
    if !tr.is_on() {
        if lambda <= limit {
            return b;
        }
        let fel = (c2 * lambda_r / lambda).powi(2) * fy;
        let k = (fel / fcr).sqrt();
        return (b * (1.0 - c1 * k) * k).clamp(0.0, b);
    }
    let s = |base: &str| format!("{base},{tag}");
    let (sb, st, sl, slr, slim, sfel, sbe) = (
        s("b"),
        s("t"),
        s("λ"),
        s("λr"),
        s("λlim"),
        s("Fel"),
        s("be"),
    );
    tr.value("E7.1", "Element width", &sb, "", &[], b, U::Length);
    tr.value("E7.1", "Element thickness", &st, "", &[], t, U::Length);
    tr.value(
        "E7.1",
        "Width-to-thickness ratio",
        &sl,
        &format!("{{{sb}}}/{{{st}}}"),
        &[(&sb, b, U::Length), (&st, t, U::Length)],
        lambda,
        U::Dimensionless,
    );
    tr.value(
        "E7.1",
        "Limit for a fully effective width at Fcr",
        &slim,
        &format!("{{{slr}}}·√({{Fy}}/{{Fcr}})"),
        &[
            (&slr, lambda_r, U::Dimensionless),
            ("Fy", fy, U::Stress),
            ("Fcr", fcr, U::Stress),
        ],
        limit,
        U::Dimensionless,
    );
    if lambda <= limit {
        tr.note(|| format!("{sl} does not exceed {slim}: the full width is effective (E7-2)."));
        return tr.value(
            "E7-2",
            "Effective width (full width)",
            &sbe,
            &format!("{{{sb}}}"),
            &[(&sb, b, U::Length)],
            b,
            U::Length,
        );
    }
    tr.note(|| format!("{sl} exceeds {slim}: the width is reduced for local buckling (E7-3)."));
    let fel = tr.value(
        "E7-5",
        "Elastic local buckling stress",
        &sfel,
        &format!("({{c2}}·{{{slr}}}/{{{sl}}})²·{{Fy}}"),
        &[
            ("c2", c2, U::Dimensionless),
            (&slr, lambda_r, U::Dimensionless),
            (&sl, lambda, U::Dimensionless),
            ("Fy", fy, U::Stress),
        ],
        (c2 * lambda_r / lambda).powi(2) * fy,
        U::Stress,
    );
    let k = (fel / fcr).sqrt();
    tr.value(
        "E7-3",
        "Effective width (between 0 and the full width)",
        &sbe,
        &format!("{{{sb}}}·(1 − {{c1}}·√({{{sfel}}}/{{Fcr}}))·√({{{sfel}}}/{{Fcr}})"),
        &[
            (&sb, b, U::Length),
            ("c1", c1, U::Dimensionless),
            (&sfel, fel, U::Stress),
            ("Fcr", fcr, U::Stress),
        ],
        (b * (1.0 - c1 * k) * k).clamp(0.0, b),
        U::Length,
    )
}

/// Width lost to local buckling, `(b − be)·t`, of one element.
#[allow(clippy::too_many_arguments)]
pub(crate) fn area_loss(
    b: f64,
    t: f64,
    lambda_r: f64,
    c: (f64, f64),
    fy: f64,
    fcr: f64,
    tag: &str,
    tr: &mut Tr,
) -> f64 {
    let be = effective_width_with(b, t, lambda_r, c, fy, fcr, tag, tr);
    let loss = (b - be) * t;
    if tr.is_on() {
        let (sb, sbe, st, sloss) = (
            format!("b,{tag}"),
            format!("be,{tag}"),
            format!("t,{tag}"),
            format!("ΔA,{tag}"),
        );
        tr.value(
            "E7.1",
            "Ineffective area of one element",
            &sloss,
            &format!("({{{sb}}} − {{{sbe}}})·{{{st}}}"),
            &[
                (&sb, b, U::Length),
                (&sbe, be, U::Length),
                (&st, t, U::Length),
            ],
            loss,
            U::Area,
        );
    }
    loss
}

/// E7 effective area at the critical stress `fcr`.
pub(crate) fn effective_area(
    sec: &SteelSection,
    class: &Classification,
    fcr: f64,
    tr: &mut Tr,
) -> Result<f64, String> {
    let ag = sec.area();
    let fy = sec.fy;
    let lr = |name: &str| {
        Classification::element(&class.compression, name)
            .map(|e| e.lambda_r)
            .unwrap_or(0.0)
    };
    // Table E7.1 factors.
    const STIFFENED: (f64, f64) = (0.18, 1.31);
    const HSS_WALL: (f64, f64) = (0.20, 1.38);
    const UNSTIFFENED: (f64, f64) = (0.22, 1.49);
    let factors = |tr: &mut Tr, what: &str, c: (f64, f64)| {
        tr.note(|| {
            format!(
                "{what}: imperfection factors c1 = {}, c2 = {} (Table E7.1).",
                c.0, c.1
            )
        });
    };
    let ae = match sec.shape {
        SteelShape::I { bf, tf, tw, .. } => {
            factors(tr, "Flanges (unstiffened)", UNSTIFFENED);
            let lf = area_loss(bf / 2.0, tf, lr("flange"), UNSTIFFENED, fy, fcr, "f", tr);
            factors(tr, "Web (stiffened)", STIFFENED);
            let lw = area_loss(sec.web_height(), tw, lr("web"), STIFFENED, fy, fcr, "w", tr);
            tr.value(
                "E7",
                "Effective area: four flange outstands and the web",
                "Ae'",
                "{Ag} − 4·{ΔA,f} − {ΔA,w}",
                &[
                    ("Ag", ag, U::Area),
                    ("ΔA,f", lf, U::Area),
                    ("ΔA,w", lw, U::Area),
                ],
                ag - 4.0 * lf - lw,
                U::Area,
            )
        }
        SteelShape::Channel { bf, tf, tw, .. } => {
            factors(tr, "Flanges (unstiffened)", UNSTIFFENED);
            let lf = area_loss(bf, tf, lr("flange"), UNSTIFFENED, fy, fcr, "f", tr);
            factors(tr, "Web (stiffened)", STIFFENED);
            let lw = area_loss(sec.web_height(), tw, lr("web"), STIFFENED, fy, fcr, "w", tr);
            tr.value(
                "E7",
                "Effective area: two flanges and the web",
                "Ae'",
                "{Ag} − 2·{ΔA,f} − {ΔA,w}",
                &[
                    ("Ag", ag, U::Area),
                    ("ΔA,f", lf, U::Area),
                    ("ΔA,w", lw, U::Area),
                ],
                ag - 2.0 * lf - lw,
                U::Area,
            )
        }
        SteelShape::Tube { tf, tw, .. } => {
            let (b_flat, h_flat) = sec.tube_flats();
            factors(tr, "HSS walls", HSS_WALL);
            let l3 = area_loss(b_flat, tf, lr("flange"), HSS_WALL, fy, fcr, "3", tr);
            let l2 = area_loss(h_flat, tw, lr("web"), HSS_WALL, fy, fcr, "2", tr);
            tr.value(
                "E7",
                "Effective area: two walls parallel to each axis",
                "Ae'",
                "{Ag} − 2·{ΔA,3} − 2·{ΔA,2}",
                &[
                    ("Ag", ag, U::Area),
                    ("ΔA,3", l3, U::Area),
                    ("ΔA,2", l2, U::Area),
                ],
                ag - 2.0 * l3 - 2.0 * l2,
                U::Area,
            )
        }
        SteelShape::Pipe { od, t } => {
            // E7.2(c): round HSS between 0.11E/Fy and 0.45E/Fy.
            let dt = od / t;
            let e_fy = sec.e / fy;
            if dt > 0.45 * e_fy {
                return Err(format!(
                    "round HSS D/t = {dt:.1} exceeds 0.45E/Fy = {:.1}: slender pipe compression not supported",
                    0.45 * e_fy
                ));
            }
            tr.value(
                "E7-7",
                "Effective area of a slender round HSS",
                "Ae'",
                "(0.038·{E}/({Fy}·{D/t}) + 2/3)·{Ag}",
                &[
                    ("E", sec.e, U::Stress),
                    ("Fy", fy, U::Stress),
                    ("D/t", dt, U::Dimensionless),
                    ("Ag", ag, U::Area),
                ],
                (0.038 * e_fy / dt + 2.0 / 3.0) * ag,
                U::Area,
            )
        }
        SteelShape::Bar { .. } | SteelShape::Rod { .. } => ag,
        SteelShape::Angle { .. } | SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. } => {
            factors(tr, "Legs, flanges and stems (unstiffened)", UNSTIFFENED);
            crate::angles::effective_area_open(sec, class, fcr, UNSTIFFENED, tr)
        }
    };
    Ok(tr.value(
        "E7",
        "Effective area (not above the gross area)",
        "Ae",
        "min({Ae'}, {Ag})",
        &[("Ae'", ae, U::Area), ("Ag", ag, U::Area)],
        ae.min(ag),
        U::Area,
    ))
}

// ---------------------------------------------------------------------------
// Flexure (chapter F)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlexureStrength {
    pub axis: BendingAxis,
    /// Plastic moment Fy·Z (before any 1.6·My cap).
    pub mp: f64,
    /// Unbraced length and Cb used for lateral-torsional buckling.
    pub lb: f64,
    pub cb: f64,
    /// Limiting unbraced lengths (None where LTB does not apply).
    pub lp: Option<f64>,
    pub lr: Option<f64>,
    pub nominal: f64,
    pub phi: f64,
    pub omega: f64,
    pub available: f64,
    /// Governing limit state and equation.
    pub equation: &'static str,
}

/// Candidate limit-state values; the smallest governs. Each carries the
/// trace symbol under which it was recorded.
pub(crate) struct Limits(Vec<(f64, &'static str, &'static str)>);

impl Limits {
    pub(crate) fn new() -> Self {
        Self(Vec::new())
    }
    pub(crate) fn add(&mut self, value: f64, eq: &'static str, symbol: &'static str) {
        self.0.push((value, eq, symbol));
    }
    fn governing(&self) -> (f64, &'static str) {
        self.0
            .iter()
            .map(|&(v, eq, _)| (v, eq))
            .fold((f64::INFINITY, ""), |a, b| if b.0 < a.0 { b } else { a })
    }
}

/// Linear transition used by the inelastic LTB branches:
/// Cb·[Mmax − (Mmax − Mlow)·(Lb − Lp)/(Lr − Lp)].
fn ltb_linear(cb: f64, m_max: f64, m_low: f64, lb: f64, lp: f64, lr: f64) -> f64 {
    cb * (m_max - (m_max - m_low) * (lb - lp) / (lr - lp))
}

/// Linear interpolation between λp and λr used by the local-buckling branches.
fn lb_linear(m_max: f64, m_low: f64, lambda: f64, lp: f64, lr: f64) -> f64 {
    m_max - (m_max - m_low) * (lambda - lp) / (lr - lp)
}

/// Nominal flexural strength about `axis` for unbraced length `lb` and
/// moment-gradient factor `cb`.
pub fn flexure(
    sec: &SteelSection,
    class: &Classification,
    axis: BendingAxis,
    lb: f64,
    cb: f64,
    method: DesignMethod,
) -> Result<FlexureStrength, String> {
    flexure_with(sec, class, axis, lb, cb, method, MomentSense::UNKNOWN, &mut Tr::off())
}

/// [`flexure`] for a known sense of the moment (tees, double angles and
/// single angles depend on which side is in compression; other shapes
/// ignore `sense`).
#[allow(clippy::too_many_arguments)]
pub fn flexure_for(
    sec: &SteelSection,
    class: &Classification,
    axis: BendingAxis,
    lb: f64,
    cb: f64,
    method: DesignMethod,
    sense: MomentSense,
) -> Result<FlexureStrength, String> {
    flexure_with(sec, class, axis, lb, cb, method, sense, &mut Tr::off())
}

/// [`flexure`] that also records the calculation in `trace`.
#[allow(clippy::too_many_arguments)]
pub fn flexure_traced(
    sec: &SteelSection,
    class: &Classification,
    axis: BendingAxis,
    lb: f64,
    cb: f64,
    method: DesignMethod,
    trace: &mut TraceSection,
) -> Result<FlexureStrength, String> {
    flexure_with(sec, class, axis, lb, cb, method, MomentSense::UNKNOWN, &mut Tr::on(trace))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn flexure_with(
    sec: &SteelSection,
    class: &Classification,
    axis: BendingAxis,
    lb: f64,
    cb: f64,
    method: DesignMethod,
    sense: MomentSense,
    tr: &mut Tr,
) -> Result<FlexureStrength, String> {
    let mut out = match (sec.shape, axis) {
        (SteelShape::I { .. } | SteelShape::Channel { .. }, BendingAxis::Axis33) => {
            major_i(sec, class, lb, cb, tr)?
        }
        (SteelShape::I { .. } | SteelShape::Channel { .. }, BendingAxis::Axis22) => {
            minor_i(sec, class, tr)
        }
        (SteelShape::Tube { .. }, _) => tube(sec, class, axis, lb, cb, tr)?,
        (SteelShape::Pipe { .. }, _) => pipe(sec, class, tr)?,
        (SteelShape::Bar { .. } | SteelShape::Rod { .. }, _) => solid(sec, axis, lb, cb, tr),
        (SteelShape::Angle { .. } | SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. }, _) => {
            crate::angles::flexure(sec, class, axis, lb, cb, sense, tr)?
        }
    };
    out.axis = axis;
    out.lb = lb;
    out.cb = cb;
    out.phi = 0.90;
    out.omega = 1.67;
    out.available = available_traced(
        tr,
        method,
        "F1",
        "Available flexural strength",
        "Mc",
        "Mn",
        out.nominal,
        ("φb", 0.90),
        ("Ωb", 1.67),
        U::Moment,
    );
    Ok(out)
}

pub(crate) fn result(
    mp: f64,
    lp: Option<f64>,
    lr: Option<f64>,
    limits: &Limits,
    tr: &mut Tr,
) -> FlexureStrength {
    let (nominal, equation) = limits.governing();
    if tr.is_on() {
        let candidates: Vec<(&str, f64)> = limits.0.iter().map(|&(v, _, s)| (s, v)).collect();
        min_traced(
            tr,
            "F1",
            "Nominal flexural strength",
            "Mn",
            &candidates,
            nominal,
            U::Moment,
        );
        tr.note(|| format!("The smallest limit state governs: {equation}."));
    }
    FlexureStrength {
        axis: BendingAxis::Axis33,
        mp,
        lb: 0.0,
        cb: 1.0,
        lp,
        lr,
        nominal,
        phi: 0.90,
        omega: 1.67,
        available: 0.0,
        equation,
    }
}

const E_FY: [(&str, TraceUnit); 2] = [("E", U::Stress), ("Fy", U::Stress)];

/// Records the yielding limit state `Mn,Y = {Mp}` (or a capped plastic moment).
pub(crate) fn yielding(tr: &mut Tr, clause: &str, mp_symbol: &str, value: f64) -> f64 {
    if !tr.is_on() {
        return value;
    }
    tr.value(
        clause,
        "Nominal strength for yielding",
        "Mn,Y",
        &format!("{{{mp_symbol}}}"),
        &[(mp_symbol, value, U::Moment)],
        value,
        U::Moment,
    )
}

fn flange_inputs(flange: &ElementSlenderness) -> [(&'static str, f64, TraceUnit); 3] {
    [
        ("λf", flange.ratio, U::Dimensionless),
        ("λp,f", flange.lambda_p.unwrap_or(0.0), U::Dimensionless),
        ("λr,f", flange.lambda_r, U::Dimensionless),
    ]
}

/// Notes which lateral-torsional buckling range `lb` falls into.
pub(crate) fn ltb_range_note(tr: &mut Tr, lb: f64, lp: f64, lr: f64, inelastic: &str, elastic: &str) {
    tr.note(|| {
        if lb <= lp {
            "Lb does not exceed Lp: lateral-torsional buckling does not reduce the strength."
                .to_string()
        } else if lb <= lr {
            format!("Lp < Lb ≤ Lr: lateral-torsional buckling is inelastic ({inelastic}).")
        } else {
            format!("Lb exceeds Lr: lateral-torsional buckling is elastic ({elastic}).")
        }
    });
}

/// Major-axis (M3) flexure of I-shapes and channels: F2 to F5.
fn major_i(
    sec: &SteelSection,
    class: &Classification,
    lb: f64,
    cb: f64,
    tr: &mut Tr,
) -> Result<FlexureStrength, String> {
    let (d, bf, tf, tw, is_channel) = match sec.shape {
        SteelShape::I { d, bf, tf, tw } => (d, bf, tf, tw, false),
        SteelShape::Channel { d, bf, tf, tw } => (d, bf, tf, tw, true),
        _ => unreachable!(),
    };
    let p = &sec.props;
    let (e, fy) = (sec.e, sec.fy);
    let sx = p.s33;
    let flange = Classification::element(&class.flexure_33, "flange").expect("flange classified");
    let web = Classification::element(&class.flexure_33, "web").expect("web classified");
    let mut limits = Limits::new();

    if is_channel && (flange.class != ElementClass::Compact || web.class != ElementClass::Compact) {
        return Err(
            "channel with noncompact or slender elements in major-axis flexure: not supported"
                .into(),
        );
    }
    let ef = [(E_FY[0].0, e, E_FY[0].1), (E_FY[1].0, fy, E_FY[1].1)];
    let mp = tr.value(
        "F2-1",
        "Plastic moment about axis 3",
        "Mp",
        "{Fy}·{Z33}",
        &[("Fy", fy, U::Stress), ("Z33", p.z33, U::SectionModulus)],
        fy * p.z33,
        U::Moment,
    );
    let ho = tr.value(
        "F2",
        "Distance between the flange centroids",
        "ho",
        "{d} − {tf}",
        &[("d", d, U::Length), ("tf", tf, U::Length)],
        d - tf,
        U::Length,
    );
    let fl_in = flange_inputs(&flange);

    match web.class {
        ElementClass::Compact | ElementClass::Nonslender => {
            // F2 (compact) / F3 (noncompact or slender flange), compact web.
            tr.note(|| {
                if flange.class == ElementClass::Compact {
                    "Compact web and flanges: yielding and lateral-torsional buckling apply (F2)."
                        .into()
                } else {
                    "Compact web with a noncompact or slender flange: F3 applies, i.e. the F2 \
                     limit states plus flange local buckling."
                        .into()
                }
            });
            limits.add(yielding(tr, "F2-1", "Mp", mp), "F2-1 yielding", "Mn,Y");
            let ry = tr.value(
                "F2-5",
                "Radius of gyration about axis 2",
                "r22",
                "√({I22}/{A})",
                &[("I22", p.i22, U::Inertia), ("A", p.area, U::Area)],
                sec.r22(),
                U::Length,
            );
            let lp = tr.value(
                "F2-5",
                "Limiting unbraced length for the plastic moment",
                "Lp",
                "1.76·{r22}·√({E}/{Fy})",
                &[("r22", ry, U::Length), ef[0], ef[1]],
                1.76 * ry * sec.root_e_fy(),
                U::Length,
            ); // F2-5
            let c = if is_channel {
                tr.value(
                    "F2-8b",
                    "Torsional coefficient of a channel",
                    "c",
                    "{ho}/2·√({I22}/{Cw})",
                    &[
                        ("ho", ho, U::Length),
                        ("I22", p.i22, U::Inertia),
                        ("Cw", sec.cw, U::Warping),
                    ],
                    ho / 2.0 * (p.i22 / sec.cw).sqrt(),
                    U::Dimensionless,
                )
            } else {
                tr.value(
                    "F2-8a",
                    "Torsional coefficient of a doubly symmetric I-shape",
                    "c",
                    "1",
                    &[],
                    1.0,
                    U::Dimensionless,
                )
            }; // F2-8
            let rts = tr.value(
                "F2-7",
                "Effective radius of gyration for lateral-torsional buckling",
                "rts",
                "√(√({I22}·{Cw})/{S33})",
                &[
                    ("I22", p.i22, U::Inertia),
                    ("Cw", sec.cw, U::Warping),
                    ("S33", sx, U::SectionModulus),
                ],
                ((p.i22 * sec.cw).sqrt() / sx).sqrt(),
                U::Length,
            ); // F2-7
            let jc = tr.value(
                "F2-6",
                "Torsional stiffness term",
                "Jc/(S33·ho)",
                "{J}·{c}/({S33}·{ho})",
                &[
                    ("J", p.torsion, U::Inertia),
                    ("c", c, U::Dimensionless),
                    ("S33", sx, U::SectionModulus),
                    ("ho", ho, U::Length),
                ],
                p.torsion * c / (sx * ho),
                U::Dimensionless,
            );
            let k = tr.value(
                "F2-6",
                "Stress ratio at 0.7Fy",
                "0.7Fy/E",
                "0.7·{Fy}/{E}",
                &[ef[1], ef[0]],
                0.7 * fy / e,
                U::Dimensionless,
            );
            let lr = tr.value(
                "F2-6",
                "Limiting unbraced length for inelastic lateral-torsional buckling",
                "Lr",
                "1.95·{rts}/({0.7Fy/E})·√({Jc/(S33·ho)} + √(({Jc/(S33·ho)})² + 6.76·({0.7Fy/E})²))",
                &[
                    ("rts", rts, U::Length),
                    ("0.7Fy/E", k, U::Dimensionless),
                    ("Jc/(S33·ho)", jc, U::Dimensionless),
                ],
                1.95 * rts / k * (jc + (jc * jc + 6.76 * k * k).sqrt()).sqrt(),
                U::Length,
            ); // F2-6
            ltb_range_note(tr, lb, lp, lr, "F2-2", "F2-3");
            if lb > lp {
                if lb <= lr {
                    let mr = tr.value(
                        "F2-2",
                        "Moment at the end of the inelastic range",
                        "0.7FyS33",
                        "0.7·{Fy}·{S33}",
                        &[("Fy", fy, U::Stress), ("S33", sx, U::SectionModulus)],
                        0.7 * fy * sx,
                        U::Moment,
                    );
                    limits.add(
                        tr.value(
                            "F2-2",
                            "Nominal strength for inelastic lateral-torsional buckling",
                            "Mn,LTB",
                            "min({Cb}·[{Mp} − ({Mp} − {0.7FyS33})·({Lb} − {Lp})/({Lr} − {Lp})], {Mp})",
                            &[
                                ("Cb", cb, U::Dimensionless),
                                ("Mp", mp, U::Moment),
                                ("0.7FyS33", mr, U::Moment),
                                ("Lb", lb, U::Length),
                                ("Lp", lp, U::Length),
                                ("Lr", lr, U::Length),
                            ],
                            ltb_linear(cb, mp, mr, lb, lp, lr).min(mp),
                            U::Moment,
                        ),
                        "F2-2 LTB (inelastic)",
                        "Mn,LTB",
                    );
                } else {
                    let s = tr.value(
                        "F2-4",
                        "Slenderness for lateral-torsional buckling",
                        "Lb/rts",
                        "{Lb}/{rts}",
                        &[("Lb", lb, U::Length), ("rts", rts, U::Length)],
                        lb / rts,
                        U::Dimensionless,
                    );
                    let fcr = tr.value(
                        "F2-4",
                        "Elastic lateral-torsional buckling stress",
                        "Fcr,LTB",
                        "{Cb}·π²·{E}/({Lb/rts})²·√(1 + 0.078·({Jc/(S33·ho)})·({Lb/rts})²)",
                        &[
                            ("Cb", cb, U::Dimensionless),
                            ef[0],
                            ("Lb/rts", s, U::Dimensionless),
                            ("Jc/(S33·ho)", jc, U::Dimensionless),
                        ],
                        cb * PI * PI * e / (s * s) * (1.0 + 0.078 * jc * s * s).sqrt(),
                        U::Stress,
                    ); // F2-4
                    limits.add(
                        tr.value(
                            "F2-3",
                            "Nominal strength for elastic lateral-torsional buckling",
                            "Mn,LTB",
                            "min({Fcr,LTB}·{S33}, {Mp})",
                            &[
                                ("Fcr,LTB", fcr, U::Stress),
                                ("S33", sx, U::SectionModulus),
                                ("Mp", mp, U::Moment),
                            ],
                            (fcr * sx).min(mp),
                            U::Moment,
                        ),
                        "F2-3 LTB (elastic)",
                        "Mn,LTB",
                    );
                }
            }
            match flange.class {
                ElementClass::Noncompact => limits.add(
                    tr.value(
                        "F3-1",
                        "Nominal strength for flange local buckling (noncompact flange)",
                        "Mn,FLB",
                        "{Mp} − ({Mp} − 0.7·{Fy}·{S33})·({λf} − {λp,f})/({λr,f} − {λp,f})",
                        &[
                            ("Mp", mp, U::Moment),
                            ("Fy", fy, U::Stress),
                            ("S33", sx, U::SectionModulus),
                            fl_in[0],
                            fl_in[1],
                            fl_in[2],
                        ],
                        lb_linear(
                            mp,
                            0.7 * fy * sx,
                            flange.ratio,
                            flange.lambda_p.unwrap_or(0.0),
                            flange.lambda_r,
                        ),
                        U::Moment,
                    ),
                    "F3-1 flange local buckling",
                    "Mn,FLB",
                ),
                ElementClass::Slender => {
                    let h = sec.web_height();
                    let kc = tr.value(
                        "F3-2",
                        "Flange buckling coefficient (kept within 0.35 to 0.76)",
                        "kc",
                        "4/√({h}/{tw})",
                        &[("h", h, U::Length), ("tw", tw, U::Length)],
                        kc_factor(h / tw),
                        U::Dimensionless,
                    );
                    limits.add(
                        tr.value(
                            "F3-2",
                            "Nominal strength for flange local buckling (slender flange)",
                            "Mn,FLB",
                            "0.9·{E}·{kc}·{S33}/{λf}²",
                            &[
                                ef[0],
                                ("kc", kc, U::Dimensionless),
                                ("S33", sx, U::SectionModulus),
                                fl_in[0],
                            ],
                            0.9 * e * kc * sx / (flange.ratio * flange.ratio),
                            U::Moment,
                        ),
                        "F3-2 flange local buckling",
                        "Mn,FLB",
                    );
                }
                _ => {}
            }
            Ok(result(mp, Some(lp), Some(lr), &limits, tr))
        }
        ElementClass::Noncompact => {
            // F4: doubly symmetric I with a noncompact web (Sxt = Sxc, Iyc/Iy = 0.5).
            tr.note(|| {
                "Noncompact web: compression-flange yielding, lateral-torsional buckling and \
                 flange local buckling per F4 (equal flanges, so Sxc = Sxt = S33)."
                    .into()
            });
            let myc = tr.value(
                "F4",
                "Yield moment of the compression flange",
                "Myc",
                "{Fy}·{S33}",
                &[("Fy", fy, U::Stress), ("S33", sx, U::SectionModulus)],
                fy * sx,
                U::Moment,
            );
            let mp_cap = tr.value(
                "F4-9",
                "Plastic moment, not above 1.6Myc",
                "Mp'",
                "min({Mp}, 1.6·{Myc})",
                &[("Mp", mp, U::Moment), ("Myc", myc, U::Moment)],
                mp.min(1.6 * myc),
                U::Moment,
            );
            let hc = tr.value(
                "F4",
                "Web height in compression, twice (centroid to inside of flange)",
                "hc",
                "{d} − 2·{tf}",
                &[("d", d, U::Length), ("tf", tf, U::Length)],
                sec.web_height(),
                U::Length,
            );
            let lambda_w = tr.value(
                "F4-9",
                "Web slenderness",
                "λw",
                "{hc}/{tw}",
                &[("hc", hc, U::Length), ("tw", tw, U::Length)],
                hc / tw,
                U::Dimensionless,
            );
            let (lpw, lrw) = (web.lambda_p.unwrap_or(0.0), web.lambda_r);
            // Web plastification factor (F4-9b; λw > λpw here by classification).
            let rpc = tr.value(
                "F4-9b",
                "Web plastification factor",
                "Rpc",
                "min({Mp'}/{Myc} − ({Mp'}/{Myc} − 1)·({λw} − {λp,w})/({λr,w} − {λp,w}), {Mp'}/{Myc})",
                &[
                    ("Mp'", mp_cap, U::Moment),
                    ("Myc", myc, U::Moment),
                    ("λw", lambda_w, U::Dimensionless),
                    ("λp,w", lpw, U::Dimensionless),
                    ("λr,w", lrw, U::Dimensionless),
                ],
                lb_linear(mp_cap / myc, 1.0, lambda_w, lpw, lrw).min(mp_cap / myc),
                U::Dimensionless,
            );
            let fl = tr.value(
                "F4-6a",
                "Flange stress at the end of the inelastic range (Sxt/Sxc = 1)",
                "FL",
                "0.7·{Fy}",
                &[("Fy", fy, U::Stress)],
                0.7 * fy,
                U::Stress,
            ); // Sxt/Sxc = 1 ≥ 0.7
            let aw = tr.value(
                "F4-12",
                "Web-to-compression-flange area ratio",
                "aw",
                "{hc}·{tw}/({bf}·{tf})",
                &[
                    ("hc", hc, U::Length),
                    ("tw", tw, U::Length),
                    ("bf", bf, U::Length),
                    ("tf", tf, U::Length),
                ],
                hc * tw / (bf * tf),
                U::Dimensionless,
            );
            let rt = tr.value(
                "F4-11",
                "Effective radius of gyration for lateral-torsional buckling",
                "rt",
                "{bf}/√(12·(1 + {aw}/6))",
                &[("bf", bf, U::Length), ("aw", aw, U::Dimensionless)],
                bf / (12.0 * (1.0 + aw / 6.0)).sqrt(),
                U::Length,
            );
            let lp = tr.value(
                "F4-7",
                "Limiting unbraced length for compression-flange yielding",
                "Lp",
                "1.1·{rt}·√({E}/{Fy})",
                &[("rt", rt, U::Length), ef[0], ef[1]],
                1.1 * rt * sec.root_e_fy(),
                U::Length,
            );
            let jt = tr.value(
                "F4-8",
                "Torsional stiffness term",
                "J/(S33·ho)",
                "{J}/({S33}·{ho})",
                &[
                    ("J", p.torsion, U::Inertia),
                    ("S33", sx, U::SectionModulus),
                    ("ho", ho, U::Length),
                ],
                p.torsion / (sx * ho),
                U::Dimensionless,
            );
            let k = tr.value(
                "F4-8",
                "Stress ratio at FL",
                "FL/E",
                "{FL}/{E}",
                &[("FL", fl, U::Stress), ef[0]],
                fl / e,
                U::Dimensionless,
            );
            let lr = tr.value(
                "F4-8",
                "Limiting unbraced length for inelastic lateral-torsional buckling",
                "Lr",
                "1.95·{rt}/({FL/E})·√({J/(S33·ho)} + √(({J/(S33·ho)})² + 6.76·({FL/E})²))",
                &[
                    ("rt", rt, U::Length),
                    ("FL/E", k, U::Dimensionless),
                    ("J/(S33·ho)", jt, U::Dimensionless),
                ],
                1.95 * rt / k * (jt + (jt * jt + 6.76 * k * k).sqrt()).sqrt(),
                U::Length,
            );
            let m_cfy = tr.value(
                "F4-1",
                "Nominal strength for compression-flange yielding",
                "Mn,CFY",
                "{Rpc}·{Myc}",
                &[("Rpc", rpc, U::Dimensionless), ("Myc", myc, U::Moment)],
                rpc * myc,
                U::Moment,
            );
            limits.add(m_cfy, "F4-1 compression flange yielding", "Mn,CFY");
            ltb_range_note(tr, lb, lp, lr, "F4-2", "F4-3");
            if lb > lp {
                if lb <= lr {
                    limits.add(
                        tr.value(
                            "F4-2",
                            "Nominal strength for inelastic lateral-torsional buckling",
                            "Mn,LTB",
                            "min({Cb}·[{Mn,CFY} − ({Mn,CFY} − {FL}·{S33})·({Lb} − {Lp})/({Lr} − {Lp})], {Mn,CFY})",
                            &[
                                ("Cb", cb, U::Dimensionless),
                                ("Mn,CFY", m_cfy, U::Moment),
                                ("FL", fl, U::Stress),
                                ("S33", sx, U::SectionModulus),
                                ("Lb", lb, U::Length),
                                ("Lp", lp, U::Length),
                                ("Lr", lr, U::Length),
                            ],
                            ltb_linear(cb, m_cfy, fl * sx, lb, lp, lr).min(m_cfy),
                            U::Moment,
                        ),
                        "F4.2 LTB (inelastic)",
                        "Mn,LTB",
                    );
                } else {
                    let s = tr.value(
                        "F4-5",
                        "Slenderness for lateral-torsional buckling",
                        "Lb/rt",
                        "{Lb}/{rt}",
                        &[("Lb", lb, U::Length), ("rt", rt, U::Length)],
                        lb / rt,
                        U::Dimensionless,
                    );
                    let fcr = tr.value(
                        "F4-5",
                        "Elastic lateral-torsional buckling stress",
                        "Fcr,LTB",
                        "{Cb}·π²·{E}/({Lb/rt})²·√(1 + 0.078·({J/(S33·ho)})·({Lb/rt})²)",
                        &[
                            ("Cb", cb, U::Dimensionless),
                            ef[0],
                            ("Lb/rt", s, U::Dimensionless),
                            ("J/(S33·ho)", jt, U::Dimensionless),
                        ],
                        cb * PI * PI * e / (s * s) * (1.0 + 0.078 * jt * s * s).sqrt(),
                        U::Stress,
                    );
                    limits.add(
                        tr.value(
                            "F4-3",
                            "Nominal strength for elastic lateral-torsional buckling",
                            "Mn,LTB",
                            "min({Fcr,LTB}·{S33}, {Mn,CFY})",
                            &[
                                ("Fcr,LTB", fcr, U::Stress),
                                ("S33", sx, U::SectionModulus),
                                ("Mn,CFY", m_cfy, U::Moment),
                            ],
                            (fcr * sx).min(m_cfy),
                            U::Moment,
                        ),
                        "F4.2 LTB (elastic)",
                        "Mn,LTB",
                    );
                }
            }
            match flange.class {
                ElementClass::Noncompact => limits.add(
                    tr.value(
                        "F4-13",
                        "Nominal strength for flange local buckling (noncompact flange)",
                        "Mn,FLB",
                        "{Mn,CFY} − ({Mn,CFY} − {FL}·{S33})·({λf} − {λp,f})/({λr,f} − {λp,f})",
                        &[
                            ("Mn,CFY", m_cfy, U::Moment),
                            ("FL", fl, U::Stress),
                            ("S33", sx, U::SectionModulus),
                            fl_in[0],
                            fl_in[1],
                            fl_in[2],
                        ],
                        lb_linear(
                            m_cfy,
                            fl * sx,
                            flange.ratio,
                            flange.lambda_p.unwrap_or(0.0),
                            flange.lambda_r,
                        ),
                        U::Moment,
                    ),
                    "F4.3 flange local buckling",
                    "Mn,FLB",
                ),
                ElementClass::Slender => {
                    let kc = tr.value(
                        "F4-14",
                        "Flange buckling coefficient (kept within 0.35 to 0.76)",
                        "kc",
                        "4/√({λw})",
                        &[("λw", lambda_w, U::Dimensionless)],
                        kc_factor(lambda_w),
                        U::Dimensionless,
                    );
                    limits.add(
                        tr.value(
                            "F4-14",
                            "Nominal strength for flange local buckling (slender flange)",
                            "Mn,FLB",
                            "0.9·{E}·{kc}·{S33}/{λf}²",
                            &[
                                ef[0],
                                ("kc", kc, U::Dimensionless),
                                ("S33", sx, U::SectionModulus),
                                fl_in[0],
                            ],
                            0.9 * e * kc * sx / (flange.ratio * flange.ratio),
                            U::Moment,
                        ),
                        "F4.3 flange local buckling",
                        "Mn,FLB",
                    );
                }
                _ => {}
            }
            Ok(result(mp, Some(lp), Some(lr), &limits, tr))
        }
        ElementClass::Slender => {
            // F5: doubly symmetric I with a slender web.
            tr.note(|| {
                "Slender web: the plate-girder provisions of F5 apply, with the bending \
                 strength reduction factor Rpg."
                    .into()
            });
            let hc = tr.value(
                "F5",
                "Web height in compression",
                "hc",
                "{d} − 2·{tf}",
                &[("d", d, U::Length), ("tf", tf, U::Length)],
                sec.web_height(),
                U::Length,
            );
            let aw = tr.value(
                "F4-12",
                "Web-to-compression-flange area ratio (not above 10)",
                "aw",
                "min({hc}·{tw}/({bf}·{tf}), 10)",
                &[
                    ("hc", hc, U::Length),
                    ("tw", tw, U::Length),
                    ("bf", bf, U::Length),
                    ("tf", tf, U::Length),
                ],
                (hc * tw / (bf * tf)).min(10.0),
                U::Dimensionless,
            );
            let rpg = tr.value(
                "F5-6",
                "Bending strength reduction factor (not above 1)",
                "Rpg",
                "min(1 − {aw}/(1200 + 300·{aw})·({hc}/{tw} − 5.7·√({E}/{Fy})), 1)",
                &[
                    ("aw", aw, U::Dimensionless),
                    ("hc", hc, U::Length),
                    ("tw", tw, U::Length),
                    ef[0],
                    ef[1],
                ],
                (1.0 - aw / (1200.0 + 300.0 * aw) * (hc / tw - 5.7 * sec.root_e_fy())).min(1.0),
                U::Dimensionless,
            ); // F5-6
            let rt = tr.value(
                "F4-11",
                "Effective radius of gyration for lateral-torsional buckling",
                "rt",
                "{bf}/√(12·(1 + {aw}/6))",
                &[("bf", bf, U::Length), ("aw", aw, U::Dimensionless)],
                bf / (12.0 * (1.0 + aw / 6.0)).sqrt(),
                U::Length,
            );
            let lp = tr.value(
                "F4-7",
                "Limiting unbraced length for compression-flange yielding",
                "Lp",
                "1.1·{rt}·√({E}/{Fy})",
                &[("rt", rt, U::Length), ef[0], ef[1]],
                1.1 * rt * sec.root_e_fy(),
                U::Length,
            );
            let lr = tr.value(
                "F5-5",
                "Limiting unbraced length for inelastic lateral-torsional buckling",
                "Lr",
                "π·{rt}·√({E}/(0.7·{Fy}))",
                &[("rt", rt, U::Length), ef[0], ef[1]],
                PI * rt * (e / (0.7 * fy)).sqrt(),
                U::Length,
            );
            limits.add(
                tr.value(
                    "F5-1",
                    "Nominal strength for compression-flange yielding",
                    "Mn,CFY",
                    "{Rpg}·{Fy}·{S33}",
                    &[
                        ("Rpg", rpg, U::Dimensionless),
                        ("Fy", fy, U::Stress),
                        ("S33", sx, U::SectionModulus),
                    ],
                    rpg * fy * sx,
                    U::Moment,
                ),
                "F5-1 compression flange yielding",
                "Mn,CFY",
            );
            ltb_range_note(tr, lb, lp, lr, "F5-3", "F5-4");
            if lb > lp {
                let (fcr, eq) = if lb <= lr {
                    (
                        tr.value(
                            "F5-3",
                            "Critical stress for inelastic lateral-torsional buckling",
                            "Fcr,LTB",
                            "{Cb}·({Fy} − 0.3·{Fy}·({Lb} − {Lp})/({Lr} − {Lp}))",
                            &[
                                ("Cb", cb, U::Dimensionless),
                                ("Fy", fy, U::Stress),
                                ("Lb", lb, U::Length),
                                ("Lp", lp, U::Length),
                                ("Lr", lr, U::Length),
                            ],
                            cb * (fy - 0.3 * fy * (lb - lp) / (lr - lp)),
                            U::Stress,
                        ),
                        "F5.2 LTB (inelastic)",
                    )
                } else {
                    (
                        tr.value(
                            "F5-4",
                            "Critical stress for elastic lateral-torsional buckling",
                            "Fcr,LTB",
                            "{Cb}·π²·{E}/({Lb}/{rt})²",
                            &[
                                ("Cb", cb, U::Dimensionless),
                                ef[0],
                                ("Lb", lb, U::Length),
                                ("rt", rt, U::Length),
                            ],
                            cb * PI * PI * e / (lb / rt).powi(2),
                            U::Stress,
                        ),
                        "F5.2 LTB (elastic)",
                    )
                };
                limits.add(
                    tr.value(
                        "F5-2",
                        "Nominal strength for lateral-torsional buckling (Fcr not above Fy)",
                        "Mn,LTB",
                        "{Rpg}·min({Fcr,LTB}, {Fy})·{S33}",
                        &[
                            ("Rpg", rpg, U::Dimensionless),
                            ("Fcr,LTB", fcr, U::Stress),
                            ("Fy", fy, U::Stress),
                            ("S33", sx, U::SectionModulus),
                        ],
                        rpg * fcr.min(fy) * sx,
                        U::Moment,
                    ),
                    eq,
                    "Mn,LTB",
                );
            }
            let flb = match flange.class {
                ElementClass::Noncompact => Some(tr.value(
                    "F5-8",
                    "Critical stress for flange local buckling (noncompact flange)",
                    "Fcr,FLB",
                    "{Fy} − 0.3·{Fy}·({λf} − {λp,f})/({λr,f} − {λp,f})",
                    &[("Fy", fy, U::Stress), fl_in[0], fl_in[1], fl_in[2]],
                    fy - 0.3 * fy * (flange.ratio - flange.lambda_p.unwrap_or(0.0))
                        / (flange.lambda_r - flange.lambda_p.unwrap_or(0.0)),
                    U::Stress,
                )),
                ElementClass::Slender => {
                    let kc = tr.value(
                        "F5-9",
                        "Flange buckling coefficient (kept within 0.35 to 0.76)",
                        "kc",
                        "4/√({hc}/{tw})",
                        &[("hc", hc, U::Length), ("tw", tw, U::Length)],
                        kc_factor(hc / tw),
                        U::Dimensionless,
                    );
                    Some(tr.value(
                        "F5-9",
                        "Critical stress for flange local buckling (slender flange)",
                        "Fcr,FLB",
                        "0.9·{E}·{kc}/{λf}²",
                        &[ef[0], ("kc", kc, U::Dimensionless), fl_in[0]],
                        0.9 * e * kc / (flange.ratio * flange.ratio),
                        U::Stress,
                    ))
                }
                _ => None,
            };
            if let Some(fcr) = flb {
                limits.add(
                    tr.value(
                        "F5-7",
                        "Nominal strength for flange local buckling",
                        "Mn,FLB",
                        "{Rpg}·{Fcr,FLB}·{S33}",
                        &[
                            ("Rpg", rpg, U::Dimensionless),
                            ("Fcr,FLB", fcr, U::Stress),
                            ("S33", sx, U::SectionModulus),
                        ],
                        rpg * fcr * sx,
                        U::Moment,
                    ),
                    "F5.3 flange local buckling",
                    "Mn,FLB",
                );
            }
            Ok(result(mp, Some(lp), Some(lr), &limits, tr))
        }
    }
}

/// kc = 4/√(h/tw) bounded to [0.35, 0.76] (Table B4.1b note).
fn kc_factor(h_tw: f64) -> f64 {
    (4.0 / h_tw.sqrt()).clamp(0.35, 0.76)
}

/// F6: minor-axis (M2) flexure of I-shapes and channels.
fn minor_i(sec: &SteelSection, class: &Classification, tr: &mut Tr) -> FlexureStrength {
    let p = &sec.props;
    let fy = sec.fy;
    let sy = p.s22;
    tr.note(|| {
        "Bending about the minor axis (F6): yielding and flange local buckling; \
         lateral-torsional buckling does not occur."
            .into()
    });
    let mp = tr.value(
        "F6-1",
        "Plastic moment about axis 2",
        "Mp",
        "{Fy}·{Z22}",
        &[("Fy", fy, U::Stress), ("Z22", p.z22, U::SectionModulus)],
        fy * p.z22,
        U::Moment,
    );
    let mp_cap = tr.value(
        "F6-1",
        "Nominal strength for yielding (not above 1.6FyS22)",
        "Mn,Y",
        "min({Mp}, 1.6·{Fy}·{S22})",
        &[
            ("Mp", mp, U::Moment),
            ("Fy", fy, U::Stress),
            ("S22", sy, U::SectionModulus),
        ],
        mp.min(1.6 * fy * sy),
        U::Moment,
    ); // F6-1
    let flange = Classification::element(&class.flexure_22, "flange").expect("flange classified");
    let fl_in = flange_inputs(&flange);
    let mut limits = Limits::new();
    limits.add(mp_cap, "F6-1 yielding", "Mn,Y");
    match flange.class {
        ElementClass::Noncompact => limits.add(
            tr.value(
                "F6-2",
                "Nominal strength for flange local buckling (noncompact flange)",
                "Mn,FLB",
                "{Mn,Y} − ({Mn,Y} − 0.7·{Fy}·{S22})·({λf} − {λp,f})/({λr,f} − {λp,f})",
                &[
                    ("Mn,Y", mp_cap, U::Moment),
                    ("Fy", fy, U::Stress),
                    ("S22", sy, U::SectionModulus),
                    fl_in[0],
                    fl_in[1],
                    fl_in[2],
                ],
                lb_linear(
                    mp_cap,
                    0.7 * fy * sy,
                    flange.ratio,
                    flange.lambda_p.unwrap_or(0.0),
                    flange.lambda_r,
                ),
                U::Moment,
            ),
            "F6-2 flange local buckling",
            "Mn,FLB",
        ),
        ElementClass::Slender => {
            let fcr = tr.value(
                "F6-4",
                "Critical stress for flange local buckling",
                "Fcr,FLB",
                "0.69·{E}/{λf}²",
                &[("E", sec.e, U::Stress), fl_in[0]],
                0.69 * sec.e / (flange.ratio * flange.ratio),
                U::Stress,
            ); // F6-4
            limits.add(
                tr.value(
                    "F6-3",
                    "Nominal strength for flange local buckling (slender flange)",
                    "Mn,FLB",
                    "{Fcr,FLB}·{S22}",
                    &[("Fcr,FLB", fcr, U::Stress), ("S22", sy, U::SectionModulus)],
                    fcr * sy,
                    U::Moment,
                ),
                "F6-3 flange local buckling",
                "Mn,FLB",
            );
        }
        _ => tr.note(|| "Compact flanges: flange local buckling does not apply.".into()),
    }
    result(mp, None, None, &limits, tr)
}

/// F7: rectangular HSS about either axis.
fn tube(
    sec: &SteelSection,
    class: &Classification,
    axis: BendingAxis,
    lb: f64,
    cb: f64,
    tr: &mut Tr,
) -> Result<FlexureStrength, String> {
    let SteelShape::Tube { d, b, tf, tw } = sec.shape else {
        unreachable!()
    };
    let p = &sec.props;
    let (e, fy) = (sec.e, sec.fy);
    let (b_flat, h_flat) = sec.tube_flats();
    // Geometry in the bending plane: total height, flange thickness and flat
    // width, section moduli, radius about the other axis, and whether this
    // is the major axis.
    let (height, t_flange, flange_flat, i, s, z, r_other, major, list) = match axis {
        BendingAxis::Axis33 => (
            d,
            tf,
            b_flat,
            p.i33,
            p.s33,
            p.z33,
            sec.r22(),
            d > b,
            &class.flexure_33,
        ),
        BendingAxis::Axis22 => (
            b,
            tw,
            h_flat,
            p.i22,
            p.s22,
            p.z22,
            sec.r33(),
            b > d,
            &class.flexure_22,
        ),
    };
    let flange = Classification::element(list, "flange").expect("flange classified");
    let web = Classification::element(list, "web").expect("web classified");
    if web.class == ElementClass::Slender {
        return Err("rectangular HSS with a slender web in flexure: not supported".into());
    }
    tr.note(|| {
        format!(
            "Rectangular HSS bent about axis {} (F7). I, S and Z below are about that axis; \
             the flanges are the walls perpendicular to the plane of bending.",
            if axis == BendingAxis::Axis33 { 3 } else { 2 }
        )
    });
    let fl_in = flange_inputs(&flange);
    let ef = [("E", e, U::Stress), ("Fy", fy, U::Stress)];
    let mp = tr.value(
        "F7-1",
        "Plastic moment",
        "Mp",
        "{Fy}·{Z}",
        &[("Fy", fy, U::Stress), ("Z", z, U::SectionModulus)],
        fy * z,
        U::Moment,
    );
    let my = tr.value(
        "F7-2",
        "Yield moment",
        "My",
        "{Fy}·{S}",
        &[("Fy", fy, U::Stress), ("S", s, U::SectionModulus)],
        fy * s,
        U::Moment,
    );
    let root_fy_e = (fy / e).sqrt();
    let mut limits = Limits::new();
    limits.add(yielding(tr, "F7-1", "Mp", mp), "F7-1 yielding", "Mn,Y");
    match flange.class {
        ElementClass::Noncompact => limits.add(
            tr.value(
                "F7-2",
                "Nominal strength for flange local buckling (noncompact flange)",
                "Mn,FLB",
                "min({Mp} − ({Mp} − {My})·(3.57·{λf}·√({Fy}/{E}) − 4), {Mp})",
                &[
                    ("Mp", mp, U::Moment),
                    ("My", my, U::Moment),
                    fl_in[0],
                    ef[1],
                    ef[0],
                ],
                (mp - (mp - my) * (3.57 * flange.ratio * root_fy_e - 4.0)).min(mp),
                U::Moment,
            ),
            "F7-2 flange local buckling",
            "Mn,FLB",
        ),
        ElementClass::Slender => {
            // F7-4 effective width of the compression flange, then Se.
            let be = tr.value(
                "F7-4",
                "Effective width of the compression flange (not above its flat width)",
                "be",
                "min(1.92·{tf}·√({E}/{Fy})·(1 − 0.38/{λf}·√({E}/{Fy})), {b'})",
                &[
                    ("tf", t_flange, U::Length),
                    ef[0],
                    ef[1],
                    fl_in[0],
                    ("b'", flange_flat, U::Length),
                ],
                (1.92 * t_flange / root_fy_e * (1.0 - 0.38 / flange.ratio / root_fy_e))
                    .min(flange_flat),
                U::Length,
            );
            let removed = tr.value(
                "F7-3",
                "Ineffective width of the compression flange",
                "Δb",
                "{b'} − {be}",
                &[("b'", flange_flat, U::Length), ("be", be, U::Length)],
                flange_flat - be,
                U::Length,
            );
            let se = reduced_modulus(i, p.area, height, t_flange, removed, tr);
            limits.add(
                tr.value(
                    "F7-3",
                    "Nominal strength for flange local buckling (slender flange)",
                    "Mn,FLB",
                    "{Fy}·{Se}",
                    &[("Fy", fy, U::Stress), ("Se", se, U::SectionModulus)],
                    fy * se,
                    U::Moment,
                ),
                "F7-3 flange local buckling",
                "Mn,FLB",
            );
        }
        _ => tr.note(|| "Compact flanges: flange local buckling does not apply.".into()),
    }
    if web.class == ElementClass::Noncompact {
        limits.add(
            tr.value(
                "F7-6",
                "Nominal strength for web local buckling (noncompact web)",
                "Mn,WLB",
                "min({Mp} − ({Mp} − {My})·(0.305·{λw}·√({Fy}/{E}) − 0.738), {Mp})",
                &[
                    ("Mp", mp, U::Moment),
                    ("My", my, U::Moment),
                    ("λw", web.ratio, U::Dimensionless),
                    ef[1],
                    ef[0],
                ],
                (mp - (mp - my) * (0.305 * web.ratio * root_fy_e - 0.738)).min(mp),
                U::Moment,
            ),
            "F7-6 web local buckling",
            "Mn,WLB",
        );
    } else {
        tr.note(|| "Compact webs: web local buckling does not apply.".into());
    }
    let (mut lp_out, mut lr_out) = (None, None);
    if major {
        // F7.4 lateral-torsional buckling (major axis only).
        let r = tr.value(
            "F7",
            "Radius of gyration about the other (minor) axis",
            "ry",
            "√({Iy}/{A})",
            &[
                (
                    "Iy",
                    if axis == BendingAxis::Axis33 {
                        p.i22
                    } else {
                        p.i33
                    },
                    U::Inertia,
                ),
                ("A", p.area, U::Area),
            ],
            r_other,
            U::Length,
        );
        let ja = tr.value(
            "F7-12",
            "Torsional term",
            "√(JA)",
            "√({J}·{A})",
            &[("J", p.torsion, U::Inertia), ("A", p.area, U::Area)],
            (p.torsion * p.area).sqrt(),
            U::SectionModulus,
        );
        let lp = tr.value(
            "F7-12",
            "Limiting unbraced length for the plastic moment",
            "Lp",
            "0.13·{E}·{ry}·{√(JA)}/{Mp}",
            &[
                ef[0],
                ("ry", r, U::Length),
                ("√(JA)", ja, U::SectionModulus),
                ("Mp", mp, U::Moment),
            ],
            0.13 * e * r_other * ja / mp,
            U::Length,
        );
        let lr = tr.value(
            "F7-13",
            "Limiting unbraced length for inelastic lateral-torsional buckling",
            "Lr",
            "2·{E}·{ry}·{√(JA)}/(0.7·{Fy}·{S})",
            &[
                ef[0],
                ("ry", r, U::Length),
                ("√(JA)", ja, U::SectionModulus),
                ef[1],
                ("S", s, U::SectionModulus),
            ],
            2.0 * e * r_other * ja / (0.7 * fy * s),
            U::Length,
        );
        ltb_range_note(tr, lb, lp, lr, "F7-10", "F7-11");
        if lb > lp {
            if lb <= lr {
                limits.add(
                    tr.value(
                        "F7-10",
                        "Nominal strength for inelastic lateral-torsional buckling",
                        "Mn,LTB",
                        "min({Cb}·[{Mp} − ({Mp} − 0.7·{Fy}·{S})·({Lb} − {Lp})/({Lr} − {Lp})], {Mp})",
                        &[
                            ("Cb", cb, U::Dimensionless),
                            ("Mp", mp, U::Moment),
                            ef[1],
                            ("S", s, U::SectionModulus),
                            ("Lb", lb, U::Length),
                            ("Lp", lp, U::Length),
                            ("Lr", lr, U::Length),
                        ],
                        ltb_linear(cb, mp, 0.7 * fy * s, lb, lp, lr).min(mp),
                        U::Moment,
                    ),
                    "F7-10 LTB (inelastic)",
                    "Mn,LTB",
                );
            } else {
                limits.add(
                    tr.value(
                        "F7-11",
                        "Nominal strength for elastic lateral-torsional buckling",
                        "Mn,LTB",
                        "min(2·{E}·{Cb}·{√(JA)}/({Lb}/{ry}), {Mp})",
                        &[
                            ef[0],
                            ("Cb", cb, U::Dimensionless),
                            ("√(JA)", ja, U::SectionModulus),
                            ("Lb", lb, U::Length),
                            ("ry", r, U::Length),
                            ("Mp", mp, U::Moment),
                        ],
                        (2.0 * e * cb * ja / (lb / r_other)).min(mp),
                        U::Moment,
                    ),
                    "F7-11 LTB (elastic)",
                    "Mn,LTB",
                );
            }
        }
        lp_out = Some(lp);
        lr_out = Some(lr);
    } else {
        tr.note(|| {
            "Bending about the minor axis (or a square tube): lateral-torsional buckling does \
             not apply."
                .into()
        });
    }
    Ok(result(mp, lp_out, lr_out, &limits, tr))
}

/// Elastic section modulus after removing a strip of width `removed` and
/// thickness `t` from the compression face of a symmetric section of total
/// `height` (I and A about the original centroid). Uses the extreme fibre
/// furthest from the shifted neutral axis.
fn reduced_modulus(i: f64, area: f64, height: f64, t: f64, removed: f64, tr: &mut Tr) -> f64 {
    tr.note(|| {
        "The ineffective strip of the compression flange is removed; the elastic modulus of \
         the remaining section is taken at the fibre furthest from the shifted neutral axis."
            .into()
    });
    let a_rem = tr.value(
        "F7-3",
        "Removed flange area",
        "Arem",
        "{Δb}·{tf}",
        &[("Δb", removed, U::Length), ("tf", t, U::Length)],
        removed * t,
        U::Area,
    );
    let y_rem = tr.value(
        "F7-3",
        "Distance from the centroid to the removed strip",
        "yrem",
        "{H}/2 − {tf}/2",
        &[("H", height, U::Length), ("tf", t, U::Length)],
        height / 2.0 - t / 2.0,
        U::Length,
    );
    let a_eff = tr.value(
        "F7-3",
        "Remaining area",
        "A'",
        "{A} − {Arem}",
        &[("A", area, U::Area), ("Arem", a_rem, U::Area)],
        area - a_rem,
        U::Area,
    );
    // The neutral axis moves away from the compression face.
    let shift = tr.value(
        "F7-3",
        "Shift of the neutral axis",
        "δ",
        "{Arem}·{yrem}/{A'}",
        &[
            ("Arem", a_rem, U::Area),
            ("yrem", y_rem, U::Length),
            ("A'", a_eff, U::Area),
        ],
        a_rem * y_rem / a_eff,
        U::Length,
    );
    let i_eff = tr.value(
        "F7-3",
        "Moment of inertia of the remaining section",
        "I'",
        "{I} − ({Δb}·{tf}³/12 + {Arem}·{yrem}²) − {A'}·{δ}²",
        &[
            ("I", i, U::Inertia),
            ("Δb", removed, U::Length),
            ("tf", t, U::Length),
            ("Arem", a_rem, U::Area),
            ("yrem", y_rem, U::Length),
            ("A'", a_eff, U::Area),
            ("δ", shift, U::Length),
        ],
        i - (removed * t.powi(3) / 12.0 + a_rem * y_rem * y_rem) - a_eff * shift * shift,
        U::Inertia,
    );
    tr.value(
        "F7-3",
        "Effective section modulus",
        "Se",
        "{I'}/({H}/2 + {δ})",
        &[
            ("I'", i_eff, U::Inertia),
            ("H", height, U::Length),
            ("δ", shift, U::Length),
        ],
        i_eff / (height / 2.0 + shift),
        U::SectionModulus,
    )
}

/// F8: round HSS.
fn pipe(
    sec: &SteelSection,
    class: &Classification,
    tr: &mut Tr,
) -> Result<FlexureStrength, String> {
    let p = &sec.props;
    let (e, fy) = (sec.e, sec.fy);
    let wall = &class.flexure_33[0];
    let dt = wall.ratio;
    if dt > 0.45 * e / fy {
        return Err(format!(
            "round HSS D/t = {dt:.1} exceeds 0.45E/Fy: flexure not supported (F8 scope)"
        ));
    }
    tr.note(|| {
        "Round HSS (F8): yielding and wall local buckling; lateral-torsional buckling does not \
         occur."
            .into()
    });
    let mp = tr.value(
        "F8-1",
        "Plastic moment",
        "Mp",
        "{Fy}·{Z}",
        &[("Fy", fy, U::Stress), ("Z", p.z33, U::SectionModulus)],
        fy * p.z33,
        U::Moment,
    );
    let mut limits = Limits::new();
    limits.add(yielding(tr, "F8-1", "Mp", mp), "F8-1 yielding", "Mn,Y");
    let ds = [
        ("E", e, U::Stress),
        ("D/t", dt, U::Dimensionless),
        ("S", p.s33, U::SectionModulus),
    ];
    match wall.class {
        ElementClass::Noncompact => limits.add(
            tr.value(
                "F8-2",
                "Nominal strength for local buckling (noncompact wall)",
                "Mn,LB",
                "(0.021·{E}/({D/t}) + {Fy})·{S}",
                &[ds[0], ds[1], ("Fy", fy, U::Stress), ds[2]],
                (0.021 * e / dt + fy) * p.s33,
                U::Moment,
            ),
            "F8-2 local buckling",
            "Mn,LB",
        ),
        ElementClass::Slender => limits.add(
            tr.value(
                "F8-3",
                "Nominal strength for local buckling (slender wall)",
                "Mn,LB",
                "0.33·{E}/({D/t})·{S}",
                &ds,
                0.33 * e / dt * p.s33,
                U::Moment,
            ),
            "F8-3 local buckling",
            "Mn,LB",
        ),
        _ => tr.note(|| "Compact wall: local buckling does not apply.".into()),
    }
    Ok(result(mp, None, None, &limits, tr))
}

/// F11: solid rectangular and round bars.
fn solid(sec: &SteelSection, axis: BendingAxis, lb: f64, cb: f64, tr: &mut Tr) -> FlexureStrength {
    let p = &sec.props;
    let (e, fy) = (sec.e, sec.fy);
    let (z, s) = match axis {
        BendingAxis::Axis33 => (p.z33, p.s33),
        BendingAxis::Axis22 => (p.z22, p.s22),
    };
    tr.note(|| {
        format!(
            "Solid bar bent about axis {} (F11). S and Z below are about that axis.",
            if axis == BendingAxis::Axis33 { 3 } else { 2 }
        )
    });
    let mp = tr.value(
        "F11-1",
        "Plastic moment",
        "Mp",
        "{Fy}·{Z}",
        &[("Fy", fy, U::Stress), ("Z", z, U::SectionModulus)],
        fy * z,
        U::Moment,
    );
    let mp_cap = tr.value(
        "F11-1",
        "Nominal strength for yielding (not above 1.6FyS)",
        "Mn,Y",
        "min({Mp}, 1.6·{Fy}·{S})",
        &[
            ("Mp", mp, U::Moment),
            ("Fy", fy, U::Stress),
            ("S", s, U::SectionModulus),
        ],
        mp.min(1.6 * fy * s),
        U::Moment,
    ); // F11-1
    let mut limits = Limits::new();
    limits.add(mp_cap, "F11-1 yielding", "Mn,Y");
    // LTB of a rectangular bar bent about its major axis: depth in the plane
    // of bending `dd`, thickness `tt`.
    let ltb = match (sec.shape, axis) {
        (SteelShape::Bar { d, b }, BendingAxis::Axis33) if d > b => Some((d, b)),
        (SteelShape::Bar { d, b }, BendingAxis::Axis22) if b > d => Some((b, d)),
        _ => None,
    };
    if let Some((dd, tt)) = ltb {
        let x = tr.value(
            "F11-2",
            "Slenderness parameter for lateral-torsional buckling",
            "Lb·d/t²",
            "{Lb}·{d}/{t}²",
            &[
                ("Lb", lb, U::Length),
                ("d", dd, U::Length),
                ("t", tt, U::Length),
            ],
            lb * dd / (tt * tt),
            U::Dimensionless,
        );
        let ltb_inputs = [
            ("Lb·d/t²", x, U::Dimensionless),
            ("E", e, U::Stress),
            ("Fy", fy, U::Stress),
        ];
        if x > 0.08 * e / fy {
            let my = tr.value(
                "F11-2",
                "Yield moment",
                "My",
                "{Fy}·{S}",
                &[("Fy", fy, U::Stress), ("S", s, U::SectionModulus)],
                fy * s,
                U::Moment,
            );
            if x <= 1.9 * e / fy {
                tr.note(|| {
                    "0.08E/Fy < Lb·d/t² ≤ 1.9E/Fy: lateral-torsional buckling is inelastic \
                     (F11-2)."
                        .into()
                });
                limits.add(
                    tr.value(
                        "F11-2",
                        "Nominal strength for inelastic lateral-torsional buckling",
                        "Mn,LTB",
                        "min({Cb}·(1.52 − 0.274·({Lb·d/t²})·{Fy}/{E})·{My}, {Mn,Y})",
                        &[
                            ("Cb", cb, U::Dimensionless),
                            ltb_inputs[0],
                            ltb_inputs[2],
                            ltb_inputs[1],
                            ("My", my, U::Moment),
                            ("Mn,Y", mp_cap, U::Moment),
                        ],
                        (cb * (1.52 - 0.274 * x * fy / e) * my).min(mp_cap),
                        U::Moment,
                    ),
                    "F11-2 LTB (inelastic)",
                    "Mn,LTB",
                );
            } else {
                tr.note(|| {
                    "Lb·d/t² exceeds 1.9E/Fy: lateral-torsional buckling is elastic (F11-3).".into()
                });
                let fcr = tr.value(
                    "F11-4",
                    "Elastic lateral-torsional buckling stress",
                    "Fcr,LTB",
                    "1.9·{E}·{Cb}/({Lb·d/t²})",
                    &[ltb_inputs[1], ("Cb", cb, U::Dimensionless), ltb_inputs[0]],
                    1.9 * e * cb / x,
                    U::Stress,
                ); // F11-4
                limits.add(
                    tr.value(
                        "F11-3",
                        "Nominal strength for elastic lateral-torsional buckling",
                        "Mn,LTB",
                        "min({Fcr,LTB}·{S}, {Mn,Y})",
                        &[
                            ("Fcr,LTB", fcr, U::Stress),
                            ("S", s, U::SectionModulus),
                            ("Mn,Y", mp_cap, U::Moment),
                        ],
                        (fcr * s).min(mp_cap),
                        U::Moment,
                    ),
                    "F11-3 LTB (elastic)",
                    "Mn,LTB",
                );
            }
        } else {
            tr.note(|| {
                "Lb·d/t² does not exceed 0.08E/Fy: lateral-torsional buckling does not reduce \
                 the strength."
                    .into()
            });
        }
    } else {
        tr.note(|| {
            "Round bar, or rectangular bar bent about its minor axis: lateral-torsional \
             buckling does not apply."
                .into()
        });
    }
    result(mp, None, None, &limits, tr)
}

// ---------------------------------------------------------------------------
// Shear (chapter G)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShearStrength {
    /// Shear area used (Aw or Ag/2).
    pub area: f64,
    /// Web shear strength coefficient (Cv1 or Cv2), or Fcr/(0.6Fy) for round HSS.
    pub cv: f64,
    pub nominal: f64,
    pub phi: f64,
    pub omega: f64,
    pub available: f64,
    pub equation: &'static str,
}

/// G2.2 web shear buckling coefficient Cv2 for slenderness `h_t` and plate
/// buckling coefficient `kv`.
pub fn cv2(h_t: f64, kv: f64, e: f64, fy: f64) -> f64 {
    cv2_with(h_t, kv, e, fy, &mut Tr::off())
}

pub(crate) fn cv2_with(h_t: f64, kv: f64, e: f64, fy: f64, tr: &mut Tr) -> f64 {
    let a = tr.value(
        "G2.2",
        "Shear buckling slenderness scale",
        "√(kv·E/Fy)",
        "√({kv}·{E}/{Fy})",
        &[
            ("kv", kv, U::Dimensionless),
            ("E", e, U::Stress),
            ("Fy", fy, U::Stress),
        ],
        (kv * e / fy).sqrt(),
        U::Dimensionless,
    );
    let inputs = [
        ("h/t", h_t, U::Dimensionless),
        ("√(kv·E/Fy)", a, U::Dimensionless),
    ];
    if h_t <= 1.10 * a {
        tr.note(|| "h/t does not exceed 1.10√(kv·E/Fy): no shear buckling (G2-9).".into());
        tr.value(
            "G2-9",
            "Shear buckling coefficient",
            "Cv2",
            "1",
            &[],
            1.0,
            U::Dimensionless,
        )
    } else if h_t <= 1.37 * a {
        tr.note(|| {
            "1.10√(kv·E/Fy) < h/t ≤ 1.37√(kv·E/Fy): inelastic shear buckling (G2-10).".into()
        });
        tr.value(
            "G2-10",
            "Shear buckling coefficient",
            "Cv2",
            "1.10·{√(kv·E/Fy)}/({h/t})",
            &inputs,
            1.10 * a / h_t,
            U::Dimensionless,
        )
    } else {
        tr.note(|| "h/t exceeds 1.37√(kv·E/Fy): elastic shear buckling (G2-11).".into());
        tr.value(
            "G2-11",
            "Shear buckling coefficient",
            "Cv2",
            "1.51·{kv}·{E}/(({h/t})²·{Fy})",
            &[
                ("kv", kv, U::Dimensionless),
                ("E", e, U::Stress),
                inputs[0],
                ("Fy", fy, U::Stress),
            ],
            1.51 * kv * e / (h_t * h_t * fy),
            U::Dimensionless,
        )
    }
}

/// Shear strength for shear along local 2 (`Axis33`, i.e. accompanying M3) or
/// along local 3 (`Axis22`). `length` is the member length (used as Lv for
/// round HSS, which is conservative).
pub fn shear(
    sec: &SteelSection,
    axis: BendingAxis,
    length: f64,
    method: DesignMethod,
) -> ShearStrength {
    shear_with(sec, axis, length, method, &mut Tr::off())
}

/// [`shear`] that also records the calculation in `trace`.
pub fn shear_traced(
    sec: &SteelSection,
    axis: BendingAxis,
    length: f64,
    method: DesignMethod,
    trace: &mut TraceSection,
) -> ShearStrength {
    shear_with(sec, axis, length, method, &mut Tr::on(trace))
}

pub(crate) fn shear_with(
    sec: &SteelSection,
    axis: BendingAxis,
    length: f64,
    method: DesignMethod,
    tr: &mut Tr,
) -> ShearStrength {
    let (e, fy) = (sec.e, sec.fy);
    let make = |tr: &mut Tr,
                area: f64,
                cv: f64,
                nominal: f64,
                phi: f64,
                omega: f64,
                equation: &'static str| {
        let available = available_traced(
            tr,
            method,
            "G1",
            "Available shear strength",
            "Vc",
            "Vn",
            nominal,
            ("φv", phi),
            ("Ωv", omega),
            U::Force,
        );
        ShearStrength {
            area,
            cv,
            nominal,
            phi,
            omega,
            available,
            equation,
        }
    };
    let fy_in = ("Fy", fy, U::Stress);
    if sec.shape.is_angle_or_tee() {
        let (area, cv, vn, equation) = crate::angles::shear(sec, axis, tr);
        return make(tr, area, cv, vn, 0.90, 1.67, equation);
    }
    match (sec.shape, axis) {
        (SteelShape::I { d, tw, .. } | SteelShape::Channel { d, tw, .. }, BendingAxis::Axis33) => {
            // G2.1: web shear, Aw = d·tw, no transverse stiffeners (kv = 5.34).
            let aw = tr.value(
                "G2.1",
                "Web shear area",
                "Aw",
                "{d}·{tw}",
                &[("d", d, U::Length), ("tw", tw, U::Length)],
                d * tw,
                U::Area,
            );
            let h = sec.web_height();
            let h_tw = tr.value(
                "G2.1",
                "Web slenderness",
                "h/tw",
                "{h}/{tw}",
                &[("h", h, U::Length), ("tw", tw, U::Length)],
                h / tw,
                U::Dimensionless,
            );
            let rolled_i = matches!(sec.shape, SteelShape::I { .. });
            let limit = if rolled_i {
                tr.value(
                    "G2.1(a)",
                    "Web slenderness limit for rolled I-shapes",
                    "λv,a",
                    "2.24·√({E}/{Fy})",
                    &[("E", e, U::Stress), fy_in],
                    2.24 * sec.root_e_fy(),
                    U::Dimensionless,
                )
            } else {
                2.24 * sec.root_e_fy()
            };
            if rolled_i && h_tw <= limit {
                tr.note(|| {
                    "Rolled I-shape with h/tw not above 2.24√(E/Fy): the web yields in shear \
                     without buckling, Cv1 = 1, with the higher resistance factor of G2.1(a)."
                        .into()
                });
                let cv1 = tr.value(
                    "G2.1(a)",
                    "Web shear coefficient",
                    "Cv1",
                    "1",
                    &[],
                    1.0,
                    U::Dimensionless,
                );
                let vn = tr.value(
                    "G2-1",
                    "Nominal shear strength",
                    "Vn",
                    "0.6·{Fy}·{Aw}·{Cv1}",
                    &[fy_in, ("Aw", aw, U::Area), ("Cv1", cv1, U::Dimensionless)],
                    0.6 * fy * aw,
                    U::Force,
                );
                make(
                    tr,
                    aw,
                    1.0,
                    vn,
                    1.00,
                    1.50,
                    "G2-1 web shear (G2.1(a), Cv1 = 1)",
                )
            } else {
                let kv = tr.value(
                    "G2.1(b)",
                    "Web plate buckling coefficient (no transverse stiffeners)",
                    "kv",
                    "5.34",
                    &[],
                    5.34,
                    U::Dimensionless,
                );
                let a = tr.value(
                    "G2-3",
                    "Web slenderness limit for Cv1 = 1",
                    "λv,b",
                    "1.10·√({kv}·{E}/{Fy})",
                    &[("kv", kv, U::Dimensionless), ("E", e, U::Stress), fy_in],
                    1.10 * (kv * e / fy).sqrt(),
                    U::Dimensionless,
                );
                let cv1 = if h_tw <= a {
                    tr.note(|| "h/tw does not exceed 1.10√(kv·E/Fy): Cv1 = 1 (G2-3).".into());
                    tr.value(
                        "G2-3",
                        "Web shear coefficient",
                        "Cv1",
                        "1",
                        &[],
                        1.0,
                        U::Dimensionless,
                    )
                } else {
                    tr.note(|| {
                        "h/tw exceeds 1.10√(kv·E/Fy): the web buckles in shear (G2-4).".into()
                    });
                    tr.value(
                        "G2-4",
                        "Web shear coefficient",
                        "Cv1",
                        "{λv,b}/({h/tw})",
                        &[
                            ("λv,b", a, U::Dimensionless),
                            ("h/tw", h_tw, U::Dimensionless),
                        ],
                        a / h_tw,
                        U::Dimensionless,
                    )
                };
                let vn = tr.value(
                    "G2-1",
                    "Nominal shear strength",
                    "Vn",
                    "0.6·{Fy}·{Aw}·{Cv1}",
                    &[fy_in, ("Aw", aw, U::Area), ("Cv1", cv1, U::Dimensionless)],
                    0.6 * fy * aw * cv1,
                    U::Force,
                );
                make(tr, aw, cv1, vn, 0.90, 1.67, "G2-1 web shear (G2.1(b))")
            }
        }
        (
            SteelShape::I { bf, tf, .. } | SteelShape::Channel { bf, tf, .. },
            BendingAxis::Axis22,
        ) => {
            // G6: two flanges, b = half flange width for I, full width for channels, kv = 1.2.
            tr.note(|| {
                "Shear parallel to the flanges is resisted by both flanges (G6), kv = 1.2.".into()
            });
            let b = if matches!(sec.shape, SteelShape::I { .. }) {
                tr.value(
                    "G6",
                    "Flange width for shear (half the flange of an I-shape)",
                    "b",
                    "{bf}/2",
                    &[("bf", bf, U::Length)],
                    bf / 2.0,
                    U::Length,
                )
            } else {
                tr.value(
                    "G6",
                    "Flange width for shear (full flange of a channel)",
                    "b",
                    "{bf}",
                    &[("bf", bf, U::Length)],
                    bf,
                    U::Length,
                )
            };
            let h_t = tr.value(
                "G6",
                "Flange slenderness",
                "h/t",
                "{b}/{tf}",
                &[("b", b, U::Length), ("tf", tf, U::Length)],
                b / tf,
                U::Dimensionless,
            );
            let cv = cv2_with(h_t, 1.2, e, fy, tr);
            let area = tr.value(
                "G6",
                "Shear area of both flanges",
                "Av",
                "2·{bf}·{tf}",
                &[("bf", bf, U::Length), ("tf", tf, U::Length)],
                2.0 * bf * tf,
                U::Area,
            );
            let vn = tr.value(
                "G6-1",
                "Nominal shear strength",
                "Vn",
                "0.6·{Fy}·{Av}·{Cv2}",
                &[fy_in, ("Av", area, U::Area), ("Cv2", cv, U::Dimensionless)],
                0.6 * fy * area * cv,
                U::Force,
            );
            make(tr, area, cv, vn, 0.90, 1.67, "G6-1 flange shear")
        }
        (SteelShape::Tube { tf, tw, .. }, _) => {
            // G4: two webs parallel to the shear, kv = 5.
            tr.note(|| "Shear in a rectangular HSS is resisted by the two walls parallel to it (G4), kv = 5.".into());
            let (b_flat, h_flat) = sec.tube_flats();
            let (h, t) = match axis {
                BendingAxis::Axis33 => (h_flat, tw),
                BendingAxis::Axis22 => (b_flat, tf),
            };
            let ht = [("h", h, U::Length), ("t", t, U::Length)];
            let aw = tr.value(
                "G4",
                "Shear area of the two walls",
                "Aw",
                "2·{h}·{t}",
                &ht,
                2.0 * h * t,
                U::Area,
            );
            let h_t = tr.value(
                "G4",
                "Wall slenderness",
                "h/t",
                "{h}/{t}",
                &ht,
                h / t,
                U::Dimensionless,
            );
            let cv = cv2_with(h_t, 5.0, e, fy, tr);
            let vn = tr.value(
                "G4-1",
                "Nominal shear strength",
                "Vn",
                "0.6·{Fy}·{Aw}·{Cv2}",
                &[fy_in, ("Aw", aw, U::Area), ("Cv2", cv, U::Dimensionless)],
                0.6 * fy * aw * cv,
                U::Force,
            );
            make(tr, aw, cv, vn, 0.90, 1.67, "G4-1 HSS shear")
        }
        (SteelShape::Pipe { od, t }, _) => {
            // G5 with Lv taken as the member length.
            let dt = od / t;
            let lv = tr.value(
                "G5",
                "Shear length, taken conservatively as the member length (not below D)",
                "Lv",
                "max({L}, {D})",
                &[("L", length, U::Length), ("D", od, U::Length)],
                length.max(od),
                U::Length,
            );
            let common = [("E", e, U::Stress), ("D/t", dt, U::Dimensionless)];
            let f1 = tr.value(
                "G5-2a",
                "Shear buckling stress depending on the shear length",
                "Fcr1",
                "1.60·{E}/(√({Lv}/{D})·({D/t})^1.25)",
                &[
                    common[0],
                    ("Lv", lv, U::Length),
                    ("D", od, U::Length),
                    common[1],
                ],
                1.60 * e / ((lv / od).sqrt() * dt.powf(1.25)),
                U::Stress,
            );
            let f2 = tr.value(
                "G5-2b",
                "Shear buckling stress independent of the shear length",
                "Fcr2",
                "0.78·{E}/({D/t})^1.5",
                &common,
                0.78 * e / dt.powf(1.5),
                U::Stress,
            );
            let fcr = tr.value(
                "G5-2",
                "Shear critical stress (not above 0.6Fy)",
                "Fcr",
                "min(max({Fcr1}, {Fcr2}), 0.6·{Fy})",
                &[("Fcr1", f1, U::Stress), ("Fcr2", f2, U::Stress), fy_in],
                f1.max(f2).min(0.6 * fy),
                U::Stress,
            );
            let area = tr.value(
                "G5",
                "Shear area, half the gross area",
                "Av",
                "{Ag}/2",
                &[("Ag", sec.area(), U::Area)],
                sec.area() / 2.0,
                U::Area,
            );
            let cv = tr.value(
                "G5",
                "Equivalent shear coefficient",
                "Cv",
                "{Fcr}/(0.6·{Fy})",
                &[("Fcr", fcr, U::Stress), fy_in],
                fcr / (0.6 * fy),
                U::Dimensionless,
            );
            let vn = tr.value(
                "G5-1",
                "Nominal shear strength",
                "Vn",
                "{Fcr}·{Av}",
                &[("Fcr", fcr, U::Stress), ("Av", area, U::Area)],
                fcr * area,
                U::Force,
            );
            make(tr, area, cv, vn, 0.90, 1.67, "G5-1 round HSS shear")
        }
        (SteelShape::Bar { .. } | SteelShape::Rod { .. }, _) => {
            // Solid bars are not covered by chapter G; Keystone uses 0.6·Fy on
            // the section's shear area.
            tr.note(|| {
                "Chapter G does not cover solid bars; Keystone takes 0.6Fy over the section's \
                 shear area."
                    .into()
            });
            let area = match axis {
                BendingAxis::Axis33 => sec.props.as2,
                BendingAxis::Axis22 => sec.props.as3,
            };
            let area = tr.given("Shear area of the section", "Av", area, U::Area);
            let vn = tr.value(
                "G1",
                "Nominal shear strength",
                "Vn",
                "0.6·{Fy}·{Av}",
                &[fy_in, ("Av", area, U::Area)],
                0.6 * fy * area,
                U::Force,
            );
            make(
                tr,
                area,
                1.0,
                vn,
                0.90,
                1.67,
                "0.6FyAv (solid section, Keystone)",
            )
        }
        (SteelShape::Angle { .. } | SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. }, _) => {
            unreachable!("handled above")
        }
    }
}
