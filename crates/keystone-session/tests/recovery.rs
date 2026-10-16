//! Autosave to a recovery file and crash recovery (roadmap item U1).

use keystone_core::templates;
use keystone_session::recovery::{
    self, AutosaveEvent, Recovery, RecoveryCheck, check_recovery, discard_recovery, recovery_path_for, unsaved_recoveries,
};
use keystone_session::Session;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A fresh folder for one test.
fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("keystone-recovery-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A session with autosave on (recovery folder `dir`), the portal saved as `dir/portal.ksm`.
fn saved_portal(dir: &Path) -> Session {
    let mut s = Session::new(templates::portal_frame_2d(2, 6.0, 2, 3.5));
    s.autosave.enabled = true;
    s.autosave.dir = Some(dir.join("untitled"));
    s.save_as(dir.join("portal.ksm")).unwrap();
    s
}

fn move_first_joint(s: &mut Session, dx: f64) {
    let j = s.model.joints.first_id().unwrap();
    s.edit("Moved joint", |m| m.joints[j].position[0] += dx).expect("a change");
}

/// Sets a file's modification time `secs` seconds in the past.
fn age(path: &Path, secs: u64) {
    let f = File::options().write(true).open(path).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(secs)).unwrap();
}

fn found(c: RecoveryCheck) -> Recovery {
    match c {
        RecoveryCheck::Found(r) => *r,
        RecoveryCheck::None => panic!("no recovery file found"),
        RecoveryCheck::Unreadable { message, .. } => panic!("unreadable: {message}"),
    }
}

#[test]
fn recovery_file_location() {
    assert_eq!(recovery_path_for(Path::new("/a/b/portal.ksm")), Path::new("/a/b/.portal.ksm.recovery"));
    let dir = temp_dir("location");
    let mut s = saved_portal(&dir);
    assert_eq!(s.recovery_path().unwrap(), dir.join(".portal.ksm.recovery"));
    s.replace_model(templates::portal_frame_2d(1, 6.0, 1, 3.5), None);
    let p = s.recovery_path().unwrap();
    assert_eq!(p.parent().unwrap(), dir.join("untitled"));
    let name = p.file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.starts_with(&format!("untitled-{}-", std::process::id())) && name.ends_with(".ksm.recovery"), "{name}");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn recovery_written_only_when_dirty_and_at_most_every_interval() {
    let dir = temp_dir("interval");
    let mut s = saved_portal(&dir);
    let file = s.recovery_path().unwrap();
    s.autosave.interval = Duration::ZERO;

    // Nothing to write while the model is saved.
    assert_eq!(s.autosave_due_in(), None);
    assert!(s.autosave_tick().is_none());
    assert!(s.wait_autosave().is_none());
    assert!(!file.exists());

    move_first_joint(&mut s, 1.0);
    assert_eq!(s.autosave_due_in(), Some(Duration::ZERO));
    s.autosave_tick();
    assert_eq!(s.wait_autosave(), Some(AutosaveEvent::Written(file.clone())));
    assert!(file.exists());
    let restored = keystone_io::load_document(&file).unwrap();
    assert_eq!(restored.model, s.model);

    // Written once per change: the next tick has nothing new to write.
    assert_eq!(s.autosave_due_in(), None);
    s.autosave_tick();
    assert!(s.wait_autosave().is_none());

    // With the default interval a new change waits for its turn.
    s.autosave.interval = recovery::DEFAULT_AUTOSAVE_INTERVAL;
    move_first_joint(&mut s, 1.0);
    let due = s.autosave_due_in().expect("a write is pending");
    assert!(due > Duration::from_secs(50), "{due:?}");
    s.autosave_tick();
    assert!(s.wait_autosave().is_none(), "no write before the interval has passed");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn recovery_never_written_without_autosave() {
    // The command line's sessions: autosave stays off.
    let dir = temp_dir("off");
    let mut s = Session::new(templates::portal_frame_2d(2, 6.0, 2, 3.5));
    s.autosave.interval = Duration::ZERO;
    s.autosave.dir = Some(dir.clone());
    s.save_as(dir.join("portal.ksm")).unwrap();
    move_first_joint(&mut s, 1.0);
    assert_eq!(s.autosave_due_in(), None);
    s.autosave_tick();
    assert!(s.wait_autosave().is_none());
    let files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(files, ["portal.ksm"]);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn recovery_restored_after_a_crash() {
    let dir = temp_dir("crash");
    let model_file = dir.join("portal.ksm");
    let mut s = saved_portal(&dir);
    move_first_joint(&mut s, 2.5);
    let edited = s.model.clone();
    let file = s.write_recovery_now().unwrap();
    // The crash: the session ends without saving or cleaning up.
    std::mem::forget(s);
    age(&model_file, 120);

    let r = found(check_recovery(&model_file));
    assert_eq!(r.file, file);
    assert_eq!(r.original.as_deref(), Some(model_file.as_path()));
    assert_eq!(r.document.model, edited);
    assert!(!recovery::format_time(r.modified).is_empty());

    // Opening the model again and restoring.
    let mut s = Session::open(&model_file).unwrap();
    s.autosave.enabled = true;
    assert_ne!(s.model, edited);
    s.restore_recovery(r).unwrap();
    assert_eq!(s.model, edited);
    assert!(s.dirty, "restored changes are unsaved");
    assert_eq!(s.path.as_deref(), Some(model_file.as_path()));
    assert_eq!(s.history().descriptions, ["Restored unsaved changes"]);
    assert!(file.exists(), "the recovery file stays until the model is saved");

    // A clean save removes it.
    s.save_as(&model_file).unwrap();
    assert!(!file.exists());
    assert!(matches!(check_recovery(&model_file), RecoveryCheck::None));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn recovery_older_than_the_model_is_not_offered() {
    let dir = temp_dir("older");
    let model_file = dir.join("portal.ksm");
    let mut s = saved_portal(&dir);
    move_first_joint(&mut s, 1.0);
    let file = s.write_recovery_now().unwrap();
    std::mem::forget(s);
    age(&file, 120);
    assert!(matches!(check_recovery(&model_file), RecoveryCheck::None));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn recovery_discarded() {
    let dir = temp_dir("discard");
    let model_file = dir.join("portal.ksm");
    let mut s = saved_portal(&dir);
    move_first_joint(&mut s, 1.0);
    let file = s.write_recovery_now().unwrap();
    std::mem::forget(s);
    age(&model_file, 120);
    let r = found(check_recovery(&model_file));
    discard_recovery(&r).unwrap();
    assert!(!file.exists());
    assert!(matches!(check_recovery(&model_file), RecoveryCheck::None));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn recovery_deleted_on_save_and_on_close() {
    let dir = temp_dir("save");
    let mut s = saved_portal(&dir);
    move_first_joint(&mut s, 1.0);
    let file = s.write_recovery_now().unwrap();
    s.save_as(dir.join("portal.ksm")).unwrap();
    assert!(!file.exists(), "deleted by the save");

    // Save As: the old path's recovery file goes too.
    move_first_joint(&mut s, 1.0);
    let file = s.write_recovery_now().unwrap();
    s.save_as(dir.join("renamed.ksm")).unwrap();
    assert!(!file.exists());

    // An unsaved model saved for the first time.
    s.replace_model(templates::portal_frame_2d(1, 6.0, 1, 3.5), None);
    move_first_joint(&mut s, 1.0);
    let untitled = s.write_recovery_now().unwrap();
    assert!(untitled.starts_with(dir.join("untitled")));
    s.save_as(dir.join("first.ksm")).unwrap();
    assert!(!untitled.exists());

    // Closing (new / open after saving or discarding the changes).
    move_first_joint(&mut s, 1.0);
    let file = s.write_recovery_now().unwrap();
    assert!(file.exists());
    s.replace_model(templates::portal_frame_2d(1, 6.0, 1, 3.5), None);
    assert!(!file.exists(), "deleted when the model is closed");

    // A write still running when the file is deleted does not recreate it.
    let mut s = saved_portal(&dir);
    s.autosave.interval = Duration::ZERO;
    move_first_joint(&mut s, 1.0);
    let file = s.recovery_path().unwrap();
    s.autosave_tick();
    s.delete_recovery();
    s.wait_autosave();
    assert!(!file.exists());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn recovery_corrupt_file_is_ignored_with_a_message() {
    let dir = temp_dir("corrupt");
    let model_file = dir.join("portal.ksm");
    let s = saved_portal(&dir);
    drop(s);
    age(&model_file, 120);
    let file = recovery_path_for(&model_file);
    std::fs::write(&file, "{\"format\": \"keystone-model\", \"vers").unwrap();
    let c = check_recovery(&model_file);
    assert!(matches!(&c, RecoveryCheck::Unreadable { file: f, .. } if *f == file), "{c:?}");
    let message = c.message().unwrap();
    assert!(message.contains("Ignored the recovery file") && message.contains(".portal.ksm.recovery"), "{message}");
    // Opening the model itself still works.
    assert!(Session::open(&model_file).is_ok());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn recovery_of_unsaved_models_after_a_crash() {
    let dir = temp_dir("unsaved");
    let mut s = Session::new(templates::portal_frame_2d(1, 6.0, 1, 3.5));
    s.autosave.enabled = true;
    s.autosave.dir = Some(dir.clone());
    move_first_joint(&mut s, 3.0);
    let edited = s.model.clone();
    let own = s.write_recovery_now().unwrap();
    // A file of this (running) process is not offered.
    assert!(unsaved_recoveries(&dir).is_empty());

    // As if written by a process that crashed (no such process id runs).
    let crashed = dir.join("untitled-2000000000-7.ksm.recovery");
    std::fs::rename(&own, &crashed).unwrap();
    std::fs::write(dir.join("untitled-2000000001-1.ksm.recovery"), "not a model").unwrap();
    age(&dir.join("untitled-2000000001-1.ksm.recovery"), 600);
    std::fs::write(dir.join("notes.txt"), "unrelated").unwrap();
    std::mem::forget(s);

    let list = unsaved_recoveries(&dir);
    assert_eq!(list.len(), 2, "{list:?}");
    assert!(matches!(&list[1], RecoveryCheck::Unreadable { .. }), "unreadable and older: listed last");
    let r = found(list.into_iter().next().unwrap());
    assert_eq!(r.original, None);

    let mut s = Session::new(templates::portal_frame_2d(2, 6.0, 2, 3.5));
    s.autosave.enabled = true;
    s.autosave.dir = Some(dir.clone());
    s.restore_recovery(r).unwrap();
    assert_eq!(s.model, edited);
    assert!(s.dirty && s.path.is_none());
    // The file now belongs to this session.
    let own = s.recovery_path().unwrap();
    assert!(own.exists() && !crashed.exists());
    s.save_as(dir.join("kept.ksm")).unwrap();
    assert!(!own.exists());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn recovery_time_format() {
    let t = SystemTime::UNIX_EPOCH + Duration::from_secs(1_792_152_000); // 2026-10-16 12:00 UTC
    let s = recovery::format_time(t);
    assert!(s.starts_with("2026-10-1"), "{s}");
    assert!(s.len() >= 16, "{s}");
}
