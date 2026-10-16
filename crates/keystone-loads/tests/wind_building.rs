//! End to end on the `verification/building.ksm` model (18 m × 18 m plan,
//! five 3.5 m storeys): generate the wind storey forces, analyse, and check
//! that the base reactions of every generated case equal the applied wind
//! force, its torsion and its overturning moment.

use keystone_core::wind::*;
use keystone_core::*;
use keystone_loads::wind::{self, Direction, ForceSet, generate::storey_loads};
use keystone_solver::{AnalysisResults, CaseResult};

fn building() -> Model {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../verification/building.ksm")).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    serde_json::from_value(doc["model"].clone()).unwrap()
}

fn base_reaction(results: &AnalysisResults, case: CaseId) -> [f64; 6] {
    match &results.cases[&case] {
        CaseResult::Static(s) => s.base_reaction,
        other => panic!("not static: {other:?}"),
    }
}

/// Checks every generated case: reactions balance the resultant of the storey loads.
fn check_reactions(m: &Model, out: &wind::WindOutcome, applied: &wind::Applied) {
    let results = keystone_solver::analyze(m).unwrap();
    let scale = out.directions.iter().map(|d| d.base_shear).fold(0.0, f64::max);
    let height = out.storeys.height();
    for (k, &case) in applied.cases.iter().enumerate() {
        let pattern = &out.patterns[k];
        let loads = storey_loads(out, pattern);
        let (mut fx, mut fy, mut mz, mut mx, mut my) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (st, l) in out.storeys.storeys.iter().zip(&loads) {
            fx += l.force[0];
            fy += l.force[1];
            mz += st.centre[0] * l.force[1] - st.centre[1] * l.force[0] + l.torsion;
            // Overturning about the base: forces at height h above it.
            my += l.force[0] * st.height;
            mx -= l.force[1] * st.height;
        }
        let r = base_reaction(&results, case);
        let name = &m.cases[case].name;
        let tol = 1e-6 * scale;
        assert!((r[0] + fx).abs() < tol, "{name}: Fx {} vs {fx}", r[0]);
        assert!((r[1] + fy).abs() < tol, "{name}: Fy {} vs {fy}", r[1]);
        assert!(r[2].abs() < tol, "{name}: Fz {}", r[2]);
        assert!((r[5] + mz).abs() < tol * height, "{name}: Mz {} vs {}", r[5], -mz);
        // Base reactions are taken about the origin at z = 0 (the base).
        assert!((r[4] + my).abs() < tol * height, "{name}: My {} vs {}", r[4], -my);
        assert!((r[3] + mx).abs() < tol * height, "{name}: Mx {} vs {}", r[3], -mx);
    }
}

#[test]
fn asce7_all_four_cases_and_minimum() {
    let mut m = building();
    let def = WindLoads::new(WindCode::Asce7_22(Asce7Wind { v: 50.0, exposure: Exposure::C, ..Default::default() }));
    let (out, applied) = wind::generate(&mut m, &def).unwrap();
    assert_eq!(out.storeys.storeys.len(), 5);
    assert_eq!(out.storeys.plan, [18.0, 18.0]);
    let names: Vec<&str> = applied.patterns.iter().map(|&p| m.patterns[p].name.as_str()).collect();
    assert_eq!(names, ["WX", "WY", "WX+e", "WX-e", "WY+e", "WY-e", "WXY", "WX-Y", "WXY+e", "WXY-e", "WX-Y+e", "WX-Y-e", "WminX", "WminY"]);
    assert!(applied.patterns.iter().all(|&p| m.patterns[p].kind == PatternType::Wind));
    assert!(m.wind.as_ref().unwrap().is_generated_pattern(applied.patterns[0]));

    // Hand check of the storey forces (square plan: X and Y equal).
    let x = out.direction(Direction::X).unwrap();
    let y = out.direction(Direction::Y).unwrap();
    assert!((x.base_shear - y.base_shear).abs() < 1e-9 * x.base_shear);
    // h = 17.5 m = 57.41 ft; Kh = 2.41·(57.41/2460)^(2/9.8); qh = 0.613·Kh·50².
    let kh = 2.41 * (17.5 / 0.3048 / 2460.0f64).powf(2.0 / 9.8);
    let qh = 0.613 * kh * 2500.0;
    assert!((out.parameters.find("qh").unwrap() - qh).abs() < 1e-9 * qh);
    // L/B = 1: Cp leeward −0.5; G = 0.85, Kd = 0.85.
    let pl = qh * 0.85 * 0.85 * -0.5;
    let roof = &x.forces[4];
    assert!((roof.p_leeward - pl).abs() < 1e-9 * qh);
    // Roof storey zone 15.75…17.5 m: F = (q̄z·0.85·0.85·0.8 − pl)·18·1.75.
    let qz = 0.613 * keystone_loads::wind::asce7::tables::kz_mean(Exposure::C, 15.75, 17.5) * 2500.0;
    assert!((roof.force - (qz * 0.7225 * 0.8 - pl) * 18.0 * 1.75).abs() < 1e-9 * roof.force);
    assert_eq!(roof.zone, [15.75, 17.5]);
    assert!((x.forces[0].zone[0] - 1.75).abs() < 1e-12 && x.below > 0.0);
    // Shears accumulate from the top.
    assert!((x.forces[0].shear - x.base_shear).abs() < 1e-9 * x.base_shear);
    // Minimum loads: 16 psf on 18 m × (17.5 − 1.75) m.
    let fmin = keystone_loads::wind::asce7::tables::MINIMUM_WALL_PRESSURE * 18.0 * 15.75;
    assert!((x.minimum_shear() - fmin).abs() < 1e-9 * fmin);
    assert_eq!(out.patterns[12].set, ForceSet::Minimum);

    // Case 2: 75 % with Mt = 0.75·F·0.15·B per storey.
    let l2 = storey_loads(&out, &out.patterns[2]);
    let total: f64 = l2.iter().map(|l| l.force[0]).sum();
    assert!((total - 0.75 * x.base_shear).abs() < 1e-9 * total);
    let mt: f64 = l2.iter().map(|l| l.torsion).sum();
    assert!((mt - 0.75 * x.base_shear * 0.15 * 18.0).abs() < 1e-9 * mt.abs());
    // Case 4: 56.3 % both ways, both torsional parts adding up.
    let l4 = storey_loads(&out, &out.patterns[8]);
    let mt4: f64 = l4.iter().map(|l| l.torsion).sum();
    assert!((mt4 - 0.563 * 0.15 * 18.0 * (x.base_shear + y.base_shear)).abs() < 1e-9 * mt4);
    check_reactions(&m, &out, &applied);
    assert!(out.trace_lines().iter().any(|l| l.contains("[Fig. 27.3-1]")));
}

#[test]
fn en1991_with_torsion_and_regeneration() {
    let mut m = building();
    let p = En1991Wind { vb0: 26.0, terrain: TerrainCategory::III, ..Default::default() };
    let def = WindLoads::new(WindCode::En1991_1_4(p.clone()));
    let (out, first) = wind::generate(&mut m, &def).unwrap();
    let names: Vec<&str> = first.patterns.iter().map(|&p| m.patterns[p].name.as_str()).collect();
    assert_eq!(names, ["WX", "WY", "WX+T", "WX-T", "WY+T", "WY-T"]);
    let x = out.direction(Direction::X).unwrap();
    // h = 17.5 m, b = d = 18 m: h ≤ b, so ze = h everywhere; h/d = 0.972:
    // cpe,D = 0.7 + 0.1·(0.972 − 0.25)/0.75, cpe,E = −0.3 − 0.2·(0.972 − 0.25)/0.75, ψ = 0.85.
    let hd = 17.5 / 18.0;
    let cd = 0.7 + 0.1 * (hd - 0.25) / 0.75;
    let ce = -0.3 - 0.2 * (hd - 0.25) / 0.75;
    let qp = keystone_loads::wind::en1991_1_4::profile::profile(&p, 17.5).qp;
    let total = 0.85 * (cd - ce) * qp * 18.0 * (17.5 - 1.75);
    assert!((x.base_shear - total).abs() < 1e-9 * total, "{} vs {total}", x.base_shear);
    assert!(x.forces.iter().all(|f| (f.q_windward - qp).abs() < 1e-9 * qp));
    // Torsion, Figure 7.1: zone D triangular (half its force, at b/6 from
    // the middle), zone E uniform, no correlation factor.
    let we_d = qp * cd;
    let we_e = qp * ce;
    let wall = 18.0 * (17.5 - 1.75);
    let l = storey_loads(&out, &out.patterns[3]);
    let ft: f64 = l.iter().map(|l| l.force[0]).sum();
    assert!((ft - (0.5 * we_d - we_e) * wall).abs() < 1e-9 * ft);
    let mt: f64 = l.iter().map(|l| l.torsion).sum();
    assert!((mt + 0.5 * we_d * wall * 18.0 / 6.0).abs() < 1e-9 * mt.abs());
    check_reactions(&m, &out, &first);

    // Regenerating with other inputs keeps the ids and replaces the loads;
    // a combination of a generated case survives.
    let combo = m.add_combo("USER", ComboType::LinearAdd, &[(ResultSource::Case(first.cases[0]), 1.0)]);
    let loads_before = m.joint_loads.len();
    let def2 = WindLoads::new(WindCode::En1991_1_4(En1991Wind { vb0: 30.0, ..p.clone() }));
    let (out2, second) = wind::generate(&mut m, &def2).unwrap();
    assert_eq!(second.patterns, first.patterns);
    assert_eq!(second.cases, first.cases);
    assert_eq!(second.new_patterns + second.new_cases, 0);
    assert_eq!(m.joint_loads.len(), loads_before);
    assert!(out2.direction(Direction::X).unwrap().base_shear > x.base_shear);
    assert_eq!(m.combos[combo].items.len(), 1);
    // A renamed pattern is still found by position.
    m.patterns[first.patterns[0]].name = "MY WIND".into();
    let (_, third) = wind::generate(&mut m, &def2).unwrap();
    assert_eq!(third.patterns, first.patterns);
    // Torsion off: two patterns, the others removed (WY is reused by name;
    // the renamed X pattern is replaced, its case "WX" is reused by name).
    let def3 = WindLoads::new(WindCode::En1991_1_4(En1991Wind { torsion: false, ..p }));
    let (out3, fourth) = wind::generate(&mut m, &def3).unwrap();
    assert_eq!(fourth.patterns.len(), 2);
    assert_eq!((fourth.removed_patterns, fourth.removed_cases), (5, 4));
    assert_eq!(fourth.cases[0], first.cases[0]);
    check_reactions(&m, &out3, &fourth);
    assert!(m.validate().iter().all(|i| i.severity != Severity::Error));
    // Switching the code to ASCE 7 replaces the EN patterns.
    let (_, fifth) = wind::generate(&mut m, &WindLoads::new(WindCode::Asce7_22(Asce7Wind { cases: [true, false, false, false], minimum: false, ..Default::default() }))).unwrap();
    assert_eq!(fifth.patterns.len(), 2);
    let (p, c) = wind::remove(&mut m);
    assert_eq!((p, c), (2, 2));
    assert!(m.wind.is_none());
    assert!(m.patterns.values().all(|p| p.kind != PatternType::Wind));
}

#[test]
fn seismic_and_wind_coexist() {
    use keystone_core::seismic::*;
    let mut m = building();
    let (_, s) = keystone_loads::seismic::generate(&mut m, &SeismicLoads::new(SeismicCode::Asce7_22(Asce7Elf::default())), None).unwrap();
    let (_, w) = wind::generate(&mut m, &WindLoads::new(WindCode::Asce7_22(Asce7Wind::default()))).unwrap();
    // Each generator only touches its own patterns.
    let (_, w2) = wind::generate(&mut m, &WindLoads::new(WindCode::Asce7_22(Asce7Wind { v: 40.0, ..Default::default() }))).unwrap();
    assert_eq!(w.patterns, w2.patterns);
    assert!(s.patterns.iter().all(|&p| m.patterns.contains(p)));
    wind::remove(&mut m);
    assert!(s.patterns.iter().all(|&p| m.patterns.contains(p)));
    assert!(m.seismic.is_some());
}

#[test]
fn planar_frame_needs_a_width() {
    let mut m = templates::portal_frame_2d(2, 6.0, 3, 3.5);
    let mut def = WindLoads::new(WindCode::Asce7_22(Asce7Wind::default()));
    def.directions = [true, false];
    let e = wind::compute(&m, &def).unwrap_err();
    assert!(e.contains("give the plan dimensions"), "{e}");
    def.plan = Some([10.0, 6.0]);
    let out = wind::compute(&m, &def).unwrap();
    let x = out.direction(Direction::X).unwrap();
    assert!(x.forces.iter().all(|f| f.width == 6.0));
    // The definition generates loads that the planar frame takes (no torsion
    // cases are applied without a rotation dof: a note says so).
    def.code = WindCode::Asce7_22(Asce7Wind { cases: [true, false, false, false], minimum: false, ..Default::default() });
    let (out, applied) = wind::generate(&mut m, &def).unwrap();
    assert!(applied.notes.is_empty(), "{:?}", applied.notes);
    let results = keystone_solver::analyze(&m).unwrap();
    let r = base_reaction(&results, applied.cases[0]);
    let v = out.direction(Direction::X).unwrap().base_shear;
    assert!((r[0] + v).abs() < 1e-6 * v);
}
