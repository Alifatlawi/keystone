//! End to end on the `verification/building.ksm` model: generate the
//! equivalent lateral forces, analyse, and check that the base reactions of
//! every generated case equal the base shear and the torsional moments.

use keystone_core::seismic::*;
use keystone_core::*;
use keystone_loads::seismic::{self, Direction};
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

fn asce_def(torsion: TorsionMode) -> SeismicLoads {
    let p = Asce7Elf { sds: 1.0, sd1: 0.6, s1: 0.6, r: 8.0, system: Asce7PeriodSystem::SteelMomentFrame, ..Default::default() };
    let mut def = SeismicLoads::new(SeismicCode::Asce7_22(p));
    def.torsion = torsion;
    def
}

#[test]
fn base_reactions_equal_the_base_shear() {
    let mut m = building();
    let def = asce_def(TorsionMode::InPatterns);
    let (out, applied) = seismic::generate(&mut m, &def, None).unwrap();
    assert_eq!(out.storeys.storeys.len(), 5);
    assert_eq!(applied.patterns.len(), 4);
    assert_eq!(applied.cases.len(), 4);
    assert_eq!(applied.new_patterns, 4);
    let names: Vec<&str> = applied.cases.iter().map(|&c| m.cases[c].name.as_str()).collect();
    assert_eq!(names, ["EQX+e", "EQX-e", "EQY+e", "EQY-e"]);
    assert!(applied.patterns.iter().all(|&p| m.patterns[p].kind == PatternType::Quake));
    assert!(m.seismic.as_ref().unwrap().is_generated_pattern(applied.patterns[0]));
    // Seismic weight is the mass source weight above the base.
    let masses = keystone_solver::joint_masses(&m).unwrap();
    let above: f64 = masses.iter().filter(|(j, _)| m.joints[*j].position[2] > 0.0).map(|(_, v)| v[0]).sum();
    let x = out.direction(Direction::X).unwrap();
    assert!((x.weight - above * GRAVITY).abs() < 1e-6 * x.weight);

    let results = keystone_solver::analyze(&m).unwrap();
    for (k, &case) in applied.cases.iter().enumerate() {
        let d = if k < 2 { Direction::X } else { Direction::Y };
        let r = out.direction(d).unwrap();
        let reaction = base_reaction(&results, case);
        let i = d.index();
        assert!((reaction[i] + r.base_shear).abs() < 1e-6 * r.base_shear, "case {k}: {} vs {}", reaction[i], r.base_shear);
        assert!(reaction[1 - i].abs() < 1e-6 * r.base_shear);
        assert!(reaction[2].abs() < 1e-6 * r.base_shear);
        // Torsion about the centre of mass: the reaction moment Mz about the
        // origin is −Σ (moment of the storey forces at the centre of mass) − ΣMt.
        let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
        let mut mz = 0.0;
        for f in &r.forces {
            let cm = out.storeys.storeys[f.storey].centre_of_mass[i];
            mz += match d {
                Direction::X => -cm[1] * f.force - sign * f.torsion,
                Direction::Y => cm[0] * f.force + sign * f.torsion,
            };
        }
        assert!((reaction[5] + mz).abs() < 1e-6 * r.overturning, "case {k}: Mz {} vs {}", reaction[5], -mz);
        // Overturning about the base: My (X forces) or Mx (Y forces).
        let ot = if d == Direction::X { -reaction[4] } else { reaction[3] };
        assert!((ot - r.overturning).abs() < 1e-6 * r.overturning, "case {k}: overturning {ot} vs {}", r.overturning);
    }

    // Indicators: a symmetric frame has no soft storey; the ±5 % torsion gives
    // a modest end-drift ratio.
    let ind = seismic::indicators(&m, &out, &results).unwrap();
    assert_eq!(ind.rows.len(), 10);
    for row in &ind.rows {
        let t = row.torsion_ratio.unwrap();
        assert!(t > 1.0 && t < 1.2, "{} {:?}: {t}", row.storey, row.direction);
        assert!(row.stiffness.unwrap() > 0.0);
    }
    assert!(ind.notes.iter().all(|n| !n.contains("soft storey")), "{:?}", ind.notes);
    assert!(ind.notes.last().unwrap().contains("not code checks"));
}

#[test]
fn separate_torsion_patterns_and_regeneration() {
    let mut m = building();
    let def = asce_def(TorsionMode::SeparatePatterns);
    let (out, first) = seismic::generate(&mut m, &def, None).unwrap();
    let names: Vec<&str> = first.patterns.iter().map(|&p| m.patterns[p].name.as_str()).collect();
    assert_eq!(names, ["EQX", "EQX-T", "EQY", "EQY-T"]);
    let results = keystone_solver::analyze(&m).unwrap();
    // The cases EQX±e = EQX ± EQX-T: equal shear, opposite torsion.
    let x = out.direction(Direction::X).unwrap();
    let plus = base_reaction(&results, first.cases[0]);
    let minus = base_reaction(&results, first.cases[1]);
    assert!((plus[0] + x.base_shear).abs() < 1e-6 * x.base_shear);
    assert!((minus[0] + x.base_shear).abs() < 1e-6 * x.base_shear);
    let torsion: f64 = x.forces.iter().map(|f| f.torsion).sum();
    // X forces at +eY give Mz = −ΣFx·e, so the reactions differ by 2·ΣMt.
    assert!(((plus[5] - minus[5]) - 2.0 * torsion).abs() < 1e-6 * torsion);

    // Regenerating with other inputs keeps the pattern and case ids and
    // replaces the loads; a combination that uses a generated case survives.
    let combo = m.add_combo("USER", ComboType::LinearAdd, &[(ResultSource::Case(first.cases[0]), 1.0)]);
    let loads_before = m.joint_loads.len();
    let mut def2 = def.clone();
    if let SeismicCode::Asce7_22(p) = &mut def2.code {
        p.sds = 0.5;
    }
    let (out2, second) = seismic::generate(&mut m, &def2, None).unwrap();
    assert_eq!(second.patterns, first.patterns);
    assert_eq!(second.cases, first.cases);
    assert_eq!(second.new_patterns + second.new_cases, 0);
    assert_eq!(m.joint_loads.len(), loads_before);
    assert!(out2.direction(Direction::X).unwrap().base_shear < x.base_shear);
    assert_eq!(m.combos[combo].items.len(), 1);
    // Renaming a generated pattern does not orphan it.
    m.patterns[first.patterns[0]].name = "MY EQX".into();
    let (_, third) = seismic::generate(&mut m, &def2, None).unwrap();
    assert_eq!(third.patterns, first.patterns);

    // Switching torsion off removes the torsion patterns and the ±e cases.
    let mut def3 = def2.clone();
    def3.torsion = TorsionMode::None;
    let (_, fourth) = seismic::generate(&mut m, &def3, None).unwrap();
    assert_eq!(fourth.patterns.len(), 2);
    assert_eq!(fourth.cases.len(), 2);
    // EQY is reused by name; the renamed X pattern and both torsion patterns go.
    assert_eq!((fourth.removed_patterns, fourth.removed_cases), (3, 4));
    assert!(m.validate().iter().all(|i| i.severity != Severity::Error));
    // Removing deletes everything generated.
    let (p, c) = seismic::remove(&mut m);
    assert_eq!((p, c), (2, 2));
    assert!(m.seismic.is_none());
    assert!(m.patterns.values().all(|p| p.kind != PatternType::Quake));
}

#[test]
fn modal_period_and_en1998_mode_shape() {
    let mut m = building();
    let modal = m.cases.find("MODAL").unwrap();
    let results = keystone_solver::analyze(&m).unwrap();
    // ASCE: the modal period is bounded by Cu·Ta.
    let p = Asce7Elf { period: PeriodSource::Modal { case: modal }, system: Asce7PeriodSystem::SteelMomentFrame, ..Default::default() };
    let def = SeismicLoads::new(SeismicCode::Asce7_22(p));
    let out = seismic::compute(&m, &def, Some(&results)).unwrap();
    let ta = out.parameters.find("Ta").unwrap();
    let cu = out.parameters.find("Cu").unwrap();
    for r in &out.directions {
        let tc = r.trace.find("Tc").expect("modal period traced");
        assert!(r.period >= ta - 1e-12 && r.period <= cu * ta + 1e-12);
        assert_eq!(r.period, tc.clamp(ta, cu * ta));
    }
    // Without results the approximate period is used, with a note.
    let out = seismic::compute(&m, &def, None).unwrap();
    assert_eq!(out.directions[0].period, ta);

    // EN 1998: T1 from the modal case, forces by the mode shape.
    let p = En1998Lf {
        agr: 0.2,
        period: PeriodSource::Modal { case: modal },
        distribution: En1998Distribution::ModeShape { case: modal },
        ..Default::default()
    };
    let def = SeismicLoads::new(SeismicCode::En1998_1(p.clone()));
    let shape = seismic::compute(&m, &def, Some(&results)).unwrap();
    let heights = seismic::compute(&m, &SeismicLoads::new(SeismicCode::En1998_1(En1998Lf { distribution: En1998Distribution::Heights, ..p })), Some(&results)).unwrap();
    for (a, b) in shape.directions.iter().zip(&heights.directions) {
        assert_eq!(a.base_shear, b.base_shear);
        assert!(a.trace.steps.iter().any(|s| matches!(s, seismic::TraceStep::Note(t) if t.contains("(4.10)"))));
        // A moment frame's first mode is not linear: the roof force differs.
        assert!((a.forces[4].force - b.forces[4].force).abs() > 0.05 * a.forces[4].force);
        let total: f64 = a.forces.iter().map(|f| f.force).sum();
        assert!((total - a.base_shear).abs() < 1e-9 * a.base_shear);
    }
    // Generated EN loads give base reactions equal to Fb.
    let (out, applied) = seismic::generate(&mut m, &def, Some(&results)).unwrap();
    let results = keystone_solver::analyze(&m).unwrap();
    let fb = out.direction(Direction::Y).unwrap().base_shear;
    let r = base_reaction(&results, applied.cases[2]);
    assert!((r[1] + fb).abs() < 1e-6 * fb);
    assert!(out.trace_lines().iter().any(|l| l.contains("[4.5]")));
}
