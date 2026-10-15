//! Model files and result tables.
//!
//! A `.ksm` file is JSON: `{"format": "keystone-model", "version": 1, "model": {...}}`
//! with every value in SI units, plus an optional `"design": {...}` section with
//! the design settings ([`keystone_design::DesignSettings`]). Files without it
//! load with default design settings; it is written only when the settings
//! differ from the defaults.

pub mod design_tables;
pub mod section_import;
pub mod tables;

use keystone_core::Model;
use keystone_design::DesignSettings;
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
struct ModelFile<M, D> {
    format: String,
    version: u32,
    model: M,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    design: Option<D>,
}

/// A model with the settings saved alongside it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Document {
    pub model: Model,
    pub design: DesignSettings,
}

pub fn to_string(model: &Model) -> Result<String, IoError> {
    document_to_string(model, &DesignSettings::default())
}

/// Serialises a model and its design settings (the design section is left
/// out when the settings are the defaults).
pub fn document_to_string(model: &Model, design: &DesignSettings) -> Result<String, IoError> {
    let design = (!design.is_default()).then_some(design);
    Ok(serde_json::to_string_pretty(&ModelFile { format: FORMAT.into(), version: VERSION, model, design })?)
}

pub fn from_str(text: &str) -> Result<Model, IoError> {
    Ok(document_from_str(text)?.model)
}

/// Reads a model file with its design settings (defaults when the file has none).
pub fn document_from_str(text: &str) -> Result<Document, IoError> {
    let file: ModelFile<Model, DesignSettings> = serde_json::from_str(text)?;
    if file.format != FORMAT {
        return Err(IoError::WrongFormat(file.format));
    }
    if file.version > VERSION {
        return Err(IoError::TooNew(file.version));
    }
    Ok(Document { model: file.model, design: file.design.unwrap_or_default() })
}

pub fn save_model(path: impl AsRef<Path>, model: &Model) -> Result<(), IoError> {
    save_document(path, model, &DesignSettings::default())
}

/// Saves a model with its design settings.
pub fn save_document(path: impl AsRef<Path>, model: &Model, design: &DesignSettings) -> Result<(), IoError> {
    let text = document_to_string(model, design)?;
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

/// Loads a model file with its design settings.
pub fn load_document(path: impl AsRef<Path>) -> Result<Document, IoError> {
    document_from_str(&std::fs::read_to_string(path)?)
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
    fn design_settings_round_trip() {
        let m = templates::space_frame(1, 6.0, 1, 5.0, 1, 3.0);
        let mut d = DesignSettings::default();
        assert!(!to_string(&m).unwrap().contains("\"design\""), "default settings are not written");
        let f = m.frames.first_id().unwrap();
        d.steel.overrides.insert(f, keystone_design::SteelDesignParams { k33: 2.1, cb: Some(1.3), ..Default::default() });
        d.steel_combos = Some(vec![keystone_core::ResultSource::Combo(m.combos.first_id().unwrap())]);
        let text = document_to_string(&m, &d).unwrap();
        let back = document_from_str(&text).unwrap();
        assert_eq!(back.model, m);
        assert_eq!(back.design, d);
        // Reading as a plain model ignores the design section.
        assert_eq!(from_str(&text).unwrap(), m);
    }

    #[test]
    fn rejects_other_formats() {
        let err = from_str(r#"{"format":"x","version":1,"model":{}}"#).unwrap_err();
        assert!(matches!(err, IoError::Parse(_) | IoError::WrongFormat(_)));
    }
}
