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
