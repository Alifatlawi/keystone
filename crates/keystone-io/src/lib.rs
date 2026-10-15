//! Model files and result tables.
//!
//! A `.ksm` file is JSON: `{"format": "keystone-model", "version": 1, "model": {...}}`
//! with every value in SI units.

pub mod design_tables;
pub mod section_import;
pub mod tables;

use keystone_core::Model;
use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;

pub const FORMAT: &str = "keystone-model";
pub const VERSION: u32 = 1;
pub const EXTENSION: &str = "ksm";

#[derive(Debug, Error)]
pub enum IoError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("invalid model file: {0}")]
    Parse(#[from] serde_json::Error),
    #[error("not a Keystone model file (format '{0}')")]
    WrongFormat(String),
    #[error("model file version {0} is newer than this program supports ({VERSION})")]
    TooNew(u32),
}

#[derive(Serialize, Deserialize)]
struct ModelFile<M> {
    format: String,
    version: u32,
    model: M,
}

pub fn to_string(model: &Model) -> Result<String, IoError> {
    Ok(serde_json::to_string_pretty(&ModelFile { format: FORMAT.into(), version: VERSION, model })?)
}

pub fn from_str(text: &str) -> Result<Model, IoError> {
    let file: ModelFile<Model> = serde_json::from_str(text)?;
    if file.format != FORMAT {
        return Err(IoError::WrongFormat(file.format));
    }
    if file.version > VERSION {
        return Err(IoError::TooNew(file.version));
    }
    Ok(file.model)
}

pub fn save_model(path: impl AsRef<Path>, model: &Model) -> Result<(), IoError> {
    let text = to_string(model)?;
    // Write to a temporary file first so a failed save never truncates the original.
    let path = path.as_ref();
    let tmp = path.with_extension("ksm.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn load_model(path: impl AsRef<Path>) -> Result<Model, IoError> {
    from_str(&std::fs::read_to_string(path)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::templates;

    #[test]
    fn round_trip() {
        let m = templates::space_frame(1, 6.0, 1, 5.0, 2, 3.0);
        let text = to_string(&m).unwrap();
        let back = from_str(&text).unwrap();
        assert_eq!(m, back);
    }

    #[test]
    fn rejects_other_formats() {
        let err = from_str(r#"{"format":"x","version":1,"model":{}}"#).unwrap_err();
        assert!(matches!(err, IoError::Parse(_) | IoError::WrongFormat(_)));
    }
}
