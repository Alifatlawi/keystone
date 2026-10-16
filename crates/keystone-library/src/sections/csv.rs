//! Minimal CSV reading: quoted fields with doubled quotes, CRLF, BOM, `#`
//! comment lines (outside quotes, at the start of a record), blank lines dropped.

/// One record: (1-based line where it starts, fields).
pub(crate) type Record = (usize, Vec<String>);

/// Splits `text` into comment lines (`#` stripped, with their line numbers)
/// and records. The delimiter is `;` when the first record has more `;` than
/// `,`, else `,`.
pub(crate) fn read(text: &str) -> (Vec<(usize, String)>, Vec<Record>) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let first = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .unwrap_or("");
    let delim = if first.matches(';').count() > first.matches(',').count() {
        ';'
    } else {
        ','
    };
    let mut comments = Vec::new();
    let mut records = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut at_record_start = true;
    let mut line = 1usize;
    let mut row_line = 1usize;
    let mut chars = text.chars().peekable();
    let finish =
        |row: &mut Vec<String>, field: &mut String, row_line: usize, records: &mut Vec<Record>| {
            row.push(std::mem::take(field));
            let r = std::mem::take(row);
            if r.iter().any(|f| !f.trim().is_empty()) {
                records.push((row_line, r));
            }
        };
    while let Some(c) = chars.next() {
        if at_record_start && !in_quotes {
            // A comment line: everything up to the end of the line.
            if c == '#' {
                let mut comment = String::new();
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                    comment.push(c);
                }
                comments.push((line, comment.trim_end_matches('\r').to_string()));
                line += 1;
                row_line = line;
                continue;
            }
            if c.is_whitespace() && c != '\n' && c != '\r' {
                continue;
            }
            at_record_start = false;
        }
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
        } else if c == '\r' && chars.peek() == Some(&'\n') {
            // Part of CRLF: the '\n' ends the record.
        } else if c == '\n' || c == '\r' {
            finish(&mut row, &mut field, row_line, &mut records);
            line += 1;
            row_line = line;
            at_record_start = true;
        } else {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        finish(&mut row, &mut field, row_line, &mut records);
    }
    (comments, records)
}

/// Parses a numeric cell: `None` for blank and dash placeholders.
pub(crate) fn number(s: &str) -> Result<Option<f64>, String> {
    let s = s.trim();
    if s.is_empty()
        || matches!(
            s,
            "-" | "--" | "\u{2013}" | "\u{2014}" | "NA" | "N/A" | "n/a"
        )
    {
        return Ok(None);
    }
    match s.parse::<f64>() {
        Ok(v) if v.is_finite() => Ok(Some(v)),
        _ => Err(format!("'{s}' is not a number")),
    }
}

/// Header row lookup: exact match first, then case-insensitive.
pub(crate) struct Header {
    raw: Vec<String>,
}

impl Header {
    pub(crate) fn new(fields: &[String]) -> Self {
        Self {
            raw: fields.iter().map(|f| f.trim().to_string()).collect(),
        }
    }

    /// First column with this name (exact, then case-insensitive).
    pub(crate) fn col(&self, name: &str) -> Option<usize> {
        self.raw
            .iter()
            .position(|h| h == name)
            .or_else(|| self.raw.iter().position(|h| h.eq_ignore_ascii_case(name)))
    }

    pub(crate) fn cell<'a>(&self, row: &'a [String], name: &str) -> &'a str {
        self.col(name)
            .and_then(|i| row.get(i))
            .map(|s| s.trim())
            .unwrap_or("")
    }

    /// Numeric cell of the named column (`None` when blank or the column is absent).
    pub(crate) fn num(&self, row: &[String], name: &str) -> Result<Option<f64>, String> {
        number(self.cell(row, name)).map_err(|e| format!("column '{name}': {e}"))
    }
}

/// Quotes a field when needed.
pub(crate) fn quote(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r', ';']) || s.starts_with('#') || s.trim() != s {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_quotes_and_line_numbers() {
        let text =
            "\u{feff}# a: 1\r\n# b: two\r\nname,x\r\n\"A, \"\"q\"\"\",1\r\n\r\n# later\nB,2\n";
        let (comments, records) = read(text);
        assert_eq!(
            comments,
            vec![
                (1, " a: 1".to_string()),
                (2, " b: two".to_string()),
                (6, " later".to_string())
            ]
        );
        assert_eq!(records.len(), 3);
        assert_eq!(
            records[1],
            (4, vec!["A, \"q\"".to_string(), "1".to_string()])
        );
        assert_eq!(records[2].0, 7);
        assert_eq!(number(" 2.5 ").unwrap(), Some(2.5));
        assert_eq!(number("\u{2013}").unwrap(), None);
        assert!(number("x").is_err());
        assert_eq!(quote("a,b"), "\"a,b\"");
        assert_eq!(quote("W14X90"), "W14X90");
    }

    #[test]
    fn semicolons() {
        let (_, r) = read("name;x\nA;1,5\n");
        assert_eq!(r[1].1, vec!["A".to_string(), "1,5".to_string()]);
    }
}
