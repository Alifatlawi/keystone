//! Text <-> value conversion for table cells: numbers in display units (with an
//! optional explicit unit such as "300 mm"), yes/no flags, choices from a list,
//! and tab-separated text as exchanged with spreadsheets.

use keystone_core::units::{ForceUnit, LengthUnit, RotationUnit, TemperatureUnit};
use keystone_core::{Quantity, UnitSystem};

/// A number with six significant digits, never in exponent notation (the
/// input tables' cells).
pub fn fmt_num(v: f64) -> String {
    keystone_core::units::fmt_sig(v, 6)
}

/// Formats an SI value in display units.
pub fn fmt_quantity(si: f64, q: Quantity, units: &UnitSystem) -> String {
    fmt_num(units.to_display(q, si))
}

/// Lower-cases a unit label and drops the characters people write in many
/// ways ("kN-m", "kN*m", "kN m", "kN·m"; "m²", "m^2", "m2").
fn normalize_unit(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '²' => out.push('2'),
            '³' => out.push('3'),
            '⁴' => out.push('4'),
            '⁶' => out.push('6'),
            '°' => out.push_str("deg"),
            ' ' | '-' | '*' | '·' | '^' | '.' => {}
            c => out.extend(c.to_lowercase()),
        }
    }
    out
}

/// The display unit system in which `q` has the label `suffix`, preferring the
/// current one.
fn unit_system_for(q: Quantity, suffix: &str, current: &UnitSystem) -> Option<UnitSystem> {
    let want = normalize_unit(suffix);
    if normalize_unit(&q.label(current)) == want {
        return Some(*current);
    }
    for force in ForceUnit::ALL {
        for length in LengthUnit::ALL {
            for temperature in [TemperatureUnit::C, TemperatureUnit::F] {
                let base = UnitSystem::new(force, length, temperature);
                // Section dimensions, properties, displacements and rotations
                // may be written in any unit of their kind ("8356 cm4", "12 mm").
                let detail = LengthUnit::ALL
                    .into_iter()
                    .map(|l| UnitSystem { section: Some(l), section_property: Some(l), displacement: Some(l), ..base })
                    .chain(RotationUnit::ALL.into_iter().map(|r| UnitSystem { rotation: Some(r), ..base }));
                if let Some(u) = std::iter::once(base).chain(detail).find(|u| normalize_unit(&q.label(u)) == want) {
                    return Some(u);
                }
            }
        }
    }
    None
}

/// Splits "12.5 kN/m" into (12.5, "kN/m") using the longest prefix that is a number.
fn split_number(text: &str) -> Option<(f64, &str)> {
    let t = text.trim();
    let ends = t.char_indices().map(|(i, _)| i).skip(1).chain([t.len()]);
    let ends: Vec<usize> = ends.collect();
    for &end in ends.iter().rev() {
        if let Ok(v) = t[..end].trim().parse::<f64>() {
            return Some((v, t[end..].trim()));
        }
    }
    None
}

/// Parses a number given in display units, or with an explicit unit
/// ("300 mm", "12 kip", "25 kN/m2"). `default_unit` is used when the text has
/// no unit of its own (for pasted columns whose header names a unit). Returns SI.
pub fn parse_number(
    text: &str,
    q: Quantity,
    units: &UnitSystem,
    default_unit: Option<&str>,
) -> Result<f64, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("enter a number".into());
    }
    let Some((v, suffix)) = split_number(t) else {
        return Err(format!("'{t}' is not a number"));
    };
    if !v.is_finite() {
        return Err(format!("'{t}' is not a finite number"));
    }
    let suffix = if suffix.is_empty() {
        default_unit.unwrap_or("")
    } else {
        suffix
    };
    if suffix.is_empty() {
        return Ok(units.from_display(q, v));
    }
    if q == Quantity::Angle && normalize_unit(suffix) == "rad" {
        return Ok(v.to_degrees());
    }
    let force_per_area = matches!(q, Quantity::Stress | Quantity::Pressure);
    if force_per_area {
        let pa = match normalize_unit(suffix).as_str() {
            "pa" => Some(1.0),
            "kpa" => Some(1.0e3),
            "mpa" => Some(1.0e6),
            "gpa" => Some(1.0e9),
            _ => None,
        };
        if let Some(f) = pa {
            return Ok(v * f);
        }
    }
    // Stresses and surface loads share a dimension: "5 kN/m²" is accepted for
    // a stress shown in MPa, and "0.3 ksi" for a load shown in kip/ft².
    let found = unit_system_for(q, suffix, units).map(|u| u.from_display(q, v)).or_else(|| {
        let other = match q {
            Quantity::Stress => Quantity::Pressure,
            Quantity::Pressure => Quantity::Stress,
            _ => return None,
        };
        unit_system_for(other, suffix, units).map(|u| u.from_display(other, v))
    });
    match found {
        Some(si) => Ok(si),
        None => {
            let expected = q.label(units);
            if expected.is_empty() {
                Err(format!("'{suffix}' is not expected here (a plain number)"))
            } else {
                Err(format!(
                    "unknown unit '{suffix}' (expected e.g. {expected})"
                ))
            }
        }
    }
}

/// Parses a yes/no flag (Yes/No, True/False, 1/0, Y/N, X/blank, Fixed/Free).
pub fn parse_bool(text: &str) -> Result<bool, String> {
    match text.trim().to_ascii_lowercase().as_str() {
        "yes" | "y" | "true" | "t" | "1" | "x" | "fixed" | "on" => Ok(true),
        "no" | "n" | "false" | "f" | "0" | "" | "free" | "off" | "-" => Ok(false),
        other => Err(format!("'{other}' is not Yes or No")),
    }
}

pub fn fmt_bool(b: bool) -> String {
    if b { "Yes" } else { "No" }.into()
}

/// Index of `text` in `options` (exact match first, then ignoring case).
pub fn parse_choice(text: &str, options: &[String]) -> Result<usize, String> {
    let t = text.trim();
    if let Some(k) = options.iter().position(|o| o == t) {
        return Ok(k);
    }
    if let Some(k) = options.iter().position(|o| o.eq_ignore_ascii_case(t)) {
        return Ok(k);
    }
    const SHOWN: usize = 8;
    let mut list = options
        .iter()
        .filter(|o| !o.is_empty())
        .take(SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if options.len() > SHOWN {
        list.push_str(", …");
    }
    Err(format!("'{t}' is not one of: {list}"))
}

/// Checks a new object name.
pub fn check_name(text: &str) -> Result<String, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("the name must not be empty".into());
    }
    if t.contains(['\t', '\n', '\r']) {
        return Err("the name must not contain tabs or line breaks".into());
    }
    Ok(t.to_string())
}

/// Splits tab-separated text (as copied from a spreadsheet) into rows of cells.
/// Quoted cells may contain tabs, line breaks and doubled quotes. Blank lines
/// are dropped.
pub fn parse_tsv(text: &str) -> Vec<Vec<String>> {
    parse_separated(text, '\t')
}

/// Splits CSV text into rows of cells: [`parse_tsv`] with `sep` (`,` or `;`)
/// between cells. A leading byte-order mark is dropped.
pub fn parse_csv(text: &str, sep: char) -> Vec<Vec<String>> {
    parse_separated(text.strip_prefix('\u{feff}').unwrap_or(text), sep)
}

/// The separator of a CSV text: `;` when its first line has more semicolons
/// than commas (spreadsheets in locales with a decimal comma), else `,`.
pub fn csv_separator(text: &str) -> char {
    let first = text.lines().next().unwrap_or("");
    if first.matches(';').count() > first.matches(',').count() { ';' } else { ',' }
}

fn parse_separated(text: &str, sep: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut chars = text.chars().peekable();
    let mut at_cell_start = true;
    let mut quoted = false;
    let finish_row = |row: &mut Vec<String>, rows: &mut Vec<Vec<String>>| {
        let r = std::mem::take(row);
        if r.iter().any(|c| !c.trim().is_empty()) {
            rows.push(r);
        }
    };
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    quoted = false;
                }
            } else {
                cell.push(c);
            }
            continue;
        }
        match c {
            '"' if at_cell_start => {
                quoted = true;
                at_cell_start = false;
            }
            c if c == sep => {
                row.push(std::mem::take(&mut cell));
                at_cell_start = true;
            }
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut cell));
                finish_row(&mut row, &mut rows);
                at_cell_start = true;
            }
            c => {
                cell.push(c);
                at_cell_start = false;
            }
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        finish_row(&mut row, &mut rows);
    }
    rows
}

fn tsv_cell(s: &str) -> String {
    if s.contains(['\t', '\n', '\r', '"']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Tab-separated text with a header line, as spreadsheets paste it.
pub fn to_tsv<'a>(headers: &[String], rows: impl IntoIterator<Item = &'a [String]>) -> String {
    let mut out = headers
        .iter()
        .map(|h| tsv_cell(h))
        .collect::<Vec<_>>()
        .join("\t");
    out.push('\n');
    for r in rows {
        out.push_str(&r.iter().map(|c| tsv_cell(c)).collect::<Vec<_>>().join("\t"));
        out.push('\n');
    }
    out
}

/// Splits a header such as "X (mm)" into ("X", Some("mm")).
pub fn split_header(h: &str) -> (&str, Option<&str>) {
    let h = h.trim();
    if let Some(open) = h.rfind(" (") {
        if h.ends_with(')') {
            return (h[..open].trim(), Some(&h[open + 2..h.len() - 1]));
        }
    }
    (h, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * b.abs().max(1.0)
    }

    #[test]
    fn numbers_in_display_units() {
        let u = UnitSystem::KN_M_C;
        assert!(close(
            parse_number("6", Quantity::Length, &u, None).unwrap(),
            6.0
        ));
        assert!(close(
            parse_number(" 2.5 ", Quantity::Force, &u, None).unwrap(),
            2500.0
        ));
        assert!(close(
            parse_number("1e3", Quantity::Force, &u, None).unwrap(),
            1.0e6
        ));
        let mm = UnitSystem::KN_MM_C;
        assert!(close(
            parse_number("300", Quantity::Length, &mm, None).unwrap(),
            0.3
        ));
        assert!(close(
            parse_number("-12", Quantity::Moment, &mm, None).unwrap(),
            -12.0
        ));
    }

    #[test]
    fn section_properties_with_their_units() {
        let u = UnitSystem::KN_M_C;
        assert!(close(parse_number("8356", Quantity::Inertia, &u, None).unwrap(), 8356.0e-8));
        assert!(close(parse_number("8356 cm4", Quantity::Inertia, &u, None).unwrap(), 8356.0e-8));
        assert!(close(parse_number("8356 cm⁴", Quantity::Inertia, &u, None).unwrap(), 8356.0e-8));
        assert!(close(parse_number("83560000 mm4", Quantity::Inertia, &u, None).unwrap(), 8356.0e-8));
        assert!(close(parse_number("1830 in4", Quantity::Inertia, &u, None).unwrap(), 1830.0 * 0.0254f64.powi(4)));
        assert!(close(parse_number("19", Quantity::SectionDimension, &u, None).unwrap(), 0.019));
        assert!(close(parse_number("0.75 in", Quantity::SectionDimension, &u, None).unwrap(), 0.75 * 0.0254));
        assert!(close(parse_number("2.5 mrad", Quantity::Rotation, &u, None).unwrap(), 0.0025));
        assert_eq!(fmt_quantity(8356.0e-8, Quantity::Inertia, &u), "8356");
        assert_eq!(Quantity::Inertia.label(&u), "cm^4");
    }

    #[test]
    fn numbers_with_explicit_units() {
        let u = UnitSystem::KN_M_C;
        assert!(close(
            parse_number("300 mm", Quantity::Length, &u, None).unwrap(),
            0.3
        ));
        assert!(close(
            parse_number("300mm", Quantity::Length, &u, None).unwrap(),
            0.3
        ));
        assert!(close(
            parse_number("10 ft", Quantity::Length, &u, None).unwrap(),
            3.048
        ));
        assert!(close(
            parse_number("2 kip", Quantity::Force, &u, None).unwrap(),
            2.0 * 4_448.221_615_260_5
        ));
        assert!(close(
            parse_number("5 kN/m2", Quantity::Stress, &u, None).unwrap(),
            5.0e3
        ));
        assert!(close(
            parse_number("5 kN/m²", Quantity::Stress, &u, None).unwrap(),
            5.0e3
        ));
        assert!(close(
            parse_number("5 kN m", Quantity::Moment, &u, None).unwrap(),
            5.0e3
        ));
        assert!(close(
            parse_number("30 N/mm2", Quantity::Stress, &u, None).unwrap(),
            30.0e6
        ));
        // Stresses display in MPa in kN-m; plain numbers are MPa there.
        assert!(close(parse_number("355", Quantity::Stress, &u, None).unwrap(), 355.0e6));
        assert!(close(parse_number("355 MPa", Quantity::Stress, &u, None).unwrap(), 355.0e6));
        assert!(close(parse_number("2.5 kPa", Quantity::Pressure, &u, None).unwrap(), 2.5e3));
        assert!(close(parse_number("5", Quantity::Pressure, &u, None).unwrap(), 5.0e3));
        assert!(close(
            parse_number("50 ksi", Quantity::Stress, &u, None).unwrap(),
            50.0e3 * 6_894.757_293_168_361
        ));
        assert!(close(
            parse_number("1 rad", Quantity::Angle, &u, None).unwrap(),
            1f64.to_degrees()
        ));
        assert!(close(
            parse_number("45 deg", Quantity::Angle, &u, None).unwrap(),
            45.0
        ));
        // A unit from a pasted header applies when the cell has none.
        assert!(close(
            parse_number("6000", Quantity::Length, &u, Some("mm")).unwrap(),
            6.0
        ));
        assert!(close(
            parse_number("6 m", Quantity::Length, &u, Some("mm")).unwrap(),
            6.0
        ));
    }

    #[test]
    fn bad_numbers_are_rejected() {
        let u = UnitSystem::KN_M_C;
        assert!(
            parse_number("abc", Quantity::Length, &u, None)
                .unwrap_err()
                .contains("not a number")
        );
        assert!(parse_number("", Quantity::Length, &u, None).is_err());
        assert!(
            parse_number("5 kg", Quantity::Length, &u, None)
                .unwrap_err()
                .contains("unknown unit 'kg'")
        );
        assert!(parse_number("inf", Quantity::Length, &u, None).is_err());
        assert!(parse_number("0.3 m", Quantity::Dimensionless, &u, None).is_err());
    }

    #[test]
    fn flags_and_choices() {
        assert_eq!(parse_bool("Yes"), Ok(true));
        assert_eq!(parse_bool("0"), Ok(false));
        assert_eq!(parse_bool(""), Ok(false));
        assert!(parse_bool("maybe").is_err());
        let opts: Vec<String> = ["Dead", "Live", "Wind"].map(String::from).to_vec();
        assert_eq!(parse_choice("live", &opts), Ok(1));
        assert!(
            parse_choice("Snow", &opts)
                .unwrap_err()
                .contains("Dead, Live, Wind")
        );
    }

    #[test]
    fn tsv_round_trip() {
        let headers = vec!["Name".to_string(), "Note".into()];
        let rows = [
            vec!["1".to_string(), "a\tb".into()],
            vec!["2".into(), "say \"hi\"".into()],
        ];
        let text = to_tsv(&headers, rows.iter().map(|r| r.as_slice()));
        let back = parse_tsv(&text);
        assert_eq!(back[0], headers);
        assert_eq!(back[1], rows[0]);
        assert_eq!(back[2], rows[1]);
        // Excel uses CRLF and may leave a trailing empty line; empty cells survive.
        assert_eq!(
            parse_tsv("a\t\tc\r\n\r\n"),
            vec![vec!["a".to_string(), String::new(), "c".into()]]
        );
        assert_eq!(
            parse_tsv("\"two\nlines\"\tx"),
            vec![vec!["two\nlines".to_string(), "x".into()]]
        );
    }

    #[test]
    fn headers_with_units() {
        assert_eq!(split_header("X (mm)"), ("X", Some("mm")));
        assert_eq!(split_header("Name"), ("Name", None));
        assert_eq!(
            split_header(" Unit weight (kN/m³) "),
            ("Unit weight", Some("kN/m³"))
        );
    }
}
