//! Keystone desktop application (library part, shared by the binary and UI tests).

pub mod app;
mod camera;
mod dialogs;
mod edit_dialogs;
pub mod layout;
pub mod navigator;
mod panels;
pub mod render;
pub mod state;
mod tables_view;
mod util;
pub mod viewport;
mod widgets;

pub use app::KeystoneApp;
