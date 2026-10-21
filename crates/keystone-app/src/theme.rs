//! The Keystone look in one place: spacing scale, text sizes, colours and
//! widget shapes for the light theme (the default) and the dark theme, and
//! a few helpers every window uses for its section headings and hints.
//!
//! Rules (see `docs/design/ui-review-phase9.md`):
//! - spacing comes from one scale, [`Tokens`]: 2 / 4 / 8 / 12 / 16 points;
//! - four text sizes: small 11 (hints, units, notes), body 13 (labels,
//!   fields, buttons), section 13 strong (headings inside windows), title
//!   15.5 (window titles and panel headings); no text under 10.5 points;
//! - colours are named here and nowhere else for the interface (the model
//!   windows keep their own palette in `viewport::colors`);
//! - fields, buttons and check boxes have a visible outline in both themes,
//!   so they read as controls on the light panels.
//!
//! [`apply`] only changes the fields it names, so settings made by others
//! (the test harness turns animations and cursor blinking off) stay.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Shadow, Stroke, TextStyle, Theme, Ui, Vec2, vec2};

/// Spacing and size tokens shared by the windows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens {
    pub space_xs: f32,
    pub space_sm: f32,
    pub space_md: f32,
    pub space_lg: f32,
    pub space_xl: f32,
    /// Column and row gap of label / field grids.
    pub grid_spacing: Vec2,
    /// Inner margin of windows.
    pub window_margin: i8,
    /// Smallest width of a footer button (OK, Cancel, Apply, Close).
    pub footer_button_width: f32,
}

/// The tokens (one set for both themes).
pub const fn tokens() -> Tokens {
    Tokens {
        space_xs: 2.0,
        space_sm: 4.0,
        space_md: 8.0,
        space_lg: 12.0,
        space_xl: 16.0,
        grid_spacing: vec2(12.0, 5.0),
        window_margin: 10,
        footer_button_width: 72.0,
    }
}

/// Text sizes in points.
pub mod text {
    pub const SMALL: f32 = 11.0;
    pub const BODY: f32 = 13.0;
    pub const TITLE: f32 = 15.5;
    pub const MONO: f32 = 12.5;
}

/// Named interface colours of one theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    /// Side panels, menu bar, toolbars, status bar.
    pub panel: Color32,
    /// Floating windows.
    pub window: Color32,
    /// Text fields and table cells.
    pub field: Color32,
    /// Stripes of tables and lists.
    pub stripe: Color32,
    pub text: Color32,
    /// Separators and quiet outlines.
    pub line: Color32,
    /// Outline of fields, buttons and check boxes.
    pub control_line: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub control_active: Color32,
    /// Selection and the active state of toggles.
    pub accent: Color32,
    pub accent_fill: Color32,
    pub warn: Color32,
    pub error: Color32,
    pub ok: Color32,
}

/// The light theme: calm grey panels, white fields, one blue accent.
pub const LIGHT: Colors = Colors {
    panel: Color32::from_rgb(243, 244, 246),
    window: Color32::from_rgb(249, 250, 251),
    field: Color32::WHITE,
    stripe: Color32::from_rgb(237, 239, 242),
    text: Color32::from_rgb(33, 37, 43),
    line: Color32::from_rgb(214, 218, 224),
    control_line: Color32::from_rgb(190, 196, 205),
    control: Color32::from_rgb(232, 235, 239),
    control_hover: Color32::from_rgb(219, 226, 236),
    control_active: Color32::from_rgb(200, 212, 230),
    accent: Color32::from_rgb(28, 108, 200),
    accent_fill: Color32::from_rgb(198, 220, 248),
    warn: Color32::from_rgb(178, 98, 0),
    error: Color32::from_rgb(196, 36, 36),
    ok: Color32::from_rgb(30, 130, 70),
};

/// The dark theme: egui's dark greys with the same accent.
pub const DARK: Colors = Colors {
    panel: Color32::from_gray(27),
    window: Color32::from_gray(30),
    field: Color32::from_gray(12),
    stripe: Color32::from_gray(34),
    text: Color32::from_gray(215),
    line: Color32::from_gray(60),
    control_line: Color32::from_gray(78),
    control: Color32::from_gray(50),
    control_hover: Color32::from_gray(66),
    control_active: Color32::from_gray(42),
    accent: Color32::from_rgb(92, 166, 245),
    accent_fill: Color32::from_rgb(38, 82, 140),
    warn: Color32::from_rgb(255, 160, 40),
    error: Color32::from_rgb(255, 92, 92),
    ok: Color32::from_rgb(90, 190, 120),
};

/// The colours of the theme `ui` is drawn in.
pub fn colors(ui: &Ui) -> &'static Colors {
    if ui.visuals().dark_mode { &DARK } else { &LIGHT }
}

/// The colours of the theme `ctx` is drawn in (for areas outside a `Ui`).
pub fn colors_of(ctx: &egui::Context) -> &'static Colors {
    if ctx.global_style().visuals.dark_mode { &DARK } else { &LIGHT }
}

/// Puts the Keystone style into both themes of `ctx`.
pub fn apply(ctx: &egui::Context) {
    for theme in [Theme::Light, Theme::Dark] {
        ctx.style_mut_of(theme, |style| style_for(style, theme));
    }
    add_fallback_font(ctx);
}

/// Name of the bundled fallback font in egui's font list.
pub const FALLBACK_FONT: &str = "DejaVu Sans Condensed";

/// DejaVu Sans Condensed (the report's font, `data/fonts`, licence in
/// `data/fonts/LICENSE-DejaVu.txt`) as the last fallback of both families:
/// it is used only for characters the built-in fonts lack, such as the
/// superscripts of cm⁴ and cm⁶, ✕ and arrows, so every other glyph looks as
/// before.
fn add_fallback_font(ctx: &egui::Context) {
    use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
    static DATA: &[u8] = include_bytes!("../../../data/fonts/DejaVuSansCondensed.ttf");
    let families = [FontFamily::Proportional, FontFamily::Monospace].into_iter().map(|family| InsertFontFamily { family, priority: FontPriority::Lowest }).collect();
    ctx.add_font(FontInsert::new(FALLBACK_FONT, egui::FontData::from_static(DATA), families));
}

fn style_for(style: &mut egui::Style, theme: Theme) {
    let t = tokens();
    let c = if theme == Theme::Dark { DARK } else { LIGHT };
    style.text_styles = [
        (TextStyle::Small, FontId::new(text::SMALL, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(text::BODY, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(text::BODY, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(text::TITLE, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(text::MONO, FontFamily::Monospace)),
    ]
    .into();
    let s = &mut style.spacing;
    // Rows stay as dense as before (3 points): long panels must still fit.
    s.item_spacing = vec2(t.space_md, 3.0);
    s.window_margin = Margin::same(t.window_margin);
    s.button_padding = vec2(8.0, 2.0);
    s.menu_margin = Margin::same(6);
    s.interact_size = vec2(40.0, 20.0);

    let v = &mut style.visuals;
    v.weak_text_alpha = 0.68;
    v.panel_fill = c.panel;
    v.window_fill = c.window;
    v.extreme_bg_color = c.field;
    v.faint_bg_color = c.stripe;
    v.window_stroke = Stroke::new(1.0, c.control_line);
    v.window_corner_radius = CornerRadius::same(6);
    v.menu_corner_radius = CornerRadius::same(5);
    let shadow_alpha = if theme == Theme::Dark { 110 } else { 34 };
    v.window_shadow = Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(shadow_alpha) };
    v.popup_shadow = Shadow { offset: [0, 4], blur: 10, spread: 0, color: Color32::from_black_alpha(shadow_alpha) };
    v.hyperlink_color = c.accent;
    v.warn_fg_color = c.warn;
    v.error_fg_color = c.error;
    v.selection.bg_fill = c.accent_fill;
    v.selection.stroke = Stroke::new(1.0, c.accent);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = c.panel;
    w.noninteractive.weak_bg_fill = c.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0, c.line);
    w.noninteractive.fg_stroke = Stroke::new(1.0, c.text.gamma_multiply(if theme == Theme::Dark { 0.75 } else { 0.92 }));
    w.inactive.bg_fill = c.control;
    w.inactive.weak_bg_fill = c.control;
    w.inactive.bg_stroke = Stroke::new(1.0, c.control_line);
    w.inactive.fg_stroke = Stroke::new(1.0, c.text);
    w.hovered.bg_fill = c.control_hover;
    w.hovered.weak_bg_fill = c.control_hover;
    w.hovered.bg_stroke = Stroke::new(1.0, c.accent.gamma_multiply(0.8));
    w.active.bg_fill = c.control_active;
    w.active.weak_bg_fill = c.control_active;
    w.active.bg_stroke = Stroke::new(1.0, c.accent);
    w.open.weak_bg_fill = c.control_hover;
    w.open.bg_stroke = Stroke::new(1.0, c.control_line);
    for wv in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        wv.corner_radius = CornerRadius::same(3);
    }
}

/// A heading inside a window or panel: strong body text with room above.
pub fn section_heading(ui: &mut Ui, text: &str) {
    let t = tokens();
    ui.add_space(t.space_sm + t.space_xs);
    ui.label(RichText::new(text).strong());
}

/// A hint or note: small, quieter text that wraps.
pub fn hint(ui: &mut Ui, text: impl Into<String>) -> egui::Response {
    ui.add(egui::Label::new(RichText::new(text.into()).small().weak()).wrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative luminance contrast of two colours.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let l = |c: Color32| {
            let f = |v: u8| {
                let s = v as f32 / 255.0;
                if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
        };
        let (x, y) = (l(a), l(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn text_reads_on_every_surface() {
        for c in [LIGHT, DARK] {
            for bg in [c.panel, c.window, c.field, c.stripe] {
                assert!(contrast(c.text, bg) >= 7.0, "text on {bg:?}: {}", contrast(c.text, bg));
                assert!(contrast(c.error, bg) >= 4.5, "error on {bg:?}");
                assert!(contrast(c.warn, bg) >= 3.0, "warning on {bg:?}");
            }
            // Controls stand out from the panel by their outline.
            assert!(contrast(c.control_line, c.panel) >= 1.5);
            assert!(contrast(c.accent, c.field) >= 3.0);
        }
    }

    #[test]
    fn superscripts_have_glyphs() {
        let ctx = egui::Context::default();
        apply(&ctx);
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let font = FontId::new(text::BODY, family);
            // Section property units and the remove button's cross.
            assert!(ctx.fonts_mut(|f| f.has_glyphs(&font, "cm² cm³ cm⁴ cm⁶ in⁴ ✕ ≤ ≥ φ")), "{font:?}");
        }
    }

    #[test]
    fn apply_keeps_other_settings() {
        let ctx = egui::Context::default();
        ctx.all_styles_mut(|s| s.animation_time = 0.0);
        apply(&ctx);
        for theme in [Theme::Light, Theme::Dark] {
            let s = ctx.style_of(theme);
            assert_eq!(s.animation_time, 0.0);
            assert_eq!(s.text_styles[&TextStyle::Small].size, text::SMALL);
            assert_eq!(s.visuals.dark_mode, theme == Theme::Dark);
        }
    }
}
