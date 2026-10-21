//! The report model: what a report says, independent of how it is laid out
//! on pages or written to a file. The builder ([`crate::build`]) fills it
//! from a session; the page layout ([`crate::layout`]), the PDF writer and
//! the Word writer read it.

/// A whole report.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Report {
    /// Title on the cover and in the document properties ("Structural
    /// analysis report").
    pub title: String,
    /// Left of the page header (the project name or the model title).
    pub header_left: String,
    /// Right of the page header (project number and revision).
    pub header_right: String,
    /// Left of the page footer (the model file, the date printed).
    pub footer_left: String,
    /// The author written to the document properties (the engineer).
    pub author: String,
    pub page: PageSetup,
    /// The cover page, when the report has one.
    pub cover: Option<Cover>,
    /// Print a contents page after the cover.
    pub contents: bool,
    pub chapters: Vec<Chapter>,
}

/// Paper and margins in points (1/72 in).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSetup {
    pub width: f64,
    pub height: f64,
    pub margin_left: f64,
    pub margin_right: f64,
    pub margin_top: f64,
    pub margin_bottom: f64,
}

impl Default for PageSetup {
    fn default() -> Self {
        Self::new(keystone_core::PageSize::A4.points())
    }
}

impl PageSetup {
    /// A page of the given size with 20 mm side margins and room for the
    /// header and footer.
    pub fn new((width, height): (f64, f64)) -> Self {
        let mm = 72.0 / 25.4;
        Self { width, height, margin_left: 20.0 * mm, margin_right: 15.0 * mm, margin_top: 22.0 * mm, margin_bottom: 20.0 * mm }
    }

    /// Width of the text column.
    pub fn content_width(&self) -> f64 {
        self.width - self.margin_left - self.margin_right
    }

    /// Height of the text column.
    pub fn content_height(&self) -> f64 {
        self.height - self.margin_top - self.margin_bottom
    }
}

/// The cover page.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cover {
    pub title: String,
    /// Under the title (the model title).
    pub subtitle: String,
    /// The project data block: label and value rows.
    pub fields: Vec<(String, String)>,
    /// Remarks under the project data.
    pub notes: String,
    /// The sign-off rows at the bottom (prepared by, checked by), each
    /// with a name; printed with a line for the signature.
    pub sign_off: Vec<(String, String)>,
}

/// A numbered chapter (1, 2, …) with its content. A [`Block::Heading`]
/// starts a numbered sub-chapter (1.1, 1.2, …).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Chapter {
    pub title: String,
    pub blocks: Vec<Block>,
}

impl Chapter {
    pub fn new(title: impl Into<String>) -> Self {
        Self { title: title.into(), blocks: Vec::new() }
    }

    pub fn heading(&mut self, text: impl Into<String>) -> &mut Self {
        self.blocks.push(Block::Heading(text.into()));
        self
    }

    pub fn paragraph(&mut self, text: impl Into<String>) -> &mut Self {
        self.blocks.push(Block::Paragraph(text.into()));
        self
    }

    pub fn note(&mut self, text: impl Into<String>) -> &mut Self {
        self.blocks.push(Block::Note(text.into()));
        self
    }

    pub fn key_values(&mut self, rows: Vec<(String, String)>) -> &mut Self {
        if !rows.is_empty() {
            self.blocks.push(Block::KeyValues(rows));
        }
        self
    }

    pub fn table(&mut self, table: Table) -> &mut Self {
        self.blocks.push(Block::Table(table));
        self
    }
}

/// One piece of a chapter.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// A numbered sub-chapter title.
    Heading(String),
    /// Body text; a blank line ("\n\n") starts a new paragraph.
    Paragraph(String),
    /// Smaller, grey text (explanations, sign conventions, what is left out).
    Note(String),
    /// Label and value rows (project data, analysis settings).
    KeyValues(Vec<(String, String)>),
    Table(Table),
    /// A vector drawing (the model geometry).
    Figure(Figure),
    /// A raster picture.
    Image(Image),
}

/// Horizontal alignment of a table column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
}

/// How a table row is printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RowStyle {
    #[default]
    Normal,
    /// Totals and governing rows.
    Bold,
    /// Failing checks and warnings (red).
    Warning,
}

/// A table: headers carry the units ("FZ (kN)"); cells are already
/// formatted text. Long tables split across pages with the header repeated.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    /// Printed above the table (and again with "(continued)" on each
    /// following page).
    pub caption: Option<String>,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// Per column; empty: numbers right, text left (decided from the cells).
    pub align: Vec<Align>,
    /// Per row; empty or shorter than `rows`: normal.
    pub styles: Vec<RowStyle>,
}

impl Table {
    pub fn new(caption: impl Into<String>, headers: Vec<String>) -> Self {
        Self { caption: Some(caption.into()), headers, ..Default::default() }
    }

    pub fn row(&mut self, cells: Vec<String>) -> &mut Self {
        self.rows.push(cells);
        self
    }

    pub fn styled_row(&mut self, cells: Vec<String>, style: RowStyle) -> &mut Self {
        self.styles.resize(self.rows.len(), RowStyle::Normal);
        self.styles.push(style);
        self.rows.push(cells);
        self
    }

    pub fn style(&self, row: usize) -> RowStyle {
        self.styles.get(row).copied().unwrap_or_default()
    }

    /// The alignment of each column: given, or right for columns whose
    /// non-empty cells are all numbers.
    pub fn alignments(&self) -> Vec<Align> {
        (0..self.headers.len())
            .map(|c| {
                if let Some(&a) = self.align.get(c) {
                    return a;
                }
                // Empty cells and "-" (not applicable) do not decide.
                let mut cells = self.rows.iter().filter_map(|r| r.get(c)).filter(|s| !s.is_empty() && s.as_str() != "-").peekable();
                if cells.peek().is_none() {
                    return Align::Left;
                }
                if cells.all(|s| is_number(s)) { Align::Right } else { Align::Left }
            })
            .collect()
    }
}

/// True for a formatted number ("-12.50", "0.875", "∞").
pub fn is_number(s: &str) -> bool {
    let t = s.trim().trim_start_matches(['-', '−', '+']);
    t == "∞" || (!t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') && t.chars().any(|c| c.is_ascii_digit()))
}

/// An RGB colour.
pub type Rgb = [u8; 3];

/// A vector drawing in its own coordinates (x right, y up); the layout
/// scales it to the text width and `max_height`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Figure {
    pub caption: String,
    pub lines: Vec<FigureLine>,
    /// Filled polygons (support symbols).
    pub polygons: Vec<(Vec<[f64; 2]>, Rgb)>,
    /// Text placed at drawing coordinates (value labels of diagrams), centred
    /// on the point. The Word export rasterises drawings without them.
    pub labels: Vec<FigureLabel>,
    /// Largest height as a share of the text column's height.
    pub max_height: f64,
}

/// A text label of a drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct FigureLabel {
    pub at: [f64; 2],
    pub text: String,
    pub color: Rgb,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FigureLine {
    pub a: [f64; 2],
    pub b: [f64; 2],
    /// Line width in points.
    pub width: f64,
    pub color: Rgb,
}

impl Figure {
    /// The bounding box of everything drawn: (min, max).
    pub fn bounds(&self) -> Option<([f64; 2], [f64; 2])> {
        let points = self.lines.iter().flat_map(|l| [l.a, l.b]).chain(self.polygons.iter().flat_map(|(p, _)| p.iter().copied()));
        let mut b: Option<([f64; 2], [f64; 2])> = None;
        for p in points {
            let e = b.get_or_insert((p, p));
            e.0 = [e.0[0].min(p[0]), e.0[1].min(p[1])];
            e.1 = [e.1[0].max(p[0]), e.1[1].max(p[1])];
        }
        b
    }
}

/// An 8-bit RGB picture.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Image {
    pub caption: String,
    pub width_px: u32,
    pub height_px: u32,
    /// Row-major RGB, `width_px * height_px * 3` bytes.
    pub rgb: Vec<u8>,
    /// Printed width as a share of the text width (0–1).
    pub width_share: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_align_right() {
        let mut t = Table::new("T", vec!["Joint".into(), "UX (mm)".into(), "Note".into()]);
        t.row(vec!["J1".into(), "-1.250".into(), "".into()]);
        t.row(vec!["J2".into(), "0.000".into(), "free".into()]);
        assert_eq!(t.alignments(), vec![Align::Left, Align::Right, Align::Left]);
        assert!(is_number("1,250.5") && is_number("∞") && is_number("-0.5"));
        assert!(!is_number("Max") && !is_number("-") && !is_number(""));
    }
}
