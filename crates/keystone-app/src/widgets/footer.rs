//! The footer every window ends with, and the prompt for unapplied edits.
//!
//! The rules (RFEM 6 dialog conventions; `docs/architecture.md`, "Dialog
//! behaviour"):
//! - a window that edits model data edits a working copy; **OK** applies it
//!   and closes, **Apply** applies it and stays open, **Cancel** discards it
//!   and closes; each apply is one undo step;
//! - closing such a window with the title-bar button while it has unapplied
//!   edits, or switching to another item of its list, asks first:
//!   *Apply changes / Discard changes / Keep editing*;
//! - a window that acts on the selection (assign, move, replicate …) has
//!   **OK** (do it and close), **Apply** (do it, stay open) and **Cancel**;
//! - a window that only shows something has **Close**.

use eframe::egui::{self, Ui};

/// A footer button that was clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Footer {
    /// Apply and close.
    Ok,
    /// Apply and stay open.
    Apply,
    /// Discard the working copy and close.
    Cancel,
}

/// Height of the footer (separator and a row of buttons), a little more than
/// it takes.
const FOOTER_HEIGHT: f32 = 40.0;

/// The content of a window above its footer. It scrolls when the window
/// would not fit in the workspace, so the footer always stays on screen.
pub fn window_body<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let ctx = ui.ctx().clone();
    let bottom = crate::util::workspace(&ctx).map_or_else(|| ctx.content_rect().bottom(), |r| r.bottom());
    // Room for the footer (separator and a row of buttons) and the window margin.
    let max = (bottom - ui.cursor().top() - 56.0).max(120.0);
    // Content that fits is laid out directly (a scroll area would add a
    // frame of delay to every change of the window's height); taller
    // content scrolls until it is clearly shorter again.
    let id = ui.make_persistent_id("window_body_layout");
    let (scrolls, last): (bool, f32) = ui.data(|d| d.get_temp(id)).unwrap_or((false, 0.0));
    let (inner, now, height) = if scrolls {
        let out = egui::ScrollArea::vertical().id_salt("window_body").max_height(max).auto_shrink([true, true]).show(ui, add);
        (out.inner, out.content_size.y > max - 40.0, out.inner_rect.height())
    } else {
        // Leave the footer's room: content that fills the available height
        // (a vertical separator in a row) would otherwise grow the window
        // by the footer's height on every frame. (Rows with a rule between
        // columns use `two_columns`, which does not fill the height.)
        let room = egui::vec2(ui.available_width(), (ui.available_height() - FOOTER_HEIGHT).max(0.0));
        let r = ui.allocate_ui(room, add);
        let h = r.response.rect.height();
        (r.inner, h > max, h)
    };
    if now != scrolls || (height - last).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, (now, height)));
        // Lay the frame out again, so the window takes the new height and
        // the footer is placed at once (not a frame later).
        ui.ctx().request_discard("window body height changed");
    }
    inner
}

/// Footer of a window that edits a working copy of model data: OK, Cancel,
/// Apply, then "Changes not applied yet" or the reason the edits cannot be
/// applied. OK and Apply are disabled while `error` is set; Apply also while
/// there is nothing to apply.
pub fn edit_footer(ui: &mut Ui, dirty: bool, error: Option<&str>) -> Option<Footer> {
    footer(ui, error.is_none(), dirty && error.is_none(), |ui| {
        if let Some(e) = error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        } else if dirty {
            ui.weak("Changes not applied yet");
        }
    })
}

/// Footer of a window that acts on the model (assign to the selection,
/// generate, move …): OK does it and closes, Apply does it and stays open,
/// Cancel closes. `blocked` says why it cannot be done now.
pub fn action_footer(ui: &mut Ui, blocked: Option<&str>) -> Option<Footer> {
    footer(ui, blocked.is_none(), blocked.is_none(), |ui| {
        if let Some(b) = blocked {
            ui.weak(b);
        }
    })
}

/// Footer of a window that only shows something: Close. True when clicked.
pub fn close_footer(ui: &mut Ui) -> bool {
    ui.separator();
    let w = crate::theme::tokens().footer_button_width;
    footer_row(ui, 1, |ui| ui.add(egui::Button::new("Close").min_size(egui::vec2(w, 0.0))).clicked())
}

fn footer(ui: &mut Ui, ok: bool, apply: bool, status: impl FnOnce(&mut Ui)) -> Option<Footer> {
    ui.separator();
    let mut clicked = None;
    let w = crate::theme::tokens().footer_button_width;
    // The buttons at the right in the usual desktop order OK, Cancel, Apply;
    // the status at the left.
    footer_row(ui, 3, |ui| {
        if ui.add_enabled(apply, egui::Button::new("Apply").min_size(egui::vec2(w, 0.0))).clicked() {
            clicked = Some(Footer::Apply);
        }
        if ui.add(egui::Button::new("Cancel").min_size(egui::vec2(w, 0.0))).clicked() {
            clicked = Some(Footer::Cancel);
        }
        if ui.add_enabled(ok, egui::Button::new("OK").min_size(egui::vec2(w, 0.0))).clicked() {
            clicked = Some(Footer::Ok);
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            status(ui)
        });
    });
    clicked
}

/// A footer row as wide as the window's content: `add` places the buttons
/// from the right (last button first), then whatever fills the rest.
/// `buttons` is the number of footer buttons, for the smallest width.
pub fn footer_row<R>(ui: &mut Ui, buttons: usize, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = crate::theme::tokens();
    // As wide as the content above (a right-to-left layout would otherwise
    // take all the width it is offered and widen auto-sized windows).
    let least = buttons as f32 * (t.footer_button_width + ui.spacing().item_spacing.x);
    let width = ui.min_rect().width().max(least);
    let height = ui.spacing().interact_size.y;
    ui.allocate_ui_with_layout(egui::vec2(width, height), egui::Layout::right_to_left(egui::Align::Center), add).inner
}

/// What waits for an answer about unapplied edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pending<I> {
    /// Switch the window to another item of its list (`None`: no item).
    Select(Option<I>),
    /// Close the window.
    Close,
}

/// The answer to "… has changes that are not applied."
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Apply,
    Discard,
    Keep,
}

/// Unapplied edits of a window: the switch or close that waits for the
/// user's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsaved<I> {
    pending: Option<Pending<I>>,
}

impl<I> Default for Unsaved<I> {
    fn default() -> Self {
        Self { pending: None }
    }
}

impl<I: Copy> Unsaved<I> {
    /// `target` to do now (returned) when there is nothing unapplied, else
    /// kept until the user answers the prompt.
    pub fn request(&mut self, target: Pending<I>, dirty: bool) -> Option<Pending<I>> {
        if dirty {
            self.pending = Some(target);
            None
        } else {
            self.pending = None;
            Some(target)
        }
    }

    pub fn clear(&mut self) {
        self.pending = None;
    }

    /// "'name' has changes that are not applied." with Apply changes /
    /// Discard changes / Keep editing, while a switch or close waits. The
    /// answer comes with the waiting target; the prompt then goes away.
    pub fn prompt(&mut self, ui: &mut Ui, name: &str) -> Option<(Answer, Pending<I>)> {
        let target = self.pending?;
        let mut answer = None;
        egui::Frame::group(ui.style()).fill(ui.visuals().faint_bg_color).show(ui, |ui| {
            ui.colored_label(ui.visuals().warn_fg_color, format!("'{name}' has changes that are not applied."));
            ui.horizontal(|ui| {
                if ui.button("Apply changes").clicked() {
                    answer = Some(Answer::Apply);
                }
                if ui.button("Discard changes").clicked() {
                    answer = Some(Answer::Discard);
                }
                if ui.button("Keep editing").clicked() {
                    answer = Some(Answer::Keep);
                }
            });
        });
        let answer = answer?;
        self.pending = None;
        Some((answer, target))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_wait_only_with_unapplied_edits() {
        let mut u: Unsaved<u32> = Unsaved::default();
        assert_eq!(u.request(Pending::Select(Some(3)), false), Some(Pending::Select(Some(3))));
        assert_eq!(u.pending, None);
        assert_eq!(u.request(Pending::Close, true), None);
        assert_eq!(u.pending, Some(Pending::Close));
        // A later request replaces the waiting one.
        assert_eq!(u.request(Pending::Select(None), true), None);
        assert_eq!(u.pending, Some(Pending::Select(None)));
        u.clear();
        assert_eq!(u.pending, None);
    }
}
