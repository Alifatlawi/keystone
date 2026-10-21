//! Home (start page), recent models, File › Open recent, dropping a model
//! on the window, New from an existing model and the command search.
//!
//! The plain tests run with the others. The screenshot tests need a GPU
//! adapter and are ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test home -- --ignored --test-threads=1`
//!
//! Every app here is started with settings in memory and its own recovery
//! folder: the user's real settings and recovery files are never touched.

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::layout::commands::{Cmd, command};
use keystone_app::settings::{RecentModel, Settings, SettingsStore};
use keystone_session::Session;
use std::path::{Path, PathBuf};

/// 2026-10-16 09:00 UTC: "now" on Home in these tests.
const NOW: u64 = 1_792_141_200;

fn out_dir() -> PathBuf {
    std::env::var("KEYSTONE_UI_SHOTS").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-shots"))
}

fn shot(h: &mut Harness<'_, KeystoneApp>, name: &str) {
    std::fs::create_dir_all(out_dir()).unwrap();
    h.run_steps(4);
    let img = h.render().expect("render failed");
    img.save(out_dir().join(format!("{name}.png"))).expect("save failed");
}

fn verification(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification").join(name)
}

/// A fresh folder for one test.
fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("keystone-home-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Copies of the verification models as an engineer's project files, and
/// one entry whose file has gone.
fn projects(dir: &Path) -> Vec<RecentModel> {
    let files = [
        ("2026 Office tower", "office-tower", "building.ksm", 2 * 3600, true),
        ("Footbridge Nord", "footbridge-frame", "portal.ksm", 26 * 3600, false),
        ("2026 Office tower", "tower-podium-slabs", "slab.ksm", 3 * 86_400, false),
        ("Archive", "warehouse-hall", "", 12 * 86_400, false),
    ];
    files
        .iter()
        .map(|&(folder, name, source, age, pinned)| {
            let d = dir.join(folder);
            std::fs::create_dir_all(&d).unwrap();
            let path = d.join(format!("{name}.ksm"));
            if !source.is_empty() {
                std::fs::copy(verification(source), &path).unwrap();
            }
            RecentModel { path, name: name.into(), last_opened: NOW - age, pinned }
        })
        .collect()
}

fn store(recent: Vec<RecentModel>) -> SettingsStore {
    SettingsStore::in_memory(Settings { recent, ..Settings::default() })
}

fn builder(theme: egui::Theme) -> egui_kittest::HarnessBuilder<KeystoneApp> {
    Harness::builder().with_size([1440.0, 900.0]).with_step_dt(0.05).with_theme(theme).with_accessibility_check(false)
}

/// The app as started without a file, with `settings` and an empty
/// recovery folder of its own.
fn start(settings: SettingsStore, recovery: PathBuf, gpu: bool, theme: egui::Theme) -> Harness<'static, KeystoneApp> {
    let mut settings = Some(settings);
    let make = move |_: &mut eframe::CreationContext<'_>| {
        let mut app = KeystoneApp::start_in(None, settings.take().expect("built once"), Some(recovery.clone()));
        app.home_mut().now = Some(NOW);
        app.home_mut().example_dirs = Some(vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification")]);
        app
    };
    let b = builder(theme);
    let mut h = if gpu { b.wgpu().build_eframe(make) } else { b.build_eframe(make) };
    h.run_steps(4);
    h
}

/// Steps until the recent models' previews are made (background thread).
fn wait_for_previews(h: &mut Harness<'_, KeystoneApp>) {
    for _ in 0..600 {
        h.run_steps(1);
        if h.state().home().previews_pending() == 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    h.run_steps(2);
}

fn run(h: &mut Harness<'_, KeystoneApp>, cmd: Cmd) {
    let ctx = h.ctx.clone();
    (command(cmd).execute.expect("implemented"))(h.state_mut(), &ctx);
    h.run_steps(3);
}

/// A recovery file of a never-saved model left by a process that crashed.
fn crashed_recovery(dir: &Path) -> keystone_core::Model {
    let mut s = Session::new(keystone_core::templates::portal_frame_2d(2, 6.0, 2, 3.5));
    s.autosave.enabled = true;
    s.autosave.dir = Some(dir.to_path_buf());
    let j = s.model.joints.first_id().unwrap();
    s.edit("Moved joint", |m| m.joints[j].position[2] += 0.5).expect("a change");
    let edited = s.model.clone();
    let own = s.write_recovery_now().unwrap();
    std::fs::rename(&own, dir.join("untitled-2000000000-7.ksm.recovery")).unwrap();
    std::mem::forget(s);
    edited
}

// ---- Plain tests ------------------------------------------------------------------------------

#[test]
fn home_at_start_up_opens_a_recent_model_and_keeps_the_list() {
    let dir = temp("open");
    let mut h = start(store(projects(&dir)), dir.join("recovery"), false, egui::Theme::Light);
    assert!(h.state().home().open, "Home instead of the New model window");
    assert!(!h.state_mut().new_model_window().open);
    // Pinned first, then newest first; the missing file is listed too.
    for name in ["office-tower", "footbridge-frame", "tower-podium-slabs", "warehouse-hall"] {
        assert!(h.query_by_label(name).is_some(), "{name} listed");
    }
    h.get_by_label("footbridge-frame").click();
    h.run_steps(4);
    let app = h.state();
    assert!(!app.home().open, "opening a model closes Home: {}", app.state().status);
    assert_eq!(app.state().path.as_ref().and_then(|p| p.file_stem()).unwrap(), "footbridge-frame");
    let order = keystone_app::settings::recent::ordered(&app.settings().settings.recent);
    assert_eq!(order[0].name, "office-tower", "the pinned model stays first");
    assert_eq!(order[1].name, "footbridge-frame", "the opened model is the newest");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn keyboard_search_and_enter_open_a_model() {
    let dir = temp("keys");
    let mut h = start(store(projects(&dir)), dir.join("recovery"), false, egui::Theme::Light);
    h.state_mut().home_mut().search = "tower".into();
    h.run_steps(2);
    assert!(h.query_by_label("footbridge-frame").is_none(), "filtered out");
    // Down moves to the second match (the slab model), Enter opens it.
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert_eq!(h.state().state().path.as_ref().and_then(|p| p.file_stem()).unwrap(), "tower-podium-slabs");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn pin_and_remove_from_home() {
    let dir = temp("pin");
    let mut h = start(store(projects(&dir)), dir.join("recovery"), false, egui::Theme::Light);
    h.get_by_label("tower-podium-slabs").hover();
    h.run_steps(2);
    h.get_by_label("Pin").click();
    h.run_steps(2);
    let order: Vec<String> = keystone_app::settings::recent::ordered(&h.state().settings().settings.recent).iter().map(|r| r.name.clone()).collect();
    assert_eq!(order[..2], ["office-tower", "tower-podium-slabs"], "pinned models first");
    h.get_by_label("warehouse-hall").hover();
    h.run_steps(2);
    assert!(h.query_by_label("Locate…").is_some(), "a missing file offers Locate…");
    h.get_by_label("Remove").click();
    h.run_steps(2);
    assert!(h.query_by_label("warehouse-hall").is_none());
    assert_eq!(h.state().settings().settings.recent.len(), 3);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn recovery_banner_restores_on_home() {
    let dir = temp("banner");
    let recovery = dir.join("recovery");
    std::fs::create_dir_all(&recovery).unwrap();
    let edited = crashed_recovery(&recovery);
    let mut h = start(store(Vec::new()), recovery.clone(), false, egui::Theme::Light);
    assert!(h.state().home().open);
    assert!(h.state().recovery_offer().is_some());
    h.get_by_label("Restore").click();
    h.run_steps(3);
    let app = h.state();
    assert!(app.recovery_offer().is_none());
    assert!(!app.home().open, "the restored model is shown");
    assert_eq!(app.state().model, edited);
    assert!(app.state().dirty);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn recovery_banner_discard_keeps_home() {
    let dir = temp("discard");
    let recovery = dir.join("recovery");
    std::fs::create_dir_all(&recovery).unwrap();
    crashed_recovery(&recovery);
    let mut h = start(store(Vec::new()), recovery.clone(), false, egui::Theme::Light);
    h.get_by_label("Discard").click();
    h.run_steps(3);
    assert!(h.state().recovery_offer().is_none());
    assert!(h.state().home().open);
    assert!(std::fs::read_dir(&recovery).unwrap().next().is_none(), "the recovery file is deleted");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn home_turned_off_starts_with_the_new_model_window() {
    let dir = temp("off");
    let settings = SettingsStore::in_memory(Settings { show_home_at_startup: false, ..Settings::default() });
    let mut h = start(settings, dir.join("recovery"), false, egui::Theme::Light);
    assert!(!h.state().home().open);
    assert!(h.state_mut().new_model_window().open);
    // File › Home brings it back; Ctrl+Shift+H is its shortcut.
    run(&mut h, Cmd::Home);
    assert!(h.state().home().open);
    std::fs::remove_dir_all(dir).ok();
}

/// A file dropped on the window (what the windowing layer hands egui).
#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

#[test]
fn theme_and_new_model_defaults_are_kept_between_runs() {
    use keystone_app::settings::{NewModelDefaults, ThemeChoice};
    let dir = temp("theme");
    let settings_dir = dir.join("settings");
    let us = keystone_core::ProjectStandards::for_region(keystone_core::Region::Us);
    SettingsStore::at(&settings_dir).update(|s| {
        s.theme = Some(ThemeChoice::Dark);
        s.new_model = Some(NewModelDefaults { standards: us.clone(), units: keystone_core::UnitSystem::KIP_FT_F });
    });
    let mut h = start(SettingsStore::at(&settings_dir), dir.join("recovery"), false, egui::Theme::Light);
    assert_eq!(h.ctx.options(|o| o.theme_preference), egui::ThemePreference::Dark, "the saved theme at start-up");
    let w = h.state_mut().new_model_window();
    assert_eq!(w.units(), keystone_core::UnitSystem::KIP_FT_F, "New model starts with the last units");
    assert_eq!(w.standards.region, us.region);
    // Options › Colours changes the theme: the choice is saved at once.
    h.ctx.set_theme(egui::ThemePreference::System);
    h.run_steps(2);
    assert_eq!(SettingsStore::at(&settings_dir).settings.theme, Some(ThemeChoice::System));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_dropped_model_opens_after_the_unsaved_prompt() {
    let dir = temp("drop");
    let file = dir.join("dropped.ksm");
    std::fs::copy(verification("portal.ksm"), &file).unwrap();
    let mut h = Harness::builder().with_size([1440.0, 900.0]).with_accessibility_check(false).build_eframe(|_| KeystoneApp::new(Some(verification("building.ksm"))));
    h.run_steps(3);
    h.state_mut().state_mut().edit("Move joint", |m| {
        let j = m.joints.ids().next().unwrap();
        m.joints[j].position[0] += 0.1;
    });
    h.input_mut().dropped_files.push(std::sync::Arc::new(Dropped(file.clone())));
    h.run_steps(3);
    assert!(h.query_by_label("Discard").is_some(), "asks about the unsaved changes first");
    h.get_by_label("Discard").click();
    h.run_steps(3);
    assert_eq!(h.state().state().path.as_deref(), Some(file.as_path()));
    assert_eq!(h.state().settings().settings.recent[0].name, "dropped");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn open_recent_menu_opens_and_clears() {
    let dir = temp("menu");
    let mut list = projects(&dir);
    list.retain(|r| r.path.exists());
    let mut h = start(store(list), dir.join("recovery"), false, egui::Theme::Dark);
    h.get_by_label("File").click();
    h.run_steps(2);
    h.get_by_label("Open recent").hover();
    h.run_steps(3);
    // Numbered, the pinned model first.
    assert!(h.query_by_label("1  office-tower").is_some(), "pinned entry listed first");
    h.get_by_label("2  footbridge-frame").click();
    h.run_steps(4);
    assert_eq!(h.state().state().path.as_ref().and_then(|p| p.file_stem()).unwrap(), "footbridge-frame");
    h.get_by_label("File").click();
    h.run_steps(2);
    h.get_by_label("Open recent").hover();
    h.run_steps(3);
    h.get_by_label("Clear list").click();
    h.run_steps(2);
    let left: Vec<&str> = h.state().settings().settings.recent.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(left, ["office-tower"], "only the pinned model stays");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn command_search_finds_and_runs_a_command() {
    let dir = temp("palette");
    let mut h = start(store(Vec::new()), dir.join("recovery"), false, egui::Theme::Dark);
    h.state_mut().state_mut().replace_model(keystone_core::templates::portal_frame_2d(2, 6.0, 2, 3.5), None);
    h.state_mut().home_mut().open = false;
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run_steps(3);
    assert!(h.state_mut().palette_mut().open, "Ctrl+K opens the search");
    h.event(egui::Event::Text("load pat".into()));
    h.run_steps(3);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert!(!h.state_mut().palette_mut().open, "running a command closes the search");
    assert_eq!(h.state().settings().settings.palette_recent, ["LoadPatterns"], "remembered for next time");
    let layer = keystone_app::palette::window_layer("Load patterns");
    assert!(h.ctx.memory(|m| m.areas().is_visible(&layer)), "the Load patterns window is open");
    // Ctrl+Shift+P opens it too, and Esc closes it.
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::P);
    h.run_steps(3);
    assert!(h.state_mut().palette_mut().open);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(!h.state_mut().palette_mut().open);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn new_from_an_existing_model_copies_definitions_only() {
    let dir = temp("from-existing");
    let mut h = start(store(Vec::new()), dir.join("recovery"), false, egui::Theme::Dark);
    run(&mut h, Cmd::NewFromExisting);
    h.state_mut().new_from_existing_window().set_source(&verification("building.ksm"));
    h.run_steps(3);
    h.get_by_label("Create").click();
    h.run_steps(4);
    let src = keystone_io::load_document(verification("building.ksm")).unwrap();
    let app = h.state();
    let m = &app.state().model;
    assert!(m.joints.is_empty() && m.frames.is_empty(), "no geometry");
    assert_eq!(m.sections, src.model.sections);
    assert_eq!(m.patterns, src.model.patterns);
    assert_eq!(m.combos, src.model.combos);
    assert_eq!(app.state().design.settings.steel.code, src.design.steel.code);
    assert!(app.state().path.is_none() && !app.home().open);
    std::fs::remove_dir_all(dir).ok();
}

// ---- Screenshots ------------------------------------------------------------------------------

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_home_pages() {
    let dir = temp("shots");
    // Empty list (first start), light theme.
    let mut h = start(store(Vec::new()), dir.join("recovery-empty"), true, egui::Theme::Light);
    shot(&mut h, "home_01_empty_light");
    drop(h);
    // Recent models with previews, a pinned one and a missing file.
    let mut h = start(store(projects(&dir)), dir.join("recovery-none"), true, egui::Theme::Light);
    wait_for_previews(&mut h);
    shot(&mut h, "home_02_recent_light");
    h.get_by_label("Open an example").click();
    h.run_steps(3);
    shot(&mut h, "home_03_examples_light");
    h.key_press(egui::Key::Escape);
    h.state_mut().home_mut().search = "tower".into();
    h.run_steps(3);
    shot(&mut h, "home_04_search_light");
    drop(h);
    // Recovered work, dark theme.
    let recovery = dir.join("recovery");
    std::fs::create_dir_all(&recovery).unwrap();
    crashed_recovery(&recovery);
    let mut h = start(store(projects(&dir)), recovery, true, egui::Theme::Dark);
    wait_for_previews(&mut h);
    shot(&mut h, "home_05_recovery_banner_dark");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_open_recent_and_command_search() {
    let dir = temp("shots-menu");
    let mut list = projects(&dir);
    list.retain(|r| r.name != "tower-podium-slabs");
    let mut h = start(store(list), dir.join("recovery"), true, egui::Theme::Dark);
    h.get_by_label("office-tower").click();
    h.run_steps(4);
    h.get_by_label("File").click();
    h.run_steps(2);
    h.get_by_label("Open recent").hover();
    h.run_steps(3);
    shot(&mut h, "home_06_open_recent_menu");
    h.key_press(egui::Key::Escape);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    for c in ["Run", "Combinations", "FrameSections"] {
        h.state_mut().settings_mut().update(|s| s.used_command(c));
    }
    run(&mut h, Cmd::Materials);
    run(&mut h, Cmd::CommandPalette);
    shot(&mut h, "palette_01_empty");
    h.event(egui::Event::Text("load".into()));
    h.run_steps(3);
    shot(&mut h, "palette_02_query");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    run(&mut h, Cmd::CommandPalette);
    h.event(egui::Event::Text("ldcmb".into()));
    h.run_steps(3);
    shot(&mut h, "palette_03_letters");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_new_from_existing_window() {
    let dir = temp("shots-copy");
    let mut h = start(store(Vec::new()), dir.join("recovery"), true, egui::Theme::Light);
    run(&mut h, Cmd::NewFromExisting);
    shot(&mut h, "new_from_existing_01_empty_light");
    h.state_mut().new_from_existing_window().set_source(&verification("mixed.ksm"));
    shot(&mut h, "new_from_existing_02_mixed_light");
    std::fs::remove_dir_all(dir).ok();
}
