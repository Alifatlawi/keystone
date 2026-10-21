//! Named table sets: the tables an engineer shows, exports or prints
//! together, with a row filter (RFEM keeps such sets in its table manager,
//! SAP2000 in its choose-tables form). They are saved with the model; the
//! tables themselves are built by `keystone_io::tables`.

use crate::{GroupId, ResultSource};
use serde::{Deserialize, Serialize};

/// Which rows of the tables a set keeps.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TableFilter {
    /// Only rows about objects of this group (tables whose rows are not
    /// about joints, frames, areas or openings are not filtered).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<GroupId>,
    /// Result tables: only these load cases and combinations (empty: all).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<ResultSource>,
    /// Only rows with a cell containing this text (ignoring case; empty: all).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

impl TableFilter {
    pub fn is_empty(&self) -> bool {
        self.group.is_none() && self.sources.is_empty() && self.text.trim().is_empty()
    }
}

/// A named list of tables with a filter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableSet {
    pub name: String,
    /// The tables by key ("joints", "frame-forces"; see
    /// `keystone_io::tables::input::TableId::key`), in order. Keys this
    /// version does not know are kept and skipped.
    pub tables: Vec<String>,
    #[serde(default, skip_serializing_if = "TableFilter::is_empty")]
    pub filter: TableFilter,
}

impl crate::Named for TableSet {
    fn name(&self) -> &str {
        &self.name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_save_compactly_and_load_back() {
        let s = TableSet { name: "Columns".into(), tables: vec!["frames".into(), "frame-forces".into()], filter: TableFilter::default() };
        let text = serde_json::to_string(&s).unwrap();
        assert_eq!(text, r#"{"name":"Columns","tables":["frames","frame-forces"]}"#);
        let f = TableSet {
            filter: TableFilter { group: Some(GroupId(3)), sources: vec![ResultSource::Combo(crate::ComboId(2))], text: "C1".into() },
            ..s
        };
        let back: TableSet = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
        assert_eq!(back, f);
        assert!(!back.filter.is_empty());
    }
}
