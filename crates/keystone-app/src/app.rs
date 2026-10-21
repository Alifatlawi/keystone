//! Application shell: menus, toolbars, status bar, panels, model windows and file handling.

use crate::dialogs::Dialogs;
use crate::dialogs::edit_dialogs::EditDialogs;
use crate::dialogs::history::HistoryWindow;
use crate::layout::commands::shortcut_commands;
use crate::layout::info_popup::{self, InfoPopup};
use crate::layout::windows::Windows;
use crate::layout::{menus, status_bar, toolbars};
use crate::panels::Inspector;
use crate::render_glue::Gfx;
use keystone_render::GfxStats;
use crate::state::*;
use crate::tables::TableEditor;
use crate::tables::results_window::TablesView;
use eframe::egui::{self, Key, Modifiers, Ui};
use keystone_core::{Model, templates};
use keystone_session::recovery::{self, RecoveryCheck};
use keystone_session::{AutosaveEvent, Recovery};
use std::path::PathBuf;

pub(crate) enum Pending {
    Replace(Box<Model>, Option<PathBuf>),
    Open,
    Quit,
    /// Open this model file (recent models, Home, a dropped file).
    OpenPath(PathBuf),
    /// A new model with the definitions of another and its design settings
    /// (File › New from an existing model…).
    FromDefinitions(Box<Model>, Box<keystone_design::DesignSettings>),
}

pub struct KeystoneApp {
    pub(crate) state: State,
    pub(crate) dialogs: Dialogs,
    pub(crate) edit: EditDialogs,
    pub(crate) inspector: Inspector,
    pub(crate) windows: Windows,
    pub(crate) tables: TablesView,
    pub(crate) table_editor: TableEditor,
    pub(crate) info: InfoPopup,
    pub(crate) navigator: crate::panels::navigator::Navigator,
    /// The navigator panel on the left (View > Navigator).
    pub(crate) history: HistoryWindow,
    pub(crate) view_tools: crate::views::ui::ViewTools,
    /// Guide lines, work plane and parameters windows.
    pub(crate) aids: crate::drawing::ui::AidWindows,
    /// Section lists, auto-select assignment and steel optimisation windows.
    pub(crate) section_lists: crate::dialogs::section_lists::SectionListTools,
    pub(crate) show_explorer: bool,
    pub(crate) show_inspector: bool,
    pending: Option<Pending>,
    last_title: String,
    allow_close: bool,
    /// Hardware 3D view; `None` without a usable wgpu device (wireframe only).
    gfx: Option<Gfx>,
    gfx_probed: bool,
    /// Selection seen at the end of the last frame (for "Previous selection").
    last_selection: Selection,
    /// A recovery file found on opening or start-up, waiting for Restore / Discard.
    pub(crate) recovery_offer: Option<Box<Recovery>>,
    /// The Keystone style was put into the context (first frame).
    styled: bool,
    /// Per-user settings: recent models, theme, New model defaults.
    pub(crate) settings: crate::settings::SettingsStore,
    /// The start page (File › Home).
    pub(crate) home: crate::home::HomePage,
    /// The command search (Ctrl+K).
    pub(crate) palette: crate::palette::CommandPalette,
    /// File › New from an existing model… window.
    pub(crate) new_from_existing: crate::NewFromExistingDialog,
    /// The theme preference seen last frame (a change is saved).
    pub(crate) theme_seen: Option<egui::ThemePreference>,
    /// The result colours seen last frame (a change is saved).
    pub(crate) colours_seen: Option<crate::colours::ResultColours>,
}

impl KeystoneApp {
    pub fn new(path: Option<PathBuf>) -> Self {
        let mut state = State::new(keystone_loads::combinations::with_code_combinations(templates::portal_frame_2d(3, 6.0, 4, 3.5)));
        let windows = Windows::new(&mut state);
        let mut app = Self {
            state,
            dialogs: Dialogs::default(),
            edit: EditDialogs::default(),
            inspector: Inspector::default(),
            windows,
            tables: TablesView::default(),
            table_editor: TableEditor::default(),
            info: InfoPopup::default(),
            navigator: crate::panels::navigator::Navigator::default(),
            history: HistoryWindow::default(),
            view_tools: Default::default(),
            aids: Default::default(),
            section_lists: Default::default(),
            show_explorer: true,
            show_inspector: true,
            pending: None,
            last_title: String::new(),
            allow_close: false,
            gfx: None,
            gfx_probed: false,
            last_selection: Selection::default(),
            recovery_offer: None,
            styled: false,
            settings: crate::settings::SettingsStore::in_memory(Default::default()),
            home: Default::default(),
            palette: Default::default(),
            new_from_existing: Default::default(),
            theme_seen: None,
            colours_seen: None,
        };
        if let Some(p) = path {
            app.open_path(p);
        }
        app
    }

    /// [`KeystoneApp::start`] with the settings of `KEYSTONE_SETTINGS_DIR`
    /// when it is set, otherwise the default settings in memory: what tests
    /// start, so they never read or change the user's settings.
    pub fn with_recovery(path: Option<PathBuf>) -> Self {
        Self::start(path, crate::settings::SettingsStore::from_env())
    }

    /// The application as `main` starts it (with
    /// [`crate::settings::SettingsStore::user`]): autosave to recovery files
    /// on (every 60 s, or `KEYSTONE_AUTOSAVE_SECONDS`; 0 turns it off), and,
    /// without a model to open, Home (or the New model window when Home is
    /// turned off) with a banner to restore an unsaved model left by a crash.
    pub fn start(path: Option<PathBuf>, settings: crate::settings::SettingsStore) -> Self {
        Self::start_in(path, settings, None)
    }

    /// [`KeystoneApp::start`] with the recovery files of models never saved
    /// in `recovery_dir` (tests; `None`: `KEYSTONE_RECOVERY_DIR` or the
    /// per-user folder).
    pub fn start_in(path: Option<PathBuf>, settings: crate::settings::SettingsStore, recovery_dir: Option<PathBuf>) -> Self {
        let mut app = Self::new(None);
        if recovery_dir.is_some() {
            app.state.session.autosave.dir = recovery_dir;
        }
        app.settings = settings;
        if let Some(m) = app.settings.take_message() {
            app.state.status = m;
        }
        if let Some(d) = app.settings.settings.new_model.clone() {
            app.dialogs.new_model.set_defaults(d.standards, d.units);
        }
        let seconds = std::env::var("KEYSTONE_AUTOSAVE_SECONDS").ok().and_then(|s| s.trim().parse::<u64>().ok());
        let autosave = &mut app.state.session.autosave;
        autosave.enabled = seconds != Some(0);
        if let Some(s) = seconds.filter(|&s| s > 0) {
            autosave.interval = std::time::Duration::from_secs(s);
        }
        match path {
            Some(p) => app.open_path(p),
            None => {
                // Started without a file: an empty model and the New model window,
                // so the engineer starts from their own grid, not an example.
                app.state.replace_model(Model::new("Untitled"), None);
                app.windows = Windows::new(&mut app.state);
                let dir = app.state.session.autosave.dir.clone().or_else(recovery::default_recovery_dir);
                let mut offered = false;
                for found in dir.map(|d| recovery::unsaved_recoveries(&d)).unwrap_or_default() {
                    if app.offer_recovery(found) {
                        offered = true;
                        break;
                    }
                }
                // Home shows the recovery offer as a banner; without Home the prompt asks.
                app.home.open = app.settings.settings.show_home_at_startup;
                app.dialogs.new_model.open = !offered && !app.home.open;
            }
        }
        app
    }

    /// The recovery file waiting for Restore / Discard, if any.
    pub fn recovery_offer(&self) -> Option<&Recovery> {
        self.recovery_offer.as_deref()
    }

    /// Offers a recovery file found by a check (true), or reports one that
    /// cannot be read in the status line.
    fn offer_recovery(&mut self, check: RecoveryCheck) -> bool {
        if let Some(message) = check.message() {
            self.state.status = message;
        }
        match check {
            RecoveryCheck::Found(r) => {
                self.recovery_offer = Some(r);
                true
            }
            _ => false,
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// Opens View › Background layers… with the DXF file at `path` read
    /// into a new layer (not applied yet). Also used for DXF and DWG files
    /// dropped on the window.
    pub fn import_background(&mut self, path: &std::path::Path) {
        self.dialogs.background.open(&self.state);
        self.dialogs.background.import_path(&self.state, path);
    }

    pub fn state_mut(&mut self) -> &mut State {
        &mut self.state
    }

    /// The tiled model windows (the active one is checked out into the state).
    pub fn windows(&self) -> &Windows {
        &self.windows
    }

    pub fn windows_mut(&mut self) -> (&mut Windows, &mut State) {
        (&mut self.windows, &mut self.state)
    }

    /// True once the hardware 3D view has been set up on a wgpu device.
    pub fn gpu_available(&self) -> bool {
        self.gfx.is_some()
    }

    /// Statistics of the hardware view (scene builds, frames rendered/skipped).
    pub fn gfx_stats(&self) -> Option<GfxStats> {
        self.gfx.as_ref().map(|g| g.stats())
    }

    /// Number of model windows holding GPU render targets.
    pub fn gpu_window_count(&self) -> usize {
        self.gfx.as_ref().map_or(0, |g| g.window_count())
    }

    /// True while Design > Optimise steel sections… runs in the background.
    pub fn optimisation_running(&self) -> bool {
        self.section_lists.optimise.running()
    }

    /// Analysis against design sections for the current analysis, once the
    /// verify window has compared them: (members whose design section
    /// differs, auto-select members).
    pub fn verified_sections(&self) -> Option<(usize, usize)> {
        match self.section_lists.verify.current(&self.state)? {
            Ok(c) => Some((c.differences.len(), c.members)),
            Err(_) => None,
        }
    }

    /// The docked table editor.
    /// The Groups, Select by and Rule-based selection windows, with the state.
    pub fn selection_windows(
        &mut self,
    ) -> (&mut crate::GroupsDialog, &mut crate::SelectByDialog, &mut crate::RulesDialog, &mut State) {
        let d = &mut self.dialogs;
        (&mut d.groups, &mut d.select_by, &mut d.rules, &mut self.state)
    }

    /// The Select › Find by label window, with the state.
    pub fn find_window(&mut self) -> (&mut crate::FindDialog, &mut State) {
        (&mut self.dialogs.find, &mut self.state)
    }

    /// The Define › Named property sets window, with the state.
    pub fn named_sets_window(&mut self) -> (&mut crate::NamedSetsDialog, &mut State) {
        (&mut self.dialogs.named_sets, &mut self.state)
    }

    /// The View › Set view angles window, with the state.
    pub fn view_angles_window(&mut self) -> (&mut crate::views::angles::ViewAnglesWindow, &mut State) {
        (&mut self.view_tools.angles, &mut self.state)
    }

    /// The File › New model window.
    pub fn new_model_window(&mut self) -> &mut crate::NewModelDialog {
        &mut self.dialogs.new_model
    }

    /// The Define › Grid systems window, with the state.
    pub fn grid_window(&mut self) -> (&mut crate::GridDialog, &mut State) {
        (&mut self.dialogs.grid, &mut self.state)
    }

    /// The Storeys, Section cuts and Storey response windows, with the state.
    pub fn building_windows(&mut self) -> (&mut crate::StoreysDialog, &mut crate::SectionCutsDialog, &mut crate::StoreyPlot, &mut State) {
        let d = &mut self.dialogs;
        (&mut d.storeys, &mut d.section_cuts, &mut d.storey_plot, &mut self.state)
    }

    /// The Result lines window, with the state.
    pub fn result_lines_window(&mut self) -> (&mut crate::ResultLinesDialog, &mut State) {
        (&mut self.dialogs.result_lines, &mut self.state)
    }

    pub fn table_editor(&self) -> &TableEditor {
        &self.table_editor
    }

    pub fn table_editor_mut(&mut self) -> (&mut TableEditor, &mut State) {
        (&mut self.table_editor, &mut self.state)
    }

    /// The object shown in the information window, if open.
    pub fn info_target(&self) -> Option<crate::viewport::Picked> {
        self.info.target
    }

    /// The navigator panel (data tree, display, views and results).
    pub fn navigator(&self) -> &crate::panels::navigator::Navigator {
        &self.navigator
    }

    pub fn navigator_mut(&mut self) -> &mut crate::panels::navigator::Navigator {
        &mut self.navigator
    }

    /// True while the empty-space context menu is open.
    pub fn context_menu_open(&self) -> bool {
        self.info.menu.is_some()
    }

    /// Opens the section library's import window on a table text, as
    /// "Import table…" does after the file dialog.
    pub fn import_section_table(&mut self, file_name: &str, text: &str) {
        self.dialogs.sections.library.import_text(file_name, text);
    }

    fn open_path(&mut self, path: PathBuf) {
        match keystone_io::load_document(&path) {
            Ok(doc) => {
                self.settings.opened(&path, Some(&doc.model));
                self.state.replace_model(doc.model, Some(path.clone()));
                self.state.design.settings = doc.design;
                self.state.session.workspace = doc.workspace;
                self.state.load_workspace();
                self.state.status = format!("Opened {}", path.display());
                self.offer_recovery(recovery::check_recovery(&path));
                self.home.open = false;
            }
            Err(e) => self.state.status = format!("Could not open {}: {e}", path.display()),
        }
    }

    /// Runs `p` now if there are no unsaved changes, otherwise asks first.
    pub(crate) fn request(&mut self, p: Pending) {
        if self.state.dirty {
            self.pending = Some(p);
        } else {
            self.perform(p);
        }
    }

    fn perform(&mut self, p: Pending) {
        match p {
            Pending::Replace(m, path) => {
                // A new model of project standards gets their design codes, editions and NDPs.
                let design = path.is_none().then(|| m.standards.as_ref().map(keystone_design::DesignSettings::for_standards)).flatten();
                self.state.replace_model(*m, path);
                if let Some((settings, notes)) = design {
                    self.state.design.settings = settings;
                    if !notes.is_empty() {
                        self.state.status = notes.join("; ");
                    }
                }
                self.home.open = false;
            }
            Pending::OpenPath(path) => self.open_path(path),
            Pending::FromDefinitions(m, design) => {
                let n = m.materials.len() + m.sections.len() + m.patterns.len() + m.cases.len() + m.combos.len();
                self.state.replace_model(*m, None);
                self.state.design.settings = *design;
                self.state.status = format!("New model with {n} definitions copied (materials, sections, load patterns, cases, combinations and more)");
                self.home.open = false;
            }
            Pending::Open => {
                if let Some(path) = rfd::FileDialog::new().add_filter("Keystone model", &[keystone_io::EXTENSION]).pick_file() {
                    self.open_path(path);
                }
            }
            Pending::Quit => {
                // The changes were saved or discarded: no recovery file is kept.
                self.state.session.delete_recovery();
                self.allow_close = true;
            }
        }
    }

    pub(crate) fn save(&mut self, save_as: bool) -> bool {
        let path = match (&self.state.path, save_as) {
            (Some(p), false) => Some(p.clone()),
            _ => rfd::FileDialog::new()
                .add_filter("Keystone model", &[keystone_io::EXTENSION])
                .set_file_name(format!("{}.{}", self.state.model.title.replace(' ', "_"), keystone_io::EXTENSION))
                .save_file(),
        };
        let Some(path) = path else { return false };
        match self.state.session.save_as(&path) {
            Ok(()) => {
                self.state.status = format!("Saved {}", path.display());
                self.settings.opened(&path, Some(&self.state.session.model));
                true
            }
            Err(e) => {
                self.state.status = format!("Save failed: {e}");
                false
            }
        }
    }

    pub(crate) fn model_statistics(&mut self) {
        let m = &self.state.model;
        let loads = m.joint_loads.len() + m.frame_loads.len() + m.area_loads.len();
        self.state.messages = vec![
            keystone_core::Message::info(format!("Model: {}", m.title)),
            keystone_core::Message::info(format!("{} joints, {} frames, {} areas", m.joints.len(), m.frames.len(), m.areas.len())),
            keystone_core::Message::info(format!("{} materials, {} frame sections, {} shell sections", m.materials.len(), m.sections.len(), m.shell_sections.len())),
            keystone_core::Message::info(format!("{} load patterns with {loads} loads, {} load cases, {} combinations", m.patterns.len(), m.cases.len(), m.combos.len())),
            keystone_core::Message::info(format!("Grid: {} x {} x {} lines", m.grid.x.len(), m.grid.y.len(), m.grid.z.len())),
        ];
        self.state.show_messages = true;
    }

    pub(crate) fn set_tool(&mut self, tool: Tool) {
        self.state.tool = tool;
        self.state.select_line = false;
        self.state.draw_cut = false;
        self.state.draw_result_line = false;
        self.state.draw_from = None;
        self.state.area_draft.clear();
        self.state.floor.draft.clear();
        self.state.polygon = Default::default();
        if tool != Tool::Select {
            self.state.group_brush = None;
        }
        if tool != Tool::Select && self.state.results.is_some() {
            self.state.result_view = ResultView::None;
        }
    }

    pub(crate) fn set_view(&mut self, view: ViewPlane) {
        self.state.view = view;
        self.state.fit_requested = true;
        if view != ViewPlane::ThreeD {
            self.state.flying = false;
        }
    }

    /// Starts or ends fly-through navigation in the active window.
    pub(crate) fn toggle_fly(&mut self) {
        let s = &mut self.state;
        if s.flying {
            s.flying = false;
            s.status = "Fly-through ended".into();
            return;
        }
        if s.view != ViewPlane::ThreeD {
            s.view = ViewPlane::ThreeD;
            s.fit_requested = true;
        }
        s.camera.perspective = true;
        // Start near eye level rather than looking straight down.
        if s.camera.pitch.abs() > 45f64.to_radians() {
            s.camera.pitch = 15f64.to_radians();
        }
        let (lo, hi) = s.model.bounds();
        s.fly_speed = (keystone_core::distance(lo, hi) * 0.25).max(0.5);
        s.flying = true;
        s.status = "Fly-through: W/A/S/D/Q/E move, right-drag looks, wheel sets speed, Esc leaves".into();
    }

    /// Moves the fly-through camera with the keys held down.
    fn fly_keys(&mut self, ctx: &egui::Context) {
        if !self.state.flying || ctx.egui_wants_keyboard_input() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.state.flying = false;
            self.state.status = "Fly-through ended".into();
            return;
        }
        let (dt, keys) = ctx.input(|i| (i.stable_dt.min(0.1) as f64, [Key::W, Key::S, Key::A, Key::D, Key::Q, Key::E].map(|k| i.key_down(k))));
        if keys.iter().any(|&k| k) {
            let step = self.state.fly_speed * dt;
            let axis = |pos: bool, neg: bool| (pos as i32 - neg as i32) as f64 * step;
            let [w, s, a, d, q, e] = keys;
            self.state.camera.fly_move(axis(d, a), axis(w, s), axis(e, q));
            ctx.request_repaint();
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        if !typing && !self.home.open {
            crate::drawing::keys(ctx, &mut self.state);
        }
        self.fly_keys(ctx);
        // The command search's second shortcut (Ctrl+K is in the command table).
        if ctx.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::P))) {
            self.palette.show_palette();
        }
        let flying = self.state.flying;
        for c in shortcut_commands() {
            let sc = c.shortcut.expect("shortcut");
            // Bare keys are for the model view, not for text fields.
            if (typing && !sc.modifiers.command) || ((flying || self.home.open) && c.tool_key) || !c.is_enabled(&self.state) {
                continue;
            }
            if ctx.input_mut(|i| i.consume_shortcut(&sc)) {
                if let Some(f) = c.execute {
                    f(self, ctx);
                }
            }
        }
        if typing {
            return;
        }
        let pressed = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if !flying && pressed(Modifiers::NONE, Key::Backspace) {
            self.state.delete_selection();
        }
        if self.state.drafting_polygon() && self.state.area_draft.len() >= 3 && pressed(Modifiers::NONE, Key::Enter) {
            self.state.finish_area();
        }
        if self.state.tool == Tool::DrawLoadArea && self.state.floor.draft.len() >= 3 && pressed(Modifiers::NONE, Key::Enter) {
            self.state.finish_floor_polygon();
        }
        if self.state.polygon.points.len() >= 3 && pressed(Modifiers::NONE, Key::Enter) {
            self.state.polygon.close = true;
        }
        // Escape closes open menus and popups first (egui handles those).
        if !egui::Popup::is_any_open(ctx) && !self.palette.open && pressed(Modifiers::NONE, Key::Escape) {
            if self.home.open {
                if self.home_can_close() {
                    self.home.open = false;
                }
            } else if self.info.menu.is_some() {
                self.info.menu = None;
            } else if self.state.draw_from.is_some() {
                self.state.draw_from = None;
            } else if !self.state.area_draft.is_empty() {
                self.state.area_draft.clear();
            } else if !self.state.floor.draft.is_empty() {
                self.state.floor.draft.clear();
            } else if !self.state.polygon.points.is_empty() {
                self.state.polygon = Default::default();
                self.state.status = "Polygon selection cancelled".into();
            } else if self.state.group_brush.is_some() {
                self.state.set_group_brush(None);
            } else if !self.state.find_marker.is_empty() || self.state.find_mesh.is_some() {
                self.state.find_marker.clear();
                self.state.find_mesh = None;
            } else if self.state.tool != Tool::Select {
                self.state.tool = Tool::Select;
            } else {
                self.state.selection.clear();
            }
        }
    }

    fn confirm_window(&mut self, ctx: &egui::Context) {
        if self.pending.is_none() {
            return;
        }
        let mut choice = None;
        crate::util::dialog(ctx, "Unsaved changes").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label("The model has unsaved changes.");
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    choice = Some(0);
                }
                if ui.button("Discard").clicked() {
                    choice = Some(1);
                }
                if ui.button("Cancel").clicked() {
                    choice = Some(2);
                }
            });
        });
        match choice {
            Some(0) => {
                if self.save(false) {
                    if let Some(p) = self.pending.take() {
                        self.perform(p);
                    }
                }
            }
            Some(1) => {
                if let Some(p) = self.pending.take() {
                    self.perform(p);
                }
            }
            Some(_) => self.pending = None,
            None => {}
        }
    }

    /// The Restore / Discard prompt for a recovery file found on opening.
    fn recovery_window(&mut self, ctx: &egui::Context) {
        // Home shows the offer as a banner instead.
        if self.home.open {
            return;
        }
        let Some(offer) = &self.recovery_offer else { return };
        let Some(choice) = crate::dialogs::recovery::prompt(ctx, offer) else { return };
        self.resolve_recovery(choice);
    }

    /// Restores or discards the recovery file on offer.
    pub(crate) fn resolve_recovery(&mut self, choice: crate::dialogs::recovery::RecoveryChoice) {
        let Some(offer) = self.recovery_offer.take() else { return };
        let offer = *offer;
        let time = recovery::format_time(offer.modified);
        match choice {
            crate::dialogs::recovery::RecoveryChoice::Restore => {
                self.home.open = false;
                self.state.status = match self.state.restore_recovery(offer) {
                    Ok(()) => format!("Restored the unsaved changes from {time}"),
                    Err(e) => format!("Restored the unsaved changes from {time} (the recovery file could not be moved: {e})"),
                };
            }
            crate::dialogs::recovery::RecoveryChoice::Discard => {
                self.state.status = match recovery::discard_recovery(&offer) {
                    Ok(()) => format!("Discarded the unsaved changes from {time}"),
                    Err(e) => format!("Could not delete the recovery file {}: {e}", offer.file.display()),
                };
            }
        }
    }

    /// Writes the recovery file in the background when it is due (autosave).
    fn autosave(&mut self, ctx: &egui::Context) {
        if let Some(AutosaveEvent::Failed(e)) = self.state.session.autosave_tick() {
            self.state.status = format!("Autosave failed: {e}");
        }
        if self.state.session.autosave_running() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        } else if let Some(due) = self.state.session.autosave_due_in() {
            ctx.request_repaint_after(due);
        }
    }

    /// Keeps the model window background matched to the interface theme
    /// until a colour is chosen (Options › Colours).
    fn follow_theme(&mut self, ctx: &egui::Context) {
        let s = &mut self.state;
        if s.background_auto.is_some_and(|c| c != s.background) {
            s.background_auto = None;
        }
        if s.background_auto.is_some() {
            let themed = if ctx.theme() == egui::Theme::Dark { DEFAULT_BACKGROUND } else { LIGHT_BACKGROUND };
            s.background = themed;
            s.background_auto = Some(themed);
        }
    }

    /// Remembers the selection before each change (Select > Previous selection).
    fn track_selection(&mut self) {
        if self.state.selection != self.last_selection {
            if !self.last_selection.is_empty() {
                self.state.previous_selection = self.last_selection.clone();
            }
            self.last_selection = self.state.selection.clone();
        }
    }
}

impl eframe::App for KeystoneApp {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.gfx_probed {
            self.gfx_probed = true;
            self.gfx = frame.wgpu_render_state().and_then(Gfx::try_new);
        }
        self.state.gpu = self.gfx.is_some();
        if !self.styled {
            self.styled = true;
            crate::theme::apply(&ctx);
            // Lay this first frame out again in the new style.
            ctx.request_discard("Keystone style");
        }
        self.settings_frame(&ctx);
        self.follow_theme(&ctx);
        self.state.poll_analysis();
        self.state.sync_workspace();
        crate::design::update(&mut self.state, &ctx);
        crate::widgets::set_parameters(&ctx, &self.state.model.parameters);
        self.table_editor.take_escape(&ctx);
        self.shortcuts(&ctx);
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        let mut opened = false;
        for path in dropped {
            if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dxf") || e.eq_ignore_ascii_case("dwg")) {
                self.import_background(&path);
            } else if !opened && path.extension().is_some_and(|e| e.eq_ignore_ascii_case(keystone_io::EXTENSION)) {
                // A model dropped on the window opens (asking about unsaved changes first).
                opened = true;
                self.request(Pending::OpenPath(path));
            } else if !opened {
                self.state.status = format!("{} was not opened: drop a Keystone model (.{}) or a DXF drawing", path.display(), keystone_io::EXTENSION);
            }
        }
        crate::home::drop_hint(&ctx);

        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            if self.state.dirty {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.pending = Some(Pending::Quit);
            } else {
                self.state.session.delete_recovery();
            }
        }
        if self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        egui::Panel::top("menu").show(ui, |ui| menus::menu_bar(ui, self));
        if self.home.open {
            // Home takes the whole workspace: no toolbars, panels or model windows.
            egui::Panel::bottom("status").show(ui, |ui| status_bar::show(ui, self));
            crate::util::set_workspace(&ctx, ui.available_rect_before_wrap());
            let fill = crate::theme::colors(ui).panel;
            egui::CentralPanel::default().frame(egui::Frame::NONE.fill(fill)).show(ui, |ui| self.home_page(ui));
        } else {
            self.workbench(ui, &ctx);
        }
        self.windows_and_dialogs(&ctx);
    }
}

impl KeystoneApp {
    /// The toolbars, side panels, table editor and model windows.
    fn workbench(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        egui::Panel::top("toolbar").show(ui, |ui| toolbars::top(ui, self));
        egui::Panel::bottom("status").show(ui, |ui| status_bar::show(ui, self));
        crate::util::set_workspace(ctx, ui.available_rect_before_wrap());
        egui::Panel::left("tool_strip").resizable(false).exact_size(36.0).show(ui, |ui| toolbars::strip(ui, self));
        if self.show_explorer {
            egui::Panel::left("navigator").default_size(240.0).min_size(200.0).show(ui, |ui| crate::panels::navigator::show(ui, self));
        }
        if self.show_inspector {
            egui::Panel::right("inspector").default_size(310.0).show(ui, |ui| crate::panels::properties::panel(ui, &mut self.state, &mut self.inspector));
            if let Some(target) = self.inspector.take_load_request() {
                self.dialogs.loads.open(target, &self.state);
            }
        }
        // Docked under the model windows, between the side panels.
        self.table_editor.show(ui, &mut self.state);
        let mut request = None;
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            request = self.windows.show(ui, &mut self.state, self.gfx.as_mut());
        });
        if let Some(r) = request {
            self.info.open(r.pos, r.picked, ctx.cumulative_frame_nr());
        }
    }

    /// The floating windows over the workbench or Home, the prompts, the
    /// command search, autosave and the window title.
    fn windows_and_dialogs(&mut self, ctx: &egui::Context) {
        let ctx = ctx.clone();
        if let Some(m) = self.dialogs.show(&ctx, &mut self.state) {
            // The next New model window starts with these standards and units.
            let d = &self.dialogs.new_model;
            let defaults = crate::settings::NewModelDefaults { standards: d.standards.clone(), units: d.units() };
            self.settings.update(|s| s.new_model = Some(defaults));
            self.request(Pending::Replace(Box::new(m), None));
        }
        if let Some((m, design)) = self.new_from_existing.show(&ctx) {
            self.request(Pending::FromDefinitions(Box::new(m), Box::new(design)));
        }
        // A command asked for by a window (a message's "Open …" button).
        if let Some(id) = self.state.run_command.take() {
            let c = crate::layout::commands::command(id);
            if let (Some(f), true) = (c.execute, c.is_enabled(&self.state)) {
                f(self, &ctx);
            }
        }
        self.edit.show(&ctx, &mut self.state);
        self.aids.show(&ctx, &mut self.state);
        self.section_lists.show(&ctx, &mut self.state);
        self.tables.show(&ctx, &mut self.state);
        self.history.show(&ctx, &mut self.state);
        let active_window = format!("window {} ({})", self.windows.active + 1, self.windows.title(&self.state, self.windows.active));
        self.view_tools.show(&ctx, &mut self.state, &active_window);
        self.info.show(&ctx, &mut self.state);
        crate::design::show_windows(&ctx, &mut self.state);
        info_popup::context_menu(&ctx, self);
        crate::dialogs::model_check::show(&ctx, &mut self.state);
        crate::dialogs::model_review::show(&ctx, &mut self.state);
        crate::dialogs::run_panel::show(&ctx, &mut self.state);
        crate::dialogs::member_diagram::show(&ctx, &mut self.state);
        crate::palette::show(&ctx, self);
        self.confirm_window(&ctx);
        self.recovery_window(&ctx);
        self.autosave(&ctx);
        self.state.report_lock_refusal();

        if let Some(gfx) = &mut self.gfx {
            gfx.end_frame();
        }
        self.track_selection();
        let title = self.state.title();
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
        if self.state.job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}
