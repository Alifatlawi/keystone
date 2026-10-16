//! Section names typed by the user: parametric shapes whose geometry the
//! name defines completely (no table needed), and the producer series that
//! need a table.
//!
//! | Family (typed)                  | Shape                         | Numbers           |
//! |---------------------------------|-------------------------------|-------------------|
//! | `RHS 200x100x8`                 | rectangular hollow section    | h × b × t         |
//! | `SHS 100x6`                     | square hollow section         | b × t             |
//! | `CHS 168.3x8`                   | circular hollow section       | D × t             |
//! | `Rect 300x600`, `R 300x600`     | solid rectangle               | b × h (width first, as for concrete beams) |
//! | `Flat 100x10`, `FL`, `PL`       | flat bar or plate             | width (along local 2) × thickness |
//! | `SQ 50`, `Square 50`            | square bar                    | a                 |
//! | `Circle 500`, `Round 500`, `RD` | solid circle                  | D                 |
//! | `L 100x10`, `L 120x80x10`       | angle (no root radius: the name does not give it) | legs × t |
//!
//! Numbers are separated by `x`, `X`, `×`, `*` or `/` and may be fractions
//! (`3/8`, `1-1/2`) when the unit is the inch; they are in the given unit
//! (mm for metric models, in for U.S. ones), or in the unit written after
//! them (`mm`, `cm`, `in`).
//!
//! Hollow sections get the nominal outside corner radius of EN 10219-2
//! cold-formed tubes in metric units (2·t for t ≤ 6 mm, 2.5·t up to 10 mm,
//! 3·t above; hot-finished EN 10210 tubes have about 1.5·t: edit it), and
//! 2·t in inches (the AISC convention for HSS). The names are only
//! geometry: nothing is taken from a producer's table.

use keystone_core::SectionShape;
use keystone_core::units::LengthUnit;

/// A shape built from a typed name.
#[derive(Debug, Clone, PartialEq)]
pub struct Parametric {
    /// Canonical name, e.g. `RHS 200x100x8`.
    pub name: String,
    pub shape: SectionShape,
    /// What was assumed beyond the name (corner radius, orientation), for the user.
    pub note: String,
}

/// Families of producer sections whose dimensions only a table gives
/// (prefix, description). Used to explain what is missing when no
/// installed table has the typed name.
pub const PRODUCER_SERIES: &[(&str, &str)] = &[
    ("IPE", "European I beam (EN 10365)"),
    ("IPN", "European I beam, tapered flanges"),
    ("HEA", "European wide-flange H (EN 10365)"),
    ("HEB", "European wide-flange H (EN 10365)"),
    ("HEM", "European wide-flange H (EN 10365)"),
    ("HE", "European wide-flange H (EN 10365)"),
    ("HD", "wide-flange column (producer series)"),
    ("HL", "wide-flange beam (producer series)"),
    ("UPN", "European channel (EN 10365)"),
    ("UPE", "European parallel-flange channel (EN 10365)"),
    ("UKB", "British universal beam"),
    ("UKC", "British universal column"),
    ("UB", "British universal beam"),
    ("UC", "British universal column"),
    ("PFC", "parallel-flange channel"),
    ("HSS", "AISC hollow structural section"),
    ("PIPE", "AISC pipe"),
    ("HP", "AISC bearing pile"),
    ("MC", "AISC miscellaneous channel"),
    ("WT", "AISC tee cut from a W shape"),
    ("MT", "AISC tee cut from an M shape"),
    ("ST", "AISC tee cut from an S shape"),
    ("2L", "AISC double angle"),
    ("W", "AISC wide-flange shape"),
    ("M", "AISC M shape"),
    ("S", "AISC S shape"),
    ("C", "AISC channel"),
];

/// Splits "RHS 200x100x8" into ("RHS", ["200", "100", "8"]) and an explicit
/// unit if one follows the numbers.
fn split(text: &str) -> Option<(String, Vec<String>, Option<LengthUnit>)> {
    let t = text.trim();
    let family: String = t.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    if family.is_empty() {
        return None;
    }
    let mut rest = t[family.len()..].trim().to_ascii_lowercase();
    let mut unit = None;
    for (suffix, u) in [("mm", LengthUnit::Mm), ("cm", LengthUnit::Cm), ("in", LengthUnit::In)] {
        if let Some(r) = rest.strip_suffix(suffix) {
            rest = r.trim().to_string();
            unit = Some(u);
            break;
        }
    }
    let rest = rest.replace(['×', '*'], "x");
    let numbers: Vec<String> = rest
        .split(|c: char| c == 'x' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    Some((family.to_ascii_uppercase(), numbers, unit))
}

/// A positive number: decimal, or (inches) a fraction such as `3/8` or `1-1/2`.
fn number(s: &str) -> Option<f64> {
    let s = s.trim();
    let v = if let Some((w, f)) = s.split_once('-') {
        w.parse::<f64>().ok()? + fraction(f)?
    } else if s.contains('/') {
        fraction(s)?
    } else {
        s.parse::<f64>().ok()?
    };
    (v > 0.0 && v.is_finite()).then_some(v)
}

fn fraction(s: &str) -> Option<f64> {
    let (n, d) = s.split_once('/')?;
    let (n, d) = (n.parse::<f64>().ok()?, d.parse::<f64>().ok()?);
    (d > 0.0).then(|| n / d)
}

/// Nominal outside corner radius of a hollow section with wall `t` (in
/// `unit`): EN 10219-2 cold-formed values in metric units, 2·t in inches.
pub fn hollow_corner_radius(t: f64, unit: LengthUnit) -> (f64, &'static str) {
    match unit {
        LengthUnit::In | LengthUnit::Ft => (2.0 * t, "outside corner radius 2·t (AISC HSS convention)"),
        _ => {
            let t_mm = t * unit.to_si() * 1000.0;
            if t_mm <= 6.0 {
                (2.0 * t, "outside corner radius 2·t (EN 10219 cold-formed; hot-finished EN 10210: about 1.5·t)")
            } else if t_mm <= 10.0 {
                (2.5 * t, "outside corner radius 2.5·t (EN 10219 cold-formed; hot-finished EN 10210: about 1.5·t)")
            } else {
                (3.0 * t, "outside corner radius 3·t (EN 10219 cold-formed; hot-finished EN 10210: about 1.5·t)")
            }
        }
    }
}

/// Formats a number for a canonical name (no trailing zeros).
fn n(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}

/// The parametric shape a name describes, with dimensions in `unit` unless
/// the name states its own unit; `None` when the name is not one of the
/// families above or its dimensions are not a valid shape.
pub fn parse_parametric(text: &str, unit: LengthUnit) -> Option<Parametric> {
    let (family, nums, explicit) = split(text)?;
    let unit = explicit.unwrap_or(unit);
    let v: Vec<f64> = nums.iter().map(|s| number(s)).collect::<Option<_>>()?;
    let si = unit.to_si();
    let m = |x: f64| x * si;
    let (name, shape, note) = match (family.as_str(), v.as_slice()) {
        ("RHS", &[h, b, t]) => {
            let (ro, note) = hollow_corner_radius(t, unit);
            let shape = SectionShape::Tube {
                depth: m(h),
                width: m(b),
                flange_thickness: m(t),
                web_thickness: m(t),
                corner_radius: m(ro),
            };
            (format!("RHS {}x{}x{}", n(h), n(b), n(t)), shape, format!("h × b × t; {note}"))
        }
        ("SHS", &[b, t]) | ("SHS", &[b, _, t]) => {
            if v.len() == 3 && v[0] != v[1] {
                return None;
            }
            let (ro, note) = hollow_corner_radius(t, unit);
            let shape = SectionShape::Tube {
                depth: m(b),
                width: m(b),
                flange_thickness: m(t),
                web_thickness: m(t),
                corner_radius: m(ro),
            };
            (format!("SHS {}x{}", n(b), n(t)), shape, format!("b × t; {note}"))
        }
        ("CHS", &[d, t]) => (
            format!("CHS {}x{}", n(d), n(t)),
            SectionShape::Pipe { diameter: m(d), thickness: m(t) },
            "outside diameter × wall".to_string(),
        ),
        ("RECT" | "RECTANGLE" | "R", &[b, h]) => (
            format!("Rect {}x{}", n(b), n(h)),
            SectionShape::Rectangle { depth: m(h), width: m(b) },
            "width × depth (b × h)".to_string(),
        ),
        ("FLAT" | "FL" | "PL" | "PLATE", &[w, t]) => (
            format!("FL {}x{}", n(w), n(t)),
            SectionShape::Rectangle { depth: m(w), width: m(t) },
            "width × thickness, the width along local 2".to_string(),
        ),
        ("SQ" | "SQUARE", &[a]) => (
            format!("SQ {}", n(a)),
            SectionShape::Rectangle { depth: m(a), width: m(a) },
            "square bar".to_string(),
        ),
        ("CIRCLE" | "ROUND" | "RD", &[d]) => (
            format!("RD {}", n(d)),
            SectionShape::Circle { diameter: m(d) },
            "solid circle, diameter".to_string(),
        ),
        ("L", &[a, t]) | ("L", &[a, _, t]) => {
            let (a, b) = if v.len() == 3 { (a.max(v[1]), a.min(v[1])) } else { (a, a) };
            let shape = SectionShape::Angle {
                depth: m(a),
                width: m(b),
                flange_thickness: m(t),
                web_thickness: m(t),
                root_radius: 0.0,
            };
            let name = if v.len() == 3 { format!("L {}x{}x{}", n(a), n(b), n(t)) } else { format!("L {}x{}", n(a), n(t)) };
            (name, shape, "legs × thickness, long leg along local 2; no root radius (not in the name: enter it from your table)".to_string())
        }
        _ => return None,
    };
    shape.validate().ok()?;
    let unit_note = if explicit.is_some() || unit == LengthUnit::Mm { String::new() } else { format!(" (dimensions in {})", unit.label()) };
    Some(Parametric { name, shape, note: format!("{note}{unit_note}") })
}

/// The producer series a typed name belongs to (longest matching prefix
/// followed by a digit or a space), e.g. "IPE 240" → IPE.
pub fn producer_series(text: &str) -> Option<(&'static str, &'static str)> {
    let up = text.trim().to_ascii_uppercase();
    PRODUCER_SERIES
        .iter()
        .filter(|(p, _)| {
            up.strip_prefix(p).is_some_and(|rest| rest.is_empty() || rest.starts_with(|c: char| c.is_ascii_digit() || c == ' '))
        })
        .max_by_key(|(p, _)| p.len())
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_fractions() {
        assert_eq!(number("168.3"), Some(168.3));
        assert_eq!(number("3/8"), Some(0.375));
        assert_eq!(number("1-1/2"), Some(1.5));
        assert_eq!(number("0"), None);
        assert_eq!(number("abc"), None);
    }

    #[test]
    fn corner_radius_rule() {
        assert_eq!(hollow_corner_radius(6.0, LengthUnit::Mm).0, 12.0);
        assert_eq!(hollow_corner_radius(8.0, LengthUnit::Mm).0, 20.0);
        assert_eq!(hollow_corner_radius(12.5, LengthUnit::Mm).0, 37.5);
        assert_eq!(hollow_corner_radius(0.375, LengthUnit::In).0, 0.75);
    }
}
