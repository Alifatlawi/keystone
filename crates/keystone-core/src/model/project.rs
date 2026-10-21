//! Project information (the title block of reports) and the report
//! settings saved with the model.
//!
//! Both are optional parts of the model file: written only when set, so
//! models without them are saved byte for byte as before. The analysis
//! never reads them (editing them keeps the results).

use crate::ids::GroupId;
use crate::loads::ResultSource;
use serde::{Deserialize, Serialize};

/// Who and what the model is for: printed on the report cover, in the
/// page header and in the project information chapter. Every field is
/// free text (dates and revisions are written as the office writes them).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProjectInfo {
    /// Project name (the model's own title is [`crate::Model::title`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Project or job number.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub number: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub client: String,
    /// The engineer responsible for the calculation.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub engineer: String,
    /// The engineer who checked it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub checker: String,
    /// Date of the issue, as text.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
    /// Revision designator (A, B, P1, 01, …).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub revision: String,
    /// Remarks printed under the project data (scope, purpose of the
    /// revision, …); may span several lines.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

impl ProjectInfo {
    /// True when no field is filled in (the model then stores no project
    /// information at all).
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The fields with their labels, in the order of the window and the report.
    pub fn fields(&self) -> [(&'static str, &str); 8] {
        [
            ("Project", &self.name),
            ("Project number", &self.number),
            ("Client", &self.client),
            ("Engineer", &self.engineer),
            ("Checked by", &self.checker),
            ("Date", &self.date),
            ("Revision", &self.revision),
            ("Notes", &self.notes),
        ]
    }

    /// Every field with its label, mutable (for the editing window).
    pub fn fields_mut(&mut self) -> [(&'static str, &mut String); 8] {
        [
            ("Project", &mut self.name),
            ("Project number", &mut self.number),
            ("Client", &mut self.client),
            ("Engineer", &mut self.engineer),
            ("Checked by", &mut self.checker),
            ("Date", &mut self.date),
            ("Revision", &mut self.revision),
            ("Notes", &mut self.notes),
        ]
    }
}

/// Paper size of a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageSize {
    /// ISO A4, 210 × 297 mm.
    #[default]
    A4,
    /// US Letter, 8.5 × 11 in.
    Letter,
}

impl PageSize {
    pub const ALL: [PageSize; 2] = [PageSize::A4, PageSize::Letter];

    pub fn label(self) -> &'static str {
        match self {
            Self::A4 => "A4 (210 × 297 mm)",
            Self::Letter => "Letter (8.5 × 11 in)",
        }
    }

    /// Width and height in points (1/72 in), portrait.
    pub fn points(self) -> (f64, f64) {
        match self {
            Self::A4 => (595.276, 841.890),
            Self::Letter => (612.0, 792.0),
        }
    }
}

/// A chapter of the report. The order of [`ChapterKind::ALL`] is the
/// default order of the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChapterKind {
    Cover,
    Contents,
    ProjectInfo,
    DesignBasis,
    ModelSummary,
    Materials,
    Sections,
    Supports,
    LoadPatterns,
    LoadCases,
    Combinations,
    AnalysisSummary,
    Reactions,
    Displacements,
    MemberForces,
    /// Deformed shapes and moment diagrams of chosen cases (drawings).
    ResultDiagrams,
    Modal,
    /// The code compliance record (irregularities, θ, drift, spectrum
    /// scaling, Σ checks).
    Compliance,
    SteelDesign,
    ConcreteDesign,
    /// Calculation records of members: inputs, formulas with clauses, results.
    CheckSheets,
}

impl ChapterKind {
    pub const ALL: [ChapterKind; 21] = [
        Self::Cover,
        Self::Contents,
        Self::ProjectInfo,
        Self::DesignBasis,
        Self::ModelSummary,
        Self::Materials,
        Self::Sections,
        Self::Supports,
        Self::LoadPatterns,
        Self::LoadCases,
        Self::Combinations,
        Self::AnalysisSummary,
        Self::Reactions,
        Self::Displacements,
        Self::MemberForces,
        Self::ResultDiagrams,
        Self::Modal,
        Self::Compliance,
        Self::SteelDesign,
        Self::ConcreteDesign,
        Self::CheckSheets,
    ];

    /// The chapter title printed in the report.
    pub fn label(self) -> &'static str {
        match self {
            Self::Cover => "Cover page",
            Self::Contents => "Contents",
            Self::ProjectInfo => "Project information",
            Self::DesignBasis => "Design basis",
            Self::ModelSummary => "Model summary",
            Self::Materials => "Materials",
            Self::Sections => "Sections",
            Self::Supports => "Supports",
            Self::LoadPatterns => "Load patterns and loads",
            Self::LoadCases => "Load cases",
            Self::Combinations => "Load combinations",
            Self::AnalysisSummary => "Analysis results summary",
            Self::Reactions => "Support reactions",
            Self::Displacements => "Joint displacements",
            Self::MemberForces => "Member forces",
            Self::ResultDiagrams => "Result diagrams",
            Self::Modal => "Modal results",
            Self::Compliance => "Code compliance",
            Self::SteelDesign => "Steel design",
            Self::ConcreteDesign => "Concrete design",
            Self::CheckSheets => "Check sheets",
        }
    }

    /// The part of the report tree the chapter belongs to.
    pub fn part(self) -> ReportPart {
        match self {
            Self::Cover | Self::Contents | Self::ProjectInfo | Self::DesignBasis => ReportPart::Front,
            Self::ModelSummary | Self::Materials | Self::Sections | Self::Supports => ReportPart::Model,
            Self::LoadPatterns | Self::LoadCases | Self::Combinations => ReportPart::Loads,
            Self::AnalysisSummary | Self::Reactions | Self::Displacements | Self::MemberForces | Self::ResultDiagrams | Self::Modal => {
                ReportPart::Results
            }
            Self::Compliance => ReportPart::Checks,
            Self::SteelDesign | Self::ConcreteDesign | Self::CheckSheets => ReportPart::Design,
        }
    }

    /// The chapter prints analysis results, which can be limited to some
    /// load cases and combinations.
    pub fn uses_sources(self) -> bool {
        matches!(self, Self::AnalysisSummary | Self::Reactions | Self::Displacements | Self::MemberForces | Self::ResultDiagrams)
    }

    /// The chapter lists objects, which can be limited to a group.
    pub fn uses_group(self) -> bool {
        matches!(
            self,
            Self::Supports
                | Self::Reactions
                | Self::Displacements
                | Self::MemberForces
                | Self::SteelDesign
                | Self::ConcreteDesign
                | Self::CheckSheets
        )
    }

    /// The chapter can print its full result table (every object and
    /// station) after the extremes.
    pub fn has_full_tables(self) -> bool {
        matches!(self, Self::Reactions | Self::Displacements | Self::MemberForces)
    }

    /// The chapter is part of the report unless it is switched off
    /// (the full tables of results are long and off by default, the
    /// chapters themselves are on).
    pub fn included_by_default(self) -> bool {
        true
    }
}

/// The parts of the report tree (the folders of the report window).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ReportPart {
    Front,
    Model,
    Loads,
    Results,
    Checks,
    Design,
}

impl ReportPart {
    pub const ALL: [ReportPart; 6] = [Self::Front, Self::Model, Self::Loads, Self::Results, Self::Checks, Self::Design];

    pub fn label(self) -> &'static str {
        match self {
            Self::Front => "Front matter",
            Self::Model => "Model data",
            Self::Loads => "Loads",
            Self::Results => "Analysis results",
            Self::Checks => "Code checks",
            Self::Design => "Design",
        }
    }
}

fn yes() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// What one chapter prints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterSettings {
    pub kind: ChapterKind,
    /// The chapter is printed.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub include: bool,
    /// The load cases and combinations whose results are printed (`None`:
    /// every case and combination with results). Cases and combinations
    /// deleted since are skipped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sources: Option<Vec<ResultSource>>,
    /// Only the objects of this group are printed (`None`: all objects;
    /// a deleted group prints all objects with a note).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<GroupId>,
    /// Print the full table (every object, every case) after the extremes.
    #[serde(default, skip_serializing_if = "is_false")]
    pub full_tables: bool,
}

impl ChapterSettings {
    pub fn new(kind: ChapterKind) -> Self {
        Self { kind, include: kind.included_by_default(), sources: None, group: None, full_tables: false }
    }
}

/// The report of the model: paper and the chapters with their options.
/// Saved with the model when set (File › Report… › Apply).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportSettings {
    #[serde(default)]
    pub page: PageSize,
    #[serde(default, skip_serializing_if = "is_false")]
    pub landscape: bool,
    /// Every chapter once, in report order.
    #[serde(default, deserialize_with = "known_chapters")]
    pub chapters: Vec<ChapterSettings>,
}

/// Reads the chapter list, skipping chapters this version does not know
/// (written by a newer version), so such a file still opens.
fn known_chapters<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<ChapterSettings>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Entry {
        Known(ChapterSettings),
        Unknown(serde::de::IgnoredAny),
    }
    let entries = Vec::<Entry>::deserialize(d)?;
    Ok(entries
        .into_iter()
        .filter_map(|e| match e {
            Entry::Known(c) => Some(c),
            Entry::Unknown(_) => None,
        })
        .collect())
}

impl Default for ReportSettings {
    fn default() -> Self {
        Self::defaults(true)
    }
}

impl ReportSettings {
    /// The default report: every chapter in the default order, A4 for
    /// metric models and Letter otherwise.
    pub fn defaults(metric: bool) -> Self {
        Self {
            page: if metric { PageSize::A4 } else { PageSize::Letter },
            landscape: false,
            chapters: ChapterKind::ALL.iter().map(|&k| ChapterSettings::new(k)).collect(),
        }
    }

    /// The settings with every chapter exactly once: duplicates dropped,
    /// chapters missing from an older file added with their defaults
    /// after the chapter that precedes them in the default order.
    pub fn normalized(&self) -> Self {
        let mut out = Self { page: self.page, landscape: self.landscape, chapters: Vec::new() };
        for c in &self.chapters {
            if !out.chapters.iter().any(|o| o.kind == c.kind) {
                out.chapters.push(c.clone());
            }
        }
        for (i, &k) in ChapterKind::ALL.iter().enumerate() {
            if out.chapters.iter().any(|c| c.kind == k) {
                continue;
            }
            let after = ChapterKind::ALL[..i].iter().rev().find_map(|p| out.chapters.iter().position(|c| c.kind == *p));
            let at = after.map_or(0, |p| p + 1);
            out.chapters.insert(at, ChapterSettings::new(k));
        }
        out
    }

    /// The settings of one chapter (its defaults when it is missing).
    pub fn chapter(&self, kind: ChapterKind) -> ChapterSettings {
        self.chapters.iter().find(|c| c.kind == kind).cloned().unwrap_or_else(|| ChapterSettings::new(kind))
    }

    pub fn chapter_mut(&mut self, kind: ChapterKind) -> &mut ChapterSettings {
        if let Some(i) = self.chapters.iter().position(|c| c.kind == kind) {
            return &mut self.chapters[i];
        }
        self.chapters.push(ChapterSettings::new(kind));
        self.chapters.last_mut().unwrap()
    }

    /// The chapter is printed.
    pub fn includes(&self, kind: ChapterKind) -> bool {
        self.chapter(kind).include
    }

    /// Page width and height in points, after the orientation.
    pub fn page_points(&self) -> (f64, f64) {
        let (w, h) = self.page.points();
        if self.landscape { (h, w) } else { (w, h) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalized_adds_missing_chapters_in_place_and_drops_duplicates() {
        let mut s = ReportSettings::defaults(true);
        s.chapters.retain(|c| c.kind != ChapterKind::Materials);
        s.chapters.swap(0, 2);
        s.chapters.push(ChapterSettings { include: false, ..ChapterSettings::new(ChapterKind::Cover) });
        let n = s.normalized();
        assert_eq!(n.chapters.len(), ChapterKind::ALL.len());
        let at = |k| n.chapters.iter().position(|c| c.kind == k).unwrap();
        assert_eq!(at(ChapterKind::Materials), at(ChapterKind::ModelSummary) + 1);
        // The first occurrence wins; the user's order is kept.
        assert!(n.includes(ChapterKind::Cover));
        assert_eq!(n.chapters[0].kind, ChapterKind::ProjectInfo);
    }

    #[test]
    fn empty_project_info_and_chapter_defaults_write_nothing() {
        let p = ProjectInfo::default();
        assert!(p.is_empty());
        assert_eq!(serde_json::to_string(&p).unwrap(), "{}");
        let c = ChapterSettings::new(ChapterKind::Reactions);
        assert_eq!(serde_json::to_string(&c).unwrap(), r#"{"kind":"reactions"}"#);
        let back: ChapterSettings = serde_json::from_str(r#"{"kind":"reactions"}"#).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn chapters_from_a_newer_version_are_skipped() {
        let s: ReportSettings = serde_json::from_str(
            r#"{"page":"a4","chapters":[{"kind":"cover"},{"kind":"punching_shear","include":false},{"kind":"reactions","full_tables":true}]}"#,
        )
        .unwrap();
        let kinds: Vec<_> = s.chapters.iter().map(|c| c.kind).collect();
        assert_eq!(kinds, [ChapterKind::Cover, ChapterKind::Reactions]);
        assert!(s.chapters[1].full_tables);
    }

    #[test]
    fn a_report_of_an_earlier_version_gets_the_new_chapters_in_place() {
        // Written before the compliance, check sheet and diagram chapters existed.
        let s: ReportSettings = serde_json::from_str(
            r#"{"page":"a4","chapters":[{"kind":"cover"},{"kind":"member_forces"},{"kind":"modal","include":false},{"kind":"steel_design"},{"kind":"concrete_design"}]}"#,
        )
        .unwrap();
        let n = s.normalized();
        let kinds: Vec<ChapterKind> = n.chapters.iter().map(|c| c.kind).collect();
        let at = |k| kinds.iter().position(|x| *x == k).unwrap();
        assert_eq!(at(ChapterKind::ResultDiagrams), at(ChapterKind::MemberForces) + 1);
        assert_eq!(at(ChapterKind::Compliance), at(ChapterKind::Modal) + 1);
        assert_eq!(at(ChapterKind::CheckSheets), at(ChapterKind::ConcreteDesign) + 1);
        assert!(!n.includes(ChapterKind::Modal) && n.includes(ChapterKind::Compliance));
        assert_eq!(serde_json::to_string(&ChapterSettings::new(ChapterKind::CheckSheets)).unwrap(), r#"{"kind":"check_sheets"}"#);
    }

    #[test]
    fn landscape_swaps_the_page() {
        let mut s = ReportSettings::defaults(false);
        assert_eq!(s.page, PageSize::Letter);
        assert_eq!(s.page_points(), (612.0, 792.0));
        s.landscape = true;
        assert_eq!(s.page_points(), (792.0, 612.0));
    }
}
