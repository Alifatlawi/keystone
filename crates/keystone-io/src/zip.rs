//! A minimal zip archive writer and reader (deflate or stored entries, no
//! encryption, no zip64): enough for Office files (.xlsx, .docx). Written
//! entries carry a fixed date so the same content gives the same bytes. The
//! reader follows the central directory, so it also reads archives whose
//! entries put their sizes after the data (as Excel and LibreOffice write).

/// Zip archive being written.
pub struct Zip {
    out: Vec<u8>,
    central: Vec<u8>,
    count: u16,
}

/// 1980-01-01 00:00 in DOS date/time.
const DOS_TIME: u16 = 0;
const DOS_DATE: u16 = (1 << 5) | 1;

const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;

impl Default for Zip {
    fn default() -> Self {
        Self::new()
    }
}

impl Zip {
    pub fn new() -> Self {
        Self { out: Vec::new(), central: Vec::new(), count: 0 }
    }

    /// Adds a file (compressed with deflate when that is smaller).
    pub fn add(&mut self, name: &str, data: &[u8]) {
        let crc = crc32fast::hash(data);
        let packed = miniz_oxide::deflate::compress_to_vec(data, 6);
        let (method, body): (u16, &[u8]) = if packed.len() < data.len() { (8, &packed) } else { (0, data) };
        let offset = self.out.len() as u32;
        let name_b = name.as_bytes();
        let mut local = Vec::with_capacity(30 + name_b.len());
        local.extend_from_slice(&LOCAL.to_le_bytes());
        local.extend_from_slice(&20u16.to_le_bytes()); // version needed
        local.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 names
        local.extend_from_slice(&method.to_le_bytes());
        local.extend_from_slice(&DOS_TIME.to_le_bytes());
        local.extend_from_slice(&DOS_DATE.to_le_bytes());
        local.extend_from_slice(&crc.to_le_bytes());
        local.extend_from_slice(&(body.len() as u32).to_le_bytes());
        local.extend_from_slice(&(data.len() as u32).to_le_bytes());
        local.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local.extend_from_slice(name_b);
        self.out.extend_from_slice(&local);
        self.out.extend_from_slice(body);

        let c = &mut self.central;
        c.extend_from_slice(&CENTRAL.to_le_bytes());
        c.extend_from_slice(&20u16.to_le_bytes()); // version made by
        c.extend_from_slice(&20u16.to_le_bytes()); // version needed
        c.extend_from_slice(&0x0800u16.to_le_bytes());
        c.extend_from_slice(&method.to_le_bytes());
        c.extend_from_slice(&DOS_TIME.to_le_bytes());
        c.extend_from_slice(&DOS_DATE.to_le_bytes());
        c.extend_from_slice(&crc.to_le_bytes());
        c.extend_from_slice(&(body.len() as u32).to_le_bytes());
        c.extend_from_slice(&(data.len() as u32).to_le_bytes());
        c.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        c.extend_from_slice(&[0; 2 + 2 + 2 + 2 + 4]); // extra, comment, disk, internal and external attributes
        c.extend_from_slice(&offset.to_le_bytes());
        c.extend_from_slice(name_b);
        self.count += 1;
    }

    pub fn finish(mut self) -> Vec<u8> {
        let at = self.out.len() as u32;
        let size = self.central.len() as u32;
        self.out.extend_from_slice(&self.central);
        self.out.extend_from_slice(&END.to_le_bytes());
        self.out.extend_from_slice(&[0; 4]); // disk numbers
        self.out.extend_from_slice(&self.count.to_le_bytes());
        self.out.extend_from_slice(&self.count.to_le_bytes());
        self.out.extend_from_slice(&size.to_le_bytes());
        self.out.extend_from_slice(&at.to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out
    }
}

/// The entries of a zip archive: (name, uncompressed data), in the order of
/// its central directory. Fails on anything this reader does not handle
/// (encryption, zip64, methods other than stored and deflate) or on a
/// damaged archive.
pub fn read(zip: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let bad = || "the file is not a valid zip archive (an .xlsx file is one)".to_string();
    let u16_at = |i: usize| zip.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).ok_or_else(bad);
    let u32_at = |i: usize| zip.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(bad);
    // The end record is in the last 22 + 65535 bytes (after it: a comment).
    let min = zip.len().saturating_sub(22 + 0xffff);
    let end = (min..=zip.len().saturating_sub(22)).rev().find(|&i| u32_at(i).is_ok_and(|s| s == END)).ok_or_else(bad)?;
    let count = u16_at(end + 10)?;
    let mut at = u32_at(end + 16)? as usize;
    if count == 0xffff || at == 0xffff_ffff {
        return Err("zip64 archives are not supported".into());
    }
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        if u32_at(at)? != CENTRAL {
            return Err(bad());
        }
        let flags = u16_at(at + 8)?;
        let method = u16_at(at + 10)?;
        let crc = u32_at(at + 16)?;
        let size = u32_at(at + 20)? as usize;
        let full = u32_at(at + 24)? as usize;
        let name_len = u16_at(at + 28)?;
        let extra = u16_at(at + 30)?;
        let comment = u16_at(at + 32)?;
        let local = u32_at(at + 42)? as usize;
        let name = zip.get(at + 46..at + 46 + name_len).ok_or_else(bad)?;
        let name = String::from_utf8_lossy(name).into_owned();
        at += 46 + name_len + extra + comment;
        if flags & 1 != 0 {
            return Err(format!("{name} is encrypted"));
        }
        if u32_at(local)? != LOCAL {
            return Err(bad());
        }
        let start = local + 30 + u16_at(local + 26)? + u16_at(local + 28)?;
        let body = zip.get(start..start + size).ok_or_else(bad)?;
        let data = match method {
            0 => body.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(body, full.max(1) * 2 + 1024).map_err(|_| format!("{name} could not be unpacked"))?,
            m => return Err(format!("{name} uses a compression this reader does not know ({m})")),
        };
        if data.len() != full || crc32fast::hash(&data) != crc {
            return Err(format!("{name} is damaged (checksum)"));
        }
        out.push((name, data));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_read_back() {
        let mut z = Zip::new();
        z.add("a.txt", b"hello");
        z.add("dir/b.xml", "<x>Σ</x>".repeat(100).as_bytes());
        z.add("empty", b"");
        let bytes = z.finish();
        let back = read(&bytes).unwrap();
        assert_eq!(back[0], ("a.txt".to_string(), b"hello".to_vec()));
        assert_eq!(back[1].1, "<x>Σ</x>".repeat(100).into_bytes());
        assert_eq!(back[2], ("empty".to_string(), Vec::new()));
        // End of central directory with three entries.
        let eocd = &bytes[bytes.len() - 22..];
        assert_eq!(&eocd[..4], &END.to_le_bytes());
        assert_eq!(u16::from_le_bytes([eocd[10], eocd[11]]), 3);
    }

    #[test]
    fn damaged_archives_are_refused() {
        assert!(read(b"not a zip").is_err());
        assert!(read(&[]).is_err());
        let mut z = Zip::new();
        z.add("a.txt", b"hello hello hello hello");
        let mut bytes = z.finish();
        // A changed byte of the stored or packed data fails the checksum.
        bytes[30 + 5 + 1] ^= 0x55;
        assert!(read(&bytes).is_err());
    }
}
