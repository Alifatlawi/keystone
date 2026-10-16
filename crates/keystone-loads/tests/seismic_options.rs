//! The optional seismic rules, each against hand values or a published
//! example:
//! * ASCE 7-22 12.8.1.3 capped SDS, Ta = 0.1N (12.8-9), Ta = Cq·hn/√Cw
//!   (12.8-10, 12.8-11), Ax (12.8.4.3, Eq. 12.8-15; FEMA 451 Chapter 5
//!   values), the orthogonal 100 % + 30 % cases (12.5.1.2(a));
//! * EN 1998-1 4.3.3.2.4 δ factor (JRC EUR 25204 chapter 5, Plumier: steel
//!   moment frame, δ = 1.3, frame shear 451 → 586 kN) and Ct = 0.075/√Ac
//!   (4.7, 4.8 with AC:2009).

use keystone_core::seismic::*;
use keystone_core::*;
use keystone_loads::seismic::{self, Direction};
use keystone_solver::CaseResult;

/// Columns at the corners of an `lx` × `ly` plan fixed at z = 0, with
/// joints at `levels` (height m, mass kg) sharing the mass equally.
fn stick(levels: &[(f64, f64)], lx: f64, ly: f64) -> Model {
    let mut m = Model::new("stick");
    let steel = m.materials.insert(Material::steel("STEEL", 345.0e6, 450.0e6));
    let col = m.sections.insert(FrameSection::new("COL", steel, SectionShape::Pipe { diameter: 1.0, thickness: 0.05 }));
    let corners = [[0.0, 0.0], [lx, 0.0], [lx, ly], [0.0, ly]];
    for c in &corners {
        let mut below = m.add_joint([c[0], c[1], 0.0]);
        m.joints[below].restraint = restraint::FIXED;
        for &(h, mass) in levels {
            let j = m.add_joint([c[0], c[1], h]);
            let share = mass / 4.0;
            m.joints[j].mass = [share, share, share, 0.0, 0.0, 0.0];
            m.add_frame(below, j, col);
            below = j;
        }
    }
    m.options.mass_source = MassSource { element_self_mass: false, joint_mass: true, patterns: Vec::new(), ..Default::default() };
    m
}

fn uniform(n: usize, h: f64, mass: f64) -> Vec<(f64, f64)> {
    (1..=n).map(|k| (k as f64 * h, mass)).collect()
}

fn asce(p: Asce7Elf) -> SeismicLoads {
    let mut def = SeismicLoads::new(SeismicCode::Asce7_22(p));
    def.torsion = TorsionMode::None;
    def
}

fn building() -> Model {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../verification/building.ksm")).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    serde_json::from_value(doc["model"].clone()).unwrap()
}

#[test]
fn capped_sds_of_12_8_1_3() {
    let m = stick(&uniform(3, 3.5, 100e3), 10.0, 8.0);
    let base = Asce7Elf { sds: 1.5, sd1: 0.9, s1: 0.5, r: 8.0, ie: Some(1.0), ..Default::default() };
    // Ta = 0.02·(10.5 m in ft)^0.75 = 0.18 s: 12.8-3 governs.
    let plain = seismic::compute(&m, &asce(base.clone()), None).unwrap();
    let capped = seismic::compute(&m, &asce(Asce7Elf { sds_cap: true, ..base.clone() }), None).unwrap();
    let (cp, cc) = (plain.directions[0].coefficient, capped.directions[0].coefficient);
    assert!((cp - 1.5 / 8.0).abs() < 1e-12);
    // SDS = max(1.0, 0.7·1.5) = 1.05.
    assert!((cc - 1.05 / 8.0).abs() < 1e-12, "{cc}");
    assert_eq!(keystone_loads::seismic::asce7::elf::capped_sds(1.2), 1.0);
    assert_eq!(keystone_loads::seismic::asce7::elf::capped_sds(0.8), 0.8);
    assert!(capped.parameters.steps.iter().any(|s| matches!(s, seismic::TraceStep::Note(t) if t.contains("R ≥ 3"))));
    // The conditions the model shows are checked.
    let refuse = |p: Asce7Elf, m: &Model| seismic::compute(m, &asce(Asce7Elf { sds_cap: true, ..p }), None).unwrap_err();
    assert!(refuse(Asce7Elf { r: 2.5, ..base.clone() }, &m).contains("R = 2.5"));
    assert!(refuse(Asce7Elf { rho: 1.3, ..base.clone() }, &m).contains("ρ = 1.3"));
    assert!(refuse(Asce7Elf { risk: RiskCategory::III, ..base.clone() }, &m).contains("risk category III"));
    let six = stick(&uniform(6, 3.5, 100e3), 10.0, 8.0);
    assert!(refuse(base.clone(), &six).contains("6 storeys"));
    // Steel moment frame, five storeys of 3.5 m: Ta = 0.028·57.4^0.8 = 0.71 s.
    let five = stick(&uniform(5, 3.5, 100e3), 10.0, 8.0);
    let slow = Asce7Elf { system: Asce7PeriodSystem::SteelMomentFrame, ..base };
    assert!(refuse(slow, &five).contains("T ≤ 0.5 s"));
}

#[test]
fn ta_from_storey_count_and_shear_walls() {
    // 0.1N: four storeys of 3.5 m → 0.4 s in both directions.
    let m = stick(&uniform(4, 3.5, 100e3), 10.0, 8.0);
    let p = Asce7Elf { system: Asce7PeriodSystem::StoreyCount, ..Default::default() };
    let out = seismic::compute(&m, &asce(p.clone()), None).unwrap();
    assert!(out.directions.iter().all(|d| (d.period - 0.4).abs() < 1e-12));
    assert!(out.parameters.find("Ta") == Some(0.4));
    let low = stick(&uniform(4, 2.9, 100e3), 10.0, 8.0);
    assert!(seismic::compute(&low, &asce(p.clone()), None).unwrap_err().contains("10 ft"));
    let tall = stick(&uniform(13, 3.5, 100e3), 10.0, 8.0);
    assert!(seismic::compute(&tall, &asce(p), None).unwrap_err().contains("12 storeys"));

    // Cw (12.8-11): hn = 10 m, AB = 200 m², two walls of Ai = 1 m², Di = 5 m in X:
    // ci = 1/(1 + 0.83·(10/5)²) = 1/4.32, Cw = (100/200)·2/4.32 = 0.231481;
    // Ta = 0.0019·32.8084/√0.231481 = 0.129563 s (12.8-10).
    let m = stick(&uniform(2, 5.0, 100e3), 10.0, 8.0);
    let walls = ShearWalls {
        base_area: 200.0,
        walls: vec![ShearWall { area: 1.0, length: 5.0, direction: 0 }, ShearWall { area: 1.0, length: 5.0, direction: 0 }, ShearWall { area: 2.0, length: 8.0, direction: 1 }],
    };
    let p = Asce7Elf { system: Asce7PeriodSystem::ShearWalls, walls: walls.clone(), ..Default::default() };
    let out = seismic::compute(&m, &asce(p), None).unwrap();
    let x = out.direction(Direction::X).unwrap();
    let cw = 0.5 * 2.0 / 4.32;
    assert!((x.trace.find("Cw").unwrap() - cw).abs() < 1e-12);
    let ta = 0.0019 * (10.0 / 0.3048) / cw.sqrt();
    assert!((x.period - ta).abs() < 1e-12 && (ta - 0.129563).abs() < 1e-6, "{}", x.period);
    // Y: one wall 2 m² × 8 m: c = 2/(1 + 0.83·(10/8)²) = 2/2.296875; Cw = 0.5·c.
    let cy = 0.5 * 2.0 / (1.0 + 0.83 * 1.5625);
    assert!((out.direction(Direction::Y).unwrap().trace.find("Cw").unwrap() - cy).abs() < 1e-12);
    // Missing walls in a direction are refused.
    let only_x = ShearWalls { walls: walls.walls[..2].to_vec(), ..walls };
    let e = seismic::compute(&m, &asce(Asce7Elf { system: Asce7PeriodSystem::ShearWalls, walls: only_x, ..Default::default() }), None).unwrap_err();
    assert!(e.contains("Direction Y"), "{e}");
}

#[test]
fn ax_of_the_published_ratios() {
    use keystone_loads::seismic::common::irregularity::ax_of_ratio;
    // FEMA 451 (2006) Chapter 5, Table 5.2-6: δmax/δavg = 1.62 → Ax = 1.82; 1.28 → 1.13.
    assert!((ax_of_ratio(1.62) - 1.8225).abs() < 1e-12);
    assert!((ax_of_ratio(1.28) - 1.1378).abs() < 1e-4);
    // Hand estimate p. 5-35: 0.454/0.250 → (0.454/(1.2·0.250))² = 2.29.
    assert!((ax_of_ratio(0.454 / 0.250) - 2.29).abs() < 0.005);
    assert_eq!(ax_of_ratio(1.1), 1.0);
    assert_eq!(ax_of_ratio(2.5), 3.0);
}

#[test]
fn torsion_amplified_from_the_analysis_with_ax_1() {
    let mut m = building();
    // Rigid floors (12.8.4.3 permits taking the diaphragm as rigid for δmax, δavg).
    let mut levels: Vec<f64> = m.joints.values().map(|j| j.position[2]).filter(|z| *z > 1e-6).collect();
    levels.sort_by(f64::total_cmp);
    levels.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    for (k, z) in levels.iter().enumerate() {
        let d = m.diaphragms.insert(Diaphragm { name: format!("D{k}") });
        let ids: Vec<JointId> = m.joints.iter().filter(|(_, j)| (j.position[2] - z).abs() < 1e-6).map(|(id, _)| id).collect();
        for id in ids {
            m.joints[id].diaphragm = Some(d);
        }
    }
    // A large eccentricity makes the ends move unequally (δmax/δavg > 1.2).
    let p = Asce7Elf { sds: 1.0, sd1: 0.6, s1: 0.6, r: 8.0, system: Asce7PeriodSystem::SteelMomentFrame, ..Default::default() };
    let mut def = SeismicLoads::new(SeismicCode::Asce7_22(p.clone()));
    def.eccentricity = 0.25;
    let (plain, _) = seismic::generate(&mut m, &def, None).unwrap();
    let results = keystone_solver::analyze(&m).unwrap();
    // Without results: amplification asked but unknown → Ax = 1 and a note.
    let mut amp = def.clone();
    amp.code = SeismicCode::Asce7_22(Asce7Elf { amplify_torsion: true, ..p.clone() });
    let unknown = seismic::compute(&building(), &amp, None).unwrap();
    assert!(unknown.ax.is_empty());
    assert!(unknown.parameters.steps.iter().any(|s| matches!(s, seismic::TraceStep::Note(t) if t.contains("Ax is not known yet"))));
    // From the analysis of the loads made with Ax = 1.
    let out = seismic::compute(&m, &amp, Some(&results)).unwrap();
    assert_eq!(out.ax.len(), out.storeys.storeys.len());
    let ax = seismic::common::irregularity::amplification(&m, m.seismic.as_ref().unwrap(), &out.storeys.storeys, &results).unwrap();
    assert_eq!(ax, out.ax);
    // Check one level by hand: the floor-end displacements of the top storey.
    let top = out.storeys.storeys.last().unwrap();
    let def_in = m.seismic.as_ref().unwrap();
    let mut worst: f64 = 0.0;
    for &c in &def_in.cases[..2] {
        let CaseResult::Static(s) = &results.cases[&c] else { panic!() };
        // Wind along X: ends at the min and max y of the floor.
        let ylo = top.joints.iter().map(|j| j.position[1]).fold(f64::INFINITY, f64::min);
        let yhi = top.joints.iter().map(|j| j.position[1]).fold(f64::NEG_INFINITY, f64::max);
        let at = |y: f64| {
            let v: Vec<f64> = top.joints.iter().filter(|j| (j.position[1] - y).abs() < 1e-6).map(|j| s.displacements[&j.joint][0]).collect();
            v.iter().sum::<f64>() / v.len() as f64
        };
        let (d1, d2) = (at(ylo).abs(), at(yhi).abs());
        worst = worst.max(d1.max(d2) / (0.5 * (d1 + d2)));
    }
    let expect = ((worst / 1.2) * (worst / 1.2)).clamp(1.0, 3.0);
    assert!(worst > 1.2, "the test needs a torsionally irregular case: {worst}");
    assert!((out.ax.last().unwrap()[0] - expect).abs() < 1e-6, "{:?} vs {expect}", out.ax.last());
    // The torsional moments are amplified, the lateral forces not.
    let (x0, x1) = (plain.direction(Direction::X).unwrap(), out.direction(Direction::X).unwrap());
    for (a, b) in x0.forces.iter().zip(&x1.forces) {
        assert!((a.force - b.force).abs() < 1e-9 * a.force);
        assert!((b.torsion - b.amplification * a.torsion).abs() < 1e-9 * b.torsion.abs());
    }
    // Generating stores Ax; later previews reuse it (the cases now carry Ax).
    seismic::generate(&mut m, &amp, Some(&results)).unwrap();
    let SeismicCode::Asce7_22(stored) = &m.seismic.as_ref().unwrap().code else { panic!() };
    assert_eq!(stored.ax, out.ax);
    let again = seismic::compute(&m, m.seismic.as_ref().unwrap(), None).unwrap();
    assert_eq!(again.ax, out.ax);
    // SDC B: Ax does not apply.
    let b = Asce7Elf { sds: 0.2, sd1: 0.1, s1: 0.05, amplify_torsion: true, ..p };
    let mut db = def.clone();
    db.code = SeismicCode::Asce7_22(b);
    let sdc_b = seismic::compute(&m, &db, Some(&results)).unwrap();
    assert!(sdc_b.ax.is_empty());
}

#[test]
fn orthogonal_cases_are_100_plus_30() {
    let mut m = building();
    let p = Asce7Elf { sds: 1.0, sd1: 0.6, s1: 0.6, r: 8.0, ..Default::default() };
    let mut def = SeismicLoads::new(SeismicCode::Asce7_22(p));
    def.orthogonal = true;
    let (out, applied) = seismic::generate(&mut m, &def, None).unwrap();
    let names: Vec<&str> = applied.cases.iter().map(|&c| m.cases[c].name.as_str()).collect();
    assert_eq!(
        names,
        [
            "EQX+e", "EQX-e", "EQY+e", "EQY-e", "EQX+e+0.3Y", "EQX+e-0.3Y", "EQX-e+0.3Y", "EQX-e-0.3Y", "EQY+e+0.3X", "EQY+e-0.3X", "EQY-e+0.3X",
            "EQY-e-0.3X"
        ]
    );
    let results = keystone_solver::analyze(&m).unwrap();
    let (vx, vy) = (out.direction(Direction::X).unwrap().base_shear, out.direction(Direction::Y).unwrap().base_shear);
    let reaction = |k: usize| match &results.cases[&applied.cases[k]] {
        CaseResult::Static(s) => s.base_reaction,
        _ => panic!(),
    };
    let r = reaction(5); // EQX+e−0.3Y
    assert!((r[0] + vx).abs() < 1e-6 * vx && (r[1] - 0.3 * vy).abs() < 1e-6 * vy, "{r:?}");
    let r = reaction(8); // EQY+e+0.3X
    assert!((r[1] + vy).abs() < 1e-6 * vy && (r[0] + 0.3 * vx).abs() < 1e-6 * vx, "{r:?}");
    // The 30 % part carries no torsion: EQX+e+0.3Y and EQX+e−0.3Y differ
    // only by 0.6·EQY without torsion.
    let (a, b) = (reaction(4), reaction(5));
    let ey_plus = reaction(2);
    let ey_minus = reaction(3);
    let mz_lateral = 0.5 * (ey_plus[5] + ey_minus[5]);
    assert!(((a[5] - b[5]) - 0.6 * mz_lateral).abs() < 1e-6 * vy.max(1.0) * 10.0);
    // Needs both directions.
    def.directions = [true, false];
    assert!(seismic::compute(&m, &def, None).unwrap_err().contains("both directions"));
}

/// JRC EUR 25204 chapter 5 (Plumier), 6-storey steel moment frame building,
/// one of six frames: H = 6 × 2.9 = 17.4 m, Ct = 0.085 → T = 0.72 s;
/// ag = 2 m/s², ground B (S = 1.2, TC = 0.5 s), q = 4 → Sd = 1.04 m/s²;
/// m = 3060/6 t, λ = 0.85 → Fb = 451 kN per frame; δ = 1 + 0.6·15/30 =
/// 1.3 → 586 kN (the report's spatial-model factor; with planar models
/// 4.3.3.2.4(2) raises 0.6 to 1.2).
#[test]
fn jrc_delta_factor() {
    let m = stick(&uniform(6, 2.9, 3_060e3 / 36.0), 0.0, 0.0);
    let p = En1998Lf {
        agr: 2.0 / GRAVITY,
        soil: keystone_core::SoilClass::B,
        q: 4.0,
        system: En1998PeriodSystem::SteelMomentFrame,
        delta: Some(DeltaFactor { x: [15.0, 15.0], le: [30.0, 30.0], planar: false }),
        ..Default::default()
    };
    let mut def = SeismicLoads::new(SeismicCode::En1998_1(p.clone()));
    def.torsion = TorsionMode::None;
    def.directions = [true, false];
    let out = seismic::compute(&m, &def, None).unwrap();
    let x = &out.directions[0];
    assert!((x.period - 0.72).abs() < 0.005);
    assert!((x.trace.find("δ").unwrap() - 1.3).abs() < 1e-12);
    let fb = x.trace.find("Fb").unwrap();
    // The report rounds T to 0.72 s (Sd = 1.04 m/s²): 451 kN; with T = 0.7225 s, 449.0 kN.
    assert!((fb / 1e3 - 451.0).abs() < 0.005 * 451.0, "Fb = {}", fb / 1e3);
    assert!((x.base_shear / 1e3 - 586.0).abs() < 0.005 * 586.0, "δ·Fb = {}", x.base_shear / 1e3);
    assert!((x.base_shear - 1.3 * fb).abs() < 1e-9 * fb);
    // Planar model: δ = 1 + 1.2·15/30 = 1.6.
    let mut planar = def.clone();
    planar.code = SeismicCode::En1998_1(En1998Lf { delta: Some(DeltaFactor { x: [15.0, 15.0], le: [30.0, 30.0], planar: true }), ..p });
    let pl = seismic::compute(&m, &planar, None).unwrap();
    assert!((pl.directions[0].base_shear - 1.6 * fb).abs() < 1e-9 * fb);
    // The δ factor replaces the torsional moments.
    planar.torsion = TorsionMode::InPatterns;
    assert!(seismic::compute(&m, &planar, None).unwrap_err().contains("δ factor"));
}

#[test]
fn en_wall_period_coefficient() {
    // H = 9 m; X walls 0.25·4 m and 0.25·6 m: Ac = 1.0·(0.2 + (4/9)²) + 1.5·(0.2 + (6/9)²)
    // (4.8 with AC:2009); Ct = 0.075/√Ac (4.7); T1 = Ct·9^0.75.
    let m = stick(&uniform(3, 3.0, 100e3), 10.0, 8.0);
    let walls = vec![
        En1998Wall { area: 1.0, length: 4.0, direction: 0 },
        En1998Wall { area: 1.5, length: 6.0, direction: 0 },
        En1998Wall { area: 2.0, length: 9.0, direction: 1 },
    ];
    let p = En1998Lf { system: En1998PeriodSystem::ShearWalls, walls, ..Default::default() };
    let def = SeismicLoads::new(SeismicCode::En1998_1(p));
    let out = seismic::compute(&m, &def, None).unwrap();
    let ac = 1.0 * (0.2 + (4.0f64 / 9.0).powi(2)) + 1.5 * (0.2 + (6.0f64 / 9.0).powi(2));
    let x = out.direction(Direction::X).unwrap();
    assert!((x.trace.find("Ac").unwrap() - ac).abs() < 1e-12);
    assert!((x.period - 0.075 / ac.sqrt() * 9f64.powf(0.75)).abs() < 1e-12);
    // Y: lw/H = 1.0 is limited to 0.9.
    let y = out.direction(Direction::Y).unwrap();
    assert!((y.trace.find("Ac").unwrap() - 2.0 * (0.2 + 0.81)).abs() < 1e-12);
}
