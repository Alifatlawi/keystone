//! Gust-effect factors of ASCE 7-22 26.11: rigid buildings calculated by
//! 26.11.4 (G) and flexible buildings by 26.11.5 (Gf), in the code's US units
//! (ft, mph, ft/s). Equations as in the ASCE 7-22 public-comment draft of
//! Chapter 26 (the final text was not available); the rigid G is checked
//! against a published ASCE 7-16 example (same equations).
//!
//! Rigid (26.11.4): G = 0.925·(1 + 1.7·gQ·Iz̄·Q)/(1 + 1.7·gv·Iz̄) (26.11-6).
//!
//! In short (paraphrased): with the equivalent height z̄ = 0.6·h ≥ zmin, the
//! turbulence intensity Iz̄ = c·(33/z̄)^(1/6) (26.11-7), the integral length
//! scale Lz̄ = ℓ·(z̄/33)^ε̄ (26.11-9), the background response
//! Q = √(1/(1 + 0.63·((B + h)/Lz̄)^0.63)) (26.11-8), the mean hourly wind
//! speed V̄z̄ = b̄·(z̄/33)^ᾱ·(88/60)·V (26.11-16), the reduced frequency
//! N1 = n1·Lz̄/V̄z̄ (26.11-14), Rn = 7.47·N1/(1 + 10.3·N1)^(5/3) (26.11-13),
//! Rℓ = 1/η − (1 − e^(−2η))/(2η²) with η = 4.6·n1·h/V̄z̄ (Rh), 4.6·n1·B/V̄z̄
//! (RB) and 15.4·n1·L/V̄z̄ (RL) (26.11-15), the resonant response
//! R = √((1/β)·Rn·Rh·RB·(0.53 + 0.47·RL)) (26.11-12), the peak factor
//! gR = √(2·ln(3600·n1)) + 0.577/√(2·ln(3600·n1)) (26.11-11) and
//! gQ = gv = 3.4:
//! Gf = 0.925·(1 + 1.7·Iz̄·√(gQ²·Q² + gR²·R²)) / (1 + 1.7·gv·Iz̄) (26.11-10).

use super::tables::{self, FOOT, MPH};
use crate::trace::{TraceSection, TraceUnit};
use keystone_core::wind::Asce7Wind;

/// Rℓ of 26.11-15 (1 for η = 0).
pub fn r_l(eta: f64) -> f64 {
    if eta <= 1e-9 { 1.0 } else { 1.0 / eta - (1.0 - (-2.0 * eta).exp()) / (2.0 * eta * eta) }
}

/// The terms of Gf.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flexible {
    pub z_bar_ft: f64,
    pub iz: f64,
    pub lz_ft: f64,
    pub q: f64,
    pub vz_fps: f64,
    pub n1_reduced: f64,
    pub rn: f64,
    pub rh: f64,
    pub rb: f64,
    pub rl: f64,
    pub r: f64,
    pub gr: f64,
    pub gf: f64,
}

/// Iz̄, Lz̄ (ft), Q and the rigid G of 26.11-6 for mean roof height h and width B (ft).
pub fn rigid(c: &tables::ExposureConstants, h_ft: f64, b_ft: f64) -> (f64, f64, f64, f64) {
    let z_bar_ft = (0.6 * h_ft).max(c.zmin_ft);
    let iz = c.c * (33.0 / z_bar_ft).powf(1.0 / 6.0);
    let lz_ft = c.l_ft * (z_bar_ft / 33.0).powf(c.eps_bar);
    let q = (1.0 / (1.0 + 0.63 * ((b_ft + h_ft) / lz_ft).powf(0.63))).sqrt();
    let g = 0.925 * (1.0 + 1.7 * 3.4 * iz * q) / (1.0 + 1.7 * 3.4 * iz);
    (iz, lz_ft, q, g)
}

/// Rigid G of 26.11.4 for a direction with its trace (h, B in m).
pub fn rigid_traced(p: &Asce7Wind, h: f64, b: f64, tr: &mut TraceSection) -> f64 {
    let n = TraceUnit::Dimensionless;
    let c = tables::exposure_constants(p.exposure);
    let (iz, lz, q, g) = rigid(&c, h / FOOT, b / FOOT);
    let z_bar = (0.6 * h / FOOT).max(c.zmin_ft);
    tr.note(format!("Table 26.11-1, exposure {}: c = {}, ℓ = {} ft, ε̄ = {:.4}, zmin = {} ft.", p.exposure.label(), c.c, c.l_ft, c.eps_bar, c.zmin_ft));
    tr.value("26.11.4", "Equivalent height (0.6·h ≥ zmin), ft", "z̄", "max(0.6·{h[ft]}, {zmin})", &[("h[ft]", h / FOOT, n), ("zmin", c.zmin_ft, n)], z_bar, n);
    tr.value("26.11-7", "Turbulence intensity at z̄", "Iz̄", "{c}·(33/{z̄})^(1/6)", &[("c", c.c, n), ("z̄", z_bar, n)], iz, n);
    tr.value("26.11-9", "Integral length scale, ft", "Lz̄", "{ℓ}·({z̄}/33)^{ε̄}", &[("ℓ", c.l_ft, n), ("z̄", z_bar, n), ("ε̄", c.eps_bar, n)], lz, n);
    tr.value("26.11-8", "Background response factor", "Q", "√(1/(1 + 0.63·(({B}+{h})/{Lz̄})^0.63))", &[("B", b / FOOT, n), ("h", h / FOOT, n), ("Lz̄", lz, n)], q, n);
    tr.value("26.11-6", "Gust-effect factor, rigid building (gQ = gv = 3.4)", "G", "0.925·(1 + 1.7·3.4·{Iz̄}·{Q})/(1 + 1.7·3.4·{Iz̄})", &[("Iz̄", iz, n), ("Q", q, n)], g, n)
}

/// Gf for mean roof height h, width B and length L (ft), basic wind speed
/// V (mph), natural frequency n1 (Hz) and damping ratio β.
pub fn gf(c: &tables::ExposureConstants, h_ft: f64, b_ft: f64, l_ft: f64, v_mph: f64, n1: f64, beta: f64) -> Flexible {
    let z_bar_ft = (0.6 * h_ft).max(c.zmin_ft);
    let iz = c.c * (33.0 / z_bar_ft).powf(1.0 / 6.0);
    let lz_ft = c.l_ft * (z_bar_ft / 33.0).powf(c.eps_bar);
    let q = (1.0 / (1.0 + 0.63 * ((b_ft + h_ft) / lz_ft).powf(0.63))).sqrt();
    let vz_fps = c.b_bar * (z_bar_ft / 33.0).powf(c.alpha_bar) * (88.0 / 60.0) * v_mph;
    let n1_reduced = n1 * lz_ft / vz_fps;
    let rn = 7.47 * n1_reduced / (1.0 + 10.3 * n1_reduced).powf(5.0 / 3.0);
    let rh = r_l(4.6 * n1 * h_ft / vz_fps);
    let rb = r_l(4.6 * n1 * b_ft / vz_fps);
    let rl = r_l(15.4 * n1 * l_ft / vz_fps);
    let r = ((1.0 / beta) * rn * rh * rb * (0.53 + 0.47 * rl)).sqrt();
    let ln = (2.0 * (3600.0 * n1).ln()).sqrt();
    let gr = ln + 0.577 / ln;
    let (gq, gv) = (3.4, 3.4);
    let gf = 0.925 * (1.0 + 1.7 * iz * (gq * gq * q * q + gr * gr * r * r).sqrt()) / (1.0 + 1.7 * gv * iz);
    Flexible { z_bar_ft, iz, lz_ft, q, vz_fps, n1_reduced, rn, rh, rb, rl, r, gr, gf }
}

/// Gf of a direction with its trace (h, B, L in m; frequency n1 in Hz).
pub fn flexible(p: &Asce7Wind, h: f64, b: f64, l: f64, n1: f64, beta: f64, tr: &mut TraceSection) -> f64 {
    let n = TraceUnit::Dimensionless;
    let c = tables::exposure_constants(p.exposure);
    let f = gf(&c, h / FOOT, b / FOOT, l / FOOT, p.v / MPH, n1, beta);
    tr.input("26.11.5", "Natural frequency (flexible building)", "n1", n1, n);
    tr.input("26.11.5", "Damping ratio", "β", beta, n);
    tr.note(format!(
        "Table 26.11-1, exposure {}: c = {}, ℓ = {} ft, ε̄ = {:.4}, b̄ = {}, ᾱ = {:.4}, zmin = {} ft.",
        p.exposure.label(),
        c.c,
        c.l_ft,
        c.eps_bar,
        c.b_bar,
        c.alpha_bar,
        c.zmin_ft
    ));
    tr.value("26.11.4", "Equivalent height (0.6·h ≥ zmin), ft", "z̄", "max(0.6·{h[ft]}, {zmin})", &[("h[ft]", h / FOOT, n), ("zmin", c.zmin_ft, n)], f.z_bar_ft, n);
    tr.value("26.11-7", "Turbulence intensity at z̄", "Iz̄", "{c}·(33/{z̄})^(1/6)", &[("c", c.c, n), ("z̄", f.z_bar_ft, n)], f.iz, n);
    tr.value("26.11-9", "Integral length scale, ft", "Lz̄", "{ℓ}·({z̄}/33)^{ε̄}", &[("ℓ", c.l_ft, n), ("z̄", f.z_bar_ft, n), ("ε̄", c.eps_bar, n)], f.lz_ft, n);
    tr.value("26.11-8", "Background response factor", "Q", "√(1/(1 + 0.63·(({B}+{h})/{Lz̄})^0.63))", &[("B", b / FOOT, n), ("h", h / FOOT, n), ("Lz̄", f.lz_ft, n)], f.q, n);
    tr.value("26.11-16", "Mean hourly wind speed at z̄, ft/s", "V̄z̄", "{b̄}·({z̄}/33)^{ᾱ}·(88/60)·{V[mph]}", &[("b̄", c.b_bar, n), ("z̄", f.z_bar_ft, n), ("ᾱ", c.alpha_bar, n), ("V[mph]", p.v / MPH, n)], f.vz_fps, n);
    tr.value("26.11-14", "Reduced frequency", "N1", "{n1}·{Lz̄}/{V̄z̄}", &[("n1", n1, n), ("Lz̄", f.lz_ft, n), ("V̄z̄", f.vz_fps, n)], f.n1_reduced, n);
    tr.value("26.11-13", "Rn", "Rn", "7.47·{N1}/(1 + 10.3·{N1})^(5/3)", &[("N1", f.n1_reduced, n)], f.rn, n);
    tr.value("26.11-15", "Rh (η = 4.6·n1·h/V̄z̄)", "Rh", "Rℓ(4.6·{n1}·{h}/{V̄z̄})", &[("n1", n1, n), ("h", h / FOOT, n), ("V̄z̄", f.vz_fps, n)], f.rh, n);
    tr.value("26.11-15", "RB (η = 4.6·n1·B/V̄z̄)", "RB", "Rℓ(4.6·{n1}·{B}/{V̄z̄})", &[("n1", n1, n), ("B", b / FOOT, n), ("V̄z̄", f.vz_fps, n)], f.rb, n);
    tr.value("26.11-15", "RL (η = 15.4·n1·L/V̄z̄)", "RL", "Rℓ(15.4·{n1}·{L}/{V̄z̄})", &[("n1", n1, n), ("L", l / FOOT, n), ("V̄z̄", f.vz_fps, n)], f.rl, n);
    tr.value("26.11-12", "Resonant response factor", "R", "√((1/{β})·{Rn}·{Rh}·{RB}·(0.53 + 0.47·{RL}))", &[("β", beta, n), ("Rn", f.rn, n), ("Rh", f.rh, n), ("RB", f.rb, n), ("RL", f.rl, n)], f.r, n);
    tr.value("26.11-11", "Peak factor for resonant response", "gR", "√(2·ln(3600·{n1})) + 0.577/√(2·ln(3600·{n1}))", &[("n1", n1, n)], f.gr, n);
    tr.value(
        "26.11-10",
        "Gust-effect factor, flexible building (gQ = gv = 3.4)",
        "G",
        "0.925·(1 + 1.7·{Iz̄}·√(3.4²·{Q}² + {gR}²·{R}²))/(1 + 1.7·3.4·{Iz̄})",
        &[("Iz̄", f.iz, n), ("Q", f.q, n), ("gR", f.gr, n), ("R", f.r, n)],
        f.gf,
        n,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rigid_gust_factor_of_a_published_example() {
        // Bentley STAAD.Pro verification "ASCE 7-16 Wind Load Generation on
        // Building": exposure B with the ASCE 7-16 constants (c = 0.30,
        // ℓ = 320 ft, ε̄ = 1/3, zmin = 30 ft), h = 40 ft, B = 25 ft:
        // z̄ = 30 ft (zmin), Iz̄ = 0.3048, Lz̄ = 310.0 ft, Q = 0.8997, G = 0.8658.
        // 26.11-6 to 26.11-9 are unchanged in ASCE 7-22.
        let c = tables::ExposureConstants { c: 0.30, l_ft: 320.0, eps_bar: 1.0 / 3.0, zmin_ft: 30.0, ..tables::exposure_constants(keystone_core::wind::Exposure::B) };
        let (iz, lz, q, g) = rigid(&c, 40.0, 25.0);
        assert!((iz - 0.3048).abs() < 5e-5, "{iz}");
        assert!((lz - 310.0).abs() < 0.05, "{lz}");
        assert!((q - 0.8997).abs() < 5e-5, "{q}");
        assert!((g - 0.8658).abs() < 5e-5, "{g}");
    }

    #[test]
    fn flexible_gust_factor_limits() {
        let c = tables::exposure_constants(keystone_core::wind::Exposure::C);
        // Rℓ(0) = 1 and Rℓ decreases with η.
        assert_eq!(r_l(0.0), 1.0);
        assert!(r_l(1.0) < 1.0 && r_l(5.0) < r_l(1.0));
        // A stiff building (high n1) has a negligible resonant part: Gf tends
        // to the rigid G of 26.11-6 with gR·R → 0.
        let f = gf(&c, 100.0, 80.0, 60.0, 115.0, 50.0, 0.02);
        let (_, _, _, g) = rigid(&c, 100.0, 80.0);
        assert!(f.r < 0.05);
        assert!((f.gf - g).abs() < 0.01, "{} vs {g}", f.gf);
        // Lower frequency and damping increase Gf.
        let soft = gf(&c, 300.0, 100.0, 100.0, 115.0, 0.25, 0.01);
        assert!(soft.gf > f.gf + 0.1);
    }
}
