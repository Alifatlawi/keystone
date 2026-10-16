//! EN 1993-1-1 checks against hand calculations on made-up sections.
//!
//! Section properties come from keystone_core's SectionShape (plate model, no
//! fillets), so every expected value below was worked from the plate
//! dimensions with the EN 1993-1-1 expressions. E = 210 GPa, ν = 0.3, so
//! G = E/2.6 = 80.769 GPa. Default NDPs: γM0 = γM1 = 1.0, γM2 = 1.25.

use keystone_core::{Material, SectionShape};
use keystone_design::SteelSection;
use keystone_design::steel::en1993::*;

fn steel(fy_mpa: f64, fu_mpa: f64) -> Material {
    let mut m = Material::steel("S", fy_mpa * 1e6, fu_mpa * 1e6);
    m.e = 210.0e9;
    m
}

fn i_section(d: f64, bf: f64, tf: f64, tw: f64, fy: f64, fu: f64) -> SteelSection {
    let shape = SectionShape::ISection {
        depth: d,
        flange_width: bf,
        flange_thickness: tf,
        web_thickness: tw,
        root_radius: 0.0,
    };
    SteelSection::new(&shape, &steel(fy, fu)).unwrap()
}

fn tube(d: f64, b: f64, t: f64, fy: f64, fu: f64) -> SteelSection {
    let shape = SectionShape::Tube {
        depth: d,
        width: b,
        flange_thickness: t,
        web_thickness: t,
        corner_radius: 0.0,
    };
    SteelSection::new(&shape, &steel(fy, fu)).unwrap()
}

fn pipe(od: f64, t: f64, fy: f64) -> SteelSection {
    let shape = SectionShape::Pipe {
        diameter: od,
        thickness: t,
    };
    SteelSection::new(&shape, &steel(fy, 360.0)).unwrap()
}

/// Beam 450 × 200 × 16 × 9.5 mm, S355 (fu = 490 MPa).
fn beam() -> SteelSection {
    i_section(0.45, 0.2, 0.016, 0.0095, 355.0, 490.0)
}

/// Column 300 × 150 × 10 × 9 mm, S235 (fu = 360 MPa).
fn column() -> SteelSection {
    i_section(0.30, 0.15, 0.010, 0.009, 235.0, 360.0)
}

/// RHS 200 × 100 × 8 mm, S355.
fn rhs() -> SteelSection {
    tube(0.2, 0.1, 0.008, 355.0, 490.0)
}

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= rel * expected.abs(),
        "{what}: got {actual}, expected {expected} (rel. tol {rel})"
    );
}

// ---------------------------------------------------------------------------
// Classification (Table 5.2)
// ---------------------------------------------------------------------------

#[test]
fn outstand_flange_class_boundaries() {
    // S235 → ε = 1. Flange outstand c = (bf − tw)/2 with tw = 6, tf = 10 mm;
    // web c/t = (200 − 20)/6 = 30 ≤ 33 stays class 1 in compression.
    // Uniform compression limits: 9, 10, 14.
    let cases = [
        (0.186, 9.0, SectionClass::Class1),   // c = 90 → 9.0
        (0.1862, 9.01, SectionClass::Class2), // c = 90.1
        (0.206, 10.0, SectionClass::Class2),  // c = 100
        (0.2062, 10.01, SectionClass::Class3),
        (0.286, 14.0, SectionClass::Class3), // c = 140
        (0.2862, 14.01, SectionClass::Class4),
    ];
    for (bf, c_t, class) in cases {
        let s = i_section(0.2, bf, 0.010, 0.006, 235.0, 360.0);
        let c = classify_compression(&s);
        let f = c.part("flange outstand").unwrap();
        assert_close(f.c_t, c_t, 1e-9, "c/t");
        assert_eq!(f.class, class, "bf = {bf}");
        assert_eq!(c.class, class, "section class, bf = {bf}");
    }
    // Pure minor-axis bending: tip in compression, root on the neutral axis
    // (ψ = (tw/2)/(bf/2) = 6/286 = 0.020979) → kσ = 0.57 − 0.21ψ + 0.07ψ² = 0.565625
    // class 3 limit 21·√0.565625 = 15.794: c/t = 14.01 is class 3 in z bending.
    let s = i_section(0.2, 0.2862, 0.010, 0.006, 235.0, 360.0);
    let c = classify_bending_z(&s);
    let f = c.part("flange outstand").unwrap();
    assert_close(f.limits[2], 15.7937, 1e-4, "21ε√kσ");
    assert_eq!(c.class, SectionClass::Class3);
}

#[test]
fn web_class_boundaries_in_bending_and_compression() {
    // S235, flanges 150 × 12 (c/t = (150 − 5)/2/12 = 6.04, class 1), tw = 5 mm.
    // Pure y bending: α = 0.5, ψ = −1 → limits 72, 83, 124.
    let cases = [
        (0.360, SectionClass::Class1),  // hw/tw = 72
        (0.3605, SectionClass::Class2), // 72.1
        (0.415, SectionClass::Class2),  // 83
        (0.4155, SectionClass::Class3), // 83.1
        (0.620, SectionClass::Class3),  // 124
        (0.6205, SectionClass::Class4), // 124.1
    ];
    for (hw, class) in cases {
        let s = i_section(hw + 0.024, 0.15, 0.012, 0.005, 235.0, 360.0);
        let c = classify_bending_y(&s);
        let w = c.part("web").unwrap();
        assert_close(w.alpha, 0.5, 1e-12, "α");
        assert_close(w.psi, -1.0, 1e-12, "ψ");
        assert_eq!(w.class, class, "hw = {hw}");
    }
    // The 72ε web is class 4 in uniform compression (72 > 42).
    let s = i_section(0.384, 0.15, 0.012, 0.005, 235.0, 360.0);
    assert_eq!(classify_compression(&s).class, SectionClass::Class4);
    // S355: ε = √(235/355) = 0.813617, so the limits scale: 72ε = 58.580.
    let s = i_section(0.384, 0.15, 0.012, 0.005, 355.0, 490.0);
    let w = classify_bending_y(&s).part("web").cloned().unwrap();
    assert_close(w.limits[0], 58.5804, 1e-5, "72ε");
    assert_eq!(w.class, SectionClass::Class3); // 72 ≤ 124ε = 100.89
}

#[test]
fn web_class_under_axial_force_and_bending() {
    // I 384 × 150 × 12 × 5 (S235, web c/t = 360/5 = 72) with NEd = 100 kN and
    // My,Ed = 100 kN·m.
    // Plastic α (proportional loading): Wpl,y = 0.15·0.012·0.372 + 0.005·0.36²/4
    //   = 6.696e-4 + 1.62e-4 = 8.316e-4 m³; X = Wpl/tw = 0.16632 m², r = N/M = 1 /m
    //   e = r·X/(1 + √(1 + r²X)) = 0.16632/(1 + 1.079963) = 0.079963 m
    //   α = 0.5 + e/c = 0.5 + 0.079963/0.36 = 0.722119
    //   class 1: 396/(13α − 1) = 396/8.387551 = 47.213; class 2: 456/8.387551 = 54.366
    // Elastic ψ: A = 5.4e-3 m², Iy = 1.440288e-4 m⁴
    //   σ1 = 100e3/5.4e-3 + 100e3·0.18/1.440288e-4 = 18.519 + 124.975 = 143.494 MPa
    //   σ2 = 18.519 − 124.975 = −106.456 MPa → ψ = −0.741891
    //   class 3: 42/(0.67 + 0.33ψ) = 42/0.425176 = 98.783 → 72 is class 3.
    let s = i_section(0.384, 0.15, 0.012, 0.005, 235.0, 360.0);
    let c = classify(&s, 100.0e3, 100.0e3, 0.0);
    let w = c.part("web").unwrap();
    assert_close(w.alpha, 0.722_119, 1e-5, "α");
    assert_close(w.limits[0], 47.2128, 1e-5, "class 1 limit");
    assert_close(w.limits[1], 54.3663, 1e-5, "class 2 limit");
    assert_close(w.psi, -0.741_891, 1e-5, "ψ");
    assert_close(w.limits[2], 98.7826, 1e-5, "class 3 limit");
    assert_eq!(c.class, SectionClass::Class3);
}

#[test]
fn rhs_and_chs_class_boundaries() {
    // RHS walls are internal parts, c = b − 3t (S235, t = 5 mm, depth 100 so
    // the side walls have c/t = 85/5 = 17). Compression limits 33, 38, 42.
    for (b, class) in [
        (0.180, SectionClass::Class1), // c/t = 165/5 = 33
        (0.205, SectionClass::Class2), // 38
        (0.225, SectionClass::Class3), // 42
        (0.2251, SectionClass::Class4),
    ] {
        let s = tube(0.1, b, 0.005, 235.0, 360.0);
        assert_eq!(classify_compression(&s).class, class, "b = {b}");
    }
    // Under My the top wall is uniformly compressed: the same limits apply.
    let s = tube(0.1, 0.225, 0.005, 235.0, 360.0);
    assert_eq!(classify_bending_y(&s).class, SectionClass::Class3);
    // CHS d/t limits 50ε², 70ε², 90ε² (t = 4 mm, S235).
    for (od, class) in [
        (0.200, SectionClass::Class1), // 50
        (0.280, SectionClass::Class2), // 70
        (0.360, SectionClass::Class3), // 90
        (0.364, SectionClass::Class4), // 91
    ] {
        assert_eq!(classify_compression(&pipe(od, 0.004, 235.0)).class, class);
    }
    // S355: ε² = 0.661972 → 50ε² = 33.10, 70ε² = 46.34; d/t = 40 → class 2.
    assert_eq!(
        classify_bending_y(&pipe(0.16, 0.004, 355.0)).class,
        SectionClass::Class2
    );
}

// ---------------------------------------------------------------------------
// Cross-section resistance (6.2)
// ---------------------------------------------------------------------------

#[test]
fn beam_plastic_and_class4_resistances() {
    let s = beam();
    let p = Ec3Params::default();
    // A = 2·0.2·0.016 + 0.418·0.0095 = 0.0064 + 0.003971 = 0.010371 m²
    // Wpl,y = 0.2·0.016·0.434 + 0.0095·0.418²/4 = 1.3888e-3 + 4.14970e-4 = 1.803770e-3 m³
    // Wpl,z = 2·0.016·0.2²/4 + 0.418·0.0095²/4 = 3.2e-4 + 9.431e-6 = 3.294311e-4 m³
    // ε = 0.813617: flange c/t = 95.25/16 = 5.95 ≤ 9ε = 7.32 and web 44 ≤ 72ε = 58.58 → class 1.
    let by = classify_bending_y(&s);
    assert_eq!(by.class, SectionClass::Class1);
    let r = section_resistance(&s, &p, by.class, None).unwrap();
    // Npl,Rd = 0.010371·355e6 = 3 681 705 N (6.6)
    assert_close(r.npl_rd, 3_681_705.0, 1e-6, "Npl,Rd");
    // Nu,Rd = 0.9·0.010371·490e6/1.25 = 3 658 889 N (6.7) → governs Nt,Rd.
    assert_close(r.nu_rd, 3_658_888.8, 1e-6, "Nu,Rd");
    assert_close(r.nt_rd, 3_658_888.8, 1e-6, "Nt,Rd");
    // Mpl,y,Rd = 1.803770e-3·355e6 = 640 338 N·m; Mpl,z,Rd = 3.294311e-4·355e6 = 116 948 N·m
    assert_close(r.mc_y_rd, 640_338.2, 1e-6, "Mpl,y,Rd");
    assert_close(r.mc_z_rd, 116_948.0, 1e-6, "Mpl,z,Rd");

    // Uniform compression: web c/t = 44 > 42ε = 34.17 → class 4.
    // EN 1993-1-5: kσ = 4, λ̄p = 44/(28.4·0.813617·2) = 0.952104 > 0.673
    //   ρ = (0.952104 − 0.22)/0.952104² = 0.807614
    //   flanges: λ̄p = 5.953/(28.4·0.813617·√0.43) = 0.3929 ≤ 0.748 → ρ = 1
    //   Aeff = 0.010371 − (1 − 0.807614)·0.418·0.0095 = 9.607035e-3 m²
    //   Nc,Rd = 9.607035e-3·355e6 = 3 410 498 N (6.11)
    let cc = classify_compression(&s);
    assert_eq!(cc.class, SectionClass::Class4);
    let eff = effective_properties(&s).unwrap();
    assert_close(eff.aeff, 9.607_035e-3, 1e-6, "Aeff");
    let r4 = section_resistance(&s, &p, SectionClass::Class4, Some(&eff)).unwrap();
    assert_close(r4.nc_rd, 3_410_497.6, 1e-6, "Nc,Rd class 4");
    // In bending the web is not slender, so Weff,y equals Wel,y.
    assert_close(eff.weff_y, s.props.s33, 1e-9, "Weff,y");
}

#[test]
fn shear_and_bending_shear_interaction() {
    let s = beam();
    let p = Ec3Params::default();
    let r = section_resistance(&s, &p, SectionClass::Class1, None).unwrap();
    // Rolled I, load parallel to web: Av = A − 2btf + tw·tf = 0.010371 − 0.0064 + 0.000152
    //   = 4.123e-3 m² ≥ η·hw·tw = 3.971e-3 (η = 1)
    // Vpl,Rd = 4.123e-3·355e6/√3 = 845 047 N (6.18)
    assert_close(r.av_2, 4.123e-3, 1e-9, "Av");
    assert_close(r.vpl_2_rd, 845_047.4, 1e-6, "Vpl,Rd");
    // VEd = 0.5·Vpl,Rd: no reduction (6.2.8(2)).
    let c = section_check(&s, &p, &r, 0.0, 0.5 * r.vpl_2_rd, 0.0, 500.0e3, 0.0);
    assert_eq!(c.rho_2, 0.0);
    assert_close(c.mv_y_rd, 640_338.2, 1e-6, "My,V,Rd at 0.5Vpl");
    // VEd = 0.75·Vpl,Rd: ρ = (2·0.75 − 1)² = 0.25 (6.2.8(3))
    // My,V,Rd = (Wpl,y − ρ·Aw²/(4tw))·fy, Aw²/(4tw) = tw·hw²/4 = 0.0095·0.418²/4 = 4.14970e-4
    //   = (1.803770e-3 − 0.25·4.14970e-4)·355e6 = 1.700027e-3·355e6 = 603 510 N·m
    let c = section_check(&s, &p, &r, 0.0, 0.75 * r.vpl_2_rd, 0.0, 500.0e3, 0.0);
    assert_close(c.rho_2, 0.25, 1e-12, "ρ");
    assert_close(c.mv_y_rd, 603_509.6, 1e-6, "My,V,Rd");
    // Ratio 500 000/603 510 = 0.828487; shear ratio 0.75.
    assert_close(c.ratio, 0.828_487, 1e-5, "ratio");
    assert!(c.clause.contains("6.2.8"), "{}", c.clause);
    assert_close(c.shear_2, 0.75, 1e-12, "V/Vpl");
}

#[test]
fn reduced_plastic_moments_under_axial_force() {
    let s = column();
    let p = Ec3Params::default();
    // Column 300 × 150 × 10 × 9 S235: web c/t = 280/9 = 31.1 ≤ 33 and flange
    // 70.5/10 = 7.05 ≤ 9, so class 1 for any combination.
    // A = 2·0.15·0.010 + 0.28·0.009 = 5.52e-3 m², Npl,Rd = 5.52e-3·235e6 = 1 297 200 N
    // Wpl,y = 0.15·0.01·0.29 + 0.009·0.28²/4 = 6.114e-4 → Mpl,y,Rd = 143 679 N·m
    // Wpl,z = 2·0.01·0.15²/4 + 0.28·0.009²/4 = 1.1817e-4 → Mpl,z,Rd = 27 769.95 N·m
    // a = (A − 2btf)/A = 2.52e-3/5.52e-3 = 0.456522
    let r = section_resistance(&s, &p, SectionClass::Class1, None).unwrap();
    assert_close(r.npl_rd, 1_297_200.0, 1e-9, "Npl,Rd");
    let at = |n: f64| {
        assert_eq!(classify(&s, n, 50.0e3, 5.0e3).class, SectionClass::Class1);
        section_check(&s, &p, &r, n, 0.0, 0.0, 50.0e3, 5.0e3)
    };
    // NEd = 0.2·Npl = 259 440 N ≤ 0.25Npl = 324 300 and ≤ 0.5·hw·tw·fy = 296 100 → no
    // y-y reduction (6.2.9.1(4)); ≤ hw·tw·fy = 592 200 → none about z-z either.
    let c = at(0.2 * 1_297_200.0);
    assert_close(c.mn_y_rd, 143_679.0, 1e-9, "MN,y (no reduction)");
    assert_close(c.mn_z_rd, 27_769.95, 1e-9, "MN,z (no reduction)");
    // n = 0.3: MN,y = 143 679·(1 − 0.3)/(1 − 0.5·0.456522) = 143 679·0.7/0.771739 = 130 323 N·m
    //   n ≤ a → MN,z = Mpl,z.
    // (6.41) with α = 2, β = 5n = 1.5: (50/130.323)² + (5/27.770)^1.5 = 0.147197 + 0.076400 = 0.223597;
    //   reported as max(0.383662, 0.180051, 0.223597) = 0.383662.
    let c = at(0.3 * 1_297_200.0);
    assert_close(c.mn_y_rd, 130_322.9, 1e-6, "MN,y n = 0.3");
    assert_close(c.mn_z_rd, 27_769.95, 1e-9, "MN,z n = 0.3");
    assert_close(c.bending, 50.0e3 / 130_322.92, 1e-6, "6.41 value");
    // n = 0.6: MN,y = 143 679·0.4/0.771739 = 74 470.2 N·m
    //   MN,z = 27 769.95·[1 − ((0.6 − 0.456522)/(1 − 0.456522))²] = 27 769.95·0.930305 = 25 834.5 N·m
    // (6.41), β = 3: (50/74.4702)² + (5/25.8345)³ = 0.450790 + 0.007250 = 0.458040 (< 0.671409 = My/MN,y)
    let c = at(0.6 * 1_297_200.0);
    assert_close(c.mn_y_rd, 74_470.24, 1e-6, "MN,y n = 0.6");
    assert_close(c.mn_z_rd, 25_834.50, 1e-6, "MN,z n = 0.6");
    assert_close(
        c.bending,
        50.0e3 / 74_470.24,
        1e-6,
        "governing ratio n = 0.6",
    );

    // RHS 200 × 100 × 8 S355 at n = 0.4 (6.2.9.1(5)):
    // A = 2·0.1·0.008 + 2·0.184·0.008 = 4.544e-3 m²
    // Wpl,y = 0.1·0.2²/4 − 0.084·0.184²/4 = 2.89024e-4; Wpl,z = 0.2·0.1²/4 − 0.184·0.084²/4 = 1.75424e-4
    // aw = (A − 2bt)/A = 2.944/4.544 = 0.648 → 0.5; af = (A − 2ht)/A = 1.344/4.544 = 0.295775
    // MN,y = 102 603.5·0.6/0.75 = 82 082.8 N·m; MN,z = 62 275.5·0.6/0.852113 = 43 850.2 N·m
    // α = β = 1.66/(1 − 1.13·0.16) = 2.026367
    let t = rhs();
    let rt = section_resistance(&t, &p, SectionClass::Class1, None).unwrap();
    let n = 0.4 * rt.npl_rd;
    assert_eq!(classify(&t, n, 40.0e3, 20.0e3).class, SectionClass::Class1);
    let c = section_check(&t, &p, &rt, n, 0.0, 0.0, 40.0e3, 20.0e3);
    assert_close(c.mn_y_rd, 82_082.82, 1e-6, "RHS MN,y");
    assert_close(c.mn_z_rd, 43_850.20, 1e-6, "RHS MN,z");
    // (40/82.0828)^2.026367 + (20/43.8502)^2.026367 = 0.233015 + 0.203764 = 0.436779
    let e = 2.026_367_187_5_f64;
    let lhs = (40.0e3 / 82_082.82f64).powf(e) + (20.0e3 / 43_850.20f64).powf(e);
    assert_close(lhs, 0.436_779, 1e-5, "hand LHS");
    assert_close(
        c.bending,
        40.0e3 / 82_082.82,
        1e-6,
        "RHS reported ratio (max term)",
    );
}

// ---------------------------------------------------------------------------
// Member buckling (6.3)
// ---------------------------------------------------------------------------

#[test]
fn flexural_buckling_on_curves_a_and_b() {
    let s = column();
    let p = Ec3Params::default();
    // h/b = 300/150 = 2.0 > 1.2, tf = 10 ≤ 40 mm, S235 → curve a (y-y), b (z-z).
    let (cy, cz) = flexural_curves(&s, p.hollow_process);
    assert_eq!((cy, cz), (BucklingCurve::A, BucklingCurve::B));
    // Iy = 7.9564e-5, Iz = 5.64201e-6 m⁴, A·fy = 1 297 200 N.
    // It = (2·0.15·0.01³ + 0.29·0.009³)/3 = 1.7047e-7 m⁴, Iw = Iz·0.29²/4 = 1.186233e-7 m⁶
    //
    // L = 3 m:
    //   Ncr,y = π²·210e9·7.9564e-5/9 = 18 322 855 N → λ̄y = √(1 297 200/18 322 855) = 0.266077
    //     Φ = 0.5[1 + 0.21·0.066077 + 0.070797] = 0.542336, χy = 1/(Φ + √(Φ² − λ̄²)) = 0.985303
    //   Ncr,z = π²·210e9·5.64201e-6/9 = 1 299 303 N → λ̄z = 0.999190
    //     Φ = 0.5[1 + 0.34·0.799190 + 0.998381] = 1.135053, χz = 0.597537
    //   Ncr,T = (G·It + π²E·Iw/L²)/i0², i0² = (Iy + Iz)/A = 1.543573e-2 m²
    //     = (13 768.8 + 27 316.4)/1.543573e-2 = 2 661 759 N → λ̄T = 0.698102, χT (curve b) = 0.784781
    //   Nb,Rd = 0.597537·1 297 200 = 775 125 N (z-z governs)
    let b = flexural_buckling(&s, &p, 3.0, 3.0, 3.0, s.area());
    assert_close(b.lambda_y, 0.266_077, 1e-5, "λ̄y L=3");
    assert_close(b.chi_y, 0.985_303, 1e-5, "χy L=3");
    assert_close(b.lambda_z, 0.999_190, 1e-5, "λ̄z L=3");
    assert_close(b.chi_z, 0.597_537, 1e-5, "χz L=3");
    assert_close(b.ncr_t.unwrap(), 2_661_759.0, 1e-5, "Ncr,T L=3");
    assert_close(b.chi_t.unwrap(), 0.784_781, 1e-5, "χT L=3");
    assert_close(b.nb_rd, 775_125.1, 1e-5, "Nb,Rd L=3");
    assert_eq!(b.mode, "6.3.1 flexural buckling z-z");
    // L = 6 m:
    //   λ̄y = 0.532153: Φ = 0.5[1 + 0.21·0.332153 + 0.283187] = 0.676470 → χy = 0.913984
    //   λ̄z = 1.998381: Φ = 0.5[1 + 0.34·1.798381 + 3.993527] = 2.802488 → χz = 0.209763
    //   Nb,Rd = 0.209763·1 297 200 = 272 105 N
    let b = flexural_buckling(&s, &p, 6.0, 6.0, 6.0, s.area());
    assert_close(b.lambda_y, 0.532_153, 1e-5, "λ̄y L=6");
    assert_close(b.chi_y, 0.913_984, 1e-5, "χy L=6");
    assert_close(b.lambda_z, 1.998_381, 1e-5, "λ̄z L=6");
    assert_close(b.chi_z, 0.209_763, 1e-5, "χz L=6");
    assert_close(b.nb_rd, 272_104.8, 1e-5, "Nb,Rd L=6");
    // Hollow sections: hot-finished → a, cold-formed (default) → c.
    let t = rhs();
    assert_eq!(flexural_curves(&t, p.hollow_process).0, BucklingCurve::C);
    assert_eq!(
        flexural_curves(&t, HollowSectionProcess::HotFinished).0,
        BucklingCurve::A
    );
}

#[test]
fn lateral_torsional_buckling_both_methods() {
    let s = beam();
    let general = Ec3Params::default();
    let rolled = Ec3Params {
        ltb_method: LtbMethod::RolledSections,
        ..Default::default()
    };
    let wy = s.props.z33; // class 1 → Wpl,y
    // Beam 450 × 200 × 16 × 9.5 S355, L = 6 m between restraints.
    // Iz = 2.13632e-5 m⁴, It = (2·0.2·0.016³ + 0.434·0.0095³)/3 = 6.701669e-7 m⁴,
    // Iw = Iz·0.434²/4 = 1.005972e-6 m⁶.
    // π²E·Iz/L² = 1 229 937 N; Iw/Iz = 0.047089 m²; G·It/(π²E·Iz/L²) = 0.044009 m²
    // Mcr(C1 = 1) = 1 229 937·√0.091098 = 371 226 N·m
    // Wpl,y·fy = 640 338 N·m.
    let xs: Vec<f64> = (0..=12).map(|k| 0.5 * k as f64).collect();
    let uniform: Vec<f64> = xs.iter().map(|_| 300.0e3).collect();
    let linear: Vec<f64> = xs.iter().map(|x| 300.0e3 * (1.0 - x / 6.0)).collect();

    // Uniform moment: C1 = 1, kc = 1.
    let d = MomentDiagram::of(&xs, &uniform, 0.0, 6.0);
    assert_close(d.c1(), 1.0, 1e-12, "C1 uniform");
    // λ̄LT = √(640 338/371 226) = 1.313365.
    // General case, h/b = 2.25 > 2 → curve b (αLT = 0.34):
    //   Φ = 0.5[1 + 0.34·1.113365 + 1.724928] = 1.551736; χLT = 1/(Φ + √(Φ² − λ̄²)) = 0.420495
    //   Mb,Rd = 0.420495·640 338 = 269 259 N·m
    let g = lateral_torsional(&s, &general, wy, 6.0, d.c1(), d.kc());
    assert_close(g.mcr, 371_226.0, 1e-5, "Mcr");
    assert_close(g.lambda_lt, 1.313_365, 1e-5, "λ̄LT");
    assert_eq!(g.curve, BucklingCurve::B);
    assert_close(g.chi_lt, 0.420_495, 1e-5, "χLT general");
    assert_close(g.mb_rd, 269_259.1, 1e-5, "Mb,Rd general");
    // Rolled sections, h/b > 2 → curve c (0.49), λ̄LT,0 = 0.4, β = 0.75:
    //   Φ = 0.5[1 + 0.49·0.913365 + 0.75·1.724928] = 1.370623
    //   χLT = 1/(Φ + √(Φ² − 0.75λ̄²)) = 0.468293 (≤ 1/λ̄² = 0.5797); f = 1 for kc = 1
    //   Mb,Rd = 0.468293·640 338 = 299 866 N·m
    let r = lateral_torsional(&s, &rolled, wy, 6.0, d.c1(), d.kc());
    assert_eq!(r.curve, BucklingCurve::C);
    assert_close(r.chi_lt, 0.468_293, 1e-5, "χLT rolled");
    assert_close(r.f, 1.0, 1e-12, "f uniform");
    assert_close(r.mb_rd, 299_865.7, 1e-5, "Mb,Rd rolled");

    // Linear diagram M → 0 (ψ = 0):
    //   C1 = 1.77 (NCCI SN003b-EN-EU Table 3.1, k = 1)
    //   kc = 1/(1.33 − 0.33·0) = 0.751880 (Table 6.6)
    let d = MomentDiagram::of(&xs, &linear, 0.0, 6.0);
    assert_close(d.c1(), 1.77, 1e-12, "C1 ψ = 0");
    assert_close(d.kc(), 0.751_880, 1e-6, "kc ψ = 0");
    // Mcr = 1.77·371 226 = 657 070 N·m; λ̄LT = √(640 338/657 070) = 0.987186
    // General: Φ = 0.5[1 + 0.34·0.787186 + 0.974535] = 1.121089 → χLT = 0.605175
    //   Mb,Rd = 0.605175·640 338 = 387 517 N·m
    let g = lateral_torsional(&s, &general, wy, 6.0, d.c1(), d.kc());
    assert_close(g.mcr, 657_070.0, 1e-5, "Mcr ψ = 0");
    assert_close(g.lambda_lt, 0.987_186, 1e-5, "λ̄LT ψ = 0");
    assert_close(g.chi_lt, 0.605_175, 1e-5, "χLT general ψ = 0");
    assert_close(g.mb_rd, 387_516.7, 1e-5, "Mb,Rd general ψ = 0");
    // Rolled: Φ = 0.5[1 + 0.49·0.587186 + 0.75·0.974535] = 1.009311 → χLT = 0.646919
    //   f = 1 − 0.5(1 − 0.751880)[1 − 2(0.987186 − 0.8)²] = 0.884634
    //   χLT,mod = 0.646919/0.884634 = 0.731285 (≤ 1, ≤ 1/λ̄² = 1.026)
    //   Mb,Rd = 0.731285·640 338 = 468 269 N·m
    let r = lateral_torsional(&s, &rolled, wy, 6.0, d.c1(), d.kc());
    assert_close(r.chi_lt, 0.646_919, 1e-5, "χLT rolled ψ = 0");
    assert_close(r.f, 0.884_634, 1e-5, "f ψ = 0");
    assert_close(r.chi_lt_mod, 0.731_285, 1e-5, "χLT,mod ψ = 0");
    assert_close(r.mb_rd, 468_269.4, 1e-5, "Mb,Rd rolled ψ = 0");
}

#[test]
fn annex_b_interaction_i_section_beam_column() {
    // Column 300 × 150 × 10 × 9 S235, L = 4 m pinned, NEd = 300 kN,
    // My,Ed = 40 kN·m at one end falling linearly to 0 (ψ = 0), Mz,Ed = 5 kN·m uniform.
    let s = column();
    let p = Ec3Params::default();
    let b = flexural_buckling(&s, &p, 4.0, 4.0, 4.0, s.area());
    // λ̄y = 0.354769 (curve a) → χy = 0.964328; λ̄z = 1.332254 (curve b) → χz = 0.411655;
    // λ̄T = 0.829013 → χT = 0.706388 (does not govern).
    assert_close(b.chi_y, 0.964_328, 1e-5, "χy");
    assert_close(b.chi_z, 0.411_655, 1e-5, "χz");
    assert_close(b.chi_t.unwrap(), 0.706_388, 1e-5, "χT");
    // LTB, h/b = 2.0 → general curve a. C1 = 1.77 (ψ = 0, NCCI SN003b Table 3.1):
    //   Mcr = 1.77·(π²E·Iz/16)·√(Iw/Iz + 16·G·It/(π²E·Iz)) = 258 284 N·m
    //   λ̄LT = √(143 679/258 284) = 0.745844 → χLT = 0.825158
    let xs: Vec<f64> = (0..=8).map(|k| 0.5 * k as f64).collect();
    let my: Vec<f64> = xs.iter().map(|x| 40.0e3 * (1.0 - x / 4.0)).collect();
    let mz: Vec<f64> = xs.iter().map(|_| 5.0e3).collect();
    let dy = MomentDiagram::of(&xs, &my, 0.0, 4.0);
    let dz = MomentDiagram::of(&xs, &mz, 0.0, 4.0);
    let lt = lateral_torsional(&s, &p, s.props.z33, 4.0, dy.c1(), dy.kc());
    assert_close(lt.mcr, 258_284.0, 1e-5, "Mcr");
    assert_close(lt.chi_lt, 0.825_158, 1e-5, "χLT");
    // Cmy = CmLT = 0.6 + 0.4·0 = 0.6, Cmz = 1.0 (Table B.3).
    assert_close(dy.cm(), 0.6, 1e-12, "Cmy");
    assert_close(dz.cm(), 1.0, 1e-12, "Cmz");
    // Class 1 (see the reduced-moment test); NRk = 1 297 200 N, My,Rk = 143 679, Mz,Rk = 27 769.95.
    // ny = 300e3/(0.964328·1 297 200) = 0.239822; nz = 300e3/(0.411655·1 297 200) = 0.561799
    // Table B.1: kyy = 0.6·min(1 + (0.354769 − 0.2)·0.239822, 1 + 0.8·0.239822) = 0.6·1.037117 = 0.622270
    //            kzz = 1.0·min(1 + (2·1.332254 − 0.6)·0.561799, 1 + 1.4·0.561799) = 1.786519
    //            kyz = 0.6·kzz = 1.071912
    // Table B.2 (λ̄z ≥ 0.4): kzy = max(1 − 0.1·1.332254·0.561799/0.35, 1 − 0.1·0.561799/0.35)
    //            = max(0.786152, 0.839486) = 0.839486
    // My term = 40e3/(0.825158·143 679) = 0.337388; Mz term = 5e3/27 769.95 = 0.180051
    // (6.61) = 0.239822 + 0.622270·0.337388 + 1.071912·0.180051 = 0.642767
    // (6.62) = 0.561799 + 0.839486·0.337388 + 1.786519·0.180051 = 1.166695
    let bc = annex_b(&AnnexBInput {
        plastic: true,
        susceptible: true,
        hollow: false,
        lambda_y: b.lambda_y,
        lambda_z: b.lambda_z,
        chi_y: b.chi_y,
        chi_z: b.chi_z,
        chi_lt: lt.chi_lt_mod,
        n_ed: 300.0e3,
        my_ed: 40.0e3,
        mz_ed: 5.0e3,
        n_rk: s.area() * s.fy,
        my_rk: s.props.z33 * s.fy,
        mz_rk: s.props.z22 * s.fy,
        gamma_m1: 1.0,
        cmy: dy.cm(),
        cmz: dz.cm(),
        cmlt: dy.cm(),
    });
    assert_eq!(bc.table, "B.2");
    assert_close(bc.kyy, 0.622_270, 1e-5, "kyy");
    assert_close(bc.kzz, 1.786_519, 1e-5, "kzz");
    assert_close(bc.kyz, 1.071_912, 1e-5, "kyz");
    assert_close(bc.kzy, 0.839_486, 1e-5, "kzy");
    assert_close(bc.eq_6_61, 0.642_767, 1e-5, "(6.61)");
    assert_close(bc.eq_6_62, 1.166_695, 1e-5, "(6.62)");
}

#[test]
fn annex_b_interaction_rhs_beam_column() {
    // RHS 200 × 100 × 8 S355, hot-finished (curve a), L = 5 m pinned, NEd = 400 kN,
    // My,Ed = 60 kN·m uniform (Cmy = 1), Mz,Ed = 10 → −5 kN·m (ψ = −0.5 → Cmz = 0.6 − 0.2 = 0.4).
    let s = rhs();
    let p = Ec3Params {
        hollow_process: HollowSectionProcess::HotFinished,
        ..Default::default()
    };
    // Walls: c/t = (100 − 24)/8 = 9.5 and (200 − 24)/8 = 22 ≤ 33ε = 26.85 → class 1.
    assert_eq!(
        classify(&s, 400.0e3, 60.0e3, 10.0e3).class,
        SectionClass::Class1
    );
    // A = 4.544e-3 m², Iy = [0.1·0.2³ − 0.084·0.184³]/12 = 2.306014e-5,
    // Iz = [0.2·0.1³ − 0.184·0.084³]/12 = 7.578539e-6 m⁴; A·fy = 1 613 120 N
    // Ncr,y = π²E·Iy/25 = 1 911 793 N → λ̄y = 0.918571 → χy (a) = 0.721603
    // Ncr,z = π²E·Iz/25 = 628 296 N → λ̄z = 1.602327 → χz (a) = 0.332385
    let b = flexural_buckling(&s, &p, 5.0, 5.0, 5.0, s.area());
    assert!(b.ncr_t.is_none(), "closed section: no torsional buckling");
    assert_close(b.chi_y, 0.721_603, 1e-5, "χy");
    assert_close(b.chi_z, 0.332_385, 1e-5, "χz");
    let xs: Vec<f64> = (0..=10).map(|k| 0.5 * k as f64).collect();
    let mz: Vec<f64> = xs.iter().map(|x| 10.0e3 - 15.0e3 * x / 5.0).collect();
    let cmz = MomentDiagram::of(&xs, &mz, 0.0, 5.0).cm();
    assert_close(cmz, 0.4, 1e-12, "Cmz");
    // ny = 400e3/(0.721603·1 613 120) = 0.343633; nz = 400e3/(0.332385·1 613 120) = 0.746022
    // Table B.1, class 1–2, RHS:
    //   kyy = 1.0·min(1 + 0.718571·0.343633, 1 + 0.8·0.343633) = 1.246925
    //   kzz = 0.4·min(1 + 1.402327·0.746022, 1 + 0.8·0.746022) = 0.4·1.596817 = 0.638727
    //   kyz = 0.6·kzz = 0.383236; kzy = 0.6·kyy = 0.748155
    // Wpl,y·fy = 2.89024e-4·355e6 = 102 603.5 → My term = 0.584775 (χLT = 1, Table B.1)
    // Wpl,z·fy = 1.75424e-4·355e6 = 62 275.5 → Mz term = 0.160577
    // (6.61) = 0.343633 + 1.246925·0.584775 + 0.383236·0.160577 = 1.134343
    // (6.62) = 0.746022 + 0.748155·0.584775 + 0.638727·0.160577 = 1.286089
    let bc = annex_b(&AnnexBInput {
        plastic: true,
        susceptible: false,
        hollow: true,
        lambda_y: b.lambda_y,
        lambda_z: b.lambda_z,
        chi_y: b.chi_y,
        chi_z: b.chi_z,
        chi_lt: 0.5, // ignored for Table B.1
        n_ed: 400.0e3,
        my_ed: 60.0e3,
        mz_ed: 10.0e3,
        n_rk: s.area() * s.fy,
        my_rk: s.props.z33 * s.fy,
        mz_rk: s.props.z22 * s.fy,
        gamma_m1: 1.0,
        cmy: 1.0,
        cmz,
        cmlt: 1.0,
    });
    assert_eq!(bc.table, "B.1");
    assert_close(bc.kyy, 1.246_925, 1e-5, "kyy");
    assert_close(bc.kzz, 0.638_727, 1e-5, "kzz");
    assert_close(bc.kyz, 0.383_236, 1e-5, "kyz");
    assert_close(bc.kzy, 0.748_155, 1e-5, "kzy");
    assert_close(bc.eq_6_61, 1.134_343, 1e-5, "(6.61)");
    assert_close(bc.eq_6_62, 1.286_089, 1e-5, "(6.62)");
    // LTB of the RHS: Mcr = (π/L)·√(E·Iz·G·It) = 944 485 N·m → λ̄LT = 0.3296 ≤ λ̄LT,0 = 0.4,
    // so lateral-torsional buckling is ignored (6.3.2.2(4)).
    let lt = lateral_torsional(&s, &p, s.props.z33, 5.0, 1.0, 1.0);
    assert_close(lt.mcr, 944_485.1, 1e-5, "Mcr RHS");
    assert_eq!(lt.chi_lt, 1.0);
}

#[test]
fn class4_bending_effective_modulus_is_below_elastic() {
    // A slender-web I (S355, hw/tw = 600/5 = 120 > 124ε = 100.9) is class 4 in
    // y bending; Weff,y must fall between 0 and Wel,y and the web is reduced.
    let s = i_section(0.624, 0.2, 0.012, 0.005, 355.0, 490.0);
    assert_eq!(classify_bending_y(&s).class, SectionClass::Class4);
    let eff = effective_properties(&s).unwrap();
    assert!(eff.weff_y < s.props.s33 && eff.weff_y > 0.9 * s.props.s33);
    let web = eff
        .reductions
        .iter()
        .find(|r| r.element.starts_with("web (bending"))
        .unwrap();
    assert!(web.rho < 1.0 && web.psi < -1.0 + 0.2, "{web:?}");
    // Class 4 channels and CHS are reported as unsupported.
    let ch = SteelSection::new(
        &SectionShape::Channel {
            depth: 0.4,
            flange_width: 0.1,
            flange_thickness: 0.01,
            web_thickness: 0.004,
            root_radius: 0.0,
        },
        &steel(355.0, 490.0),
    )
    .unwrap();
    assert!(effective_properties(&ch).is_err());
}

#[test]
fn rounded_rhs_uses_the_same_flats_and_the_rounded_gross_section() {
    // Class 4 RHS 400 × 200 × 4 (S355): c/t = (200 − 12)/4 = 47 > 42ε, with
    // and without an outside corner radius of 2t.
    let section = |r: f64| {
        let shape = SectionShape::Tube {
            depth: 0.4,
            width: 0.2,
            flange_thickness: 0.004,
            web_thickness: 0.004,
            corner_radius: r,
        };
        SteelSection::new(&shape, &steel(355.0, 490.0)).unwrap()
    };
    let (sq, rd) = (section(0.0), section(0.008));
    // Table 5.2 c = b − 3t whatever the radius: the same classification.
    let a = classify_compression(&sq);
    assert_eq!(a.class, SectionClass::Class4);
    assert_eq!(a, classify_compression(&rd));
    assert_eq!(classify_bending_y(&sq), classify_bending_y(&rd));
    // The effective-width losses are those of the flats, taken off the
    // rounded gross section.
    let (ea, eb) = (effective_properties(&sq).unwrap(), effective_properties(&rd).unwrap());
    assert_close(rd.area() - eb.aeff, sq.area() - ea.aeff, 1e-9, "area loss");
    assert_close(rd.props.s33 - eb.weff_y, sq.props.s33 - ea.weff_y, 1e-9, "Weff,y loss");
    assert!(rd.area() < sq.area() && rd.props.s33 < sq.props.s33);
    assert!(eb.weff_y < rd.props.s33 && eb.weff_y < ea.weff_y);
    assert!(eb.weff_z <= rd.props.s22 && eb.weff_z < ea.weff_z);
}
