//! A small PDF object writer: numbered objects, streams (Flate-compressed
//! when that is shorter), the cross-reference table and the trailer.

use std::fmt::Write as _;

/// A PDF file being written. Objects are numbered from 1 in the order they
/// are reserved; bodies may be written in any order.
pub(crate) struct PdfFile {
    objects: Vec<Option<Vec<u8>>>,
}

impl PdfFile {
    pub fn new() -> Self {
        Self { objects: Vec::new() }
    }

    /// A new object number (its body is set later with [`Self::set`]).
    pub fn reserve(&mut self) -> usize {
        self.objects.push(None);
        self.objects.len()
    }

    /// Sets the body of object `id` (a dictionary, array, …).
    pub fn set(&mut self, id: usize, body: impl Into<Vec<u8>>) {
        self.objects[id - 1] = Some(body.into());
    }

    /// Adds an object and returns its number.
    pub fn add(&mut self, body: impl Into<Vec<u8>>) -> usize {
        let id = self.reserve();
        self.set(id, body);
        id
    }

    /// Sets object `id` to a stream with the extra dictionary entries `dict`
    /// (without << >>), compressed when that saves space.
    pub fn set_stream(&mut self, id: usize, dict: &str, data: &[u8]) {
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(data, 6);
        let (bytes, filter) = if packed.len() + 20 < data.len() { (packed, " /Filter /FlateDecode") } else { (data.to_vec(), "") };
        let mut body = format!("<< {dict}{filter} /Length {} >>\nstream\n", bytes.len()).into_bytes();
        body.extend_from_slice(&bytes);
        body.extend_from_slice(b"\nendstream");
        self.set(id, body);
    }

    pub fn add_stream(&mut self, dict: &str, data: &[u8]) -> usize {
        let id = self.reserve();
        self.set_stream(id, dict, data);
        id
    }

    /// The finished file with `root` as the catalog and `info` as the
    /// document information dictionary.
    pub fn finish(self, root: usize, info: Option<usize>) -> Vec<u8> {
        let mut out: Vec<u8> = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offsets = Vec::with_capacity(self.objects.len());
        for (i, body) in self.objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend_from_slice(body.as_deref().unwrap_or(b"null"));
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", self.objects.len() + 1);
        for o in offsets {
            let _ = writeln!(table, "{o:010} 00000 n ");
        }
        let info = info.map(|i| format!(" /Info {i} 0 R")).unwrap_or_default();
        let _ = write!(table, "trailer\n<< /Size {} /Root {root} 0 R{info} >>\nstartxref\n{xref}\n%%EOF\n", self.objects.len() + 1);
        out.extend_from_slice(table.as_bytes());
        out
    }
}

/// A PDF text string: printable ASCII in parentheses (escaped), anything
/// else as UTF-16BE hex with a byte order mark.
pub(crate) fn text_string(s: &str) -> String {
    if s.chars().all(|c| (' '..='~').contains(&c)) {
        let mut out = String::from("(");
        for c in s.chars() {
            if matches!(c, '(' | ')' | '\\') {
                out.push('\\');
            }
            out.push(c);
        }
        out.push(')');
        out
    } else {
        let mut out = String::from("<FEFF");
        for u in s.encode_utf16() {
            let _ = write!(out, "{u:04X}");
        }
        out.push('>');
        out
    }
}

/// A number with at most three decimals and no exponent ("12.5", "0", "-3.142").
pub(crate) fn num(v: f64) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() { "0".into() } else { s.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_strings() {
        assert_eq!(num(12.5), "12.5");
        assert_eq!(num(-0.0001), "0");
        assert_eq!(num(3.0), "3");
        assert_eq!(num(1e-12), "0");
        assert_eq!(text_string("a(b)\\"), "(a\\(b\\)\\\\)");
        assert_eq!(text_string("Σ"), "<FEFF03A3>");
    }

    #[test]
    fn xref_offsets_point_at_objects() {
        let mut f = PdfFile::new();
        let a = f.add("<< /Type /Catalog >>");
        f.add_stream("", &[b'x'; 400]);
        let bytes = f.finish(a, None);
        // Byte offsets: the compressed stream is not text.
        let tail_at = bytes.windows(9).rposition(|w| w == b"startxref").unwrap();
        let tail = std::str::from_utf8(&bytes[tail_at..]).unwrap();
        let xref_at: usize = tail.lines().nth(1).unwrap().parse().unwrap();
        let xref = std::str::from_utf8(&bytes[xref_at..]).unwrap();
        assert!(xref.starts_with("xref"));
        for (k, line) in xref.lines().skip(3).take(2).enumerate() {
            let off: usize = line[..10].parse().unwrap();
            assert!(bytes[off..].starts_with(format!("{} 0 obj", k + 1).as_bytes()), "{line}");
        }
        assert!(bytes.windows(12).any(|w| w == b"/FlateDecode"), "the long stream is compressed");
    }
}
