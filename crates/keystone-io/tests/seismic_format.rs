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
