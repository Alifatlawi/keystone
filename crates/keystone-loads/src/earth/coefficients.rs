//! Earth pressure coefficients.
//!
//! * At rest, EN 1997-1:2004 9.5.2: K0 = (1 − sin φ')·√OCR (Eq. 9.1, for
//!   horizontal ground; Jaky's K0 = 1 − sin φ' for normally consolidated
//!   soil, OCR = 1), and for ground sloping upwards from the wall at
//!   β ≤ φ' the horizontal component K0;β = K0·(1 + sin β) (Eq. 9.2).
//! * Active, Rankine (smooth vertical wall, level ground):
//!   Ka = (1 − sin φ')/(1 + sin φ') = tan²(45° − φ'/2).
//! * Active, Coulomb (plane sliding wedge behind a vertical wall with wall
//!   friction δ and the ground rising at β):
//!   Ka = cos²φ' / (cos δ·[1 + √(sin(φ' + δ)·sin(φ' − β)/(cos δ·cos β))]²);
//!   the thrust acts at δ to the wall's normal, so the pressure normal to
//!   the wall is Ka·cos δ. With δ = β = 0 it equals Rankine's value.
//!   (Coulomb 1776, as in the soil mechanics texts with the wall back
//!   vertical; checked against the table of PDHonline course C155.)
//!
//! EN 1997-1 Annex C gives charts and a numerical procedure (C.2) for the
//! limit values; they are close to Coulomb's for the active case but are
//! not implemented here.

use crate::trace::{TraceSection, TraceUnit};
use keystone_core::earth::{EarthCoefficient, Soil};

/// K0 = (1 − sin φ')·√OCR·(1 + sin β) (EN 1997-1 Eq. 9.1, 9.2); angles in degrees.
pub fn at_rest(phi: f64, ocr: f64, beta: f64) -> f64 {
    (1.0 - phi.to_radians().sin()) * ocr.sqrt() * (1.0 + beta.to_radians().sin())
}

/// Rankine's active coefficient for level ground; φ' in degrees.
pub fn rankine(phi: f64) -> f64 {
    let s = phi.to_radians().sin();
    (1.0 - s) / (1.0 + s)
}

/// Coulomb's active coefficient Ka for a vertical wall (angles in degrees).
pub fn coulomb(phi: f64, delta: f64, beta: f64) -> f64 {
    let (p, d, b) = (phi.to_radians(), delta.to_radians(), beta.to_radians());
    let root = ((p + d).sin() * (p - b).sin() / (d.cos() * b.cos())).max(0.0).sqrt();
    p.cos().powi(2) / (d.cos() * (1.0 + root).powi(2))
}

/// Checks the soil inputs; the message names the set.
pub fn check(set: &str, soil: &Soil) -> Result<(), String> {
    let bad = |what: &str| Err(format!("Set '{set}': {what}"));
    if !(soil.gamma > 0.0 && soil.gamma.is_finite()) {
        return bad("the unit weight γ must be positive");
    }
    if !(soil.gamma_sub >= 0.0 && soil.gamma_sub.is_finite()) {
        return bad("the submerged unit weight γ' must not be negative");
    }
    if !(soil.surcharge >= 0.0 && soil.surcharge.is_finite()) {
        return bad("the surcharge q must not be negative");
    }
    if !soil.ground.is_finite() {
        return bad("the ground level is not a number");
    }
    let uses_phi = !matches!(soil.coefficient, EarthCoefficient::Given { .. });
    if uses_phi && !(soil.phi > 0.0 && soil.phi < 90.0) {
        return bad("φ' must be between 0° and 90°");
    }
    if !(soil.beta >= 0.0 && soil.beta < 90.0) {
        return bad("the ground slope β must be between 0° and 90°");
    }
    match soil.coefficient {
        EarthCoefficient::AtRest { ocr } => {
            if !(ocr >= 1.0 && ocr.is_finite()) {
                return bad("the overconsolidation ratio OCR must be at least 1");
            }
            if soil.beta > soil.phi {
                return bad("EN 1997-1 9.5.2(4) covers ground slopes β ≤ φ' only");
            }
        }
        EarthCoefficient::Rankine => {
            if soil.beta != 0.0 {
                return bad("Rankine's coefficient here is for level ground: use Coulomb for a sloping ground (β > 0)");
            }
        }
        EarthCoefficient::Coulomb { delta } => {
            if !(delta >= 0.0 && delta <= soil.phi) {
                return bad("the wall friction angle δ must be between 0 and φ'");
            }
            if soil.beta > soil.phi {
                return bad("Coulomb's active wedge needs β ≤ φ' (the slope itself would slide)");
            }
        }
        EarthCoefficient::Given { k } => {
            if !(k >= 0.0 && k.is_finite()) {
                return bad("the given coefficient K must not be negative");
            }
        }
    }
    Ok(())
}

/// The coefficient of the pressure normal to the wall, with its trace.
pub fn normal_coefficient(soil: &Soil, tr: &mut TraceSection) -> f64 {
    let n = TraceUnit::Dimensionless;
    let a = TraceUnit::Angle;
    let (phi, beta) = (soil.phi, soil.beta);
    match soil.coefficient {
        EarthCoefficient::AtRest { ocr } => {
            tr.input("", "Angle of shearing resistance", "φ'", phi, a);
            let k0 = tr.value(
                "EN 1997-1 9.5.2(3), Eq. (9.1)",
                "Earth pressure at rest, horizontal ground",
                "K0",
                "(1 − sin {φ'})·√{OCR}",
                &[("φ'", phi, a), ("OCR", ocr, n)],
                at_rest(phi, ocr, 0.0),
                n,
            );
            if beta > 0.0 {
                tr.value("EN 1997-1 9.5.2(4), Eq. (9.2)", "At rest, ground sloping up from the wall", "K0;β", "{K0}·(1 + sin {β})", &[("K0", k0, n), ("β", beta, a)], at_rest(phi, ocr, beta), n)
            } else {
                k0
            }
        }
        EarthCoefficient::Rankine => {
            tr.value("Rankine", "Active pressure, smooth wall, level ground", "Ka", "(1 − sin {φ'})/(1 + sin {φ'})", &[("φ'", phi, a)], rankine(phi), n)
        }
        EarthCoefficient::Coulomb { delta } => {
            let ka = tr.value(
                "Coulomb",
                "Active pressure, vertical wall with friction",
                "Ka",
                "cos²{φ'}/(cos {δ}·[1 + √(sin({φ'} + {δ})·sin({φ'} − {β})/(cos {δ}·cos {β}))]²)",
                &[("φ'", phi, a), ("δ", delta, a), ("β", beta, a)],
                coulomb(phi, delta, beta),
                n,
            );
            let kn = tr.value("Coulomb", "Pressure normal to the wall", "Ka,n", "{Ka}·cos {δ}", &[("Ka", ka, n), ("δ", delta, a)], ka * delta.to_radians().cos(), n);
            if delta > 0.0 {
                tr.note("The tangential part Ka·sin δ·σ'v (wall friction, downwards on the wall) is not applied.");
            }
            kn
        }
        EarthCoefficient::Given { k } => tr.input("", "Earth pressure coefficient (given)", "K", k, n),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    /// φ' = 30°: Jaky K0 = 1 − 0.5 = 0.5 (EN 1997-1 Eq. 9.1 with OCR = 1);
    /// Rankine Ka = 1/3; Coulomb with δ = β = 0 equals Rankine.
    #[test]
    fn textbook_values_at_30_degrees() {
        assert!(close(at_rest(30.0, 1.0, 0.0), 0.5, 1e-12));
        assert!(close(at_rest(30.0, 4.0, 0.0), 1.0, 1e-12), "√OCR = 2");
        assert!(close(at_rest(30.0, 1.0, 30.0), 0.75, 1e-12), "(1 + sin 30°) = 1.5");
        assert!(close(rankine(30.0), 1.0 / 3.0, 1e-12));
        assert!(close(coulomb(30.0, 0.0, 0.0), 1.0 / 3.0, 1e-12));
        assert!(close(rankine(35.0), (45.0f64 - 17.5).to_radians().tan().powi(2), 1e-12), "tan²(45° − φ'/2)");
    }

    /// Coulomb Ka for a vertical wall and level backfill against the
    /// published table (PDHonline course C155, "Earth Pressure and
    /// Retaining Wall", Table 2, φ = 30°): 0.3333, 0.3189, 0.3085, 0.3014,
    /// 0.2973 for δ = 0, 5, 10, 15, 20° (δ = 2φ'/3; by hand:
    /// cos²30° = 0.75, sin 50°·sin 30° / cos 20° = 0.4076, √ = 0.6384,
    /// 0.75 / (0.9397 × 1.6384²) = 0.2973).
    #[test]
    fn coulomb_against_the_published_table() {
        for (delta, table) in [(0.0, 0.3333), (5.0, 0.3189), (10.0, 0.3085), (15.0, 0.3014), (20.0, 0.2973)] {
            let ka = coulomb(30.0, delta, 0.0);
            assert!(close(ka, table, 5e-5), "δ = {delta}: {ka}");
        }
        let ka = coulomb(30.0, 20.0, 0.0);
        // Horizontal (normal) component Ka·cos δ = 0.2794.
        assert!(close(ka * 20f64.to_radians().cos(), 0.2794, 5e-5));
        // A rising ground increases Ka; β = φ' is the limit.
        assert!(coulomb(30.0, 20.0, 15.0) > ka);
        assert!(coulomb(30.0, 20.0, 30.0).is_finite());
    }

    #[test]
    fn inputs_are_checked() {
        let ok = Soil::default();
        assert!(check("W1", &ok).is_ok());
        let e = check("W1", &Soil { coefficient: EarthCoefficient::Rankine, beta: 10.0, ..ok.clone() }).unwrap_err();
        assert!(e.contains("Set 'W1'") && e.contains("Coulomb"), "{e}");
        assert!(check("W1", &Soil { coefficient: EarthCoefficient::Coulomb { delta: 40.0 }, ..ok.clone() }).is_err());
        assert!(check("W1", &Soil { coefficient: EarthCoefficient::AtRest { ocr: 0.5 }, ..ok.clone() }).is_err());
        assert!(check("W1", &Soil { gamma: 0.0, ..ok.clone() }).is_err());
        assert!(check("W1", &Soil { coefficient: EarthCoefficient::Given { k: 3.0 }, phi: 0.0, ..ok }).is_ok(), "a given K needs no φ'");
    }
}
