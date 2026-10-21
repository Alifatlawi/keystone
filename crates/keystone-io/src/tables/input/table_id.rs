//! The tables of the editor: input tables, result tables and their tab groups.

/// Result tables (read-only, built with `keystone_io::tables`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResultTable {
    JointDisplacements,
    JointReactions,
    BaseReactions,
    FrameForces,
    AreaForces,
    ModalPeriods,
    ModalParticipation,
    SpectrumModes,
    JointTimeHistories,
    /// Section cut forces (one row per cut, output case and step).
    SectionCuts,
    /// Storey shears, moments, drifts and stiffness.
    StoreyResults,
    /// Storey masses, centres of mass and rigidity.
    StoreyProperties,
    /// Result lines: integral, mean, max and min per line and output case.
    ResultLines,
    /// Steel and concrete design results (one row per designed member).
    Design,
}

impl ResultTable {
    pub const ALL: [ResultTable; 14] = [
        Self::JointDisplacements,
        Self::JointReactions,
        Self::BaseReactions,
        Self::FrameForces,
        Self::AreaForces,
        Self::ModalPeriods,
        Self::ModalParticipation,
        Self::SpectrumModes,
        Self::JointTimeHistories,
        Self::SectionCuts,
        Self::StoreyResults,
        Self::StoreyProperties,
        Self::ResultLines,
        Self::Design,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::JointDisplacements => "Displacements",
            Self::JointReactions => "Reactions",
            Self::BaseReactions => "Base reactions",
            Self::FrameForces => "Frame forces",
            Self::AreaForces => "Area forces",
            Self::ModalPeriods => "Modal periods",
            Self::ModalParticipation => "Mass participation",
            Self::SpectrumModes => "Spectrum accelerations",
            Self::JointTimeHistories => "Time histories",
            Self::SectionCuts => "Section cuts",
            Self::StoreyResults => "Storey results",
            Self::StoreyProperties => "Storey mass and rigidity",
            Self::ResultLines => "Result lines",
            Self::Design => "Design",
        }
    }

    /// The short, stable name of the table in table sets, files and the
    /// command line ("frame-forces").
    pub fn key(self) -> &'static str {
        match self {
            Self::JointDisplacements => "displacements",
            Self::JointReactions => "reactions",
            Self::BaseReactions => "base-reactions",
            Self::FrameForces => "frame-forces",
            Self::AreaForces => "area-forces",
            Self::ModalPeriods => "modal-periods",
            Self::ModalParticipation => "mass-participation",
            Self::SpectrumModes => "spectrum-accelerations",
            Self::JointTimeHistories => "time-histories",
            Self::SectionCuts => "section-cut-forces",
            Self::StoreyResults => "storey-results",
            Self::StoreyProperties => "storey-mass-rigidity",
            Self::ResultLines => "result-lines",
            Self::Design => "design",
        }
    }

    /// True when the table lists one output case at a time (the one shown).
    pub fn per_source(self) -> bool {
        matches!(
            self,
            Self::JointDisplacements
                | Self::JointReactions
                | Self::BaseReactions
                | Self::FrameForces
                | Self::AreaForces
        )
    }
}

/// One table of the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TableId {
    Joints,
    Frames,
    Areas,
    /// Line supports and line hinges on area edges (made in Assign › Area ›
    /// Area edges…; rows can be deleted here).
    AreaEdges,
    /// Member sets (frames designed as one member).
    MemberSets,
    /// Openings: corner joints, shape, areas cut (shown when the model has any).
    Openings,
    /// Groups: name, colour and members (edits keep the results).
    Groups,
    Materials,
    FrameSections,
    ShellSections,
    Patterns,
    JointLoads,
    FrameLoads,
    AreaLoads,
    /// Floor load areas: corners, distribution, span and loads (edits
    /// distribute them to the beams again in the same undo step).
    LoadAreas,
    /// Free loads (added in Assign › Free loads…; values, pattern, direction,
    /// rotation and comment are edited here).
    FreeLoads,
    Cases,
    Combos,
    /// Storeys (shown when the model has any; edits keep the results).
    Storeys,
    /// Section cuts (shown when the model has any; edits keep the results).
    SectionCuts,
    /// The seismic and wind load definitions (read-only: changed in their windows).
    GeneratedLoads,
    Result(ResultTable),
}

/// Groups of tables shown as the first row of tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Geometry,
    Properties,
    Loads,
    Results,
}

impl Category {
    pub const ALL: [Category; 4] = [Self::Geometry, Self::Properties, Self::Loads, Self::Results];

    pub fn title(self) -> &'static str {
        match self {
            Self::Geometry => "Geometry",
            Self::Properties => "Properties",
            Self::Loads => "Loads",
            Self::Results => "Results",
        }
    }

    /// The input tables of the category (results are listed by availability).
    pub fn tables(self) -> &'static [TableId] {
        use TableId::*;
        match self {
            Self::Geometry => &[Joints, Frames, Areas, Openings, AreaEdges, MemberSets, Groups, Storeys, SectionCuts],
            Self::Properties => &[Materials, FrameSections, ShellSections],
            Self::Loads => &[Patterns, JointLoads, FrameLoads, AreaLoads, LoadAreas, FreeLoads, Cases, Combos, GeneratedLoads],
            Self::Results => &[],
        }
    }
}

impl TableId {
    /// Every input table, in the order of the editor's tabs.
    pub const INPUT: [TableId; 21] = [
        Self::Joints,
        Self::Frames,
        Self::Areas,
        Self::Openings,
        Self::AreaEdges,
        Self::MemberSets,
        Self::Groups,
        Self::Storeys,
        Self::SectionCuts,
        Self::Materials,
        Self::FrameSections,
        Self::ShellSections,
        Self::Patterns,
        Self::JointLoads,
        Self::FrameLoads,
        Self::AreaLoads,
        Self::LoadAreas,
        Self::FreeLoads,
        Self::Cases,
        Self::Combos,
        Self::GeneratedLoads,
    ];

    /// Every table: the input tables, then the result tables.
    pub fn all() -> impl Iterator<Item = TableId> {
        Self::INPUT.into_iter().chain(ResultTable::ALL.into_iter().map(Self::Result))
    }

    /// The short, stable name of the table in table sets, files and the
    /// command line ("joint-loads"). Titles may change; keys do not.
    pub fn key(self) -> &'static str {
        match self {
            Self::Joints => "joints",
            Self::Frames => "frames",
            Self::Areas => "areas",
            Self::AreaEdges => "area-edges",
            Self::MemberSets => "member-sets",
            Self::Openings => "openings",
            Self::Groups => "groups",
            Self::Materials => "materials",
            Self::FrameSections => "frame-sections",
            Self::ShellSections => "shell-sections",
            Self::Patterns => "load-patterns",
            Self::JointLoads => "joint-loads",
            Self::FrameLoads => "frame-loads",
            Self::AreaLoads => "area-loads",
            Self::LoadAreas => "floor-load-areas",
            Self::FreeLoads => "free-loads",
            Self::Cases => "load-cases",
            Self::Combos => "combinations",
            Self::Storeys => "storeys",
            Self::SectionCuts => "section-cuts",
            Self::GeneratedLoads => "seismic-wind-loads",
            Self::Result(r) => r.key(),
        }
    }

    /// The table with this key or title (case, spaces, `-` and `_` do not
    /// matter: "Frame sections", "frame_sections" and "frame-sections" all
    /// name the frame sections). Spreadsheet sheet names, which are cut at
    /// 31 characters, match too.
    pub fn from_key(text: &str) -> Option<TableId> {
        let norm = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
        let n = norm(text);
        if n.is_empty() {
            return None;
        }
        Self::all()
            .find(|t| norm(t.key()) == n || norm(t.sheet_name()) == n)
            .or_else(|| Self::all().find(|t| norm(t.title()) == n))
    }

    /// The table's name as a spreadsheet sheet or file name: its title,
    /// unique among all tables and at most 31 characters (Excel's limit).
    pub fn sheet_name(self) -> &'static str {
        match self {
            Self::Result(ResultTable::SectionCuts) => "Section cut forces",
            t => t.title(),
        }
    }

    /// Rows are model objects with a stable identifier (the arena id): the
    /// tables export an "ID" column, and imports and pastes that carry it
    /// update the object with that ID even when its name was changed.
    pub fn has_ids(self) -> bool {
        matches!(
            self,
            Self::Joints
                | Self::Frames
                | Self::Areas
                | Self::Openings
                | Self::MemberSets
                | Self::Groups
                | Self::Materials
                | Self::FrameSections
                | Self::ShellSections
                | Self::Patterns
                | Self::LoadAreas
                | Self::Cases
                | Self::Combos
                | Self::Storeys
                | Self::SectionCuts
        )
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Joints => "Joints",
            Self::Frames => "Frames",
            Self::Areas => "Areas",
            Self::AreaEdges => "Area edges",
            Self::MemberSets => "Member sets",
            Self::Openings => "Openings",
            Self::Groups => "Groups",
            Self::Materials => "Materials",
            Self::FrameSections => "Frame sections",
            Self::ShellSections => "Shell sections",
            Self::Patterns => "Load patterns",
            Self::JointLoads => "Joint loads",
            Self::FrameLoads => "Frame loads",
            Self::AreaLoads => "Area loads",
            Self::LoadAreas => "Floor load areas",
            Self::FreeLoads => "Free loads",
            Self::Cases => "Load cases",
            Self::Combos => "Combinations",
            Self::Storeys => "Storeys",
            Self::SectionCuts => "Section cuts",
            Self::GeneratedLoads => "Seismic and wind loads",
            Self::Result(r) => r.title(),
        }
    }

    pub fn category(self) -> Category {
        match self {
            Self::Joints | Self::Frames | Self::Areas | Self::Openings | Self::AreaEdges | Self::MemberSets | Self::Groups | Self::Storeys | Self::SectionCuts => {
                Category::Geometry
            }
            Self::Materials | Self::FrameSections | Self::ShellSections => Category::Properties,
            Self::Result(_) => Category::Results,
            _ => Category::Loads,
        }
    }

    pub fn is_result(self) -> bool {
        matches!(self, Self::Result(_))
    }

    /// Rows are the joints, frames, areas or openings themselves: the row
    /// selection is the object selection of the model windows.
    pub fn rows_are_objects(self) -> bool {
        matches!(self, Self::Joints | Self::Frames | Self::Areas | Self::Openings)
    }

    /// Rows can be added (button, or pasting unknown names).
    pub fn can_add(self) -> bool {
        !matches!(self, Self::Cases | Self::GeneratedLoads | Self::FreeLoads | Self::AreaEdges | Self::Result(_))
    }

    pub fn can_delete(self) -> bool {
        !self.is_result() && self != Self::GeneratedLoads
    }

    /// Offered as a tab: storeys, section cuts and generated loads only when
    /// the model has them (they are made in their define windows).
    pub fn is_shown(self, m: &keystone_core::Model) -> bool {
        match self {
            Self::Storeys => !m.storeys.is_empty(),
            Self::SectionCuts => !m.section_cuts.is_empty(),
            Self::GeneratedLoads => m.seismic.is_some() || m.wind.is_some(),
            Self::FreeLoads => !m.free_loads.is_empty(),
            Self::Openings => !m.openings.is_empty(),
            Self::AreaEdges => m.has_area_edges(),
            _ => true,
        }
    }

    /// Edits change nothing the analysis uses, so the results are kept.
    pub fn keeps_results(self) -> bool {
        matches!(self, Self::Storeys | Self::SectionCuts | Self::Groups)
    }

    /// Load tables are matched by pattern and object rather than by name.
    pub fn is_load(self) -> bool {
        matches!(self, Self::JointLoads | Self::FrameLoads | Self::AreaLoads)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_sheet_names_are_unique_and_found_again() {
        let all: Vec<TableId> = TableId::all().collect();
        assert_eq!(all.len(), TableId::INPUT.len() + ResultTable::ALL.len());
        for (k, t) in all.iter().enumerate() {
            assert!(t.sheet_name().chars().count() <= 31, "{t:?}");
            assert!(t.key().chars().all(|c| c.is_ascii_lowercase() || c == '-'), "{t:?}");
            for u in &all[k + 1..] {
                assert_ne!(t.key(), u.key());
                assert_ne!(t.sheet_name().to_lowercase(), u.sheet_name().to_lowercase());
            }
            assert_eq!(TableId::from_key(t.key()), Some(*t));
            assert_eq!(TableId::from_key(t.sheet_name()), Some(*t));
        }
        // Every input table of the editor's categories is listed once.
        let tabs: Vec<TableId> = Category::ALL.iter().flat_map(|c| c.tables()).copied().collect();
        assert_eq!(tabs.len(), TableId::INPUT.len());
        assert!(tabs.iter().all(|t| TableId::INPUT.contains(t)));
        assert_eq!(TableId::from_key("Frame_Sections"), Some(TableId::FrameSections));
        assert_eq!(TableId::from_key("section cuts"), Some(TableId::SectionCuts));
        assert_eq!(TableId::from_key("nonsense"), None);
        assert_eq!(TableId::from_key(""), None);
    }
}
