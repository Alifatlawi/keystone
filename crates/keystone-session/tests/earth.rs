//! The earth and water pressure commands: one undoable step, regeneration
//! in place, read-only generated loads, Disconnect, removal and the saved
//! file; the analysis of the saved model gives the hand values again
//! (Rankine Ka = 1/3, γ = 18 kN/m³, 3 m: 27 kN/m and 27 kN·m/m).

use keystone_core::earth::*;
use keystone_core::*;
use keystone_session::Session;

/// A 1 m wide wall strip in the XZ plane, Z = 0 … 3, three areas high,
/// fixed at the base (local 3 is −Y).
fn strip() -> (Session, Vec<JointId>) {
    let mut m = Model::new("strip");
    let mat = m.materials.insert(Material {
        name: "C".into(),
        kind: MaterialKind::Other,
        e: 30.0e9,
        nu: 0.2,
        alpha: 1e-5,
        unit_weight: 0.0,
        unit_mass: 0.0,
        fy: 0.0,
        fu: 0.0,
        fc: 0.0,
        grade: None,
    });
    let sec = m.shell_sections.insert(ShellSection::new("W", mat, ShellKind::Shell, 0.3));
    let rows: Vec<[JointId; 2]> = (0..=3).map(|k| [m.add_joint([0.0, 0.0, k as f64]), m.add_joint([1.0, 0.0, k as f64])]).collect();
    for k in 0..3 {
        m.add_area(vec![rows[k][0], rows[k][1], rows[k + 1][1], rows[k + 1][0]], sec);
    }
    for &j in &rows[0] {
        m.joints[j].restraint = restraint::FIXED;
    }
    (Session::new(m), rows[0].to_vec())
}

fn definition(s: &Session, water: Option<f64>) -> EarthPressureLoads {
    let soil = Soil { gamma: 18.0e3, gamma_sub: 8.0e3, phi: 30.0, beta: 0.0, coefficient: EarthCoefficient::Rankine, ground: 3.0, surcharge: 0.0 };
    let set = WallSet { name: "W1".into(), areas: s.model.areas.ids().collect(), side: PressureSide::Negative3, soil: Some(soil), water, gamma_w: 10.0e3 };
    EarthPressureLoads { sets: vec![set], ..Default::default() }
}

#[test]
fn generate_is_one_undo_step_and_regenerates_in_place() {
    let (mut s, _) = strip();
    let def = definition(&s, None);
    let preview = s.preview_earth_pressure(&def).unwrap();
    assert!(s.model.earth.is_none(), "the preview does not change the model");
    assert_eq!(preview.patterns.len(), 1);
    let steps = s.history().descriptions.len();
    let g = s.generate_earth_pressure(&def).unwrap();
    assert_eq!(g.changed.unwrap().description, "Generated earth and water pressure (EARTH)");
    assert_eq!(s.history().descriptions.len(), steps + 1);
    let earth = s.model.patterns.find("EARTH").unwrap();
    assert_eq!(s.model.pattern_owner(earth), Some(LoadOwner::Earth));
    assert_eq!(s.model.load_owners(), vec![LoadOwner::Earth]);
    assert!(LoadOwner::Earth.read_only_reason(&s.model).contains("Define › Earth and water pressure…"));
    // Same inputs: nothing changes. With a water table: EARTH keeps its id,
    // WATER is added, one more step.
    assert!(s.generate_earth_pressure(&def).unwrap().changed.is_none());
    s.generate_earth_pressure(&definition(&s, Some(2.0))).unwrap();
    assert_eq!(s.model.patterns.find("EARTH"), Some(earth));
    assert!(s.model.patterns.find("WATER").is_some());
    assert_eq!(s.model.earth.as_ref().unwrap().cases.len(), 2);
    assert_eq!(s.history().descriptions.len(), steps + 2);
    s.undo().unwrap();
    assert!(s.model.patterns.find("WATER").is_none());
    s.undo().unwrap();
    assert!(s.model.earth.is_none() && s.model.area_loads.is_empty() && s.model.patterns.find("EARTH").is_none());
    s.redo().unwrap();
    s.redo().unwrap();
    let removed = s.remove_earth_pressure().unwrap();
    assert!(removed.description.contains("2 pattern(s), 2 case(s)"), "{}", removed.description);
    assert!(s.model.area_loads.is_empty() && s.remove_earth_pressure().is_none());
}

#[test]
fn disconnect_keeps_the_loads_as_ordinary_ones() {
    let (mut s, _) = strip();
    let def = definition(&s, Some(2.0));
    s.generate_earth_pressure(&def).unwrap();
    let loads = s.model.area_loads.len();
    let (changed, done) = s.disconnect_generated(&[LoadOwner::Earth]).unwrap();
    assert!(changed.is_some());
    assert_eq!((done.patterns, done.cases), (2, 2));
    assert_eq!(s.model.area_loads.len(), loads);
    let earth = s.model.patterns.find("EARTH").unwrap();
    assert_eq!(s.model.pattern_owner(earth), None, "ordinary pattern now");
    assert!(s.model.earth.as_ref().is_some_and(|e| e.patterns.is_empty() && e.sets.len() == 1), "the inputs stay");
    // Generating again makes new patterns beside the disconnected ones.
    s.generate_earth_pressure(&def).unwrap();
    let names: Vec<&str> = s.model.earth.as_ref().unwrap().patterns.iter().map(|&p| s.model.patterns[p].name.as_str()).collect();
    assert_eq!(names, ["EARTH2", "WATER2"]);
    assert_eq!(s.model.pattern_owner(earth), None);
}

#[test]
fn definition_survives_save_and_open_and_analyses_to_the_hand_values() {
    let (mut s, base) = strip();
    s.generate_earth_pressure(&definition(&s, None)).unwrap();
    let dir = std::env::temp_dir().join(format!("keystone-earth-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("earth.ksm");
    s.save_as(&path).unwrap();
    let back = Session::open(&path).unwrap();
    assert_eq!(back.model.earth, s.model.earth);
    assert_eq!(back.model.area_loads.len(), 3);
    for (a, b) in back.model.area_loads.iter().zip(s.model.area_loads.iter()) {
        assert_eq!(a, b, "profile loads come back exactly");
    }
    let r = keystone_solver::analyze(&back.model).unwrap();
    let case = back.model.cases.find("EARTH").unwrap();
    let keystone_solver::CaseResult::Static(st) = &r.cases[&case] else { panic!("static") };
    let (fy, mx) = base.iter().map(|j| st.reactions[j]).fold((0.0, 0.0), |(f, m), v| (f + v[1], m + v[3]));
    assert!((fy - 27.0e3).abs() < 1e-6 && (-mx - 27.0e3).abs() < 1e-6, "{fy} {mx}");
    std::fs::remove_dir_all(&dir).ok();
}
