//! Calculation context threaded through the AISC 360 calculation functions
//! (the edition and an optional trace sink), and the trace of the section
//! properties.

use crate::steel::aisc360::edition::Spec;
use crate::steel::aisc360::params::DesignMethod;
use crate::steel::section::{SteelSection, SteelShape};
use crate::common::trace::{Comparison, TraceSection, TraceUnit};

use TraceUnit as U;

/// Calculation context threaded through the calculation functions: the AISC
/// 360 edition the clauses are evaluated to and an optional trace sink. When
/// the sink is off, every method only returns its value, so instrumented
/// code computes exactly what it computed before. [`Tr::off`] and [`Tr::on`]
/// evaluate to AISC 360-16 (the public strength functions of
/// [`crate::steel::aisc360`]); the edition engines use [`Tr::off_in`] and
/// [`Tr::on_in`].
pub(crate) struct Tr<'a>(Option<&'a mut TraceSection>, Spec);

impl<'a> Tr<'a> {
    /// No trace, AISC 360-16.
    pub(crate) fn off() -> Self {
        Self(None, Spec::V16)
    }

    /// Trace into `section`, AISC 360-16.
    pub(crate) fn on(section: &'a mut TraceSection) -> Self {
        Self(Some(section), Spec::V16)
    }

    /// No trace, evaluated to `spec`.
    pub(crate) fn off_in(spec: Spec) -> Self {
        Self(None, spec)
    }

    /// Trace into `section`, evaluated to `spec`.
    pub(crate) fn on_in(section: &'a mut TraceSection, spec: Spec) -> Self {
        Self(Some(section), spec)
    }

    /// The edition the calculation follows.
    pub(crate) fn spec(&self) -> Spec {
        self.1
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

impl SteelSection {
    /// Records the material and gross section properties the checks use.
    pub fn trace_properties(&self, trace: &mut TraceSection) {
        self.trace_properties_with(&mut Tr::on(trace));
    }

    pub(crate) fn trace_properties_with(&self, tr: &mut Tr) {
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
            SteelShape::Tube { d, b, tf, tw, r } => {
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
                if r > 0.0 {
                    tr.given("Outside corner radius", "r", r, U::Length);
                }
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
                crate::steel::aisc360::angles::trace_geometry(self, tr);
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
