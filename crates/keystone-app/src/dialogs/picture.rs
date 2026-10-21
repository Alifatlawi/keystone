//! File › Export picture…: the active model view as a PNG picture, as it
//! is on screen (the 3D view with its labels, loads, diagrams and legend).
//!
//! The file is chosen first; the picture is taken two frames later, so
//! the menu and the file dialog are gone from the screen, from the
//! window's screenshot cropped to the model view, and written by the
//! report crate's PNG encoder.

use crate::state::State;
use eframe::egui::{ColorImage, Context, Rect};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Frames to wait before the screenshot (the menu closes, the view repaints).
const DELAY_FRAMES: u8 = 2;

#[derive(Default)]
pub struct PictureExport {
    /// The file, the view rectangle and the frames left before the screenshot.
    pending: Option<(PathBuf, Rect, u8)>,
    /// The outcome reported by the screenshot callback (status line text).
    done: Arc<Mutex<Option<String>>>,
}

/// The pixels of `rect` (points) of a screenshot as 8-bit RGB rows, with
/// the picture's size; `None` when the rectangle is empty or outside.
pub fn crop_rgb(img: &ColorImage, rect: Rect, pixels_per_point: f32) -> Option<(u32, u32, Vec<u8>)> {
    let [w, h] = img.size;
    let px = |v: f32, max: usize| ((v * pixels_per_point).round().max(0.0) as usize).min(max);
    let (x0, x1) = (px(rect.min.x, w), px(rect.max.x, w));
    let (y0, y1) = (px(rect.min.y, h), px(rect.max.y, h));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let mut rgb = Vec::with_capacity((x1 - x0) * (y1 - y0) * 3);
    for y in y0..y1 {
        for c in &img.pixels[y * w + x0..y * w + x1] {
            let [r, g, b, _] = c.to_srgba_unmultiplied();
            rgb.extend([r, g, b]);
        }
    }
    Some(((x1 - x0) as u32, (y1 - y0) as u32, rgb))
}

impl PictureExport {
    /// Asks for the file, then takes the picture of the model view.
    pub fn start(&mut self, state: &mut State) {
        let rect = state.viewport_rect;
        if !rect.is_positive() {
            state.status = "No model view on screen to export.".into();
            return;
        }
        let stem = state.session.path.as_ref().and_then(|p| p.file_stem()).map_or("view".to_string(), |s| format!("{}-view", s.to_string_lossy()));
        let Some(path) = rfd::FileDialog::new().add_filter("PNG picture", &["png"]).set_file_name(format!("{stem}.png")).save_file() else { return };
        self.pending = Some((path, rect, DELAY_FRAMES));
    }

    /// Each frame: takes the screenshot when its time has come, and reports
    /// the outcome on the status line.
    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if let Some(msg) = self.done.lock().ok().and_then(|mut d| d.take()) {
            state.status = msg;
        }
        let Some((path, rect, left)) = self.pending.take() else { return };
        if left > 0 {
            self.pending = Some((path, rect, left - 1));
            ctx.request_repaint();
            return;
        }
        let ppp = ctx.pixels_per_point();
        let done = self.done.clone();
        let repaint = ctx.clone();
        ctx.request_screenshot(move |img| {
            let msg = match crop_rgb(&img, rect, ppp) {
                Some((w, h, rgb)) => match std::fs::write(&path, keystone_report::png(w, h, &rgb)) {
                    Ok(()) => format!("Saved the picture of the view ({w} × {h} pixels) to {}", path.display()),
                    Err(e) => format!("Could not save the picture: {e}"),
                },
                None => "Could not save the picture: the view is outside the window.".into(),
            };
            if let Ok(mut d) = done.lock() {
                *d = Some(msg);
            }
            repaint.request_repaint();
        });
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, Color32, pos2};

    #[test]
    fn crop_takes_the_view_rectangle_in_physical_pixels() {
        // A 4 × 3 pixel screenshot at 2 pixels per point; pixel (x, y) has red = 10·x + y.
        let pixels = (0..3).flat_map(|y| (0..4).map(move |x| Color32::from_rgb(10 * x + y, 7, 9))).collect();
        let img = ColorImage { size: [4, 3], source_size: egui::vec2(4.0, 3.0), pixels };
        // Points (0.5, 0.5)–(1.5, 1.5) are pixels 1..3 × 1..3.
        let (w, h, rgb) = crop_rgb(&img, Rect::from_min_max(pos2(0.5, 0.5), pos2(1.5, 1.5)), 2.0).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(rgb, vec![11, 7, 9, 21, 7, 9, 12, 7, 9, 22, 7, 9]);
        // Outside or empty: nothing.
        assert!(crop_rgb(&img, Rect::from_min_max(pos2(5.0, 5.0), pos2(6.0, 6.0)), 2.0).is_none());
    }
}
