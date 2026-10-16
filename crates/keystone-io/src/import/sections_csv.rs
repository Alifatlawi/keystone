//! Import of frame-section property tables from CSV files supplied by the user.
//!
//! No section data ships with Keystone; users export a database they own
//! (for example the AISC Shapes Database, or a European section table) to CSV
//! and load it here.
//!
//! # Generic schema ([`ColumnPreset::Generic`])
//!
//! A header row followed by one section per row. Columns (header names are
//! case-insensitive, column order is free, unused cells are blank):
//!
//! ```text
//! name,shape,d,bf,tf,tw,t,od,r
//! ```
//!
//! | `shape`                    | section         | columns used                    |
//! |----------------------------|-----------------|---------------------------------|
//! | `I`                        | I / wide flange | `d, bf, tf, tw`                 |
//! | `C`                        | channel         | `d, bf, tf, tw`                 |
//! | `T`                        | tee             | `d, bf, tf, tw`                 |
//! | `L`                        | single angle    | `d` (leg 1), `bf` (leg 2), `t`  |
//! | `HSS-rect` / `tube`        | rectangular HSS | `d, bf, t` (or `tf` and `tw`), `r` outside corner radius (optional, blank = square corners) |
//! | `HSS-round` / `pipe`       | round HSS/pipe  | `od, t`                         |
//! | `rect`                     | solid rectangle | `d, bf`                         |
//! | `circle`                   | solid circle    | `od` (or `d`)                   |
//!
//! All lengths are in [`ImportOptions::length_unit`] and are converted to SI.
//! A semicolon delimiter is detected automatically.
//!
//! # AISC-style tables ([`ColumnPreset::AiscShapes`])
//!
//! Columns are found by header name, never by position. The mapping from
//! section type to column names is the single table [`AISC_SPECS`] (plus the
//! column lists above it); edit it to adapt to a differently labelled export.
//! Rectangular HSS use the design wall thickness `tdes` and an outside corner
//! radius of 2·tdes, the radius AISC computes its tabulated properties with.

use keystone_core::units::LengthUnit;
use keystone_core::{FrameSection, MaterialId, SectionShape};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnPreset {
    AiscShapes,
    Generic,
}

#[derive(Debug, Clone)]
pub struct ImportOptions {
    pub preset: ColumnPreset,
    /// Unit of every length column in the file (AISC tables use inches).
    pub length_unit: LengthUnit,
    /// Case-insensitive substring a section name must contain.
    pub name_filter: Option<String>,
    pub material: MaterialId,
}

#[derive(Debug, Clone, Default)]
pub struct ImportReport {
    pub sections: Vec<FrameSection>,
    /// (1-based line number in the file, reason).
    pub skipped: Vec<(usize, String)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    I,
    Channel,
    Tee,
    Angle,
    Tube,
    Pipe,
    Rect,
    Circle,
}

/// Dimension slots a row can provide.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum F {
    D,
    Bf,
    Tf,
    Tw,
    T,
    Od,
    R,
}

type Cols = &'static [(F, &'static [&'static str])];
/// (section kind, [(slot, candidate header names in priority order)]).
type Spec = (Kind, Cols);

const I_COLS: Cols = &[(F::D, &["d"]), (F::Bf, &["bf"]), (F::Tf, &["tf"]), (F::Tw, &["tw"])];
const ANGLE_COLS: Cols = &[(F::D, &["d"]), (F::Bf, &["b"]), (F::T, &["t", "tdes"])];
const HSS_RECT_COLS: Cols = &[(F::D, &["Ht", "H", "d"]), (F::Bf, &["B", "b"]), (F::T, &["tdes", "t"])];
const ROUND_COLS: Cols = &[(F::Od, &["OD"]), (F::T, &["tdes", "t"])];

/// AISC `Type` value (upper case) to section spec. Types not listed here are
/// skipped; HSS and PIPE are resolved in `aisc_spec` (round vs rectangular).
const AISC_SPECS: &[(&str, Spec)] = &[
    ("W", (Kind::I, I_COLS)),
    ("M", (Kind::I, I_COLS)),
    ("S", (Kind::I, I_COLS)),
    ("HP", (Kind::I, I_COLS)),
    ("C", (Kind::Channel, I_COLS)),
    ("MC", (Kind::Channel, I_COLS)),
    ("WT", (Kind::Tee, I_COLS)),
    ("MT", (Kind::Tee, I_COLS)),
    ("ST", (Kind::Tee, I_COLS)),
    ("L", (Kind::Angle, ANGLE_COLS)),
];
/// Header names tried (in order) for the section name in AISC tables.
const AISC_NAME_COLS: &[&str] = &["AISC_Manual_Label", "Label", "Shape", "Name"];
const AISC_TYPE_COLS: &[&str] = &["Type"];

// ---- CSV parsing -----------------------------------------------------------------------------

type Rows = Vec<(usize, Vec<String>)>;

fn end_record(row: &mut Vec<String>, field: &mut String, row_line: usize, rows: &mut Rows) {
    row.push(std::mem::take(field));
    let r = std::mem::take(row);
    if r.iter().any(|f| !f.trim().is_empty()) {
        rows.push((row_line, r));
    }
}

/// Parse CSV text into (start line, fields). Handles BOM, CRLF, quoted fields
/// with doubled quotes and embedded newlines. Blank lines are dropped.
fn parse_csv(text: &str, delim: char) -> Rows {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut line = 1usize;
    let mut row_line = 1usize;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => in_quotes = false,
                '\n' => {
                    line += 1;
                    field.push('\n');
                }
                _ => field.push(c),
            }
        } else if c == '"' && field.trim().is_empty() {
            field.clear();
            in_quotes = true;
        } else if c == delim {
            row.push(std::mem::take(&mut field));
        } else if c == '\r' {
            // Part of CRLF (the '\n' ends the record); a lone CR also ends it.
            if chars.peek() != Some(&'\n') {
                end_record(&mut row, &mut field, row_line, &mut rows);
                line += 1;
                row_line = line;
            }
        } else if c == '\n' {
            end_record(&mut row, &mut field, row_line, &mut rows);
            line += 1;
            row_line = line;
        } else {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        end_record(&mut row, &mut field, row_line, &mut rows);
    }
    rows
}

/// Parse a numeric cell. `None` for blank or dash placeholders.
fn parse_num(s: &str) -> Result<Option<f64>, String> {
    let s = s.trim();
    if s.is_empty() || matches!(s, "-" | "--" | "\u{2013}" | "\u{2014}" | "NA" | "N/A" | "n/a") {
        return Ok(None);
    }
    s.parse::<f64>().map(Some).map_err(|_| format!("'{s}' is not a number"))
}

struct Header {
    raw: Vec<String>,
    names: Vec<String>,
}

impl Header {
    fn new(fields: &[String]) -> Self {
        Self {
            raw: fields.iter().map(|f| f.trim().to_string()).collect(),
            names: fields.iter().map(|f| f.trim().to_ascii_lowercase()).collect(),
        }
    }
    /// Exact (case-sensitive) match preferred, since AISC has both `b` and `B`.
    fn col(&self, name: &str) -> Option<usize> {
        if let Some(i) = self.raw.iter().position(|h| h == name) {
            return Some(i);
        }
        let n = name.to_ascii_lowercase();
        self.names.iter().position(|h| *h == n)
    }
    fn first_col(&self, names: &[&str]) -> Option<usize> {
        names.iter().find_map(|n| self.col(n))
    }
}

fn cell(row: &[String], i: Option<usize>) -> &str {
    i.and_then(|i| row.get(i)).map(|s| s.trim()).unwrap_or("")
}

// ---- Import ----------------------------------------------------------------------------------

/// Import sections from CSV `text`. Fails only if the header row lacks the
/// columns needed to identify rows; per-row problems go to `skipped`.
pub fn import_csv(text: &str, opts: &ImportOptions) -> Result<ImportReport, String> {
    let first_line = text.trim_start_matches('\u{feff}').lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let delim = if first_line.matches(';').count() > first_line.matches(',').count() { ';' } else { ',' };
    let rows = parse_csv(text, delim);
    let Some((_, head)) = rows.first() else {
        return Err("the file is empty".into());
    };
    let header = Header::new(head);
    let (name_col, type_col) = match opts.preset {
        ColumnPreset::Generic => (
            header.col("name").ok_or("missing required column 'name'")?,
            header.col("shape").ok_or("missing required column 'shape'")?,
        ),
        ColumnPreset::AiscShapes => (
            header.first_col(AISC_NAME_COLS).ok_or("missing a name column (expected AISC_Manual_Label)")?,
            header.first_col(AISC_TYPE_COLS).ok_or("missing required column 'Type'")?,
        ),
    };
    let scale = opts.length_unit.to_si();
    let filter = opts.name_filter.as_ref().map(|f| f.trim().to_lowercase()).filter(|f| !f.is_empty());
    let mut report = ImportReport::default();
    for (line, row) in rows.iter().skip(1) {
        let name = cell(row, Some(name_col)).to_string();
        if name.is_empty() {
            report.skipped.push((*line, "empty section name".into()));
            continue;
        }
        if filter.as_ref().is_some_and(|f| !name.to_lowercase().contains(f)) {
            continue;
        }
        let ty = cell(row, Some(type_col));
        match build_row(&header, row, ty, opts.preset, scale) {
            Ok(shape) => match shape.validate() {
                Ok(()) => report.sections.push(FrameSection::new(name, opts.material, shape)),
                Err(e) => report.skipped.push((*line, format!("{name}: invalid section ({e})"))),
            },
            Err(e) => report.skipped.push((*line, format!("{name}: {e}"))),
        }
    }
    Ok(report)
}

fn aisc_spec(header: &Header, row: &[String], ty: &str) -> Result<Spec, String> {
    let up = ty.to_ascii_uppercase();
    match up.as_str() {
        "HSS" => {
            let round = header.col("od").is_some_and(|i| matches!(parse_num(cell(row, Some(i))), Ok(Some(_))));
            Ok(if round { (Kind::Pipe, ROUND_COLS) } else { (Kind::Tube, HSS_RECT_COLS) })
        }
        "PIPE" => Ok((Kind::Pipe, ROUND_COLS)),
        "2L" => Err("double angles (2L) are not supported".into()),
        _ => AISC_SPECS
            .iter()
            .find(|(t, _)| *t == up)
            .map(|(_, s)| *s)
            .ok_or_else(|| format!("unsupported type '{ty}' (the AISC types read are W, M, S, HP, C, MC, WT, MT, ST, L, HSS and PIPE)")),
    }
}

const GENERIC_COLS: Cols = &[
    (F::D, &["d"]),
    (F::Bf, &["bf"]),
    (F::Tf, &["tf"]),
    (F::Tw, &["tw"]),
    (F::T, &["t"]),
    (F::Od, &["od"]),
    (F::R, &["r"]),
];

fn generic_kind(s: &str) -> Result<Kind, String> {
    Ok(match s.to_ascii_lowercase().as_str() {
        "i" => Kind::I,
        "c" => Kind::Channel,
        "t" => Kind::Tee,
        "l" => Kind::Angle,
        "hss-rect" | "tube" => Kind::Tube,
        "hss-round" | "pipe" => Kind::Pipe,
        "rect" => Kind::Rect,
        "circle" => Kind::Circle,
        _ => return Err(format!("unsupported shape '{s}' (use I, C, T, L, tube, pipe, rect or circle)")),
    })
}

fn build_row(header: &Header, row: &[String], ty: &str, preset: ColumnPreset, scale: f64) -> Result<SectionShape, String> {
    let (kind, cols): Spec = match preset {
        ColumnPreset::Generic => (generic_kind(ty)?, GENERIC_COLS),
        ColumnPreset::AiscShapes => aisc_spec(header, row, ty)?,
    };
    // First candidate column for the slot whose cell holds a number, scaled to SI.
    let get = |f: F| -> Result<Option<f64>, String> {
        for (slot, names) in cols {
            if *slot != f {
                continue;
            }
            for n in *names {
                if let Some(i) = header.col(n) {
                    if let Some(v) = parse_num(cell(row, Some(i))).map_err(|e| format!("column '{n}': {e}"))? {
                        return Ok(Some(v * scale));
                    }
                }
            }
        }
        Ok(None)
    };
    let need = |f: F, label: &str| get(f)?.ok_or_else(|| format!("missing value for {label}"));
    Ok(match kind {
        Kind::I | Kind::Channel | Kind::Tee => {
            let (depth, flange_width, flange_thickness, web_thickness) =
                (need(F::D, "d")?, need(F::Bf, "bf")?, need(F::Tf, "tf")?, need(F::Tw, "tw")?);
            match kind {
                Kind::I => SectionShape::ISection { depth, flange_width, flange_thickness, web_thickness, root_radius: 0.0 },
                Kind::Channel => SectionShape::Channel { depth, flange_width, flange_thickness, web_thickness, root_radius: 0.0 },
                _ => SectionShape::Tee { depth, flange_width, flange_thickness, web_thickness, root_radius: 0.0 },
            }
        }
        Kind::Angle => {
            let t = need(F::T, "t")?;
            SectionShape::Angle {
                depth: need(F::D, "d")?,
                width: need(F::Bf, "second leg")?,
                flange_thickness: t,
                web_thickness: t,
                root_radius: 0.0,
            }
        }
        Kind::Tube => {
            let (depth, width) = (need(F::D, "depth")?, need(F::Bf, "width")?);
            let t = get(F::T)?;
            let tf = get(F::Tf)?.or(t).ok_or("missing value for t or tf")?;
            let tw = get(F::Tw)?.or(t).ok_or("missing value for t or tw")?;
            let corner_radius = match preset {
                // AISC tabulates the HSS properties with an outside corner
                // radius of twice the design wall thickness (tdes).
                ColumnPreset::AiscShapes => 2.0 * tf.min(tw),
                ColumnPreset::Generic => get(F::R)?.unwrap_or(0.0),
            };
            SectionShape::Tube { depth, width, flange_thickness: tf, web_thickness: tw, corner_radius }
        }
        Kind::Pipe => SectionShape::Pipe { diameter: need(F::Od, "od")?, thickness: need(F::T, "t")? },
        Kind::Rect => SectionShape::Rectangle { depth: need(F::D, "d")?, width: need(F::Bf, "bf")? },
        Kind::Circle => {
            let d = match get(F::Od)? {
                Some(v) => v,
                None => need(F::D, "od or d")?,
            };
            SectionShape::Circle { diameter: d }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::{Material, Model};

    fn opts(preset: ColumnPreset, unit: LengthUnit, filter: Option<&str>) -> ImportOptions {
        let mut m = Model::new("t");
        let material = m.materials.insert(Material::steel("TEST-MAT", 1.0e8, 2.0e8));
        ImportOptions { preset, length_unit: unit, name_filter: filter.map(String::from), material }
    }

    #[test]
    fn generic_basic_and_roundtrip() {
        let csv = "\u{feff}name,shape,d,bf,tf,tw,t,od\r\n\"TEST-I-300\",I,300,150,10,6,,\r\nTEST-PIPE,pipe,,,,,5,100\r\nTEST-RECT,rect,200,100,,,,\r\nTEST-BAD,I,300,,10,6,,\r\nTEST-X,zzz,1,1,,,,\r\n";
        let r = import_csv(csv, &opts(ColumnPreset::Generic, LengthUnit::Mm, None)).unwrap();
        assert_eq!(r.sections.len(), 3);
        assert_eq!(r.skipped.len(), 2);
        assert_eq!(r.skipped[0].0, 5);
        let i = &r.sections[0];
        assert_eq!(i.name, "TEST-I-300");
        // A = 2*b*tf + (d-2tf)*tw, in m^2
        let expect = (2.0 * 0.150 * 0.010) + (0.300 - 0.020) * 0.006;
        assert!((i.shape.properties().area - expect).abs() < 1e-12);
        for s in &r.sections {
            assert!(s.shape.validate().is_ok());
        }
    }

    #[test]
    fn generic_tube_corner_radius() {
        let csv = "name,shape,d,bf,t,r\nTEST-SQ,tube,200,100,8,\nTEST-RD,tube,200,100,8,16\n";
        let r = import_csv(csv, &opts(ColumnPreset::Generic, LengthUnit::Mm, None)).unwrap();
        let radii: Vec<f64> = r
            .sections
            .iter()
            .map(|s| match s.shape {
                SectionShape::Tube { corner_radius, .. } => corner_radius,
                _ => panic!("expected tube"),
            })
            .collect();
        assert_eq!(radii.len(), 2);
        assert_eq!(radii[0], 0.0);
        assert!((radii[1] - 0.016).abs() < 1e-15);
    }

    #[test]
    fn quoted_fields_and_semicolons() {
        let csv = "name;shape;d;bf\n\"TEST, A\";rect;2;1\n";
        let r = import_csv(csv, &opts(ColumnPreset::Generic, LengthUnit::M, None)).unwrap();
        assert_eq!(r.sections[0].name, "TEST, A");
        let csv = "name,shape,d,bf\n\"TEST \"\"Q\"\"\",rect,2,1\n";
        let r = import_csv(csv, &opts(ColumnPreset::Generic, LengthUnit::M, None)).unwrap();
        assert_eq!(r.sections[0].name, "TEST \"Q\"");
    }

    #[test]
    fn aisc_preset_by_header_name() {
        // Shuffled column order, extra column, dash cell, unsupported types.
        let csv = "Type,tw,Extra,AISC_Manual_Label,tf,bf,d,OD,tdes,Ht,B,b,t\n\
W,0.5,x,TEST-W10,1,8,10,,,,,,\n\
C,0.5,x,TEST-C10,1,3,10,,,,,,\n\
WT,0.5,x,TEST-WT5,1,8,5,,,,,,\n\
L,,x,TEST-L4,,,4,,,,,3,0.5\n\
HSS,,x,TEST-HSS-R,,,,,0.25,6,4,,\n\
HSS,,x,TEST-HSS-O,,,,5,0.25,,,,\n\
2L,,x,TEST-2L,,,4,,,,,3,0.5\n\
W,0.5,x,TEST-W-DASH,-,8,10,,,,,,\n\
XX,1,x,TEST-XX,1,1,1,,,,,,\n";
        let r = import_csv(csv, &opts(ColumnPreset::AiscShapes, LengthUnit::In, None)).unwrap();
        assert_eq!(r.sections.len(), 6, "{:?}", r.skipped);
        assert_eq!(r.skipped.len(), 3);
        match r.sections[0].shape {
            SectionShape::ISection { depth, flange_width, .. } => {
                assert!((depth - 0.254).abs() < 1e-12);
                assert!((flange_width - 8.0 * 0.0254).abs() < 1e-12);
            }
            _ => panic!("expected I"),
        }
        assert!(matches!(r.sections[1].shape, SectionShape::Channel { .. }));
        assert!(matches!(r.sections[2].shape, SectionShape::Tee { .. }));
        assert!(matches!(r.sections[3].shape, SectionShape::Angle { .. }));
        // HSS: design thickness and the AISC corner radius 2·tdes.
        match r.sections[4].shape {
            SectionShape::Tube { flange_thickness, corner_radius, .. } => {
                assert!((flange_thickness - 0.25 * 0.0254).abs() < 1e-12);
                assert!((corner_radius - 0.5 * 0.0254).abs() < 1e-12);
            }
            _ => panic!("expected tube"),
        }
        assert!(matches!(r.sections[5].shape, SectionShape::Pipe { .. }));
        assert!(r.skipped.iter().any(|(_, m)| m.contains("2L")));
        assert!(r.skipped.iter().any(|(_, m)| m.contains("unsupported type 'XX'")));
    }

    #[test]
    fn name_filter_and_missing_columns() {
        let csv = "name,shape,d,bf\nTEST-A1,rect,2,1\nOTHER,rect,2,1\n";
        let r = import_csv(csv, &opts(ColumnPreset::Generic, LengthUnit::M, Some("test-a"))).unwrap();
        assert_eq!(r.sections.len(), 1);
        assert!(r.skipped.is_empty());
        assert!(import_csv("foo,bar\n1,2\n", &opts(ColumnPreset::Generic, LengthUnit::M, None)).is_err());
        assert!(import_csv("Type,d\nW,1\n", &opts(ColumnPreset::AiscShapes, LengthUnit::In, None)).is_err());
    }
}
