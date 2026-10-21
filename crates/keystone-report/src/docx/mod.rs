//! Word (.docx) output of the report model: a zip of WordprocessingML
//! parts. Chapters use Word's built-in heading styles (so Word builds the
//! table of contents from them; the contents field is updated when the
//! file is opened), tables repeat their header row on every page, the
//! cover has no page header, and drawings are embedded as PNG pictures.

mod png;
mod zip;

pub(crate) use png::encode as png_encode;

use crate::doc::{Align, Block, Report, RowStyle, Table};
use std::fmt::Write as _;

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const DRAWING_NS: &str = r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture""#;
const XML_HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// Writes a report as a Word document.
pub fn write_docx(report: &Report) -> Vec<u8> {
    let mut w = DocWriter { body: String::new(), images: Vec::new(), report };
    w.document();
    let mut z = zip::Zip::new();
    z.add("[Content_Types].xml", content_types(&w.images).as_bytes());
    z.add("_rels/.rels", ROOT_RELS.as_bytes());
    z.add("docProps/core.xml", core_props(report).as_bytes());
    z.add("word/document.xml", w.body.as_bytes());
    z.add("word/styles.xml", STYLES.as_bytes());
    z.add("word/settings.xml", SETTINGS.as_bytes());
    z.add("word/header1.xml", header(report).as_bytes());
    z.add("word/footer1.xml", footer(report).as_bytes());
    z.add("word/_rels/document.xml.rels", document_rels(&w.images).as_bytes());
    for (i, png) in w.images.iter().enumerate() {
        z.add(&format!("word/media/image{}.png", i + 1), png);
    }
    z.finish()
}

/// Text with the XML special characters escaped (and control characters dropped).
fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c if (c as u32) < 0x20 && c != '\t' => {}
            c => o.push(c),
        }
    }
    o
}

/// Twentieths of a point.
fn twips(pt: f64) -> i64 {
    (pt * 20.0).round() as i64
}

struct DocWriter<'a> {
    body: String,
    images: Vec<Vec<u8>>,
    report: &'a Report,
}

impl DocWriter<'_> {
    /// A paragraph of one run; `style` is a paragraph style id.
    fn para(&mut self, style: Option<&str>, text: &str) {
        self.body.push_str("<w:p>");
        if let Some(s) = style {
            let _ = write!(self.body, "<w:pPr><w:pStyle w:val=\"{s}\"/></w:pPr>");
        }
        self.run(text, false, None, None);
        self.body.push_str("</w:p>");
    }

    /// A run; line breaks in the text become breaks.
    fn run(&mut self, text: &str, bold: bool, color: Option<&str>, size_half_pt: Option<u32>) {
        let mut props = String::new();
        if bold {
            props.push_str("<w:b/>");
        }
        if let Some(c) = color {
            let _ = write!(props, "<w:color w:val=\"{c}\"/>");
        }
        if let Some(s) = size_half_pt {
            let _ = write!(props, "<w:sz w:val=\"{s}\"/><w:szCs w:val=\"{s}\"/>");
        }
        self.body.push_str("<w:r>");
        if !props.is_empty() {
            let _ = write!(self.body, "<w:rPr>{props}</w:rPr>");
        }
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                self.body.push_str("<w:br/>");
            }
            let _ = write!(self.body, "<w:t xml:space=\"preserve\">{}</w:t>", esc(line));
        }
        self.body.push_str("</w:r>");
    }

    fn page_break(&mut self) {
        self.body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
    }

    fn document(&mut self) {
        let r = self.report;
        let _ = write!(self.body, "{XML_HEAD}<w:document {W_NS} {DRAWING_NS}><w:body>");
        if let Some(c) = &r.cover {
            self.para(Some("Title"), &c.title);
            self.para(Some("Subtitle"), &c.subtitle);
            self.key_values(&c.fields);
            if !c.notes.trim().is_empty() {
                self.para(None, &c.notes);
            }
            if !c.sign_off.is_empty() {
                let mut t = Table { headers: vec!["Role".into(), "Name".into(), "Signature and date".into()], ..Default::default() };
                for (role, name) in &c.sign_off {
                    t.rows.push(vec![role.clone(), name.clone(), String::new()]);
                }
                self.para(None, "");
                self.table(&t);
            }
            self.page_break();
        }
        if r.contents && !r.chapters.is_empty() {
            self.para(Some("TOCHeading"), "Contents");
            self.body.push_str(
                "<w:p><w:r><w:fldChar w:fldCharType=\"begin\" w:dirty=\"true\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> TOC \\o \"1-2\" \\h \\z \\u </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>The table of contents is built when Word updates the fields (it asks when the document is opened).</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>",
            );
            self.page_break();
        }
        for (i, ch) in r.chapters.iter().enumerate() {
            let n = i + 1;
            self.para(Some("Heading1"), &format!("{n}  {}", ch.title));
            let mut sub = 0;
            for b in &ch.blocks {
                match b {
                    Block::Heading(h) => {
                        sub += 1;
                        self.para(Some("Heading2"), &format!("{n}.{sub}  {h}"));
                    }
                    Block::Paragraph(p) => {
                        for para in p.split("\n\n") {
                            self.para(None, para);
                        }
                    }
                    Block::Note(t) => self.para(Some("Note"), t),
                    Block::KeyValues(kv) => self.key_values(kv),
                    Block::Table(t) => self.table(t),
                    Block::Figure(f) => {
                        if let Some(img) = png::rasterise(f, 1600) {
                            self.image(&img);
                        }
                    }
                    Block::Image(img) => self.image(img),
                }
            }
        }
        let p = &r.page;
        let orient = if p.width > p.height { " w:orient=\"landscape\"" } else { "" };
        let title_pg = if r.cover.is_some() { "<w:titlePg/>" } else { "" };
        let _ = write!(
            self.body,
            "<w:sectPr><w:headerReference w:type=\"default\" r:id=\"rIdHeader\"/><w:footerReference w:type=\"default\" r:id=\"rIdFooter\"/><w:pgSz w:w=\"{}\" w:h=\"{}\"{orient}/><w:pgMar w:top=\"{}\" w:right=\"{}\" w:bottom=\"{}\" w:left=\"{}\" w:header=\"{}\" w:footer=\"{}\" w:gutter=\"0\"/>{title_pg}</w:sectPr></w:body></w:document>",
            twips(p.width),
            twips(p.height),
            twips(p.margin_top),
            twips(p.margin_right),
            twips(p.margin_bottom),
            twips(p.margin_left),
            twips(p.margin_top - 30.0),
            twips(p.margin_bottom - 30.0),
        );
    }

    fn key_values(&mut self, rows: &[(String, String)]) {
        if rows.is_empty() {
            return;
        }
        self.body.push_str("<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblLayout w:type=\"autofit\"/><w:tblCellMar><w:left w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"240\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr>");
        for (k, v) in rows {
            self.body.push_str("<w:tr><w:tc><w:p><w:pPr><w:spacing w:after=\"20\"/></w:pPr>");
            self.run(k, true, Some("646464"), None);
            self.body.push_str("</w:p></w:tc><w:tc><w:p><w:pPr><w:spacing w:after=\"20\"/></w:pPr>");
            self.run(v, false, None, None);
            self.body.push_str("</w:p></w:tc></w:tr>");
        }
        self.body.push_str("</w:tbl>");
        self.para(None, "");
    }

    fn table(&mut self, t: &Table) {
        if let Some(c) = &t.caption {
            self.para(Some("Caption"), c);
        }
        let align = t.alignments();
        let size = if t.headers.len() > 10 { 13 } else { 15 };
        self.body.push_str("<w:tbl><w:tblPr><w:tblStyle w:val=\"ReportTable\"/><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:tblLayout w:type=\"autofit\"/></w:tblPr><w:tblGrid>");
        for _ in &t.headers {
            self.body.push_str("<w:gridCol/>");
        }
        self.body.push_str("</w:tblGrid>");
        let cell = |w: &mut Self, text: &str, right: bool, bold: bool, color: Option<&str>, fill: Option<&str>| {
            w.body.push_str("<w:tc>");
            if let Some(f) = fill {
                let _ = write!(w.body, "<w:tcPr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{f}\"/></w:tcPr>");
            }
            w.body.push_str("<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/>");
            if right {
                w.body.push_str("<w:jc w:val=\"right\"/>");
            }
            w.body.push_str("</w:pPr>");
            w.run(text, bold, color, Some(size));
            w.body.push_str("</w:p></w:tc>");
        };
        self.body.push_str("<w:tr><w:trPr><w:tblHeader/><w:cantSplit/></w:trPr>");
        for (c, h) in t.headers.iter().enumerate() {
            cell(self, h, align.get(c) == Some(&Align::Right), true, None, Some("E2E8F0"));
        }
        self.body.push_str("</w:tr>");
        for (r, row) in t.rows.iter().enumerate() {
            let (bold, color) = match t.style(r) {
                RowStyle::Normal => (false, None),
                RowStyle::Bold => (true, None),
                RowStyle::Warning => (false, Some("B01E1E")),
            };
            self.body.push_str("<w:tr><w:trPr><w:cantSplit/></w:trPr>");
            for c in 0..t.headers.len() {
                let text = row.get(c).map_or("", |s| s.as_str());
                cell(self, text, align.get(c) == Some(&Align::Right), bold, color, (r % 2 == 1).then_some("F5F7FA"));
            }
            self.body.push_str("</w:tr>");
        }
        self.body.push_str("</w:tbl>");
        if t.rows.is_empty() {
            self.para(Some("Note"), "(no rows)");
        } else {
            self.para(None, "");
        }
    }

    fn image(&mut self, img: &crate::doc::Image) {
        if img.width_px == 0 || img.height_px == 0 || img.rgb.len() < (img.width_px * img.height_px * 3) as usize {
            return;
        }
        self.images.push(png::encode(img.width_px, img.height_px, &img.rgb));
        let n = self.images.len();
        let width_pt = self.report.page.content_width() * img.width_share.clamp(0.05, 1.0);
        let height_pt = (width_pt * img.height_px as f64 / img.width_px as f64).min(self.report.page.content_height() * 0.6);
        let width_pt = height_pt * img.width_px as f64 / img.height_px as f64;
        let (cx, cy) = ((width_pt * 12_700.0) as i64, (height_pt * 12_700.0) as i64);
        let _ = write!(
            self.body,
            "<w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{n}\" name=\"Picture {n}\"/><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"image{n}.png\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"rIdImg{n}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"
        );
        if !img.caption.is_empty() {
            self.para(Some("Note"), &img.caption);
        }
    }
}

fn content_types(images: &[Vec<u8>]) -> String {
    let png = if images.is_empty() { "" } else { "<Default Extension=\"png\" ContentType=\"image/png\"/>" };
    format!(
        "{XML_HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>{png}<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/><Override PartName=\"/word/settings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml\"/><Override PartName=\"/word/header1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml\"/><Override PartName=\"/word/footer1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/></Types>"
    )
}

const ROOT_RELS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/></Relationships>";

fn document_rels(images: &[Vec<u8>]) -> String {
    let mut s = format!(
        "{XML_HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rIdStyles\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/><Relationship Id=\"rIdSettings\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/><Relationship Id=\"rIdHeader\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/header\" Target=\"header1.xml\"/><Relationship Id=\"rIdFooter\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer\" Target=\"footer1.xml\"/>"
    );
    for i in 1..=images.len() {
        let _ = write!(s, "<Relationship Id=\"rIdImg{i}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image{i}.png\"/>");
    }
    s.push_str("</Relationships>");
    s
}

fn core_props(r: &Report) -> String {
    format!(
        "{XML_HEAD}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title><dc:subject>{}</dc:subject><dc:creator>{}</dc:creator></cp:coreProperties>",
        esc(&r.title),
        esc(&r.header_left),
        esc(&r.author)
    )
}

/// Header: project on the left, number and revision on the right.
fn header(r: &Report) -> String {
    let right = twips(r.page.content_width());
    format!(
        "{XML_HEAD}<w:hdr {W_NS}><w:p><w:pPr><w:pStyle w:val=\"HeaderText\"/><w:tabs><w:tab w:val=\"right\" w:pos=\"{right}\"/></w:tabs></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r><w:r><w:tab/><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:hdr>",
        esc(&r.header_left),
        esc(&r.header_right)
    )
}

/// Footer: file and date on the left, "Page x of y" on the right.
fn footer(r: &Report) -> String {
    let right = twips(r.page.content_width());
    format!(
        "{XML_HEAD}<w:ftr {W_NS}><w:p><w:pPr><w:pStyle w:val=\"FooterText\"/><w:tabs><w:tab w:val=\"right\" w:pos=\"{right}\"/></w:tabs></w:pPr><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r><w:r><w:tab/><w:t xml:space=\"preserve\">Page </w:t></w:r><w:fldSimple w:instr=\" PAGE \"><w:r><w:t>1</w:t></w:r></w:fldSimple><w:r><w:t xml:space=\"preserve\"> of </w:t></w:r><w:fldSimple w:instr=\" NUMPAGES \"><w:r><w:t>1</w:t></w:r></w:fldSimple></w:p></w:ftr>",
        esc(&r.footer_left)
    )
}

const SETTINGS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:settings xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:updateFields w:val=\"true\"/><w:defaultTabStop w:val=\"720\"/><w:compat><w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat></w:settings>";

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:cs="Arial" w:eastAsia="Arial"/><w:sz w:val="19"/><w:szCs w:val="19"/><w:color w:val="141414"/><w:lang w:val="en-GB"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="80" w:line="264" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>
<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:before="2400" w:after="120"/></w:pPr><w:rPr><w:b/><w:color w:val="184878"/><w:sz w:val="48"/><w:szCs w:val="48"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Subtitle"><w:name w:val="Subtitle"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="480"/></w:pPr><w:rPr><w:sz w:val="28"/><w:szCs w:val="28"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="360" w:after="120"/><w:pBdr><w:bottom w:val="single" w:sz="8" w:space="2" w:color="184878"/></w:pBdr><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:color w:val="184878"/><w:sz w:val="30"/><w:szCs w:val="30"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="200" w:after="80"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:sz w:val="23"/><w:szCs w:val="23"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="TOCHeading"><w:name w:val="TOC Heading"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:spacing w:after="200"/></w:pPr><w:rPr><w:b/><w:color w:val="184878"/><w:sz w:val="30"/><w:szCs w:val="30"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Caption"><w:name w:val="caption"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:before="60" w:after="40"/></w:pPr><w:rPr><w:b/><w:color w:val="184878"/><w:sz w:val="17"/><w:szCs w:val="17"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Note"><w:name w:val="Note"/><w:basedOn w:val="Normal"/><w:rPr><w:color w:val="646464"/><w:sz w:val="16"/><w:szCs w:val="16"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="HeaderText"><w:name w:val="Header Text"/><w:basedOn w:val="Normal"/><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="4" w:space="2" w:color="969696"/></w:pBdr></w:pPr><w:rPr><w:color w:val="646464"/><w:sz w:val="15"/><w:szCs w:val="15"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="FooterText"><w:name w:val="Footer Text"/><w:basedOn w:val="Normal"/><w:pPr><w:pBdr><w:top w:val="single" w:sz="4" w:space="2" w:color="969696"/></w:pBdr></w:pPr><w:rPr><w:color w:val="646464"/><w:sz w:val="15"/><w:szCs w:val="15"/></w:rPr></w:style>
<w:style w:type="table" w:styleId="ReportTable"><w:name w:val="Report Table"/><w:tblPr><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="969696"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="969696"/><w:insideH w:val="single" w:sz="2" w:space="0" w:color="D0D0D0"/></w:tblBorders><w:tblCellMar><w:left w:w="57" w:type="dxa"/><w:right w:w="57" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style>
</w:styles>"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Chapter, Cover, Figure, FigureLine};

    #[test]
    fn a_docx_has_the_parts_and_the_text() {
        let mut ch = Chapter::new("Loads & combinations");
        ch.heading("Patterns").paragraph("Dead load <G>").note("small");
        let mut t = Table::new("Table 1", vec!["Joint".into(), "FZ (kN)".into()]);
        t.row(vec!["J1".into(), "12.50".into()]);
        ch.table(t);
        ch.blocks.push(Block::Figure(Figure { caption: "Drawing".into(), lines: vec![FigureLine { a: [0.0, 0.0], b: [1.0, 1.0], width: 1.0, color: [0, 0, 0] }], polygons: vec![], labels: vec![], max_height: 0.4 }));
        let report = Report {
            title: "Structural analysis report".into(),
            header_left: "Warehouse".into(),
            cover: Some(Cover { title: "Structural analysis report".into(), subtitle: "Warehouse".into(), ..Default::default() }),
            contents: true,
            chapters: vec![ch],
            ..Default::default()
        };
        let bytes = write_docx(&report);
        let parts = zip::read(&bytes);
        let names: Vec<&str> = parts.iter().map(|p| p.0.as_str()).collect();
        for n in ["[Content_Types].xml", "word/document.xml", "word/styles.xml", "word/header1.xml", "word/footer1.xml", "word/media/image1.png"] {
            assert!(names.contains(&n), "{n} in {names:?}");
        }
        let doc = String::from_utf8(parts.iter().find(|p| p.0 == "word/document.xml").unwrap().1.clone()).unwrap();
        assert!(doc.contains("1  Loads &amp; combinations"));
        assert!(doc.contains("1.1  Patterns"));
        assert!(doc.contains("Dead load &lt;G&gt;"));
        assert!(doc.contains("<w:tblHeader/>"));
        assert!(doc.contains("TOC \\o"));
        assert!(doc.contains("<w:titlePg/>"));
        let footer = String::from_utf8(parts.iter().find(|p| p.0 == "word/footer1.xml").unwrap().1.clone()).unwrap();
        assert!(footer.contains("NUMPAGES"));
    }
}
