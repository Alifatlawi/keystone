//! PDF output of a laid-out report: one content stream per page, the two
//! fonts embedded as subsets (Type 0 / CIDFontType2, Identity-H, with a
//! ToUnicode map so text can be searched and copied), pictures as image
//! XObjects and the chapters as bookmarks.

mod objects;

use crate::doc::{Report, Rgb};
use crate::fonts::{Style, font};
use crate::layout::{Item, Layout, layout};
use objects::{PdfFile, num, text_string};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Lays out and writes a report as PDF.
pub fn write_pdf(report: &Report) -> Vec<u8> {
    pdf_from_layout(&layout(report), report)
}

/// Writes laid-out pages as PDF (`report` gives the document properties).
pub fn pdf_from_layout(l: &Layout, report: &Report) -> Vec<u8> {
    let mut f = PdfFile::new();
    let catalog = f.reserve();
    let pages_id = f.reserve();

    // Glyphs used per font, with the character each one stands for.
    let mut used: BTreeMap<Style, BTreeMap<u16, char>> = BTreeMap::new();
    for page in &l.pages {
        for item in &page.items {
            if let Item::Text { style, text, .. } = item {
                let fnt = font(*style);
                let map = used.entry(*style).or_default();
                for c in text.chars().filter(|c| !c.is_control()) {
                    map.entry(fnt.glyph(c)).or_insert(c);
                }
            }
        }
    }
    let mut font_ids = BTreeMap::new();
    for (style, glyphs) in &used {
        font_ids.insert(*style, embed_font(&mut f, *style, glyphs));
    }
    let image_ids: Vec<usize> = l
        .images
        .iter()
        .map(|img| f.add_stream(&format!("/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8", img.width_px, img.height_px), &img.rgb))
        .collect();

    let mut fonts_dict = String::new();
    for (style, id) in &font_ids {
        let _ = write!(fonts_dict, " /{} {id} 0 R", font_key(*style));
    }
    let mut xobjects = String::new();
    for (i, id) in image_ids.iter().enumerate() {
        let _ = write!(xobjects, " /Im{i} {id} 0 R");
    }
    let resources = format!(
        "<< /Font <<{fonts_dict} >>{} /ProcSet [/PDF /Text /ImageC] >>",
        if xobjects.is_empty() { String::new() } else { format!(" /XObject <<{xobjects} >>") }
    );
    let resources_id = f.add(resources);

    let mut page_ids = Vec::new();
    for page in &l.pages {
        let content = page_content(page, l.height);
        let content_id = f.add_stream("", content.as_bytes());
        let id = f.add(format!(
            "<< /Type /Page /Parent {pages_id} 0 R /MediaBox [0 0 {} {}] /Resources {resources_id} 0 R /Contents {content_id} 0 R >>",
            num(l.width),
            num(l.height)
        ));
        page_ids.push(id);
    }
    let kids: Vec<String> = page_ids.iter().map(|id| format!("{id} 0 R")).collect();
    f.set(pages_id, format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), page_ids.len()));

    let outlines = outlines(&mut f, l, &page_ids);
    let outline_entry = outlines.map(|o| format!(" /Outlines {o} 0 R /PageMode /UseOutlines")).unwrap_or_default();
    f.set(catalog, format!("<< /Type /Catalog /Pages {pages_id} 0 R{outline_entry} >>"));
    let mut info = format!("<< /Title {} /Creator (Keystone) /Producer (Keystone report writer)", text_string(&report.title));
    if !report.author.is_empty() {
        let _ = write!(info, " /Author {}", text_string(&report.author));
    }
    if !report.header_left.is_empty() {
        let _ = write!(info, " /Subject {}", text_string(&report.header_left));
    }
    info.push_str(" >>");
    let info_id = f.add(info);
    f.finish(catalog, Some(info_id))
}

fn font_key(style: Style) -> &'static str {
    match style {
        Style::Regular => "F1",
        Style::Bold => "F2",
    }
}

fn rgb(c: Rgb) -> String {
    format!("{} {} {}", num(c[0] as f64 / 255.0), num(c[1] as f64 / 255.0), num(c[2] as f64 / 255.0))
}

/// The drawing operators of a page (PDF y runs up from the bottom).
fn page_content(page: &crate::layout::Page, height: f64) -> String {
    let mut s = String::new();
    let y = |v: f64| num(height - v);
    for item in &page.items {
        match item {
            Item::Text { x, y: by, size, style, color, text } => {
                let fnt = font(*style);
                let mut hex = String::with_capacity(text.len() * 4);
                for c in text.chars().filter(|c| !c.is_control()) {
                    let _ = write!(hex, "{:04X}", fnt.glyph(c));
                }
                let _ = writeln!(s, "BT /{} {} Tf {} rg 1 0 0 1 {} {} Tm <{hex}> Tj ET", font_key(*style), num(*size), rgb(*color), num(*x), y(*by));
            }
            Item::Line { from, to, width, color } => {
                let _ = writeln!(s, "{} RG {} w {} {} m {} {} l S", rgb(*color), num(*width), num(from[0]), y(from[1]), num(to[0]), y(to[1]));
            }
            Item::Rect { x, y: top, w, h, fill, stroke } => {
                let rect = format!("{} {} {} {} re", num(*x), y(top + h), num(*w), num(*h));
                if let Some(c) = fill {
                    let _ = writeln!(s, "{} rg {rect} f", rgb(*c));
                }
                if let Some((c, lw)) = stroke {
                    let _ = writeln!(s, "{} RG {} w {rect} S", rgb(*c), num(*lw));
                }
            }
            Item::Polygon { points, fill } => {
                if points.len() >= 3 {
                    let _ = write!(s, "{} rg {} {} m", rgb(*fill), num(points[0][0]), y(points[0][1]));
                    for p in &points[1..] {
                        let _ = write!(s, " {} {} l", num(p[0]), y(p[1]));
                    }
                    s.push_str(" h f\n");
                }
            }
            Item::Image { x, y: top, w, h, index } => {
                let _ = writeln!(s, "q {} 0 0 {} {} {} cm /Im{index} Do Q", num(*w), num(*h), num(*x), y(top + h));
            }
        }
    }
    s
}

/// Embeds a font subset: the Type 0 font, its CIDFont, descriptor, font
/// file and ToUnicode map. Returns the Type 0 font's object number.
fn embed_font(f: &mut PdfFile, style: Style, glyphs: &BTreeMap<u16, char>) -> usize {
    let fnt = font(style);
    let set: BTreeSet<u16> = glyphs.keys().copied().collect();
    let data = fnt.subset(&set);
    // A subset is named with six capital letters before the font's name.
    let hash = set.iter().fold(5381u32 ^ style as u32, |h, &g| h.wrapping_mul(33) ^ g as u32);
    let tag: String = (0..6).map(|i| (b'A' + ((hash >> (i * 5)) % 26) as u8) as char).collect();
    let name = format!("{tag}+{}", fnt.name);
    let file = f.add_stream(&format!("/Length1 {}", data.len()), &data);
    let m = fnt.metrics();
    let flags = 32; // non-symbolic
    let descriptor = f.add(format!(
        "<< /Type /FontDescriptor /FontName /{name} /Flags {flags} /FontBBox [{} {} {} {}] /ItalicAngle {} /Ascent {} /Descent {} /CapHeight {} /StemV {} /FontFile2 {file} 0 R >>",
        num(m.bbox[0]),
        num(m.bbox[1]),
        num(m.bbox[2]),
        num(m.bbox[3]),
        num(m.italic_angle),
        num(m.ascent),
        num(m.descent),
        num(m.cap_height),
        if style == Style::Bold { 140 } else { 80 }
    ));
    let mut widths = String::new();
    for &g in &set {
        let _ = write!(widths, "{g} [{}] ", num(fnt.advance_1000(g)));
    }
    let cid_font = f.add(format!(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descriptor} 0 R /DW 1000 /W [{}] /CIDToGIDMap /Identity >>",
        widths.trim_end()
    ));
    let to_unicode = f.add_stream("", to_unicode_cmap(glyphs).as_bytes());
    f.add(format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [{cid_font} 0 R] /ToUnicode {to_unicode} 0 R >>"
    ))
}

/// The ToUnicode CMap: glyph id to the character it was used for.
fn to_unicode_cmap(glyphs: &BTreeMap<u16, char>) -> String {
    let mut s = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let entries: Vec<(&u16, &char)> = glyphs.iter().collect();
    for chunk in entries.chunks(100) {
        let _ = writeln!(s, "{} beginbfchar", chunk.len());
        for (g, c) in chunk {
            let mut utf16 = String::new();
            let mut buf = [0u16; 2];
            for u in c.encode_utf16(&mut buf) {
                let _ = write!(utf16, "{u:04X}");
            }
            let _ = writeln!(s, "<{g:04X}> <{utf16}>");
        }
        s.push_str("endbfchar\n");
    }
    s.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    s
}

/// Bookmarks: chapters with their sub-chapters. Returns the outline root.
fn outlines(f: &mut PdfFile, l: &Layout, page_ids: &[usize]) -> Option<usize> {
    if l.outline.is_empty() {
        return None;
    }
    let root = f.reserve();
    // (entry index, children indices)
    let mut tree: Vec<(usize, Vec<usize>)> = Vec::new();
    for (i, e) in l.outline.iter().enumerate() {
        match (e.level, tree.last_mut()) {
            (2, Some(last)) => last.1.push(i),
            _ => tree.push((i, Vec::new())),
        }
    }
    let ids: Vec<usize> = l.outline.iter().map(|_| f.reserve()).collect();
    let dest = |i: usize| {
        let e = &l.outline[i];
        format!("[{} 0 R /XYZ 0 {} null]", page_ids[e.page.min(page_ids.len() - 1)], num(l.height - e.y + 14.0))
    };
    let tops: Vec<usize> = tree.iter().map(|t| t.0).collect();
    for (k, (top, children)) in tree.iter().enumerate() {
        let mut d = format!("<< /Title {} /Parent {root} 0 R /Dest {}", text_string(&l.outline[*top].title), dest(*top));
        if k > 0 {
            let _ = write!(d, " /Prev {} 0 R", ids[tops[k - 1]]);
        }
        if k + 1 < tops.len() {
            let _ = write!(d, " /Next {} 0 R", ids[tops[k + 1]]);
        }
        if let (Some(first), Some(last)) = (children.first(), children.last()) {
            let _ = write!(d, " /First {} 0 R /Last {} 0 R /Count -{}", ids[*first], ids[*last], children.len());
        }
        d.push_str(" >>");
        f.set(ids[*top], d);
        for (j, &c) in children.iter().enumerate() {
            let mut d = format!("<< /Title {} /Parent {} 0 R /Dest {}", text_string(&l.outline[c].title), ids[*top], dest(c));
            if j > 0 {
                let _ = write!(d, " /Prev {} 0 R", ids[children[j - 1]]);
            }
            if j + 1 < children.len() {
                let _ = write!(d, " /Next {} 0 R", ids[children[j + 1]]);
            }
            d.push_str(" >>");
            f.set(ids[c], d);
        }
    }
    f.set(root, format!("<< /Type /Outlines /First {} 0 R /Last {} 0 R /Count {} >>", ids[tops[0]], ids[*tops.last().unwrap()], tops.len()));
    Some(root)
}
