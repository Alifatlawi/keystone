//! Keystone desktop application.

// Release builds on Windows start without a console window next to the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use eframe::egui;

fn main() -> eframe::Result {
    let path = std::env::args().nth(1).map(std::path::PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Keystone")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native("Keystone", options, Box::new(move |cc| {
        // The light theme by default (Options › Colours offers dark and the
        // system setting; the choice is kept in the user's settings).
        cc.egui_ctx.set_theme(egui::ThemePreference::Light);
        Ok(Box::new(keystone_app::KeystoneApp::start(path, keystone_app::settings::SettingsStore::user())))
    }))
}
