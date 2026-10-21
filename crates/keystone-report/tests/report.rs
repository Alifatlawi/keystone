//! Reports of the verification portal frame and of synthetic reports: the
//! PDF parses back (page count, fonts, text), long tables split with their
//! header repeated, the contents point at the right pages, numbers never
//! use exponent notation, and the Word file has the same chapters.

use keystone_core::{ChapterKind, PageSize, ReportSettings};
use keystone_report::doc::{Chapter, Report, Table};
use keystone_report::fonts::{Style, font};
use keystone_report::layout::{Item, PageKind};
use keystone_report::{BuildOptions, build_report, layout, write_docx, write_pdf};
use keystone_session::{DesignKind, Session};
use std::path::Path;

fn portal_session() -> Session {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verification/portal.ksm");
    let mut s = Session::open(path).expect("portal opens");
    s.analyze().expect("portal analyses");
    let _ = s.run_design(DesignKind::Steel);
    s
}

fn opts() -> BuildOptions {
    BuildOptions { printed: "2026-10-21".into() }
}

/// The hex glyph string a text is written as in the PDF, per font.
fn pdf_hex(text: &str) -> [String; 2] {
    [Style::Regular, Style::Bold].map(|s| {
        let f = font(s);
        text.chars().map(|c| format!("{:04X}", f.glyph(c))).collect()
    })
}

/// Every page's content stream, decompressed.
fn page_contents(pdf: &[u8]) -> Vec<String> {
    let doc = lopdf::Document::load_mem(pdf).expect("the PDF parses");
    doc.get_pages().values().map(|&id| String::from_utf8_lossy(&doc.get_page_content(id)).into_owned()).collect()
}

fn pdf_has_text(contents: &[String], text: &str) -> bool {
    let hex = pdf_hex(text);
    contents.iter().any(|c| hex.iter().any(|h| c.contains(h.as_str())))
}

fn all_text(report: &Report) -> Vec<String> {
    let l = layout(report);
    (0..l.pages.len()).flat_map(|p| l.page_text(p).into_iter().map(String::from).collect::<Vec<_>>()).collect()
}

/// True when `s` has a number in exponent notation ("1.5e-3", "2E+05").
fn has_exponent(s: &str) -> bool {
    let b = s.as_bytes();
    (1..b.len().saturating_sub(1)).any(|i| {
        (b[i] == b'e' || b[i] == b'E') && b[i - 1].is_ascii_digit() && (b[i + 1].is_ascii_digit() || ((b[i + 1] == b'-' || b[i + 1] == b'+') && b.get(i + 2).is_some_and(u8::is_ascii_digit)))
    })
}

#[test]
fn portal_report_pdf_parses_back_with_its_pages_and_text() {
    let mut s = portal_session();
    s.set_project_info(keystone_core::ProjectInfo {
        name: "Verification portal".into(),
        number: "K-0042".into(),
        engineer: "A. Engineer".into(),
        checker: "B. Checker".into(),
        revision: "B".into(),
        ..Default::default()
    });
    let settings = s.model.report_settings();
    let report = build_report(&s, &settings, &opts());
    let l = layout(&report);
    let pdf = write_pdf(&report);
    assert!(pdf.starts_with(b"%PDF-1.7"));
    let doc = lopdf::Document::load_mem(&pdf).expect("the PDF parses");
    assert_eq!(doc.get_pages().len(), l.pages.len(), "page count");
    assert!(l.pages.len() >= 6, "{} pages", l.pages.len());
    assert_eq!(l.pages[0].kind, PageKind::Cover);
    assert_eq!(l.pages[1].kind, PageKind::Contents);

    let contents = page_contents(&pdf);
    for text in [
        "Structural analysis report",
        "Verification portal",
        "Contents",
        "Project information",
        "Design basis",
        "Materials",
        "Load combinations",
        "Σ loads = Σ reactions",
        "Support reactions",
        "Steel design",
        "Rev. B",
        &format!("Page 2 of {}", l.pages.len()),
    ] {
        assert!(pdf_has_text(&contents, text), "'{text}' is in the PDF");
    }
    // Two embedded font subsets with ToUnicode maps, and bookmarks.
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/Subtype /CIDFontType2").count(), 2);
    assert_eq!(text.matches("/ToUnicode").count(), 2);
    assert!(text.contains("+DejaVuSansCondensed"));
    assert!(text.contains("/Outlines"));
    assert!(pdf.len() < 600_000, "subset fonts keep the file small: {} bytes", pdf.len());
}

#[test]
fn contents_entries_point_at_their_chapters_and_every_page_is_numbered() {
    let s = portal_session();
    let report = build_report(&s, &s.model.report_settings(), &opts());
    let l = layout(&report);
    let total = l.pages.len();
    for e in &l.outline {
        let text = l.page_text(e.page).join(" ");
        let title = e.title.split_once(' ').unwrap().1;
        assert!(text.contains(title), "'{}' on page {}", e.title, e.page + 1);
    }
    // The contents list each chapter with its page number.
    let contents = l.page_text(1);
    let first = &l.outline[0];
    assert!(contents.contains(&first.title.as_str()));
    assert!(contents.contains(&(first.page + 1).to_string().as_str()));
    for p in 1..total {
        assert!(l.page_text(p).contains(&format!("Page {} of {total}", p + 1).as_str()), "page {}", p + 1);
    }
    assert!(!l.page_text(0).iter().any(|t| t.starts_with("Page ")), "no footer on the cover");
}

#[test]
fn report_numbers_never_use_exponent_notation() {
    let s = portal_session();
    let mut settings = s.model.report_settings();
    for k in [ChapterKind::Reactions, ChapterKind::Displacements, ChapterKind::MemberForces] {
        settings.chapter_mut(k).full_tables = true;
    }
    let report = build_report(&s, &settings, &opts());
    let texts = all_text(&report);
    assert!(texts.len() > 500);
    let bad: Vec<&String> = texts.iter().filter(|t| has_exponent(t)).collect();
    assert!(bad.is_empty(), "exponent notation: {bad:?}");
    assert!(!has_exponent("Section W14X90") && has_exponent("1.5e-3") && has_exponent("2E+05"));
    // Units in the headers of the result tables.
    assert!(texts.iter().any(|t| t.contains("(kN)")), "force unit in a header");
}

#[test]
fn switched_off_chapters_and_case_filters_are_respected() {
    let s = portal_session();
    let mut settings = s.model.report_settings();
    settings.chapter_mut(ChapterKind::Cover).include = false;
    settings.chapter_mut(ChapterKind::Materials).include = false;
    let first_combo = s.model.combos.first_id().map(keystone_core::ResultSource::Combo).unwrap();
    settings.chapter_mut(ChapterKind::Reactions).sources = Some(vec![first_combo]);
    settings.page = PageSize::Letter;
    settings.landscape = true;
    let report = build_report(&s, &settings, &opts());
    assert!(report.cover.is_none());
    assert!(!report.chapters.iter().any(|c| c.title == "Materials"));
    let l = layout(&report);
    assert_eq!((l.width, l.height), (792.0, 612.0));
    let reactions = report.chapters.iter().find(|c| c.title == "Support reactions").unwrap();
    let combo_name = s.model.source_name(first_combo).to_string();
    let balance = reactions
        .blocks
        .iter()
        .find_map(|b| match b {
            keystone_report::doc::Block::Table(t) if t.caption.as_deref() == Some("Sum of applied loads and sum of reactions") => Some(t),
            _ => None,
        })
        .unwrap();
    assert_eq!(balance.rows.len(), 1);
    assert_eq!(balance.rows[0][0], combo_name);
    let pdf = write_pdf(&report);
    assert!(String::from_utf8_lossy(&pdf).contains("/MediaBox [0 0 792 612]"));
}

#[test]
fn long_tables_split_across_pages_with_the_header_repeated() {
    let mut t = Table::new("Joint list", vec!["Joint".into(), "X (m)".into(), "Z (m)".into()]);
    for k in 0..400 {
        t.row(vec![format!("J{k}"), format!("{:.3}", k as f64 * 0.5), "0.000".into()]);
    }
    let mut ch = Chapter::new("Geometry");
    ch.paragraph("All joints.").table(t);
    let report = Report { title: "Test".into(), header_left: "Project".into(), contents: true, chapters: vec![ch], ..Default::default() };
    let l = layout(&report);
    let body: Vec<usize> = (0..l.pages.len()).filter(|&p| l.pages[p].kind == PageKind::Body).collect();
    assert!(body.len() >= 5, "{} body pages", body.len());
    let mut seen = Vec::new();
    for (i, &p) in body.iter().enumerate() {
        let text = l.page_text(p);
        assert!(text.contains(&"Joint"), "header on page {}", p + 1);
        if i > 0 {
            assert!(text.contains(&"Joint list (continued)"), "continued caption on page {}", p + 1);
        }
        seen.extend(text.iter().filter(|t| t.starts_with('J') && t[1..].chars().all(|c| c.is_ascii_digit())).map(|t| t.to_string()));
        // Nothing is drawn below the bottom margin except the footer.
        for item in &l.pages[p].items {
            if let Item::Text { y, text, .. } = item {
                if !text.starts_with("Page ") && text != &report.footer_left {
                    assert!(*y <= report.page.height - report.page.margin_bottom + 1e-6, "'{text}' at {y}");
                }
            }
        }
    }
    let expected: Vec<String> = (0..400).map(|k| format!("J{k}")).collect();
    assert_eq!(seen, expected, "every row once, in order");
    let pdf = write_pdf(&report);
    let doc = lopdf::Document::load_mem(&pdf).unwrap();
    assert_eq!(doc.get_pages().len(), l.pages.len());
}

#[test]
fn reports_without_results_say_what_is_missing() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verification/portal.ksm");
    let s = Session::open(path).unwrap();
    let report = build_report(&s, &ReportSettings::defaults(true), &opts());
    let reactions = report.chapters.iter().find(|c| c.title == "Support reactions").unwrap();
    assert!(matches!(&reactions.blocks[0], keystone_report::doc::Block::Note(n) if n.contains("No analysis results")));
    // Still a valid PDF.
    let pdf = write_pdf(&report);
    lopdf::Document::load_mem(&pdf).unwrap();
}

#[test]
fn word_output_has_the_chapters() {
    let s = portal_session();
    let report = build_report(&s, &s.model.report_settings(), &opts());
    let docx = write_docx(&report);
    assert_eq!(&docx[..4], b"PK\x03\x04");
    // The document part is stored deflated: find its text by inflating every entry.
    let mut found = false;
    let mut i = 0;
    while i + 30 < docx.len() && docx[i..i + 4] == *b"PK\x03\x04" {
        let u16_at = |k: usize| u16::from_le_bytes([docx[k], docx[k + 1]]) as usize;
        let size = u32::from_le_bytes([docx[i + 18], docx[i + 19], docx[i + 20], docx[i + 21]]) as usize;
        let (name_len, extra) = (u16_at(i + 26), u16_at(i + 28));
        let name = String::from_utf8_lossy(&docx[i + 30..i + 30 + name_len]).into_owned();
        let start = i + 30 + name_len + extra;
        if name == "word/document.xml" {
            let body = &docx[start..start + size];
            let xml = if u16_at(i + 8) == 8 { miniz_inflate(body) } else { body.to_vec() };
            let xml = String::from_utf8(xml).unwrap();
            for ch in &report.chapters {
                assert!(xml.contains(&ch.title.replace('&', "&amp;")), "{}", ch.title);
            }
            found = true;
        }
        i = start + size;
    }
    assert!(found);
}

fn miniz_inflate(data: &[u8]) -> Vec<u8> {
    miniz_oxide::inflate::decompress_to_vec(data).unwrap()
}
