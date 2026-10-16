//! The seismic load commands: one undoable step, modal periods from the
//! session's results, regeneration in place and removal.

use keystone_core::seismic::*;
use keystone_core::PatternType;
use keystone_session::Session;
use std::path::PathBuf;

fn building() -> Session {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/building.ksm");
    Session::open(path).unwrap()
}

#[test]
fn generate_seismic_loads_is_one_undo_step() {
    let mut s = building();
    let modal = s.model.cases.find("MODAL").unwrap();
    s.analyze().unwrap();
    let p = Asce7Elf { period: PeriodSource::Modal { case: modal }, system: Asce7PeriodSystem::SteelMomentFrame, ..Default::default() };
    let def = SeismicLoads::new(SeismicCode::Asce7_22(p));
    // The preview does not change the model.
    let preview = s.preview_seismic_loads(&def).unwrap();
    assert!(s.model.seismic.is_none() && s.results.is_some());
    let patterns = s.model.patterns.len();
    let steps = s.history().descriptions.len();
    let g = s.generate_seismic_loads(&def).unwrap();
    let changed = g.changed.expect("model changed");
    assert!(changed.results_cleared);
    assert!(changed.description.starts_with("Generated seismic loads (ASCE 7-22"), "{}", changed.description);
    // The modal period (read before the results were cleared) was used.
    assert_eq!(g.outcome.directions[0].period, preview.directions[0].period);
    assert!(g.outcome.directions[0].trace.find("Tc").is_some());
    assert_eq!(s.model.patterns.len(), patterns + 4);
    assert_eq!(s.history().descriptions.len(), steps + 1);
    assert!(s.dirty);
    // Regenerating with the same inputs and results changes nothing (no new undo step).
    s.analyze().unwrap();
    let again = s.generate_seismic_loads(&def).unwrap();
    assert!(again.changed.is_none());
    // Undo removes everything in one step.
    s.undo().unwrap();
    assert!(s.model.seismic.is_none());
    assert_eq!(s.model.patterns.len(), patterns);
    s.redo().unwrap();
    assert_eq!(s.model.patterns.values().filter(|p| p.kind == PatternType::Quake).count(), 4);
    let removed = s.remove_seismic_loads().unwrap();
    assert!(removed.description.contains("4 pattern(s), 4 case(s)"), "{}", removed.description);
    assert!(s.remove_seismic_loads().is_none());
}

#[test]
fn seismic_errors_are_reported() {
    let mut s = building();
    let mut def = SeismicLoads::new(SeismicCode::Asce7_22(Asce7Elf::default()));
    def.directions = [false, false];
    let e = s.generate_seismic_loads(&def).unwrap_err();
    assert!(e.0.contains("No direction"), "{e}");
    def.directions = [true, true];
    def.levels = LevelSource::User(vec![-5.0]);
    assert!(s.generate_seismic_loads(&def).unwrap_err().0.contains("No storey level"));
}
