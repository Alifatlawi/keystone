//! Help › About window.

use super::*;

pub(crate) fn about_window(ctx: &Context, open: &mut bool) {
    crate::util::dialog(ctx, "About Keystone").open(open).collapsible(false).resizable(false).show(ctx, |ui| {
        ui.heading("Keystone");
        ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
        ui.label("Structural analysis for frames and shells: linear static, P-Delta, modal and response spectrum analysis.");
        ui.label("All calculations use SI units internally.");
    });
}
