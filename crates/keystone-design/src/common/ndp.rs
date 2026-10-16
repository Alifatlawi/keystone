//! Nationally determined parameters (NDPs) as versioned data.
//!
//! Each NDP set (the values recommended in a Eurocode's NOTEs, or a country's
//! National Annex) is a TOML file `data/codes/<family>/<edition>/<annex>.toml`
//! at the repository root, embedded at build time. A file has an `[ndp_set]`
//! table (edition, annex, name, source, licence, revision) and a `[values]`
//! table whose keys are the field names of the code's NDP type
//! ([`crate::steel::en1993::Ec3Ndp`], [`crate::concrete::en1992::Ec2Ndp`]).
//! Every field must be present and no other key is allowed, so a set never
//! silently falls back to a built-in value. `data/codes/README.md` explains
//! how to add an annex.
//!
//! The values of a set are copied into the design settings when the set is
//! chosen ([`crate::DesignSettings::apply_ndp_set`]); the project may then
//! change individual values, and [`crate::DesignSettings::ndp_changes`] lists
//! which ones differ from the set.

use crate::common::edition::{AnnexId, CodeEdition};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// The embedded NDP files: path below `data/codes/` and contents.
const FILES: &[(&str, &str)] = &[
    ("en1993-1-1/2005/recommended.toml", include_str!("../../../../data/codes/en1993-1-1/2005/recommended.toml")),
    ("en1992-1-1/2004/recommended.toml", include_str!("../../../../data/codes/en1992-1-1/2004/recommended.toml")),
];

/// Description of an NDP set (the `[ndp_set]` table of its file).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NdpMeta {
    pub edition: CodeEdition,
    pub annex: AnnexId,
    /// Name shown in the preferences, e.g. "Recommended values (no National Annex)".
    pub name: String,
    /// Short name used in labels: "EN 1993-1-1:2005 + NDPs: <short>".
    pub short: String,
    /// ISO 3166-1 alpha-2 code of the country of a National Annex; empty for
    /// the recommended values.
    #[serde(default)]
    pub country: String,
    /// The document the values were taken from (designation, date, amendments).
    pub source: String,
    /// Copyright and licence of the values.
    pub licence: String,
    /// Revision of the data file, raised whenever a value changes.
    pub revision: u32,
    /// Date of the revision (ISO 8601).
    pub date: String,
    #[serde(default)]
    pub notes: String,
}

/// One NDP set: its description and the raw values.
#[derive(Debug, Clone, PartialEq)]
pub struct NdpSet {
    pub meta: NdpMeta,
    /// Path of the file below `data/codes/`.
    pub path: &'static str,
    pub values: toml::Table,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NdpFile {
    ndp_set: NdpMeta,
    values: toml::Table,
}

fn parse(path: &'static str, text: &str) -> Result<NdpSet, String> {
    let file: NdpFile = toml::from_str(text).map_err(|e| format!("{path}: {e}"))?;
    let expected = format!("{}/{}/{}.toml", file.ndp_set.edition.family.data_folder(), file.ndp_set.edition.data_folder(), file.ndp_set.annex);
    if expected != path {
        return Err(format!("{path}: the [ndp_set] edition and annex belong in {expected}"));
    }
    Ok(NdpSet { meta: file.ndp_set, path, values: file.values })
}

static SETS: LazyLock<Vec<NdpSet>> = LazyLock::new(|| {
    // The files are part of the build; `embedded_ndp_files_parse` fails on a bad one.
    FILES.iter().filter_map(|(path, text)| parse(path, text).ok()).collect()
});

/// Every embedded NDP set.
pub fn sets() -> &'static [NdpSet] {
    &SETS
}

/// The NDP sets of an edition (the recommended values first).
pub fn sets_of(edition: CodeEdition) -> impl Iterator<Item = &'static NdpSet> {
    let mut v: Vec<&NdpSet> = sets().iter().filter(|s| s.meta.edition == edition).collect();
    v.sort_by_key(|s| (!s.meta.annex.is_recommended(), s.meta.annex.clone()));
    v.into_iter()
}

/// The NDP set of an edition and annex.
pub fn find(edition: CodeEdition, annex: &AnnexId) -> Option<&'static NdpSet> {
    sets().iter().find(|s| s.meta.edition == edition && &s.meta.annex == annex)
}

/// Short label of an annex ("recommended", "UK NA"), or its id when the set is unknown.
pub fn annex_label(edition: CodeEdition, annex: &AnnexId) -> String {
    find(edition, annex).map_or_else(|| annex.to_string(), |s| s.meta.short.clone())
}

/// Problems with an NDP set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NdpError {
    /// No embedded set for this edition and annex.
    Unknown(String),
    /// The set's values do not match the code's NDP type.
    Invalid(String),
}

impl std::fmt::Display for NdpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unknown(s) | Self::Invalid(s) => f.write_str(s),
        }
    }
}

impl std::error::Error for NdpError {}

/// The values of `T` as a TOML table (field name → value).
pub(crate) fn to_table<T: Serialize>(v: &T) -> toml::Table {
    match toml::Value::try_from(v) {
        Ok(toml::Value::Table(t)) => t,
        _ => toml::Table::new(),
    }
}

impl NdpSet {
    /// The values as the code's NDP type. Every field of `T` must be in the
    /// file and every key of the file must be a field of `T`.
    pub fn typed<T: DeserializeOwned + Serialize + Default>(&self) -> Result<T, NdpError> {
        let wanted = to_table(&T::default());
        let missing: Vec<&str> = wanted.keys().filter(|k| !self.values.contains_key(*k)).map(String::as_str).collect();
        let unknown: Vec<&str> = self.values.keys().filter(|k| !wanted.contains_key(*k)).map(String::as_str).collect();
        if !missing.is_empty() || !unknown.is_empty() {
            return Err(NdpError::Invalid(format!(
                "{}: missing values [{}], unknown values [{}]",
                self.path,
                missing.join(", "),
                unknown.join(", ")
            )));
        }
        toml::Value::Table(self.values.clone()).try_into().map_err(|e| NdpError::Invalid(format!("{}: {e}", self.path)))
    }
}

/// The values of the NDP set of `edition` and `annex` as the code's NDP type.
pub fn load<T: DeserializeOwned + Serialize + Default>(edition: CodeEdition, annex: &AnnexId) -> Result<T, NdpError> {
    find(edition, annex).ok_or_else(|| NdpError::Unknown(format!("no NDP set \"{annex}\" for {edition}")))?.typed()
}

/// Names of the fields whose values differ between two NDP values of the
/// same type (bit-for-bit for numbers).
pub fn differences<T: Serialize>(a: &T, b: &T) -> Vec<String> {
    let (a, b) = (to_table(a), to_table(b));
    a.iter().filter(|(k, v)| !b.get(*k).is_some_and(|w| same(v, w))).map(|(k, _)| k.clone()).collect()
}

/// Equality of TOML values with floats compared bit for bit.
fn same(a: &toml::Value, b: &toml::Value) -> bool {
    match (a, b) {
        (toml::Value::Float(x), toml::Value::Float(y)) => x.to_bits() == y.to_bits(),
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::concrete::en1992::Ec2Ndp;
    use crate::steel::en1993::{Ec3Ndp, Ec3Params};

    #[test]
    fn embedded_ndp_files_parse() {
        for (path, text) in FILES {
            let set = parse(path, text).unwrap_or_else(|e| panic!("{e}"));
            assert!(!set.meta.source.is_empty() && !set.meta.licence.is_empty(), "{path} needs source and licence");
            assert!(set.meta.revision >= 1);
        }
        assert_eq!(sets().len(), FILES.len());
        assert!(parse("en1993-1-1/2005/uk.toml", FILES[0].1).is_err(), "the path must match the [ndp_set] table");
    }

    #[test]
    fn recommended_ndps_equal_the_built_in_defaults() {
        let rec = AnnexId::recommended();
        let ec3: Ec3Ndp = load(CodeEdition::EN_1993_1_1_2005, &rec).unwrap();
        assert_eq!(differences(&ec3, &Ec3Ndp::of(&Ec3Params::default())), Vec::<String>::new());
        let ec2: Ec2Ndp = load(CodeEdition::EN_1992_1_1_2004, &rec).unwrap();
        assert_eq!(differences(&ec2, &Ec2Ndp::default()), Vec::<String>::new());
        // Bit for bit, field by field.
        let (a, b) = (to_table(&ec2), to_table(&Ec2Ndp::default()));
        assert_eq!(a.len(), 20);
        for (k, v) in &a {
            if let (toml::Value::Float(x), Some(toml::Value::Float(y))) = (v, b.get(k)) {
                assert_eq!(x.to_bits(), y.to_bits(), "{k}");
            }
        }
        assert_eq!(annex_label(CodeEdition::EN_1993_1_1_2005, &rec), "recommended");
    }

    #[test]
    fn incomplete_or_unknown_values_are_rejected() {
        let mut set = find(CodeEdition::EN_1992_1_1_2004, &AnnexId::recommended()).unwrap().clone();
        set.values.remove("gamma_c");
        assert!(matches!(set.typed::<Ec2Ndp>(), Err(NdpError::Invalid(e)) if e.contains("gamma_c")));
        let mut set = find(CodeEdition::EN_1993_1_1_2005, &AnnexId::recommended()).unwrap().clone();
        set.values.insert("gamma_m3".into(), toml::Value::Float(1.25));
        assert!(matches!(set.typed::<Ec3Ndp>(), Err(NdpError::Invalid(e)) if e.contains("gamma_m3")));
        assert!(matches!(load::<Ec2Ndp>(CodeEdition::EN_1992_1_1_2004, &AnnexId("xx".into())), Err(NdpError::Unknown(_))));
    }
}
