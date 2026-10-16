//! Flexure of rectangular HSS (F7) and round HSS (F8).

use crate::steel::section::{SteelSection, SteelShape};
use crate::steel::aisc360::classify::{Classification, ElementClass};
use crate::common::trace::TraceUnit;
use super::*;

use TraceUnit as U;

/// F7: rectangular HSS about either axis.
pub(super) fn tube(
    sec: &SteelSection,
    class: &Classification,
    axis: BendingAxis,
    lb: f64,
    cb: f64,
    tr: &mut Tr,
) -> Result<FlexureStrength, String> {
    let SteelShape::Tube { d, b, tf, tw, .. } = sec.shape else {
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
pub(super) fn reduced_modulus(i: f64, area: f64, height: f64, t: f64, removed: f64, tr: &mut Tr) -> f64 {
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
pub(super) fn pipe(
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
