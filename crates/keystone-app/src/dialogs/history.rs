//! The History window: every undoable change, oldest first, with the current
//! state highlighted. Clicking a step undoes or redoes up to it.

use crate::state::State;
use eframe::egui::{self, Align, Context, Layout, RichText};

#[derive(Default)]
pub struct HistoryWindow {
    pub open: bool,
    /// (current position, number of states) when last drawn, to scroll the
    /// current step into view only when it moves.
    shown: Option<(usize, usize)>,
}

impl HistoryWindow {
    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            self.shown = None;
            return;
        }
        let mut open = self.open;
        let mut jump = None;
        crate::util::dialog(ctx, "History").open(&mut open).default_width(320.0).default_height(380.0).show(
            ctx,
            |ui| {
                let info = state.history();
                let (current, count) = (info.current, info.descriptions.len());
                let redoable = count - 1 - current;
                ui.label(format!("{current} change(s) to undo, {redoable} to redo"));
                ui.label(RichText::new("Click a step to return the model to it.").small().weak());
                ui.separator();
                let scroll = self.shown != Some((current, count));
                self.shown = Some((current, count));
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        for (k, text) in info.descriptions.iter().enumerate() {
                            let label = format!("{k:>4}   {text}");
                            let rich = match k.cmp(&current) {
                                std::cmp::Ordering::Less => RichText::new(label),
                                std::cmp::Ordering::Equal => RichText::new(label).strong(),
                                std::cmp::Ordering::Greater => RichText::new(label).weak().italics(),
                            };
                            let hint = match k.cmp(&current) {
                                std::cmp::Ordering::Less => "Undo back to this step",
                                std::cmp::Ordering::Equal => "The model is in this state now",
                                std::cmp::Ordering::Greater => "Redo up to this step",
                            };
                            let row = ui.selectable_label(k == current, rich).on_hover_text(hint);
                            if row.clicked() {
                                jump = Some(k);
                            }
                            if k == current && scroll {
                                row.scroll_to_me(Some(Align::Center));
                            }
                        }
                    });
                });
            },
        );
        if let Some(k) = jump {
            state.jump_to(k);
        }
        self.open = open;
    }
}
