//! Class 4 effective cross-section properties from the plate buckling rules of
//! EN 1993-1-5 4.4 (reduction factor ρ, buckling factor kσ, effective widths).
//!
//! Supported: doubly symmetric I/H sections and rectangular hollow sections
//! (Aeff in uniform compression, Weff about both axes). Channels and circular
//! hollow sections (EN 1993-1-6) return `Err`, so a class 4 channel or CHS is
//! reported as not supported rather than checked with gross properties.
//!
//! Following EN 1993-1-1 6.2.2.5(4), Aeff is found for uniform compression and
//! Weff for pure bending, separately. Doubly symmetric sections in uniform
//! compression keep their centroid, so the shift eN is zero. For bending, the
//! compression flange is reduced first and the web is then treated with the
//! stress ratio of the section made of the effective flange and gross web
//! (EN 1993-1-5 4.4(3)); no further iteration.

use crate::steel::en1993::classify::epsilon;
use crate::steel::section::{SteelSection, SteelShape};
use keystone_core::SectionShape;
use serde::Serialize;

/// Buckling factor kσ of an internal compression element for the stress ratio
/// ψ = σ2/σ1 (σ1 the larger compression; EN 1993-1-5 Table 4.1).
pub fn k_sigma_internal(psi: f64) -> f64 {
    let psi = psi.clamp(-3.0, 1.0);
    if psi >= 1.0 {
        4.0
    } else if psi > 0.0 {
        8.2 / (1.05 + psi)
    } else if psi >= -1.0 {
        // At ψ = −1 this gives 23.88, matching the tabulated 23.9.
        7.81 - 6.29 * psi + 9.78 * psi * psi
    } else {
        5.98 * (1.0 - psi).powi(2)
    }
}

/// Buckling factor kσ of an outstand whose free edge carries the larger
/// compression σ1, ψ = σ(supported edge)/σ1 (EN 1993-1-5 Table 4.2, upper part).
pub fn k_sigma_outstand_tip(psi: f64) -> f64 {
    let psi = psi.clamp(-3.0, 1.0);
    0.57 - 0.21 * psi + 0.07 * psi * psi
}

/// Buckling factor kσ of an outstand whose supported edge carries the larger
/// compression σ1, ψ = σ(free edge)/σ1 (EN 1993-1-5 Table 4.2, lower part).
pub fn k_sigma_outstand_root(psi: f64) -> f64 {
    let psi = psi.clamp(-1.0, 1.0);
    if psi >= 0.0 {
        0.578 / (psi + 0.34)
    } else {
        1.7 - 5.0 * psi + 17.1 * psi * psi
    }
}

/// Plate slenderness λ̄p = (b̄/t) / (28.4·ε·√kσ) (EN 1993-1-5 4.4(2)).
pub fn plate_slenderness(b_t: f64, eps: f64, k_sigma: f64) -> f64 {
    b_t / (28.4 * eps * k_sigma.sqrt())
}

/// Reduction factor ρ of an internal compression element (EN 1993-1-5 (4.2)):
/// unity up to λ̄p = 0.5 + √(0.085 − 0.055ψ), then (λ̄p − 0.055(3 + ψ))/λ̄p².
pub fn rho_internal(lambda_p: f64, psi: f64) -> f64 {
    let psi = psi.clamp(-3.0, 1.0);
    if lambda_p <= 0.5 + (0.085 - 0.055 * psi).sqrt() {
        1.0
    } else {
        ((lambda_p - 0.055 * (3.0 + psi)) / (lambda_p * lambda_p)).clamp(0.0, 1.0)
    }
}

/// Reduction factor ρ of an outstand compression element (EN 1993-1-5 (4.3)):
/// unity up to λ̄p = 0.748, then (λ̄p − 0.188)/λ̄p².
pub fn rho_outstand(lambda_p: f64) -> f64 {
    if lambda_p <= 0.748 {
        1.0
    } else {
        ((lambda_p - 0.188) / (lambda_p * lambda_p)).clamp(0.0, 1.0)
    }
}

/// Reduction of one plate element, for reporting.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlateReduction {
    /// "flange outstand (compression)", "web (bending y)", ...
    pub element: String,
    /// Width used for the slenderness (c of Table 5.2).
    pub width: f64,
    pub thickness: f64,
    pub psi: f64,
    pub k_sigma: f64,
    pub lambda_p: f64,
    pub rho: f64,
}

/// Effective properties of a class 4 section (EN 1993-1-1 6.2.2.5).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EffectiveProperties {
    /// Effective area in uniform compression.
    pub aeff: f64,
    /// Minimum effective elastic section moduli for bending about y-y (local 3)
    /// and z-z (local 2).
    pub weff_y: f64,
    pub weff_z: f64,
    pub reductions: Vec<PlateReduction>,
}

/// A rectangle in the bending coordinate u (perpendicular to the neutral
/// axis): extent [lo, hi] along u and size `width` parallel to the axis.
#[derive(Debug, Clone, Copy)]
struct Strip {
    lo: f64,
    hi: f64,
    width: f64,
}

impl Strip {
    fn new(lo: f64, hi: f64, width: f64) -> Self {
        Self { lo, hi, width }
    }
    fn area(&self) -> f64 {
        (self.hi - self.lo).max(0.0) * self.width.max(0.0)
    }
}

/// (area, centroid u, second moment about the centroid, lowest u, highest u).
fn strip_properties(strips: &[Strip]) -> (f64, f64, f64, f64, f64) {
    let area: f64 = strips.iter().map(Strip::area).sum();
    let centroid = strips
        .iter()
        .map(|s| s.area() * (s.lo + s.hi) / 2.0)
        .sum::<f64>()
        / area;
    let inertia = strips
        .iter()
        .map(|s| {
            let h = (s.hi - s.lo).max(0.0);
            let c = (s.lo + s.hi) / 2.0 - centroid;
            s.width.max(0.0) * h.powi(3) / 12.0 + s.area() * c * c
        })
        .sum();
    let (lo, hi) = strips
        .iter()
        .filter(|s| s.area() > 0.0)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), s| {
            (l.min(s.lo), h.max(s.hi))
        });
    (area, centroid, inertia, lo, hi)
}

/// Minimum elastic modulus of a strip set about its own centroid.
fn min_modulus(strips: &[Strip]) -> f64 {
    let (_, c, i, lo, hi) = strip_properties(strips);
    i / (c - lo).max(hi - c)
}

/// Effective strips of an internal element spanning [lo, hi] along u under
/// bending with the neutral axis at `na` and compression increasing towards
/// `hi`. `c_t` is the slenderness width ratio of Table 5.2, `t` the size of
/// the element parallel to the axis. EN 1993-1-5 Table 4.1: for ψ < 0 the
/// compressed length is bc = b̄/(1 − ψ), beff = ρ·bc with be1 = 0.4·beff next
/// to the compression edge and be2 = 0.6·beff next to the neutral axis; for
/// 0 ≤ ψ < 1, be1 = 2·beff/(5 − ψ) at the more compressed edge.
#[allow(clippy::too_many_arguments)]
fn internal_in_bending(
    lo: f64,
    hi: f64,
    na: f64,
    t: f64,
    c_t: f64,
    eps: f64,
    name: String,
    reductions: &mut Vec<PlateReduction>,
) -> Vec<Strip> {
    let s_hi = hi - na;
    let s_lo = lo - na;
    if s_hi <= 0.0 {
        return vec![Strip::new(lo, hi, t)];
    }
    let psi = (s_lo / s_hi).max(-3.0);
    let k = k_sigma_internal(psi);
    let lp = plate_slenderness(c_t, eps, k);
    let rho = rho_internal(lp, psi);
    reductions.push(PlateReduction {
        element: name,
        width: c_t * t,
        thickness: t,
        psi,
        k_sigma: k,
        lambda_p: lp,
        rho,
    });
    if rho >= 1.0 {
        return vec![Strip::new(lo, hi, t)];
    }
    // Lengths are taken on the actual element [lo, hi]; the Table 5.2 width
    // only enters the slenderness.
    let b = hi - lo;
    if psi < 0.0 {
        let bc = b / (1.0 - psi);
        let beff = rho * bc;
        let (be1, be2) = (0.4 * beff, 0.6 * beff);
        vec![Strip::new(lo, na + be2, t), Strip::new(hi - be1, hi, t)]
    } else {
        let beff = rho * b;
        let be1 = 2.0 * beff / (5.0 - psi);
        let be2 = beff - be1;
        vec![Strip::new(lo, lo + be2, t), Strip::new(hi - be1, hi, t)]
    }
}

fn reduction(
    element: &str,
    c: f64,
    t: f64,
    eps: f64,
    internal: bool,
    reductions: &mut Vec<PlateReduction>,
) -> f64 {
    let k = if internal { 4.0 } else { 0.43 };
    let lp = plate_slenderness(c / t, eps, k);
    let rho = if internal {
        rho_internal(lp, 1.0)
    } else {
        rho_outstand(lp)
    };
    reductions.push(PlateReduction {
        element: element.to_string(),
        width: c,
        thickness: t,
        psi: 1.0,
        k_sigma: k,
        lambda_p: lp,
        rho,
    });
    rho
}

/// Rectangular hollow section bending about the axis parallel to its
/// "flanges": `h` is the depth in the bending direction, `b` the flange width
/// (including the corners), `tf` the flange thickness, `tw` the web
/// thickness, `c_f` and `c_w` the Table 5.2 flat widths. The flanges run the
/// full width and the webs sit between them.
#[allow(clippy::too_many_arguments)]
fn rhs_weff(
    h: f64,
    b: f64,
    tf: f64,
    tw: f64,
    c_f: f64,
    c_w: f64,
    eps: f64,
    axis: &str,
    reductions: &mut Vec<PlateReduction>,
) -> f64 {
    let rho_f = reduction(
        &format!("compression flange (bending {axis})"),
        c_f,
        tf,
        eps,
        true,
        reductions,
    );
    let flanges = [
        Strip::new(0.0, tf, b),
        Strip::new(h - tf, h, b - (1.0 - rho_f) * c_f),
    ];
    let mut strips = flanges.to_vec();
    strips.push(Strip::new(tf, h - tf, 2.0 * tw));
    let (_, na, _, _, _) = strip_properties(&strips);
    strips.truncate(2);
    strips.extend(internal_in_bending(
        tf,
        h - tf,
        na,
        2.0 * tw,
        c_w / tw,
        eps,
        format!("webs (bending {axis})"),
        reductions,
    ));
    min_modulus(&strips)
}

/// Effective properties of a class 4 I/H or rectangular hollow section.
pub fn effective_properties(sec: &SteelSection) -> Result<EffectiveProperties, String> {
    let eps = epsilon(sec.fy);
    let mut red = Vec::new();
    match sec.shape {
        SteelShape::I { d, bf, tf, tw } => {
            let c_f = (bf - tw) / 2.0;
            let hw = d - 2.0 * tf;
            // Uniform compression: four outstands (kσ = 0.43) and the web (kσ = 4).
            let rho_f = reduction(
                "flange outstands (compression)",
                c_f,
                tf,
                eps,
                false,
                &mut red,
            );
            let rho_w = reduction("web (compression)", hw, tw, eps, true, &mut red);
            let aeff = sec.area() - 4.0 * (1.0 - rho_f) * c_f * tf - (1.0 - rho_w) * hw * tw;

            // Bending about y-y: u along the depth, compression flange on top.
            let top_width = tw + 2.0 * rho_f * c_f;
            let mut strips = vec![
                Strip::new(0.0, tf, bf),
                Strip::new(d - tf, d, top_width),
                Strip::new(tf, d - tf, tw),
            ];
            let (_, na, _, _, _) = strip_properties(&strips);
            strips.truncate(2);
            strips.extend(internal_in_bending(
                tf,
                d - tf,
                na,
                tw,
                hw / tw,
                eps,
                "web (bending y)".into(),
                &mut red,
            ));
            let weff_y = min_modulus(&strips);

            // Bending about z-z: u across the width from the tension tip (0)
            // to the compression tip (bf); the web is on the neutral axis of
            // the gross section. The compressed outstands have their larger
            // stress at the free edge: ψ = (tw/2)/(bf/2); for 0 ≤ ψ ≤ 1 the
            // effective width ρ·c is measured from the web (Table 4.2).
            let psi = tw / bf;
            let k = k_sigma_outstand_tip(psi);
            let lp = plate_slenderness(c_f / tf, eps, k);
            let rho = rho_outstand(lp);
            red.push(PlateReduction {
                element: "flange outstands (bending z)".into(),
                width: c_f,
                thickness: tf,
                psi,
                k_sigma: k,
                lambda_p: lp,
                rho,
            });
            let root = bf / 2.0 + tw / 2.0;
            let strips = [
                Strip::new(0.0, bf / 2.0 - tw / 2.0, 2.0 * tf),
                Strip::new(bf / 2.0 - tw / 2.0, root, d),
                Strip::new(root, root + rho * c_f, 2.0 * tf),
            ];
            let weff_z = min_modulus(&strips);
            Ok(EffectiveProperties {
                aeff: aeff.min(sec.area()),
                weff_y: weff_y.min(sec.props.s33),
                weff_z: weff_z.min(sec.props.s22),
                reductions: red,
            })
        }
        SteelShape::Tube { d, b, tf, tw, r } => {
            let (c_f, c_w) = sec.tube_flats();
            let rho_f = reduction("flanges (compression)", c_f, tf, eps, true, &mut red);
            let rho_w = reduction("webs (compression)", c_w, tw, eps, true, &mut red);
            let aeff = sec.area() - 2.0 * (1.0 - rho_f) * c_f * tf - 2.0 * (1.0 - rho_w) * c_w * tw;
            // Bending about y-y: flanges are the walls of thickness tf.
            let weff_y = rhs_weff(d, b, tf, tw, c_f, c_w, eps, "y", &mut red);
            // Bending about z-z the roles swap: the side walls (thickness tw)
            // become the flanges, taken over the full depth d so that they
            // include the corner squares, and the top/bottom walls between
            // them become the webs. The gross area is unchanged by the swap.
            let weff_z = rhs_weff(b, d, tw, tf, c_w, c_f, eps, "z", &mut red);
            // The strips above have square corners. With rounded corners the
            // gross moduli are smaller; the effective-width losses (all in the
            // flats) are taken off the actual gross values instead.
            let (weff_y, weff_z) = if r > 0.0 {
                let square = SectionShape::Tube {
                    depth: d,
                    width: b,
                    flange_thickness: tf,
                    web_thickness: tw,
                    corner_radius: 0.0,
                }
                .properties();
                (
                    sec.props.s33 - (square.s33 - weff_y),
                    sec.props.s22 - (square.s22 - weff_z),
                )
            } else {
                (weff_y, weff_z)
            };
            let weff_z = weff_z.min(sec.props.s22);
            Ok(EffectiveProperties {
                aeff: aeff.min(sec.area()),
                weff_y: weff_y.min(sec.props.s33),
                weff_z,
                reductions: red,
            })
        }
        SteelShape::Channel { .. } => Err(
            "class 4 channel: effective properties (shifted centroid) are not implemented".into(),
        ),
        SteelShape::Pipe { .. } => Err(
            "class 4 circular hollow section: EN 1993-1-6 shell buckling is not implemented".into(),
        ),
        SteelShape::Bar { .. } | SteelShape::Rod { .. } => Ok(EffectiveProperties {
            aeff: sec.area(),
            weff_y: sec.props.s33,
            weff_z: sec.props.s22,
            reductions: red,
        }),
        SteelShape::Angle { .. } | SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. } => {
            Err("angles and tees are not covered by the EN 1993-1-1 checks".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buckling_factors_match_table_values() {
        assert!((k_sigma_internal(1.0) - 4.0).abs() < 1e-12);
        assert!((k_sigma_internal(0.0) - 7.81).abs() < 1e-12);
        assert!((k_sigma_internal(-1.0) - 23.88).abs() < 1e-9);
        // Continuity at ψ = 0 from above: 8.2/1.05 = 7.8095.
        assert!((k_sigma_internal(1e-12) - 7.8095).abs() < 1e-4);
        assert!((k_sigma_outstand_tip(1.0) - 0.43).abs() < 1e-12);
        assert!((k_sigma_outstand_tip(0.0) - 0.57).abs() < 1e-12);
        assert!((k_sigma_outstand_root(1.0) - 0.578 / 1.34).abs() < 1e-12);
        assert!((k_sigma_outstand_root(0.0) - 1.7).abs() < 0.01);
    }

    #[test]
    fn reduction_factors() {
        // Internal, ψ = 1: limit 0.5 + √0.03 = 0.673; λ̄p = 1.0 → ρ = (1 − 0.22)/1 = 0.78.
        assert!((rho_internal(0.673, 1.0) - 1.0).abs() < 1e-12);
        assert!((rho_internal(1.0, 1.0) - 0.78).abs() < 1e-12);
        // Outstand: λ̄p = 1.0 → ρ = 1 − 0.188 = 0.812.
        assert!((rho_outstand(1.0) - 0.812).abs() < 1e-12);
        assert!((rho_outstand(0.7) - 1.0).abs() < 1e-12);
    }
}
