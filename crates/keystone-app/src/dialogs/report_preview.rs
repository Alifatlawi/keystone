//! The page preview of the report window: a laid-out page of
//! `keystone_report` painted with egui (the app's font stands in for the
//! report font; text too small to read is drawn as grey bars).

use eframe::egui::{self, Color32, FontId, Pos2, Rect, Shape, Stroke, Ui, Vec2};
use keystone_report::fonts::{Style, text_width};
use keystone_report::layout::{Item, Layout};

fn color(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Paints page `index` of `layout` as large as fits in `size`; returns the
/// response of the page area.
pub(crate) fn page(ui: &mut Ui, layout: &Layout, index: usize, size: Vec2) -> egui::Response {
    let scale = (size.x / layout.width as f32).min(size.y / layout.height as f32).max(0.05);
    let page_size = egui::vec2(layout.width as f32 * scale, layout.height as f32 * scale);
    let (rect, response) = ui.allocate_exact_size(page_size, egui::Sense::hover());
    let painter = ui.painter_at(rect.expand(2.0));
    painter.rect_filled(rect.translate(egui::vec2(2.0, 2.0)), 0.0, Color32::from_black_alpha(60));
    painter.rect_filled(rect, 0.0, Color32::WHITE);
    let Some(page) = layout.pages.get(index) else { return response };
    let at = |x: f64, y: f64| Pos2::new(rect.left() + x as f32 * scale, rect.top() + y as f32 * scale);
    for item in &page.items {
        match item {
            Item::Text { x, y, size, style, color: c, text } => {
                let px = *size as f32 * scale;
                if px < 4.5 {
                    // Greeking: a bar as long as the text.
                    let w = text_width(text, *size, *style) as f32 * scale;
                    let top = at(*x, *y - size * 0.55);
                    let bar = Rect::from_min_size(top, egui::vec2(w.max(1.0), (px * 0.45).max(0.6)));
                    painter.rect_filled(bar, 0.0, color(*c).gamma_multiply(0.45));
                } else {
                    let strong = *style == Style::Bold;
                    let col = if strong { color(*c).gamma_multiply(1.0) } else { color(*c).gamma_multiply(0.92) };
                    painter.text(at(*x, *y - size * 0.80), egui::Align2::LEFT_TOP, text, FontId::proportional(px), col);
                    if strong {
                        // A faux bold: the text again, a fraction of a pixel to the right.
                        painter.text(at(*x, *y - size * 0.80) + egui::vec2(0.35, 0.0), egui::Align2::LEFT_TOP, text, FontId::proportional(px), col);
                    }
                }
            }
            Item::Line { from, to, width, color: c } => {
                painter.line_segment([at(from[0], from[1]), at(to[0], to[1])], Stroke::new((*width as f32 * scale).max(0.5), color(*c)));
            }
            Item::Rect { x, y, w, h, fill, stroke } => {
                let r = Rect::from_min_size(at(*x, *y), egui::vec2(*w as f32 * scale, *h as f32 * scale));
                if let Some(f) = fill {
                    painter.rect_filled(r, 0.0, color(*f));
                }
                if let Some((c, lw)) = stroke {
                    painter.rect_stroke(r, 0.0, Stroke::new((*lw as f32 * scale).max(0.5), color(*c)), egui::StrokeKind::Inside);
                }
            }
            Item::Polygon { points, fill } => {
                let pts: Vec<Pos2> = points.iter().map(|p| at(p[0], p[1])).collect();
                painter.add(Shape::convex_polygon(pts, color(*fill), Stroke::NONE));
            }
            Item::Image { x, y, w, h, .. } => {
                let r = Rect::from_min_size(at(*x, *y), egui::vec2(*w as f32 * scale, *h as f32 * scale));
                painter.rect_filled(r, 0.0, Color32::from_gray(225));
            }
        }
    }
    response
}
