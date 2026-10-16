//! Autosave and crash recovery (roadmap item U1).
//!
//! A session with autosave enabled (the desktop app; the command line never
//! enables it) writes the model, at most every [`Autosave::interval`] and only
//! while it has unsaved changes that are not yet in the recovery file, to a
//! **recovery file**:
//!
//! * a model with a file: `.<file name>.recovery` next to it, e.g.
//!   `.portal.ksm.recovery` beside `portal.ksm`;
//! * a model never saved: `untitled-<process id>-<n>.ksm.recovery` in the
//!   recovery folder ([`default_recovery_dir`]): `KEYSTONE_RECOVERY_DIR` if
//!   set, otherwise `~/Library/Application Support/Keystone/Recovery` (macOS,
//!   iPadOS), `%LOCALAPPDATA%\Keystone\Recovery` (Windows) or
//!   `$XDG_DATA_HOME/keystone/recovery` (default `~/.local/share/keystone/recovery`).
//!
//! The file is ordinary `.ksm` text (model and design settings), written
//! atomically (temporary file, then rename) by a background thread from an
//! O(1) clone of the model, so writing never blocks the user interface and a
//! crash during the write never leaves a half-written recovery file.
//!
//! The recovery file is deleted when the model is saved, when the user closes
//! it after saving or discarding the changes, and when they discard a
//! recovery offer. After a crash it stays behind: on opening a model whose
//! recovery file is newer than the model file ([`check_recovery`]), or on
//! starting the app with recovery files of unsaved models left by a process
//! that no longer runs ([`unsaved_recoveries`]), the app offers to restore it
//! ([`Session::restore_recovery`]) or discard it ([`discard_recovery`]). A
//! recovery file that cannot be read is ignored with a message.

use crate::Session;
use keystone_core::{Model, UnitSystem};
use keystone_design::DesignSettings;
use keystone_io::{Document, IoError};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// Default time between recovery writes.
pub const DEFAULT_AUTOSAVE_INTERVAL: Duration = Duration::from_secs(60);

/// Ending of every recovery file name.
pub const RECOVERY_EXTENSION: &str = "recovery";

/// Autosave settings and state of a session (see the module docs).
pub struct Autosave {
    /// Write recovery files (off unless a front end enables it).
    pub enabled: bool,
    /// Shortest time between two recovery writes.
    pub interval: Duration,
    /// Folder for the recovery files of models never saved (`None`:
    /// [`default_recovery_dir`]).
    pub dir: Option<PathBuf>,
    /// When the recovery file was last written (or the model last saved / opened).
    last_write: Instant,
    /// What the recovery file holds, to skip writes that would change nothing.
    written: Option<Written>,
    job: Option<Receiver<Result<Option<PathBuf>, String>>>,
    /// Held while a recovery file is renamed into place or deleted; the count
    /// rises with every deletion so a write started before it is dropped.
    epoch: Arc<Mutex<u64>>,
}

#[derive(PartialEq)]
struct Written {
    model_rev: u64,
    units: UnitSystem,
    settings: DesignSettings,
    workspace: Option<serde_json::Value>,
}

impl Default for Autosave {
    fn default() -> Self {
        Self {
            enabled: false,
            interval: DEFAULT_AUTOSAVE_INTERVAL,
            dir: None,
            last_write: Instant::now(),
            written: None,
            job: None,
            epoch: Arc::new(Mutex::new(0)),
        }
    }
}

impl Autosave {
    /// The same settings with the state of a fresh model (new / open).
    fn restarted(self) -> Self {
        Self { last_write: Instant::now(), written: None, job: None, ..self }
    }

    fn epoch(&self) -> u64 {
        *self.epoch.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// What a background recovery write reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutosaveEvent {
    /// The recovery file was written.
    Written(PathBuf),
    /// The write failed (the message says why); the next tick tries again.
    Failed(String),
}

/// The recovery file of a model saved at `model`: `.<file name>.recovery` beside it.
pub fn recovery_path_for(model: &Path) -> PathBuf {
    let name = model.file_name().map_or_else(|| "model.ksm".into(), |n| n.to_string_lossy());
    model.with_file_name(format!(".{name}.{RECOVERY_EXTENSION}"))
}

/// Folder for the recovery files of models never saved: `KEYSTONE_RECOVERY_DIR`
/// when set, otherwise the platform's per-user application data folder (see
/// the module docs). `None` when neither is known.
pub fn default_recovery_dir() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(d) = var("KEYSTONE_RECOVERY_DIR") {
        return Some(d);
    }
    if cfg!(any(target_os = "macos", target_os = "ios")) {
        var("HOME").map(|h| h.join("Library/Application Support/Keystone/Recovery"))
    } else if cfg!(windows) {
        var("LOCALAPPDATA").or_else(|| var("APPDATA")).map(|d| d.join("Keystone").join("Recovery"))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share"))).map(|d| d.join("keystone/recovery"))
    }
}

/// A recovery file that can be restored.
#[derive(Debug, Clone)]
pub struct Recovery {
    pub file: PathBuf,
    /// The model file it belongs to (`None`: a model never saved).
    pub original: Option<PathBuf>,
    /// When it was written.
    pub modified: SystemTime,
    pub document: Document,
}

/// What looking for a recovery file found.
#[derive(Debug, Clone)]
pub enum RecoveryCheck {
    /// No recovery file, or one older than the model file.
    None,
    Found(Box<Recovery>),
    /// A recovery file that cannot be read; it is ignored.
    Unreadable { file: PathBuf, message: String },
}

impl RecoveryCheck {
    /// The message a front end shows for an unreadable recovery file.
    pub fn message(&self) -> Option<String> {
        match self {
            Self::Unreadable { file, message } => {
                Some(format!("Ignored the recovery file {} because it cannot be read ({message})", file.display()))
            }
            _ => None,
        }
    }
}

fn read_recovery(file: &Path, original: Option<PathBuf>) -> RecoveryCheck {
    let unreadable = |e: &dyn std::fmt::Display| RecoveryCheck::Unreadable { file: file.to_path_buf(), message: e.to_string() };
    let modified = match std::fs::metadata(file).and_then(|m| m.modified()) {
        Ok(t) => t,
        Err(e) => return unreadable(&e),
    };
    match keystone_io::load_document(file) {
        Ok(document) => RecoveryCheck::Found(Box::new(Recovery { file: file.to_path_buf(), original, modified, document })),
        Err(e) => unreadable(&e),
    }
}

/// The recovery file of the model at `model`, when there is one newer than
/// the model file (or the model file is gone).
pub fn check_recovery(model: &Path) -> RecoveryCheck {
    let file = recovery_path_for(model);
    let Ok(rec) = std::fs::metadata(&file).and_then(|m| m.modified()) else { return RecoveryCheck::None };
    if let Ok(orig) = std::fs::metadata(model).and_then(|m| m.modified()) {
        if rec <= orig {
            return RecoveryCheck::None;
        }
    }
    read_recovery(&file, Some(model.to_path_buf()))
}

/// Process id in an unsaved model's recovery file name (`untitled-<pid>-<n>.ksm.recovery`).
fn untitled_pid(name: &str) -> Option<u32> {
    let rest = name.strip_prefix("untitled-")?.strip_suffix(&format!(".{}.{RECOVERY_EXTENSION}", keystone_io::EXTENSION))?;
    rest.split('-').next()?.parse().ok()
}

/// True when a process with this id runs (always false where it cannot be told).
fn process_alive(pid: u32) -> bool {
    if pid == std::process::id() {
        return true;
    }
    #[cfg(unix)]
    {
        let Ok(pid) = libc::pid_t::try_from(pid) else { return false };
        // SAFETY: signal 0 only checks that the process exists.
        let r = unsafe { libc::kill(pid, 0) };
        r == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(not(unix))]
    false
}

/// Recovery files of unsaved models in `dir` left by programs that no longer
/// run (after a crash), newest first. Unreadable files are listed as such.
pub fn unsaved_recoveries(dir: &Path) -> Vec<RecoveryCheck> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut found: Vec<(SystemTime, RecoveryCheck)> = entries
        .filter_map(Result::ok)
        .filter(|e| untitled_pid(&e.file_name().to_string_lossy()).is_some_and(|pid| !process_alive(pid)))
        .map(|e| {
            let path = e.path();
            let time = e.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
            (time, read_recovery(&path, None))
        })
        .collect();
    found.sort_by_key(|a| std::cmp::Reverse(a.0));
    found.into_iter().map(|(_, c)| c).collect()
}

/// Deletes a recovery file the user chose not to restore.
pub fn discard_recovery(recovery: &Recovery) -> std::io::Result<()> {
    remove_if_present(&recovery.file)
}

fn remove_if_present(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Writes `text` to `path` atomically (temporary file in the same folder, then rename).
fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Serialises and writes a recovery file unless a deletion happened since
/// `epoch` was read (then nothing is written: `Ok(None)`).
fn write_recovery(
    path: &Path,
    model: &Model,
    settings: &DesignSettings,
    workspace: Option<&serde_json::Value>,
    lock: &Mutex<u64>,
    epoch: u64,
) -> Result<Option<PathBuf>, String> {
    let text = keystone_io::document_to_string_with(model, settings, workspace).map_err(|e| e.to_string())?;
    let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if *guard != epoch {
        return Ok(None);
    }
    write_atomic(path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
    drop(guard);
    Ok(Some(path.to_path_buf()))
}

/// Local date and time as "2026-10-16 14:32" (UTC with " UTC" where the
/// local time zone is not known).
pub fn format_time(t: SystemTime) -> String {
    let secs = match t.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    };
    #[cfg(unix)]
    {
        // SAFETY: localtime_r writes only into the zero-initialised struct we pass.
        let tm = unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            let tt = secs as libc::time_t;
            if libc::localtime_r(&tt, &mut tm).is_null() { None } else { Some(tm) }
        };
        if let Some(tm) = tm {
            return format!("{:04}-{:02}-{:02} {:02}:{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min);
        }
    }
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02} UTC", rem / 3600, rem % 3600 / 60)
}

impl Session {
    /// Where this session's recovery file goes: beside the model file, or in
    /// the recovery folder for a model never saved (`None` when there is no
    /// such folder).
    pub fn recovery_path(&self) -> Option<PathBuf> {
        match &self.path {
            Some(p) => Some(recovery_path_for(p)),
            None => {
                let dir = self.autosave.dir.clone().or_else(default_recovery_dir)?;
                Some(dir.join(format!("untitled-{}-{}.{}.{RECOVERY_EXTENSION}", std::process::id(), self.generation, keystone_io::EXTENSION)))
            }
        }
    }

    fn written_state(&self) -> Written {
        Written {
            model_rev: self.model_rev,
            units: self.model.display_units,
            settings: self.design.settings.clone(),
            workspace: self.workspace.clone(),
        }
    }

    /// True when the model has changes the recovery file does not hold yet.
    fn recovery_stale(&self) -> bool {
        self.dirty
            && self.autosave.written.as_ref().is_none_or(|w| {
                w.model_rev != self.model_rev
                    || w.units != self.model.display_units
                    || w.settings != self.design.settings
                    || w.workspace != self.workspace
            })
    }

    /// Time until the next recovery write is due (zero when it is due now);
    /// `None` when autosave is off or nothing needs writing. A front end that
    /// only runs on input uses it to wake up.
    ///
    /// While the interval runs this only checks the dirty flag (a wake-up
    /// may then find nothing new to write); the full comparison with what
    /// the recovery file holds runs once the interval has passed.
    pub fn autosave_due_in(&self) -> Option<Duration> {
        if !self.autosave.enabled || self.autosave.job.is_some() || !self.dirty {
            return None;
        }
        let left = self.autosave.interval.saturating_sub(self.autosave.last_write.elapsed());
        if left > Duration::ZERO {
            return Some(left);
        }
        self.recovery_stale().then_some(Duration::ZERO)
    }

    /// Call regularly (every frame): reports a finished background write and
    /// starts a new one when autosave is on, the model has unsaved changes the
    /// recovery file lacks and the interval has passed since the last write.
    pub fn autosave_tick(&mut self) -> Option<AutosaveEvent> {
        let event = self.poll_autosave();
        if self.autosave_due_in() == Some(Duration::ZERO) {
            self.start_autosave();
        }
        event
    }

    /// Picks up the outcome of a finished background write.
    fn poll_autosave(&mut self) -> Option<AutosaveEvent> {
        let rx = self.autosave.job.as_ref()?;
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("the recovery writer stopped".into()),
        };
        self.autosave.job = None;
        match result {
            Ok(Some(path)) => Some(AutosaveEvent::Written(path)),
            Ok(None) => None,
            Err(e) => {
                self.autosave.written = None;
                Some(AutosaveEvent::Failed(e))
            }
        }
    }

    /// Starts writing the recovery file on a background thread now.
    fn start_autosave(&mut self) {
        let Some(path) = self.recovery_path() else { return };
        let (model, settings, workspace) = (self.model.clone(), self.design.settings.clone(), self.workspace.clone());
        let (lock, epoch) = (self.autosave.epoch.clone(), self.autosave.epoch());
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(write_recovery(&path, &model, &settings, workspace.as_ref(), &lock, epoch));
        });
        self.autosave.job = Some(rx);
        self.autosave.written = Some(self.written_state());
        self.autosave.last_write = Instant::now();
    }

    /// True while a recovery file is being written in the background.
    pub fn autosave_running(&self) -> bool {
        self.autosave.job.is_some()
    }

    /// Waits for a background recovery write to finish and reports it.
    pub fn wait_autosave(&mut self) -> Option<AutosaveEvent> {
        let rx = self.autosave.job.take()?;
        match rx.recv() {
            Ok(Ok(Some(path))) => Some(AutosaveEvent::Written(path)),
            Ok(Ok(None)) => None,
            Ok(Err(e)) => Some(AutosaveEvent::Failed(e)),
            Err(_) => Some(AutosaveEvent::Failed("the recovery writer stopped".into())),
        }
    }

    /// Writes the recovery file now on the calling thread (whether or not
    /// autosave is enabled or the model has changes); returns its path.
    pub fn write_recovery_now(&mut self) -> Result<PathBuf, String> {
        self.wait_autosave();
        let path = self.recovery_path().ok_or("no folder for recovery files")?;
        let epoch = self.autosave.epoch();
        write_recovery(&path, &self.model, &self.design.settings, self.workspace.as_ref(), &self.autosave.epoch, epoch)?;
        self.autosave.written = Some(self.written_state());
        self.autosave.last_write = Instant::now();
        Ok(path)
    }

    /// Deletes this session's recovery file (after a save, or when the model
    /// is closed without keeping its changes). A write still running is
    /// dropped rather than recreating the file. Does nothing unless autosave
    /// is enabled, so the command line never touches recovery files.
    pub fn delete_recovery(&mut self) {
        if self.autosave.enabled {
            self.delete_recovery_file(self.recovery_path());
        }
    }

    fn delete_recovery_file(&mut self, path: Option<PathBuf>) {
        let mut guard = self.autosave.epoch.lock().unwrap_or_else(|e| e.into_inner());
        *guard += 1;
        if let Some(p) = path {
            let _ = remove_if_present(&p);
        }
        drop(guard);
        self.autosave.written = None;
    }

    /// Bookkeeping after a save: the recovery file of the new path and `old`
    /// (the recovery file before the save) are deleted.
    pub(crate) fn recovery_after_save(&mut self, old: Option<PathBuf>) {
        if self.autosave.enabled {
            self.delete_recovery_file(old);
            self.delete_recovery_file(self.recovery_path());
        }
        self.autosave.last_write = Instant::now();
    }

    /// Takes the autosave state out before the model is replaced and deletes
    /// the old model's recovery file (its changes were saved or discarded).
    pub(crate) fn autosave_for_replace(&mut self) -> Autosave {
        self.delete_recovery();
        std::mem::take(&mut self.autosave).restarted()
    }

    /// Replaces the model by the recovered one: the session takes the model
    /// file's path (if any) and has unsaved changes. The recovery file stays
    /// until the model is saved or closed; an unsaved model's file is renamed
    /// to this session's recovery file name.
    pub fn restore_recovery(&mut self, recovery: Recovery) -> Result<(), IoError> {
        let Recovery { file, original, document, .. } = recovery;
        // The old model's recovery file goes, unless it is the one restored.
        if self.recovery_path().as_ref() != Some(&file) {
            self.delete_recovery();
        }
        let autosave = std::mem::take(&mut self.autosave).restarted();
        self.reset(document.model, original.clone());
        self.autosave = autosave;
        self.design.settings = document.design;
        self.workspace = document.workspace;
        self.history[0].description = "Restored unsaved changes".into();
        self.dirty = true;
        if original.is_none() {
            if let Some(own) = self.recovery_path() {
                if own != file {
                    if let Some(dir) = own.parent() {
                        std::fs::create_dir_all(dir)?;
                    }
                    std::fs::rename(&file, &own)?;
                }
            }
        }
        self.autosave.written = Some(self.written_state());
        self.autosave.last_write = Instant::now();
        Ok(())
    }
}
