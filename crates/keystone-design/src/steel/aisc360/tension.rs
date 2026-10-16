//! Tension (AISC 360 chapter D; D2 and D3-1 are the same in 360-16 and
//! 360-22, Table D3.1 HSS cases are in [`crate::steel::aisc360::shear_lag`]).

use crate::steel::aisc360::params::DesignMethod;
use crate::steel::section::{SteelSection, SteelShape};
use crate::common::trace::{TraceSection, TraceUnit};
use serde::Serialize;
use super::*;

use TraceUnit as U;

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
        } else if tr.spec().is_22() && matches!(sec.shape, SteelShape::Tube { .. } | SteelShape::Pipe { .. }) {
            tr.note(|| {
                "Shear lag factor U = 1 (D3): for HSS connected through gusset plates enter U from \
                 Table D3.1 Case 5 (single concentric gusset) or Case 6 (two side gussets), both \
                 revised in AISC 360-22."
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
