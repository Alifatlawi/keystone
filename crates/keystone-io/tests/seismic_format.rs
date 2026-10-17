//! The seismic load definition is an additive part of the `.ksm` format:
//! saved with the model when present, absent (and the file unchanged)
//! otherwise.

use keystone_core::seismic::*;
use keystone_core::templates::space_frame;

#[test]
fn seismic_definition_round_trips() {
    let mut m = space_frame(1, 6.0, 1, 5.0, 2, 3.5);
    let without = keystone_io::to_string(&m).unwrap();
    assert!(!without.contains("\"seismic\""));
    let (p, c) = m.add_pattern_with_case("EQX", keystone_core::PatternType::Quake, 0.0);
    let mut def = SeismicLoads::new(SeismicCode::Asce7_22(Asce7Elf {
        risk: RiskCategory::III,
        system: Asce7PeriodSystem::User { ct: 0.05, x: 0.8 },
        period: PeriodSource::User { tx: 0.8, ty: 0.9 },
        ..Default::default()
    }));
    def.levels = LevelSource::User(vec![3.5, 7.0]);
    def.base_elevation = Some(0.0);
    def.torsion = TorsionMode::SeparatePatterns;
    def.patterns = vec![p];
    def.cases = vec![c];
    m.seismic = Some(def);
    let text = keystone_io::to_string(&m).unwrap();
    let back = keystone_io::from_str(&text).unwrap();
    assert_eq!(back, m);
    let mut en = m.clone();
    en.seismic.as_mut().unwrap().code = SeismicCode::En1998_1(En1998Lf { distribution: En1998Distribution::ModeShape { case: c }, ..Default::default() });
    assert_eq!(keystone_io::from_str(&keystone_io::to_string(&en).unwrap()).unwrap(), en);
}

#[test]
fn seismic_options_round_trip_and_stay_out_of_old_files() {
    let mut m = space_frame(1, 6.0, 1, 5.0, 2, 3.5);
    m.seismic = Some(SeismicLoads::new(SeismicCode::Asce7_22(Asce7Elf::default())));
    let plain = keystone_io::to_string(&m).unwrap();
    for key in ["walls", "sds_cap", "amplify_torsion", "\"ax\"", "orthogonal", "\"delta\""] {
        assert!(!plain.contains(key), "{key} written for a default definition");
    }
    let s = m.seismic.as_mut().unwrap();
    s.orthogonal = true;
    s.code = SeismicCode::Asce7_22(Asce7Elf {
        system: Asce7PeriodSystem::ShearWalls,
        walls: ShearWalls { base_area: 300.0, walls: vec![ShearWall { area: 1.2, length: 6.0, direction: 1 }] },
        sds_cap: true,
        amplify_torsion: true,
        ax: vec![[1.2, 1.0], [1.5, 1.1]],
        ..Default::default()
    });
    assert_eq!(keystone_io::from_str(&keystone_io::to_string(&m).unwrap()).unwrap(), m);
    m.seismic.as_mut().unwrap().code = SeismicCode::En1998_1(En1998Lf {
        system: En1998PeriodSystem::ShearWalls,
        walls: vec![En1998Wall { area: 2.0, length: 5.0, direction: 0 }],
        delta: Some(DeltaFactor { x: [3.0, 4.0], le: [10.0, 12.0], planar: true }),
        ..Default::default()
    });
    assert_eq!(keystone_io::from_str(&keystone_io::to_string(&m).unwrap()).unwrap(), m);
}

#[test]
fn second_pass_options_round_trip_and_stay_out_of_old_files() {
    let mut m = space_frame(1, 6.0, 1, 5.0, 2, 3.5);
    m.seismic = Some(SeismicLoads::new(SeismicCode::Asce7_22(Asce7Elf::default())));
    let plain = keystone_io::to_string(&m).unwrap();
    for key in ["cs_method", "strength", "TopDisplacement"] {
        assert!(!plain.contains(key), "{key} written for a default definition");
    }
    // A file written before the options existed loads with the defaults.
    let back = keystone_io::from_str(&plain).unwrap();
    let Some(SeismicCode::Asce7_22(p)) = back.seismic.as_ref().map(|s| &s.code) else { panic!("ASCE 7") };
    assert!(p.cs_method.is_two_period() && p.strength.is_empty());
    m.seismic.as_mut().unwrap().code = SeismicCode::Asce7_22(Asce7Elf {
        cs_method: CsMethod::MultiPeriod(MultiPeriodSpectrum { points: vec![[0.0, 0.5], [0.2, 1.2], [10.0, 0.02]], mcer: true }),
        strength: vec![LateralStrength { direction: 0, position: 2.5, strength: 2.0e6, storey: None }],
        ..Default::default()
    });
    assert_eq!(keystone_io::from_str(&keystone_io::to_string(&m).unwrap()).unwrap(), m);
    m.seismic.as_mut().unwrap().code = SeismicCode::En1998_1(En1998Lf { system: En1998PeriodSystem::TopDisplacement { d: Some([0.03, 0.04]) }, ..Default::default() });
    assert_eq!(keystone_io::from_str(&keystone_io::to_string(&m).unwrap()).unwrap(), m);
}
