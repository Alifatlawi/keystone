//! Published worked examples reproduced with the seismic load generators.
//!
//! Each example is rebuilt as a small stick model (columns with the storey
//! masses as joint masses, so the mass source gives exactly the published
//! storey weights) and run through `keystone_loads::seismic::compute`, the
//! same path the dialog and the session command use.
//!
//! Sources (public documents):
//! * FEMA P-2192-V1, "2020 NEHRP Recommended Seismic Provisions: Design
//!   Examples" (FEMA / NIBS, 2021), examples using ASCE/SEI 7-22:
//!   section 4.5.1.7 (reinforced concrete coupled walls, ELF base shear),
//!   section 5.5.3.6 with Table 5-4 (coupled composite plate shear walls,
//!   ELF base shear and vertical distribution) and section 7.4.1 (one-storey
//!   wood assembly hall).
//! * JRC report EUR 25204 EN (2012), "Eurocode 8: Seismic Design of
//!   Buildings - Worked examples", chapter 2 (P. Fajfar, M. Kreslin):
//!   sections 2.5.3 and 2.6.3, Tables 2.5.2 and 2.6.2 (lateral force method
//!   of a six-storey RC building).

use keystone_core::seismic::*;
use keystone_core::*;
use keystone_loads::seismic::{self, Direction};

const KIP: f64 = 4_448.221_615_260_5;
const FT: f64 = 0.3048;

/// Columns at the corners of an `lx` × `ly` plan (one column when both are
/// zero), fixed at z = 0, with joints at `levels` (height m, mass kg) sharing
/// each level's mass equally. Only joint masses enter the mass source.
fn stick(levels: &[(f64, f64)], lx: f64, ly: f64) -> Model {
    let mut m = Model::new("stick");
    let steel = m.materials.insert(Material::steel("STEEL", 345.0e6, 450.0e6));
    let col = m.sections.insert(FrameSection::new("COL", steel, SectionShape::Pipe { diameter: 1.0, thickness: 0.05 }));
    let corners: Vec<[f64; 2]> = if lx == 0.0 && ly == 0.0 { vec![[0.0, 0.0]] } else { vec![[0.0, 0.0], [lx, 0.0], [lx, ly], [0.0, ly]] };
    for c in &corners {
        let mut below = m.add_joint([c[0], c[1], 0.0]);
        m.joints[below].restraint = restraint::FIXED;
        for &(h, mass) in levels {
            let j = m.add_joint([c[0], c[1], h]);
            let share = mass / corners.len() as f64;
            m.joints[j].mass = [share, share, share, 0.0, 0.0, 0.0];
            m.add_frame(below, j, col);
            below = j;
        }
    }
    m.options.mass_source = MassSource { element_self_mass: false, joint_mass: true, patterns: Vec::new(), ..Default::default() };
    m
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs()
}

fn asce(p: Asce7Elf, torsion: TorsionMode) -> SeismicLoads {
    let mut def = SeismicLoads::new(SeismicCode::Asce7_22(p));
    def.torsion = torsion;
    def
}

/// FEMA P-2192-V1 section 4.5.1.7: 23-storey RC coupled shear walls, SDS =
/// 1.10, SD1 = 0.65, S1 = 0.65, R = 8, Ie = 1.0, "all other" systems (Ct =
/// 0.02, x = 0.75), hn = 234.25 ft, W = 43,099 kips. Published: Ta = 1.2 s,
/// Cu = 1.4, CuTa = 1.68 s, Cs = SDS/(R/Ie) = 0.138, SD1/(T·R/Ie) = 0.0485,
/// 0.5·S1/(R/Ie) = 0.041, governing Cs = 0.0485 (printed 0.048), V = 2,090
/// kips. (The example prints the 12.8-5 floor as 0.044 × 0.65 = 0.029, using
/// SD1; with SDS it is 0.048, still below 0.0485, so Cs is unchanged.)
#[test]
fn fema_p2192_4_5_elf_base_shear() {
    let w = 43_099.0 * KIP;
    let m = stick(&[(234.25 * FT, w / GRAVITY)], 0.0, 0.0);
    // Periods from the example's ETABS model: 2.58 s (X) and 2.26 s (Y), both above Cu·Ta.
    let p = Asce7Elf {
        sds: 1.10,
        sd1: 0.65,
        s1: 0.65,
        tl: 8.0,
        r: 8.0,
        cd: 8.0,
        omega0: 2.5,
        ie: Some(1.0),
        period: PeriodSource::User { tx: 2.58, ty: 2.26 },
        ..Default::default()
    };
    let out = seismic::compute(&m, &asce(p, TorsionMode::None), None).unwrap();
    let x = out.direction(Direction::X).unwrap();
    let ta = out.parameters.find("Ta").unwrap();
    assert!((ta - 1.2).abs() < 0.005, "Ta = {ta}");
    assert_eq!(out.parameters.find("Cu"), Some(1.4));
    assert!((x.period - 1.68).abs() < 0.005, "T = {}", x.period);
    assert!((x.trace.find("Cs,2").unwrap() - 0.1375).abs() < 1e-9);
    assert!((x.trace.find("Cs,max").unwrap() - 0.0485).abs() < 5e-4);
    assert!((x.trace.find("Cs,min,S1").unwrap() - 0.041).abs() < 5e-4);
    assert!((x.coefficient - 0.0485).abs() < 2e-4, "Cs = {}", x.coefficient);
    assert!(close(x.weight / KIP, 43_099.0, 1e-9));
    let v = x.base_shear / KIP;
    assert!(close(v, 2_090.0, 0.001), "V = {v} kips");
}

/// FEMA P-2192-V1 section 5.5.3.6 and Table 5-4: 18-storey coupled composite
/// plate shear walls / concrete filled, SDS = 1.101, SD1 = 0.65, S1 = 0.65,
/// R = 8, Ie = 1, Ct = 0.02, x = 0.75, hn = 238 ft. Published: Ta = 1.21 s,
/// T = CuTa = 1.70 s (the 3D model gives 1.87 s, above the limit), k = 1.6,
/// Cs = 0.048, V = 0.048 × 25,844 = 1,238 kips, and the storey table below
/// (elevation ft, weight kips, w·h^k kip-ft, Cvx, Fx kips, Vx kips).
#[test]
fn fema_p2192_5_5_vertical_distribution() {
    #[rustfmt::skip]
    let table: [(f64, f64, f64, f64, f64, f64); 18] = [
        (17.0, 1555.0, 144_016.0, 0.002, 2.7, 1238.2),
        (30.0, 1440.0, 330_535.0, 0.005, 6.1, 1235.5),
        (43.0, 1440.0, 587_639.0, 0.009, 10.8, 1229.4),
        (56.0, 1440.0, 896_334.0, 0.013, 16.5, 1218.6),
        (69.0, 1440.0, 1_251_340.0, 0.019, 23.0, 1202.1),
        (82.0, 1440.0, 1_648_895.0, 0.025, 30.3, 1179.1),
        (95.0, 1440.0, 2_086_130.0, 0.031, 38.4, 1148.7),
        (108.0, 1440.0, 2_560_756.0, 0.038, 47.1, 1110.3),
        (121.0, 1440.0, 3_070_888.0, 0.046, 56.5, 1063.2),
        (134.0, 1440.0, 3_614_936.0, 0.054, 66.5, 1006.7),
        (147.0, 1440.0, 4_191_536.0, 0.062, 77.1, 940.1),
        (160.0, 1440.0, 4_799_497.0, 0.071, 88.3, 863.0),
        (173.0, 1440.0, 5_437_767.0, 0.081, 100.1, 774.7),
        (186.0, 1440.0, 6_105_409.0, 0.091, 112.4, 674.6),
        (199.0, 1440.0, 6_801_579.0, 0.101, 125.2, 562.2),
        (212.0, 1440.0, 7_525_512.0, 0.112, 138.5, 437.0),
        (225.0, 1440.0, 8_276_512.0, 0.123, 152.3, 298.5),
        (238.0, 1263.0, 7_941_532.0, 0.118, 146.2, 146.2),
    ];
    let levels: Vec<(f64, f64)> = table.iter().map(|r| (r.0 * FT, r.1 * KIP / GRAVITY)).collect();
    let m = stick(&levels, 0.0, 0.0);
    let p = Asce7Elf { sds: 1.101, sd1: 0.65, s1: 0.65, tl: 8.0, r: 8.0, cd: 5.5, omega0: 2.5, ie: Some(1.0), ..Default::default() };
    // The 3D model's period, 1.87 s, is bounded by Cu·Ta.
    let p = Asce7Elf { period: PeriodSource::User { tx: 1.87, ty: 1.87 }, ..p };
    let out = seismic::compute(&m, &asce(p, TorsionMode::None), None).unwrap();
    assert_eq!(out.storeys.storeys.len(), 18);
    let x = out.direction(Direction::X).unwrap();
    assert!((out.parameters.find("Ta").unwrap() - 1.21).abs() < 0.005);
    assert!((x.period - 1.70).abs() < 0.005);
    // k = 1 + (T − 0.5)/2 = 1.598 with the unrounded T = 1.697 s (printed 1.6;
    // the tabulated w·h^k values match 1.598).
    let k = x.exponent.unwrap();
    assert!((k - 1.6).abs() < 0.005);
    // Cs: 12.8-3 gives 0.0478 and 12.8-5 gives 0.0484, printed as 0.048 (the
    // example prints the 12.8-5 coefficient as 0.44 instead of 0.044).
    assert!((x.coefficient - 0.048).abs() < 5e-4, "Cs = {}", x.coefficient);
    // The tabulated weights add up to 25,858 kips (25,855 printed, 25,844 used for V).
    assert!(close(x.weight / KIP, 25_858.0, 1e-9));
    // Distribution: w·h^k (kip-ft^k), Cvx and Fx with the published V = 1,238 kips.
    let v_pub = 1_238.0;
    let mut sum_product = 0.0;
    for (f, row) in x.forces.iter().zip(&table) {
        let product = f.weight / KIP * (f.height / FT).powf(k);
        sum_product += product;
        assert!(close(product, row.2, 0.002), "{}: w·h^k = {product} vs {}", f.name, row.2);
        assert!((f.factor - row.3).abs() < 6e-4, "{}: Cvx = {} vs {}", f.name, f.factor, row.3);
        let fx = f.factor * v_pub;
        assert!((fx - row.4).abs() < 0.15, "{}: Fx = {fx} vs {}", f.name, row.4);
        let vx = f.shear / x.base_shear * v_pub;
        assert!((vx - row.5).abs() < 0.3, "{}: Vx = {vx} vs {}", f.name, row.5);
    }
    assert!(close(sum_product, 67_270_814.0, 0.002));
    // Overturning moment at the base, 217,217 kip-ft for V = 1,238 kips.
    let otm = x.overturning / KIP / FT * v_pub / (x.base_shear / KIP);
    assert!(close(otm, 217_217.0, 0.002), "OTM = {otm}");
    // Forces add up to V.
    let total: f64 = x.forces.iter().map(|f| f.force).sum();
    assert!(close(total, x.base_shear, 1e-12));
}

/// FEMA P-2192-V1 section 7.4.1: one-storey wood assembly hall, SDS = 1.0,
/// SD1 = 0.60, R = 6.5, Ie = 1.25, hn = 25 ft, W = 86,288 lb. Published:
/// Ta = 0.22 s, Cs = 1.00/(6.5/1.25) = 0.192, need not exceed 0.524,
/// V = 0.192 × 86,288 = 16,567 lb. S1 is not given; any S1 below 0.6 g
/// (0.4 g here) leaves 12.8-6 out, and the 12.8-5 floor (0.055) does not
/// govern.
#[test]
fn fema_p2192_7_4_one_storey() {
    let lb = KIP / 1000.0;
    let w = 86_288.0 * lb;
    let m = stick(&[(25.0 * FT, w / GRAVITY)], 40.0 * FT, 90.0 * FT);
    let p = Asce7Elf { sds: 1.0, sd1: 0.6, s1: 0.4, tl: 8.0, r: 6.5, cd: 4.0, omega0: 3.0, risk: RiskCategory::III, ie: None, ..Default::default() };
    let out = seismic::compute(&m, &asce(p, TorsionMode::None), None).unwrap();
    let x = out.direction(Direction::X).unwrap();
    assert!((x.period - 0.22).abs() < 0.005);
    assert!((x.coefficient - 0.192).abs() < 5e-4);
    let upper = x.trace.find("Cs,max").unwrap();
    assert!((upper - 0.524).abs() < 0.01, "12.8-3 limit {upper}");
    assert!(x.trace.steps.iter().any(|s| matches!(s, seismic::TraceStep::Note(t) if t.contains("12.8-2 governs"))));
    // V = Cs·W: 16,594 lb with the unrounded Cs = 0.1923 (16,567 lb printed with 0.192).
    let v = x.base_shear / lb;
    assert!(close(v, 16_567.0, 0.002), "V = {v} lb");
    // One storey: the whole base shear at the roof.
    assert_eq!(x.forces.len(), 1);
    assert!(close(x.forces[0].force, x.base_shear, 1e-12));
}

/// JRC EUR 25204 (2012), chapter 2: six storeys above a rigid basement (base
/// at level 0), agR = 0.25 g, γI = 1, ground type B, spectrum type 1 (S =
/// 1.2, TB = 0.15 s, TC = 0.5 s, TD = 2 s), q = 3.0; T1,X = 0.92 s and
/// T1,Y = 0.68 s from modal analysis. Published (2.6.3): Sd = 0.14 g and
/// 0.18 g, λ = 0.85, m = 2362 t, Fb,X = 2676 kN, Fb,Y = 3621 kN, and Table
/// 2.6.2 (zi, mi, Fi,X, Fi,Y); Table 2.5.2 (2.5.3): accidental eccentricity
/// 5 % of the floor (LX = 30 m, LY = 14 m: eX = 1.5 m, eY = 0.7 m), MX = FX·eY,
/// MY = FY·eX. The storey masses of Table 2.6.2 add up to 2364 t (2362 t in
/// the text), so the forces here are about 0.1 % higher.
#[test]
fn jrc_ec8_lateral_force_method() {
    #[rustfmt::skip]
    let table: [(f64, f64, f64, f64, f64, f64); 6] = [
        // zi m, mi t, FiX kN, FiY kN, MXi kNm, MYi kNm
        (4.0, 408.0, 162.0, 220.0, 114.0, 329.0),
        (7.0, 396.0, 276.0, 373.0, 193.0, 559.0),
        (10.0, 396.0, 394.0, 533.0, 276.0, 799.0),
        (13.0, 396.0, 512.0, 692.0, 358.0, 1039.0),
        (16.0, 396.0, 630.0, 852.0, 441.0, 1278.0),
        (19.0, 372.0, 703.0, 951.0, 492.0, 1426.0),
    ];
    let levels: Vec<(f64, f64)> = table.iter().map(|r| (r.0, r.1 * 1e3)).collect();
    let m = stick(&levels, 30.0, 14.0);
    let p = En1998Lf {
        agr: 0.25,
        gamma_i: 1.0,
        soil: SoilClass::B,
        spectrum_type: 1,
        q: 3.0,
        period: PeriodSource::User { tx: 0.92, ty: 0.68 },
        ..Default::default()
    };
    let mut def = SeismicLoads::new(SeismicCode::En1998_1(p));
    def.torsion = TorsionMode::InPatterns;
    let out = seismic::compute(&m, &def, None).unwrap();
    let x = out.direction(Direction::X).unwrap();
    let y = out.direction(Direction::Y).unwrap();
    assert!((x.trace.find("Sd(T1)").unwrap() - 0.14).abs() < 0.005);
    assert!((y.trace.find("Sd(T1)").unwrap() - 0.18).abs() < 0.005);
    assert_eq!(x.trace.find("λ"), Some(0.85));
    assert_eq!(y.trace.find("λ"), Some(0.85));
    assert!(close(x.trace.find("m").unwrap(), 2_364e3, 1e-9));
    assert!(close(x.base_shear / 1e3, 2676.0, 0.002), "Fb,X = {}", x.base_shear / 1e3);
    assert!(close(y.base_shear / 1e3, 3621.0, 0.002), "Fb,Y = {}", y.base_shear / 1e3);
    for (k, row) in table.iter().enumerate() {
        let (fx, fy) = (x.forces[k].force / 1e3, y.forces[k].force / 1e3);
        assert!((fx - row.2).abs() <= 1.5, "level {}: FX = {fx} vs {}", k + 1, row.2);
        assert!((fy - row.3).abs() <= 1.5, "level {}: FY = {fy} vs {}", k + 1, row.3);
        // Accidental eccentricity: X forces with eY = 0.05·14 = 0.7 m, Y forces with eX = 1.5 m.
        assert!((x.forces[k].eccentricity - 0.7).abs() < 1e-9);
        assert!((y.forces[k].eccentricity - 1.5).abs() < 1e-9);
        let (mx, my) = (x.forces[k].torsion / 1e3, y.forces[k].torsion / 1e3);
        assert!((mx - row.4).abs() <= 1.5, "level {}: MX = {mx} vs {}", k + 1, row.4);
        assert!((my - row.5).abs() <= 2.5, "level {}: MY = {my} vs {}", k + 1, row.5);
    }
    // Lateral force method applicable: T1 ≤ min(4TC, 2 s) = 2 s, no warning.
    assert!(!x.trace.steps.iter().any(|s| matches!(s, seismic::TraceStep::Note(t) if t.contains("does not apply"))));
}
