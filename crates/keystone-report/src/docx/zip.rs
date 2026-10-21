//! The zip archive of a .docx: the writer shared with the table export
//! (`keystone_io::zip`); entries carry a fixed date so the same report gives
//! the same bytes.

pub(crate) use keystone_io::zip::Zip;

/// The entries of a written zip: (name, uncompressed data).
#[cfg(test)]
pub(crate) fn read(zip: &[u8]) -> Vec<(String, Vec<u8>)> {
    keystone_io::zip::read(zip).expect("a valid zip")
}
