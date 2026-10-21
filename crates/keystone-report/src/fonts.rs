//! The embedded report font: DejaVu Sans Condensed, regular and bold
//! (`data/fonts/`, Bitstream Vera licence with the DejaVu changes in the
//! public domain: free to embed and redistribute; see
//! `data/fonts/LICENSE-DejaVu.txt`).
//!
//! Text is measured with the font's advance widths (no kerning or shaping:
//! the report's text is Latin, Greek and symbols). The PDF writer embeds a
//! subset of each font ([`Font::subset`]): the glyph ids stay as they are
//! and the outlines of unused glyphs are emptied, so the CID of a glyph is
//! its glyph id and composite glyphs keep their parts.

use std::collections::BTreeSet;
use std::sync::LazyLock;

const REGULAR_DATA: &[u8] = include_bytes!("../../../data/fonts/DejaVuSansCondensed.ttf");
const BOLD_DATA: &[u8] = include_bytes!("../../../data/fonts/DejaVuSansCondensed-Bold.ttf");

/// Regular or bold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Style {
    Regular,
    Bold,
}

/// A parsed TrueType font with the metrics the layout and the PDF need.
pub struct Font {
    pub data: &'static [u8],
    face: ttf_parser::Face<'static>,
    pub units_per_em: f64,
    /// PostScript name for the PDF ("DejaVuSansCondensed").
    pub name: &'static str,
    /// The glyph printed for characters the font lacks ('?').
    fallback: u16,
}

static REGULAR: LazyLock<Font> = LazyLock::new(|| Font::parse(REGULAR_DATA, "DejaVuSansCondensed"));
static BOLD: LazyLock<Font> = LazyLock::new(|| Font::parse(BOLD_DATA, "DejaVuSansCondensed-Bold"));

/// The font of a style.
pub fn font(style: Style) -> &'static Font {
    match style {
        Style::Regular => &REGULAR,
        Style::Bold => &BOLD,
    }
}

/// Width of `text` at `size` points in the font of `style`.
pub fn text_width(text: &str, size: f64, style: Style) -> f64 {
    font(style).width(text, size)
}

impl Font {
    fn parse(data: &'static [u8], name: &'static str) -> Self {
        let face = ttf_parser::Face::parse(data, 0).expect("the embedded font parses");
        let fallback = face.glyph_index('?').map_or(0, |g| g.0);
        Self { data, units_per_em: face.units_per_em() as f64, face, name, fallback }
    }

    /// Glyph id of a character (the fallback glyph when the font has none).
    pub fn glyph(&self, c: char) -> u16 {
        let c = match c {
            '\u{2212}' if self.face.glyph_index(c).is_none() => '-',
            c => c,
        };
        self.face.glyph_index(c).map_or(self.fallback, |g| g.0)
    }

    /// True when the font has a glyph for `c`.
    pub fn has(&self, c: char) -> bool {
        self.face.glyph_index(c).is_some()
    }

    /// Advance width of a glyph in font units.
    pub fn advance(&self, glyph: u16) -> u16 {
        self.face.glyph_hor_advance(ttf_parser::GlyphId(glyph)).unwrap_or(0)
    }

    /// Advance width of a glyph in thousandths of the font size (PDF widths).
    pub fn advance_1000(&self, glyph: u16) -> f64 {
        self.advance(glyph) as f64 * 1000.0 / self.units_per_em
    }

    /// Width of `text` at `size` points.
    pub fn width(&self, text: &str, size: f64) -> f64 {
        let units: u32 = text.chars().filter(|c| !c.is_control()).map(|c| self.advance(self.glyph(c)) as u32).sum();
        units as f64 * size / self.units_per_em
    }

    /// Ascender, descender (negative), cap height and the bounding box in
    /// thousandths of the font size, and the italic angle.
    pub fn metrics(&self) -> FontMetrics {
        let s = 1000.0 / self.units_per_em;
        let bb = self.face.global_bounding_box();
        FontMetrics {
            ascent: self.face.ascender() as f64 * s,
            descent: self.face.descender() as f64 * s,
            cap_height: self.face.capital_height().unwrap_or(self.face.ascender()) as f64 * s,
            bbox: [bb.x_min as f64 * s, bb.y_min as f64 * s, bb.x_max as f64 * s, bb.y_max as f64 * s],
            italic_angle: self.face.italic_angle() as f64,
        }
    }

    /// A copy of the font that keeps only the outlines of `glyphs` (and of
    /// the parts of composite glyphs, and glyph 0). Glyph ids are not
    /// changed. Tables a PDF viewer does not need (names, layout, kerning)
    /// are left out. Falls back to the whole font if the file cannot be
    /// read as expected.
    pub fn subset(&self, glyphs: &BTreeSet<u16>) -> Vec<u8> {
        subset_truetype(self.data, glyphs).unwrap_or_else(|| self.data.to_vec())
    }
}

/// Font metrics in thousandths of the font size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontMetrics {
    pub ascent: f64,
    pub descent: f64,
    pub cap_height: f64,
    pub bbox: [f64; 4],
    pub italic_angle: f64,
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(d.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

/// The tables of a TrueType file: (tag, bytes).
fn tables(data: &[u8]) -> Option<Vec<([u8; 4], &[u8])>> {
    let n = u16_at(data, 4)? as usize;
    (0..n)
        .map(|i| {
            let rec = 12 + 16 * i;
            let tag: [u8; 4] = data.get(rec..rec + 4)?.try_into().ok()?;
            let off = u32_at(data, rec + 8)? as usize;
            let len = u32_at(data, rec + 12)? as usize;
            Some((tag, data.get(off..off + len)?))
        })
        .collect()
}

/// Composite glyph flags (OpenType 'glyf' table).
const ARG_1_AND_2_ARE_WORDS: u16 = 0x0001;
const WE_HAVE_A_SCALE: u16 = 0x0008;
const MORE_COMPONENTS: u16 = 0x0020;
const WE_HAVE_AN_X_AND_Y_SCALE: u16 = 0x0040;
const WE_HAVE_A_TWO_BY_TWO: u16 = 0x0080;

/// The glyph ids a composite glyph is made of.
fn components(glyph: &[u8]) -> Vec<u16> {
    let mut out = Vec::new();
    if glyph.len() < 10 || (glyph[0] as i8) >= 0 {
        return out; // a simple glyph (numberOfContours ≥ 0)
    }
    let mut at = 10;
    while let (Some(flags), Some(id)) = (u16_at(glyph, at), u16_at(glyph, at + 2)) {
        out.push(id);
        at += 4 + if flags & ARG_1_AND_2_ARE_WORDS != 0 { 4 } else { 2 };
        at += if flags & WE_HAVE_A_SCALE != 0 {
            2
        } else if flags & WE_HAVE_AN_X_AND_Y_SCALE != 0 {
            4
        } else if flags & WE_HAVE_A_TWO_BY_TWO != 0 {
            8
        } else {
            0
        };
        if flags & MORE_COMPONENTS == 0 {
            break;
        }
    }
    out
}

fn checksum(d: &[u8]) -> u32 {
    d.chunks(4).fold(0u32, |s, c| {
        let mut w = [0u8; 4];
        w[..c.len()].copy_from_slice(c);
        s.wrapping_add(u32::from_be_bytes(w))
    })
}

/// The glyph-emptying subset described at [`Font::subset`].
fn subset_truetype(data: &[u8], keep: &BTreeSet<u16>) -> Option<Vec<u8>> {
    let tables = tables(data)?;
    let table = |tag: &[u8; 4]| tables.iter().find(|(t, _)| t == tag).map(|(_, d)| *d);
    let head = table(b"head")?;
    let long = u16_at(head, 50)? == 1;
    let num_glyphs = u16_at(table(b"maxp")?, 4)? as usize;
    let loca = table(b"loca")?;
    let glyf = table(b"glyf")?;
    let offset = |g: usize| -> Option<usize> { if long { u32_at(loca, 4 * g).map(|v| v as usize) } else { u16_at(loca, 2 * g).map(|v| v as usize * 2) } };
    let glyph = |g: usize| -> Option<&[u8]> { glyf.get(offset(g)?..offset(g + 1)?) };

    // Close the set over composite parts.
    let mut wanted: BTreeSet<u16> = keep.iter().copied().filter(|&g| (g as usize) < num_glyphs).collect();
    wanted.insert(0);
    let mut todo: Vec<u16> = wanted.iter().copied().collect();
    while let Some(g) = todo.pop() {
        for c in components(glyph(g as usize)?) {
            if (c as usize) < num_glyphs && wanted.insert(c) {
                todo.push(c);
            }
        }
    }

    // New glyf and (long) loca.
    let mut new_glyf = Vec::new();
    let mut new_loca = Vec::with_capacity(4 * (num_glyphs + 1));
    for g in 0..num_glyphs {
        new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
        if wanted.contains(&(g as u16)) {
            new_glyf.extend_from_slice(glyph(g)?);
            while new_glyf.len() % 4 != 0 {
                new_glyf.push(0);
            }
        }
    }
    new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
    let mut new_head = head.to_vec();
    new_head[8..12].copy_from_slice(&[0; 4]); // checkSumAdjustment
    new_head[50..52].copy_from_slice(&1u16.to_be_bytes()); // long loca
    // 'post' version 3: no glyph names.
    let post = table(b"post").map(|p| {
        let mut p = p.get(..32).unwrap_or(p).to_vec();
        p.resize(32, 0);
        p[0..4].copy_from_slice(&0x0003_0000u32.to_be_bytes());
        p
    });

    let mut out_tables: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    for tag in [b"OS/2", b"cvt ", b"fpgm", b"glyf", b"head", b"hhea", b"hmtx", b"loca", b"maxp", b"post", b"prep"] {
        let bytes = match tag {
            b"glyf" => new_glyf.clone(),
            b"loca" => new_loca.clone(),
            b"head" => new_head.clone(),
            b"post" => match &post {
                Some(p) => p.clone(),
                None => continue,
            },
            t => match table(t) {
                Some(d) => d.to_vec(),
                None => continue,
            },
        };
        out_tables.push((*tag, bytes));
    }

    // The file: offset table, table records (sorted by tag), tables padded to 4 bytes.
    let n = out_tables.len() as u16;
    let mut entry_selector = 0u16;
    while (1u16 << (entry_selector + 1)) <= n {
        entry_selector += 1;
    }
    let search_range = (1u16 << entry_selector) * 16;
    let mut out = Vec::new();
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&n.to_be_bytes());
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&entry_selector.to_be_bytes());
    out.extend_from_slice(&(n * 16 - search_range).to_be_bytes());
    let mut at = 12 + 16 * n as usize;
    let mut body = Vec::new();
    let mut head_at = 0;
    for (tag, bytes) in &out_tables {
        if tag == b"head" {
            head_at = at;
        }
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum(bytes).to_be_bytes());
        out.extend_from_slice(&(at as u32).to_be_bytes());
        out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
        body.extend_from_slice(bytes);
        while body.len() % 4 != 0 {
            body.push(0);
        }
        at = 12 + 16 * n as usize + body.len();
    }
    out.extend_from_slice(&body);
    let adjust = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
    out[head_at + 8..head_at + 12].copy_from_slice(&adjust.to_be_bytes());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_font_has_the_symbols_the_labels_use() {
        for style in [Style::Regular, Style::Bold] {
            let f = font(style);
            for c in "Σσφγεψλρμ²³⁴·×−≤≥°ΔΩθ√∞…–—“”’€".chars() {
                assert!(f.has(c), "{style:?} lacks {c}");
            }
        }
    }

    #[test]
    fn widths_scale_with_size_and_bold_is_wider() {
        let w = text_width("Support reactions", 10.0, Style::Regular);
        assert!(w > 50.0 && w < 120.0, "{w}");
        assert!((text_width("Support reactions", 20.0, Style::Regular) - 2.0 * w).abs() < 1e-9);
        assert!(text_width("Support reactions", 10.0, Style::Bold) > w);
        assert_eq!(text_width("", 10.0, Style::Regular), 0.0);
    }

    #[test]
    fn subset_keeps_used_glyphs_and_parses() {
        let f = font(Style::Regular);
        let used: BTreeSet<u16> = "Keystone Σ 12.5 kN·m Å".chars().map(|c| f.glyph(c)).collect();
        let sub = f.subset(&used);
        assert!(sub.len() < f.data.len() / 3, "{} of {}", sub.len(), f.data.len());
        let face = ttf_parser::Face::parse(&sub, 0).expect("the subset parses");
        assert_eq!(face.number_of_glyphs() as usize, ttf_parser::Face::parse(f.data, 0).unwrap().number_of_glyphs() as usize);
        for &g in &used {
            let gid = ttf_parser::GlyphId(g);
            assert_eq!(face.glyph_hor_advance(gid), Some(f.advance(g)));
            let mut sink = Outline(0);
            let space = f.glyph(' ');
            if g != space {
                assert!(face.outline_glyph(gid, &mut sink).is_some(), "glyph {g} keeps its outline");
            }
        }
        // An unused glyph has no outline any more.
        let z = f.glyph('Z');
        assert!(face.outline_glyph(ttf_parser::GlyphId(z), &mut Outline(0)).is_none());
        // The whole-file checksum is the magic number.
        assert_eq!(checksum(&sub), 0xB1B0_AFBA);
    }

    struct Outline(usize);

    impl ttf_parser::OutlineBuilder for Outline {
        fn move_to(&mut self, _: f32, _: f32) {
            self.0 += 1;
        }
        fn line_to(&mut self, _: f32, _: f32) {}
        fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
        fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
        fn close(&mut self) {}
    }
}
