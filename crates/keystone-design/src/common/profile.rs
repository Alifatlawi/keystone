//! The project's code profile: every design code and edition selected in the
//! design settings, for reports and calculation packages, with notes on
//! editions that newer ones have superseded.

use crate::common::edition::{CodeEdition, DesignStandard};
use crate::common::registry::{self, EditionWarning};

/// One selected code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileEntry {
    /// What the code is used for, e.g. "Steel design".
    pub design: &'static str,
    pub standard: DesignStandard,
    /// The label stamped on check sheets, e.g. "AISC 360-16 LRFD" or
    /// "EN 1993-1-1:2005 + NDPs: recommended (modified)".
    pub label: String,
}

impl ProfileEntry {
    /// Full title of the edition (empty when it is not implemented).
    pub fn title(&self) -> &'static str {
        registry::registration(self.standard.edition).map_or("", |r| r.title)
    }
}

/// The selected codes and editions of a project.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CodeProfile {
    pub entries: Vec<ProfileEntry>,
}

impl CodeProfile {
    /// The selected editions, each once.
    pub fn editions(&self) -> Vec<CodeEdition> {
        let mut out: Vec<CodeEdition> = Vec::new();
        for e in &self.entries {
            if !out.contains(&e.standard.edition) {
                out.push(e.standard.edition);
            }
        }
        out
    }

    /// Notes on the selected editions that newer editions have superseded.
    pub fn warnings(&self) -> Vec<EditionWarning> {
        registry::edition_warnings(self.editions())
    }

    /// One line per code: "Steel design: AISC 360-16 LRFD".
    pub fn lines(&self) -> Vec<String> {
        self.entries.iter().map(|e| format!("{}: {}", e.design, e.label)).collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::DesignSettings;
    use crate::common::edition::CodeEdition;
    use crate::common::settings::{ConcreteCode, SteelCodeChoice};

    #[test]
    fn profile_lists_the_selected_codes_and_warns_about_superseded_editions() {
        let mut s = DesignSettings::default();
        let p = s.code_profile();
        assert_eq!(p.lines(), ["Steel design: AISC 360-16 LRFD", "Concrete design: ACI 318-19"]);
        assert_eq!(p.editions(), [CodeEdition::AISC_360_16, CodeEdition::ACI_318_19]);
        assert_eq!(p.warnings().len(), 2);
        assert!(p.entries[0].title().contains("Specification for Structural Steel Buildings"));
        s.set_steel_choice(SteelCodeChoice::En1993);
        s.set_concrete_code(ConcreteCode::En1992_1_1);
        let p = s.code_profile();
        assert_eq!(
            p.lines(),
            ["Steel design: EN 1993-1-1:2005 + NDPs: recommended", "Concrete design: EN 1992-1-1:2004 + NDPs: recommended"]
        );
        let w = p.warnings();
        assert!(w.iter().all(|w| w.withdrawn == Some("2028-03-30")), "{w:?}");
        s.steel.ec3.defaults.gamma_m1 = 1.1;
        assert_eq!(s.code_profile().entries[0].label, "EN 1993-1-1:2005 + NDPs: recommended (modified)");
    }
}
