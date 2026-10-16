//! The registry of implemented design-code editions, through which the
//! dispatch ([`crate::common::dispatch`]) finds the implementation of the
//! edition selected in the design settings, and the data on editions that
//! newer ones have superseded.
//!
//! Each code module registers its edition with a [`Registration`]
//! (`steel::aisc360::REGISTRATION`, …). A new edition of a code is added
//! alongside the old one (decision 0004): a new module with its own
//! registration, listed in [`REGISTRY`]; nothing else in the dispatch changes.

use crate::common::dispatch::{ConcreteResults, SteelCheckResults, Traces};
use crate::common::edition::{CodeEdition, CodeFamily};
use crate::common::settings::SteelDesignSettings;
use crate::common::status::EnvelopeSide;
use crate::common::trace::CheckTrace;
use crate::concrete::aci318::params::ConcreteDesignSettings;
use keystone_core::{FrameId, Model, ResultSource};
use keystone_solver::AnalysisResults;

/// Entry points of a steel code edition.
#[derive(Debug, Clone, Copy)]
pub struct SteelEngine {
    /// Checks every steel frame (member sets as one member), members in
    /// parallel, in the order of the frames.
    pub check_model: fn(&Model, &AnalysisResults, &[ResultSource], &SteelDesignSettings, Traces) -> SteelCheckResults,
    /// Checks one frame (its whole member set when it is in one); a one-member result.
    pub check_frame: fn(&Model, FrameId, &AnalysisResults, &[ResultSource], &SteelDesignSettings, Traces) -> SteelCheckResults,
    /// The check record of a frame at one output station.
    #[allow(clippy::type_complexity)]
    pub trace_at: fn(&Model, FrameId, &AnalysisResults, ResultSource, EnvelopeSide, usize, &SteelDesignSettings) -> Option<CheckTrace>,
}

/// Entry points of a concrete code edition.
#[derive(Debug, Clone, Copy)]
pub struct ConcreteEngine {
    /// Designs every concrete frame, members in parallel, in the order of the frames.
    pub design_model: fn(&Model, &AnalysisResults, &[ResultSource], &ConcreteDesignSettings, Traces) -> ConcreteResults,
    /// Designs one frame; a one-member result.
    pub design_frame: fn(&Model, FrameId, &AnalysisResults, &[ResultSource], &ConcreteDesignSettings, Traces) -> ConcreteResults,
    /// The design record of a frame at one output station.
    #[allow(clippy::type_complexity)]
    pub trace_at: fn(&Model, FrameId, &AnalysisResults, ResultSource, EnvelopeSide, usize, &ConcreteDesignSettings) -> Option<CheckTrace>,
}

/// The implementation of an edition.
#[derive(Debug, Clone, Copy)]
pub enum Engine {
    Steel(SteelEngine),
    Concrete(ConcreteEngine),
}

/// An implemented edition.
#[derive(Debug, Clone, Copy)]
pub struct Registration {
    pub edition: CodeEdition,
    /// Full title of the standard, e.g. "ANSI/AISC 360-16 Specification for
    /// Structural Steel Buildings".
    pub title: &'static str,
    pub engine: Engine,
}

/// Every implemented edition. A family's editions are listed oldest first.
pub static REGISTRY: [Registration; 5] = [
    crate::steel::aisc360::REGISTRATION,
    crate::steel::aisc360_22::REGISTRATION,
    crate::steel::en1993::REGISTRATION,
    crate::concrete::aci318::REGISTRATION,
    crate::concrete::en1992::REGISTRATION,
];

/// The registration of an edition, when Keystone implements it.
pub fn registration(edition: CodeEdition) -> Option<&'static Registration> {
    REGISTRY.iter().find(|r| r.edition == edition)
}

pub fn is_registered(edition: CodeEdition) -> bool {
    registration(edition).is_some()
}

/// The implemented editions of a family, oldest first.
pub fn editions_of(family: CodeFamily) -> impl Iterator<Item = CodeEdition> {
    REGISTRY.iter().filter(move |r| r.edition.family == family).map(|r| r.edition)
}

/// The steel implementation of an edition.
pub fn steel_engine(edition: CodeEdition) -> Option<&'static SteelEngine> {
    match &registration(edition)?.engine {
        Engine::Steel(e) => Some(e),
        Engine::Concrete(_) => None,
    }
}

/// The concrete implementation of an edition.
pub fn concrete_engine(edition: CodeEdition) -> Option<&'static ConcreteEngine> {
    match &registration(edition)?.engine {
        Engine::Concrete(e) => Some(e),
        Engine::Steel(_) => None,
    }
}

// ---------------------------------------------------------------------------
// Superseded editions
// ---------------------------------------------------------------------------

/// An edition replaced by a newer one (data from `docs/research/verified-facts.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Supersession {
    pub edition: CodeEdition,
    pub by: CodeEdition,
    /// When the newer edition appeared, as text ("2022", "22 January 2025").
    pub published: &'static str,
    /// Date of withdrawal of the older edition (ISO 8601), when one is set.
    pub withdrawn: Option<&'static str>,
}

/// Editions with a newer edition published. Withdrawal of the first-generation
/// Eurocodes: 30 March 2028 for all parts (JRC, CEN/TC 250).
pub const SUPERSEDED: &[Supersession] = &[
    Supersession { edition: CodeEdition::AISC_360_16, by: CodeEdition::AISC_360_22, published: "2022", withdrawn: None },
    Supersession { edition: CodeEdition::ACI_318_19, by: CodeEdition::ACI_318_25, published: "22 January 2025", withdrawn: None },
    Supersession {
        edition: CodeEdition::EN_1993_1_1_2005,
        by: CodeEdition::EN_1993_1_1_2022,
        published: "2022",
        withdrawn: Some("2028-03-30"),
    },
    Supersession {
        edition: CodeEdition::EN_1992_1_1_2004,
        by: CodeEdition::EN_1992_1_1_2023,
        published: "2023",
        withdrawn: Some("2028-03-30"),
    },
];

/// The newer edition that superseded `edition`, if any.
pub fn superseded(edition: CodeEdition) -> Option<&'static Supersession> {
    SUPERSEDED.iter().find(|s| s.edition == edition)
}

/// A non-blocking note that a selected edition has been superseded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditionWarning {
    pub edition: CodeEdition,
    pub superseded_by: CodeEdition,
    pub withdrawn: Option<&'static str>,
    /// One or two sentences for the user.
    pub message: String,
}

/// "2028-03-30" as "30 March 2028".
fn long_date(iso: &str) -> String {
    const MONTHS: [&str; 12] =
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let parts: Vec<&str> = iso.split('-').collect();
    match parts.as_slice() {
        [y, m, d] => match (m.parse::<usize>(), d.parse::<u32>()) {
            (Ok(m @ 1..=12), Ok(d)) => format!("{d} {} {y}", MONTHS[m - 1]),
            _ => iso.to_string(),
        },
        _ => iso.to_string(),
    }
}

impl Supersession {
    pub fn warning(&self) -> EditionWarning {
        let mut message = format!("{} has been superseded by {} ({}).", self.edition, self.by, self.published);
        if let Some(w) = self.withdrawn {
            message.push_str(&format!(" It is withdrawn on {}.", long_date(w)));
        }
        if is_registered(self.by) {
            message.push_str(&format!(" {} is available: select it as the edition.", self.by));
        } else {
            message.push_str(&format!(" Keystone does not implement {} yet.", self.by));
        }
        message.push_str(" Use this edition where the building code or the project specification calls for it.");
        EditionWarning { edition: self.edition, superseded_by: self.by, withdrawn: self.withdrawn, message }
    }
}

/// Warnings for the superseded editions among `editions` (each edition once, in order).
pub fn edition_warnings(editions: impl IntoIterator<Item = CodeEdition>) -> Vec<EditionWarning> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for e in editions {
        if seen.contains(&e) {
            continue;
        }
        seen.push(e);
        if let Some(s) = superseded(e) {
            out.push(s.warning());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_round_trip() {
        // Every registered edition parses back from its designation and is found again.
        for r in &REGISTRY {
            let text = r.edition.to_string();
            let back: CodeEdition = text.parse().unwrap();
            assert_eq!(back, r.edition);
            assert_eq!(registration(back).unwrap().edition, r.edition);
            assert!(!r.title.is_empty());
            match r.engine {
                Engine::Steel(_) => assert_eq!(r.edition.family.material(), keystone_core::MaterialKind::Steel),
                Engine::Concrete(_) => assert_eq!(r.edition.family.material(), keystone_core::MaterialKind::Concrete),
            }
        }
        // Each family's legacy edition is implemented (old files load as it),
        // and listed first.
        for f in CodeFamily::ALL {
            assert!(is_registered(f.legacy_edition()), "{f:?}");
            assert_eq!(editions_of(f).next(), Some(f.legacy_edition()));
        }
        // AISC 360-22 beside AISC 360-16; one edition of the other codes.
        assert_eq!(editions_of(CodeFamily::Aisc360).collect::<Vec<_>>(), [CodeEdition::AISC_360_16, CodeEdition::AISC_360_22]);
        for f in [CodeFamily::Aci318, CodeFamily::En1993_1_1, CodeFamily::En1992_1_1] {
            assert_eq!(editions_of(f).count(), 1, "{f:?}");
        }
        assert!(steel_engine(CodeEdition::AISC_360_16).is_some() && steel_engine(CodeEdition::ACI_318_19).is_none());
        assert!(steel_engine(CodeEdition::AISC_360_22).is_some());
        assert!(concrete_engine(CodeEdition::EN_1992_1_1_2004).is_some() && concrete_engine(CodeEdition::EN_1993_1_1_2005).is_none());
        assert!(!is_registered(CodeEdition::ACI_318_25) && !is_registered(CodeEdition::EN_1993_1_1_2022));
        let mut editions: Vec<_> = REGISTRY.iter().map(|r| r.edition).collect();
        editions.dedup();
        assert_eq!(editions.len(), REGISTRY.len(), "each edition is registered once");
    }

    #[test]
    fn superseded_edition_warnings() {
        let w = edition_warnings([CodeEdition::AISC_360_16, CodeEdition::EN_1993_1_1_2005, CodeEdition::AISC_360_16]);
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].superseded_by, CodeEdition::AISC_360_22);
        assert!(w[0].message.starts_with("AISC 360-16 has been superseded by AISC 360-22 (2022)."), "{}", w[0].message);
        // AISC 360-22 is implemented, so the note on 360-16 points to it.
        assert!(w[0].message.contains("AISC 360-22 is available: select it as the edition."), "{}", w[0].message);
        assert!(w[1].message.contains("does not implement EN 1993-1-1:2022"), "{}", w[1].message);
        assert_eq!(w[1].withdrawn, Some("2028-03-30"));
        assert!(w[1].message.contains("EN 1993-1-1:2022") && w[1].message.contains("withdrawn on 30 March 2028"), "{}", w[1].message);
        let aci = edition_warnings([CodeEdition::ACI_318_19]);
        assert!(aci[0].message.contains("ACI 318-25 (22 January 2025)"));
        let ec2 = edition_warnings([CodeEdition::EN_1992_1_1_2004]);
        assert_eq!(ec2[0].superseded_by, CodeEdition::EN_1992_1_1_2023);
        // Newer editions are not superseded.
        assert!(edition_warnings([CodeEdition::AISC_360_22, CodeEdition::EN_1992_1_1_2023]).is_empty());
        // Every implemented edition except AISC 360-22 has a newer one.
        for r in &REGISTRY {
            assert_eq!(superseded(r.edition).is_some(), r.edition != CodeEdition::AISC_360_22, "{}", r.edition);
        }
        assert_eq!(long_date("2028-03-30"), "30 March 2028");
    }
}
