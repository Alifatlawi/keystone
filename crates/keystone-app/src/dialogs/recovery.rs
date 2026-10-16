//! The "Restore unsaved changes" prompt shown when a recovery file left by a
//! crash is found (see `keystone_session::recovery`).

use eframe::egui::{self, Context};
use keystone_session::Recovery;
use keystone_session::recovery::format_time;

/// What the user chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryChoice {
    Restore,
    Discard,
}

/// Shows the prompt for `offer`; returns the choice once made.
pub fn prompt(ctx: &Context, offer: &Recovery) -> Option<RecoveryChoice> {
    let mut choice = None;
    let what = match &offer.original {
        Some(p) => format!(
            "Keystone found changes to {} that were not saved: the program may have stopped unexpectedly.",
            p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
        ),
        None => "Keystone found a model that was never saved: the program may have stopped unexpectedly.".into(),
    };
    crate::util::dialog(ctx, "Unsaved changes found").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        ui.label(what);
        ui.label(format!("Restore unsaved changes from {}?", format_time(offer.modified)));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("Restore").clicked() {
                choice = Some(RecoveryChoice::Restore);
            }
            if ui.button("Discard").clicked() {
                choice = Some(RecoveryChoice::Discard);
            }
        });
    });
    choice
}
