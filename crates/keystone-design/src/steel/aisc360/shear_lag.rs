//! Shear lag factor U of Table D3.1 for HSS connected through gusset plates
//! (Cases 5 and 6), in AISC 360-16 and AISC 360-22.
//!
//! Keystone does not model connections: the member check takes U as a
//! design parameter ([`crate::steel::aisc360::params::SteelDesignParams::shear_lag_factor`]).
//! These functions give U for the HSS gusset connections from the
//! connection geometry, for entering it.
//!
//! * AISC 360-16 Table D3.1: Case 5 (round HSS, single concentric gusset)
//!   U = 1 for l ≥ 1.3D and U = 1 − x̄/l with x̄ = D/π for D ≤ l < 1.3D;
//!   Case 6 (rectangular HSS) U = 1 − x̄/l for l ≥ H with x̄ = (B² + 2BH)/(4(B + H))
//!   for a single concentric gusset and x̄ = B²/(4(B + H)) for two side
//!   gussets. Shorter connections are not covered.
//! * AISC 360-22 Table D3.1 (revised, see the comparison document, Chapter D):
//!   Case 5 combines round and rectangular HSS with a single concentric
//!   gusset through slots. Round: x̄ = R·sinθ/θ − tp/2, U = [1 + (x̄/l)^3.2]^−10.
//!   Rectangular: x̄ = b − (2b² + tH − 2t²)/(2H + 4b − 4t), U = 1 − x̄/l.
//!   Case 6 (rectangular HSS, two side gussets): U = (B·UB + H·UH)/(H + B)
//!   with UB = 3l²/(3l² + B²) and UH = 3l²/(3l² + H²). No length limits.
//!
//! The 360-22 table defines R, θ and b only in its figures. Keystone reads
//! them as follows: R is the mean radius (D − t)/2, 2θ the angle of the
//! wall arc on one side of the gusset (between the gusset faces, so
//! θ = π/2 − asin(tp/(2R))), and b = B/2, the distance from the outside face
//! of the HSS to the gusset centreline (the x̄ expression is the centroid of
//! that half section with square corners).

use crate::steel::aisc360::edition::Spec;
use std::f64::consts::PI;

/// An HSS end connection through gusset plates. Lengths in m.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HssGusset {
    /// Round HSS, outside diameter `d`, wall `t`, one concentric gusset of
    /// thickness `tp` through slots.
    RoundSingle { d: f64, t: f64, tp: f64 },
    /// Rectangular HSS with one concentric gusset through slots: `h` is the
    /// overall dimension in the plane of the gusset (H), `b` the overall
    /// dimension at 90° to it (B), `t` the wall, `tp` the gusset.
    RectangularSingle { h: f64, b: f64, t: f64, tp: f64 },
    /// Rectangular HSS with two side gusset plates: `h` in the plane of the
    /// connection (H), `b` at 90° to it (B).
    RectangularTwoSide { h: f64, b: f64 },
}

/// U with the eccentricity and the Table D3.1 case it came from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShearLag {
    pub u: f64,
    /// Connection eccentricity x̄ (m); `None` where the case has none (360-22 Case 6).
    pub x_bar: Option<f64>,
    /// "Table D3.1 Case 5", …
    pub case: &'static str,
}

/// Shear lag factor U of Table D3.1 for an HSS gusset connection of length
/// `l` (m), in the edition `spec`. Errors for connections the table does not
/// cover (360-16: shorter than D or H) or invalid dimensions.
pub fn hss_gusset_shear_lag(spec: Spec, connection: HssGusset, l: f64) -> Result<ShearLag, String> {
    if !(l > 0.0 && l.is_finite()) {
        return Err("the connection length l must be positive".into());
    }
    let clamp = |u: f64| u.clamp(0.0, 1.0);
    match (spec, connection) {
        (Spec::V16, HssGusset::RoundSingle { d, .. }) => {
            if l >= 1.3 * d {
                Ok(ShearLag { u: 1.0, x_bar: None, case: "Table D3.1 Case 5" })
            } else if l >= d {
                let x = d / PI;
                Ok(ShearLag { u: clamp(1.0 - x / l), x_bar: Some(x), case: "Table D3.1 Case 5" })
            } else {
                Err("AISC 360-16 Table D3.1 Case 5 requires l ≥ D".into())
            }
        }
        (Spec::V16, HssGusset::RectangularSingle { h, b, .. } | HssGusset::RectangularTwoSide { h, b }) => {
            if l < h {
                return Err("AISC 360-16 Table D3.1 Case 6 requires l ≥ H".into());
            }
            let x = match connection {
                HssGusset::RectangularSingle { .. } => (b * b + 2.0 * b * h) / (4.0 * (b + h)),
                _ => b * b / (4.0 * (b + h)),
            };
            Ok(ShearLag { u: clamp(1.0 - x / l), x_bar: Some(x), case: "Table D3.1 Case 6" })
        }
        (Spec::V22, HssGusset::RoundSingle { d, t, tp }) => {
            let r = (d - t) / 2.0;
            if !(r > 0.0 && tp >= 0.0 && tp < 2.0 * r) {
                return Err("invalid round HSS or gusset dimensions".into());
            }
            let theta = PI / 2.0 - (tp / (2.0 * r)).asin();
            let x = r * theta.sin() / theta - tp / 2.0;
            Ok(ShearLag { u: clamp((1.0 + (x / l).powf(3.2)).powi(-10)), x_bar: Some(x), case: "Table D3.1 Case 5" })
        }
        (Spec::V22, HssGusset::RectangularSingle { h, b, t, .. }) => {
            let half = b / 2.0;
            let x = half - (2.0 * half * half + t * h - 2.0 * t * t) / (2.0 * h + 4.0 * half - 4.0 * t);
            Ok(ShearLag { u: clamp(1.0 - x / l), x_bar: Some(x), case: "Table D3.1 Case 5" })
        }
        (Spec::V22, HssGusset::RectangularTwoSide { h, b }) => {
            let l2 = 3.0 * l * l;
            let ub = l2 / (l2 + b * b);
            let uh = l2 / (l2 + h * h);
            Ok(ShearLag { u: clamp((b * ub + h * uh) / (h + b)), x_bar: None, case: "Table D3.1 Case 6" })
        }
    }
}
