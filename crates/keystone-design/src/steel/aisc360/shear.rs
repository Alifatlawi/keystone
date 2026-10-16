//! Shear (AISC 360 chapter G). The clauses used here (G2.1 webs without
//! stiffeners, Cv2 of G2.2, G3 to G6) have the same equations and numbers
//! in 360-16 and 360-22.

use crate::steel::aisc360::params::DesignMethod;
use crate::steel::section::{SteelSection, SteelShape};
use crate::common::trace::{TraceSection, TraceUnit};
use serde::Serialize;
use super::*;

use TraceUnit as U;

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
        let (area, cv, vn, equation) = crate::steel::aisc360::angles::shear(sec, axis, tr);
        return make(tr, area, cv, vn, 0.90, 1.67, equation);
    }
    match (sec.shape, axis) {
        (SteelShape::I { d, tw, .. } | SteelShape::Channel { d, tw, .. }, BendingAxis::Axis33) => {
            // G2.1: web shear, Aw = d·tw, no transverse stiffeners (kv = 5.34).
            if tr.spec().is_22() {
                // AISC 360-22 adds G2.3 (end panels with tension field action); like G2.2 it
                // needs transverse stiffeners, which Keystone does not model.
                tr.note(|| {
                    "Webs without transverse stiffeners (kv = 5.34): G2.1 applies. Tension field \
                     action (G2.2 interior panels, G2.3 end panels, new in AISC 360-22) needs \
                     stiffeners and is not used."
                        .into()
                });
            }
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
