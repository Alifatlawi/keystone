//! ACI 318-19 section-level checks against hand calculations.
//!
//! Common data (made-up): f'c = 28 MPa (β1 = 0.85), fy = fyt = 420 MPa,
//! Es = 200 GPa → εty = 0.0021, εcu = 0.003, λ = 1.

use keystone_design::concrete::ColumnSection;
use keystone_design::concrete::aci318::*;
use std::f64::consts::PI;

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= rel * expected.abs().max(1e-12),
        "{what}: got {actual}, expected {expected} (rel. tol {rel})"
    );
}

fn mat() -> ConcreteMaterial {
    let fc = 28.0e6;
    ConcreteMaterial::new(fc, 4700.0 * 28f64.sqrt() * 1e6, 420.0e6, 420.0e6, 1.0)
}

#[test]
fn beta1_and_phi() {
    // 22.2.2.4.3: 0.85 up to 28 MPa, −0.05 per 7 MPa, floor 0.65.
    assert_close(beta1(28.0e6), 0.85, 1e-12, "β1(28)");
    assert_close(beta1(35.0e6), 0.80, 1e-12, "β1(35)");
    assert_close(beta1(70.0e6), 0.65, 1e-12, "β1(70)");
    // Table 21.2.2 with εty = 0.0021: tied 0.65 → 0.90 between 0.0021 and 0.0051.
    let ety = 0.0021;
    assert_close(
        phi_from_strain(0.001, ety, Confinement::Tied),
        0.65,
        1e-12,
        "φ cc",
    );
    assert_close(
        phi_from_strain(0.0036, ety, Confinement::Tied),
        0.775,
        1e-12,
        "φ mid",
    );
    assert_close(
        phi_from_strain(0.0036, ety, Confinement::Spiral),
        0.825,
        1e-12,
        "φ spiral mid",
    );
    assert_close(
        phi_from_strain(0.006, ety, Confinement::Tied),
        0.90,
        1e-12,
        "φ tc",
    );
}

#[test]
fn singly_reinforced_beam_quadratic() {
    // b = 300 mm, d = 540 mm, Mu = 300 kN·m, φ = 0.9.
    // φ·0.85·f'c·b = 0.9·0.85·28·300 = 6426 N/mm
    // a = d − √(d² − 2Mu/6426) = 540 − √(291 600 − 93 370.68) = 94.7705 mm
    // As = 0.85·28·300·94.7705/420 = 1611.098 mm²
    // c = a/β1 = 111.495 mm, εt = 0.003·(540 − 111.495)/111.495 = 0.011530 ≥ 0.0051 → φ = 0.9
    let m = mat();
    let fd = design_flexure(0.3, 0.54, 0.06, -300.0e3, &m, true, 0.04);
    assert!(!fd.doubly && fd.failure.is_none());
    assert_close(fd.as_strength, 1611.098e-6, 1e-6, "As");
    assert_close(fd.as_required, 1611.098e-6, 1e-6, "As required");
    assert_close(fd.c, 0.111_494_7, 1e-6, "c");
    assert_close(fd.eps_t.unwrap(), 0.011_530, 1e-4, "εt");
    assert_eq!(fd.phi, 0.9);
    // As,min = max(0.25√28, 1.4)/420·300·540 = 0.0033333·162 000 = 540 mm²
    assert_close(fd.as_min, 540.0e-6, 1e-9, "As,min");
    assert!(!fd.min_governs);

    // The provided steel reproduces φMn = Mu by strain compatibility.
    let cap = rect_flexural_strength(0.3, 0.6, 0.54, fd.as_strength, 0.06, 0.0, &m);
    assert_close(cap.phi_mn, 300.0e3, 1e-6, "φMn of the designed steel");
}

#[test]
fn heavily_reinforced_section_is_in_the_phi_transition() {
    // b = 300, h = 600, d = 540 mm, As = 3500 mm², no compression steel.
    // Assuming yield: c = 3500·420/(0.85·28·0.85·300) = 1 470 000/6069 = 242.2145 mm
    // εt = 0.003·(540 − 242.2145)/242.2145 = 0.0036883 → 0.0021 < εt < 0.0051 (yields, transition)
    // φ = 0.65 + 0.25·(0.0036883 − 0.0021)/0.003 = 0.782357
    // a = 205.8824 mm, Mn = 3500·420·(540 − 102.9412) = 642.4765 kN·m, φMn = 502.646 kN·m
    let cap = rect_flexural_strength(0.3, 0.6, 0.54, 3500.0e-6, 0.06, 0.0, &mat());
    assert_close(cap.c, 0.242_214_5, 1e-6, "c");
    assert_close(cap.eps_t, 0.003_688_3, 1e-4, "εt");
    assert_close(cap.phi, 0.782_357_1, 1e-6, "φ");
    assert_close(cap.mn, 642_476.47, 1e-6, "Mn");
    assert_close(cap.phi_mn, 502_646.06, 1e-6, "φMn");
    // The design routine never accepts that state: it would add compression
    // steel instead (Mu = 502.6 > φMn,tc = 0.9·552.279 = 497.05 kN·m).
    let fd = design_flexure(0.3, 0.54, 0.06, cap.phi_mn, &mat(), true, 0.04);
    assert!(fd.doubly);
    assert_close(
        fd.eps_t.unwrap(),
        0.0051,
        1e-9,
        "εt at the tension-controlled limit",
    );
}

#[test]
fn minimum_steel_governs_small_moment() {
    // Mu = 50 kN·m: a = 540 − √(291 600 − 2·50e6/6426) = 14.6066 mm
    // As = 7140·14.6066/420 = 248.312 mm² < As,min = 540 mm²
    // 9.6.1.3: the minimum need not exceed 4/3·248.312 = 331.083 mm².
    let m = mat();
    let fd = design_flexure(0.3, 0.54, 0.06, 50.0e3, &m, true, 0.04);
    assert_close(fd.as_strength, 248.3123e-6, 1e-6, "As strength");
    assert!(fd.min_governs);
    assert_close(fd.as_required, 331.0830e-6, 1e-6, "4/3 As");
    let fd = design_flexure(0.3, 0.54, 0.06, 50.0e3, &m, false, 0.04);
    assert_close(fd.as_required, 540.0e-6, 1e-9, "As,min");
}

#[test]
fn doubly_reinforced_beam() {
    // b = 300, d = 540, d' = 65 mm, Mu = 800 kN·m.
    // Tension-controlled limit: c = 0.003/(0.003 + 0.0021 + 0.003)·540 = 200 mm, a = 170 mm
    // Mn,tc = 0.85·28·300·170·(540 − 85) = 552.279 kN·m; φMn,tc = 497.05 < 800 → doubly
    // ΔMn = 800/0.9 − 552.279 = 336.610 kN·m
    // ε's = 0.003·(200 − 65)/200 = 0.002025 → f's = 405 MPa (not yielded)
    // A's = 336.610e6/((405 − 23.8)·(540 − 65)) = 1859.004 mm²
    // As = (0.85·28·300·170 + 1859.004·381.2)/420 = 4577.268 mm²
    let m = mat();
    let fd = design_flexure(0.3, 0.54, 0.065, 800.0e3, &m, true, 0.04);
    assert!(fd.doubly && fd.failure.is_none(), "{fd:?}");
    assert_close(fd.fs_compression, 405.0e6, 1e-9, "f's");
    assert_close(fd.as_compression, 1859.004e-6, 1e-6, "A's");
    assert_close(fd.as_required, 4577.268e-6, 1e-6, "As");
    assert_eq!(fd.phi, 0.9);
    // Cross-check by strain compatibility: c = 200 mm and φMn = 800 kN·m.
    let cap = rect_flexural_strength(0.3, 0.6, 0.54, fd.as_required, 0.065, fd.as_compression, &m);
    assert_close(cap.c, 0.2, 1e-6, "c");
    assert_close(cap.phi_mn, 800.0e3, 1e-6, "φMn");
    // A section far too small fails on the steel-ratio limit.
    let fd = design_flexure(0.3, 0.54, 0.065, 2000.0e3, &m, true, 0.04);
    assert!(fd.failure.is_some());
}

#[test]
fn shear_reinforcement() {
    // bw = 300, d = 540 mm, Vu = 300 kN, Nu = 0.
    // Vc = 0.17·√28·300·540 = 0.17·5.29150·162 000 = 145 727.98 N (Table 22.5.5.1 (a))
    // Vs = 300 000/0.75 − 145 727.98 = 254 272.02 N
    // Av/s = 254 272.02/(420·540) = 1.121129 mm²/mm
    // Av,min/s = max(0.062·√28, 0.35)·300/420 = max(0.32807, 0.35)·0.714286 = 0.25 mm²/mm
    // Vs ≤ 0.33·√28·300·540 = 282 884 N → s_max = min(d/2, 600) = 270 mm
    let m = mat();
    let ag = 0.3 * 0.6;
    let sd = design_shear(300.0e3, 0.0, ag, 0.3, 0.54, &m);
    assert_close(sd.vc, 145_727.98, 1e-7, "Vc");
    assert_close(sd.vs, 254_272.02, 1e-7, "Vs");
    assert_close(sd.av_s_required, 1.121_128_8e-3, 1e-6, "Av/s");
    assert_close(sd.av_s_min, 0.25e-3, 1e-9, "Av,min/s");
    assert_close(sd.s_max, 0.27, 1e-12, "s max");
    assert!(sd.min_required && sd.failure.is_none());

    // Below φ·0.083·√f'c·bw·d = 0.75·0.083·5.2915·162 000 = 53 362 N no stirrups are needed.
    let sd = design_shear(40.0e3, 0.0, ag, 0.3, 0.54, &m);
    assert!(!sd.min_required);
    assert_eq!(sd.av_s_required, 0.0);
    // Vu = 80 kN: Vs = 106 667 − 145 728 < 0 → the minimum governs.
    let sd = design_shear(80.0e3, 0.0, ag, 0.3, 0.54, &m);
    assert_close(sd.av_s_required, 0.25e-3, 1e-9, "minimum Av/s");

    // Axial compression Nu = 500 kN: Nu/(6Ag) = 500e3/(6·180 000) = 0.46296 MPa
    // Vc = (0.89956 + 0.46296)·162 000 = 220 727.98 N
    let sd = design_shear(300.0e3, 500.0e3, ag, 0.3, 0.54, &m);
    assert_close(sd.vc, 220_727.98, 1e-7, "Vc with axial compression");

    // Section limit 22.5.1.2: φ(Vc + 0.66√f'c·bw·d) = 0.75·(145 728 + 565 768) = 533 622 N.
    let sd = design_shear(600.0e3, 0.0, ag, 0.3, 0.54, &m);
    assert_close(sd.phi_vn_max, 533_621.6, 1e-6, "φVn,max");
    assert!(sd.failure.is_some());
}

#[test]
fn torsion_threshold_and_design() {
    // 300 × 600 mm: Acp = 180 000 mm², pcp = 1800 mm
    // Tth = 0.083·√28·180 000²/1800 = 7.90550 kN·m, φTth = 5.92913 kN·m (22.7.4.1)
    let m = mat();
    let tth = torsion_threshold(0.18, 1.8, 0.0, 0.18, &m);
    assert_close(tth, 7_905.505, 1e-6, "Tth");
    let sd = design_shear(100.0e3, 0.0, 0.18, 0.3, 0.54, &m);
    let small = design_torsion_rect(5.0e3, 0.3, 0.6, 0.21, 0.51, 0.0, &sd, &m);
    assert!(!small.required);
    // Tu = 20 kN·m; stirrup centreline 210 × 510 mm: Aoh = 107 100 mm², ph = 1440 mm,
    // Ao = 0.85·Aoh = 91 035 mm²
    // At/s = 20e6/(0.75·2·91 035·420) = 0.348723 mm²/mm
    // Al = 0.348723·1440 = 502.16 mm² (≥ Al,min = 0.42·√28·180 000/420 − 0.348723·1440 = 450.31)
    // 22.7.7.1: √((1e5/162 000)² + (20e6·1440/(1.7·107 100²))²) = 1.6008 ≤ 0.75·(0.89956 + 3.49239) = 3.2940 MPa
    let td = design_torsion_rect(20.0e3, 0.3, 0.6, 0.21, 0.51, 0.0, &sd, &m);
    assert!(td.required && td.failure.is_none());
    assert_close(td.phi_tth, 5_929.129, 1e-6, "φTth");
    assert_close(td.at_s, 0.348_723_4e-3, 1e-6, "At/s");
    assert_close(td.al, 502.1616e-6, 1e-6, "Al");
}

/// 400 × 400 mm tied column, bar centres 60 mm from the faces, 3 bars per
/// face (8 × Ø25, Ab = 490.874 mm², Ast = 3926.99 mm², ρ = 2.454 %).
fn square_column() -> ColumnSection {
    let ab = PI * 0.025f64.powi(2) / 4.0;
    ColumnSection::rectangular(0.4, 0.4, 0.06, 3, 3, ab, mat(), Confinement::Tied)
}

#[test]
fn rectangular_column_interaction_points() {
    let col = square_column();
    assert_eq!(col.bars.len(), 8);
    // Po = 0.85·28·(160 000 − 3926.99) + 420·3926.99 = 5 363 873.8 N
    // φPn,max = 0.65·0.80·Po = 2 789 214.4 N; φPnt = 0.9·420·3926.99 = 1 484 402.5 N
    assert_close(col.po(), 5_363_873.76, 1e-9, "Po");
    assert_close(col.phi_pn_max(), 2_789_214.356, 1e-9, "φPn,max");
    assert_close(col.phi_pnt(), 1_484_402.53, 1e-9, "φPnt");
    let pure = col.point(0.0, f64::INFINITY);
    assert_close(pure.pn, 5_363_873.76, 1e-9, "pure compression point");

    // Balanced point, bending about local 3 (compression on the +2 face, θ = 0):
    // d = 340 mm, cb = 0.003/(0.003 + 0.0021)·340 = 200 mm, a = 170 mm
    // Cc = 0.85·28·170·400 = 1 618 400 N, lever 200 − 85 = 115 mm
    // top layer (y = +140, 3 bars): ε = 0.003·140/200 = 0.0021 → 420 − 23.8 (in block)
    // middle (y = 0, 2 bars): ε = 0; bottom (y = −140, 3 bars): ε = −0.0021 → −420
    // Pn = 1 618 400 + 1472.62·396.2 − 1472.62·420 = 1 583 351.6 N
    // Mn = 1 618 400·115 + 1472.62·(396.2 + 420)·140 = 354.3895 kN·m, εt = εty → φ = 0.65
    let bal = col.point(0.0, 0.2);
    assert_close(bal.pn, 1_583_351.607, 1e-8, "Pb");
    assert_close(bal.mn3, 354_389.52, 1e-8, "Mb");
    assert!(bal.mn2.abs() < 1e-6);
    assert_close(bal.eps_t, 0.0021, 1e-9, "εt balanced");
    assert_close(bal.phi, 0.65, 1e-9, "φ balanced");
    // Same point about local 2 (θ = 90°: compression on +3): M2 = −Σ F·z.
    let bal2 = col.point(PI / 2.0, 0.2);
    assert_close(bal2.pn, 1_583_351.607, 1e-8, "Pb (axis 2)");
    assert_close(-bal2.mn2, 354_389.52, 1e-8, "Mb (axis 2)");

    // Pure bending: equilibrium at c = 92.986 mm (a = 79.038 mm):
    // Cc = 0.85·28·79.038·400 = 752 443 N; top ε = 0.0010642 → 212.85 − 23.8 MPa
    // middle and bottom yield in tension: 1472.62·189.05 + 752 443 = 5·490.874·420 ✓
    // Mn = Σ F·y = 246.3178 kN·m, εt = 0.007969 → φ = 0.9, φMn = 221.686 kN·m
    let c0 = col.depth_for_axial(0.0, 0.0).unwrap();
    assert_close(c0, 0.092_986_05, 1e-6, "c at P = 0");
    let pb = col.point(0.0, c0);
    assert_close(pb.mn3, 246_317.79, 1e-6, "Mn at P = 0");
    assert_close(pb.phi, 0.9, 1e-12, "φ at P = 0");
}

#[test]
fn radial_ratio_on_the_rectangular_column() {
    let col = square_column();
    let surface = col.surface();
    // Half of the factored balanced point: ratio 0.5 exactly (φ = 0.65).
    let (pb, mb) = (0.65 * 1_583_351.607, 0.65 * 354_389.52);
    let r = surface.ratio(0.5 * pb, 0.0, 0.5 * mb);
    assert_close(r.ratio, 0.5, 1e-6, "balanced ray");
    assert!(!r.axial_limit);
    assert_close(r.capacity[2], mb, 1e-6, "capacity on the ray");
    // Pure bending: 150 kN·m / 221.686 kN·m.
    let r = surface.ratio(0.0, 0.0, -150.0e3);
    assert_close(r.ratio, 150.0e3 / 221_686.01, 1e-6, "pure bending ray");
    // High axial load with a small moment: the φPn,max cut-off governs.
    let r = surface.ratio(2_500.0e3, 0.0, 10.0e3);
    assert!(r.axial_limit);
    assert_close(r.ratio, 2_500.0e3 / 2_789_214.356, 1e-9, "Pu/φPn,max");
    // Off-grid demand (800 kN, 150 kN·m): independent search along the θ = 0
    // meridian for the factored point with the same M/P as the demand.
    let (pu, mu) = (800.0e3, 150.0e3);
    let (mut lo, mut hi) = (1e-4, 2.0);
    for _ in 0..200 {
        let c = 0.5 * (lo + hi);
        let f = col.point(0.0, c).factored();
        // Larger c → more axial, smaller e = M/P.
        if f[2] / f[0] > mu / pu {
            lo = c;
        } else {
            hi = c;
        }
    }
    let f = col.point(0.0, 0.5 * (lo + hi)).factored();
    let expected = pu.hypot(mu) / f[0].hypot(f[2]);
    let r = surface.ratio(pu, 0.0, mu);
    assert_close(r.ratio, expected, 1e-7, "off-grid uniaxial ray");
    assert!(r.ratio > 0.3 && r.ratio < 1.0);
    // Pure tension: 1000 kN / φPnt.
    let r = surface.ratio(-1_000.0e3, 0.0, 0.0);
    assert_close(r.ratio, 1_000.0e3 / 1_484_402.53, 1e-9, "tension");
}

#[test]
fn biaxial_ratio_is_invariant_under_a_quarter_turn() {
    // The square column with 3 bars per face is symmetric under 90° rotation
    // and under reflection about both axes; the ratio of a demand and of its
    // rotated or reflected images must agree.
    let surface = square_column().surface();
    let p = 1_500.0e3;
    let a = surface.ratio(p, 0.0, 200.0e3).ratio;
    let b = surface.ratio(p, 200.0e3, 0.0).ratio;
    let c = surface.ratio(p, -200.0e3, 0.0).ratio;
    assert_close(b, a, 1e-7, "M3 → M2");
    assert_close(c, a, 1e-7, "M3 → −M2");
    let s1 = surface.ratio(p, 120.0e3, 160.0e3).ratio;
    let s2 = surface.ratio(p, 160.0e3, 120.0e3).ratio;
    let s3 = surface.ratio(p, -160.0e3, 120.0e3).ratio;
    let s4 = surface.ratio(p, 120.0e3, -160.0e3).ratio;
    assert_close(s2, s1, 1e-7, "skew rotated");
    assert_close(s3, s1, 1e-7, "skew rotated and reflected");
    assert_close(s4, s1, 1e-7, "skew reflected");
    // Same moment magnitude about the diagonal needs more than about an axis
    // here (the corner bars are shared, the diagonal lever arm is shorter).
    let diag = surface
        .ratio(p, 200.0e3 / 2f64.sqrt(), 200.0e3 / 2f64.sqrt())
        .ratio;
    assert!(diag > a, "diagonal {diag} vs axis {a}");
    // The ratio scales linearly along a ray.
    let twice = surface
        .ratio(2.0 * p * 0.4, 2.0 * 48.0e3, 2.0 * 64.0e3)
        .ratio;
    let once = surface.ratio(p * 0.4, 48.0e3, 64.0e3).ratio;
    assert_close(twice, 2.0 * once, 1e-7, "linear along the ray");
}

#[test]
fn circular_column_point() {
    // D = 500 mm, 8 × Ø25 on a 190 mm radius, tied, θ = 0 (bar on +2), c = 250 mm.
    // a = 212.5 mm → chord at u0 = 37.5 mm: α = acos(37.5/250) = 1.420228 rad
    // segment area = 250²·(α − sin α cos α) = 79 495.32 mm², centroid 126.6375 mm
    // Cc = 0.85·28·79 495.32 = 1 891 988.7 N
    // bars (ε = 0.003·y/250): y = 190 → 0.00228 → 420 − 23.8; y = ±134.35 → ±0.0016122
    //   (+322.44 − 23.8 in the block, −322.44); y = 0 → 0; y = −190 → −420
    // Pn = 1 856 940.3 N, Mn = 397.6399 kN·m, εt = 0.00228 → φ = 0.65 + 0.25·0.00018/0.003 = 0.665
    let ab = PI * 0.025f64.powi(2) / 4.0;
    let col = ColumnSection::circular(0.5, 0.06, 8, ab, mat(), Confinement::Tied);
    let pt = col.point(0.0, 0.25);
    assert_close(pt.pn, 1_856_940.274, 1e-8, "Pn");
    assert_close(pt.mn3, 397_639.904, 1e-8, "Mn");
    assert_close(pt.phi, 0.665, 1e-9, "φ");
    // Po = 0.85·28·(196 349.5 − 3926.99) + 420·3926.99 = 6 228 992.8 N
    assert_close(col.po(), 6_228_992.83, 1e-9, "Po");
    // Rotating by 45° (bar symmetry) gives the same magnitude.
    let rot = col.point(PI / 4.0, 0.25);
    assert_close(rot.pn, pt.pn, 1e-9, "Pn rotated");
    assert_close(rot.mn2.hypot(rot.mn3), pt.mn3, 1e-9, "|Mn| rotated");
    // The radial ratio of half the factored point is 0.5.
    let surface = col.surface();
    let f = pt.factored();
    let r = surface.ratio(0.5 * f[0], 0.0, 0.5 * f[2]);
    assert_close(r.ratio, 0.5, 1e-6, "circular ray");
    // Spiral: φ = 0.75 in compression and 0.85·Po cut-off.
    let sp = ColumnSection::circular(0.5, 0.06, 8, ab, mat(), Confinement::Spiral);
    assert_close(
        sp.phi_pn_max(),
        0.75 * 0.85 * 6_228_992.83,
        1e-9,
        "spiral φPn,max",
    );
}

#[test]
fn nonsway_moment_magnification() {
    // 400 × 400 mm, ℓu = 6 m, k = 1, Ec = 4700√28 = 24 870 MPa, Ig = 400⁴/12 = 2.1333e9 mm⁴
    // EI = 0.4·Ec·Ig/(1 + 0.6) = 1.326403e13 N·mm², Pc = π²·EI/6000² = 3 636 410 N
    // Pu = 1000 kN, end moments 100 and 50 kN·m in single curvature: M1/M2 = −0.5
    // r = 115.47 mm, kℓu/r = 51.96 > 34 + 12·(−0.5) = 28 → slender
    // Cm = 0.6 − 0.4·(−0.5) = 0.8, δ = 0.8/(1 − 1000/(0.75·3636.41)) = 1.263149
    // M2,min = 1000·(0.015 + 0.03·0.4) = 27 kN·m < 100 → Mc = 126.315 kN·m
    let m = mat();
    let input = AxisInput {
        axis: "M3",
        klu: 6.0,
        ig: 0.4f64.powi(4) / 12.0,
        ag: 0.16,
        h: 0.4,
        ec: m.ec,
        beta_dns: 0.6,
    };
    let mg = magnify_nonsway(&input, 1000.0e3, 100.0e3, 50.0e3, false);
    assert_close(mg.m1_m2, -0.5, 1e-12, "M1/M2");
    assert_close(mg.klu_r, 51.961_52, 1e-6, "kℓu/r");
    assert_close(mg.limit, 28.0, 1e-12, "limit");
    assert!(mg.slender);
    assert_close(mg.pc, 3_636_410.02, 1e-6, "Pc");
    assert_close(mg.cm, 0.8, 1e-12, "Cm");
    assert_close(mg.delta.unwrap(), 1.263_148_6, 1e-6, "δns");
    assert_close(mg.mc, 126_314.86, 1e-6, "Mc");
    // Double curvature (−50 at the other end): M1/M2 = +0.5, limit min(40, 40) = 40,
    // Cm = 0.4 → δ = max(0.4/0.63333, 1) = 1 → Mc = M2.
    let mg = magnify_nonsway(&input, 1000.0e3, 100.0e3, -50.0e3, false);
    assert_close(mg.limit, 40.0, 1e-12, "limit double curvature");
    assert_close(mg.delta.unwrap(), 1.0, 1e-12, "δ floor");
    assert_close(mg.mc, 100.0e3, 1e-9, "Mc");
    // A short column (ℓu = 2 m → 17.3 < 28) is not slender.
    let short = AxisInput { klu: 2.0, ..input };
    assert!(!magnify_nonsway(&short, 1000.0e3, 100.0e3, 50.0e3, false).slender);
    // Pu ≥ 0.75·Pc → unstable.
    assert!(
        magnify_nonsway(&input, 2_800.0e3, 100.0e3, 50.0e3, false)
            .delta
            .is_none()
    );
}
