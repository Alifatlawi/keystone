//! Excel workbooks (.xlsx, Office Open XML SpreadsheetML): a small writer for
//! the table export and a reader for the table import. Only what tables need:
//! text and number cells, a bold header row that stays in view, column
//! widths and filter buttons; no formulas, dates or formatting on reading.

use crate::zip::{self, Zip};
use std::collections::HashMap;
use std::fmt::Write as _;

/// One worksheet to write.
pub struct Sheet<'a> {
    /// The sheet's tab name (made valid and unique when written).
    pub name: &'a str,
    pub headers: &'a [String],
    pub rows: &'a [Vec<String>],
    /// Columns whose cells are written as numbers when their text is one
    /// (missing entries: text).
    pub numeric: &'a [bool],
}

const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

/// The column letters of column `k` (0: "A", 26: "AA").
pub fn column_letters(mut k: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (k % 26) as u8);
        if k < 26 {
            break;
        }
        k = k / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).expect("ASCII letters")
}

/// Text with the XML special characters escaped and the characters XML
/// cannot hold (control characters other than tab and line breaks) left out.
fn xml_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

/// The cell text as an Excel number, when it is one that reads back the same
/// ("1.5", "-2e-5"; not "007", "+3", "inf" or "1,5").
fn as_number(text: &str) -> Option<&str> {
    let t = text.trim();
    let digits = t.trim_start_matches('-');
    if t.is_empty() || t.starts_with('+') || (digits.len() > 1 && digits.starts_with('0') && !digits.starts_with("0.")) {
        return None;
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite()).map(|_| t)
}

/// Sheet names Excel accepts: no `[]:*?/\`, at most 31 characters, not
/// empty, unique ignoring case.
fn sheet_names(sheets: &[Sheet]) -> Vec<String> {
    let mut used: Vec<String> = Vec::new();
    sheets
        .iter()
        .map(|s| {
            let base: String = s.name.chars().map(|c| if "[]:*?/\\".contains(c) { '-' } else { c }).collect();
            let base = base.trim().trim_matches('\'').to_string();
            let base = if base.is_empty() { "Sheet".to_string() } else { base };
            let mut name: String = base.chars().take(31).collect();
            let mut n = 2;
            while used.iter().any(|u| u.eq_ignore_ascii_case(&name)) {
                let suffix = format!(" ({n})");
                name = base.chars().take(31 - suffix.chars().count()).collect::<String>() + &suffix;
                n += 1;
            }
            used.push(name.clone());
            name
        })
        .collect()
}

fn worksheet(s: &Sheet) -> String {
    let ncols = s.headers.len().max(s.rows.iter().map(Vec::len).max().unwrap_or(0));
    let mut x = String::with_capacity(64 * (s.rows.len() + 1) * ncols.max(1));
    x.push_str(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
    let _ = write!(x, r#"<worksheet xmlns="{MAIN_NS}" xmlns:r="{REL_NS}">"#);
    if ncols > 0 {
        let _ = write!(x, r#"<dimension ref="A1:{}{}"/>"#, column_letters(ncols - 1), s.rows.len() + 1);
    }
    // The header row stays in view.
    x.push_str(r#"<sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews>"#);
    x.push_str(r#"<sheetFormatPr defaultRowHeight="15"/>"#);
    if ncols > 0 {
        x.push_str("<cols>");
        for k in 0..ncols {
            let len = std::iter::once(s.headers.get(k)).chain(s.rows.iter().take(2000).map(|r| r.get(k))).flatten().map(|c| c.chars().count()).max().unwrap_or(0);
            let width = (len as f64 + 2.0).clamp(6.0, 60.0);
            let _ = write!(x, r#"<col min="{0}" max="{0}" width="{width}" customWidth="1"/>"#, k + 1);
        }
        x.push_str("</cols>");
    }
    x.push_str("<sheetData>");
    let row = |x: &mut String, r: usize, cells: &[String], header: bool| {
        let _ = write!(x, r#"<row r="{r}">"#);
        for (k, c) in cells.iter().enumerate() {
            if c.is_empty() {
                continue;
            }
            let at = format!("{}{r}", column_letters(k));
            match (!header && s.numeric.get(k).copied().unwrap_or(false)).then(|| as_number(c)).flatten() {
                Some(v) => {
                    let _ = write!(x, r#"<c r="{at}"><v>{v}</v></c>"#);
                }
                None => {
                    let style = if header { r#" s="1""# } else { "" };
                    let _ = write!(x, r#"<c r="{at}" t="inlineStr"{style}><is><t xml:space="preserve">{}</t></is></c>"#, xml_text(c));
                }
            }
        }
        x.push_str("</row>");
    };
    row(&mut x, 1, s.headers, true);
    for (k, r) in s.rows.iter().enumerate() {
        row(&mut x, k + 2, r, false);
    }
    x.push_str("</sheetData>");
    if !s.headers.is_empty() {
        let _ = write!(x, r#"<autoFilter ref="A1:{}{}"/>"#, column_letters(s.headers.len() - 1), s.rows.len() + 1);
    }
    x.push_str("</worksheet>");
    x
}

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="2"><font><sz val="11"/><name val="Calibri"/><family val="2"/></font><font><b/><sz val="11"/><name val="Calibri"/><family val="2"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#;

/// Writes the sheets as an .xlsx workbook. The same sheets give the same bytes.
pub fn write(sheets: &[Sheet]) -> Vec<u8> {
    let names = sheet_names(sheets);
    let n = sheets.len();
    let mut types = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#);
    let mut book = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="{MAIN_NS}" xmlns:r="{REL_NS}"><bookViews><workbookView/></bookViews><sheets>"#);
    let mut rels = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{PKG_REL_NS}">"#);
    let mut filters = String::new();
    for (k, name) in names.iter().enumerate() {
        let id = k + 1;
        let _ = write!(types, r#"<Override PartName="/xl/worksheets/sheet{id}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#);
        let _ = write!(book, r#"<sheet name="{}" sheetId="{id}" r:id="rId{id}"/>"#, xml_text(name));
        let _ = write!(rels, r#"<Relationship Id="rId{id}" Type="{REL_NS}/worksheet" Target="worksheets/sheet{id}.xml"/>"#);
        let s = &sheets[k];
        if !s.headers.is_empty() {
            let quoted = name.replace('\'', "''");
            let _ = write!(
                filters,
                r#"<definedName name="_xlnm._FilterDatabase" localSheetId="{k}" hidden="1">{}</definedName>"#,
                xml_text(&format!("'{quoted}'!$A$1:${}${}", column_letters(s.headers.len() - 1), s.rows.len() + 1))
            );
        }
    }
    types.push_str("</Types>");
    book.push_str("</sheets>");
    if !filters.is_empty() {
        let _ = write!(book, "<definedNames>{filters}</definedNames>");
    }
    book.push_str("</workbook>");
    let _ = write!(rels, r#"<Relationship Id="rId{}" Type="{REL_NS}/styles" Target="styles.xml"/></Relationships>"#, n + 1);
    let root = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{PKG_REL_NS}"><Relationship Id="rId1" Type="{REL_NS}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
    );
    let mut z = Zip::new();
    z.add("[Content_Types].xml", types.as_bytes());
    z.add("_rels/.rels", root.as_bytes());
    z.add("xl/workbook.xml", book.as_bytes());
    z.add("xl/_rels/workbook.xml.rels", rels.as_bytes());
    z.add("xl/styles.xml", STYLES.as_bytes());
    for (k, s) in sheets.iter().enumerate() {
        z.add(&format!("xl/worksheets/sheet{}.xml", k + 1), worksheet(s).as_bytes());
    }
    z.finish()
}

/// One sheet read back: its name and its rows of cell texts.
pub type SheetRows = (String, Vec<Vec<String>>);

/// The text of `t` elements under `node`, leaving out phonetic runs.
fn inline_text(node: roxmltree::Node) -> String {
    let mut s = String::new();
    for d in node.descendants().filter(|d| d.tag_name().name() == "t") {
        if d.ancestors().any(|a| a.tag_name().name() == "rPh") {
            continue;
        }
        s.push_str(d.text().unwrap_or(""));
    }
    s
}

/// The column of a cell reference ("C12" → 2).
fn ref_column(r: &str) -> Option<usize> {
    let letters: String = r.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    if letters.is_empty() {
        return None;
    }
    letters.chars().try_fold(0usize, |acc, c| Some(acc * 26 + (c.to_ascii_uppercase() as usize - 'A' as usize + 1))).map(|n| n - 1)
}

fn parse_xml<'a>(name: &str, bytes: &'a [u8]) -> Result<roxmltree::Document<'a>, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| format!("{name} is not UTF-8 text"))?;
    // The default options refuse DTDs (no entity expansion).
    roxmltree::Document::parse(text)
        .map_err(|e| format!("{name} is not valid XML: {e}"))
}

/// The id attribute of the relationships namespace (`r:id`).
fn rel_id<'a>(node: roxmltree::Node<'a, '_>) -> Option<&'a str> {
    node.attributes().find(|a| a.name() == "id" && a.namespace().is_some()).map(|a| a.value())
}

/// Reads every worksheet of an .xlsx workbook in tab order: numbers as plain
/// decimal text ("0.25"), true/false cells as "Yes"/"No", text as written.
pub fn read(bytes: &[u8]) -> Result<Vec<SheetRows>, String> {
    let parts: HashMap<String, Vec<u8>> = zip::read(bytes)?.into_iter().map(|(n, d)| (n.trim_start_matches('/').to_string(), d)).collect();
    let part = |name: &str| parts.get(name).ok_or_else(|| format!("the workbook has no {name} (is it an .xlsx file?)"));
    let book_bytes = part("xl/workbook.xml")?;
    let book = parse_xml("xl/workbook.xml", book_bytes)?;
    let rels_bytes = part("xl/_rels/workbook.xml.rels")?;
    let rels = parse_xml("the workbook relationships", rels_bytes)?;
    let targets: HashMap<&str, String> = rels
        .descendants()
        .filter(|n| n.tag_name().name() == "Relationship")
        .filter_map(|n| {
            let target = n.attribute("Target")?;
            let path = match target.strip_prefix('/') {
                Some(abs) => abs.to_string(),
                None => format!("xl/{target}"),
            };
            Some((n.attribute("Id")?, path))
        })
        .collect();
    let shared: Vec<String> = match parts.get("xl/sharedStrings.xml") {
        Some(b) => {
            let doc = parse_xml("xl/sharedStrings.xml", b)?;
            doc.root_element().children().filter(|n| n.tag_name().name() == "si").map(inline_text).collect()
        }
        None => Vec::new(),
    };
    let mut out = Vec::new();
    for s in book.descendants().filter(|n| n.tag_name().name() == "sheet") {
        let name = s.attribute("name").unwrap_or("Sheet").to_string();
        let Some(path) = rel_id(s).and_then(|id| targets.get(id)) else { continue };
        let Some(bytes) = parts.get(path) else { continue };
        let doc = parse_xml(path, bytes)?;
        let mut rows = Vec::new();
        for row in doc.descendants().filter(|n| n.tag_name().name() == "row") {
            let mut cells: Vec<String> = Vec::new();
            for c in row.children().filter(|n| n.tag_name().name() == "c") {
                let col = c.attribute("r").and_then(ref_column).unwrap_or(cells.len());
                let v = c.children().find(|n| n.tag_name().name() == "v").and_then(|n| n.text()).unwrap_or("");
                let text = match c.attribute("t").unwrap_or("n") {
                    "s" => v.trim().parse::<usize>().ok().and_then(|k| shared.get(k)).cloned().unwrap_or_default(),
                    "inlineStr" => c.children().find(|n| n.tag_name().name() == "is").map(inline_text).unwrap_or_default(),
                    "b" => if v.trim() == "1" { "Yes".into() } else { "No".into() },
                    "n" => match v.trim().parse::<f64>() {
                        Ok(x) if x.is_finite() => format!("{x}"),
                        _ => v.to_string(),
                    },
                    _ => v.to_string(),
                };
                if col >= cells.len() {
                    cells.resize(col + 1, String::new());
                }
                cells[col] = text;
            }
            // Rows are numbered; missing ones are empty.
            let r = row.attribute("r").and_then(|r| r.parse::<usize>().ok()).unwrap_or(rows.len() + 1);
            while rows.len() + 1 < r {
                rows.push(Vec::new());
            }
            rows.push(cells);
        }
        out.push((name, rows));
    }
    if out.is_empty() {
        return Err("the workbook has no worksheets".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn columns_are_lettered_like_excel() {
        assert_eq!(column_letters(0), "A");
        assert_eq!(column_letters(25), "Z");
        assert_eq!(column_letters(26), "AA");
        assert_eq!(column_letters(27), "AB");
        assert_eq!(column_letters(701), "ZZ");
        assert_eq!(column_letters(702), "AAA");
        for k in [0, 25, 26, 51, 52, 701, 702, 16383] {
            assert_eq!(ref_column(&format!("{}7", column_letters(k))), Some(k));
        }
    }

    #[test]
    fn numbers_only_when_they_read_back_the_same() {
        assert_eq!(as_number("1.5"), Some("1.5"));
        assert_eq!(as_number("-2e-5"), Some("-2e-5"));
        assert_eq!(as_number("0"), Some("0"));
        assert_eq!(as_number("0.25"), Some("0.25"));
        for t in ["007", "+3", "inf", "NaN", "1,5", "J1", "", "-"] {
            assert_eq!(as_number(t), None, "{t}");
        }
    }

    #[test]
    fn sheets_write_and_read_back() {
        let h1 = strings(&["Name", "X (m)", "Note"]);
        let r1 = vec![strings(&["J1", "1.5", "a & b <c>"]), strings(&["007", "-0.25", ""]), strings(&["J3", "2e-7", "Σ M²"])];
        let h2 = strings(&["A"]);
        let r2: Vec<Vec<String>> = Vec::new();
        let sheets = [
            Sheet { name: "Joints", headers: &h1, rows: &r1, numeric: &[false, true, false] },
            Sheet { name: "joints", headers: &h2, rows: &r2, numeric: &[] },
            Sheet { name: "A very long name: with [bad] characters?", headers: &h2, rows: &r2, numeric: &[] },
        ];
        let bytes = write(&sheets);
        assert_eq!(bytes, write(&sheets), "the same sheets give the same bytes");
        let back = read(&bytes).unwrap();
        assert_eq!(back.len(), 3);
        assert_eq!(back[0].0, "Joints");
        assert_eq!(back[1].0, "joints (2)");
        assert!(back[2].0.chars().count() <= 31 && !back[2].0.contains(['[', ':', '?']), "{}", back[2].0);
        let rows = &back[0].1;
        assert_eq!(rows[0], h1);
        assert_eq!(rows[1], r1[0]);
        // Text that looks like a number with a leading zero stays text.
        assert_eq!(rows[2], strings(&["007", "-0.25"]));
        // Numbers come back as plain decimals.
        assert_eq!(rows[3], strings(&["J3", "0.0000002", "Σ M²"]));
        assert_eq!(back[1].1, vec![h2.clone()]);
    }

    /// Workbooks from Excel use shared strings, boolean cells, skipped cells
    /// and rows, and prefixed or absolute part names.
    #[test]
    fn reads_shared_strings_and_sparse_cells() {
        let mut z = Zip::new();
        z.add("[Content_Types].xml", b"<Types/>");
        z.add(
            "xl/workbook.xml",
            format!(r#"<x:workbook xmlns:x="{MAIN_NS}" xmlns:r="{REL_NS}"><x:sheets><x:sheet name="Frames" sheetId="1" r:id="rId7"/></x:sheets></x:workbook>"#).as_bytes(),
        );
        z.add(
            "xl/_rels/workbook.xml.rels",
            format!(r#"<Relationships xmlns="{PKG_REL_NS}"><Relationship Id="rId7" Type="x" Target="/xl/worksheets/s.xml"/></Relationships>"#).as_bytes(),
        );
        z.add(
            "xl/sharedStrings.xml",
            format!(r#"<sst xmlns="{MAIN_NS}"><si><t>Name</t></si><si><r><t>Ang</t></r><r><t>le</t></r><rPh><t>x</t></rPh></si></sst>"#).as_bytes(),
        );
        z.add(
            "xl/worksheets/s.xml",
            format!(
                r#"<worksheet xmlns="{MAIN_NS}"><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1" t="s"><v>1</v></c></row><row r="3"><c r="A3" t="str"><v>F1</v></c><c r="B3" t="b"><v>1</v></c><c r="C3"><v>1.5E-3</v></c></row></sheetData></worksheet>"#
            )
            .as_bytes(),
        );
        let back = read(&z.finish()).unwrap();
        assert_eq!(back[0].0, "Frames");
        assert_eq!(back[0].1, vec![strings(&["Name", "", "Angle"]), vec![], strings(&["F1", "Yes", "0.0015"])]);
        assert!(read(b"PK nonsense").is_err());
    }
}
