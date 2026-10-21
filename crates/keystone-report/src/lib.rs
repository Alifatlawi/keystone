//! Keystone reports: a structural calculation report built from a session
//! (model, analysis results, design runs), laid out on pages and written as
//! PDF or Word (.docx).
//!
//! * [`doc`]: the report model (chapters, sub-chapters, paragraphs, label /
//!   value blocks, tables, drawings, pictures, page setup), independent of
//!   the output format.
//! * [`build`]: the report of a session with the model's report settings
//!   ([`keystone_core::ReportSettings`]): cover, contents, project
//!   information, design basis, model data, loads, results with extremes
//!   and the Σ loads = Σ reactions check, design summaries. Result tables
//!   come from [`keystone_io::tables`] in the on-screen number style, so the
//!   report prints the numbers the app shows.
//! * [`layout`]: pages of positioned text, lines and pictures (page breaks,
//!   tables split with repeated headers, contents with page numbers, page
//!   header and footer). The desktop app paints these pages as its preview.
//! * [`write_pdf`] and [`write_docx`]: the files.
//!
//! The crate has no UI dependency; the desktop app (File › Report…) and the
//! command line (`keystone report`) use the same builder.

pub mod build;
pub mod doc;
mod docx;
pub mod fonts;
pub mod layout;
mod pdf;

pub use build::{BuildOptions, build_report};
pub use doc::Report;
pub use docx::write_docx;
pub use layout::{Layout, layout};
pub use pdf::{pdf_from_layout, write_pdf};

/// An 8-bit RGB picture (`width × height × 3` bytes, rows top down) as a PNG
/// file (the encoder of the Word export; used by File › Export picture…).
pub fn png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    docx::png_encode(width, height, rgb)
}

/// Today's date as YYYY-MM-DD (UTC), for the printed date of a report.
pub fn today() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The calendar date of a day number counted from 1970-01-01 (proleptic
/// Gregorian calendar; H. Hinnant's days-to-civil algorithm).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
        assert_eq!(civil_from_days(20_747), (2026, 10, 21));
        assert_eq!(today().len(), 10);
    }
}
