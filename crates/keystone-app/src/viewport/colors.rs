//! Window palette and the wireframe colours of frames, areas and sections.

use super::*;

pub(crate) struct Palette {
    pub(crate) background: Color32,
    pub(crate) grid: Color32,
    pub(crate) grid_text: Color32,
    pub(crate) joint: Color32,
    pub(crate) support: Color32,
    pub(crate) selected: Color32,
    pub(crate) text: Color32,
    pub(crate) faint: Color32,
    pub(crate) deformed: Color32,
    pub(crate) positive: Color32,
    pub(crate) negative: Color32,
    pub(crate) load: Color32,
}

/// Relative luminance (0..1) of an sRGB colour.
pub(crate) fn luminance(c: Color32) -> f32 {
    let l = egui::Rgba::from(c);
    0.2126 * l.r() + 0.7152 * l.g() + 0.0722 * l.b()
}

impl Palette {
    /// Colours that contrast with the window background.
    pub(crate) fn new(background: Color32) -> Self {
        let mut p = Self::preset(luminance(background) < 0.25);
        p.background = background;
        p
    }

    fn preset(dark: bool) -> Self {
        if dark {
            Self {
                background: Color32::BLACK,
                grid: Color32::from_rgb(62, 72, 88),
                grid_text: Color32::from_rgb(140, 158, 182),
                joint: Color32::from_rgb(200, 205, 215),
                support: Color32::from_rgb(90, 200, 120),
                selected: Color32::from_rgb(255, 160, 40),
                text: Color32::from_rgb(220, 225, 232),
                faint: Color32::from_rgb(70, 80, 95),
                deformed: Color32::from_rgb(255, 214, 90),
                positive: Color32::from_rgba_unmultiplied(80, 150, 255, 120),
                negative: Color32::from_rgba_unmultiplied(255, 90, 90, 120),
                load: Color32::from_rgb(255, 120, 200),
            }
        } else {
            Self {
                background: Color32::from_rgb(250, 251, 253),
                grid: Color32::from_rgb(214, 220, 230),
                grid_text: Color32::from_rgb(90, 105, 130),
                joint: Color32::from_rgb(40, 45, 55),
                support: Color32::from_rgb(20, 140, 70),
                selected: Color32::from_rgb(230, 110, 0),
                text: Color32::from_rgb(25, 30, 40),
                faint: Color32::from_rgb(190, 198, 210),
                deformed: Color32::from_rgb(200, 120, 0),
                positive: Color32::from_rgba_unmultiplied(40, 110, 230, 110),
                negative: Color32::from_rgba_unmultiplied(220, 50, 50, 110),
                load: Color32::from_rgb(200, 30, 140),
            }
        }
    }
}

const SECTION_COLORS: [Color32; 8] = [
    Color32::from_rgb(86, 156, 214),
    Color32::from_rgb(78, 201, 176),
    Color32::from_rgb(197, 134, 192),
    Color32::from_rgb(220, 160, 90),
    Color32::from_rgb(160, 200, 90),
    Color32::from_rgb(230, 110, 110),
    Color32::from_rgb(120, 140, 230),
    Color32::from_rgb(200, 190, 100),
];

pub(crate) fn section_color(id: SectionId) -> Color32 {
    SECTION_COLORS[id.0 as usize % SECTION_COLORS.len()]
}

const SHELL_COLORS: [Color32; 6] = [
    Color32::from_rgb(185, 160, 110),
    Color32::from_rgb(120, 150, 175),
    Color32::from_rgb(130, 175, 135),
    Color32::from_rgb(170, 135, 160),
    Color32::from_rgb(110, 165, 165),
    Color32::from_rgb(175, 130, 115),
];

pub(crate) fn shell_color(id: ShellSectionId) -> Color32 {
    SHELL_COLORS[id.0 as usize % SHELL_COLORS.len()]
}

fn unpack(c: u32) -> Color32 {
    let [r, g, b, _] = c.to_le_bytes();
    Color32::from_rgb(r, g, b)
}

/// Wireframe colour of a frame in the current colour mode.
pub(crate) fn frame_color(state: &State, id: FrameId) -> Color32 {
    if let Some(c) = crate::design::display::frame_color(state, id) {
        return c;
    }
    match state.display.color_mode {
        ColorMode::Section => section_color(state.model.frames[id].section),
        ColorMode::Group => {
            let c = crate::selection::group_colours(state);
            c.map_or(Color32::GRAY, |c| unpack(c.frames.get(&id).copied().unwrap_or(c.other)))
        }
        mode => render::mesh_builder::frame_color(&state.model, id, mode).map_or(Color32::GRAY, unpack),
    }
}

/// Wireframe colour of an area in the current colour mode.
pub(crate) fn area_color(state: &State, id: AreaId) -> Color32 {
    match state.display.color_mode {
        ColorMode::Section => shell_color(state.model.areas[id].section),
        ColorMode::Group => crate::selection::group_colours(state).and_then(|c| c.area(id)).map_or(Color32::GRAY, unpack),
        mode => render::mesh_builder::area_color(&state.model, id, mode).map_or(Color32::GRAY, unpack),
    }
}
