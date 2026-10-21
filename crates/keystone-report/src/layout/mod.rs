//! Page layout: a [`Report`] laid out on pages of positioned text, lines,
//! rectangles and pictures. The PDF writer draws these pages; the desktop
//! app's report window paints them as its preview.
//!
//! Coordinates are points from the top-left corner of the page, y down;
//! text is placed by its baseline. Pages are: the cover (no header or
//! footer), the contents (one line per chapter and sub-chapter with its
//! page number), then the chapters. A chapter continues on the current
//! page when at least a quarter of the page is left, else it starts a new
//! one; a heading never ends a page; tables split between rows with the
//! caption ("continued") and the header row repeated; tables wider than
//! the page are printed in column groups with the first column repeated.

mod flow;
mod table;
mod text;

use crate::doc::{Image, Report, Rgb};
use crate::fonts::Style;
pub use text::wrap;

/// One thing drawn on a page.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// Text at (x, baseline y).
    Text { x: f64, y: f64, size: f64, style: Style, color: Rgb, text: String },
    Line { from: [f64; 2], to: [f64; 2], width: f64, color: Rgb },
    /// A rectangle (top-left corner, size), filled and/or outlined.
    Rect { x: f64, y: f64, w: f64, h: f64, fill: Option<Rgb>, stroke: Option<(Rgb, f64)> },
    /// A filled polygon.
    Polygon { points: Vec<[f64; 2]>, fill: Rgb },
    /// Picture `index` of [`Layout::images`] in the rectangle.
    Image { x: f64, y: f64, w: f64, h: f64, index: usize },
}

/// What kind of page it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageKind {
    Cover,
    Contents,
    Body,
}

/// A laid-out page.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub kind: PageKind,
    pub items: Vec<Item>,
}

/// A chapter or sub-chapter and the page it starts on (0-based index).
#[derive(Debug, Clone, PartialEq)]
pub struct OutlineEntry {
    /// 1 for chapters, 2 for sub-chapters.
    pub level: u8,
    /// "3.1 Steel".
    pub title: String,
    pub page: usize,
    /// Baseline of the title on its page.
    pub y: f64,
}

/// A report on pages.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub width: f64,
    pub height: f64,
    pub pages: Vec<Page>,
    pub outline: Vec<OutlineEntry>,
    pub images: Vec<Image>,
}

impl Layout {
    /// Every text item of a page, in drawing order (for tests and search).
    pub fn page_text(&self, page: usize) -> Vec<&str> {
        self.pages[page]
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }
}

/// Text colours and sizes of the report.
pub(crate) mod look {
    use crate::doc::Rgb;
    pub const TEXT: Rgb = [20, 20, 20];
    pub const MUTED: Rgb = [100, 100, 100];
    pub const ACCENT: Rgb = [24, 72, 120];
    pub const RULE: Rgb = [150, 150, 150];
    pub const HEADER_FILL: Rgb = [226, 232, 240];
    pub const STRIPE: Rgb = [245, 247, 250];
    pub const WARNING: Rgb = [176, 30, 30];
    pub const BODY: f64 = 9.5;
    pub const NOTE: f64 = 8.0;
    pub const TABLE: f64 = 7.5;
    pub const TABLE_MIN: f64 = 6.0;
    pub const H1: f64 = 15.0;
    pub const H2: f64 = 11.5;
    pub const LEADING: f64 = 1.32;
}

/// Lays a report out on pages.
pub fn layout(report: &Report) -> Layout {
    flow::Flow::run(report)
}
