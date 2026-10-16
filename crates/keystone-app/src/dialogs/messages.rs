//! Analysis messages window.

use super::*;

pub(crate) fn messages_window(ctx: &Context, state: &mut State) {
    if !state.show_messages {
        return;
    }
    let mut open = true;
    crate::util::dialog(ctx, "Analysis messages").open(&mut open).default_width(520.0).show(ctx, |ui| {
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for m in &state.messages {
                let text = if m.starts_with("Warning") || m.starts_with("Analysis failed") {
                    RichText::new(m).color(ui.visuals().warn_fg_color)
                } else {
                    RichText::new(m)
                };
                ui.label(text);
            }
        });
    });
    state.show_messages = open;
}
