//! The wind load commands: one undoable step, regeneration in place,
//! removal and the saved file.

use keystone_core::wind::*;
use keystone_core::PatternType;
use keystone_session::Session;
use std::path::PathBuf;

fn building() -> Session {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/building.ksm");
    Session::open(path).unwrap()
}

#[test]
fn generate_wind_loads_is_one_undo_step() {
    let mut s = building();
    let def = WindLoads::new(WindCode::Asce7_22(Asce7Wind::default()));
    // The preview does not change the model.
    let preview = s.preview_wind_loads(&def).unwrap();
    assert!(s.model.wind.is_none());
    assert_eq!(preview.patterns.len(), 14);
    let patterns = s.model.patterns.len();
    let cases = s.model.cases.len();
    let steps = s.history().descriptions.len();
    let g = s.generate_wind_loads(&def).unwrap();
    let changed = g.changed.expect("model changed");
    assert!(changed.description.starts_with("Generated wind loads (ASCE 7-22"), "{}", changed.description);
    assert_eq!(s.model.patterns.len(), patterns + 14);
    assert_eq!(s.model.cases.len(), cases + 14);
    assert_eq!(s.history().descriptions.len(), steps + 1);
    assert!(s.dirty);
    // Regenerating with the same inputs changes nothing (no new undo step).
    assert!(s.generate_wind_loads(&def).unwrap().changed.is_none());
    // Other inputs: same patterns, new loads, one more step.
    let mut faster = def.clone();
    faster.code = WindCode::Asce7_22(Asce7Wind { v: 60.0, ..Default::default() });
    let ids = s.model.wind.as_ref().unwrap().patterns.clone();
    let g2 = s.generate_wind_loads(&faster).unwrap();
    assert!(g2.changed.is_some());
    assert_eq!(s.model.wind.as_ref().unwrap().patterns, ids);
    assert_eq!(s.history().descriptions.len(), steps + 2);
    // Undo twice removes everything.
    s.undo().unwrap();
    s.undo().unwrap();
    assert!(s.model.wind.is_none());
    assert_eq!(s.model.patterns.len(), patterns);
    s.redo().unwrap();
    assert_eq!(s.model.patterns.values().filter(|p| p.kind == PatternType::Wind).count(), 14);
    let removed = s.remove_wind_loads().unwrap();
    assert!(removed.description.contains("14 pattern(s), 14 case(s)"), "{}", removed.description);
    assert!(s.remove_wind_loads().is_none());
}

#[test]
fn wind_definition_survives_save_and_open() {
    let mut s = building();
    let mut def = WindLoads::new(WindCode::En1991_1_4(En1991Wind { vb0: 27.0, terrain: TerrainCategory::III, ..Default::default() }));
    def.prefix = "WE".into();
    s.generate_wind_loads(&def).unwrap();
    let dir = std::env::temp_dir().join(format!("keystone-wind-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("wind.ksm");
    s.save_as(&path).unwrap();
    let back = Session::open(&path).unwrap();
    assert_eq!(back.model.wind, s.model.wind);
    // Joint loads come back to the last bit or so (JSON number parsing).
    assert_eq!(back.model.joint_loads.len(), s.model.joint_loads.len());
    for (a, b) in back.model.joint_loads.iter().zip(s.model.joint_loads.iter()) {
        assert_eq!((a.pattern, a.joint), (b.pattern, b.joint));
        assert!(a.values.iter().zip(&b.values).all(|(x, y)| (x - y).abs() <= 1e-12 * y.abs().max(1.0)));
    }
    let w = back.model.wind.as_ref().unwrap();
    let names: Vec<&str> = w.patterns.iter().map(|&p| back.model.patterns[p].name.as_str()).collect();
    assert_eq!(names, ["WEX", "WEY", "WEX+T", "WEX-T", "WEY+T", "WEY-T"]);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn wind_errors_are_reported() {
    let mut s = building();
    let mut def = WindLoads::new(WindCode::Asce7_22(Asce7Wind::default()));
    def.directions = [false, false];
    let e = s.generate_wind_loads(&def).unwrap_err();
    assert!(e.0.starts_with("Wind loads: No direction"), "{e}");
    def.directions = [true, true];
    def.levels = keystone_core::seismic::LevelSource::User(vec![-5.0]);
    assert!(s.generate_wind_loads(&def).unwrap_err().0.contains("No storey level"));
    def.levels = Default::default();
    def.code = WindCode::Asce7_22(Asce7Wind { v: 0.0, ..Default::default() });
    assert!(s.generate_wind_loads(&def).unwrap_err().0.contains("must be positive"));
}
