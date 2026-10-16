//! Conversion of an AISC Shapes Database CSV export into a Keystone table.
//!
//! Keystone does not ship the AISC Shapes Database (its terms of use do not
//! clearly allow redistribution; see `data/SOURCES.md`). A user who has
//! downloaded it saves the "Database v16.0" sheet as CSV and converts it here;
//! the result is stored in their own section library folder.
//!
//! The sheet lists U.S. customary values first and repeats every column
//! name for the metric values; the converter reads the first (U.S.) group,
//! whose units are consistent powers of the inch (in, in², in³, in⁴, lb/ft).
//! Columns are found by name, never by position.
//!
//! | `Type`              | Keystone shape | dimensions used                                       |
//! |---------------------|----------------|-------------------------------------------------------|
//! | W, M, S, HP         | I section      | `d`, `bf`, `tf`, `tw` (sloped flanges: mean thickness) |
//! | C, MC               | channel        | `d`, `bf`, `tf`, `tw`                                 |
//! | WT, MT, ST          | tee            | `d`, `bf`, `tf`, `tw`                                 |
//! | L                   | angle          | long leg `b` vertical, short leg `d` horizontal, `t`  |
//! | 2L                  | double angle   | back-to-back leg `d`, outstanding leg `b`, `t`, spacing from the label |
//! | HSS (rectangular)   | tube           | `Ht`, `B`, design wall `tdes`                         |
//! | HSS (round), PIPE   | pipe           | `OD`, design wall `tdes`                              |
//!
//! Tabulated values kept: `W` (mass), `A`, `Ix`→I33, `Iy`→I22, `J`, `Sx`,
//! `Sy`, `Zx`, `Zy`. The root radius of W, HP and WT shapes is
//! `kdes − tf` (AISC lists k distances, not r).
//! S, C, MC and ST shapes, and M and MT shapes flagged `T_F` = T, have sloped
//! flanges ([`SectionEntry::sloped_flanges`]): their `tf` is the mean thickness.

use super::csv::{self, Header};
use super::{MassUnit, SectionEntry, SectionTable, ShapeKind, Skipped, TableMeta, Tabulated};
use keystone_core::SectionShape;
use keystone_core::units::LengthUnit;

/// Header columns that identify an AISC Shapes Database export.
pub fn looks_like_aisc(text: &str) -> bool {
    let (_, records) = csv::read(text);
    records.first().is_some_and(|(_, h)| {
        let h = Header::new(h);
        h.col("AISC_Manual_Label").is_some() && h.col("Type").is_some()
    })
}

/// Parses a fraction such as `3/8`, `1-1/2` or `0.75`.
fn fraction(s: &str) -> Option<f64> {
    let s = s.trim();
    let (whole, frac) = match s.split_once('-') {
        Some((w, f)) => (w.parse::<f64>().ok()?, f),
        None if s.contains('/') => (0.0, s),
        None => return s.parse().ok(),
    };
    let (n, d) = frac.split_once('/')?;
    let (n, d) = (n.parse::<f64>().ok()?, d.parse::<f64>().ok()?);
    (d != 0.0).then(|| whole + n / d)
}

/// Back-to-back spacing (in) of a double-angle label such as
/// `2L8X6X1/2X3/8LLBB` (3/8 in) or `2L4X4X1/2` (none: 0).
fn double_angle_spacing(label: &str) -> f64 {
    let up = label.to_ascii_uppercase();
    let body = up.trim_end_matches("LLBB").trim_end_matches("SLBB");
    let parts: Vec<&str> = body.trim_start_matches("2L").split('X').collect();
    if parts.len() >= 4 {
        fraction(parts[3]).unwrap_or(0.0)
    } else {
        0.0
    }
}

/// Converts the U.S. customary columns of an AISC Shapes Database CSV export.
/// `meta` supplies the header (title, source, edition, licence); its units are
/// set to inches and lb/ft. Rows of unsupported types are skipped with a reason.
pub fn convert(text: &str, mut meta: TableMeta) -> Result<(SectionTable, Skipped), String> {
    let (_, records) = csv::read(text);
    let Some(((_, head), rows)) = records.split_first() else {
        return Err("the file is empty".into());
    };
    let h = Header::new(head);
    for c in ["Type", "AISC_Manual_Label"] {
        if h.col(c).is_none() {
            return Err(format!(
                "missing column '{c}' (expected an AISC Shapes Database export)"
            ));
        }
    }
    meta.length_unit = LengthUnit::In;
    meta.mass_unit = MassUnit::LbPerFt;
    let l = LengthUnit::In.to_si();
    let mut entries = Vec::new();
    let mut skipped = Vec::new();
    for (line, row) in rows {
        let name = h.cell(row, "AISC_Manual_Label").to_string();
        let ty = h.cell(row, "Type").to_ascii_uppercase();
        if name.is_empty() {
            if !ty.is_empty() {
                skipped.push((*line, "empty section name".into()));
            }
            continue;
        }
        match row_entry(&h, row, &ty, &name, l) {
            Ok(e) => entries.push(e),
            Err(e) => skipped.push((*line, format!("{name}: {e}"))),
        }
    }
    Ok((SectionTable { meta, entries }, skipped))
}

fn row_entry(
    h: &Header,
    row: &[String],
    ty: &str,
    name: &str,
    l: f64,
) -> Result<SectionEntry, String> {
    let get = |c: &str| -> Result<Option<f64>, String> { Ok(h.num(row, c)?.map(|v| v * l)) };
    let need = |c: &str| -> Result<f64, String> {
        get(c)?.ok_or_else(|| format!("missing value for {c}"))
    };
    let ipe = || -> Result<(f64, f64, f64, f64), String> {
        Ok((need("d")?, need("bf")?, need("tf")?, need("tw")?))
    };
    let (mut shape, series) = match ty {
        "W" | "M" | "S" | "HP" => {
            let (d, b, tf, tw) = ipe()?;
            (
                SectionShape::ISection {
                    depth: d,
                    flange_width: b,
                    flange_thickness: tf,
                    web_thickness: tw,
                    root_radius: 0.0,
                },
                ty.to_string(),
            )
        }
        "C" | "MC" => {
            let (d, b, tf, tw) = ipe()?;
            (
                SectionShape::Channel {
                    depth: d,
                    flange_width: b,
                    flange_thickness: tf,
                    web_thickness: tw,
                    root_radius: 0.0,
                },
                ty.to_string(),
            )
        }
        "WT" | "MT" | "ST" => {
            let (d, b, tf, tw) = ipe()?;
            (
                SectionShape::Tee {
                    depth: d,
                    flange_width: b,
                    flange_thickness: tf,
                    web_thickness: tw,
                    root_radius: 0.0,
                },
                ty.to_string(),
            )
        }
        "L" => {
            // d is the short leg, b the long leg; Ix is about the axis
            // parallel to the short leg, so the long leg runs along local 2.
            let t = need("t")?;
            (
                SectionShape::Angle {
                    depth: need("b")?,
                    width: need("d")?,
                    flange_thickness: t,
                    web_thickness: t,
                    root_radius: 0.0,
                },
                "L".into(),
            )
        }
        "2L" => {
            let t = need("t")?;
            // d is the back-to-back (vertical) leg in every configuration
            // (the long legs for LLBB, the short legs for SLBB), b the outstanding leg.
            let spacing = double_angle_spacing(name);
            let s = SectionShape::DoubleAngle {
                depth: need("d")?,
                width: need("b")?,
                flange_thickness: t,
                web_thickness: t,
                separation: spacing * l,
                root_radius: 0.0,
            };
            (s, "2L".into())
        }
        "HSS" => {
            let t = need("tdes")?;
            match get("OD")? {
                Some(od) => (
                    SectionShape::Pipe {
                        diameter: od,
                        thickness: t,
                    },
                    "HSS round".into(),
                ),
                // AISC computes the tabulated properties of rectangular HSS
                // with the design wall thickness and an outside corner radius
                // of 2·tdes (Steel Tube Institute, HSS FAQ; reproduces A, I,
                // S, Z and J of all 525 v16.0 shapes within 1 %).
                None => (
                    SectionShape::Tube {
                        depth: need("Ht")?,
                        width: need("B")?,
                        flange_thickness: t,
                        web_thickness: t,
                        corner_radius: 2.0 * t,
                    },
                    "HSS".into(),
                ),
            }
        }
        "PIPE" => (
            SectionShape::Pipe {
                diameter: need("OD")?,
                thickness: need("tdes")?,
            },
            "Pipe".into(),
        ),
        _ => return Err(format!("unsupported type '{ty}'")),
    };
    shape
        .validate()
        .map_err(|e| format!("invalid dimensions ({e})"))?;
    // Root radius r = kdes − tf of W, HP and WT shapes: kdes is the design
    // distance from the outer face of the flange to the toe of the fillet.
    // Measured on v16.0 it brings A, I, S and Z of W shapes within 1.5 % and
    // J within 1.2 % (`data/sections/README.md`). M, MT and the
    // sloped-flange S, ST, C and MC shapes keep plates only (their kdes does
    // not give a radius that improves the properties), and so do angles:
    // with r = kdes − t their A, I and Z get worse, the toe radii (not
    // modelled) taking away about as much as the root fillet adds.
    let plate = match ty {
        "W" | "HP" | "WT" => get("tf")?,
        _ => None,
    };
    let mut root_radius = None;
    if let (Some(k), Some(t)) = (get("kdes")?, plate) {
        let mut rounded = shape.clone();
        if let Some(slot) = rounded.root_radius_mut() {
            *slot = k - t;
        }
        if k > t && rounded.validate().is_ok() {
            shape = rounded;
            root_radius = Some(k - t);
        }
    }
    let p = |c: &str, power: i32| -> Result<Option<f64>, String> {
        Ok(h.num(row, c)?.map(|v| v * l.powi(power)))
    };
    let tabulated = Tabulated {
        area: p("A", 2)?,
        i33: p("Ix", 4)?,
        i22: p("Iy", 4)?,
        torsion: p("J", 4)?,
        s33: p("Sx", 3)?,
        s22: p("Sy", 3)?,
        z33: p("Zx", 3)?,
        z22: p("Zy", 3)?,
    };
    debug_assert!(ShapeKind::of(&shape).is_some());
    let flagged = h.cell(row, "T_F").eq_ignore_ascii_case("T");
    let sloped_flanges =
        matches!(ty, "S" | "C" | "MC" | "ST") || (matches!(ty, "M" | "MT") && flagged);
    Ok(SectionEntry {
        name: name.to_string(),
        series,
        shape,
        sloped_flanges,
        root_radius,
        mass: h.num(row, "W")?.map(|w| w * MassUnit::LbPerFt.to_si()),
        tabulated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractions_and_labels() {
        assert_eq!(fraction("3/8"), Some(0.375));
        assert_eq!(fraction("1-1/2"), Some(1.5));
        assert_eq!(fraction("0.75"), Some(0.75));
        assert_eq!(fraction("x"), None);
        assert_eq!(double_angle_spacing("2L8X6X1/2X3/8LLBB"), 0.375);
        assert_eq!(double_angle_spacing("2L8X6X1/2SLBB"), 0.0);
        assert_eq!(double_angle_spacing("2L12X12X1-3/8X1-1/2"), 1.5);
        assert_eq!(double_angle_spacing("2L4X4X1/2"), 0.0);
    }
}
