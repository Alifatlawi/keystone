//! EN 1991-1-4 structural factor cs·cd by the detailed procedure (6.3.1,
//! Annex B).
//!
//! In short (paraphrased): cs·cd = (1 + 2·kp·Iv(zs)·√(B² + R²)) / (1 + 7·Iv(zs))
//! (6.1) with the reference height zs = 0.6·h ≥ zmin (Figure 6.1); the
//! turbulent length scale L(z) = 300·(z/200)^α, α = 0.67 + 0.05·ln z0 (B.1);
//! the background factor B² = 1/(1 + 0.9·((b + h)/L(zs))^0.63) (B.3); the
//! non-dimensional spectral density SL = 6.8·fL/(1 + 10.2·fL)^(5/3) with
//! fL = n1·L(zs)/vm(zs) (B.1, B.2); the resonance response factor
//! R² = π²/(2δ)·SL·Rh·Rb (B.6) with the admittances
//! Rℓ(η) = 1/η − (1 − e^(−2η))/(2η²), ηh = 4.6·h·fL/L, ηb = 4.6·b·fL/L
//! (B.7, B.8); the peak factor kp = √(2·ln(ν·T)) + 0.6/√(2·ln(ν·T)) ≥ 3 (B.4)
//! with the up-crossing frequency ν = n1·√(R²/(B² + R²)) ≥ 0.08 Hz (B.5) and
//! T = 600 s. Checked against "Multi-Storey Steel Buildings, Part 3:
//! Actions" (Steel Buildings in Europe, 2009), Appendix A: cs·cd = 0.773 and 0.884.

use super::{profile, tables};
use crate::trace::{TraceSection, TraceUnit};
use keystone_core::wind::En1991Wind;

/// The terms of cs·cd.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Detailed {
    pub zs: f64,
    pub iv: f64,
    pub vm: f64,
    /// Turbulent length scale L(zs) (m).
    pub l: f64,
    pub b2: f64,
    pub fl: f64,
    pub sl: f64,
    pub rh: f64,
    pub rb: f64,
    pub r2: f64,
    pub nu: f64,
    pub kp: f64,
    pub cscd: f64,
}

/// Aerodynamic admittance Rℓ(η) (B.7, B.8); 1 for η = 0.
pub fn admittance(eta: f64) -> f64 {
    if eta <= 1e-9 { 1.0 } else { 1.0 / eta - (1.0 - (-2.0 * eta).exp()) / (2.0 * eta * eta) }
}

/// cs·cd of a building of height h and crosswind width b (m), with the
/// fundamental along-wind frequency n1 (Hz) and logarithmic decrement δ.
pub fn detailed(p: &En1991Wind, b: f64, h: f64, n1: f64, delta: f64) -> Detailed {
    let (z0, zmin) = tables::terrain(p.terrain);
    let zs = (0.6 * h).max(zmin);
    let pr = profile::profile(p, zs);
    let alpha = 0.67 + 0.05 * z0.ln();
    let l = 300.0 * (zs.max(zmin) / 200.0).powf(alpha);
    let b2 = 1.0 / (1.0 + 0.9 * ((b + h) / l).powf(0.63));
    let fl = n1 * l / pr.vm;
    let sl = 6.8 * fl / (1.0 + 10.2 * fl).powf(5.0 / 3.0);
    let rh = admittance(4.6 * h * fl / l);
    let rb = admittance(4.6 * b * fl / l);
    let r2 = std::f64::consts::PI.powi(2) / (2.0 * delta) * sl * rh * rb;
    let nu = (n1 * (r2 / (b2 + r2)).sqrt()).max(0.08);
    let k = (2.0 * (nu * 600.0).ln()).sqrt();
    let kp = (k + 0.6 / k).max(3.0);
    let cscd = (1.0 + 2.0 * kp * pr.iv * (b2 + r2).sqrt()) / (1.0 + 7.0 * pr.iv);
    Detailed { zs, iv: pr.iv, vm: pr.vm, l, b2, fl, sl, rh, rb, r2, nu, kp, cscd }
}

/// cs·cd of a direction with its trace.
pub fn detailed_traced(p: &En1991Wind, b: f64, h: f64, n1: f64, delta: f64, tr: &mut TraceSection) -> f64 {
    let n = TraceUnit::Dimensionless;
    let l = TraceUnit::Length;
    let (z0, _) = tables::terrain(p.terrain);
    let d = detailed(p, b, h, n1, delta);
    tr.input("6.3.1", "Fundamental along-wind frequency", "n1", n1, n);
    tr.input("6.3.1", "Logarithmic decrement of damping", "δ", delta, n);
    tr.value("Figure 6.1", "Reference height", "zs", "max(0.6·{h}, zmin)", &[("h", h, l)], d.zs, l);
    tr.value("4.7", "Turbulence intensity at zs", "Iv(zs)", "Iv({zs})", &[("zs", d.zs, l)], d.iv, n);
    tr.value("4.3", "Mean wind velocity at zs", "vm(zs)", "vm({zs})", &[("zs", d.zs, l)], d.vm, TraceUnit::Velocity);
    tr.value("B.1", "Turbulent length scale", "L(zs)", "300·({zs}/200)^(0.67 + 0.05·ln {z0})", &[("zs", d.zs, l), ("z0", z0, n)], d.l, l);
    tr.value("B.3", "Background factor", "B²", "1/(1 + 0.9·(({b} + {h})/{L})^0.63)", &[("b", b, l), ("h", h, l), ("L", d.l, l)], d.b2, n);
    tr.value("B.2", "Non-dimensional frequency", "fL", "{n1}·{L}/{vm}", &[("n1", n1, n), ("L", d.l, l), ("vm", d.vm, TraceUnit::Velocity)], d.fl, n);
    tr.value("B.2", "Spectral density function", "SL", "6.8·{fL}/(1 + 10.2·{fL})^(5/3)", &[("fL", d.fl, n)], d.sl, n);
    tr.value("B.7", "Aerodynamic admittance (height)", "Rh", "Rℓ(4.6·{h}·{fL}/{L})", &[("h", h, l), ("fL", d.fl, n), ("L", d.l, l)], d.rh, n);
    tr.value("B.8", "Aerodynamic admittance (width)", "Rb", "Rℓ(4.6·{b}·{fL}/{L})", &[("b", b, l), ("fL", d.fl, n), ("L", d.l, l)], d.rb, n);
    tr.value("B.6", "Resonance response factor", "R²", "π²/(2·{δ})·{SL}·{Rh}·{Rb}", &[("δ", delta, n), ("SL", d.sl, n), ("Rh", d.rh, n), ("Rb", d.rb, n)], d.r2, n);
    tr.value("B.5", "Up-crossing frequency (≥ 0.08 Hz)", "ν", "{n1}·√({R²}/({B²} + {R²}))", &[("n1", n1, n), ("R²", d.r2, n), ("B²", d.b2, n)], d.nu, n);
    tr.value("B.4", "Peak factor (≥ 3, T = 600 s)", "kp", "√(2·ln({ν}·600)) + 0.6/√(2·ln({ν}·600))", &[("ν", d.nu, n)], d.kp, n);
    tr.value("6.1", "Structural factor", "cscd", "(1 + 2·{kp}·{Iv}·√({B²} + {R²}))/(1 + 7·{Iv})", &[("kp", d.kp, n), ("Iv", d.iv, n), ("B²", d.b2, n), ("R²", d.r2, n)], d.cscd, n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::wind::TerrainCategory;

    #[test]
    fn structural_factor_of_the_sbe_example() {
        // Steel Buildings in Europe, "Multi-Storey Steel Buildings. Part 3:
        // Actions" (ArcelorMittal, RWTH, SCI, 2009), Appendix A, 3.2: terrain
        // III, vb = 26 m/s, h = 35 m.
        let p = En1991Wind { vb0: 26.0, terrain: TerrainCategory::III, ..Default::default() };
        // Wind on the long side: b = 120 m, n1 = 0.9 Hz, δ = 0.05 + 0.026.
        // Published: zs = 21 m, Iv = 0.235, L = 75.9 m, B² = 0.415, vm = 23.8,
        // fL = 2.87, SL = 0.0664, Rh = 0.15, Rb = 0.046, R² = 0.0297 (from
        // the rounded Rb), ν = 0.23, kp = 3.33, cs·cd = 0.773.
        let d = detailed(&p, 120.0, 35.0, 0.9, 0.076);
        assert_eq!(d.zs, 21.0);
        assert!((d.iv - 0.235).abs() < 5e-4);
        assert!((d.l - 75.9).abs() < 0.05);
        assert!((d.b2 - 0.415).abs() < 5e-4);
        assert!((d.vm - 23.8).abs() < 0.05);
        assert!((d.fl - 2.87).abs() < 5e-3);
        assert!((d.sl - 0.0664).abs() < 5e-4);
        assert!((d.rh - 0.15).abs() < 0.005 && (d.rb - 0.046).abs() < 0.001);
        assert!((d.r2 - 0.0297).abs() < 0.001);
        assert!((d.nu - 0.23).abs() < 0.006);
        assert!((d.kp - 3.33).abs() < 0.01);
        assert!((d.cscd - 0.773).abs() < 5e-4, "{}", d.cscd);
        // Wind on the gable: b = 10 m, n1 = 3.1 Hz, δ = 0.05 + 0.0003.
        // Published: B² = 0.607, SL = 0.0302, Rh = 0.0465, Rb = 0.153,
        // R² = 0.0211, kp = 3.59, cs·cd = 0.884.
        let g = detailed(&p, 10.0, 35.0, 3.1, 0.0503);
        assert!((g.b2 - 0.607).abs() < 5e-4);
        assert!((g.sl - 0.0302).abs() < 1e-4);
        assert!((g.rh - 0.0465).abs() < 5e-4 && (g.rb - 0.153).abs() < 5e-4);
        assert!((g.r2 - 0.0211).abs() < 5e-4);
        assert!((g.kp - 3.59).abs() < 0.005);
        assert!((g.cscd - 0.884).abs() < 5e-4, "{}", g.cscd);
        assert_eq!(admittance(0.0), 1.0);
    }
}
