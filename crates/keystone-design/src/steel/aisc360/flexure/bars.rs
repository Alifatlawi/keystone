//! Flexure of solid rectangular and round bars (F11).
//!
//! AISC 360-22 F11.1 caps the plastic moment of rectangular bars at
//! 1.5FySx (F11-1) and of rounds at 1.6FySx (new F11-2); 360-16 F11-1 caps
//! both at 1.6FySx. A rectangular bar has Z = 1.5S exactly, so the cap does
//! not change its strength. F11.2 is renumbered (360-22 F11-3 to F11-5,
//! 360-16 F11-2 to F11-4) and its item (a) now also states that rounds and
//! rectangular bars bent about the minor axis have no lateral-torsional
//! buckling (360-16 item (d)).

use crate::steel::section::{SteelSection, SteelShape};
use crate::steel::aisc360::edition::Spec;
use crate::common::trace::TraceUnit;
use super::*;

use TraceUnit as U;

/// Equation numbers of F11 in an edition: (yielding, LTB slenderness and
/// inelastic, elastic Mn, elastic Fcr) and the labels of the governing equation.
struct F11 {
    yielding: &'static str,
    inelastic: &'static str,
    elastic: &'static str,
    fcr: &'static str,
    yielding_label: &'static str,
    inelastic_label: &'static str,
    elastic_label: &'static str,
    cap: f64,
}

fn f11(spec: Spec, round: bool) -> F11 {
    match (spec, round) {
        (Spec::V16, _) => F11 {
            yielding: "F11-1",
            inelastic: "F11-2",
            elastic: "F11-3",
            fcr: "F11-4",
            yielding_label: "F11-1 yielding",
            inelastic_label: "F11-2 LTB (inelastic)",
            elastic_label: "F11-3 LTB (elastic)",
            cap: 1.6,
        },
        (Spec::V22, round) => F11 {
            yielding: if round { "F11-2" } else { "F11-1" },
            inelastic: "F11-3",
            elastic: "F11-4",
            fcr: "F11-5",
            yielding_label: if round { "F11-2 yielding" } else { "F11-1 yielding" },
            inelastic_label: "F11-3 LTB (inelastic)",
            elastic_label: "F11-4 LTB (elastic)",
            cap: if round { 1.6 } else { 1.5 },
        },
    }
}

/// F11: solid rectangular and round bars.
pub(super) fn solid(sec: &SteelSection, axis: BendingAxis, lb: f64, cb: f64, tr: &mut Tr) -> FlexureStrength {
    let p = &sec.props;
    let (e, fy) = (sec.e, sec.fy);
    let (z, s) = match axis {
        BendingAxis::Axis33 => (p.z33, p.s33),
        BendingAxis::Axis22 => (p.z22, p.s22),
    };
    let eq = f11(tr.spec(), matches!(sec.shape, SteelShape::Rod { .. }));
    tr.note(|| {
        format!(
            "Solid bar bent about axis {} (F11). S and Z below are about that axis.",
            if axis == BendingAxis::Axis33 { 3 } else { 2 }
        )
    });
    let mp = tr.value(
        eq.yielding,
        "Plastic moment",
        "Mp",
        "{Fy}·{Z}",
        &[("Fy", fy, U::Stress), ("Z", z, U::SectionModulus)],
        fy * z,
        U::Moment,
    );
    let cap = eq.cap;
    let mp_cap = tr.value(
        eq.yielding,
        &format!("Nominal strength for yielding (not above {cap:.1}FyS)"),
        "Mn,Y",
        &format!("min({{Mp}}, {cap:.1}·{{Fy}}·{{S}})"),
        &[
            ("Mp", mp, U::Moment),
            ("Fy", fy, U::Stress),
            ("S", s, U::SectionModulus),
        ],
        mp.min(cap * fy * s),
        U::Moment,
    ); // F11-1 (360-22: F11-1 rectangular bars, F11-2 rounds)
    let mut limits = Limits::new();
    limits.add(mp_cap, eq.yielding_label, "Mn,Y");
    // LTB of a rectangular bar bent about its major axis: depth in the plane
    // of bending `dd`, thickness `tt`.
    let ltb = match (sec.shape, axis) {
        (SteelShape::Bar { d, b }, BendingAxis::Axis33) if d > b => Some((d, b)),
        (SteelShape::Bar { d, b }, BendingAxis::Axis22) if b > d => Some((b, d)),
        _ => None,
    };
    if let Some((dd, tt)) = ltb {
        let x = tr.value(
            eq.inelastic,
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
                eq.inelastic,
                "Yield moment",
                "My",
                "{Fy}·{S}",
                &[("Fy", fy, U::Stress), ("S", s, U::SectionModulus)],
                fy * s,
                U::Moment,
            );
            if x <= 1.9 * e / fy {
                tr.note(|| {
                    format!(
                        "0.08E/Fy < Lb·d/t² ≤ 1.9E/Fy: lateral-torsional buckling is inelastic \
                         ({}).",
                        eq.inelastic
                    )
                });
                limits.add(
                    tr.value(
                        eq.inelastic,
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
                    eq.inelastic_label,
                    "Mn,LTB",
                );
            } else {
                tr.note(|| {
                    format!("Lb·d/t² exceeds 1.9E/Fy: lateral-torsional buckling is elastic ({}).", eq.elastic)
                });
                let fcr = tr.value(
                    eq.fcr,
                    "Elastic lateral-torsional buckling stress",
                    "Fcr,LTB",
                    "1.9·{E}·{Cb}/({Lb·d/t²})",
                    &[ltb_inputs[1], ("Cb", cb, U::Dimensionless), ltb_inputs[0]],
                    1.9 * e * cb / x,
                    U::Stress,
                ); // F11-4
                limits.add(
                    tr.value(
                        eq.elastic,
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
                    eq.elastic_label,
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
