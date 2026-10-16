//! Keystone desktop application.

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
    eframe::run_native("Keystone", options, Box::new(move |_cc| Ok(Box::new(keystone_app::KeystoneApp::with_recovery(path)))))
}
