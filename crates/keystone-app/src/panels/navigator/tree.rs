//! The data tree: categories, classes, folders and items, and flattening it into rows.

use super::*;

/// Top-level folders of the data tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Structure,
    Properties,
    Loading,
    /// Storeys and section cuts (shown when the model has any).
    Building,
    Functions,
    Design,
    /// Groups and saved selections (shown when the model has any).
    Organisation,
}

impl Category {
    pub const ALL: [Category; 7] = [
        Category::Structure,
        Category::Properties,
        Category::Loading,
        Category::Building,
        Category::Functions,
        Category::Design,
        Category::Organisation,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Structure => "Structure",
            Category::Properties => "Properties",
            Category::Loading => "Load definitions",
            Category::Building => "Building",
            Category::Functions => "Functions",
            Category::Design => "Design",
            Category::Organisation => "Groups and selections",
        }
    }

    pub fn classes(self) -> &'static [Class] {
        match self {
            Category::Structure => &[Class::Joints, Class::Frames, Class::Areas, Class::Openings, Class::Supports, Class::Releases],
            Category::Properties => &[Class::Materials, Class::Sections, Class::ShellSections, Class::SupportTypes, Class::ReleaseTypes, Class::Diaphragms, Class::Constraints],
            Category::Loading => &[
                Class::Patterns,
                Class::Loads,
                Class::Cases,
                Class::Combos,
                Class::LoadAreas,
                Class::FreeLoads,
                Class::JointPatterns,
                Class::SeismicLoads,
                Class::WindLoads,
            ],
            Category::Building => &[Class::Storeys, Class::SectionCuts, Class::ResultLines],
            Category::Functions => &[Class::Spectra, Class::TimeFunctions],
            Category::Design => &[Class::SteelDesign, Class::ConcreteDesign, Class::MemberSets, Class::DesignOverwrites, Class::DesignUnsupported],
            Category::Organisation => &[Class::Groups, Class::SavedSelections],
        }
    }

    /// Shown in the tree: the organisation folder only when the model has
    /// groups or saved selections.
    pub fn is_shown(self, m: &Model) -> bool {
        match self {
            Category::Organisation => !m.groups.is_empty() || !m.selection_rules.is_empty(),
            Category::Building => !m.storeys.is_empty() || !m.section_cuts.is_empty() || !m.result_lines.is_empty(),
            _ => true,
        }
    }
}

/// Object classes of the data tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Class {
    Joints,
    Frames,
    Areas,
    /// Openings (shown when the model has any).
    Openings,
    Materials,
    Sections,
    ShellSections,
    /// Named support types (shown when the model has any).
    SupportTypes,
    /// Named release (member hinge) types (shown when the model has any).
    ReleaseTypes,
    Diaphragms,
    /// Joint constraints (body, diaphragm, plate, rod, beam, equal, local, weld).
    Constraints,
    Patterns,
    Cases,
    Combos,
    Spectra,
    TimeFunctions,
    /// Steel frames (designed by the steel design).
    SteelDesign,
    /// Concrete frames.
    ConcreteDesign,
    MemberSets,
    /// Frames with design overwrites.
    DesignOverwrites,
    /// Frames the design code does not cover (from the last design runs).
    DesignUnsupported,
    Groups,
    /// Saved rule-based selections.
    SavedSelections,
    /// Floor load areas (shown when the model has any).
    LoadAreas,
    /// Free loads (shown when the model has any).
    FreeLoads,
    /// Joint patterns (shown when the model has any).
    JointPatterns,
    /// The seismic load definition (shown when defined).
    SeismicLoads,
    /// The wind load definition (shown when defined).
    WindLoads,
    Storeys,
    SectionCuts,
    ResultLines,
    /// Supported joints by support type (restraints, springs).
    Supports,
    /// Frames with end releases, by release type.
    Releases,
    /// Loaded objects per load pattern.
    Loads,
}

impl Class {
    pub fn label(self) -> &'static str {
        match self {
            Class::Joints => "Joints",
            Class::Frames => "Frames",
            Class::Areas => "Areas",
            Class::Openings => "Openings",
            Class::Materials => "Materials",
            Class::Sections => "Frame sections",
            Class::ShellSections => "Shell sections",
            Class::SupportTypes => "Support types",
            Class::ReleaseTypes => "Release types (hinges)",
            Class::Diaphragms => "Diaphragms",
            Class::Constraints => "Joint constraints",
            Class::Patterns => "Load patterns",
            Class::Cases => "Load cases",
            Class::Combos => "Load combinations",
            Class::Spectra => "Spectrum functions",
            Class::TimeFunctions => "Time functions",
            Class::SteelDesign => "Steel design",
            Class::ConcreteDesign => "Concrete design",
            Class::MemberSets => "Member sets",
            Class::DesignOverwrites => "Frames with overwrites",
            Class::DesignUnsupported => "Not supported by the code",
            Class::Groups => "Groups",
            Class::SavedSelections => "Saved selections",
            Class::LoadAreas => "Floor load areas",
            Class::FreeLoads => "Free loads",
            Class::JointPatterns => "Joint patterns",
            Class::SeismicLoads => "Seismic loads",
            Class::WindLoads => "Wind loads",
            Class::Storeys => "Storeys",
            Class::SectionCuts => "Section cuts",
            Class::ResultLines => "Result lines",
            Class::Supports => "Supports",
            Class::Releases => "Member releases",
            Class::Loads => "Loads by pattern",
        }
    }

    /// Design nodes without children: a click selects their frames.
    pub fn is_design_node(self) -> bool {
        matches!(self, Class::SteelDesign | Class::ConcreteDesign | Class::DesignOverwrites | Class::DesignUnsupported)
    }

    pub(crate) fn icon(self) -> Icon {
        match self {
            Class::Joints => Icon::DrawJoint,
            Class::Frames => Icon::DrawFrame,
            Class::Areas => Icon::DrawArea,
            Class::Openings => Icon::DrawArea,
            Class::Materials => Icon::Materials,
            Class::Sections => Icon::FrameSections,
            Class::ShellSections => Icon::ShellSections,
            Class::SupportTypes => Icon::SupportPinned,
            Class::ReleaseTypes => Icon::DrawFrame,
            Class::Diaphragms => Icon::Diaphragm,
            Class::Constraints => Icon::Diaphragm,
            Class::Patterns => Icon::LoadPatterns,
            Class::Cases => Icon::LoadCases,
            Class::Combos => Icon::Combinations,
            Class::Spectra => Icon::Spectrum,
            Class::TimeFunctions => Icon::Deformed,
            Class::SteelDesign => Icon::FrameSections,
            Class::ConcreteDesign => Icon::Materials,
            Class::MemberSets => Icon::DrawFrame,
            Class::DesignOverwrites => Icon::Options,
            Class::DesignUnsupported => Icon::Help,
            Class::Groups => Icon::SelectAll,
            Class::SavedSelections => Icon::Select,
            Class::LoadAreas => Icon::DrawLoadArea,
            Class::FreeLoads => Icon::ForceDiagram,
            Class::JointPatterns => Icon::LoadPatterns,
            Class::SeismicLoads => Icon::Spectrum,
            Class::WindLoads => Icon::LoadPatterns,
            Class::Storeys => Icon::GridUp,
            Class::SectionCuts => Icon::Divide,
            Class::ResultLines => Icon::ForceDiagram,
            Class::Supports => Icon::SupportFixed,
            Class::Releases => Icon::SupportFree,
            Class::Loads => Icon::ForceDiagram,
        }
    }

    /// Shown in the tree: floor load areas, seismic and wind loads, supports,
    /// releases and loads only when the model has them.
    pub fn is_shown(self, m: &Model) -> bool {
        match self {
            Class::Supports => m.joints.values().any(|j| support_key(j).is_some()),
            Class::Releases => m.frames.values().any(|f| release_key(f) != 0),
            Class::Loads => !m.joint_loads.is_empty() || !m.joint_displacements.is_empty() || !m.frame_loads.is_empty() || !m.area_loads.is_empty(),
            Class::LoadAreas => !m.load_areas.is_empty(),
            Class::Openings => !m.openings.is_empty(),
            Class::FreeLoads => !m.free_loads.is_empty(),
            Class::JointPatterns => !m.joint_patterns.is_empty(),
            Class::SeismicLoads => m.seismic.is_some(),
            Class::WindLoads => m.wind.is_some(),
            Class::SupportTypes => !m.support_types.is_empty(),
            Class::ReleaseTypes => !m.release_types.is_empty(),
            _ => true,
        }
    }

    /// Classes whose items a generator made: shown, edited in their window,
    /// never changed by hand in the tables.
    pub(crate) fn is_generated(self) -> bool {
        matches!(self, Class::SeismicLoads | Class::WindLoads)
    }

    pub(crate) fn is_geometry(self) -> bool {
        matches!(self, Class::Joints | Class::Frames | Class::Areas | Class::Openings)
    }

    /// Classes whose items cannot be deleted while something uses them.
    pub(crate) fn is_protected(self) -> bool {
        matches!(self, Class::Materials | Class::Sections | Class::ShellSections | Class::Spectra | Class::TimeFunctions)
    }

    pub(crate) fn len(self, m: &Model) -> usize {
        match self {
            Class::Joints => m.joints.len(),
            Class::Frames => m.frames.len(),
            Class::Areas => m.areas.len(),
            Class::Openings => m.openings.len(),
            Class::Materials => m.materials.len(),
            Class::Sections => m.sections.len(),
            Class::ShellSections => m.shell_sections.len(),
            Class::SupportTypes => m.support_types.len(),
            Class::ReleaseTypes => m.release_types.len(),
            Class::Diaphragms => m.diaphragms.len(),
            Class::Constraints => m.constraints.len(),
            Class::Patterns => m.patterns.len(),
            Class::Cases => m.cases.len(),
            Class::Combos => m.combos.len(),
            Class::Spectra => m.spectra.len(),
            Class::TimeFunctions => m.time_functions.len(),
            Class::SteelDesign => crate::design::member_count(m, crate::design::DesignKind::Steel),
            Class::ConcreteDesign => crate::design::member_count(m, crate::design::DesignKind::Concrete),
            Class::MemberSets => m.member_sets.len(),
            Class::Groups => m.groups.len(),
            Class::SavedSelections => m.selection_rules.len(),
            Class::LoadAreas => m.load_areas.len(),
            Class::FreeLoads => m.free_loads.len(),
            Class::JointPatterns => m.joint_patterns.len(),
            Class::SeismicLoads => usize::from(m.seismic.is_some()),
            Class::WindLoads => usize::from(m.wind.is_some()),
            Class::Storeys => m.storeys.len(),
            Class::SectionCuts => m.section_cuts.len(),
            Class::ResultLines => m.result_lines.len(),
            Class::Supports => m.joints.values().filter(|j| support_key(j).is_some()).count(),
            Class::Releases => m.frames.values().filter(|f| release_key(f) != 0).count(),
            Class::Loads => m.joint_loads.len() + m.joint_displacements.len() + m.frame_loads.len() + m.area_loads.len(),
            // Counted from the design state when drawn (see `row_text`).
            Class::DesignOverwrites | Class::DesignUnsupported => 0,
        }
    }
}

/// A folder of the data tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Node {
    Category(Category),
    Class(Class),
    /// Joints at one elevation (Z in millimetres).
    Level(i64),
    /// Frames with one section.
    FramesOf(SectionId),
    /// Areas with one shell section.
    AreasOf(ShellSectionId),
    /// Joints with one support type (see [`support_key`]).
    SupportsOf(u8),
    /// Frames with one release type (see [`release_key`]).
    ReleasesOf(u16),
    /// Objects loaded in one pattern.
    LoadsOf(PatternId),
}

/// One object of the data tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Item {
    Joint(JointId),
    Frame(FrameId),
    Area(AreaId),
    Opening(OpeningId),
    Material(MaterialId),
    Section(SectionId),
    ShellSection(ShellSectionId),
    SupportType(SupportTypeId),
    ReleaseType(ReleaseTypeId),
    Diaphragm(DiaphragmId),
    Constraint(ConstraintId),
    Pattern(PatternId),
    Case(CaseId),
    Combo(ComboId),
    Spectrum(SpectrumId),
    TimeFunction(TimeFunctionId),
    MemberSet(MemberSetId),
    Group(GroupId),
    SavedSelection(SelectionRuleId),
    LoadArea(LoadAreaId),
    /// A free load (its position in `Model::free_loads`).
    FreeLoad(usize),
    JointPattern(JointPatternId),
    /// The seismic load definition.
    Seismic,
    /// The wind load definition.
    Wind,
    Storey(StoreyId),
    SectionCut(SectionCutId),
    ResultLine(ResultLineId),
}

impl Item {
    pub fn class(self) -> Class {
        match self {
            Item::Joint(_) => Class::Joints,
            Item::Frame(_) => Class::Frames,
            Item::Area(_) => Class::Areas,
            Item::Opening(_) => Class::Openings,
            Item::Material(_) => Class::Materials,
            Item::Section(_) => Class::Sections,
            Item::ShellSection(_) => Class::ShellSections,
            Item::SupportType(_) => Class::SupportTypes,
            Item::ReleaseType(_) => Class::ReleaseTypes,
            Item::Diaphragm(_) => Class::Diaphragms,
            Item::Constraint(_) => Class::Constraints,
            Item::Pattern(_) => Class::Patterns,
            Item::Case(_) => Class::Cases,
            Item::Combo(_) => Class::Combos,
            Item::Spectrum(_) => Class::Spectra,
            Item::TimeFunction(_) => Class::TimeFunctions,
            Item::MemberSet(_) => Class::MemberSets,
            Item::Group(_) => Class::Groups,
            Item::SavedSelection(_) => Class::SavedSelections,
            Item::LoadArea(_) => Class::LoadAreas,
            Item::FreeLoad(_) => Class::FreeLoads,
            Item::JointPattern(_) => Class::JointPatterns,
            Item::Seismic => Class::SeismicLoads,
            Item::Wind => Class::WindLoads,
            Item::Storey(_) => Class::Storeys,
            Item::SectionCut(_) => Class::SectionCuts,
            Item::ResultLine(_) => Class::ResultLines,
        }
    }

    /// The object's name, or `None` when it no longer exists.
    pub fn name(self, m: &Model) -> Option<&str> {
        let name: &str = match self {
            Item::Joint(id) => &m.joints.get(id)?.name,
            Item::Frame(id) => &m.frames.get(id)?.name,
            Item::Area(id) => &m.areas.get(id)?.name,
            Item::Opening(id) => &m.openings.get(id)?.name,
            Item::Material(id) => &m.materials.get(id)?.name,
            Item::Section(id) => &m.sections.get(id)?.name,
            Item::ShellSection(id) => &m.shell_sections.get(id)?.name,
            Item::SupportType(id) => &m.support_types.get(id)?.name,
            Item::ReleaseType(id) => &m.release_types.get(id)?.name,
            Item::Diaphragm(id) => &m.diaphragms.get(id)?.name,
            Item::Constraint(id) => &m.constraints.get(id)?.name,
            Item::Pattern(id) => &m.patterns.get(id)?.name,
            Item::Case(id) => &m.cases.get(id)?.name,
            Item::Combo(id) => &m.combos.get(id)?.name,
            Item::Spectrum(id) => &m.spectra.get(id)?.name,
            Item::TimeFunction(id) => &m.time_functions.get(id)?.name,
            Item::MemberSet(id) => &m.member_sets.get(id)?.name,
            Item::Group(id) => &m.groups.get(id)?.name,
            Item::SavedSelection(id) => &m.selection_rules.get(id)?.name,
            Item::LoadArea(id) => &m.load_areas.get(id)?.name,
            // A free load is named by its comment, or its shape.
            Item::FreeLoad(k) => {
                let l = m.free_loads.get(k)?;
                if l.comment.is_empty() { l.shape.label() } else { &l.comment }
            }
            Item::JointPattern(id) => &m.joint_patterns.get(id)?.name,
            Item::Seismic => m.seismic.as_ref()?.code.label(),
            Item::Wind => m.wind.as_ref()?.code.label(),
            Item::Storey(id) => &m.storeys.get(id)?.name,
            Item::SectionCut(id) => &m.section_cuts.get(id)?.name,
            Item::ResultLine(id) => &m.result_lines.get(id)?.name,
        };
        Some(name)
    }

    /// Kind of object, used in accessible names ("Frame 12").
    pub(crate) fn noun(self) -> &'static str {
        match self {
            Item::Joint(_) => "Joint",
            Item::Frame(_) => "Frame",
            Item::Area(_) => "Area",
            Item::Opening(_) => "Opening",
            Item::Material(_) => "Material",
            Item::Section(_) => "Frame section",
            Item::ShellSection(_) => "Shell section",
            Item::SupportType(_) => "Support type",
            Item::ReleaseType(_) => "Release type",
            Item::Diaphragm(_) => "Diaphragm",
            Item::Constraint(_) => "Joint constraint",
            Item::Pattern(_) => "Load pattern",
            Item::Case(_) => "Load case",
            Item::Combo(_) => "Combination",
            Item::Spectrum(_) => "Spectrum function",
            Item::TimeFunction(_) => "Time function",
            Item::MemberSet(_) => "Member set",
            Item::Group(_) => "Group",
            Item::SavedSelection(_) => "Saved selection",
            Item::LoadArea(_) => "Floor load area",
            Item::FreeLoad(_) => "Free load",
            Item::JointPattern(_) => "Joint pattern",
            Item::Seismic => "Seismic loads",
            Item::Wind => "Wind loads",
            Item::Storey(_) => "Storey",
            Item::SectionCut(_) => "Section cut",
            Item::ResultLine(_) => "Result line",
        }
    }

    pub(crate) fn define_item(self) -> Option<DefineItem> {
        Some(match self {
            Item::Material(id) => DefineItem::Material(id),
            Item::Section(id) => DefineItem::Section(id),
            Item::ShellSection(id) => DefineItem::ShellSection(id),
            Item::Diaphragm(id) => DefineItem::Diaphragm(id),
            Item::Pattern(id) => DefineItem::Pattern(id),
            Item::Case(id) => DefineItem::Case(id),
            Item::Combo(id) => DefineItem::Combo(id),
            Item::Spectrum(id) => DefineItem::Spectrum(id),
            Item::TimeFunction(id) => DefineItem::TimeFunction(id),
            Item::Joint(_)
            | Item::Frame(_)
            | Item::Area(_)
            | Item::Opening(_)
            | Item::SupportType(_)
            | Item::ReleaseType(_)
            | Item::Constraint(_)
            | Item::MemberSet(_)
            | Item::Group(_)
            | Item::SavedSelection(_)
            | Item::LoadArea(_)
            | Item::FreeLoad(_)
            | Item::JointPattern(_)
            | Item::Seismic
            | Item::Wind
            | Item::Storey(_)
            | Item::SectionCut(_)
            | Item::ResultLine(_) => return None,
        })
    }
}

/// A folder or an object of the data tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Entry {
    Node(Node),
    Item(Item),
}

impl Entry {
    pub(crate) fn class(self) -> Option<Class> {
        match self {
            Entry::Node(Node::Category(_)) => None,
            Entry::Node(Node::Class(c)) => Some(c),
            Entry::Node(Node::Level(_)) => Some(Class::Joints),
            Entry::Node(Node::FramesOf(_)) => Some(Class::Frames),
            Entry::Node(Node::AreasOf(_)) => Some(Class::Areas),
            Entry::Node(Node::SupportsOf(_)) => Some(Class::Supports),
            Entry::Node(Node::ReleasesOf(_)) => Some(Class::Releases),
            Entry::Node(Node::LoadsOf(_)) => Some(Class::Loads),
            Entry::Item(i) => Some(i.class()),
        }
    }
}

/// One line of the flattened tree.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Row {
    pub(crate) depth: u8,
    pub(crate) entry: Entry,
    /// Children of a folder; users of a property (frames of a section, ...).
    pub(crate) count: u32,
}

/// Elevation key of a joint (millimetres).
pub(crate) fn level_key(z: f64) -> i64 {
    (z * 1000.0).round() as i64
}

type Groups = Vec<(Option<Node>, Vec<(Item, u32)>)>;

/// The objects of `class` grouped for the tree, keeping those whose name (or
/// group name) contains `needle` (lower case; empty keeps everything).
pub(crate) fn class_groups(m: &Model, class: Class, needle: &str) -> Groups {
    let hit = |name: &str| needle.is_empty() || name.to_lowercase().contains(needle);
    let flat = |items: Vec<(Item, u32)>| vec![(None, items)];
    match class {
        Class::Joints => {
            let mut by_level: BTreeMap<i64, Vec<(Item, u32)>> = BTreeMap::new();
            for (id, j) in m.joints.iter() {
                if hit(&j.name) {
                    by_level.entry(level_key(j.position[2])).or_default().push((Item::Joint(id), 0));
                }
            }
            by_level.into_iter().map(|(k, v)| (Some(Node::Level(k)), v)).collect()
        }
        Class::Frames => {
            let mut by_section: BTreeMap<SectionId, Vec<(Item, u32)>> = BTreeMap::new();
            let group_hit: HashMap<SectionId, bool> = m.sections.iter().map(|(id, s)| (id, hit(&s.name))).collect();
            for (id, f) in m.frames.iter() {
                if group_hit.get(&f.section).copied().unwrap_or(false) || hit(&f.name) {
                    by_section.entry(f.section).or_default().push((Item::Frame(id), 0));
                }
            }
            by_section.into_iter().map(|(k, v)| (Some(Node::FramesOf(k)), v)).collect()
        }
        Class::Areas => {
            let mut by_section: BTreeMap<ShellSectionId, Vec<(Item, u32)>> = BTreeMap::new();
            let group_hit: HashMap<ShellSectionId, bool> = m.shell_sections.iter().map(|(id, s)| (id, hit(&s.name))).collect();
            for (id, a) in m.areas.iter() {
                if group_hit.get(&a.section).copied().unwrap_or(false) || hit(&a.name) {
                    by_section.entry(a.section).or_default().push((Item::Area(id), 0));
                }
            }
            by_section.into_iter().map(|(k, v)| (Some(Node::AreasOf(k)), v)).collect()
        }
        Class::Materials => {
            let mut uses: HashMap<MaterialId, u32> = HashMap::new();
            for s in m.sections.values() {
                *uses.entry(s.material).or_default() += 1;
            }
            for s in m.shell_sections.values() {
                *uses.entry(s.material).or_default() += 1;
            }
            flat(m.materials.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::Material(id), uses.get(&id).copied().unwrap_or(0))).collect())
        }
        Class::Sections => {
            let mut uses: HashMap<SectionId, u32> = HashMap::new();
            for f in m.frames.values() {
                *uses.entry(f.section).or_default() += 1;
            }
            flat(m.sections.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::Section(id), uses.get(&id).copied().unwrap_or(0))).collect())
        }
        Class::ShellSections => {
            let mut uses: HashMap<ShellSectionId, u32> = HashMap::new();
            for a in m.areas.values() {
                *uses.entry(a.section).or_default() += 1;
            }
            flat(m.shell_sections.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::ShellSection(id), uses.get(&id).copied().unwrap_or(0))).collect())
        }
        Class::SupportTypes => {
            let uses = m.support_type_usage();
            let n = |id| uses.get(&id).map_or(0, |v: &Vec<JointId>| v.len() as u32);
            flat(m.support_types.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::SupportType(id), n(id))).collect())
        }
        Class::ReleaseTypes => {
            let uses = m.release_type_usage();
            let n = |id| uses.get(&id).map_or(0, |v: &Vec<FrameId>| v.len() as u32);
            flat(m.release_types.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::ReleaseType(id), n(id))).collect())
        }
        Class::Diaphragms => {
            let mut uses: HashMap<DiaphragmId, u32> = HashMap::new();
            for d in m.joints.values().filter_map(|j| j.diaphragm) {
                *uses.entry(d).or_default() += 1;
            }
            flat(m.diaphragms.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::Diaphragm(id), uses.get(&id).copied().unwrap_or(0))).collect())
        }
        Class::Constraints => {
            let mut uses: HashMap<ConstraintId, u32> = HashMap::new();
            for c in m.joints.values().flat_map(|j| j.constraints.iter()) {
                *uses.entry(*c).or_default() += 1;
            }
            flat(m.constraints.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::Constraint(id), uses.get(&id).copied().unwrap_or(0))).collect())
        }
        Class::Patterns => {
            let mut uses: HashMap<PatternId, u32> = HashMap::new();
            let patterns = m.joint_loads.iter().map(|l| l.pattern).chain(m.frame_loads.iter().map(|l| l.pattern)).chain(m.area_loads.iter().map(|l| l.pattern));
            for p in patterns {
                *uses.entry(p).or_default() += 1;
            }
            flat(m.patterns.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::Pattern(id), uses.get(&id).copied().unwrap_or(0))).collect())
        }
        Class::Cases => flat(m.cases.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::Case(id), 0)).collect()),
        Class::Combos => flat(m.combos.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::Combo(id), 0)).collect()),
        Class::Spectra => flat(m.spectra.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::Spectrum(id), 0)).collect()),
        Class::TimeFunctions => flat(m.time_functions.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::TimeFunction(id), 0)).collect()),
        Class::MemberSets => flat(m.member_sets.iter().filter(|(_, x)| hit(&x.name)).map(|(id, x)| (Item::MemberSet(id), x.frames.len() as u32)).collect()),
        Class::Groups => flat(m.groups.iter().filter(|(_, x)| hit(&x.name)).map(|(id, x)| (Item::Group(id), x.objects.len() as u32)).collect()),
        Class::SavedSelections => flat(m.selection_rules.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::SavedSelection(id), 0)).collect()),
        // Openings with the number of areas each cuts.
        Class::Openings => flat(m.openings.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::Opening(id), m.opening_areas(id).len() as u32)).collect()),
        Class::LoadAreas => flat(m.load_areas.iter().filter(|(_, x)| hit(&x.name)).map(|(id, x)| (Item::LoadArea(id), x.loads.len() as u32)).collect()),
        Class::FreeLoads => flat(
            m.free_loads
                .iter()
                .enumerate()
                .filter(|(_, l)| hit(&l.comment) || hit(m.patterns.name_of(l.pattern)) || hit(&l.type_label()))
                .map(|(k, l)| (Item::FreeLoad(k), (l.areas.len() + l.load_areas.len()) as u32))
                .collect(),
        ),
        Class::JointPatterns => flat(m.joint_patterns.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::JointPattern(id), m.joint_pattern_users(id) as u32)).collect()),
        Class::SeismicLoads => flat(m.seismic.iter().filter(|s| hit(s.code.label())).map(|s| (Item::Seismic, s.patterns.len() as u32)).collect()),
        Class::WindLoads => flat(m.wind.iter().filter(|w| hit(w.code.label())).map(|w| (Item::Wind, w.patterns.len() as u32)).collect()),
        // Storeys from the bottom up.
        Class::Storeys => flat(m.storeys_bottom_up().into_iter().filter(|(_, s)| hit(&s.name)).map(|(id, _)| (Item::Storey(id), 0)).collect()),
        Class::SectionCuts => flat(m.section_cuts.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::SectionCut(id), 0)).collect()),
        Class::ResultLines => flat(m.result_lines.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::ResultLine(id), 0)).collect()),
        Class::Supports => {
            let mut by_kind: BTreeMap<u8, Vec<(Item, u32)>> = BTreeMap::new();
            for (id, j) in m.joints.iter() {
                if let Some(k) = support_key(j) {
                    if hit(&j.name) || hit(&support_label(k)) {
                        by_kind.entry(k).or_default().push((Item::Joint(id), 0));
                    }
                }
            }
            by_kind.into_iter().map(|(k, v)| (Some(Node::SupportsOf(k)), v)).collect()
        }
        Class::Releases => {
            let naming = crate::state::axis_naming(m);
            let mut by_kind: BTreeMap<u16, Vec<(Item, u32)>> = BTreeMap::new();
            for (id, f) in m.frames.iter() {
                let k = release_key(f);
                if k != 0 && (hit(&f.name) || hit(&release_label(k, naming))) {
                    by_kind.entry(k).or_default().push((Item::Frame(id), 0));
                }
            }
            by_kind.into_iter().map(|(k, v)| (Some(Node::ReleasesOf(k)), v)).collect()
        }
        Class::Loads => {
            let mut out = Vec::new();
            for (pid, p) in m.patterns.iter() {
                let items = pattern_objects(m, pid);
                if items.is_empty() {
                    continue;
                }
                let group = hit(&p.name);
                let items: Vec<(Item, u32)> = items.into_iter().filter(|(i, _)| group || i.name(m).is_some_and(hit)).collect();
                if !items.is_empty() {
                    out.push((Some(Node::LoadsOf(pid)), items));
                }
            }
            out
        }
        Class::SteelDesign | Class::ConcreteDesign | Class::DesignOverwrites | Class::DesignUnsupported => Vec::new(),
    }
}

/// Support type of a joint: the restraint bits (UX … RZ), or 64 for a joint
/// held by springs only; `None` for a free joint.
pub(crate) fn support_key(j: &Joint) -> Option<u8> {
    let bits = j.restraint.iter().enumerate().fold(0u8, |b, (k, &r)| if r { b | 1 << k } else { b });
    if bits != 0 {
        Some(bits)
    } else if j.spring.iter().any(|&k| k > 0.0) {
        Some(64)
    } else {
        None
    }
}

/// Name of a support type.
pub(crate) fn support_label(key: u8) -> String {
    const DOF: [&str; 6] = ["UX", "UY", "UZ", "RX", "RY", "RZ"];
    match key {
        64 => "Springs".into(),
        0b11_1111 => "Fixed".into(),
        0b00_0111 => "Pinned".into(),
        0b00_0100 => "Roller (UZ)".into(),
        k => {
            let dofs: Vec<&str> = (0..6).filter(|d| k & (1 << d) != 0).map(|d| DOF[d]).collect();
            format!("Restrained {}", dofs.join(" "))
        }
    }
}

/// Release type of a frame: the released components at end i (bits 0..6)
/// and end j (bits 6..12); 0 without releases.
pub(crate) fn release_key(f: &Frame) -> u16 {
    let bits = |r: &[bool; 6]| r.iter().enumerate().fold(0u16, |b, (k, &x)| if x { b | 1 << k } else { b });
    bits(&f.releases.i) | bits(&f.releases.j) << 6
}

/// Name of a release type in the project's axis naming ("Pinned both ends (My, Mz)").
pub(crate) fn release_label(key: u16, naming: AxisNaming) -> String {
    let names = |b: u16| -> Vec<&'static str> { (0..6).filter(|k| b & (1 << k) != 0).map(|k| naming.name(keystone_solver::FORCE_LABELS[k])).collect() };
    let (i, j) = (key & 0x3f, key >> 6);
    if i == j {
        let what = if i == 0b11_0000 { "Pinned both ends" } else { "Both ends" };
        format!("{what} ({})", names(i).join(", "))
    } else if j == 0 {
        format!("End i ({})", names(i).join(", "))
    } else if i == 0 {
        format!("End j ({})", names(j).join(", "))
    } else {
        format!("i ({}), j ({})", names(i).join(", "), names(j).join(", "))
    }
}

/// Joints, frames and areas loaded in pattern `p`, each with its number of loads.
pub(crate) fn pattern_objects(m: &Model, p: PatternId) -> Vec<(Item, u32)> {
    let mut joints: BTreeMap<JointId, u32> = BTreeMap::new();
    for j in m.joint_loads.iter().filter(|l| l.pattern == p).map(|l| l.joint).chain(m.joint_displacements.iter().filter(|l| l.pattern == p).map(|l| l.joint)) {
        *joints.entry(j).or_default() += 1;
    }
    let mut frames: BTreeMap<FrameId, u32> = BTreeMap::new();
    for l in m.frame_loads.iter().filter(|l| l.pattern == p) {
        *frames.entry(l.frame).or_default() += 1;
    }
    let mut areas: BTreeMap<AreaId, u32> = BTreeMap::new();
    for l in m.area_loads.iter().filter(|l| l.pattern == p) {
        *areas.entry(l.area).or_default() += 1;
    }
    let j = joints.into_iter().filter(|(id, _)| m.joints.contains(*id)).map(|(id, n)| (Item::Joint(id), n));
    let f = frames.into_iter().filter(|(id, _)| m.frames.contains(*id)).map(|(id, n)| (Item::Frame(id), n));
    let a = areas.into_iter().filter(|(id, _)| m.areas.contains(*id)).map(|(id, n)| (Item::Area(id), n));
    j.chain(f).chain(a).collect()
}

/// Flattens the tree: folders in `expanded` show their children. While
/// searching (`needle` non-empty) every folder with a match is open and the
/// others are left out.
pub(crate) fn build_tree(m: &Model, expanded: &HashSet<Node>, needle: &str) -> Vec<Row> {
    let search = !needle.is_empty();
    let open = |n: Node| search || expanded.contains(&n);
    let node = |depth: u8, n: Node, count: usize| Row { depth, entry: Entry::Node(n), count: count as u32 };
    let mut rows = Vec::new();
    for cat in Category::ALL {
        if !cat.is_shown(m) {
            continue;
        }
        if !open(Node::Category(cat)) {
            rows.push(node(0, Node::Category(cat), cat.classes().iter().filter(|c| c.is_shown(m)).count()));
            continue;
        }
        let mut body = Vec::new();
        for &class in cat.classes() {
            if !class.is_shown(m) {
                continue;
            }
            if class.is_design_node() {
                // No children; hidden while searching.
                if !search {
                    body.push(node(1, Node::Class(class), class.len(m)));
                }
                continue;
            }
            if !open(Node::Class(class)) {
                body.push(node(1, Node::Class(class), class.len(m)));
                continue;
            }
            let groups = class_groups(m, class, needle);
            let total = if search { groups.iter().map(|g| g.1.len()).sum() } else { class.len(m) };
            if search && total == 0 {
                continue;
            }
            body.push(node(1, Node::Class(class), total));
            for (group, leaves) in groups {
                let depth = match group {
                    Some(g) => {
                        body.push(node(2, g, leaves.len()));
                        if !open(g) {
                            continue;
                        }
                        3
                    }
                    None => 2,
                };
                body.extend(leaves.into_iter().map(|(item, uses)| Row { depth, entry: Entry::Item(item), count: uses }));
            }
        }
        if search && body.is_empty() {
            continue;
        }
        rows.push(node(0, Node::Category(cat), cat.classes().iter().filter(|c| c.is_shown(m)).count()));
        rows.extend(body);
    }
    rows
}
