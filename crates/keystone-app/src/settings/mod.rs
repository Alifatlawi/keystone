//! Per-user settings of the desktop app, kept between runs: the recent
//! models, the standards and units New model starts with, whether Home shows
//! at start-up, the interface theme and the command search's recently used
//! commands. Unknown keys are kept, so later versions can add settings.
//!
//! The settings live in `settings.json` (and the recent models' previews in
//! `previews.json`) in the per-user configuration folder:
//! `KEYSTONE_SETTINGS_DIR` when set, otherwise `%APPDATA%\Keystone` on
//! Windows, `~/Library/Application Support/Keystone` on macOS and
//! `$XDG_CONFIG_HOME/keystone` elsewhere. A missing file gives the
//! defaults; an unreadable one is moved aside to `settings.json.bad` and
//! the defaults are used, with a status message. Reading never blocks
//! start-up for long (a few kilobytes), and writing is atomic (temporary
//! file, rename).
//!
//! The application started by `main` uses [`SettingsStore::user`]; tests
//! and [`crate::KeystoneApp::with_recovery`] use [`SettingsStore::from_env`],
//! which reads nothing unless `KEYSTONE_SETTINGS_DIR` points somewhere, so
//! a test never sees or changes the real user's settings.

pub mod preview;
pub mod recent;

use keystone_core::{ProjectStandards, UnitSystem};
use preview::{Preview, PreviewCache};
pub use recent::RecentModel;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const SETTINGS_FILE: &str = "settings.json";
const PREVIEWS_FILE: &str = "previews.json";
const VERSION: u32 = 1;

/// The interface theme chosen in Options › Colours….
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeChoice {
    Light,
    Dark,
    System,
}

impl ThemeChoice {
    pub fn preference(self) -> eframe::egui::ThemePreference {
        use eframe::egui::ThemePreference as P;
        match self {
            Self::Light => P::Light,
            Self::Dark => P::Dark,
            Self::System => P::System,
        }
    }

    pub fn of(p: eframe::egui::ThemePreference) -> Self {
        use eframe::egui::ThemePreference as P;
        match p {
            P::Light => Self::Light,
            P::Dark => Self::Dark,
            P::System => Self::System,
        }
    }
}

/// The project standards and display units of the last model made with
/// File › New model (the window opens with them).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewModelDefaults {
    pub standards: ProjectStandards,
    pub units: UnitSystem,
}

/// Everything kept between runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    /// Recently opened or saved models (see [`recent`]).
    pub recent: Vec<RecentModel>,
    /// Show Home when Keystone starts without a file.
    pub show_home_at_startup: bool,
    pub new_model: Option<NewModelDefaults>,
    /// `None` until a theme is chosen (the app starts light).
    pub theme: Option<ThemeChoice>,
    /// Commands run from the command search, most recent first (their
    /// names in the command table).
    pub palette_recent: Vec<String>,
    /// Contour colour scale chosen in Options › Colours… (its key;
    /// `None`: the classic scale).
    pub contour_palette: Option<String>,
    /// Design ratio colours chosen in Options › Colours… (its key).
    pub ratio_colours: Option<String>,
    /// Keys this version does not know, kept as they are.
    #[serde(flatten)]
    pub other: serde_json::Map<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            recent: Vec::new(),
            show_home_at_startup: true,
            new_model: None,
            theme: None,
            palette_recent: Vec::new(),
            contour_palette: None,
            ratio_colours: None,
            other: Default::default(),
        }
    }
}

impl Settings {
    /// The result colours saved here (unknown keys: the defaults).
    pub fn result_colours(&self) -> crate::colours::ResultColours {
        use crate::colours::{ContourPalette, RatioScheme};
        crate::colours::ResultColours {
            contour: self.contour_palette.as_deref().and_then(ContourPalette::from_key).unwrap_or_default(),
            ratio: self.ratio_colours.as_deref().and_then(RatioScheme::from_key).unwrap_or_default(),
        }
    }

    pub fn set_result_colours(&mut self, c: crate::colours::ResultColours) {
        self.contour_palette = Some(c.contour.key().to_string());
        self.ratio_colours = Some(c.ratio.key().to_string());
    }
}

/// How many commands the command search remembers.
pub const PALETTE_RECENT: usize = 12;

impl Settings {
    /// Puts `name` first in the command search's recently used commands.
    pub fn used_command(&mut self, name: &str) {
        self.palette_recent.retain(|n| n != name);
        self.palette_recent.insert(0, name.to_string());
        self.palette_recent.truncate(PALETTE_RECENT);
    }
}

/// The settings and where they are kept.
#[derive(Debug, Default)]
pub struct SettingsStore {
    /// The folder of the files; `None` keeps the settings in memory only.
    dir: Option<PathBuf>,
    pub settings: Settings,
    previews: PreviewCache,
    /// What went wrong reading or writing, for the status line (taken once).
    message: Option<String>,
}

impl SettingsStore {
    /// Settings in memory only: nothing is read or written.
    pub fn in_memory(settings: Settings) -> Self {
        Self { dir: None, settings, ..Default::default() }
    }

    /// The settings kept in `dir` (read now; written on every change).
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        let (settings, message) = read_settings(&dir.join(SETTINGS_FILE));
        let previews = std::fs::read_to_string(dir.join(PREVIEWS_FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Self { dir: Some(dir), settings, previews, message }
    }

    /// The real user's settings: `KEYSTONE_SETTINGS_DIR` or the per-user
    /// configuration folder (in memory when neither is known).
    pub fn user() -> Self {
        match env_dir().or_else(default_dir) {
            Some(d) => Self::at(d),
            None => Self::in_memory(Settings::default()),
        }
    }

    /// The settings in `KEYSTONE_SETTINGS_DIR` when it is set, otherwise
    /// in memory with the defaults (tests never read the user's settings).
    pub fn from_env() -> Self {
        match env_dir() {
            Some(d) => Self::at(d),
            None => Self::in_memory(Settings::default()),
        }
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// A message about reading or writing the settings, once.
    pub fn take_message(&mut self) -> Option<String> {
        self.message.take()
    }

    /// Writes the settings (and the previews of the models in the recent
    /// list). Failures are kept for [`SettingsStore::take_message`].
    pub fn save(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        let keep: Vec<String> = self.settings.recent.iter().map(|r| recent::key(&r.path)).collect();
        self.previews.retain(|k| keep.iter().any(|x| x == k));
        let result = std::fs::create_dir_all(&dir)
            .and_then(|()| write_atomic(&dir.join(SETTINGS_FILE), &serde_json::to_string_pretty(&self.settings).unwrap_or_default()))
            .and_then(|()| write_atomic(&dir.join(PREVIEWS_FILE), &serde_json::to_string(&self.previews).unwrap_or_default()));
        if let Err(e) = result {
            self.message = Some(format!("Could not save the settings in {}: {e}", dir.display()));
        }
    }

    /// Changes the settings with `f` and saves them.
    pub fn update(&mut self, f: impl FnOnce(&mut Settings)) {
        let before = self.settings.clone();
        f(&mut self.settings);
        if self.settings != before {
            self.save();
        }
    }

    /// Records that the model at `path` was opened or saved now; with
    /// `model`, its preview is made at once (on save), keyed by the file's
    /// modification time.
    pub fn opened(&mut self, path: &Path, model: Option<&keystone_core::Model>) {
        let now = recent::now();
        recent::touch(&mut self.settings.recent, path, now);
        if let Some(m) = model {
            if let Some(modified) = preview::modified(path) {
                self.previews.insert(recent::key(path), modified, Preview::of(m));
            }
        }
        self.save();
    }

    /// The preview of the model at `path`, if one was made for the file as it is.
    pub fn preview(&self, path: &Path, modified: Option<u64>) -> Option<&Preview> {
        self.previews.get(&recent::key(path), modified?)
    }

    /// Keeps a preview made in the background (see [`preview::Loader`]).
    pub fn store_preview(&mut self, path: &Path, modified: u64, preview: Preview) {
        self.previews.insert(recent::key(path), modified, preview);
        self.save();
    }
}

fn env_dir() -> Option<PathBuf> {
    std::env::var_os("KEYSTONE_SETTINGS_DIR").filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The per-user configuration folder of Keystone.
pub fn default_dir() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support/Keystone"))
    } else if cfg!(windows) {
        var("APPDATA").or_else(|| var("LOCALAPPDATA")).map(|d| d.join("Keystone"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config"))).map(|d| d.join("keystone"))
    }
}

/// The settings in `file`: defaults when it is missing; when it cannot be
/// read, the defaults and a message (the file is moved aside).
fn read_settings(file: &Path) -> (Settings, Option<String>) {
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Settings::default(), None),
        Err(e) => return (Settings::default(), Some(format!("Could not read the settings ({e}): using the defaults"))),
    };
    match serde_json::from_str::<Settings>(&text) {
        Ok(s) => (s, None),
        Err(e) => {
            let bad = file.with_extension("json.bad");
            let _ = std::fs::rename(file, &bad);
            (Settings::default(), Some(format!("The settings file could not be read ({e}); it was kept as {} and the defaults are used", bad.display())))
        }
    }
}

fn write_atomic(file: &Path, text: &str) -> std::io::Result<()> {
    let tmp = file.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, file).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("keystone-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn missing_file_gives_defaults() {
        let d = temp_dir("missing");
        let mut s = SettingsStore::at(&d);
        assert_eq!(s.settings, Settings::default());
        assert!(s.settings.show_home_at_startup);
        assert!(s.take_message().is_none());
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn saved_settings_load_again() {
        let d = temp_dir("roundtrip");
        let mut s = SettingsStore::at(&d);
        s.update(|x| {
            x.show_home_at_startup = false;
            x.theme = Some(ThemeChoice::Dark);
            x.new_model = Some(NewModelDefaults { standards: ProjectStandards::for_region(keystone_core::Region::Us), units: UnitSystem::KIP_FT_F });
            x.used_command("Run");
            x.set_result_colours(crate::colours::ResultColours { contour: crate::colours::ContourPalette::Viridis, ratio: crate::colours::RatioScheme::ColourBlindSafe });
        });
        let model = keystone_core::templates::portal_frame_2d(1, 6.0, 1, 3.0);
        let file = d.join("a.ksm");
        keystone_io::save_document_with(&file, &model, &Default::default(), None).unwrap();
        s.opened(&file, Some(&model));
        let again = SettingsStore::at(&d);
        assert_eq!(again.settings, s.settings);
        assert_eq!(again.settings.recent.len(), 1);
        assert_eq!(again.settings.result_colours().contour, crate::colours::ContourPalette::Viridis);
        assert_eq!(again.settings.result_colours().ratio, crate::colours::RatioScheme::ColourBlindSafe);
        assert_eq!(Settings::default().result_colours(), Default::default());
        assert!(again.preview(&file, preview::modified(&file)).is_some(), "the preview is kept with the file's time");
        assert!(again.preview(&file, Some(1)).is_none(), "a changed file needs a new preview");
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn unknown_keys_are_kept() {
        let d = temp_dir("unknown");
        std::fs::write(d.join(SETTINGS_FILE), r#"{"version": 1, "later_setting": {"a": 2}, "show_home_at_startup": false}"#).unwrap();
        let mut s = SettingsStore::at(&d);
        assert!(!s.settings.show_home_at_startup);
        s.update(|x| x.used_command("Save"));
        let text = std::fs::read_to_string(d.join(SETTINGS_FILE)).unwrap();
        assert!(text.contains("later_setting"), "{text}");
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn corrupt_file_gives_defaults_and_is_kept_aside() {
        let d = temp_dir("corrupt");
        std::fs::write(d.join(SETTINGS_FILE), "{ this is not json").unwrap();
        let mut s = SettingsStore::at(&d);
        assert_eq!(s.settings, Settings::default());
        let msg = s.take_message().expect("a message");
        assert!(msg.contains("could not be read"), "{msg}");
        assert!(d.join("settings.json.bad").exists());
        // Wrong types are as bad as broken text.
        std::fs::write(d.join(SETTINGS_FILE), r#"{"recent": 5}"#).unwrap();
        assert_eq!(SettingsStore::at(&d).settings, Settings::default());
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn in_memory_writes_nothing() {
        let mut s = SettingsStore::in_memory(Settings::default());
        s.update(|x| x.show_home_at_startup = false);
        assert!(s.dir().is_none());
        assert!(s.take_message().is_none());
    }

    #[test]
    fn recently_used_commands_are_capped() {
        let mut s = Settings::default();
        for k in 0..20 {
            s.used_command(&format!("C{k}"));
        }
        s.used_command("C5");
        assert_eq!(s.palette_recent.len(), PALETTE_RECENT);
        assert_eq!(s.palette_recent[0], "C5");
        assert_eq!(s.palette_recent.iter().filter(|n| *n == "C5").count(), 1);
    }
}
