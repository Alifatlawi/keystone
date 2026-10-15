//! The navigator: the left panel of the workbench, with four tabs.
//!
//! * **Data** — a searchable tree of every object class (joints by level,
//!   frames by section, areas by shell section, properties, load definitions
//!   and functions) and a Design branch (steel and concrete design, member
//!   sets, frames with overwrites, frames the code does not cover). Every node
//!   has a context menu (new, edit, delete, select, hide / show only, zoom;
//!   design nodes: preferences, overwrites, check sheet). Selection is shared with the model windows
//!   through `state.selection` in both directions: picking in a window
//!   highlights the matching tree entry and scrolls to it.
//! * **Display** — what the model windows draw and how objects are coloured.
//! * **Views** — the open model windows.
//! * **Results** — what result is shown, for which case, combination or mode.
//!
//! The tree is flattened into rows of equal height and drawn with
//! `ScrollArea::show_rows`, so only the visible rows cost anything; the rows
//! are rebuilt only when the model, the expanded nodes or the search change.

use crate::app::KeystoneApp;
use crate::dialogs::DefineItem;
use crate::layout::icons::{Icon, IconStyle, paint_icon};
use crate::render::mesh_builder::{self, ObjectType};
use crate::state::*;
use crate::views::ObjectSet;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Modifiers, Rect, RichText, Role, Sense, Stroke, Ui, Vec2,
    WidgetInfo, pos2, vec2,
};
use keystone_core::*;
use keystone_io::tables::fmt_num;
use keystone_solver::FORCE_LABELS;
use keystone_solver::shell::RESULTANT_LABELS;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Height of one tree row.
const ROW_HEIGHT: f32 = 20.0;
/// Indentation per tree level.
const INDENT: f32 = 14.0;

/// The navigator tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Data,
    Display,
    Views,
    Results,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Data, Tab::Display, Tab::Views, Tab::Results];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Data => "Data",
            Tab::Display => "Display",
            Tab::Views => "Views",
            Tab::Results => "Results",
        }
    }

    /// Accessible name (kept apart from the menu titles and other tabs).
    pub fn accessible_label(self) -> String {
        format!("{} tab", self.label())
    }
}

/// Top-level folders of the data tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Structure,
    Properties,
    Loading,
    Functions,
    Design,
}

impl Category {
    pub const ALL: [Category; 5] = [Category::Structure, Category::Properties, Category::Loading, Category::Functions, Category::Design];

    pub fn label(self) -> &'static str {
        match self {
            Category::Structure => "Structure",
            Category::Properties => "Properties",
            Category::Loading => "Load definitions",
            Category::Functions => "Functions",
            Category::Design => "Design",
        }
    }

    pub fn classes(self) -> &'static [Class] {
        match self {
            Category::Structure => &[Class::Joints, Class::Frames, Class::Areas],
            Category::Properties => &[Class::Materials, Class::Sections, Class::ShellSections, Class::Diaphragms],
            Category::Loading => &[Class::Patterns, Class::Cases, Class::Combos],
            Category::Functions => &[Class::Spectra, Class::TimeFunctions],
            Category::Design => &[Class::SteelDesign, Class::ConcreteDesign, Class::MemberSets, Class::DesignOverwrites, Class::DesignUnsupported],
        }
    }
}

/// Object classes of the data tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Class {
    Joints,
    Frames,
    Areas,
    Materials,
    Sections,
    ShellSections,
    Diaphragms,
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
}

impl Class {
    pub fn label(self) -> &'static str {
        match self {
            Class::Joints => "Joints",
            Class::Frames => "Frames",
            Class::Areas => "Areas",
            Class::Materials => "Materials",
            Class::Sections => "Frame sections",
            Class::ShellSections => "Shell sections",
            Class::Diaphragms => "Diaphragms",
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
        }
    }

    /// Design nodes without children: a click selects their frames.
    pub fn is_design_node(self) -> bool {
        matches!(self, Class::SteelDesign | Class::ConcreteDesign | Class::DesignOverwrites | Class::DesignUnsupported)
    }

    fn icon(self) -> Icon {
        match self {
            Class::Joints => Icon::DrawJoint,
            Class::Frames => Icon::DrawFrame,
            Class::Areas => Icon::DrawArea,
            Class::Materials => Icon::Materials,
            Class::Sections => Icon::FrameSections,
            Class::ShellSections => Icon::ShellSections,
            Class::Diaphragms => Icon::Diaphragm,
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
        }
    }

    fn is_geometry(self) -> bool {
        matches!(self, Class::Joints | Class::Frames | Class::Areas)
    }

    /// Classes whose items cannot be deleted while something uses them.
    fn is_protected(self) -> bool {
        matches!(self, Class::Materials | Class::Sections | Class::ShellSections | Class::Spectra | Class::TimeFunctions)
    }

    fn len(self, m: &Model) -> usize {
        match self {
            Class::Joints => m.joints.len(),
            Class::Frames => m.frames.len(),
            Class::Areas => m.areas.len(),
            Class::Materials => m.materials.len(),
            Class::Sections => m.sections.len(),
            Class::ShellSections => m.shell_sections.len(),
            Class::Diaphragms => m.diaphragms.len(),
            Class::Patterns => m.patterns.len(),
            Class::Cases => m.cases.len(),
            Class::Combos => m.combos.len(),
            Class::Spectra => m.spectra.len(),
            Class::TimeFunctions => m.time_functions.len(),
            Class::SteelDesign => crate::design_ui::member_count(m, crate::design_ui::DesignKind::Steel),
            Class::ConcreteDesign => crate::design_ui::member_count(m, crate::design_ui::DesignKind::Concrete),
            Class::MemberSets => m.member_sets.len(),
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
}

/// One object of the data tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Item {
    Joint(JointId),
    Frame(FrameId),
    Area(AreaId),
    Material(MaterialId),
    Section(SectionId),
    ShellSection(ShellSectionId),
    Diaphragm(DiaphragmId),
    Pattern(PatternId),
    Case(CaseId),
    Combo(ComboId),
    Spectrum(SpectrumId),
    TimeFunction(TimeFunctionId),
    MemberSet(MemberSetId),
}

impl Item {
    pub fn class(self) -> Class {
        match self {
            Item::Joint(_) => Class::Joints,
            Item::Frame(_) => Class::Frames,
            Item::Area(_) => Class::Areas,
            Item::Material(_) => Class::Materials,
            Item::Section(_) => Class::Sections,
            Item::ShellSection(_) => Class::ShellSections,
            Item::Diaphragm(_) => Class::Diaphragms,
            Item::Pattern(_) => Class::Patterns,
            Item::Case(_) => Class::Cases,
            Item::Combo(_) => Class::Combos,
            Item::Spectrum(_) => Class::Spectra,
            Item::TimeFunction(_) => Class::TimeFunctions,
            Item::MemberSet(_) => Class::MemberSets,
        }
    }

    /// The object's name, or `None` when it no longer exists.
    pub fn name(self, m: &Model) -> Option<&str> {
        let name: &str = match self {
            Item::Joint(id) => &m.joints.get(id)?.name,
            Item::Frame(id) => &m.frames.get(id)?.name,
            Item::Area(id) => &m.areas.get(id)?.name,
            Item::Material(id) => &m.materials.get(id)?.name,
            Item::Section(id) => &m.sections.get(id)?.name,
            Item::ShellSection(id) => &m.shell_sections.get(id)?.name,
            Item::Diaphragm(id) => &m.diaphragms.get(id)?.name,
            Item::Pattern(id) => &m.patterns.get(id)?.name,
            Item::Case(id) => &m.cases.get(id)?.name,
            Item::Combo(id) => &m.combos.get(id)?.name,
            Item::Spectrum(id) => &m.spectra.get(id)?.name,
            Item::TimeFunction(id) => &m.time_functions.get(id)?.name,
            Item::MemberSet(id) => &m.member_sets.get(id)?.name,
        };
        Some(name)
    }

    /// Kind of object, used in accessible names ("Frame 12").
    fn noun(self) -> &'static str {
        match self {
            Item::Joint(_) => "Joint",
            Item::Frame(_) => "Frame",
            Item::Area(_) => "Area",
            Item::Material(_) => "Material",
            Item::Section(_) => "Frame section",
            Item::ShellSection(_) => "Shell section",
            Item::Diaphragm(_) => "Diaphragm",
            Item::Pattern(_) => "Load pattern",
            Item::Case(_) => "Load case",
            Item::Combo(_) => "Combination",
            Item::Spectrum(_) => "Spectrum function",
            Item::TimeFunction(_) => "Time function",
            Item::MemberSet(_) => "Member set",
        }
    }

    fn define_item(self) -> Option<DefineItem> {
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
            Item::Joint(_) | Item::Frame(_) | Item::Area(_) | Item::MemberSet(_) => return None,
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
    fn class(self) -> Option<Class> {
        match self {
            Entry::Node(Node::Category(_)) => None,
            Entry::Node(Node::Class(c)) => Some(c),
            Entry::Node(Node::Level(_)) => Some(Class::Joints),
            Entry::Node(Node::FramesOf(_)) => Some(Class::Frames),
            Entry::Node(Node::AreasOf(_)) => Some(Class::Areas),
            Entry::Item(i) => Some(i.class()),
        }
    }
}

/// One line of the flattened tree.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Row {
    depth: u8,
    entry: Entry,
    /// Children of a folder; users of a property (frames of a section, ...).
    count: u32,
}

/// Elevation key of a joint (millimetres).
fn level_key(z: f64) -> i64 {
    (z * 1000.0).round() as i64
}

type Groups = Vec<(Option<Node>, Vec<(Item, u32)>)>;

/// The objects of `class` grouped for the tree, keeping those whose name (or
/// group name) contains `needle` (lower case; empty keeps everything).
fn class_groups(m: &Model, class: Class, needle: &str) -> Groups {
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
        Class::Diaphragms => {
            let mut uses: HashMap<DiaphragmId, u32> = HashMap::new();
            for d in m.joints.values().filter_map(|j| j.diaphragm) {
                *uses.entry(d).or_default() += 1;
            }
            flat(m.diaphragms.iter().filter(|(_, x)| hit(&x.name)).map(|(id, _)| (Item::Diaphragm(id), uses.get(&id).copied().unwrap_or(0))).collect())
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
        Class::SteelDesign | Class::ConcreteDesign | Class::DesignOverwrites | Class::DesignUnsupported => Vec::new(),
    }
}

/// Flattens the tree: folders in `expanded` show their children. While
/// searching (`needle` non-empty) every folder with a match is open and the
/// others are left out.
fn build_tree(m: &Model, expanded: &HashSet<Node>, needle: &str) -> Vec<Row> {
    let search = !needle.is_empty();
    let open = |n: Node| search || expanded.contains(&n);
    let node = |depth: u8, n: Node, count: usize| Row { depth, entry: Entry::Node(n), count: count as u32 };
    let mut rows = Vec::new();
    for cat in Category::ALL {
        if !open(Node::Category(cat)) {
            rows.push(node(0, Node::Category(cat), cat.classes().len()));
            continue;
        }
        let mut body = Vec::new();
        for &class in cat.classes() {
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
        rows.push(node(0, Node::Category(cat), cat.classes().len()));
        rows.extend(body);
    }
    rows
}

/// The joints, frames and areas an entry stands for (what "Show only these",
/// "Hide" and "Zoom to" act on). Properties stand for the objects using them.
pub fn objects(m: &Model, entry: Entry) -> Selection {
    let mut s = Selection::default();
    match entry {
        Entry::Node(Node::Category(Category::Structure)) => {
            s.joints = m.joints.ids().collect();
            s.frames = m.frames.ids().collect();
            s.areas = m.areas.ids().collect();
        }
        Entry::Node(Node::Category(_)) => {}
        Entry::Node(Node::Class(c)) => match c {
            Class::Joints => s.joints = m.joints.ids().collect(),
            Class::Frames => s.frames = m.frames.ids().collect(),
            Class::Areas => s.areas = m.areas.ids().collect(),
            Class::MemberSets => s.frames = m.member_set_index().into_keys().collect(),
            Class::SteelDesign | Class::ConcreteDesign => {
                let kind = if c == Class::SteelDesign { MaterialKind::Steel } else { MaterialKind::Concrete };
                s.frames = m
                    .frames
                    .iter()
                    .filter(|(_, f)| m.sections.get(f.section).and_then(|x| m.materials.get(x.material)).is_some_and(|x| x.kind == kind))
                    .map(|(id, _)| id)
                    .collect();
            }
            _ => {}
        },
        Entry::Node(Node::Level(k)) => s.joints = m.joints.iter().filter(|(_, j)| level_key(j.position[2]) == k).map(|(id, _)| id).collect(),
        Entry::Node(Node::FramesOf(sec)) | Entry::Item(Item::Section(sec)) => {
            s.frames = m.frames.iter().filter(|(_, f)| f.section == sec).map(|(id, _)| id).collect()
        }
        Entry::Node(Node::AreasOf(sec)) | Entry::Item(Item::ShellSection(sec)) => {
            s.areas = m.areas.iter().filter(|(_, a)| a.section == sec).map(|(id, _)| id).collect()
        }
        Entry::Item(item) => match item {
            Item::Joint(id) => {
                s.joints.insert(id);
            }
            Item::Frame(id) => {
                s.frames.insert(id);
            }
            Item::Area(id) => {
                s.areas.insert(id);
            }
            Item::Material(mat) => {
                s.frames = m.frames.iter().filter(|(_, f)| m.sections.get(f.section).is_some_and(|x| x.material == mat)).map(|(id, _)| id).collect();
                s.areas = m.areas.iter().filter(|(_, a)| m.shell_sections.get(a.section).is_some_and(|x| x.material == mat)).map(|(id, _)| id).collect();
            }
            Item::Diaphragm(d) => s.joints = m.joints.iter().filter(|(_, j)| j.diaphragm == Some(d)).map(|(id, _)| id).collect(),
            Item::Pattern(p) => {
                s.joints = m.joint_loads.iter().filter(|l| l.pattern == p).map(|l| l.joint).collect();
                s.joints.extend(m.joint_displacements.iter().filter(|l| l.pattern == p).map(|l| l.joint));
                s.frames = m.frame_loads.iter().filter(|l| l.pattern == p).map(|l| l.frame).collect();
                s.areas = m.area_loads.iter().filter(|l| l.pattern == p).map(|l| l.area).collect();
            }
            Item::MemberSet(id) => {
                if let Some(set) = m.member_sets.get(id) {
                    s.frames = set.frames.iter().copied().collect();
                }
            }
            Item::Section(_) | Item::ShellSection(_) | Item::Case(_) | Item::Combo(_) | Item::Spectrum(_) | Item::TimeFunction(_) => {}
        },
    }
    s.prune(m);
    s
}

/// The frames a design node stands for: steel or concrete frames, frames in
/// member sets, frames with design overwrites, or frames the design code does
/// not cover in the current design runs.
pub fn design_frames(state: &State, class: Class) -> BTreeSet<FrameId> {
    match class {
        Class::DesignOverwrites => state.model.frames.ids().filter(|&f| state.design.settings.has_overwrite(f)).collect(),
        Class::DesignUnsupported => crate::design_ui::valid_runs(state)
            .flat_map(|r| r.rows.iter().filter(|row| matches!(row.status, keystone_design::CheckStatus::NotSupported(_))).map(|row| row.frame))
            .collect(),
        c => objects(&state.model, Entry::Node(Node::Class(c))).frames,
    }
}

/// The number of frames of a design node, cheap enough for every repaint
/// (`built` is the count the tree was built with, valid for the model).
fn design_count(state: &State, class: Class, built: usize) -> usize {
    match class {
        Class::DesignOverwrites => {
            let s = &state.design.settings;
            let steel: Box<dyn Iterator<Item = &FrameId>> = match s.steel.code {
                keystone_design::DesignCode::Aisc360_16 => Box::new(s.steel.overrides.keys()),
                keystone_design::DesignCode::En1993_1_1 => Box::new(s.steel.ec3.overrides.keys()),
            };
            let ids: BTreeSet<FrameId> = steel.chain(s.concrete.overrides.keys()).copied().filter(|&f| state.model.frames.contains(f)).collect();
            ids.len()
        }
        Class::DesignUnsupported => design_frames(state, class).len(),
        _ => built,
    }
}

/// What "Select all of this kind" selects: a joint, frame or area stands for
/// its whole class, everything else for [`objects`].
fn kind_objects(m: &Model, entry: Entry) -> Selection {
    match entry {
        Entry::Item(i @ (Item::Joint(_) | Item::Frame(_) | Item::Area(_))) => objects(m, Entry::Node(Node::Class(i.class()))),
        _ => objects(m, entry),
    }
}

fn count(s: &Selection) -> usize {
    s.joints.len() + s.frames.len() + s.areas.len()
}

// Hiding goes through the active window's partial view (`state.visibility`),
// the same mask as View > Show only selection / Hide selection / Show all.

/// Shows only `keep` in the active window (and the joints of its frames and areas).
pub fn show_only(state: &mut State, keep: &Selection) {
    let set = ObjectSet { joints: keep.joints.clone(), frames: keep.frames.clone(), areas: keep.areas.clone() };
    state.visibility.show_only(&state.model, &set);
}

/// Hides `objects` in the active window (and joints left without a visible frame or area).
pub fn hide(state: &mut State, objects: &Selection) {
    state.visibility.hide_selection(&state.model, objects);
}

/// Shows every object of the active window again.
pub fn show_all(state: &mut State) {
    state.visibility.show_all();
}

/// Points the active window's camera at `sel` with some room around it.
pub fn zoom_to(state: &mut State, sel: &Selection) {
    let rect = state.viewport_rect;
    if !rect.is_positive() {
        return;
    }
    let m = &state.model;
    let mut pts: Vec<[f64; 3]> = sel.joints.iter().filter_map(|&j| m.joints.get(j)).map(|j| j.position).collect();
    for &f in &sel.frames {
        if m.frames.contains(f) {
            let (a, b) = m.frame_endpoints(f);
            pts.extend([a, b]);
        }
    }
    for &a in &sel.areas {
        if m.areas.contains(a) {
            pts.extend(m.area_points(a));
        }
    }
    if pts.is_empty() {
        return;
    }
    let (mut lo, mut hi) = (pts[0], pts[0]);
    for p in &pts {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let (mlo, mhi) = m.bounds();
    let pad = (0.08 * distance(mlo, mhi)).max(0.25 * distance(lo, hi)).max(0.5);
    let mut frame = Vec::with_capacity(8);
    for c in 0..8 {
        let pick = |k: usize, v: [f64; 3], w: [f64; 3]| if c >> k & 1 == 0 { v[k] - pad } else { w[k] + pad };
        frame.push([pick(0, lo, hi), pick(1, lo, hi), pick(2, lo, hi)]);
    }
    state.camera.fit(rect, &frame);
}

/// Deletes the objects or properties of `entry`; properties in use are kept.
fn delete(state: &mut State, entry: Entry) {
    let m = &state.model;
    let class = entry.class();
    match entry {
        Entry::Node(Node::Category(_)) => {}
        _ if class.is_some_and(Class::is_geometry) => {
            let sel = objects(m, entry);
            let n = count(&sel);
            if n == 0 {
                return;
            }
            state.edit(&format!("Deleted {n} object(s)"), |m| {
                m.delete_areas(&sel.areas);
                m.delete_frames(&sel.frames);
                m.delete_joints(&sel.joints);
            });
        }
        Entry::Node(Node::Class(c)) => {
            // Only unused items of the protected property classes.
            let unused: Vec<Item> = class_groups(m, c, "")
                .into_iter()
                .flat_map(|g| g.1)
                .map(|(item, _)| item)
                .filter(|&item| !in_use(m, item))
                .collect();
            let kept = c.len(m) - unused.len();
            if unused.is_empty() {
                state.status = format!("Every item of {} is in use; nothing deleted", c.label().to_lowercase());
                return;
            }
            let n = unused.len();
            state.edit(&format!("Deleted {n} unused item(s) of {}", c.label().to_lowercase()), |m| {
                for item in unused {
                    remove(m, item);
                }
            });
            if kept > 0 {
                state.status = format!("Deleted {n} unused item(s); {kept} in use kept");
            }
        }
        Entry::Item(item) => {
            let name = item.name(m).unwrap_or_default().to_string();
            if in_use(m, item) {
                state.status = format!("{} {name} is in use and cannot be deleted", item.noun());
                return;
            }
            state.edit(&format!("Deleted {} {name}", item.noun().to_lowercase()), |m| remove(m, item));
        }
        Entry::Node(_) => {}
    }
}

/// True for properties and functions that something still uses.
fn in_use(m: &Model, item: Item) -> bool {
    match item {
        Item::Material(id) => m.material_in_use(id),
        Item::Section(id) => m.section_in_use(id),
        Item::ShellSection(id) => m.shell_section_in_use(id),
        Item::Spectrum(id) => m.spectrum_in_use(id),
        Item::TimeFunction(id) => m.time_function_in_use(id),
        _ => false,
    }
}

fn remove(m: &mut Model, item: Item) {
    match item {
        Item::Joint(id) => m.delete_joints(&[id].into()),
        Item::Frame(id) => m.delete_frames(&[id].into()),
        Item::Area(id) => m.delete_areas(&[id].into()),
        Item::Material(id) => {
            m.materials.remove(id);
        }
        Item::Section(id) => m.delete_section(id),
        Item::ShellSection(id) => {
            m.shell_sections.remove(id);
        }
        Item::Diaphragm(id) => m.delete_diaphragm(id),
        Item::MemberSet(id) => m.delete_member_set(id),
        Item::Pattern(id) => m.delete_pattern(id),
        Item::Case(id) => m.delete_case(id),
        Item::Combo(id) => m.delete_combo(id),
        Item::Spectrum(id) => {
            m.spectra.remove(id);
        }
        Item::TimeFunction(id) => {
            m.time_functions.remove(id);
        }
    }
}

/// Context-menu commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuCommand {
    New,
    Edit,
    Delete,
    SelectKind,
    ShowOnly,
    Hide,
    ShowAll,
    ZoomTo,
}

/// Context-menu commands of the design nodes (and member sets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesignCommand {
    /// Select the frames of the node.
    Select,
    /// Design preferences of steel or concrete.
    Preferences(crate::design_ui::DesignKind),
    /// Select the frames and show their overwrites in the properties panel.
    Overwrites,
    /// The check sheet of the frame with the largest ratio.
    CheckSheet,
    /// Start the steel or concrete design.
    Start(crate::design_ui::DesignKind),
}

/// What happened in the tree this frame (applied after drawing).
#[derive(Debug, Clone, Copy)]
enum Action {
    Toggle(Node),
    Click(usize, Modifiers),
    Double(Entry),
    Menu(MenuCommand, Entry),
    Design(DesignCommand, Entry),
}

/// Left-panel navigator state.
pub struct Navigator {
    pub tab: Tab,
    /// Text filter of the data tree.
    pub search: String,
    /// Zoom the active window to objects picked in the tree.
    pub follow: bool,
    expanded: HashSet<Node>,
    expand_rev: u64,
    rows: Vec<Row>,
    rows_key: Option<(u64, u64, String)>,
    /// The selection as of the end of the last frame (to detect picks in the windows).
    seen: Selection,
    /// Row to bring into view in the next frame.
    scroll_to: Option<usize>,
    /// Object to reveal once the rows are rebuilt.
    reveal: Option<Item>,
    /// Start of a Shift-click range.
    anchor: Option<Item>,
    /// Highlighted property row.
    current: Option<Item>,
    /// `State::generation` of the model the tree belongs to.
    generation: u64,
}

impl Default for Navigator {
    fn default() -> Self {
        Self {
            tab: Tab::Data,
            search: String::new(),
            follow: false,
            expanded: Category::ALL.iter().map(|&c| Node::Category(c)).collect(),
            expand_rev: 0,
            rows: Vec::new(),
            rows_key: None,
            seen: Selection::default(),
            scroll_to: None,
            reveal: None,
            anchor: None,
            current: None,
            generation: 0,
        }
    }
}

impl Navigator {
    /// True when `node` shows its children (ignoring the search).
    pub fn is_expanded(&self, node: Node) -> bool {
        self.expanded.contains(&node)
    }

    /// Opens or closes a folder.
    pub fn set_expanded(&mut self, node: Node, open: bool) {
        let changed = if open { self.expanded.insert(node) } else { self.expanded.remove(&node) };
        if changed {
            self.expand_rev += 1;
        }
    }

    /// The object whose row was last scrolled into view after a pick in a window.
    pub fn revealed(&self) -> Option<Item> {
        self.anchor
    }

    /// Visible rows (as entries) of the data tree, after the last frame.
    pub fn entries(&self) -> Vec<Entry> {
        self.rows.iter().map(|r| r.entry).collect()
    }

    fn refresh(&mut self, m: &Model, model_rev: u64) {
        let needle = self.search.trim().to_lowercase();
        let key = (model_rev, self.expand_rev, needle);
        if self.rows_key.as_ref() != Some(&key) {
            self.rows = build_tree(m, &self.expanded, &key.2);
            self.rows_key = Some(key);
        }
    }

    /// Starts afresh (folders, highlights) when a new model was loaded: ids
    /// of the old model mean nothing in the new one.
    fn sync_model(&mut self, state: &State) {
        if self.generation == state.generation {
            return;
        }
        *self = Self { tab: self.tab, follow: self.follow, expand_rev: self.expand_rev + 1, generation: state.generation, ..Self::default() };
        self.seen = state.selection.clone();
    }

    /// Notices selection changes made in the model windows and reveals the
    /// first newly selected object in the tree.
    fn track_selection(&mut self, state: &State) {
        self.sync_model(state);
        if state.selection == self.seen {
            return;
        }
        let s = &state.selection;
        let added = s
            .frames
            .iter()
            .find(|f| !self.seen.frames.contains(f))
            .map(|&f| Item::Frame(f))
            .or_else(|| s.areas.iter().find(|a| !self.seen.areas.contains(a)).map(|&a| Item::Area(a)))
            .or_else(|| s.joints.iter().find(|j| !self.seen.joints.contains(j)).map(|&j| Item::Joint(j)));
        if let Some(item) = added {
            self.open_path_to(&state.model, item);
            self.reveal = Some(item);
            self.anchor = Some(item);
        }
        self.seen = s.clone();
    }

    /// Expands the folders that contain `item`.
    fn open_path_to(&mut self, m: &Model, item: Item) {
        let class = item.class();
        let cat = Category::ALL.into_iter().find(|c| c.classes().contains(&class)).unwrap_or(Category::Structure);
        self.set_expanded(Node::Category(cat), true);
        self.set_expanded(Node::Class(class), true);
        let group = match item {
            Item::Joint(id) => m.joints.get(id).map(|j| Node::Level(level_key(j.position[2]))),
            Item::Frame(id) => m.frames.get(id).map(|f| Node::FramesOf(f.section)),
            Item::Area(id) => m.areas.get(id).map(|a| Node::AreasOf(a.section)),
            _ => None,
        };
        if let Some(g) = group {
            self.set_expanded(g, true);
        }
    }

    fn row_of(&self, item: Item) -> Option<usize> {
        self.rows.iter().position(|r| r.entry == Entry::Item(item))
    }
}

// ---------------------------------------------------------------------------------------------
// Panel
// ---------------------------------------------------------------------------------------------

/// Draws the navigator panel.
pub fn show(ui: &mut Ui, app: &mut KeystoneApp) {
    let mut nav = std::mem::take(&mut app.navigator);
    nav.track_selection(&app.state);
    tab_bar(ui, &mut nav);
    ui.add_space(4.0);
    match nav.tab {
        Tab::Data => data_tab(ui, app, &mut nav),
        Tab::Display => {
            egui::ScrollArea::vertical().id_salt("nav_display").auto_shrink([false, false]).show(ui, |ui| display_tab(ui, &mut app.state));
        }
        Tab::Views => {
            egui::ScrollArea::vertical().id_salt("nav_views").auto_shrink([false, false]).show(ui, |ui| views_tab(ui, app));
        }
        Tab::Results => {
            egui::ScrollArea::vertical().id_salt("nav_results").auto_shrink([false, false]).show(ui, |ui| results_tab(ui, app));
        }
    }
    if nav.seen != app.state.selection {
        nav.seen = app.state.selection.clone();
    }
    app.navigator = nav;
}

/// The four tabs as one segmented strip.
fn tab_bar(ui: &mut Ui, nav: &mut Navigator) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    let visuals = ui.visuals().clone();
    ui.painter().rect_filled(rect, CornerRadius::same(4), visuals.extreme_bg_color);
    let w = rect.width() / Tab::ALL.len() as f32;
    for (k, tab) in Tab::ALL.into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(rect.left() + k as f32 * w, rect.top()), vec2(w, rect.height())).shrink(2.0);
        let resp = ui.interact(r, egui::Id::unique(("nav_tab", k)), Sense::click());
        let selected = nav.tab == tab;
        resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, tab.accessible_label()));
        let (fill, text) = if selected {
            (visuals.selection.bg_fill, visuals.selection.stroke.color)
        } else if resp.hovered() {
            (visuals.widgets.hovered.weak_bg_fill, visuals.text_color())
        } else {
            (Color32::TRANSPARENT, visuals.weak_text_color())
        };
        ui.painter().rect_filled(r, CornerRadius::same(3), fill);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, tab.label(), FontId::proportional(12.5), text);
        if resp.clicked() {
            nav.tab = tab;
        }
    }
}

/// Gives a terse control ("<", "x") a descriptive accessible name.
fn named(resp: egui::Response, label: &str, selected: bool) -> egui::Response {
    let enabled = resp.enabled();
    resp.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, label));
    resp
}

// ---------------------------------------------------------------------------------------------
// Data tab
// ---------------------------------------------------------------------------------------------

fn data_tab(ui: &mut Ui, app: &mut KeystoneApp, nav: &mut Navigator) {
    ui.label(RichText::new(&app.state.model.title).strong());
    // Right to left, so the search field takes exactly the width that is left.
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 22.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let follow = named(ui.selectable_label(nav.follow, "Follow"), "Follow selection", nav.follow);
        if follow.on_hover_text("Follow selection: zoom the active window to objects picked in the tree").clicked() {
            nav.follow = !nav.follow;
        }
        let clear = ui.add_enabled(!nav.search.is_empty(), egui::Button::new("x").small());
        if named(clear, "Clear the search", false).on_hover_text("Clear the search").clicked() {
            nav.search.clear();
        }
        let edit = egui::TextEdit::singleline(&mut nav.search).hint_text("Search by name…").desired_width(ui.available_width());
        ui.add(edit).on_hover_text("Show only objects whose name contains this text");
    });
    ui.add_space(2.0);

    nav.refresh(&app.state.model, app.state.model_rev);
    if let Some(item) = nav.reveal.take() {
        nav.scroll_to = nav.row_of(item);
    }
    let rows = std::mem::take(&mut nav.rows);
    let mut actions = Vec::new();
    let mut area = egui::ScrollArea::vertical().id_salt("nav_tree").auto_shrink([false, false]);
    if let Some(k) = nav.scroll_to.take() {
        // Whole rows, with the target about 40 % down the visible part.
        let above = (ui.available_height() * 0.4 / ROW_HEIGHT).floor();
        area = area.vertical_scroll_offset((k as f32 - above).max(0.0) * ROW_HEIGHT);
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        area.show_rows(ui, ROW_HEIGHT, rows.len(), |ui, range| {
            for k in range {
                row_ui(ui, &app.state, nav, &rows[k], k, &mut actions);
            }
        });
    });
    nav.rows = rows;
    let ctx = ui.ctx().clone();
    for a in actions {
        apply(app, nav, a, &ctx);
    }
}

fn is_selected(state: &State, nav: &Navigator, item: Item) -> bool {
    let s = &state.selection;
    match item {
        Item::Joint(id) => s.joints.contains(&id),
        Item::Frame(id) => s.frames.contains(&id),
        Item::Area(id) => s.areas.contains(&id),
        Item::Section(id) => state.active_section == Some(id) || nav.current == Some(item),
        Item::ShellSection(id) => state.active_shell_section == Some(id) || nav.current == Some(item),
        Item::Pattern(id) => state.display.loads == Some(id) || nav.current == Some(item),
        Item::MemberSet(id) => {
            nav.current == Some(item)
                || state.model.member_sets.get(id).is_some_and(|x| !x.frames.is_empty() && x.frames.iter().all(|f| s.frames.contains(f)))
        }
        _ => nav.current == Some(item),
    }
}

fn is_hidden(state: &State, item: Item) -> bool {
    let (v, d) = (&state.visibility, &state.display);
    match item {
        Item::Joint(id) => !v.joint_visible(id),
        Item::Frame(id) => !d.show_frames || !v.frame_visible(id),
        Item::Area(id) => !d.show_areas || !v.area_visible(id),
        _ => false,
    }
}

/// Text, faint detail and accessible name of a row.
fn row_text(state: &State, row: &Row) -> (String, String, String) {
    let m = &state.model;
    let u = state.units();
    let len = |v: f64| format!("{} {}", fmt_num(u.to_display(Quantity::Length, v)), u.length.label());
    match row.entry {
        Entry::Node(Node::Category(c)) => (c.label().into(), String::new(), format!("{} ({} classes)", c.label(), row.count)),
        Entry::Node(Node::Class(c)) if c.is_design_node() => {
            let n = design_count(state, c, row.count as usize);
            (c.label().into(), n.to_string(), format!("{} ({n})", c.label()))
        }
        Entry::Node(Node::Class(c)) => (c.label().into(), row.count.to_string(), format!("{} ({})", c.label(), row.count)),
        Entry::Node(Node::Level(k)) => {
            let text = format!("Z = {}", len(k as f64 / 1000.0));
            (text.clone(), row.count.to_string(), format!("Joints at {text} ({})", row.count))
        }
        Entry::Node(Node::FramesOf(s)) => {
            let name = m.sections.get(s).map_or("(missing section)", |x| x.name.as_str());
            (name.into(), row.count.to_string(), format!("Frames with {name} ({})", row.count))
        }
        Entry::Node(Node::AreasOf(s)) => {
            let name = m.shell_sections.get(s).map_or("(missing section)", |x| x.name.as_str());
            (name.into(), row.count.to_string(), format!("Areas with {name} ({})", row.count))
        }
        Entry::Item(item) => {
            let name = item.name(m).unwrap_or("?").to_string();
            let detail = match item {
                Item::Joint(id) => m.joints.get(id).map(|j| {
                    let p = j.position;
                    let f = |v: f64| fmt_num(u.to_display(Quantity::Length, v));
                    format!("({}, {}, {})", f(p[0]), f(p[1]), f(p[2]))
                }),
                Item::Frame(id) => m.frames.contains(id).then(|| format!("L = {}", len(m.frame_length(id)))),
                Item::Area(id) => m.areas.contains(id).then(|| {
                    let a = polygon_area(&m.area_points(id));
                    format!("A = {} {}", fmt_num(u.to_display(Quantity::Area, a)), Quantity::Area.label(&u))
                }),
                Item::Material(id) => m.materials.get(id).map(|x| x.kind.label().to_string()),
                Item::Section(_) => Some(plural(row.count, "frame")),
                Item::ShellSection(_) => Some(plural(row.count, "area")),
                Item::Diaphragm(_) => Some(plural(row.count, "joint")),
                Item::Pattern(id) => m.patterns.get(id).map(|p| format!("{}, {}", p.kind.label(), plural(row.count, "load"))),
                Item::Case(id) => m.cases.get(id).map(|c| c.type_label().to_string()),
                Item::Combo(id) => m.combos.get(id).map(|c| c.kind.label().to_string()),
                Item::Spectrum(id) => m.spectra.get(id).map(|f| f.kind.label().to_string()),
                Item::TimeFunction(id) => m.time_functions.get(id).map(|f| f.kind.label().to_string()),
                Item::MemberSet(id) => Some(match m.member_set_layout(id) {
                    Ok(l) => format!("{}, L = {}", plural(row.count, "frame"), len(l.length)),
                    Err(_) => format!("{}, not continuous", plural(row.count, "frame")),
                }),
            };
            let label = format!("{} {name}", item.noun());
            (name, detail.unwrap_or_default(), label)
        }
    }
}

fn plural(n: u32, noun: &str) -> String {
    if n == 1 { format!("1 {noun}") } else { format!("{n} {noun}s") }
}

fn row_ui(ui: &mut Ui, state: &State, nav: &Navigator, row: &Row, index: usize, actions: &mut Vec<Action>) {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), ROW_HEIGHT));
    let resp = ui.interact(rect, egui::Id::unique(("nav_row", row.entry)), Sense::click());
    let visuals = ui.visuals().clone();
    let (text, detail, label) = row_text(state, row);
    let selected = match row.entry {
        Entry::Item(item) => is_selected(state, nav, item),
        Entry::Node(_) => false,
    };
    let hidden = matches!(row.entry, Entry::Item(item) if is_hidden(state, item));
    resp.widget_info(|| WidgetInfo::selected(Role::TreeItem, true, selected, &label));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        if selected {
            painter.rect_filled(rect, CornerRadius::same(2), visuals.selection.bg_fill);
        } else if resp.hovered() || resp.context_menu_opened() {
            painter.rect_filled(rect, CornerRadius::same(2), visuals.widgets.hovered.weak_bg_fill);
        }
        if resp.context_menu_opened() {
            painter.rect_stroke(rect.shrink(0.5), CornerRadius::same(2), visuals.selection.stroke, egui::StrokeKind::Inside);
        }
        let fg = if selected {
            visuals.selection.stroke.color
        } else if hidden {
            visuals.weak_text_color()
        } else {
            visuals.text_color()
        };
        let mut x = rect.left() + 4.0 + row.depth as f32 * INDENT;
        let cy = rect.center().y;
        let leaf_node = matches!(row.entry, Entry::Node(Node::Class(c)) if c.is_design_node());
        if let (Entry::Node(node), false) = (row.entry, leaf_node) {
            let open = !nav.search.trim().is_empty() || nav.expanded.contains(&node);
            let c = pos2(x + 4.0, cy);
            let pts = if open {
                vec![c + vec2(-4.0, -2.0), c + vec2(4.0, -2.0), c + vec2(0.0, 3.0)]
            } else {
                vec![c + vec2(-2.0, -4.0), c + vec2(3.0, 0.0), c + vec2(-2.0, 4.0)]
            };
            painter.add(egui::Shape::convex_polygon(pts, visuals.weak_text_color(), Stroke::NONE));
            x += 13.0;
        } else {
            x += 13.0;
        }
        if let Entry::Node(Node::Class(c)) = row.entry {
            let mut style = IconStyle::from_visuals(&visuals);
            if selected {
                style.fg = fg;
            }
            paint_icon(&painter, Rect::from_center_size(pos2(x + 8.0, cy), Vec2::splat(15.0)), c.icon(), &style);
            x += 20.0;
        }
        let font = FontId::proportional(12.5);
        let strong = matches!(row.entry, Entry::Node(Node::Category(_)));
        let name_color = if strong { visuals.strong_text_color() } else { fg };
        let is_node = matches!(row.entry, Entry::Node(_));
        // Room for the scroll bar.
        let right = rect.right() - 12.0;
        let count_w = if is_node && !detail.is_empty() {
            let g = painter.layout_no_wrap(detail.clone(), FontId::proportional(11.0), visuals.weak_text_color());
            let w = g.size().x;
            painter.galley(pos2(right - w, cy - g.size().y / 2.0), g, visuals.weak_text_color());
            w + 8.0
        } else {
            0.0
        };
        let clip = Rect::from_min_max(pos2(x, rect.top()), pos2(right - count_w, rect.bottom()));
        let p = painter.with_clip_rect(clip);
        let g = p.layout_no_wrap(text, font, name_color);
        let name_w = g.size().x;
        p.galley(pos2(x, cy - g.size().y / 2.0), g, name_color);
        if !is_node && !detail.is_empty() {
            let dc = if selected { fg.gamma_multiply(0.75) } else { visuals.weak_text_color() };
            p.text(pos2(x + name_w + 8.0, cy), Align2::LEFT_CENTER, detail, FontId::proportional(11.0), dc);
        }
        if hidden {
            p.text(pos2(right - count_w, cy), Align2::RIGHT_CENTER, "hidden", FontId::proportional(10.5), visuals.weak_text_color());
        }
    }
    if resp.double_clicked() {
        actions.push(Action::Double(row.entry));
    } else if resp.clicked() {
        match row.entry {
            Entry::Node(Node::Class(c)) if c.is_design_node() => actions.push(Action::Design(DesignCommand::Select, row.entry)),
            Entry::Node(n) => actions.push(Action::Toggle(n)),
            Entry::Item(_) => actions.push(Action::Click(index, ui.input(|i| i.modifiers))),
        }
    }
    resp.context_menu(|ui| context_menu(ui, state, row.entry, actions));
}

/// The frames a design or member set entry stands for.
fn entry_frames(state: &State, entry: Entry) -> BTreeSet<FrameId> {
    match entry {
        Entry::Node(Node::Class(c)) if c.is_design_node() => design_frames(state, c),
        _ => objects(&state.model, entry).frames,
    }
}

/// The right-click menu of a design node.
fn design_menu(ui: &mut Ui, state: &State, class: Class, actions: &mut Vec<Action>) {
    use crate::design_ui::DesignKind;
    ui.set_min_width(210.0);
    let entry = Entry::Node(Node::Class(class));
    let frames = entry_frames(state, entry);
    let n = frames.len();
    let mut item = |ui: &mut Ui, enabled: bool, text: &str, tip: &str, cmd: Action| {
        if ui.add_enabled(enabled, egui::Button::new(text)).on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
            actions.push(cmd);
            ui.close();
        }
    };
    item(ui, n > 0, "Select these frames", "Select the frames of this node in the model windows", Action::Design(DesignCommand::Select, entry));
    item(ui, n > 0, "Zoom to these", "Zoom the active window to these frames", Action::Menu(MenuCommand::ZoomTo, entry));
    item(ui, n > 0, "Show only these", "Hide every other object in the model windows", Action::Menu(MenuCommand::ShowOnly, entry));
    ui.separator();
    let kinds: &[DesignKind] = match class {
        Class::SteelDesign => &[DesignKind::Steel],
        Class::ConcreteDesign => &[DesignKind::Concrete],
        _ => &[DesignKind::Steel, DesignKind::Concrete],
    };
    for &k in kinds {
        let text = format!("{} preferences…", k.title());
        item(ui, true, &text, "Design code and default member parameters", Action::Design(DesignCommand::Preferences(k), entry));
    }
    item(ui, n > 0, "Overwrites…", "Select these frames and edit their design overwrites in the properties panel", Action::Design(DesignCommand::Overwrites, entry));
    let sheet = frames.iter().any(|&f| crate::design_ui::row_of(state, f).is_some());
    item(ui, sheet, "Check sheet…", "Calculation record of the frame with the largest ratio (run the design first)", Action::Design(DesignCommand::CheckSheet, entry));
    ui.separator();
    for &k in kinds {
        let text = format!("Start {} design", k.noun());
        item(ui, state.design.busy_with().is_none(), &text, "Check every member (runs the analysis first when needed)", Action::Design(DesignCommand::Start(k), entry));
    }
}

/// Entries of the right-click menu of a tree row.
fn context_menu(ui: &mut Ui, state: &State, entry: Entry, actions: &mut Vec<Action>) {
    if let Entry::Node(Node::Class(c)) = entry {
        if c.is_design_node() {
            design_menu(ui, state, c, actions);
            return;
        }
    }
    ui.set_min_width(190.0);
    let m = &state.model;
    let class = entry.class();
    let category = matches!(entry, Entry::Node(Node::Category(_)));
    let geometry = class.is_some_and(Class::is_geometry);
    let objs = objects(m, entry);
    let kind = kind_objects(m, entry);
    let mut item = |ui: &mut Ui, enabled: bool, text: &str, tip: &str, cmd: MenuCommand| {
        if ui.add_enabled(enabled, egui::Button::new(text)).on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
            actions.push(Action::Menu(cmd, entry));
            ui.close();
        }
    };
    let new_tip = if geometry { "Start drawing new objects of this kind" } else { "Open the define window to add an item" };
    item(ui, !category, "New…", new_tip, MenuCommand::New);
    let edit_tip = if geometry { "Select these objects and edit them in the inspector" } else { "Open the define window at this item" };
    item(ui, !category, "Edit…", edit_tip, MenuCommand::Edit);
    let (del_text, del_ok, del_tip) = match entry {
        Entry::Node(Node::Class(c)) if c.is_protected() => ("Delete unused", true, "Delete the items that nothing uses"),
        Entry::Node(Node::Class(c)) if !c.is_geometry() => ("Delete", false, "Delete single items from their own menu"),
        _ if category => ("Delete", false, "Delete objects from their class or group"),
        Entry::Item(i) if in_use(m, i) => ("Delete", false, "In use: assign something else first"),
        _ if geometry => ("Delete", count(&objs) > 0, "Delete these objects (can be undone)"),
        _ => ("Delete", true, "Delete this item (can be undone)"),
    };
    item(ui, del_ok, del_text, del_tip, MenuCommand::Delete);
    ui.separator();
    item(ui, count(&kind) > 0, "Select all of this kind", "Select the objects of this kind (properties: the objects that use them)", MenuCommand::SelectKind);
    item(ui, count(&objs) > 0, "Zoom to these", "Zoom the active window to these objects", MenuCommand::ZoomTo);
    ui.separator();
    item(ui, count(&objs) > 0, "Show only these", "Hide every other object in the model windows", MenuCommand::ShowOnly);
    item(ui, count(&objs) > 0, "Hide these", "Hide these objects in the model windows", MenuCommand::Hide);
    item(ui, !state.visibility.is_empty(), "Show all", "Show every hidden object again", MenuCommand::ShowAll);
    if matches!(entry, Entry::Item(Item::MemberSet(_)) | Entry::Node(Node::Class(Class::MemberSets))) {
        ui.separator();
        let frames = entry_frames(state, entry);
        let sheet = frames.iter().any(|&f| crate::design_ui::row_of(state, f).is_some());
        if ui.add_enabled(!frames.is_empty(), egui::Button::new("Overwrites…")).on_hover_text("Select the frames and edit their design overwrites (a set uses those of its first frame with one)").clicked() {
            actions.push(Action::Design(DesignCommand::Overwrites, entry));
            ui.close();
        }
        if ui.add_enabled(sheet, egui::Button::new("Check sheet…")).on_hover_text("Calculation record of the set (run the design first)").on_disabled_hover_text("Run the design first").clicked() {
            actions.push(Action::Design(DesignCommand::CheckSheet, entry));
            ui.close();
        }
    }
}

/// Runs a design command on a design node or member set entry.
pub fn run_design(app: &mut KeystoneApp, nav: &mut Navigator, cmd: DesignCommand, entry: Entry, ctx: &egui::Context) {
    let frames = entry_frames(&app.state, entry);
    let s = &mut app.state;
    match cmd {
        DesignCommand::Select => {
            s.selection.clear();
            s.selection.frames = frames;
            s.status = format!("Selected {} frame(s)", s.selection.frames.len());
            if nav.follow {
                let sel = s.selection.clone();
                zoom_to(s, &sel);
            }
        }
        DesignCommand::Preferences(kind) => crate::design_ui::windows::open_preferences(s, kind),
        DesignCommand::Overwrites => {
            s.selection.clear();
            s.selection.frames = frames;
            app.show_inspector = true;
            app.state.status = "Design overwrites: Design group of the properties panel".into();
        }
        DesignCommand::CheckSheet => {
            let best = frames
                .iter()
                .filter_map(|&f| crate::design_ui::row_of(s, f).map(|(_, r)| (f, r.color_ratio.unwrap_or(-1.0))))
                .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
                .map(|x| x.0);
            if let Some(f) = best {
                s.selection.clear();
                s.selection.frames.insert(f);
                crate::design_ui::sheet::open(s, f);
            }
        }
        DesignCommand::Start(kind) => crate::design_ui::start(s, kind, ctx),
    }
    if let Entry::Item(item) = entry {
        nav.current = Some(item);
    }
    nav.seen = app.state.selection.clone();
}

fn apply(app: &mut KeystoneApp, nav: &mut Navigator, action: Action, ctx: &egui::Context) {
    match action {
        Action::Toggle(node) => {
            let open = nav.expanded.contains(&node);
            nav.set_expanded(node, !open);
        }
        Action::Click(index, modifiers) => {
            let Some(Entry::Item(item)) = nav.rows.get(index).map(|r| r.entry) else { return };
            click_item(app, nav, index, item, modifiers);
        }
        Action::Double(entry) => match entry {
            Entry::Item(Item::Joint(_) | Item::Frame(_) | Item::Area(_)) => {
                let sel = objects(&app.state.model, entry);
                zoom_to(&mut app.state, &sel);
            }
            Entry::Item(_) => run(app, nav, MenuCommand::Edit, entry),
            Entry::Node(n) => {
                let open = nav.expanded.contains(&n);
                nav.set_expanded(n, !open);
            }
        },
        Action::Menu(cmd, entry) => run(app, nav, cmd, entry),
        Action::Design(cmd, entry) => run_design(app, nav, cmd, entry, ctx),
    }
}

/// A click on an object row: selects joints, frames and areas (Ctrl/Cmd adds or
/// removes, Shift adds the range from the last click); picks the drawing
/// section, the shown load pattern or the current item for the others.
fn click_item(app: &mut KeystoneApp, nav: &mut Navigator, index: usize, item: Item, modifiers: Modifiers) {
    let s = &mut app.state;
    match item {
        Item::Joint(_) | Item::Frame(_) | Item::Area(_) => {
            let range_from = nav.anchor.filter(|_| modifiers.shift).and_then(|a| nav.row_of(a));
            if let Some(from) = range_from {
                let (lo, hi) = (from.min(index), from.max(index));
                for r in &nav.rows[lo..=hi] {
                    match r.entry {
                        Entry::Item(Item::Joint(id)) => {
                            s.selection.joints.insert(id);
                        }
                        Entry::Item(Item::Frame(id)) => {
                            s.selection.frames.insert(id);
                        }
                        Entry::Item(Item::Area(id)) => {
                            s.selection.areas.insert(id);
                        }
                        _ => {}
                    }
                }
            } else {
                if !modifiers.command && !modifiers.ctrl {
                    s.selection.clear();
                }
                let sel = &mut s.selection;
                match item {
                    Item::Joint(id) if !sel.joints.insert(id) => {
                        sel.joints.remove(&id);
                    }
                    Item::Frame(id) if !sel.frames.insert(id) => {
                        sel.frames.remove(&id);
                    }
                    Item::Area(id) if !sel.areas.insert(id) => {
                        sel.areas.remove(&id);
                    }
                    _ => {}
                }
                nav.anchor = Some(item);
            }
            if nav.follow {
                let sel = s.selection.clone();
                zoom_to(s, &sel);
            }
        }
        Item::Section(id) => {
            s.active_section = Some(id);
            s.status = format!("Drawing section: {}", s.model.sections.name_of(id));
        }
        Item::ShellSection(id) => {
            s.active_shell_section = Some(id);
            s.status = format!("Area drawing section: {}", s.model.shell_sections.name_of(id));
        }
        Item::Pattern(id) => {
            s.display.loads = if s.display.loads == Some(id) { None } else { Some(id) };
        }
        Item::MemberSet(id) => {
            if !modifiers.command && !modifiers.ctrl {
                s.selection.clear();
            }
            if let Some(set) = s.model.member_sets.get(id) {
                s.selection.frames.extend(set.frames.iter().copied());
            }
            if nav.follow {
                let sel = s.selection.clone();
                zoom_to(s, &sel);
            }
        }
        _ => {}
    }
    nav.current = Some(item);
    // Our own change: do not scroll to it as if it came from a window.
    nav.seen = app.state.selection.clone();
}

/// Runs a context-menu command on a tree entry.
pub fn run(app: &mut KeystoneApp, nav: &mut Navigator, cmd: MenuCommand, entry: Entry) {
    let objs = objects(&app.state.model, entry);
    match cmd {
        MenuCommand::New => new_object(app, entry),
        MenuCommand::Edit => match entry {
            Entry::Item(Item::MemberSet(_)) | Entry::Node(Node::Class(Class::MemberSets)) => {
                app.table_editor.open = true;
                app.table_editor.set_table(crate::table_editor::schema::TableId::MemberSets);
            }
            Entry::Item(item) if item.define_item().is_some() => {
                app.dialogs.edit_item(&app.state, item.define_item().expect("define item"));
                nav.current = Some(item);
            }
            _ if entry.class().is_some_and(Class::is_geometry) => {
                app.state.selection = objs;
                app.show_inspector = true;
                app.state.status = "Edit the selected objects in the inspector".into();
            }
            Entry::Node(Node::Class(_)) => new_object(app, entry),
            _ => {}
        },
        MenuCommand::Delete => delete(&mut app.state, entry),
        MenuCommand::SelectKind => {
            let sel = kind_objects(&app.state.model, entry);
            let n = count(&sel);
            app.state.selection = sel;
            app.state.status = format!("Selected {n} object(s)");
            if nav.follow {
                let sel = app.state.selection.clone();
                zoom_to(&mut app.state, &sel);
            }
        }
        MenuCommand::ShowOnly => show_only(&mut app.state, &objs),
        MenuCommand::Hide => hide(&mut app.state, &objs),
        MenuCommand::ShowAll => show_all(&mut app.state),
        MenuCommand::ZoomTo => zoom_to(&mut app.state, &objs),
    }
    nav.seen = app.state.selection.clone();
}

/// "New…": drawing tools for joints, frames and areas (with the group's
/// section), the define window for everything else.
fn new_object(app: &mut KeystoneApp, entry: Entry) {
    let d = &mut app.dialogs;
    match entry {
        _ if entry.class() == Some(Class::MemberSets) => {
            let frames = app.state.selection.frames.clone();
            let mut probe = app.state.model.clone();
            match keystone_core::member_set::create_member_set(&mut probe, &frames, None) {
                Ok(id) => {
                    let name = probe.member_sets[id].name.clone();
                    app.state.edit(&format!("Created member set {name} from {} frame(s)", frames.len()), |m| {
                        let _ = keystone_core::member_set::create_member_set(m, &frames, Some(&name));
                    });
                }
                Err(e) => app.state.status = format!("New member set: select the frames of one continuous member first ({e})"),
            }
        }
        Entry::Node(Node::FramesOf(s)) => {
            app.state.active_section = Some(s);
            app.set_tool(Tool::DrawFrame);
        }
        Entry::Node(Node::AreasOf(s)) => {
            app.state.active_shell_section = Some(s);
            app.set_tool(Tool::DrawArea);
        }
        _ => match entry.class() {
            Some(Class::Joints) => app.set_tool(Tool::DrawJoint),
            Some(Class::Frames) => app.set_tool(Tool::DrawFrame),
            Some(Class::Areas) => app.set_tool(Tool::DrawArea),
            Some(Class::Materials) => d.materials.open = true,
            Some(Class::Sections) => d.sections.open = true,
            Some(Class::ShellSections) => d.shell_sections.open = true,
            Some(Class::Diaphragms) => d.diaphragms.open(),
            Some(Class::Patterns) => d.patterns.open(),
            Some(Class::Cases) => d.cases.open = true,
            Some(Class::Combos) => d.combos.open = true,
            Some(Class::Spectra) => d.spectra.open = true,
            Some(Class::TimeFunctions) => d.time_functions.open(),
            Some(Class::SteelDesign) => crate::design_ui::windows::open_preferences(&mut app.state, crate::design_ui::DesignKind::Steel),
            Some(Class::ConcreteDesign) => crate::design_ui::windows::open_preferences(&mut app.state, crate::design_ui::DesignKind::Concrete),
            Some(Class::MemberSets | Class::DesignOverwrites | Class::DesignUnsupported) | None => {}
        },
    }
}

/// A full-width selectable line with faint detail text on the right.
fn list_row(ui: &mut Ui, selected: bool, text: &str, detail: &str, indent: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, text));
    if ui.is_rect_visible(rect) {
        let visuals = ui.visuals();
        let painter = ui.painter_at(rect);
        if selected {
            painter.rect_filled(rect, CornerRadius::same(2), visuals.selection.bg_fill);
        } else if resp.hovered() {
            painter.rect_filled(rect, CornerRadius::same(2), visuals.widgets.hovered.weak_bg_fill);
        }
        let fg = if selected { visuals.selection.stroke.color } else { visuals.text_color() };
        let cy = rect.center().y;
        painter.text(pos2(rect.left() + 6.0 + indent, cy), Align2::LEFT_CENTER, text, FontId::proportional(12.5), fg);
        let dc = if selected { fg.gamma_multiply(0.75) } else { visuals.weak_text_color() };
        painter.text(pos2(rect.right() - 6.0, cy), Align2::RIGHT_CENTER, detail, FontId::proportional(11.0), dc);
    }
    resp
}

// ---------------------------------------------------------------------------------------------
// Display tab
// ---------------------------------------------------------------------------------------------

fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).strong());
}

fn swatch(ui: &mut Ui, color: Color32, text: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::same(2), color);
        ui.label(RichText::new(text).size(11.5));
    });
}

fn unpack(c: u32) -> Color32 {
    let [r, g, b, _] = c.to_le_bytes();
    Color32::from_rgb(r, g, b)
}

fn display_tab(ui: &mut Ui, s: &mut State) {
    let d = &mut s.display;
    heading(ui, "Objects");
    ui.checkbox(&mut d.show_joints, "Joints");
    ui.checkbox(&mut d.show_frames, "Frames");
    ui.checkbox(&mut d.show_areas, "Areas");
    ui.checkbox(&mut d.show_supports, "Supports");
    ui.checkbox(&mut d.local_axes, "Frame local axes");

    heading(ui, "Labels");
    ui.checkbox(&mut d.joint_labels, "Joint labels");
    ui.checkbox(&mut d.frame_labels, "Frame and area labels");
    ui.checkbox(&mut d.section_labels, "Section names");

    heading(ui, "Load display");
    let current = d.loads.and_then(|p| s.model.patterns.get(p)).map_or("None".to_string(), |p| p.name.clone());
    egui::ComboBox::from_id_salt("nav_loads").selected_text(current).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
        ui.selectable_value(&mut d.loads, None, "None");
        for (id, p) in s.model.patterns.iter() {
            ui.selectable_value(&mut d.loads, Some(id), &p.name);
        }
    });

    heading(ui, "Colours");
    ui.radio_value(&mut d.color_mode, ColorMode::Section, "By section");
    ui.radio_value(&mut d.color_mode, ColorMode::Material, "By material");
    ui.radio_value(&mut d.color_mode, ColorMode::ObjectType, "By object type");
    ui.add_space(2.0);
    let m = &s.model;
    match d.color_mode {
        ColorMode::Section => {
            let solid = s.gpu && s.display_mode == DisplayMode::Extruded;
            for (id, x) in m.sections.iter() {
                let c = if solid { unpack(mesh_builder::section_color(id)) } else { crate::viewport::section_color(id) };
                swatch(ui, c, &x.name);
            }
            for (id, x) in m.shell_sections.iter() {
                let c = if solid { unpack(mesh_builder::shell_color(id)) } else { crate::viewport::shell_color(id) };
                swatch(ui, c, &x.name);
            }
        }
        ColorMode::Material => {
            for (id, x) in m.materials.iter() {
                swatch(ui, unpack(mesh_builder::material_color(id)), &x.name);
            }
        }
        ColorMode::ObjectType => {
            for t in ObjectType::ALL {
                swatch(ui, unpack(t.color()), t.label());
            }
        }
    }

    heading(ui, "Hidden objects");
    if s.visibility.is_empty() {
        ui.label(RichText::new("Nothing hidden in the active window. Right-click a tree entry to hide objects or show only some.").weak());
    } else {
        let (j, f, a) = s.visibility.hidden_counts();
        ui.label(format!("{j} joint(s), {f} frame(s), {a} area(s) hidden in the active window"));
        if ui.button("Show all objects").clicked() {
            show_all(s);
        }
    }

    heading(ui, "Projection");
    ui.checkbox(&mut s.camera.perspective, "Perspective (active window)");
}

// ---------------------------------------------------------------------------------------------
// Views tab
// ---------------------------------------------------------------------------------------------

fn views_tab(ui: &mut Ui, app: &mut KeystoneApp) {
    heading(ui, "Model windows");
    let modes = app.windows.modes(&app.state);
    let mut activate = None;
    for k in 0..app.windows.len() {
        let solid = app.state.gpu && modes[k] == DisplayMode::Extruded;
        let text = format!("{}  {}", k + 1, app.windows.title(&app.state, k));
        let active = k == app.windows.active;
        let resp = list_row(ui, active, &text, if solid { "solid" } else { "wireframe" }, 0.0).on_hover_text("Click to make this the active window");
        if resp.clicked() {
            activate = Some(k);
        }
    }
    if let Some(k) = activate {
        app.windows.activate(&mut app.state, k);
    }
    ui.label(RichText::new("Commands, display options and the drawing tools work on the active window.").weak());

    heading(ui, "Saved views");
    let mut restore = None;
    for (k, v) in app.state.saved_views.iter().enumerate() {
        let detail = v.view_plane.label(&app.state.model.grid, &app.state.units());
        let resp = named(list_row(ui, false, &v.name, &detail, 0.0), &format!("Restore view {}", v.name), false);
        if resp.on_hover_text("Click to show this view in the active window").clicked() {
            restore = Some(k);
        }
    }
    if let Some(k) = restore {
        app.state.restore_view(k);
    }
    if app.state.saved_views.is_empty() {
        ui.label(RichText::new("None yet. A saved view keeps the camera, plane, display options, partial view and clipping of a window.").weak());
    }
    ui.horizontal(|ui| {
        if ui.button("Save current view…").on_hover_text("Save the active window's view under a name").clicked() {
            app.view_tools.open_save(&app.state);
        }
        if ui.add_enabled(!app.state.saved_views.is_empty(), egui::Button::new("Manage…")).on_hover_text("Rename or delete saved views").clicked() {
            app.view_tools.manager_open = true;
        }
    });
}

// ---------------------------------------------------------------------------------------------
// Results tab
// ---------------------------------------------------------------------------------------------

fn results_tab(ui: &mut Ui, app: &mut KeystoneApp) {
    let Some(res) = app.state.results.clone() else {
        heading(ui, "Results");
        if app.state.job.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Analysing…");
            });
        } else {
            ui.label(RichText::new("No results yet. Run the analysis to show deformed shapes, forces, reactions and modes here.").weak());
            if ui.button("Run the analysis").clicked() {
                let ctx = ui.ctx().clone();
                app.state.run_analysis(&ctx);
            }
        }
        return;
    };
    let s = &mut app.state;
    let model = &s.model;
    let sources = keystone_io::tables::static_sources(model, &res);
    let modal: Vec<(CaseId, String)> = model.cases.iter().filter(|(id, _)| res.modal(*id).is_some()).map(|(id, c)| (id, c.name.clone())).collect();
    let src = match s.result_view {
        ResultView::Deformed(x) | ResultView::Forces(x, _) | ResultView::Reactions(x) | ResultView::AreaForces(x, _) => Some(x),
        _ => sources.first().map(|x| x.0),
    };
    let mut view = s.result_view;
    let design_on = crate::design_ui::display_active(s);
    let has_design = crate::design_ui::valid_runs(s).next().is_some();
    let mut design_pick = None;

    heading(ui, "Show");
    let radio = |ui: &mut Ui, on: bool, enabled: bool, text: &str| ui.add_enabled(enabled, egui::RadioButton::new(on, text)).clicked();
    if radio(ui, view == ResultView::None && !design_on, true, "Undeformed model") {
        view = ResultView::None;
        design_pick = Some(false);
    }
    if let Some(src) = src {
        if radio(ui, matches!(view, ResultView::Deformed(_)), true, "Deformed shape") {
            view = ResultView::Deformed(src);
        }
        if radio(ui, matches!(view, ResultView::Forces(..)), !model.frames.is_empty(), "Frame forces") {
            view = ResultView::Forces(src, 5);
        }
        if radio(ui, matches!(view, ResultView::AreaForces(..)), !model.areas.is_empty(), "Shell forces") {
            view = ResultView::AreaForces(src, 3);
        }
        if radio(ui, matches!(view, ResultView::Reactions(_)), true, "Support reactions") {
            view = ResultView::Reactions(src);
        }
    }
    if let Some((case, _)) = modal.first() {
        if radio(ui, matches!(view, ResultView::Mode(..)), true, "Mode shapes") {
            view = ResultView::Mode(*case, 0);
        }
    }
    if has_design && radio(ui, design_on && view == ResultView::None, true, "Design ratios") {
        view = ResultView::None;
        design_pick = Some(true);
    }

    match &mut view {
        ResultView::Forces(_, comp) => {
            heading(ui, "Component");
            ui.horizontal_wrapped(|ui| {
                for (k, n) in FORCE_LABELS.iter().enumerate() {
                    ui.selectable_value(comp, k, *n);
                }
            });
            ui.checkbox(&mut s.display.fill_diagrams, "Fill diagrams");
            ui.checkbox(&mut s.display.show_values, "Show values");
        }
        ResultView::AreaForces(_, comp) => {
            heading(ui, "Component");
            ui.horizontal_wrapped(|ui| {
                for (k, n) in RESULTANT_LABELS.iter().enumerate() {
                    ui.selectable_value(comp, k, *n);
                }
            });
            ui.label(RichText::new("Per unit length in area local axes (F membrane, M bending, V shear).").weak().size(11.0));
        }
        _ => {}
    }

    match &mut view {
        ResultView::Mode(case, k) => {
            heading(ui, "Modal case");
            for (id, name) in &modal {
                let n = res.modal(*id).map_or(0, |m| m.modes.len());
                if list_row(ui, *case == *id, name, &plural(n as u32, "mode"), 0.0).clicked() && *case != *id {
                    *case = *id;
                    *k = 0;
                }
            }
            if let Some(m) = res.modal(*case).filter(|m| !m.modes.is_empty()) {
                let n = m.modes.len();
                let mut one_based = (*k + 1).min(n);
                ui.horizontal(|ui| {
                    ui.label("Mode");
                    if named(ui.small_button("<"), "Previous mode", false).on_hover_text("Previous mode").clicked() && one_based > 1 {
                        one_based -= 1;
                    }
                    ui.add(egui::DragValue::new(&mut one_based).range(1..=n));
                    if named(ui.small_button(">"), "Next mode", false).on_hover_text("Next mode").clicked() && one_based < n {
                        one_based += 1;
                    }
                    ui.label(format!("of {n}"));
                });
                *k = one_based - 1;
                let mode = &m.modes[*k];
                ui.label(format!("T = {} s   f = {} Hz", fmt_num(mode.period), fmt_num(mode.frequency)));
                ui.label(RichText::new(format!("Mass ratio UX {:.3}  UY {:.3}  UZ {:.3}", mode.mass_ratio[0], mode.mass_ratio[1], mode.mass_ratio[2])).weak());
            }
            ui.checkbox(&mut s.display.animate, "Animate");
        }
        ResultView::None => {}
        ResultView::Deformed(cur) | ResultView::Forces(cur, _) | ResultView::Reactions(cur) | ResultView::AreaForces(cur, _) => {
            heading(ui, "Case or combination");
            let kind_of = |x: ResultSource| match x {
                ResultSource::Combo(_) => 3,
                ResultSource::Case(id) => match model.cases.get(id).map(|c| &c.kind) {
                    Some(LoadCaseKind::ResponseSpectrum { .. }) => 1,
                    Some(LoadCaseKind::LinearTimeHistory { .. }) => 2,
                    _ => 0,
                },
            };
            let groups = ["Static cases", "Response spectrum cases", "Time history cases", "Combinations"];
            for (g, title) in groups.iter().enumerate() {
                let members: Vec<&(ResultSource, String)> = sources.iter().filter(|x| kind_of(x.0) == g).collect();
                if members.is_empty() {
                    continue;
                }
                ui.label(RichText::new(*title).weak().size(11.0));
                for (x, name) in members {
                    let detail = if g == 1 || g == 2 { "envelope" } else { "" };
                    if list_row(ui, *cur == *x, name, detail, 8.0).clicked() {
                        *cur = *x;
                    }
                }
            }
            if sources.iter().any(|x| kind_of(x.0) == 2) && ui.button("Time history plot…").clicked() {
                app.dialogs.time_history_plot.open = true;
            }
        }
    }

    if !matches!(view, ResultView::None | ResultView::AreaForces(..)) {
        heading(ui, "Scale");
        ui.add(egui::Slider::new(&mut s.display.scale, 0.05..=20.0).logarithmic(true));
    }
    s.result_view = view;
    if let Some(on) = design_pick {
        crate::design_ui::set_display(s, on);
    }
    if crate::design_ui::display_active(s) && crate::design_ui::navigator_section(ui, s) {
        app.table_editor.open = true;
        app.table_editor.set_table(crate::table_editor::schema::TableId::Result(crate::table_editor::schema::ResultTable::Design));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slab() -> Model {
        templates::slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2)
    }

    fn open_all(m: &Model) -> HashSet<Node> {
        let mut e: HashSet<Node> = Category::ALL.iter().map(|&c| Node::Category(c)).collect();
        for c in Category::ALL {
            for &k in c.classes() {
                e.insert(Node::Class(k));
            }
        }
        for g in class_groups(m, Class::Frames, "").into_iter().chain(class_groups(m, Class::Joints, "")).chain(class_groups(m, Class::Areas, "")) {
            e.insert(g.0.unwrap());
        }
        e
    }

    #[test]
    fn collapsed_tree_lists_categories_and_classes_with_counts() {
        let m = slab();
        let rows = build_tree(&m, &Navigator::default().expanded, "");
        let classes: usize = Category::ALL.iter().map(|c| c.classes().len()).sum();
        assert_eq!(rows.len(), Category::ALL.len() + classes);
        let frames = rows.iter().find(|r| r.entry == Entry::Node(Node::Class(Class::Frames))).unwrap();
        assert_eq!(frames.count as usize, m.frames.len());
    }

    #[test]
    fn expanded_tree_groups_frames_by_section_and_joints_by_level() {
        let m = slab();
        let rows = build_tree(&m, &open_all(&m), "");
        let leaves = |pred: fn(&Item) -> bool| rows.iter().filter(|r| matches!(r.entry, Entry::Item(i) if pred(&i))).count();
        assert_eq!(leaves(|i| matches!(i, Item::Frame(_))), m.frames.len());
        assert_eq!(leaves(|i| matches!(i, Item::Joint(_))), m.joints.len());
        assert_eq!(leaves(|i| matches!(i, Item::Area(_))), m.areas.len());
        // Three levels (Z = 0, 3.5, 7).
        assert_eq!(rows.iter().filter(|r| matches!(r.entry, Entry::Node(Node::Level(_)))).count(), 3);
        // Every frame sits right below the group of its section.
        let mut group = None;
        for r in &rows {
            match r.entry {
                Entry::Node(Node::FramesOf(s)) => group = Some(s),
                Entry::Item(Item::Frame(f)) => assert_eq!(Some(m.frames[f].section), group),
                _ => {}
            }
        }
    }

    #[test]
    fn search_keeps_matching_objects_and_opens_their_folders() {
        let m = slab();
        let name = m.sections.values().next().unwrap().name.clone();
        let rows = build_tree(&m, &HashSet::new(), &name.to_lowercase());
        assert!(rows.iter().any(|r| r.entry == Entry::Item(Item::Section(m.sections.find(&name).unwrap()))));
        // The frames of that section are listed through their group.
        let n = m.frames.values().filter(|f| m.sections.name_of(f.section) == name).count();
        assert!(n > 0);
        assert!(rows.iter().filter(|r| matches!(r.entry, Entry::Item(Item::Frame(_)))).count() >= n);
        assert!(build_tree(&m, &HashSet::new(), "no such name").is_empty());
    }

    #[test]
    fn large_classes_build_quickly() {
        let m = templates::slab_building(10, 6.0, 10, 5.0, 8, 3.5, 2);
        assert!(m.frames.len() > 2000 && m.areas.len() > 1000 && m.joints.len() > 1500, "{} {} {}", m.frames.len(), m.areas.len(), m.joints.len());
        let t = std::time::Instant::now();
        let rows = build_tree(&m, &open_all(&m), "");
        assert!(rows.len() > m.frames.len() + m.areas.len() + m.joints.len());
        assert!(t.elapsed().as_secs_f64() < 1.0, "tree build took {:?}", t.elapsed());
    }

    #[test]
    fn properties_stand_for_the_objects_that_use_them() {
        let m = slab();
        let conc = m.materials.find("CONC").unwrap();
        let o = objects(&m, Entry::Item(Item::Material(conc)));
        assert_eq!(o.areas.len(), m.areas.len());
        let sec = m.frames.values().next().unwrap().section;
        let o = objects(&m, Entry::Item(Item::Section(sec)));
        assert!(o.frames.iter().all(|&f| m.frames[f].section == sec) && !o.frames.is_empty());
        let d = m.diaphragms.first_id().unwrap();
        let o = objects(&m, Entry::Item(Item::Diaphragm(d)));
        assert!(!o.joints.is_empty() && o.frames.is_empty());
        // A frame leaf selects all frames as "its kind".
        let f = m.frames.first_id().unwrap();
        assert_eq!(kind_objects(&m, Entry::Item(Item::Frame(f))).frames.len(), m.frames.len());
    }

    #[test]
    fn show_only_and_hide_and_show_all() {
        let mut s = State::new(slab());
        let sec = s.model.frames.values().next().unwrap().section;
        let keep = objects(&s.model, Entry::Node(Node::FramesOf(sec)));
        let rev = s.visibility.rev();
        show_only(&mut s, &keep);
        assert_ne!(s.visibility.rev(), rev);
        let (_, nf, na) = s.visibility.hidden_counts();
        assert_eq!(nf, s.model.frames.len() - keep.frames.len());
        assert_eq!(na, s.model.areas.len());
        // Joints of the kept frames stay visible.
        for &f in &keep.frames {
            assert!(s.visibility.joint_visible(s.model.frames[f].joint_i));
        }
        show_all(&mut s);
        assert!(s.visibility.is_empty());
        let areas = objects(&s.model, Entry::Node(Node::Class(Class::Areas)));
        hide(&mut s, &areas);
        let (_, nf, na) = s.visibility.hidden_counts();
        assert_eq!(na, s.model.areas.len());
        assert_eq!(nf, 0);
    }

    #[test]
    fn delete_respects_properties_in_use() {
        let mut app = KeystoneApp::new(None);
        app.state.replace_model(slab(), None);
        let mut nav = Navigator::default();
        let used = app.state.model.frames.values().next().unwrap().section;
        let n = app.state.model.sections.len();
        run(&mut app, &mut nav, MenuCommand::Delete, Entry::Item(Item::Section(used)));
        assert_eq!(app.state.model.sections.len(), n, "a section in use was deleted");
        assert!(app.state.status.contains("in use"));
        run(&mut app, &mut nav, MenuCommand::Delete, Entry::Node(Node::Class(Class::Sections)));
        assert!(app.state.model.sections.len() < n, "unused sections were kept");
        assert!(app.state.model.sections.values().count() > 0);
        let frames = app.state.model.frames.len();
        let first = app.state.model.frames.first_id().unwrap();
        run(&mut app, &mut nav, MenuCommand::Delete, Entry::Item(Item::Frame(first)));
        assert_eq!(app.state.model.frames.len(), frames - 1);
        app.state.undo();
        assert_eq!(app.state.model.frames.len(), frames);
    }

    #[test]
    fn edit_opens_the_define_window_at_the_item() {
        let mut app = KeystoneApp::new(None);
        app.state.replace_model(slab(), None);
        let mut nav = Navigator::default();
        let last = app.state.model.sections.ids().last().unwrap();
        run(&mut app, &mut nav, MenuCommand::Edit, Entry::Item(Item::Section(last)));
        assert!(app.dialogs.sections.open);
        run(&mut app, &mut nav, MenuCommand::New, Entry::Node(Node::Class(Class::Areas)));
        assert_eq!(app.state.tool, Tool::DrawArea);
        run(&mut app, &mut nav, MenuCommand::SelectKind, Entry::Node(Node::Class(Class::Joints)));
        assert_eq!(app.state.selection.joints.len(), app.state.model.joints.len());
    }

    #[test]
    fn a_new_model_resets_the_tree() {
        let mut s = State::new(slab());
        let mut nav = Navigator::default();
        nav.track_selection(&s);
        nav.set_expanded(Node::Class(Class::Frames), true);
        nav.set_expanded(Node::FramesOf(s.model.sections.first_id().unwrap()), true);
        nav.tab = Tab::Display;
        s.replace_model(templates::portal_frame_2d(1, 6.0, 1, 3.5), None);
        nav.track_selection(&s);
        assert!(!nav.is_expanded(Node::Class(Class::Frames)));
        assert!(nav.is_expanded(Node::Category(Category::Structure)));
        assert_eq!(nav.tab, Tab::Display);
    }

    #[test]
    fn picks_in_a_window_reveal_the_tree_entry() {
        let mut s = State::new(slab());
        let mut nav = Navigator::default();
        nav.track_selection(&s);
        let f = s.model.frames.ids().nth(5).unwrap();
        s.selection.frames.insert(f);
        nav.track_selection(&s);
        nav.refresh(&s.model, s.model_rev);
        assert_eq!(nav.reveal, Some(Item::Frame(f)));
        assert!(nav.row_of(Item::Frame(f)).is_some(), "the frame's folders were not opened");
        // Unchanged selection: nothing new to reveal.
        nav.reveal = None;
        nav.track_selection(&s);
        assert_eq!(nav.reveal, None);
    }
}
