//! Flexure of solid rectangular and round bars (F11).

use crate::steel::section::{SteelSection, SteelShape};
use crate::common::trace::TraceUnit;
use super::*;

use TraceUnit as U;

/// F11: solid rectangular and round bars.
pub(super) fn solid(sec: &SteelSection, axis: BendingAxis, lb: f64, cb: f64, tr: &mut Tr) -> FlexureStrength {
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
