//! Identifiers of design codes by edition.
//!
//! * [`CodeFamily`]: a design code independent of its edition ("AISC 360",
//!   "EN 1993-1-1").
//! * [`CodeEdition`]: one edition of a family ("AISC 360-16",
//!   "EN 1993-1-1:2005"). It is only an identifier: editions that Keystone
//!   does not implement (e.g. the one that superseded an implemented edition)
//!   have identifiers too. Which editions are implemented is decided by the
//!   registry ([`crate::common::registry`]).
//! * [`AnnexId`]: a set of nationally determined parameters (NDPs) of a
//!   Eurocode edition: "recommended" (the values recommended in the NOTEs) or
//!   a country's National Annex.
//! * [`DesignStandard`]: what a design is run to, an edition plus, for codes
//!   with NDPs, the NDP set ("EN 1993-1-1:2005 + NDPs: recommended").
//!
//! Editions are stored in files by their designation text
//! ("AISC 360-16"), which is stable across program versions.

use keystone_core::MaterialKind;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

/// A design code independent of its edition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CodeFamily {
    /// ANSI/AISC 360, Specification for Structural Steel Buildings.
    Aisc360,
    /// ACI 318, Building Code Requirements for Structural Concrete.
    Aci318,
    /// EN 1993-1-1, Eurocode 3 general rules and rules for buildings.
    En1993_1_1,
    /// EN 1992-1-1, Eurocode 2 general rules (and rules for buildings).
    En1992_1_1,
}

impl CodeFamily {
    pub const ALL: [CodeFamily; 4] = [Self::Aisc360, Self::Aci318, Self::En1993_1_1, Self::En1992_1_1];

    /// The designation without edition, e.g. "AISC 360", "EN 1993-1-1".
    pub fn designation(self) -> &'static str {
        match self {
            Self::Aisc360 => "AISC 360",
            Self::Aci318 => "ACI 318",
            Self::En1993_1_1 => "EN 1993-1-1",
            Self::En1992_1_1 => "EN 1992-1-1",
        }
    }

    /// The material the code designs.
    pub fn material(self) -> MaterialKind {
        match self {
            Self::Aisc360 | Self::En1993_1_1 => MaterialKind::Steel,
            Self::Aci318 | Self::En1992_1_1 => MaterialKind::Concrete,
        }
    }

    /// True when the code leaves parameters to national choice (Eurocodes).
    pub fn has_ndps(self) -> bool {
        matches!(self, Self::En1993_1_1 | Self::En1992_1_1)
    }

    /// The edition every design of this family used before editions were
    /// selectable. A model file without an edition means this edition, now
    /// and in every later program version, so old files keep their results.
    pub fn legacy_edition(self) -> CodeEdition {
        match self {
            Self::Aisc360 => CodeEdition::AISC_360_16,
            Self::Aci318 => CodeEdition::ACI_318_19,
            Self::En1993_1_1 => CodeEdition::EN_1993_1_1_2005,
            Self::En1992_1_1 => CodeEdition::EN_1992_1_1_2004,
        }
    }

    /// Edition years are written with two digits ("360-16") rather than four
    /// (":2005").
    fn short_year(self) -> bool {
        matches!(self, Self::Aisc360 | Self::Aci318)
    }

    /// Short folder name of the family in `data/codes/` ("en1993-1-1").
    pub fn data_folder(self) -> &'static str {
        match self {
            Self::Aisc360 => "aisc360",
            Self::Aci318 => "aci318",
            Self::En1993_1_1 => "en1993-1-1",
            Self::En1992_1_1 => "en1992-1-1",
        }
    }
}

/// One edition of a design code: family plus the year of the edition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CodeEdition {
    pub family: CodeFamily,
    /// Four-digit year of the edition (2016 for AISC 360-16).
    pub year: u16,
}

impl CodeEdition {
    pub const AISC_360_16: CodeEdition = CodeEdition::new(CodeFamily::Aisc360, 2016);
    pub const AISC_360_22: CodeEdition = CodeEdition::new(CodeFamily::Aisc360, 2022);
    pub const ACI_318_19: CodeEdition = CodeEdition::new(CodeFamily::Aci318, 2019);
    pub const ACI_318_25: CodeEdition = CodeEdition::new(CodeFamily::Aci318, 2025);
    pub const EN_1993_1_1_2005: CodeEdition = CodeEdition::new(CodeFamily::En1993_1_1, 2005);
    pub const EN_1993_1_1_2022: CodeEdition = CodeEdition::new(CodeFamily::En1993_1_1, 2022);
    pub const EN_1992_1_1_2004: CodeEdition = CodeEdition::new(CodeFamily::En1992_1_1, 2004);
    pub const EN_1992_1_1_2023: CodeEdition = CodeEdition::new(CodeFamily::En1992_1_1, 2023);

    pub const fn new(family: CodeFamily, year: u16) -> Self {
        Self { family, year }
    }

    /// The full designation, e.g. "AISC 360-16", "EN 1993-1-1:2005".
    pub fn label(self) -> String {
        self.to_string()
    }

    /// Edition folder name in `data/codes/<family>/` ("2005").
    pub fn data_folder(self) -> String {
        self.year.to_string()
    }
}

impl fmt::Display for CodeEdition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.family.short_year() {
            write!(f, "{}-{:02}", self.family.designation(), self.year % 100)
        } else {
            write!(f, "{}:{}", self.family.designation(), self.year)
        }
    }
}

impl FromStr for CodeEdition {
    type Err = String;

    /// Parses a designation such as "AISC 360-16", "ACI 318-19",
    /// "EN 1993-1-1:2005" (surrounding spaces ignored).
    fn from_str(s: &str) -> Result<Self, String> {
        let s = s.trim();
        let bad = || format!("unknown design code edition \"{s}\"");
        for family in CodeFamily::ALL {
            let Some(rest) = s.strip_prefix(family.designation()) else { continue };
            let digits = if family.short_year() { rest.strip_prefix('-') } else { rest.strip_prefix(':') };
            let Some(digits) = digits else { continue };
            let ok = digits.chars().all(|c| c.is_ascii_digit());
            let year = match (family.short_year(), digits.len()) {
                (true, 2) if ok => 2000 + digits.parse::<u16>().map_err(|_| bad())?,
                (false, 4) if ok => digits.parse::<u16>().map_err(|_| bad())?,
                _ => return Err(bad()),
            };
            return Ok(Self { family, year });
        }
        Err(bad())
    }
}

impl Serialize for CodeEdition {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for CodeEdition {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// Identifier of a set of nationally determined parameters of a Eurocode
/// edition: "recommended" or a National Annex by lower-case country code
/// (e.g. "gb", "de"). It names the data file
/// `data/codes/<family>/<edition>/<annex>.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AnnexId(pub String);

impl AnnexId {
    /// The values recommended in the NOTEs of the Eurocode itself.
    pub const RECOMMENDED: &'static str = "recommended";

    pub fn recommended() -> Self {
        Self(Self::RECOMMENDED.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_recommended(&self) -> bool {
        self.0 == Self::RECOMMENDED
    }
}

impl fmt::Display for AnnexId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a design is run to: a code edition and, for codes with nationally
/// determined parameters, the NDP set the values were taken from.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DesignStandard {
    pub edition: CodeEdition,
    /// NDP set of a Eurocode; `None` for codes without NDPs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ndp: Option<AnnexId>,
}

impl DesignStandard {
    /// The edition with its default NDP set (recommended values for a
    /// Eurocode, none otherwise).
    pub fn of(edition: CodeEdition) -> Self {
        Self { edition, ndp: edition.family.has_ndps().then(AnnexId::recommended) }
    }

    /// The standard of designs saved before editions were selectable.
    pub fn legacy(family: CodeFamily) -> Self {
        Self::of(family.legacy_edition())
    }

    /// The full label, e.g. "AISC 360-16", "EN 1993-1-1:2005 + NDPs: recommended".
    pub fn label(&self) -> String {
        match &self.ndp {
            Some(a) => format!("{} + NDPs: {}", self.edition, crate::common::ndp::annex_label(self.edition, a)),
            None => self.edition.to_string(),
        }
    }
}

impl fmt::Display for DesignStandard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label())
    }
}

/// A clause of a trace qualified by the edition it belongs to. Clause tags in
/// trace steps are short ("F2-1", "6.3.2.2" or "EN 1992-1-1 6.2.2"); the
/// trace carries the edition ([`crate::common::trace::CheckTrace::edition`])
/// and this joins them: "AISC 360-16 F2-1", "EN 1992-1-1:2004 6.2.2".
/// A tag that cites another document ("EN 1993-1-5 4.4") is kept as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClauseRef<'a> {
    pub edition: CodeEdition,
    pub clause: &'a str,
}

impl ClauseRef<'_> {
    /// The clause without a leading designation of its own code.
    pub fn bare(&self) -> &str {
        let edition = self.edition.to_string();
        let c = self.clause.trim();
        c.strip_prefix(edition.as_str())
            .or_else(|| c.strip_prefix(self.edition.family.designation()))
            .map(str::trim_start)
            .unwrap_or(c)
    }

    /// True when the tag cites a different document (kept unqualified).
    pub fn is_foreign(&self) -> bool {
        let bare = self.bare();
        bare == self.clause.trim() && ["EN ", "AISC ", "ACI ", "ASCE ", "CEN/TS "].iter().any(|p| bare.starts_with(p))
    }
}

impl fmt::Display for ClauseRef<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_foreign() {
            f.write_str(self.clause.trim())
        } else {
            write!(f, "{} {}", self.edition, self.bare())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn designations_round_trip() {
        for (e, text) in [
            (CodeEdition::AISC_360_16, "AISC 360-16"),
            (CodeEdition::AISC_360_22, "AISC 360-22"),
            (CodeEdition::ACI_318_19, "ACI 318-19"),
            (CodeEdition::EN_1993_1_1_2005, "EN 1993-1-1:2005"),
            (CodeEdition::EN_1992_1_1_2004, "EN 1992-1-1:2004"),
            (CodeEdition::EN_1992_1_1_2023, "EN 1992-1-1:2023"),
        ] {
            assert_eq!(e.to_string(), text);
            assert_eq!(text.parse::<CodeEdition>(), Ok(e));
            let json = serde_json::to_string(&e).unwrap();
            assert_eq!(json, format!("\"{text}\""));
            assert_eq!(serde_json::from_str::<CodeEdition>(&json).unwrap(), e);
        }
        for bad in ["AISC 360", "AISC 360-2016", "EN 1993-1-1:05", "EN 1993-1-1-2005", "SBC 301-2018", "ACI 318-1x", ""] {
            assert!(bad.parse::<CodeEdition>().is_err(), "{bad}");
        }
    }

    #[test]
    fn standard_labels_and_clause_refs() {
        assert_eq!(DesignStandard::legacy(CodeFamily::Aisc360).label(), "AISC 360-16");
        assert_eq!(DesignStandard::legacy(CodeFamily::En1993_1_1).label(), "EN 1993-1-1:2005 + NDPs: recommended");
        assert_eq!(DesignStandard::legacy(CodeFamily::En1992_1_1).label(), "EN 1992-1-1:2004 + NDPs: recommended");
        let r = |e, c| ClauseRef { edition: e, clause: c }.to_string();
        assert_eq!(r(CodeEdition::AISC_360_16, "F2-1"), "AISC 360-16 F2-1");
        assert_eq!(r(CodeEdition::ACI_318_19, "ACI 318-19 22.5.5.1"), "ACI 318-19 22.5.5.1");
        assert_eq!(r(CodeEdition::EN_1992_1_1_2004, "EN 1992-1-1 6.2.2"), "EN 1992-1-1:2004 6.2.2");
        assert_eq!(r(CodeEdition::EN_1993_1_1_2005, "6.3.2.2"), "EN 1993-1-1:2005 6.3.2.2");
        assert_eq!(r(CodeEdition::EN_1993_1_1_2005, "EN 1993-1-5 4.4"), "EN 1993-1-5 4.4");
    }
}
