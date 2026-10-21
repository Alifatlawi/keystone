//! The paginator: places the blocks of each chapter one after the other
//! and starts a new page when the next piece does not fit.

use super::look::*;
use super::table::{PAD_X, PAD_Y, prepare};
use super::text::wrap;
use super::{Item, Layout, OutlineEntry, Page, PageKind};
use crate::doc::{Align, Block, Chapter, Cover, Figure, Image, PageSetup, Report, RowStyle, Table};
use crate::fonts::{Style, text_width};

pub(crate) struct Flow<'a> {
    report: &'a Report,
    setup: PageSetup,
    pages: Vec<Page>,
    /// Top of the free space on the current page.
    y: f64,
    outline: Vec<OutlineEntry>,
    images: Vec<Image>,
    /// Index of the first body page (none yet when equal to `pages.len()`).
    first_body: usize,
}

impl<'a> Flow<'a> {
    pub(crate) fn run(report: &'a Report) -> Layout {
        let setup = report.page;
        let mut f = Flow { report, setup, pages: Vec::new(), y: 0.0, outline: Vec::new(), images: Vec::new(), first_body: 0 };
        if let Some(cover) = &report.cover {
            f.cover(cover);
        }
        // Contents: the number of pages follows from the number of entries,
        // so the body can be numbered before the contents are written.
        let entries: usize = report.chapters.iter().map(|c| 1 + c.blocks.iter().filter(|b| matches!(b, Block::Heading(_))).count()).sum();
        let contents_at = f.pages.len();
        let contents_pages = if report.contents && entries > 0 { entries.div_ceil(f.contents_lines_per_page(true)).max(1) } else { 0 };
        let contents_pages = if contents_pages > 1 {
            // Following pages have no title and take more lines.
            let first = f.contents_lines_per_page(true);
            1 + (entries.saturating_sub(first)).div_ceil(f.contents_lines_per_page(false))
        } else {
            contents_pages
        };
        for _ in 0..contents_pages {
            f.pages.push(Page { kind: PageKind::Contents, items: Vec::new() });
        }
        f.first_body = f.pages.len();
        for (i, chapter) in report.chapters.iter().enumerate() {
            f.chapter(i + 1, chapter);
        }
        if contents_pages > 0 {
            f.contents(contents_at, contents_pages);
        }
        f.headers_and_footers();
        Layout { width: setup.width, height: setup.height, pages: f.pages, outline: f.outline, images: f.images }
    }

    // ---- page helpers ------------------------------------------------------

    fn left(&self) -> f64 {
        self.setup.margin_left
    }

    fn width(&self) -> f64 {
        self.setup.content_width()
    }

    fn bottom(&self) -> f64 {
        self.setup.height - self.setup.margin_bottom
    }

    fn room(&self) -> f64 {
        self.bottom() - self.y
    }

    fn new_page(&mut self) {
        self.pages.push(Page { kind: PageKind::Body, items: Vec::new() });
        self.y = self.setup.margin_top;
    }

    /// Starts a new page unless `height` fits on the current one.
    fn need(&mut self, height: f64) {
        if self.pages.len() == self.first_body || self.room() < height {
            self.new_page();
        }
    }

    fn push(&mut self, item: Item) {
        self.pages.last_mut().expect("a page").items.push(item);
    }

    fn text(&mut self, x: f64, baseline: f64, size: f64, style: Style, color: crate::doc::Rgb, text: impl Into<String>) {
        let text = text.into();
        if !text.is_empty() {
            self.push(Item::Text { x, y: baseline, size, style, color, text });
        }
    }

    /// Wrapped lines at the cursor, breaking pages between lines.
    fn lines(&mut self, text: &str, size: f64, style: Style, color: crate::doc::Rgb, indent: f64) {
        let lh = size * LEADING;
        for line in wrap(text, self.width() - indent, size, style) {
            self.need(lh);
            self.text(self.left() + indent, self.y + size, size, style, color, line);
            self.y += lh;
        }
    }

    // ---- cover and contents --------------------------------------------------

    fn cover(&mut self, c: &Cover) {
        self.pages.push(Page { kind: PageKind::Cover, items: Vec::new() });
        let (x, w) = (self.left(), self.width());
        let top = self.setup.height * 0.22;
        self.push(Item::Rect { x, y: top - 30.0, w, h: 4.0, fill: Some(ACCENT), stroke: None });
        self.y = top;
        for line in wrap(&c.title, w, 24.0, Style::Bold) {
            self.text(x, self.y + 24.0, 24.0, Style::Bold, ACCENT, line);
            self.y += 24.0 * 1.25;
        }
        self.y += 4.0;
        for line in wrap(&c.subtitle, w, 14.0, Style::Regular) {
            self.text(x, self.y + 14.0, 14.0, Style::Regular, TEXT, line);
            self.y += 14.0 * 1.3;
        }
        self.y += 28.0;
        if !c.fields.is_empty() {
            let size = 10.5;
            let key_w = c.fields.iter().map(|(k, _)| text_width(k, size, Style::Bold)).fold(0.0, f64::max) + 18.0;
            let start = self.y;
            self.y += 10.0;
            for (k, v) in &c.fields {
                let lines = wrap(v, w - key_w - 24.0, size, Style::Regular);
                self.text(x + 12.0, self.y + size, size, Style::Bold, MUTED, k.clone());
                for (i, l) in lines.iter().enumerate() {
                    self.text(x + 12.0 + key_w, self.y + size + i as f64 * size * LEADING, size, Style::Regular, TEXT, l.clone());
                }
                self.y += lines.len().max(1) as f64 * size * LEADING + 4.0;
            }
            self.y += 6.0;
            self.push(Item::Rect { x, y: start, w, h: self.y - start, fill: None, stroke: Some((RULE, 0.6)) });
            self.y += 14.0;
        }
        if !c.notes.trim().is_empty() {
            for line in wrap(&c.notes, w, BODY, Style::Regular) {
                self.text(x, self.y + BODY, BODY, Style::Regular, TEXT, line);
                self.y += BODY * LEADING;
            }
        }
        // Sign-off at the bottom: role, name and a line to sign on.
        if !c.sign_off.is_empty() {
            let size = 9.5;
            let row = 30.0;
            let mut y = self.bottom() - row * c.sign_off.len() as f64 - 20.0;
            let (col1, col2, col3) = (x, x + w * 0.22, x + w * 0.58);
            self.text(col1, y - 6.0, 8.0, Style::Bold, MUTED, "Role");
            self.text(col2, y - 6.0, 8.0, Style::Bold, MUTED, "Name");
            self.text(col3, y - 6.0, 8.0, Style::Bold, MUTED, "Signature and date");
            for (role, name) in &c.sign_off {
                self.push(Item::Line { from: [x, y], to: [x + w, y], width: 0.5, color: RULE });
                self.text(col1, y + 18.0, size, Style::Bold, TEXT, role.clone());
                self.text(col2, y + 18.0, size, Style::Regular, TEXT, name.clone());
                y += row;
            }
            self.push(Item::Line { from: [x, y], to: [x + w, y], width: 0.5, color: RULE });
        }
    }

    fn contents_lines_per_page(&self, first: bool) -> usize {
        let title = if first { H1 * 2.2 } else { 0.0 };
        (((self.setup.content_height() - title) / (BODY * 1.55)).floor() as usize).max(1)
    }

    fn contents(&mut self, at: usize, count: usize) {
        let (x, w) = (self.left(), self.width());
        let lh = BODY * 1.55;
        let entries = self.outline.clone();
        let mut page = at;
        let mut y = self.setup.margin_top;
        let mut items = vec![Item::Text { x, y: y + H1, size: H1, style: Style::Bold, color: ACCENT, text: "Contents".into() }];
        y += H1 * 2.2;
        let mut left_on_page = self.contents_lines_per_page(true);
        for e in entries {
            if left_on_page == 0 && page + 1 < at + count {
                self.pages[page].items.append(&mut items);
                page += 1;
                y = self.setup.margin_top;
                left_on_page = self.contents_lines_per_page(false);
            }
            let (indent, style) = if e.level == 1 { (0.0, Style::Bold) } else { (16.0, Style::Regular) };
            let number = (e.page + 1).to_string();
            let nw = text_width(&number, BODY, Style::Regular);
            let title_w = w - indent - nw - 16.0;
            let title = wrap(&e.title, title_w, BODY, style).into_iter().next().unwrap_or_default();
            let tw = text_width(&title, BODY, style);
            items.push(Item::Text { x: x + indent, y: y + BODY, size: BODY, style, color: TEXT, text: title });
            items.push(Item::Text { x: x + w - nw, y: y + BODY, size: BODY, style: Style::Regular, color: TEXT, text: number });
            // Dot leader between the title and the page number.
            let dot = text_width(". ", BODY, Style::Regular);
            let from = x + indent + tw + 6.0;
            let to = x + w - nw - 6.0;
            if to > from + dot {
                let n = ((to - from) / dot).floor() as usize;
                items.push(Item::Text { x: to - n as f64 * dot, y: y + BODY, size: BODY, style: Style::Regular, color: RULE, text: ". ".repeat(n) });
            }
            y += lh;
            left_on_page = left_on_page.saturating_sub(1);
        }
        self.pages[page].items.append(&mut items);
    }

    fn headers_and_footers(&mut self) {
        let total = self.pages.len();
        let (x, w) = (self.left(), self.width());
        let r = self.report;
        let head_y = self.setup.margin_top - 18.0;
        let foot_y = self.bottom() + 14.0;
        for (i, page) in self.pages.iter_mut().enumerate() {
            if page.kind == PageKind::Cover {
                continue;
            }
            let size = 7.5;
            page.items.push(Item::Text { x, y: head_y, size, style: Style::Bold, color: MUTED, text: r.header_left.clone() });
            let rw = text_width(&r.header_right, size, Style::Regular);
            page.items.push(Item::Text { x: x + w - rw, y: head_y, size, style: Style::Regular, color: MUTED, text: r.header_right.clone() });
            page.items.push(Item::Line { from: [x, head_y + 4.0], to: [x + w, head_y + 4.0], width: 0.5, color: RULE });
            page.items.push(Item::Line { from: [x, foot_y - 9.0], to: [x + w, foot_y - 9.0], width: 0.5, color: RULE });
            page.items.push(Item::Text { x, y: foot_y, size, style: Style::Regular, color: MUTED, text: r.footer_left.clone() });
            let number = format!("Page {} of {total}", i + 1);
            let nw = text_width(&number, size, Style::Regular);
            page.items.push(Item::Text { x: x + w - nw, y: foot_y, size, style: Style::Regular, color: MUTED, text: number });
            page.items.retain(|i| !matches!(i, Item::Text { text, .. } if text.is_empty()));
        }
    }

    // ---- chapters ----------------------------------------------------------------

    fn chapter(&mut self, number: usize, chapter: &Chapter) {
        let quarter = self.setup.content_height() * 0.25;
        if self.pages.len() == self.first_body || self.room() < quarter {
            self.new_page();
        } else {
            self.y += 16.0;
        }
        let title = format!("{number}  {}", chapter.title);
        self.outline.push(OutlineEntry { level: 1, title: format!("{number} {}", chapter.title), page: self.pages.len() - 1, y: self.y + H1 });
        let lines = wrap(&title, self.width(), H1, Style::Bold);
        for line in lines {
            self.text(self.left(), self.y + H1, H1, Style::Bold, ACCENT, line);
            self.y += H1 * 1.3;
        }
        self.push(Item::Line { from: [self.left(), self.y], to: [self.left() + self.width(), self.y], width: 0.8, color: ACCENT });
        self.y += 8.0;
        let mut sub = 0;
        for block in &chapter.blocks {
            match block {
                Block::Heading(h) => {
                    sub += 1;
                    self.y += 6.0;
                    self.need(H2 * 1.4 + 40.0);
                    self.outline.push(OutlineEntry { level: 2, title: format!("{number}.{sub} {h}"), page: self.pages.len() - 1, y: self.y + H2 });
                    self.lines(&format!("{number}.{sub}  {h}"), H2, Style::Bold, TEXT, 0.0);
                    self.y += 3.0;
                }
                Block::Paragraph(p) => {
                    for (i, para) in p.split("\n\n").enumerate() {
                        if i > 0 {
                            self.y += BODY * 0.5;
                        }
                        self.lines(para, BODY, Style::Regular, TEXT, 0.0);
                    }
                    self.y += BODY * 0.5;
                }
                Block::Note(n) => {
                    self.lines(n, NOTE, Style::Regular, MUTED, 0.0);
                    self.y += NOTE * 0.6;
                }
                Block::KeyValues(rows) => self.key_values(rows),
                Block::Table(t) => self.table(t),
                Block::Figure(fig) => self.figure(fig),
                Block::Image(img) => self.image(img),
            }
        }
    }

    fn key_values(&mut self, rows: &[(String, String)]) {
        let size = BODY;
        let lh = size * LEADING;
        let key_w = (rows.iter().map(|(k, _)| text_width(k, size, Style::Bold)).fold(0.0, f64::max) + 14.0).min(self.width() * 0.42);
        for (k, v) in rows {
            let keys = wrap(k, key_w - 10.0, size, Style::Bold);
            let values = wrap(v, self.width() - key_w, size, Style::Regular);
            let n = keys.len().max(values.len());
            // Keep a short row together; a long one breaks between its lines.
            self.need(n.min(4) as f64 * lh);
            for i in 0..n {
                self.need(lh);
                if let Some(k) = keys.get(i) {
                    self.text(self.left(), self.y + size, size, Style::Bold, MUTED, k.clone());
                }
                if let Some(v) = values.get(i) {
                    self.text(self.left() + key_w, self.y + size, size, Style::Regular, TEXT, v.clone());
                }
                self.y += lh;
            }
            self.y += 1.5;
        }
        self.y += BODY * 0.6;
    }

    fn table(&mut self, t: &Table) {
        let p = prepare(t, self.width());
        let groups = p.groups.len();
        for (gi, g) in p.groups.iter().enumerate() {
            let caption = match (&t.caption, groups) {
                (Some(c), 1) => Some(c.clone()),
                (Some(c), n) => Some(format!("{c} (part {} of {n})", gi + 1)),
                (None, 1) => None,
                (None, n) => Some(format!("Part {} of {n}", gi + 1)),
            };
            let header = p.cells(t, g, None);
            let header_h = p.row_height(&header);
            let first_h = if t.rows.is_empty() { 0.0 } else { p.row_height(&p.cells(t, g, Some(0))) };
            let cap_h = if caption.is_some() { 8.5 * 1.6 } else { 0.0 };
            self.need(cap_h + header_h + first_h + 2.0);
            self.table_head(caption.as_deref(), false, &p, g, &header);
            let width: f64 = g.widths.iter().sum();
            for r in 0..t.rows.len() {
                let cells = p.cells(t, g, Some(r));
                let h = p.row_height(&cells);
                if self.room() < h {
                    self.push(Item::Line { from: [self.left(), self.y], to: [self.left() + width, self.y], width: 0.6, color: RULE });
                    self.new_page();
                    self.table_head(caption.as_deref(), true, &p, g, &header);
                }
                if r % 2 == 1 {
                    self.push(Item::Rect { x: self.left(), y: self.y, w: width, h, fill: Some(STRIPE), stroke: None });
                }
                let (style, color) = match t.style(r) {
                    RowStyle::Normal => (Style::Regular, TEXT),
                    RowStyle::Bold => (Style::Bold, TEXT),
                    RowStyle::Warning => (Style::Regular, WARNING),
                };
                self.cells(&p, g, &cells, style, color);
                self.y += h;
            }
            if t.rows.is_empty() {
                self.need(NOTE * 2.0);
                self.text(self.left() + PAD_X, self.y + NOTE + PAD_Y, NOTE, Style::Regular, MUTED, "(no rows)");
                self.y += NOTE * LEADING + 2.0 * PAD_Y;
            }
            self.push(Item::Line { from: [self.left(), self.y], to: [self.left() + width, self.y], width: 0.6, color: RULE });
            self.y += BODY * 0.9;
        }
    }

    fn table_head(&mut self, caption: Option<&str>, continued: bool, p: &super::table::Prepared, g: &super::table::ColumnGroup, header: &[Vec<String>]) {
        if let Some(c) = caption {
            let text = if continued { format!("{c} (continued)") } else { c.to_string() };
            self.lines(&text, 8.5, Style::Bold, ACCENT, 0.0);
            self.y += 1.5;
        }
        let width: f64 = g.widths.iter().sum();
        let h = p.row_height(header);
        self.push(Item::Rect { x: self.left(), y: self.y, w: width, h, fill: Some(HEADER_FILL), stroke: None });
        self.push(Item::Line { from: [self.left(), self.y], to: [self.left() + width, self.y], width: 0.6, color: RULE });
        self.cells(p, g, header, Style::Bold, TEXT);
        self.y += h;
        self.push(Item::Line { from: [self.left(), self.y], to: [self.left() + width, self.y], width: 0.6, color: RULE });
    }

    fn cells(&mut self, p: &super::table::Prepared, g: &super::table::ColumnGroup, cells: &[Vec<String>], style: Style, color: crate::doc::Rgb) {
        let mut x = self.left();
        let lh = p.line_height();
        for ((lines, &w), &c) in cells.iter().zip(&g.widths).zip(&g.cols) {
            for (i, line) in lines.iter().enumerate() {
                let baseline = self.y + PAD_Y + p.size + i as f64 * lh - (lh - p.size) * 0.25;
                let lx = match p.align[c] {
                    Align::Left => x + PAD_X,
                    Align::Right => x + w - PAD_X - text_width(line, p.size, style),
                };
                self.text(lx, baseline, p.size, style, color, line.clone());
            }
            x += w;
        }
    }

    fn figure(&mut self, fig: &Figure) {
        let Some((lo, hi)) = fig.bounds() else { return };
        let (dx, dy) = ((hi[0] - lo[0]).max(1e-9), (hi[1] - lo[1]).max(1e-9));
        let max_h = self.setup.content_height() * fig.max_height.clamp(0.1, 0.9);
        let scale = (self.width() / dx).min(max_h / dy);
        let (w, h) = (dx * scale, dy * scale);
        let caption_h = if fig.caption.is_empty() { 0.0 } else { NOTE * 2.0 };
        self.need(h + caption_h + 12.0);
        let x0 = self.left() + (self.width() - w) / 2.0;
        let y0 = self.y + 6.0;
        let map = |p: [f64; 2]| [x0 + (p[0] - lo[0]) * scale, y0 + (hi[1] - p[1]) * scale];
        for l in &fig.lines {
            self.push(Item::Line { from: map(l.a), to: map(l.b), width: l.width, color: l.color });
        }
        for (poly, fill) in &fig.polygons {
            self.push(Item::Polygon { points: poly.iter().map(|&p| map(p)).collect(), fill: *fill });
        }
        // Value labels: small text centred on their point, kept inside the column.
        let size = NOTE - 1.0;
        for l in &fig.labels {
            let [px, py] = map(l.at);
            let lw = text_width(&l.text, size, Style::Regular);
            let x = (px - lw / 2.0).clamp(self.left(), self.left() + self.width() - lw);
            self.text(x, py + size / 3.0, size, Style::Regular, l.color, l.text.clone());
        }
        self.y = y0 + h + 6.0;
        if !fig.caption.is_empty() {
            let cw = text_width(&fig.caption, NOTE, Style::Regular).min(self.width());
            self.text(self.left() + (self.width() - cw) / 2.0, self.y + NOTE, NOTE, Style::Regular, MUTED, fig.caption.clone());
            self.y += NOTE * 2.0;
        }
    }

    fn image(&mut self, img: &Image) {
        if img.width_px == 0 || img.height_px == 0 || img.rgb.len() < (img.width_px * img.height_px * 3) as usize {
            return;
        }
        let mut w = self.width() * img.width_share.clamp(0.05, 1.0);
        let mut h = w * img.height_px as f64 / img.width_px as f64;
        let max_h = self.setup.content_height() * 0.8;
        if h > max_h {
            w *= max_h / h;
            h = max_h;
        }
        let caption_h = if img.caption.is_empty() { 0.0 } else { NOTE * 2.0 };
        self.need(h + caption_h + 12.0);
        let x = self.left() + (self.width() - w) / 2.0;
        self.images.push(img.clone());
        let index = self.images.len() - 1;
        self.push(Item::Image { x, y: self.y + 6.0, w, h, index });
        self.y += h + 12.0;
        if !img.caption.is_empty() {
            let cw = text_width(&img.caption, NOTE, Style::Regular).min(self.width());
            self.text(self.left() + (self.width() - cw) / 2.0, self.y + NOTE - 6.0, NOTE, Style::Regular, MUTED, img.caption.clone());
            self.y += NOTE * 1.5;
        }
    }
}
