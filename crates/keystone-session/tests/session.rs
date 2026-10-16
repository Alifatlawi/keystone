//! Session-level behaviour shared by every front end: undoable edits, the
//! dirty flag, commands, and analysis followed by design.

use keystone_core::{restraint, templates};
use keystone_session::design::{DesignError, DesignKind, DesignPoll, DesignStart};
use keystone_session::{CommandError, Session};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn portal() -> Session {
    Session::new(templates::portal_frame_2d(2, 6.0, 2, 3.5))
}

fn verification_model(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification").join(name)
}

fn first_x(s: &Session) -> f64 {
    s.model.joints.values().next().unwrap().position[0]
}

#[test]
fn session_undo_redo_of_an_edit() {
    let mut s = portal();
    let x0 = first_x(&s);
    let j = s.model.joints.first_id().unwrap();
    let c = s.edit("Moved joint", |m| m.joints[j].position[0] += 2.0).expect("a change");
    assert_eq!(c.description, "Moved joint");
    assert!(!c.results_cleared);
    assert_eq!(first_x(&s), x0 + 2.0);
    assert_eq!(s.history().descriptions, ["Initial model", "Moved joint"]);

    let c = s.undo().expect("undone");
    assert_eq!(c.description, "Undo: Moved joint");
    assert_eq!(first_x(&s), x0);
    assert!(!s.can_undo() && s.can_redo());
    assert!(s.undo().is_none(), "nothing left to undo");

    let c = s.redo().expect("redone");
    assert_eq!(c.description, "Redo: Moved joint");
    assert_eq!(first_x(&s), x0 + 2.0);

    // An edit that changes nothing records nothing.
    assert!(s.edit("Nothing", |_| {}).is_none());
    assert_eq!(s.history().current, 1);
}

#[test]
fn session_dirty_flag_follows_edits_and_saves() {
    let mut s = portal();
    assert!(!s.dirty);
    s.selection.joints = s.model.joints.ids().take(2).collect();
    let joints = s.selection.joints.clone();
    s.assign_restraint(&joints, restraint::PINNED, "pinned supports").expect("a change");
    assert!(s.dirty);
    assert_eq!(s.history().descriptions[1], "Assigned pinned supports to 2 joint(s)");

    let dir = std::env::temp_dir().join(format!("keystone-session-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("portal.ksm");
    s.save_as(&path).unwrap();
    assert!(!s.dirty && s.path.as_deref() == Some(path.as_path()));

    let opened = Session::open(&path).unwrap();
    assert!(!opened.dirty);
    assert_eq!(opened.model, s.model);
    assert_eq!(opened.history().descriptions, ["Opened portal.ksm"]);
    assert_eq!(opened.display_name(), "portal.ksm");
    std::fs::remove_dir_all(&dir).unwrap();

    // Display units mark the model changed without an undo step.
    let steps = s.history().descriptions.len();
    s.set_units(keystone_core::UnitSystem::N_MM_C);
    assert!(s.dirty);
    assert_eq!(s.history().descriptions.len(), steps);
}

#[test]
fn session_edit_clears_results_and_selection_of_deleted_objects() {
    let mut s = portal();
    s.analyze().expect("analysis");
    assert!(s.results.is_some());
    let f = s.model.frames.first_id().unwrap();
    s.selection.frames.insert(f);
    let c = s.delete_selection().expect("a change");
    assert_eq!(c.description, "Deleted 1 object(s)");
    assert!(c.results_cleared && s.results.is_none());
    assert!(s.selection.is_empty() && !s.model.frames.contains(f));
}

#[test]
fn session_commands_refuse_with_reasons() {
    let mut s = portal();
    let none = Default::default();
    assert_eq!(
        s.dissolve_member_sets(&none),
        Err(CommandError("None of the selected frames is in a member set".into()))
    );
    let tiny = [[0.0, 0.0, 0.0], [1e-9, 0.0, 0.0], [0.0, 1e-9, 0.0]];
    let shell = s.model.shell_sections.first_id();
    if let Some(shell) = shell {
        assert!(s.add_area(&tiny, shell).is_err());
    }
    assert!(!s.dirty, "refused commands change nothing");
}

#[test]
fn session_analysis_then_design() {
    let mut s = Session::open(verification_model("portal.ksm")).expect("verification model");
    assert_eq!(s.run_design(DesignKind::Steel).err(), Some(DesignError::NotAnalysed));
    let results = s.analyze().expect("analysis");
    assert!(results.stats.equations > 0);

    let run = s.run_design(DesignKind::Steel).expect("steel design");
    assert_eq!(run.code, "AISC 360-16 LRFD");
    let (pass, over, _) = run.counts();
    assert_eq!((pass, over), (28, 0));
    assert!(s.valid_run(DesignKind::Steel).is_some());
    // The same checks as the engine gives directly.
    let direct = keystone_design::check_steel_model(&s.model, &results, &s.design.settings.steel_sources(&s.model), &s.design.settings.steel);
    let rows = keystone_design::common::member_rows::steel_rows(&direct);
    assert_eq!(s.valid_run(DesignKind::Steel).unwrap().rows.len(), rows.len());
    assert_eq!(s.run_design(DesignKind::Concrete).err(), Some(DesignError::NoMembers));

    // Serviceability results belong to the analysis they used.
    let inputs = s.design.settings.service.deflection_or_default(&s.model);
    assert_eq!(s.check_deflections(&inputs).expect("deflections").len(), 12);
    assert!(s.deflections().is_some());

    // An edit invalidates the results and with them the design.
    let j = s.model.joints.first_id().unwrap();
    s.edit("Moved joint", |m| m.joints[j].position[2] += 0.1);
    assert!(s.valid_run(DesignKind::Steel).is_none() && s.deflections().is_none());
}

#[test]
fn session_design_rebuilds_records_identical_to_a_full_run() {
    let mut designed = 0;
    for file in ["portal.ksm", "building.ksm", "slab.ksm"] {
        let mut s = Session::open(verification_model(file)).expect("verification model");
        let results = s.analyze().expect("analysis");
        for kind in DesignKind::ALL {
            if s.run_design(kind).is_err() {
                continue;
            }
            let run = s.valid_run(kind).unwrap();
            let settings = &s.design.settings;
            // The engine's run with every record kept.
            let records: Vec<Option<keystone_design::common::trace::CheckTrace>> = match kind {
                DesignKind::Steel => {
                    let full = keystone_design::check_steel_model(&s.model, &results, &run.sources, &settings.steel);
                    (0..full.len()).map(|k| full.trace(k).cloned()).collect()
                }
                DesignKind::Concrete => {
                    let full = keystone_design::design_concrete_model(
                        &s.model,
                        &results,
                        &run.sources,
                        settings.concrete_edition(),
                        &settings.concrete,
                    );
                    (0..full.len()).map(|k| full.trace(k).cloned()).collect()
                }
            };
            assert_eq!(records.len(), run.rows.len());
            for (row, kept) in run.rows.iter().zip(&records) {
                let rebuilt = run.trace(&s.model, &results, row.frame).map(|t| t.into_owned());
                assert_eq!(&rebuilt, kept, "{file} {kind:?} frame {}", row.frame_name);
                designed += kept.is_some() as usize;
            }
        }
    }
    assert!(designed > 40, "{designed} records compared");
}

#[test]
fn session_background_analysis_and_design() {
    let mut s = Session::open(verification_model("portal.ksm")).expect("verification model");
    // Without results the design waits for an analysis it starts itself.
    assert_eq!(s.start_design(DesignKind::Steel, || {}), DesignStart::WaitingForAnalysis);
    assert!(s.is_analysing());
    assert_eq!(s.design.busy_with(), Some(DesignKind::Steel));
    let t0 = Instant::now();
    let kind = loop {
        assert!(t0.elapsed() < Duration::from_secs(120), "analysis did not finish");
        if let Some(r) = s.poll_analysis() {
            r.expect("analysis");
        }
        if let Some(kind) = s.design_to_start() {
            break kind;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(s.start_design(kind, || {}), DesignStart::Started { members: 28 });
    assert_eq!(s.start_design(kind, || {}), DesignStart::Refused(DesignError::Busy));
    loop {
        assert!(t0.elapsed() < Duration::from_secs(120), "design did not finish");
        match s.poll_design() {
            DesignPoll::Finished { kind, .. } => {
                assert_eq!(kind, DesignKind::Steel);
                break;
            }
            DesignPoll::Running => std::thread::sleep(Duration::from_millis(5)),
            other => panic!("unexpected {other:?}"),
        }
    }
    assert!(s.design.busy_with().is_none());
    assert_eq!(s.valid_run(DesignKind::Steel).map(|r| r.rows.len()), Some(28));
}

#[test]
fn session_workspace_is_saved_with_the_model() {
    let mut s = portal();
    assert!(!s.set_workspace(None), "no workspace is no change");
    assert!(!s.dirty);
    let ws = serde_json::json!({ "views": [{ "name": "Front" }] });
    assert!(s.set_workspace(Some(ws.clone())));
    assert!(s.dirty, "a workspace change is an unsaved change");
    let dir = std::env::temp_dir().join(format!("keystone-session-ws-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("portal.ksm");
    s.save_as(&path).unwrap();
    assert!(!s.dirty);
    let opened = Session::open(&path).unwrap();
    assert_eq!(opened.workspace, Some(ws));
    assert_eq!(opened.model, s.model);
    // A file without a workspace opens and writes without one.
    let plain = Session::open(verification_model("portal.ksm")).unwrap();
    assert!(plain.workspace.is_none());
    assert!(!plain.to_document_string().unwrap().contains("workspace"));
    let _ = std::fs::remove_dir_all(&dir);
}
