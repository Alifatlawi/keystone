//! Reading and writing `.ksm` files (JSON text, atomic save).

use super::version::{FORMAT, VERSION};
use keystone_core::Model;
use keystone_design::DesignSettings;
use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum IoError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("the file is not a valid Keystone model ({0}); it may be incomplete or edited by hand: open its recovery file (.<name>.ksm.recovery) or a backup")]
    Parse(#[from] serde_json::Error),
    #[error("not a Keystone model file (its format is '{0}', expected 'keystone-model')")]
    WrongFormat(String),
    #[error("the model file was written by a newer Keystone (file format version {0}, this program reads up to {VERSION}): update Keystone to open it")]
    TooNew(u32),
}

#[derive(Serialize, Deserialize)]
struct ModelFile<M, D> {
    format: String,
    version: u32,
    model: M,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    design: Option<D>,
    /// Front-end workspace (saved views, guide lines, work plane), opaque to
    /// the engine; left out when there is none, so files without it are
    /// unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    workspace: Option<serde_json::Value>,
}

/// A model with the settings saved alongside it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Document {
    pub model: Model,
    pub design: DesignSettings,
    /// What a front end saved with the model about how it is viewed and
    /// drawn on (the desktop app: saved views, guide lines and the work
    /// plane). The engine keeps it as it is and never reads it.
    pub workspace: Option<serde_json::Value>,
}

pub fn to_string(model: &Model) -> Result<String, IoError> {
    document_to_string(model, &DesignSettings::default())
}

/// Serialises a model and its design settings (the design section is left
/// out when the settings are the defaults).
pub fn document_to_string(model: &Model, design: &DesignSettings) -> Result<String, IoError> {
    document_to_string_with(model, design, None)
}

/// [`document_to_string`] with a front end's workspace (left out when `None`).
pub fn document_to_string_with(model: &Model, design: &DesignSettings, workspace: Option<&serde_json::Value>) -> Result<String, IoError> {
    let design = (!design.is_default()).then_some(design);
    Ok(serde_json::to_string_pretty(&ModelFile { format: FORMAT.into(), version: VERSION, model, design, workspace: workspace.cloned() })?)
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
    Ok(Document { model: file.model, design: file.design.unwrap_or_default(), workspace: file.workspace })
}

pub fn save_model(path: impl AsRef<Path>, model: &Model) -> Result<(), IoError> {
    save_document(path, model, &DesignSettings::default())
}

/// Saves a model with its design settings.
pub fn save_document(path: impl AsRef<Path>, model: &Model, design: &DesignSettings) -> Result<(), IoError> {
    save_document_with(path, model, design, None)
}

/// Saves a model with its design settings and a front end's workspace.
pub fn save_document_with(path: impl AsRef<Path>, model: &Model, design: &DesignSettings, workspace: Option<&serde_json::Value>) -> Result<(), IoError> {
    let text = document_to_string_with(model, design, workspace)?;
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
        let mut m = templates::space_frame(1, 6.0, 1, 5.0, 1, 3.0);
        // The fixed combinations of the templates before T-E (see legacy_test_combinations).
        templates::legacy_test_combinations(&mut m);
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
    fn workspace_round_trip() {
        let m = templates::space_frame(1, 6.0, 1, 5.0, 1, 3.0);
        let d = DesignSettings::default();
        let plain = document_to_string(&m, &d).unwrap();
        assert!(!plain.contains("workspace"), "no workspace is written without one");
        assert_eq!(document_to_string_with(&m, &d, None).unwrap(), plain);
        let ws = serde_json::json!({ "views": [{ "name": "North" }], "guides": [[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]] });
        let text = document_to_string_with(&m, &d, Some(&ws)).unwrap();
        let back = document_from_str(&text).unwrap();
        assert_eq!(back.model, m);
        assert_eq!(back.workspace, Some(ws));
        assert_eq!(document_from_str(&plain).unwrap().workspace, None);
    }

    #[test]
    fn rejects_other_formats() {
        let err = from_str(r#"{"format":"x","version":1,"model":{}}"#).unwrap_err();
        assert!(matches!(err, IoError::Parse(_) | IoError::WrongFormat(_)));
    }
}
