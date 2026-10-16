//! Compression (AISC 360-16 chapter E).

use crate::steel::aisc360::params::DesignMethod;
use crate::steel::section::{SteelSection, SteelShape};
use crate::steel::aisc360::classify::Classification;
use crate::common::trace::{TraceSection, TraceUnit};
use serde::Serialize;
use std::f64::consts::PI;
use super::*;

use TraceUnit as U;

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
/// individual member loaded through one leg (E5), see [`crate::steel::aisc360::angles::AngleMember`].
/// Other shapes ignore `member`.
#[allow(clippy::too_many_arguments)]
pub fn compression_of_member(
    sec: &SteelSection,
    class: &Classification,
    lc33: f64,
    lc22: f64,
    lcz: f64,
    method: DesignMethod,
    member: crate::steel::aisc360::angles::AngleMember,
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
    member: Option<crate::steel::aisc360::angles::AngleMember>,
    tr: &mut Tr,
) -> Result<CompressionStrength, String> {
    if matches!(sec.shape, SteelShape::Angle { .. }) {
        return crate::steel::aisc360::angles::angle_compression(sec, class, lc33, lc22, lcz, method, member, tr);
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
            Some(crate::steel::aisc360::angles::singly_symmetric_fe(sec, fe_22, tr))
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
            crate::steel::aisc360::angles::effective_area_open(sec, class, fcr, UNSTIFFENED, tr)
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
