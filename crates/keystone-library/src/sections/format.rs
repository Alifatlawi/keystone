//! The Keystone section-table format: CSV with a `#` header block.
//!
//! ```text
//! # keystone-section-table: 1
//! # title: Solid bars
//! # source: Keystone (round-number sizes, properties from exact formulas)
//! # edition: 2026-10
//! # licence: Keystone's own table; no third-party data
//! # url:
//! # length_unit: mm
//! # mass_unit: kg/m
//! # notes: free text
//! series,name,shape,d,bf,tf,tw,t,od,s,r,sloped,mass,A,I33,I22,J,S33,S22,Z33,Z22
//! FL,FL 100x10,RECT,100,10,,,,,,,,7.85,1000,833333,8333.33,,16666.7,1666.67,25000,2500
//! ```
//!
//! Header keys (`# key: value`, case-insensitive): `source`, `edition`,
//! `licence` and `length_unit` (`mm`, `cm`, `m`, `in`, `ft`) are required;
//! `title`, `url`, `notes`, `mass_unit` (`kg/m`, the default, or `lb/ft`) and
//! `keystone-section-table` (format version, `1`) are optional. Areas use the
//! length unit squared, section moduli cubed, inertias and J to the fourth.
//!
//! Columns are found by name (any order; extra columns are ignored). `name`
//! and `shape` are required; `series` defaults to the shape code. Dimensions
//! by `shape`:
//!
//! | shape   | Keystone shape | columns                                                   |
//! |---------|----------------|-----------------------------------------------------------|
//! | `I`     | I section      | `d`, `bf`, `tf`, `tw`, `r` root radius (optional)         |
//! | `C`     | channel        | `d`, `bf`, `tf`, `tw`, `r`                                |
//! | `T`     | tee            | `d`, `bf`, `tf`, `tw`, `r`                                |
//! | `L`     | angle          | `d` vertical leg, `bf` horizontal leg, `t` (or `tf` for the horizontal and `tw` for the vertical leg) |
//! | `2L`    | double angle   | `d` back-to-back leg, `bf` outstanding leg, `t` (or `tf`/`tw`), `s` separation (default 0) |
//! | `RHS`   | tube           | `d`, `bf`, `t` (or `tf`/`tw`), `r` outside corner radius (blank = square corners; used in the properties) |
//! | `CHS`   | pipe           | `od` (or `d`), `t`                                        |
//! | `RECT`  | rectangle      | `d`, `bf`                                                 |
//! | `ROUND` | circle         | `od` (or `d`)                                             |
//!
//! Optional: `r` root radius of I, C, T, L and 2L shapes: the fillets are
//! part of the shape and its computed properties (blank = 0, plates only),
//! except with sloped flanges, where the radius is kept for information;
//! `sloped` (`1` for tapered flanges such as S, C, IPN and UPN, whose `tf` is
//! then the mean thickness). Optional tabulated values: `mass` (mass unit), `A`, `I33`, `I22`, `J`,
//! `S33`, `S22`, `Z33`, `Z22` (axis 3 perpendicular to the depth; angles use
//! geometric axes). Blank or dash cells mean "not listed".

use super::csv::{self, Header};
use super::{
    MassUnit, Origin, SectionEntry, SectionTable, ShapeKind, Skipped, TableMeta, Tabulated,
};
use keystone_core::SectionShape;
use keystone_core::units::LengthUnit;

/// Format version written in the header.
pub const FORMAT_VERSION: &str = "1";

/// A blank table to fill in (from a spreadsheet or by hand), with every
/// column explained. Its two example rows are invented and marked as such.
pub const TEMPLATE: &str = "\
# keystone-section-table: 1
# title: My sections
# source: <publisher and document the dimensions come from>
# edition: <version or date of that document>
# licence: <the terms under which you use it, e.g. 'licensed copy, office use'>
# url: <where it can be obtained>
# length_unit: mm
# mass_unit: kg/m
#
# Fill one row per section and save as CSV (UTF-8) in your section library folder.
# Lengths in length_unit (mm, cm, m, in or ft); areas, moduli and inertias in its powers.
# Columns (any order; blank or - = not given):
#   series    product series for filtering (IPE, HEA, W, ...)
#   name      section name, as typed in the Frame sections window
#   shape     I, C (channel), T, L (angle), 2L (double angle), RHS, CHS, RECT, ROUND
#   d         depth (L: vertical leg; 2L: back-to-back leg)
#   bf        flange width (L: horizontal leg; 2L: outstanding leg)
#   tf, tw    flange and web thickness (or t for both)
#   t         wall or leg thickness (RHS, CHS, L, 2L)
#   od        outside diameter (CHS, ROUND)
#   s         gap between the angles of a 2L
#   r         root radius of I, C, T, L, 2L (used in the properties);
#             outside corner radius of RHS (blank = square corners)
#   sloped    1 for tapered flanges (IPN, UPN, S, C): tf is then the mean thickness
#   mass      mass per length (mass_unit)
#   A, I33, I22, J, S33, S22, Z33, Z22   tabulated properties (optional; 33 = major axis)
# The two rows below are invented examples: replace or delete them.
series,name,shape,d,bf,tf,tw,t,od,s,r,sloped,mass,A,I33,I22,J,S33,S22,Z33,Z22
EXAMPLE,EXAMPLE-I 300x150,I,300,150,10.7,7.1,,,,15,,,,,,,,,,
EXAMPLE,EXAMPLE-RHS 200x100x8,RHS,200,100,,,8,,,20,,,,,,,,,,
";

/// Column order used when writing.
pub const COLUMNS: [&str; 21] = [
    "series", "name", "shape", "d", "bf", "tf", "tw", "t", "od", "s", "r", "sloped", "mass", "A",
    "I33", "I22", "J", "S33", "S22", "Z33", "Z22",
];

/// A parsed table and the rows that could not be used.
#[derive(Debug, Clone)]
pub struct Parsed {
    pub table: SectionTable,
    pub skipped: Skipped,
}

pub fn parse_length_unit(s: &str) -> Option<LengthUnit> {
    LengthUnit::ALL
        .into_iter()
        .find(|u| u.label().eq_ignore_ascii_case(s.trim()))
}

/// Parses a table in the Keystone format. `defaults` supplies header values
/// the file does not state (for a plain CSV whose source and units the user
/// enters); the file's own header lines take precedence.
///
/// Fails when a required header value or column is missing; rows that cannot
/// be used are reported in [`Parsed::skipped`] with their line number.
pub fn parse(text: &str, id: &str, defaults: Option<&TableMeta>) -> Result<Parsed, String> {
    let (comments, records) = csv::read(text);
    let mut meta = defaults.cloned().unwrap_or_else(|| TableMeta::new(id, ""));
    meta.id = id.to_string();
    let mut have_unit = defaults.is_some();
    for (line, c) in &comments {
        let Some((k, v)) = c.split_once(':') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase().replace([' ', '-'], "_");
        let v = v.trim().to_string();
        match key.as_str() {
            "keystone_section_table" => {
                if v != FORMAT_VERSION {
                    return Err(format!(
                        "line {line}: unsupported table format version '{v}' (expected {FORMAT_VERSION})"
                    ));
                }
            }
            "title" => meta.title = v,
            "source" => meta.source = v,
            "edition" => meta.edition = v,
            "licence" | "license" => meta.licence = v,
            "url" => meta.url = v,
            "notes" => {
                if !meta.notes.is_empty() {
                    meta.notes.push(' ');
                }
                meta.notes.push_str(&v);
            }
            "length_unit" => {
                meta.length_unit = parse_length_unit(&v)
                    .ok_or_else(|| format!("line {line}: unknown length unit '{v}'"))?;
                have_unit = true;
            }
            "mass_unit" => {
                meta.mass_unit = MassUnit::parse(&v)
                    .ok_or_else(|| format!("line {line}: unknown mass unit '{v}'"))?;
            }
            _ => {}
        }
    }
    for (what, v) in [
        ("source", &meta.source),
        ("edition", &meta.edition),
        ("licence", &meta.licence),
    ] {
        if v.trim().is_empty() {
            return Err(format!(
                "the header does not state the table's {what} (a '# {what}: …' line)"
            ));
        }
    }
    if !have_unit {
        return Err(
            "the header does not state the length unit (a '# length_unit: mm' line)".into(),
        );
    }
    let Some(((_, head), rows)) = records.split_first() else {
        return Err("the table has no header row".into());
    };
    let header = Header::new(head);
    for c in ["name", "shape"] {
        if header.col(c).is_none() {
            return Err(format!("missing required column '{c}'"));
        }
    }
    let mut entries = Vec::new();
    let mut skipped = Vec::new();
    for (line, row) in rows {
        let name = header.cell(row, "name").to_string();
        if name.is_empty() {
            skipped.push((*line, "empty section name".into()));
            continue;
        }
        match parse_row(&header, row, &meta) {
            Ok(mut e) => {
                e.name = name;
                entries.push(e);
            }
            Err(e) => skipped.push((*line, format!("{name}: {e}"))),
        }
    }
    Ok(Parsed {
        table: SectionTable { meta, entries },
        skipped,
    })
}

fn parse_row(h: &Header, row: &[String], meta: &TableMeta) -> Result<SectionEntry, String> {
    let code = h.cell(row, "shape");
    let kind = ShapeKind::from_code(code).ok_or_else(|| format!("unknown shape '{code}'"))?;
    let l = meta.length_unit.to_si();
    let get = |c: &str| -> Result<Option<f64>, String> { Ok(h.num(row, c)?.map(|v| v * l)) };
    let need = |c: &str| -> Result<f64, String> {
        get(c)?.ok_or_else(|| format!("missing value for {c}"))
    };
    // Leg / wall thicknesses: tf and tw, or t for both.
    let pair = || -> Result<(f64, f64), String> {
        let t = get("t")?;
        let tf = get("tf")?.or(t).ok_or("missing value for t (or tf)")?;
        let tw = get("tw")?.or(t).ok_or("missing value for t (or tw)")?;
        Ok((tf, tw))
    };
    let diameter = || -> Result<f64, String> {
        get("od")?
            .or(get("d")?)
            .ok_or_else(|| "missing value for od".to_string())
    };
    let shape = match kind {
        ShapeKind::I | ShapeKind::Channel | ShapeKind::Tee => {
            let (depth, flange_width, flange_thickness, web_thickness) =
                (need("d")?, need("bf")?, need("tf")?, need("tw")?);
            match kind {
                ShapeKind::I => SectionShape::ISection {
                    depth,
                    flange_width,
                    flange_thickness,
                    web_thickness,
                    root_radius: 0.0,
                },
                ShapeKind::Channel => SectionShape::Channel {
                    depth,
                    flange_width,
                    flange_thickness,
                    web_thickness,
                    root_radius: 0.0,
                },
                _ => SectionShape::Tee {
                    depth,
                    flange_width,
                    flange_thickness,
                    web_thickness,
                    root_radius: 0.0,
                },
            }
        }
        ShapeKind::Angle => {
            let (tf, tw) = pair()?;
            SectionShape::Angle {
                depth: need("d")?,
                width: need("bf")?,
                flange_thickness: tf,
                web_thickness: tw,
                root_radius: 0.0,
            }
        }
        ShapeKind::DoubleAngle => {
            let (tf, tw) = pair()?;
            SectionShape::DoubleAngle {
                depth: need("d")?,
                width: need("bf")?,
                flange_thickness: tf,
                web_thickness: tw,
                separation: get("s")?.unwrap_or(0.0),
                root_radius: 0.0,
            }
        }
        ShapeKind::Tube => {
            let (tf, tw) = pair()?;
            SectionShape::Tube {
                depth: need("d")?,
                width: need("bf")?,
                flange_thickness: tf,
                web_thickness: tw,
                // `r` of a hollow section is its outside corner radius.
                corner_radius: get("r")?.unwrap_or(0.0),
            }
        }
        ShapeKind::Pipe => SectionShape::Pipe {
            diameter: diameter()?,
            thickness: need("t")?,
        },
        ShapeKind::Rectangle => SectionShape::Rectangle {
            depth: need("d")?,
            width: need("bf")?,
        },
        ShapeKind::Circle => SectionShape::Circle {
            diameter: diameter()?,
        },
    };
    let sloped_flanges = match h.cell(row, "sloped").to_ascii_lowercase().as_str() {
        "" | "0" | "no" | "false" => false,
        "1" | "yes" | "true" => true,
        other => return Err(format!("column 'sloped': '{other}' is not 1 or 0")),
    };
    // A tube's `r` is part of its shape (corner radius), not a root radius.
    let root_radius = if kind == ShapeKind::Tube { None } else { get("r")? };
    // Rolled shapes with parallel flanges get their root fillets; with
    // sloped flanges the radius is kept for information only (the mean
    // flange thickness already includes material near the web).
    let mut shape = shape;
    if let (Some(r), false) = (root_radius, sloped_flanges) {
        if let Some(slot) = shape.root_radius_mut() {
            *slot = r;
        }
    }
    shape
        .validate()
        .map_err(|e| format!("invalid dimensions ({e})"))?;
    let p = |c: &str, power: i32| -> Result<Option<f64>, String> {
        Ok(h.num(row, c)?.map(|v| v * l.powi(power)))
    };
    let tabulated = Tabulated {
        area: p("A", 2)?,
        i33: p("I33", 4)?,
        i22: p("I22", 4)?,
        torsion: p("J", 4)?,
        s33: p("S33", 3)?,
        s22: p("S22", 3)?,
        z33: p("Z33", 3)?,
        z22: p("Z22", 3)?,
    };
    let series = h.cell(row, "series");
    Ok(SectionEntry {
        name: String::new(),
        series: if series.is_empty() {
            kind.code().to_string()
        } else {
            series.to_string()
        },
        shape,
        sloped_flanges,
        root_radius,
        mass: h.num(row, "mass")?.map(|m| m * meta.mass_unit.to_si()),
        tabulated,
    })
}

/// Formats a value with up to 10 significant digits, without trailing zeros.
fn fmt(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let digits = (9 - v.abs().log10().floor() as i32).clamp(0, 15) as usize;
    let s = format!("{v:.digits$}");
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    };
    if s == "-0" { "0".into() } else { s }
}

/// Writes a table in the Keystone format, in its own units (`meta.length_unit`,
/// `meta.mass_unit`). [`parse`] reads it back to the same entries (to about
/// ten significant digits).
pub fn write(table: &SectionTable) -> String {
    let m = &table.meta;
    let mut out = String::new();
    let line = |out: &mut String, k: &str, v: &str| {
        out.push_str(&format!("# {k}: {}\n", v.replace(['\n', '\r'], " ")));
    };
    line(&mut out, "keystone-section-table", FORMAT_VERSION);
    line(&mut out, "title", &m.title);
    line(&mut out, "source", &m.source);
    line(&mut out, "edition", &m.edition);
    line(&mut out, "licence", &m.licence);
    line(&mut out, "url", &m.url);
    line(&mut out, "length_unit", m.length_unit.label());
    line(&mut out, "mass_unit", m.mass_unit.label());
    if !m.notes.is_empty() {
        line(&mut out, "notes", &m.notes);
    }
    out.push_str(&COLUMNS.join(","));
    out.push('\n');
    let l = m.length_unit.to_si();
    let len = |v: f64| fmt(v / l);
    for e in &table.entries {
        let mut c: [String; 21] = Default::default();
        c[0] = csv::quote(&e.series);
        c[1] = csv::quote(&e.name);
        c[2] = e.kind().code().into();
        match e.shape {
            SectionShape::ISection {
                depth,
                flange_width,
                flange_thickness,
                web_thickness,
                ..
            }
            | SectionShape::Channel {
                depth,
                flange_width,
                flange_thickness,
                web_thickness,
                ..
            }
            | SectionShape::Tee {
                depth,
                flange_width,
                flange_thickness,
                web_thickness,
                ..
            } => {
                [c[3], c[4], c[5], c[6]] = [
                    len(depth),
                    len(flange_width),
                    len(flange_thickness),
                    len(web_thickness),
                ];
            }
            SectionShape::Angle {
                depth,
                width,
                flange_thickness: tf,
                web_thickness: tw,
                ..
            }
            | SectionShape::Tube {
                depth,
                width,
                flange_thickness: tf,
                web_thickness: tw,
                ..
            }
            | SectionShape::DoubleAngle {
                depth,
                width,
                flange_thickness: tf,
                web_thickness: tw,
                ..
            } => {
                [c[3], c[4]] = [len(depth), len(width)];
                if tf == tw {
                    c[7] = len(tf);
                } else {
                    [c[5], c[6]] = [len(tf), len(tw)];
                }
                if let SectionShape::DoubleAngle { separation, .. } = e.shape {
                    c[9] = len(separation);
                }
                if let SectionShape::Tube { corner_radius, .. } = e.shape {
                    if corner_radius > 0.0 {
                        c[10] = len(corner_radius);
                    }
                }
            }
            SectionShape::Pipe {
                diameter,
                thickness,
            } => [c[8], c[7]] = [len(diameter), len(thickness)],
            SectionShape::Rectangle { depth, width } => [c[3], c[4]] = [len(depth), len(width)],
            SectionShape::Circle { diameter } => c[8] = len(diameter),
            SectionShape::AsymmetricI { .. } | SectionShape::DoubleChannel { .. } | SectionShape::General(_) | SectionShape::Designed(_) => {}
        }
        if let Some(r) = e.root_radius {
            c[10] = len(r);
        }
        if e.sloped_flanges {
            c[11] = "1".into();
        }
        if let Some(mass) = e.mass {
            c[12] = fmt(mass / m.mass_unit.to_si());
        }
        let t = &e.tabulated;
        for (i, v, power) in [
            (13, t.area, 2),
            (14, t.i33, 4),
            (15, t.i22, 4),
            (16, t.torsion, 4),
            (17, t.s33, 3),
            (18, t.s22, 3),
            (19, t.z33, 3),
            (20, t.z22, 3),
        ] {
            if let Some(v) = v {
                c[i] = fmt(v / l.powi(power));
            }
        }
        out.push_str(&c.join(","));
        out.push('\n');
    }
    out
}

/// A table read from a file keeps the file as its origin.
pub fn parse_file(path: &std::path::Path) -> Result<Parsed, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let id = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut parsed = parse(&text, &id, None).map_err(|e| format!("{}: {e}", path.display()))?;
    parsed.table.meta.origin = Origin::File(path.to_path_buf());
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_format() {
        assert_eq!(fmt(300.0), "300");
        assert_eq!(fmt(10.7), "10.7");
        assert_eq!(fmt(0.3125), "0.3125");
        assert_eq!(fmt(83560000.0), "83560000");
        assert_eq!(fmt(1.0 / 3.0), "0.3333333333");
        assert_eq!(fmt(-2.5e-7), "-0.00000025");
        assert_eq!((fmt(299.99999999999994)), "300");
    }
}
