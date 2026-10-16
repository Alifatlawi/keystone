//! ASCE 7-22 wind coefficients (Chapters 26 and 27) with their sources.
//!
//! The code works in US units (ft, mph, psf); the SI forms used here are
//! the code's own SI equations where it gives them (qz = 0.613·Kz·Kzt·Ke·V²
//! N/m² with V in m/s) and exact unit conversions otherwise.
//!
//! Sources (the final standard is not freely available): α and zg of Table
//! 26.11-1, the Kz expression (coefficient 2.41), Table 26.10-1 values and
//! GCpi of Table 26.13-1 as reproduced from ASCE 7-22 in ICC "Demystifying
//! Loads for Building Officials – Wind and Tornado Loads" (2024); the other
//! Table 26.11-1 columns (â, b̂, ᾱ, b̄, c, ℓ, ε̄, zmin), Kd placement in 27.3-1,
//! Cp of Figure 27.3-1, Ke and 27.1.5 from the ASCE 7-22 public-comment
//! drafts of Chapters 26 and 27 (2021). Values that only the drafts give are
//! marked "draft" below.

use keystone_core::wind::{Enclosure, Exposure};

pub const FOOT: f64 = 0.3048;
pub const MPH: f64 = 0.44704;
/// One lb/ft² in Pa.
pub const PSF: f64 = 4.448_221_615_260_5 / (FOOT * FOOT);

/// Terrain exposure constants of Table 26.11-1 (lengths in ft).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExposureConstants {
    pub alpha: f64,
    pub zg_ft: f64,
    pub a_hat: f64,
    pub b_hat: f64,
    pub alpha_bar: f64,
    pub b_bar: f64,
    pub c: f64,
    pub l_ft: f64,
    pub eps_bar: f64,
    pub zmin_ft: f64,
}

/// Table 26.11-1, ASCE 7-22. α and zg checked against the final table
/// (ICC 2024); â, b̂, ᾱ, b̄, c, ℓ, ε̄ and zmin from the public-comment draft
/// (ᾱ and b̄ changed from ASCE 7-16; b̂ of exposure D 1.07 → 1.09).
pub fn exposure_constants(e: Exposure) -> ExposureConstants {
    match e {
        Exposure::B => ExposureConstants {
            alpha: 7.5,
            zg_ft: 3280.0,
            a_hat: 1.0 / 7.5,
            b_hat: 0.84,
            alpha_bar: 1.0 / 4.5,
            b_bar: 0.47,
            c: 0.30,
            l_ft: 320.0,
            eps_bar: 1.0 / 3.0,
            zmin_ft: 30.0,
        },
        Exposure::C => ExposureConstants {
            alpha: 9.8,
            zg_ft: 2460.0,
            a_hat: 1.0 / 9.8,
            b_hat: 1.00,
            alpha_bar: 1.0 / 6.4,
            b_bar: 0.66,
            c: 0.20,
            l_ft: 500.0,
            eps_bar: 1.0 / 5.0,
            zmin_ft: 15.0,
        },
        Exposure::D => ExposureConstants {
            alpha: 11.5,
            zg_ft: 1935.0,
            a_hat: 1.0 / 11.5,
            b_hat: 1.09,
            alpha_bar: 1.0 / 8.0,
            b_bar: 0.78,
            c: 0.15,
            l_ft: 650.0,
            eps_bar: 1.0 / 8.0,
            zmin_ft: 7.0,
        },
    }
}

/// Coefficient of the Kz expression in the notes of Table 26.10-1 (ASCE 7-22).
pub const KZ_COEFFICIENT: f64 = 2.41;
/// Kz is constant below this height (ft), Table 26.10-1 notes.
pub const KZ_LOWER_FT: f64 = 15.0;

/// Velocity pressure exposure coefficient Kz at height z (m) above ground
/// (Table 26.10-1 notes): 2.41·(z/zg)^(2/α) for 15 ft ≤ z ≤ zg, the value at
/// 15 ft below.
pub fn kz(e: Exposure, z: f64) -> f64 {
    let c = exposure_constants(e);
    let z_ft = (z / FOOT).clamp(KZ_LOWER_FT, c.zg_ft);
    KZ_COEFFICIENT * (z_ft / c.zg_ft).powf(2.0 / c.alpha)
}

/// Mean of Kz over the heights z1..z2 (m), integrated exactly (the power law
/// above 15 ft, constant below).
pub fn kz_mean(e: Exposure, z1: f64, z2: f64) -> f64 {
    if z2 - z1 <= 1e-12 {
        return kz(e, z1);
    }
    let c = exposure_constants(e);
    let lower = KZ_LOWER_FT * FOOT;
    let top = c.zg_ft * FOOT;
    let p = 2.0 / c.alpha;
    // ∫ Kz dz over [a, b] within one branch.
    let integral = |a: f64, b: f64| -> f64 {
        if b <= a {
            return 0.0;
        }
        if b <= lower {
            return kz(e, lower) * (b - a);
        }
        if a >= top {
            return KZ_COEFFICIENT * (b - a);
        }
        let k = KZ_COEFFICIENT / top.powf(p);
        k * (b.powf(p + 1.0) - a.powf(p + 1.0)) / (p + 1.0)
    };
    let pieces = [(z1, z2.min(lower)), (z1.max(lower), z2.min(top)), (z1.max(top), z2)];
    pieces.iter().map(|&(a, b)| integral(a, b)).sum::<f64>() / (z2 - z1)
}

/// Ground elevation factor Ke = e^(−0.0000362·ze), ze the ground elevation in
/// ft above sea level (Table 26.9-1; the expression reproduces the table:
/// 0.96 at 1000 ft, 0.80 at 6000 ft); ze in m here.
pub fn ground_elevation_factor(elevation: f64) -> f64 {
    (-0.0000362 * elevation / FOOT).exp()
}

/// Velocity pressure qz = 0.613·Kz·Kzt·Ke·V² (26.10-1, SI form), Pa with V in m/s.
pub fn velocity_pressure(kz: f64, kzt: f64, ke: f64, v: f64) -> f64 {
    0.613 * kz * kzt * ke * v * v
}

/// Wall pressure coefficients of Figure 27.3-1.
pub const CP_WINDWARD: f64 = 0.8;
pub const CP_SIDE: f64 = -0.7;

/// Leeward wall Cp from L/B (Figure 27.3-1): −0.5 for 0–1, −0.3 at 2,
/// −0.2 for 4 and more, linear between.
pub fn cp_leeward(l_over_b: f64) -> f64 {
    let r = l_over_b.max(0.0);
    if r <= 1.0 {
        -0.5
    } else if r <= 2.0 {
        -0.5 + 0.2 * (r - 1.0)
    } else if r <= 4.0 {
        -0.3 + 0.05 * (r - 2.0)
    } else {
        -0.2
    }
}

/// Internal pressure coefficient magnitude |GCpi| (Table 26.13-1); applied with both signs.
pub fn gcpi(e: Enclosure) -> f64 {
    match e {
        Enclosure::Enclosed | Enclosure::PartiallyOpen => 0.18,
        Enclosure::PartiallyEnclosed => 0.55,
    }
}

/// Minimum design wind pressure on walls for the MWFRS of enclosed and
/// partially enclosed buildings, 16 lb/ft² (27.1.5), in Pa.
pub const MINIMUM_WALL_PRESSURE: f64 = 16.0 * PSF;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kz_expression_of_table_26_10_1() {
        // Fanella, "Structural Load Determination: 2024 IBC and ASCE/SEI 7-22",
        // Example 5.12 (as reproduced in ICC "Demystifying Loads", 2024,
        // slides 45–57): exposure B, Kz at the 15 levels of a 142.5 ft
        // building, computed with the 2.41·(z/zg)^(2/α) expression.
        let fanella = [
            (142.5, 1.04),
            (133.0, 1.03),
            (123.5, 1.01),
            (114.0, 0.98),
            (104.5, 0.96),
            (95.0, 0.94),
            (85.5, 0.91),
            (76.0, 0.88),
            (66.5, 0.85),
            (57.0, 0.82),
            (47.5, 0.78),
            (38.0, 0.73),
            (28.5, 0.68),
            (19.0, 0.61),
            (9.5, 0.57),
        ];
        for (z, k) in fanella {
            let got = kz(Exposure::B, z * FOOT);
            assert!((got - k).abs() <= 0.005, "z = {z} ft: {got} vs {k}");
        }
        // Table 26.10-1 (ASCE 7-22) rounded values where the expression
        // reproduces them; the table and the expression differ by up to 0.01
        // elsewhere (e.g. B at 30 ft: table 0.70, expression 0.689), and both
        // are permitted.
        let rows: [(f64, [f64; 3]); 4] = [(15.0, [0.57, 0.85, 1.03]), (40.0, [0.74, 1.04, 1.22]), (60.0, [0.83, 1.13, 1.31]), (0.0, [0.57, 0.85, 1.03])];
        for (z, k) in rows {
            for (e, want) in Exposure::ALL.into_iter().zip(k) {
                let got = kz(e, z * FOOT);
                assert!((got - want).abs() <= 0.0101, "{e:?} z = {z} ft: {got} vs {want}");
            }
        }
        // SI check: exposure C at 10 m, 2.41·(10/750)^(2/9.8) ≈ 1.00.
        assert!((kz(Exposure::C, 10.0) - 0.9985).abs() < 0.002);
    }

    #[test]
    fn kz_mean_integrates_exactly() {
        for e in Exposure::ALL {
            for (a, b) in [(0.0, 3.0), (2.0, 9.0), (5.0, 60.0), (100.0, 103.5)] {
                let n = 20_000;
                let h = (b - a) / n as f64;
                let numeric: f64 = (0..n).map(|i| kz(e, a + (i as f64 + 0.5) * h)).sum::<f64>() / n as f64;
                assert!((kz_mean(e, a, b) - numeric).abs() < 1e-6, "{e:?} {a}..{b}");
            }
        }
        assert_eq!(kz_mean(Exposure::C, 4.0, 4.0), kz(Exposure::C, 4.0));
    }

    #[test]
    fn leeward_cp_and_other_coefficients() {
        assert_eq!(cp_leeward(0.5), -0.5);
        assert_eq!(cp_leeward(1.0), -0.5);
        assert!((cp_leeward(1.5) - -0.4).abs() < 1e-12);
        assert!((cp_leeward(2.0) - -0.3).abs() < 1e-12);
        assert!((cp_leeward(3.0) - -0.25).abs() < 1e-12);
        assert_eq!(cp_leeward(6.0), -0.2);
        assert_eq!(gcpi(Enclosure::PartiallyEnclosed), 0.55);
        // 16 psf = 0.766 kN/m² (the code's SI value is 0.77 kN/m²).
        assert!((MINIMUM_WALL_PRESSURE - 766.08).abs() < 0.01);
        // Ke at sea level is 1; at 1000 ft about 0.96 (Table 26.9-1).
        assert_eq!(ground_elevation_factor(0.0), 1.0);
        assert!((ground_elevation_factor(1000.0 * FOOT) - 0.96).abs() < 0.005);
        // 0.00256 psf/mph² is 0.613 Pa/(m/s)².
        assert!((0.00256 * PSF / (MPH * MPH) - 0.613).abs() < 0.001);
    }
}
