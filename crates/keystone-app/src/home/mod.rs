//! Home: the start page shown when Keystone starts without a file (unless
//! turned off) and from File › Home. A recovery banner when an unsaved
//! model can be restored, the start actions (New model…, Open…, an
//! example, New from an existing model…) and the recent models with a
//! preview, search, pins and keyboard navigation. Everything comes from
//! local files: no network access. Layout and drawing are in [`ui`].

mod ui;

use crate::app::{KeystoneApp, Pending};
use crate::settings::preview::{self, Loader};
use crate::settings::recent::{self, RecentModel};
use crate::settings::SettingsStore;
use eframe::egui;
use std::path::{Path, PathBuf};

/// A model shipped with Keystone to learn from (the verification models).
#[derive(Debug, Clone, PartialEq)]
pub struct Example {
    pub path: PathBuf,
    pub title: String,
    pub note: &'static str,
}

/// Short descriptions of the shipped examples, by file name.
const EXAMPLES: &[(&str, &str, &str)] = &[
    ("portal", "Portal frame", "2D steel moment frame, 3 bays and 4 storeys: wind, modal analysis and steel design"),
    ("building", "Steel building", "3D steel frame with response spectrum cases and steel design"),
    ("slab", "Building with slabs", "Meshed concrete slabs on a steel frame, rigid diaphragms, response spectrum"),
    ("mixed", "Mixed building", "Concrete podium under a braced steel frame: seismic and wind loads, 103 combinations, steel and concrete design"),
];

/// What the user did on Home this frame.
#[derive(Debug, Clone, PartialEq)]
pub enum HomeAction {
    NewModel,
    Open,
    NewFromExisting(Option<PathBuf>),
    OpenPath(PathBuf),
    Locate(PathBuf),
    Pin(PathBuf, bool),
    Remove(PathBuf),
    ShowFolder(PathBuf),
    Restore,
    Discard,
    Close,
    ShowAtStartup(bool),
}

#[derive(Default)]
pub struct HomePage {
    pub open: bool,
    /// The text in the search box over the recent models.
    pub search: String,
    /// The highlighted row of the recent models (keyboard).
    pub selected: usize,
    /// "Now" for the relative dates (tests fix it; `None`: the clock).
    pub now: Option<u64>,
    /// Folders searched for examples (`None`: the default places).
    pub example_dirs: Option<Vec<PathBuf>>,
    examples: Option<Vec<Example>>,
    loader: Loader,
}

impl HomePage {
    pub fn now(&self) -> u64 {
        self.now.unwrap_or_else(recent::now)
    }

    /// The examples found in the example folders (looked up once).
    pub fn examples(&mut self) -> &[Example] {
        if self.examples.is_none() {
            let dirs = self.example_dirs.clone().unwrap_or_else(default_example_dirs);
            self.examples = Some(find_examples(&dirs));
        }
        self.examples.as_deref().unwrap_or_default()
    }

    /// The recent models shown: pinned first, filtered by the search.
    pub fn rows<'a>(&self, settings: &'a SettingsStore) -> Vec<&'a RecentModel> {
        recent::filter(&recent::ordered(&settings.settings.recent), &self.search)
    }

    /// Previews made in the background since the last frame go into the
    /// settings; files without a preview for their current time are queued.
    fn update_previews(&mut self, settings: &mut SettingsStore, ctx: &egui::Context) {
        for (path, modified, p) in self.loader.take_done() {
            settings.store_preview(&path, modified, p);
        }
        let wanted: Vec<(PathBuf, u64)> = settings
            .settings
            .recent
            .iter()
            .filter_map(|r| preview::modified(&r.path).map(|t| (r.path.clone(), t)))
            .filter(|(p, t)| settings.preview(p, Some(*t)).is_none())
            .collect();
        for (p, t) in wanted {
            self.loader.request(&p, t, ctx);
        }
    }

    /// Previews still being made (tests wait for them).
    pub fn previews_pending(&self) -> usize {
        self.loader.pending()
    }
}

/// Where the examples are: `KEYSTONE_EXAMPLES_DIR`, the `examples` folder
/// beside the program (the ready-to-run folder), Documents\Keystone\Examples
/// (where the installer puts them) and the repository's `verification`
/// folder when Keystone runs from a source checkout.
fn default_example_dirs() -> Vec<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let mut dirs = Vec::new();
    dirs.extend(var("KEYSTONE_EXAMPLES_DIR"));
    if let Some(exe) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        dirs.push(exe.join("examples"));
    }
    if let Some(home) = var("USERPROFILE").or_else(|| var("HOME")) {
        dirs.push(home.join("Documents").join("Keystone").join("Examples"));
    }
    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification"));
    dirs
}

/// The `.ksm` files in `dirs`, one per file name (the first folder wins),
/// the known examples first in their order.
pub fn find_examples(dirs: &[PathBuf]) -> Vec<Example> {
    let mut found: Vec<Example> = Vec::new();
    for d in dirs {
        let Ok(read) = std::fs::read_dir(d) else { continue };
        let mut files: Vec<PathBuf> = read.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(keystone_io::EXTENSION))).collect();
        files.sort();
        for path in files {
            let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if found.iter().any(|e| e.path.file_stem().is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(&stem))) {
                continue;
            }
            let known = EXAMPLES.iter().find(|(f, ..)| f.eq_ignore_ascii_case(&stem));
            let (title, note) = known.map_or((stem.clone(), ""), |&(_, t, n)| (t.to_string(), n));
            found.push(Example { path, title, note });
        }
    }
    let rank = |e: &Example| EXAMPLES.iter().position(|(f, ..)| e.path.file_stem().is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(f))).unwrap_or(EXAMPLES.len());
    found.sort_by_key(rank);
    found
}

/// File › Open recent: the first [`recent::MENU_ENTRIES`] recent models
/// (pinned first), then Clear list.
pub(crate) fn recent_menu(ui: &mut egui::Ui, app: &mut KeystoneApp) {
    let list: Vec<RecentModel> = recent::ordered(&app.settings.settings.recent).into_iter().take(recent::MENU_ENTRIES).cloned().collect();
    if list.is_empty() {
        ui.label(egui::RichText::new("No recent models").weak());
    }
    for (k, r) in list.iter().enumerate() {
        let exists = r.exists();
        // Numbered 1…9, 0 like most programs' recent lists.
        let text = format!("{}  {}", (k + 1) % 10, r.name);
        let pinned = if r.pinned { "\nPinned (Home › Unpin)" } else { "" };
        let tip = if exists { format!("{}{pinned}", r.path.display()) } else { format!("{}\nThe file is missing (Home › Locate… finds it)", r.path.display()) };
        let resp = ui.add_enabled(exists, egui::Button::new(text)).on_hover_text(&tip).on_disabled_hover_text(&tip);
        if resp.clicked() {
            app.request(Pending::OpenPath(r.path.clone()));
            ui.close();
        }
    }
    ui.separator();
    let unpinned = app.settings.settings.recent.iter().any(|r| !r.pinned);
    if ui.add_enabled(unpinned, egui::Button::new("Clear list")).on_hover_text("Remove the models that are not pinned from the list (the files stay)").clicked() {
        app.settings.update(|s| recent::clear_unpinned(&mut s.recent));
        ui.close();
    }
}

/// What dropping the files held over the window does (`None`: nothing is held).
pub fn drop_message(hovered: &[Option<PathBuf>]) -> Option<&'static str> {
    let first = hovered.first()?;
    let ext = first.as_ref().and_then(|p| p.extension()).map(|e| e.to_string_lossy().to_lowercase());
    Some(match ext.as_deref() {
        Some(e) if e == keystone_io::EXTENSION => "Drop to open the model",
        Some("dxf" | "dwg") => "Drop to import the drawing as a background layer",
        // Some systems do not tell the file before it is dropped.
        None => "Drop a Keystone model to open it, or a DXF drawing to import it",
        Some(_) => "Keystone opens models (.ksm) and imports DXF drawings",
    })
}

/// While files are dragged over the window: a frame around it and what
/// dropping them does.
pub(crate) fn drop_hint(ctx: &egui::Context) {
    let hovered: Vec<Option<PathBuf>> = ctx.input(|i| i.raw.hovered_files.iter().map(|f| f.path.clone()).collect());
    let Some(text) = drop_message(&hovered) else { return };
    let c = crate::theme::colors_of(ctx);
    let screen = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop_hint")));
    painter.rect(screen.shrink(6.0), 8.0, c.accent.gamma_multiply(0.08), egui::Stroke::new(2.0, c.accent), egui::StrokeKind::Inside);
    let font = egui::FontId::proportional(18.0);
    let galley = painter.layout_no_wrap(text.to_string(), font, c.text);
    let pill = egui::Rect::from_center_size(screen.center(), galley.size() + egui::vec2(36.0, 20.0));
    painter.rect_filled(pill, 8.0, c.window);
    painter.rect_stroke(pill, 8.0, egui::Stroke::new(1.0, c.accent), egui::StrokeKind::Inside);
    painter.galley(pill.center() - galley.size() / 2.0, galley, c.text);
}

/// Opens the folder of `path` in the system's file manager, the file selected where possible.
fn show_in_folder(path: &Path) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(path);
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("explorer");
        if path.is_file() {
            c.arg(format!("/select,{}", path.display()));
        } else {
            c.arg(dir);
        }
        c
    } else if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg(dir);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(dir);
        c
    };
    cmd.spawn().map(|_| ())
}

impl KeystoneApp {
    /// Home, as the app's page when it is open: draws it in the remaining
    /// space and carries out what was chosen.
    pub(crate) fn home_page(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.home.update_previews(&mut self.settings, &ctx);
        let chip = {
            let d = &self.dialogs.new_model;
            format!("{} · {}", d.standards.region.label(), d.units())
        };
        let back = self.home_can_close();
        let actions = ui::show(ui, &mut self.home, &self.settings, self.recovery_offer.as_deref(), &chip, back);
        for a in actions {
            self.home_action(a);
        }
    }

    /// Home can be closed back to a model (one opened, or with objects or unsaved changes).
    pub(crate) fn home_can_close(&self) -> bool {
        self.state.path.is_some() || self.state.dirty || !self.state.model.joints.is_empty()
    }

    /// Once a frame: the saved theme on the first frame, a theme chosen
    /// since then saved, and messages about the settings file shown.
    pub(crate) fn settings_frame(&mut self, ctx: &egui::Context) {
        let pref = ctx.options(|o| o.theme_preference);
        match self.theme_seen {
            None => {
                let saved = self.settings.settings.theme.map(crate::settings::ThemeChoice::preference);
                if let Some(p) = saved.filter(|&p| p != pref) {
                    ctx.set_theme(p);
                }
                self.theme_seen = Some(saved.unwrap_or(pref));
            }
            Some(seen) if seen != pref => {
                self.settings.update(|s| s.theme = Some(crate::settings::ThemeChoice::of(pref)));
                self.theme_seen = Some(pref);
            }
            _ => {}
        }
        // The result colours: the saved ones on the first frame, a change saved.
        match self.colours_seen {
            None => {
                self.state.colours = self.settings.settings.result_colours();
                self.colours_seen = Some(self.state.colours);
            }
            Some(seen) if seen != self.state.colours => {
                let c = self.state.colours;
                self.settings.update(|s| s.set_result_colours(c));
                self.colours_seen = Some(c);
            }
            _ => {}
        }
        if let Some(m) = self.settings.take_message() {
            self.state.status = m;
        }
    }

    fn home_action(&mut self, action: HomeAction) {
        match action {
            HomeAction::NewModel => self.dialogs.new_model.open = true,
            HomeAction::Open => self.request(Pending::Open),
            HomeAction::NewFromExisting(source) => self.new_from_existing.open(source.as_deref()),
            HomeAction::OpenPath(p) => self.request(Pending::OpenPath(p)),
            HomeAction::Locate(old) => {
                let start = old.parent().filter(|d| d.is_dir()).map(Path::to_path_buf);
                let mut dialog = rfd::FileDialog::new().add_filter("Keystone model", &[keystone_io::EXTENSION]);
                if let Some(d) = start {
                    dialog = dialog.set_directory(d);
                }
                if let Some(new) = dialog.pick_file() {
                    let now = recent::now();
                    self.settings.update(|s| recent::relocate(&mut s.recent, &old, &new, now));
                    self.request(Pending::OpenPath(new));
                }
            }
            HomeAction::Pin(p, on) => self.settings.update(|s| recent::set_pinned(&mut s.recent, &p, on)),
            HomeAction::Remove(p) => self.settings.update(|s| recent::remove(&mut s.recent, &p)),
            HomeAction::ShowFolder(p) => {
                if let Err(e) = show_in_folder(&p) {
                    self.state.status = format!("Could not open the folder of {}: {e}", p.display());
                }
            }
            HomeAction::Restore => self.resolve_recovery(crate::dialogs::recovery::RecoveryChoice::Restore),
            HomeAction::Discard => self.resolve_recovery(crate::dialogs::recovery::RecoveryChoice::Discard),
            HomeAction::Close => self.home.open = false,
            HomeAction::ShowAtStartup(on) => self.settings.update(|s| s.show_home_at_startup = on),
        }
    }

    /// Home (for tests and File › Home).
    pub fn home(&self) -> &HomePage {
        &self.home
    }

    pub fn home_mut(&mut self) -> &mut HomePage {
        &mut self.home
    }

    /// The command search (Ctrl+K).
    pub fn palette_mut(&mut self) -> &mut crate::palette::CommandPalette {
        &mut self.palette
    }

    /// The File › New from an existing model… window.
    pub fn new_from_existing_window(&mut self) -> &mut crate::NewFromExistingDialog {
        &mut self.new_from_existing
    }

    /// The per-user settings (recent models, theme, New model defaults).
    pub fn settings(&self) -> &SettingsStore {
        &self.settings
    }

    pub fn settings_mut(&mut self) -> &mut SettingsStore {
        &mut self.settings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_examples_are_found_once_in_order() {
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification");
        let ex = find_examples(&[repo.clone(), repo]);
        let titles: Vec<&str> = ex.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles[..4], ["Portal frame", "Steel building", "Building with slabs", "Mixed building"]);
        assert_eq!(ex.len(), 4, "one per file even when two folders hold it");
        assert!(find_examples(&[PathBuf::from("does-not-exist")]).is_empty());
    }

    #[test]
    fn the_drop_hint_says_what_happens() {
        assert_eq!(drop_message(&[]), None);
        assert_eq!(drop_message(&[Some("a/Tower.KSM".into())]), Some("Drop to open the model"));
        assert!(drop_message(&[Some("plan.dxf".into())]).unwrap().contains("background"));
        assert!(drop_message(&[Some("notes.txt".into())]).unwrap().contains("opens models"));
        assert!(drop_message(&[None]).is_some());
    }
}
