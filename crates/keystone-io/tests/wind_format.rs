//! The wind load definition is an additive part of the `.ksm` format: saved
//! with the model when present, absent (and the file unchanged) otherwise.

use keystone_core::seismic::LevelSource;
use keystone_core::templates::space_frame;
use keystone_core::wind::*;

#[test]
fn wind_definition_round_trips() {
    let mut m = space_frame(1, 6.0, 1, 5.0, 2, 3.5);
    let without = keystone_io::to_string(&m).unwrap();
    assert!(!without.contains("\"wind\""));
    let (p, c) = m.add_pattern_with_case("WX", keystone_core::PatternType::Wind, 0.0);
    let mut def = WindLoads::new(WindCode::Asce7_22(Asce7Wind {
        v: 47.0,
        exposure: Exposure::B,
        ke: Some(1.0),
        enclosure: Enclosure::PartiallyEnclosed,
        gust: Asce7Gust::Given(0.9),
        cases: [true, true, false, false],
        minimum: false,
        ..Default::default()
    }));
    def.levels = LevelSource::User(vec![3.5, 7.0]);
    def.base_elevation = Some(0.0);
    def.plan = Some([6.0, 5.0]);
    def.patterns = vec![p];
    def.cases = vec![c];
    m.wind = Some(def);
    let text = keystone_io::to_string(&m).unwrap();
    let back = keystone_io::from_str(&text).unwrap();
    assert_eq!(back, m);
    let mut en = m.clone();
    en.wind.as_mut().unwrap().code = WindCode::En1991_1_4(En1991Wind { terrain: TerrainCategory::Zero, correlation: false, ..Default::default() });
    assert_eq!(keystone_io::from_str(&keystone_io::to_string(&en).unwrap()).unwrap(), en);
}
