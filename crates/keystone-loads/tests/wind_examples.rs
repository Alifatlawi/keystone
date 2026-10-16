//! Published worked examples reproduced with the wind load generators.
//!
//! Each example is rebuilt as a box of four corner columns with joints at
//! the levels and run through `keystone_loads::wind::compute`, the same
//! path the dialog and the session command use; point values (Kz, qz, qp)
//! are checked with the code functions.
//!
//! Sources (freely available documents):
//! * ASCE 7-22: D. A. Fanella, "Structural Load Determination: 2024 IBC and
//!   ASCE/SEI 7-22" (McGraw Hill), Example 5.12, as reproduced in ICC
//!   "Demystifying Loads for Building Officials – Wind and Tornado Loads"
//!   (2024 IBC / ASCE 7-22), slides 45–57,
//!   https://www.iccsafe.org/wp-content/uploads/DemystifyingLoads_24IBC_ASCE7-22_EC-85122-Part2.pdf
//!   (the book itself was not seen). Dlubal knowledge base article 002021
//!   ("Considering wind load cases 2 and 4 in RFEM 6 according to ASCE
//!   7-22") for the 27.3-1 pressure equation with Kd outside qz.
//! * EN 1991-1-4: Steel Buildings in Europe, "Multi-Storey Steel Buildings.
//!   Part 3: Actions" (ArcelorMittal, RWTH Aachen, SCI, 2009), Appendix A
//!   "Worked example: wind action on a multi-storey building",
//!   https://www.steelconstruction.info/images/b/bb/SBE_MS3_.pdf; JRC report
//!   EUR 26566 EN (2014), "Eurocode 2: Background & Applications – Design of
//!   concrete buildings – Worked examples", 1.3.2.

use keystone_core::wind::*;
use keystone_core::*;
use keystone_loads::wind::asce7::tables::{self as asce, FOOT, MPH, PSF};
use keystone_loads::wind::en1991_1_4::{profile, tables as en};
use keystone_loads::wind::{self, Direction};

/// Columns at the corners of an `lx` × `ly` plan, fixed at z = 0, with
/// joints at the `levels` (m).
fn boxed(levels: &[f64], lx: f64, ly: f64) -> Model {
    let mut m = Model::new("box");
    let steel = m.materials.insert(Material::steel("STEEL", 345.0e6, 450.0e6));
    let col = m.sections.insert(FrameSection::new("COL", steel, SectionShape::Pipe { diameter: 1.0, thickness: 0.05 }));
    for c in [[0.0, 0.0], [lx, 0.0], [lx, ly], [0.0, ly]] {
        let mut below = m.add_joint([c[0], c[1], 0.0]);
        m.joints[below].restraint = restraint::FIXED;
        for &h in levels {
            let j = m.add_joint([c[0], c[1], h]);
            m.add_frame(below, j, col);
            below = j;
        }
    }
    m
}

fn psf(pa: f64) -> f64 {
    pa / PSF
}

/// Fanella Example 5.12 (ASCE 7-22 directional procedure): 15 storeys of
/// 9.5 ft, h = 142.5 ft, flat roof, V = 105 mph, exposure B, Kzt = Ke = 1,
/// Kd = 0.85, enclosed (GCpi ±0.18). N-S wind: B = 91.83 ft, L = 61.0 ft,
/// Gf = 0.93 (flexible, given); E-W wind: B = 61.0 ft, L = 91.83 ft, Gf = 0.96.
///
/// Published (psf): qz = 0.00256·Kz·105² = 28.224·Kz with Kz from the 2.41
/// expression rounded to two decimals; qh = 29.4; N-S windward external
/// q·Kd·Gf·0.8 = 18.6 at the roof and 10.2 at 9.5 ft, leeward (L/B = 0.664,
/// Cp = −0.5) −11.6, internal ±4.5; E-W windward 19.2 at the roof, leeward
/// (L/B = 1.505, Cp = −0.40) −9.6; load case 2 at the roof 0.75 × (18.6,
/// 11.6) = 14.0 and 8.7 psf. The published case 2 torsion (122.8 ft-k at the
/// roof) implies e ≈ 0.135·B, consistent with the flexible-building
/// eccentricity of 27.3-4 whose inputs the slides do not give; it is not
/// reproduced (the generator uses e = 0.15·B of Figure 27.3-8).
#[test]
fn fanella_example_5_12_asce7_22() {
    let levels: Vec<f64> = (1..=15).map(|k| k as f64 * 9.5 * FOOT).collect();
    // Plan: x = 91.83 ft, y = 61.0 ft; N-S wind runs along Y (B = 91.83 ft).
    let m = boxed(&levels, 91.83 * FOOT, 61.0 * FOOT);
    let p = Asce7Wind {
        v: 105.0 * MPH,
        exposure: Exposure::B,
        ke: Some(1.0),
        gust: Asce7Gust::Given(0.93),
        cases: [true, true, false, false],
        minimum: false,
        ..Default::default()
    };
    let mut def = WindLoads::new(WindCode::Asce7_22(p.clone()));
    def.directions = [false, true];
    let ns = wind::compute(&m, &def).unwrap();
    let qh = ns.parameters.find("qh").unwrap();
    // Published 29.4 psf from Kh rounded to 1.04; the expression gives
    // Kh = 1.0437 and qh = 29.46 psf.
    assert!((psf(qh) - 29.4).abs() < 0.07, "qh = {} psf", psf(qh));
    assert!((psf(ns.parameters.find("qi·Kd·GCpi").unwrap()) - 4.5).abs() < 0.05);
    let y = ns.direction(Direction::Y).unwrap();
    assert!((y.crosswind / FOOT - 91.83).abs() < 1e-9 && (y.alongwind / FOOT - 61.0).abs() < 1e-9);
    assert_eq!(y.trace.find("Cp,l"), Some(-0.5));
    assert!((psf(y.forces[14].p_leeward) - -11.6).abs() < 0.05, "{}", psf(y.forces[14].p_leeward));
    // Kz and qz at every level. The slides print Kz to two decimals and qz
    // to 0.1 psf, sometimes from the rounded Kz (27.7 at 114 ft = 28.224 ×
    // 0.98) and sometimes from the exact one (29.4 at 142.5 ft = 28.224 ×
    // 1.0437 truncated): each printed qz lies within 0.06 psf of one of the
    // two (the SI constant 0.613 is also 0.05 % below 0.00256 psf/mph²).
    let published_qz = [16.1, 17.2, 19.2, 20.6, 22.0, 23.1, 24.0, 24.8, 25.7, 26.5, 27.1, 27.7, 28.5, 29.1, 29.4];
    for (z, q) in levels.iter().zip(published_qz) {
        let exact = asce::kz(Exposure::B, *z);
        let rounded = (exact * 100.0).round() / 100.0;
        let qe = psf(asce::velocity_pressure(exact, 1.0, 1.0, p.v));
        let qr = psf(asce::velocity_pressure(rounded, 1.0, 1.0, p.v));
        assert!((qe - q).abs() < 0.08 || (qr - q).abs() < 0.06, "z = {} ft: {qe} / {qr} vs {q}", z / FOOT);
    }
    // Windward external pressures at the roof and at the first level.
    let pw = |q_psf: f64, g: f64| q_psf * 0.85 * g * 0.8;
    assert!((pw(29.4, 0.93) - 18.6).abs() < 0.05 && (pw(16.1, 0.93) - 10.2).abs() < 0.05);
    // The generator's storey pressures lie between those bounds (q̄z is the
    // mean over each tributary wall).
    assert!(y.forces.iter().all(|f| psf(f.p_windward) > 10.0 && psf(f.p_windward) < 18.7));
    // Load case 2 at the roof: 75 %.
    let roof = &y.forces[14];
    assert!((0.75 * pw(29.4, 0.93) - 14.0).abs() < 0.06 && (0.75 * psf(-roof.p_leeward) - 8.7).abs() < 0.05);

    // E-W: Gf = 0.96, L/B = 91.83/61 = 1.505, Cp = −0.5 + 0.2·0.505 = −0.399.
    let mut ew = def.clone();
    ew.directions = [true, false];
    ew.code = WindCode::Asce7_22(Asce7Wind { gust: Asce7Gust::Given(0.96), ..p });
    let out = wind::compute(&m, &ew).unwrap();
    let x = out.direction(Direction::X).unwrap();
    assert!((x.trace.find("Cp,l").unwrap() - -0.399).abs() < 0.001);
    assert!((psf(x.forces[14].p_leeward) - -9.6).abs() < 0.05, "{}", psf(x.forces[14].p_leeward));
    assert!((pw(29.4, 0.96) - 19.2).abs() < 0.05);
    // Storey forces: F = (pw − pl)·B·Δz; Σ over the levels equals the base shear.
    let sum: f64 = x.forces.iter().map(|f| f.force).sum();
    assert!((sum - x.base_shear).abs() < 1e-9 * sum);
}

/// Dlubal KB 002021 (ASCE 7-22): V = 107 mph, exposure B, Kz = 0.57 (0–15
/// ft, table value), Kh = 0.66, Kd = 0.85, G = 0.85, GCpi = 0.18:
/// qz = 16.71 psf, qh = 19.34 psf and the windward wall pressure with +GCpi
/// p = 16.71·0.85·0.85·0.8 − 19.34·0.85·0.18 = 6.70 psf (27.3-1, Kd in the
/// pressure equation, not in qz). The article's case 3 and 4 definitions are
/// wrong and are not used.
#[test]
fn dlubal_002021_pressure_equation() {
    let v = 107.0 * MPH;
    let qz = asce::velocity_pressure(0.57, 1.0, 1.0, v);
    let qh = asce::velocity_pressure(0.66, 1.0, 1.0, v);
    // The SI constant 0.613 is 0.05 % below 0.00256 psf/mph² (0.6133).
    assert!((psf(qz) - 16.71).abs() < 0.015 && (psf(qh) - 19.34).abs() < 0.015);
    let p = qz * 0.85 * 0.85 * asce::CP_WINDWARD - qh * 0.85 * asce::gcpi(Enclosure::Enclosed);
    assert!((psf(p) - 6.70).abs() < 0.01, "{}", psf(p));
}

/// SBE "Multi-Storey Steel Buildings, Part 3", Appendix A: 120 m × 10 m
/// building, h = 35 m (33.5 m + 1.5 m parapet), vb,0 = 26 m/s, cdir =
/// cseason = co = 1, terrain III (z0 = 0.3 m, zmin = 5 m), ρ = 1.25.
///
/// Published: qb = 422.5 N/m², kr = 0.215; wind on the long side (b = 120 m,
/// h ≤ b, ze = h): cr = 1.023, vm = 26.6 m/s, Iv = 0.21, qp = 1.09 kN/m²
/// (1.097 exactly; the sheet works with rounded Iv and vm); wind on the
/// gable (b = 10 m, h > 2b): strips 0–10, 10–15, 15–20, 20–25, 25–35 m with
/// qp = 0.72, 0.84, 0.92, 1.00, 1.09 kN/m². Long side: h/d = 3.5, D = +0.8,
/// E printed −0.6 (Table 7.1 interpolates to −0.625); gable: h/d = 0.29,
/// D +0.7, E −0.3 (interpolated: +0.706, −0.311). cs·cd by Annex B: 0.773
/// (long side, n1 = 0.9 Hz, δ = 0.076), 0.884 (gable, n1 = 3.1 Hz,
/// δ = 0.0503). Net long-side pressures with cpi = +0.2 (Table A.3):
/// A −1.23, D +0.46, E −0.72 kN/m².
///
/// The sheet applies the strip qp to the leeward and side zones and no
/// lack-of-correlation factor; the generator follows the recommended
/// procedure of 7.2.2(1) note (qp(h) on zones A, B, C, E) and 7.2.2(3).
#[test]
fn sbe_multi_storey_appendix_a_en1991() {
    let p = En1991Wind {
        vb0: 26.0,
        terrain: TerrainCategory::III,
        structural: StructuralFactor::Detailed { n1: [3.1, 0.9], delta: [0.0503, 0.076] },
        torsion: false,
        ..Default::default()
    };
    assert!((profile::terrain_factor(en::terrain(p.terrain).0) - 0.215).abs() < 5e-4);
    let top = profile::profile(&p, 35.0);
    // The sheet's cr = 1.023 uses kr rounded to 0.215 (exactly 1.0251).
    assert!((top.cr - 1.023).abs() < 0.0025 && (top.vm - 26.6).abs() < 0.06 && (top.iv - 0.21).abs() < 0.005);
    assert!((top.qp - 1097.0).abs() < 1.0, "{}", top.qp);
    // Gable strips (Figure 7.4, h > 2b) and their qp.
    let parts = profile::windward_parts(35.0, 10.0, 0.0, 35.0);
    assert_eq!(parts, [(0.0, 10.0, 10.0), (10.0, 25.0, 25.0), (25.0, 35.0, 35.0)]);
    for (ze, q) in [(10.0, 0.72), (15.0, 0.84), (20.0, 0.92), (25.0, 1.00), (35.0, 1.09)] {
        assert!((profile::profile(&p, ze).qp / 1e3 - q).abs() < 0.011, "ze = {ze}: {}", profile::profile(&p, ze).qp);
    }

    // The building: levels every 5 m up to 35 m, plan 120 m (x) × 10 m (y).
    let levels: Vec<f64> = (1..=7).map(|k| 5.0 * k as f64).collect();
    let m = boxed(&levels, 120.0, 10.0);
    let out = wind::compute(&m, &WindLoads::new(WindCode::En1991_1_4(p.clone()))).unwrap();
    // Wind along Y hits the long side (b = 120 m, d = 10 m).
    let long = out.direction(Direction::Y).unwrap();
    assert_eq!((long.crosswind, long.alongwind), (120.0, 10.0));
    let cscd = long.trace.find("cscd").unwrap();
    assert!((cscd - 0.773).abs() < 5e-4, "{cscd}");
    assert_eq!(long.trace.find("cpe,10,D"), Some(0.8));
    assert!((long.trace.find("cpe,10,E").unwrap() - -0.625).abs() < 1e-12);
    // Table A.3 net pressures with cpi = +0.2, from the sheet's cpe values.
    let net = |cpe: f64| cscd * top.qp * cpe - top.qp * 0.2;
    assert!((net(0.8) / 1e3 - 0.46).abs() < 0.01 && (net(-1.2) / 1e3 - -1.23).abs() < 0.015 && (net(-0.6) / 1e3 - -0.72).abs() < 0.015);
    // Storey forces: cs·cd·ψ·(qp(h)·0.8 + qp(h)·0.625)·120·Δz with
    // ψ = 0.85 + 0.15·(3.5 − 1)/4 = 0.94375 (not derived in the sheet).
    let psi = long.trace.find("ψ").unwrap();
    assert!((psi - 0.94375).abs() < 1e-12);
    let expected = cscd * psi * top.qp * (0.8 + 0.625) * 120.0 * (35.0 - 2.5);
    assert!((long.base_shear - expected).abs() < 1e-9 * expected, "{} vs {expected}", long.base_shear);
    // Wind along X hits the gable (b = 10 m): strip pressures on zone D.
    let gable = out.direction(Direction::X).unwrap();
    assert!((gable.trace.find("cscd").unwrap() - 0.884).abs() < 5e-4);
    // h/d = 35/120 = 0.2917: cpe,D = 0.7 + 0.1·(0.2917 − 0.25)/0.75.
    assert!((gable.trace.find("cpe,10,D").unwrap() - 0.705_556).abs() < 1e-5);
    // Level 5 m: wall 2.5…7.5 m, all in the lowest strip (ze = b = 10 m).
    assert!((gable.forces[0].q_windward - profile::profile(&p, 10.0).qp).abs() < 1e-9);
    // Level 25 m: wall 22.5…27.5 m, half at ze = 25 m, half at ze = h = 35 m.
    let mean = 0.5 * (profile::profile(&p, 25.0).qp + top.qp);
    assert!((gable.forces[4].q_windward - mean).abs() < 1e-9);
    assert!(gable.forces.iter().all(|f| f.q_leeward == top.qp));
}

/// JRC EUR 26566 EN, 1.3.2: terrain IV (z0 = 1 m, zmin = 10 m), vb = 30 m/s,
/// cpe = +0.8 and −0.4 (sum 1.2), cs·cd = 1: we = 1.2·qp(z). The printed
/// values 0.77 kN/m² (z ≤ 10 m) and 1.04 kN/m² (19 m) use kr ≈ 0.23; with
/// kr = 0.19·20^0.07 = 0.2343 (4.5) they are 0.794 and 1.085 kN/m², which the
/// report's later table partly uses (1.09 at 19 m).
#[test]
fn jrc_eur_26566_peak_velocity_pressure() {
    let p = En1991Wind { vb0: 30.0, terrain: TerrainCategory::IV, ..Default::default() };
    let we = |z: f64| 1.2 * profile::profile(&p, z).qp / 1e3;
    assert!((we(10.0) - 0.794).abs() < 0.001, "{}", we(10.0));
    assert!((we(5.0) - we(10.0)).abs() < 1e-12);
    assert!((we(19.0) - 1.085).abs() < 0.001, "{}", we(19.0));
    // ce(z) = kr²·ln z·(7 + ln z) for z0 = 1 m (as in the report).
    let kr = profile::terrain_factor(1.0);
    let ce = kr * kr * 19f64.ln() * (7.0 + 19f64.ln());
    assert!((profile::profile(&p, 19.0).qp / (0.5 * 1.25 * 900.0) - ce).abs() < 1e-12);
}

/// Dlubal KB 001517 ("Considering correlation for wind loads"): h = 7 m,
/// d = 6 m (h/d = 1.167): cpe,10 D = 0.800, E = −0.508; the correlation
/// factor by 7.2.2(3) is 0.85625 (the article rounds to 0.85).
#[test]
fn dlubal_001517_correlation() {
    let hd = 7.0 / 6.0;
    assert_eq!(en::cpe10(en::Zone::D, hd), 0.8);
    assert!((en::cpe10(en::Zone::E, hd) - -0.508).abs() < 0.0005);
    assert!((en::correlation_factor(hd) - 0.85625).abs() < 1e-12);
}
