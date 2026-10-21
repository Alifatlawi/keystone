//! Breaking text into lines that fit a width.

use crate::fonts::{Style, text_width};

/// `text` broken into lines no wider than `width` at `size`: at spaces,
/// after hyphens and slashes, and inside words that are wider than a whole
/// line. Line breaks in the text are kept; an empty text gives one empty line.
pub fn wrap(text: &str, width: f64, size: f64, style: Style) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        wrap_paragraph(para.trim_end(), width, size, style, &mut lines);
    }
    lines
}

fn wrap_paragraph(text: &str, width: f64, size: f64, style: Style, lines: &mut Vec<String>) {
    let fits = |s: &str| text_width(s, size, style) <= width + 1e-6;
    let mut line = String::new();
    for word in pieces(text) {
        let candidate = format!("{line}{word}");
        if fits(candidate.trim_end()) {
            line = candidate;
            continue;
        }
        if !line.trim().is_empty() {
            lines.push(line.trim_end().to_string());
        }
        line = word.trim_start().to_string();
        // A piece wider than the line is cut by characters.
        while !fits(line.trim_end()) {
            let mut cut = String::new();
            for c in line.chars() {
                if !cut.is_empty() && !fits(&format!("{cut}{c}")) {
                    break;
                }
                cut.push(c);
            }
            let rest = line[cut.len()..].to_string();
            if rest.is_empty() {
                break;
            }
            lines.push(cut);
            line = rest;
        }
    }
    lines.push(line.trim_end().to_string());
}

/// Words with the spaces before them; breaks are also allowed after '-' and '/'.
fn pieces(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let next_is_space = chars.peek().is_some_and(|&(_, n)| n == ' ');
        if c == ' ' && i > start && !text[start..i].trim().is_empty() {
            out.push(&text[start..i]);
            start = i;
        } else if (c == '-' || c == '/') && !next_is_space && i > start && !text[start..i].trim().is_empty() {
            let end = i + c.len_utf8();
            out.push(&text[start..end]);
            start = end;
        }
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_at_spaces_and_keeps_line_breaks() {
        let lines = wrap("The quick brown fox jumps over the lazy dog", 60.0, 10.0, Style::Regular);
        assert!(lines.len() >= 3, "{lines:?}");
        assert!(lines.iter().all(|l| text_width(l, 10.0, Style::Regular) <= 60.0 + 1e-6));
        assert_eq!(lines.join(" "), "The quick brown fox jumps over the lazy dog");
        assert_eq!(wrap("a\n\nb", 100.0, 10.0, Style::Regular), vec!["a", "", "b"]);
        assert_eq!(wrap("", 100.0, 10.0, Style::Regular), vec![""]);
    }

    #[test]
    fn long_words_are_cut() {
        let lines = wrap("Supercalifragilisticexpialidocious", 30.0, 10.0, Style::Bold);
        assert!(lines.len() > 2);
        assert_eq!(lines.concat(), "Supercalifragilisticexpialidocious");
        assert!(lines.iter().all(|l| text_width(l, 10.0, Style::Bold) <= 30.0 + 1e-6));
    }

    #[test]
    fn breaks_after_hyphens() {
        let w = text_width("load-", 10.0, Style::Regular).max(text_width("bearing", 10.0, Style::Regular)) + 1.0;
        let lines = wrap("load-bearing", w, 10.0, Style::Regular);
        assert_eq!(lines, vec!["load-", "bearing"]);
    }
}
