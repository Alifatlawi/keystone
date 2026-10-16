//! The input tables: their columns, the model object behind each row, and the
//! conversion of objects to cells and of edited cells back to objects.
//!
//! Edits work on a copy of the row's object ([`Obj`]): cells are set one at a
//! time (each may fail), the object is checked as a whole ([`validate`]) and
//! only then written back to the model ([`put`] / [`insert`]). That keeps
//! every edit atomic and lets the table editor apply it as one undoable step.

use super::parse::*;
use keystone_core::*;
use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap};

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
    /// Steel and concrete design results (one row per designed member).
    Design,
}

impl ResultTable {
    pub const ALL: [ResultTable; 10] = [
        Self::JointDisplacements,
        Self::JointReactions,
        Self::BaseReactions,
        Self::FrameForces,
        Self::AreaForces,
        Self::ModalPeriods,
        Self::ModalParticipation,
        Self::SpectrumModes,
        Self::JointTimeHistories,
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
    /// Member sets (frames designed as one member).
    MemberSets,
    Materials,
    FrameSections,
    ShellSections,
    Patterns,
    JointLoads,
    FrameLoads,
    AreaLoads,
    Cases,
    Combos,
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
            Self::Geometry => &[Joints, Frames, Areas, MemberSets],
            Self::Properties => &[Materials, FrameSections, ShellSections],
            Self::Loads => &[Patterns, JointLoads, FrameLoads, AreaLoads, Cases, Combos],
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
            Self::MemberSets => "Member sets",
            Self::Materials => "Materials",
            Self::FrameSections => "Frame sections",
            Self::ShellSections => "Shell sections",
            Self::Patterns => "Load patterns",
            Self::JointLoads => "Joint loads",
            Self::FrameLoads => "Frame loads",
            Self::AreaLoads => "Area loads",
            Self::Cases => "Load cases",
            Self::Combos => "Combinations",
            Self::Result(r) => r.title(),
        }
    }

    pub fn category(self) -> Category {
        match self {
            Self::Joints | Self::Frames | Self::Areas | Self::MemberSets => Category::Geometry,
            Self::Materials | Self::FrameSections | Self::ShellSections => Category::Properties,
            Self::Result(_) => Category::Results,
            _ => Category::Loads,
        }
    }

    pub fn is_result(self) -> bool {
        matches!(self, Self::Result(_))
    }

    /// Rows are the joints, frames or areas themselves: the row selection is the
    /// object selection of the model windows.
    pub fn rows_are_objects(self) -> bool {
        matches!(self, Self::Joints | Self::Frames | Self::Areas)
    }

    /// Rows can be added (button, or pasting unknown names).
    pub fn can_add(self) -> bool {
        !matches!(self, Self::Cases | Self::Result(_))
    }

    pub fn can_delete(self) -> bool {
        !self.is_result()
    }

    /// Load tables are matched by pattern and object rather than by name.
    pub fn is_load(self) -> bool {
        matches!(self, Self::JointLoads | Self::FrameLoads | Self::AreaLoads)
    }
}

/// What a column holds and how it is edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColKind {
    /// The unique object name (also the key for pasting).
    Name,
    /// A number in display units.
    Num,
    /// A yes/no flag shown as a check box.
    Bool,
    /// One of a list of names or labels.
    Choice,
    /// Free text (object names, lists).
    Text,
    /// A load value whose unit depends on the load type.
    LoadValue,
    /// Computed, read-only.
    Fixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Col {
    pub title: &'static str,
    pub kind: ColKind,
    pub q: Option<Quantity>,
}

impl Col {
    pub fn editable(&self) -> bool {
        self.kind != ColKind::Fixed
    }

    /// Header with the display unit, e.g. "X (m)".
    pub fn header(&self, units: &UnitSystem) -> String {
        match self.q.map(|q| q.label(units)).filter(|l| !l.is_empty()) {
            Some(l) => format!("{} ({l})", self.title),
            None => self.title.to_string(),
        }
    }
}

const fn name() -> Col {
    Col {
        title: "Name",
        kind: ColKind::Name,
        q: None,
    }
}
const fn num(title: &'static str, q: Quantity) -> Col {
    Col {
        title,
        kind: ColKind::Num,
        q: Some(q),
    }
}
const fn flag(title: &'static str) -> Col {
    Col {
        title,
        kind: ColKind::Bool,
        q: None,
    }
}
const fn choice(title: &'static str) -> Col {
    Col {
        title,
        kind: ColKind::Choice,
        q: None,
    }
}
const fn text(title: &'static str) -> Col {
    Col {
        title,
        kind: ColKind::Text,
        q: None,
    }
}
const fn value(title: &'static str) -> Col {
    Col {
        title,
        kind: ColKind::LoadValue,
        q: None,
    }
}
const fn fixed(title: &'static str, q: Option<Quantity>) -> Col {
    Col {
        title,
        kind: ColKind::Fixed,
        q,
    }
}

use Quantity as Q;

const JOINT_COLS: &[Col] = &[
    name(),
    num("X", Q::Length),
    num("Y", Q::Length),
    num("Z", Q::Length),
    flag("UX"),
    flag("UY"),
    flag("UZ"),
    flag("RX"),
    flag("RY"),
    flag("RZ"),
    choice("Diaphragm"),
];
const FRAME_COLS: &[Col] = &[
    name(),
    text("Joint I"),
    text("Joint J"),
    choice("Section"),
    num("Angle", Q::Angle),
    fixed("Releases", None),
    num("Offset I", Q::Length),
    num("Offset J", Q::Length),
    num("Rigid factor", Q::Dimensionless),
    fixed("Length", Some(Q::Length)),
];
const AREA_COLS: &[Col] = &[
    name(),
    text("Joints"),
    choice("Shell section"),
    fixed("Area", Some(Q::Area)),
];
const MEMBER_SET_COLS: &[Col] = &[
    name(),
    text("Frames"),
    fixed("Length", Some(Q::Length)),
    fixed("Section", None),
    fixed("Continuity", None),
];
const MATERIAL_COLS: &[Col] = &[
    name(),
    choice("Type"),
    num("E", Q::Stress),
    num("Poisson", Q::Dimensionless),
    num("Thermal coeff.", Q::ThermalCoefficient),
    num("Unit weight", Q::UnitWeight),
    num("Unit mass", Q::MassDensity),
    num("Fy", Q::Stress),
    num("Fu", Q::Stress),
    num("f'c", Q::Stress),
];
const SECTION_COLS: &[Col] = &[
    name(),
    choice("Material"),
    choice("Shape"),
    num("Depth", Q::Length),
    num("Width", Q::Length),
    num("Flange thk.", Q::Length),
    num("Web thk.", Q::Length),
    fixed("Area", Some(Q::Area)),
    fixed("I33", Some(Q::Inertia)),
    fixed("I22", Some(Q::Inertia)),
];
const SHELL_COLS: &[Col] = &[
    name(),
    choice("Material"),
    choice("Type"),
    num("Thickness", Q::Length),
    num("Membrane factor", Q::Dimensionless),
    num("Bending factor", Q::Dimensionless),
];
const PATTERN_COLS: &[Col] = &[
    name(),
    choice("Type"),
    num("Self-weight factor", Q::Dimensionless),
];
const JOINT_LOAD_COLS: &[Col] = &[
    choice("Pattern"),
    text("Joint"),
    num("FX", Q::Force),
    num("FY", Q::Force),
    num("FZ", Q::Force),
    num("MX", Q::Moment),
    num("MY", Q::Moment),
    num("MZ", Q::Moment),
];
const FRAME_LOAD_COLS: &[Col] = &[
    choice("Pattern"),
    text("Frame"),
    choice("Type"),
    choice("Direction"),
    num("Rel. start", Q::Dimensionless),
    num("Rel. end", Q::Dimensionless),
    value("Value start"),
    value("Value end"),
    fixed("Unit", None),
];
const AREA_LOAD_COLS: &[Col] = &[
    choice("Pattern"),
    text("Area"),
    choice("Type"),
    choice("Direction"),
    value("Value"),
    fixed("Unit", None),
];
const CASE_COLS: &[Col] = &[name(), fixed("Type", None), fixed("Details", None)];
const COMBO_COLS: &[Col] = &[name(), choice("Type"), text("Items")];

/// Columns of an input table (result tables take theirs from the result builders).
pub fn columns(t: TableId) -> &'static [Col] {
    match t {
        TableId::Joints => JOINT_COLS,
        TableId::Frames => FRAME_COLS,
        TableId::Areas => AREA_COLS,
        TableId::MemberSets => MEMBER_SET_COLS,
        TableId::Materials => MATERIAL_COLS,
        TableId::FrameSections => SECTION_COLS,
        TableId::ShellSections => SHELL_COLS,
        TableId::Patterns => PATTERN_COLS,
        TableId::JointLoads => JOINT_LOAD_COLS,
        TableId::FrameLoads => FRAME_LOAD_COLS,
        TableId::AreaLoads => AREA_LOAD_COLS,
        TableId::Cases => CASE_COLS,
        TableId::Combos => COMBO_COLS,
        TableId::Result(_) => &[],
    }
}

/// Identifies the model object behind a row. Loads are stored in lists and are
/// identified by their position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RowKey {
    Joint(JointId),
    Frame(FrameId),
    Area(AreaId),
    MemberSet(MemberSetId),
    Material(MaterialId),
    Section(SectionId),
    Shell(ShellSectionId),
    Pattern(PatternId),
    JointLoad(usize),
    FrameLoad(usize),
    AreaLoad(usize),
    Case(CaseId),
    Combo(ComboId),
    /// A row of a result table.
    Result(usize),
}

/// A joint, frame or area that a row is about (for selection).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjRef {
    Joint(JointId),
    Frame(FrameId),
    Area(AreaId),
}

impl ObjRef {
    pub fn is_selected(self, sel: &crate::state::Selection) -> bool {
        match self {
            Self::Joint(j) => sel.joints.contains(&j),
            Self::Frame(f) => sel.frames.contains(&f),
            Self::Area(a) => sel.areas.contains(&a),
        }
    }

    pub fn set_selected(self, sel: &mut crate::state::Selection, on: bool) {
        fn set<T: Ord>(s: &mut BTreeSet<T>, v: T, on: bool) {
            if on {
                s.insert(v);
            } else {
                s.remove(&v);
            }
        }
        match self {
            Self::Joint(j) => set(&mut sel.joints, j, on),
            Self::Frame(f) => set(&mut sel.frames, f, on),
            Self::Area(a) => set(&mut sel.areas, a, on),
        }
    }
}

/// A copy of the object behind a row.
#[derive(Debug, Clone, PartialEq)]
pub enum Obj {
    Joint(Joint),
    Frame(Frame),
    Area(Area),
    MemberSet(MemberSet),
    Material(Material),
    Section(FrameSection),
    Shell(ShellSection),
    Pattern(LoadPattern),
    JointLoad(JointLoad),
    FrameLoad(FrameLoad),
    AreaLoad(AreaLoad),
    Case(LoadCase),
    Combo(Combination),
}

/// One displayed row.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub key: RowKey,
    /// The joint, frame or area the row is about.
    pub obj: Option<ObjRef>,
    pub cells: Vec<String>,
}

/// Read access to the model with fast name lookups for the large arenas.
pub struct Ctx<'a> {
    pub model: &'a Model,
    pub units: UnitSystem,
    joints: OnceCell<HashMap<&'a str, JointId>>,
    frames: OnceCell<HashMap<&'a str, FrameId>>,
    areas: OnceCell<HashMap<&'a str, AreaId>>,
}

fn index<I: EntityId, T: Named>(arena: &Arena<I, T>) -> HashMap<&str, I> {
    let mut map = HashMap::with_capacity(arena.len());
    for (id, v) in arena.iter() {
        map.entry(v.name()).or_insert(id);
    }
    map
}

impl<'a> Ctx<'a> {
    pub fn new(model: &'a Model) -> Self {
        Self {
            model,
            units: model.display_units,
            joints: OnceCell::new(),
            frames: OnceCell::new(),
            areas: OnceCell::new(),
        }
    }

    pub fn joint(&self, name: &str) -> Option<JointId> {
        self.joints
            .get_or_init(|| index(&self.model.joints))
            .get(name.trim())
            .copied()
    }

    pub fn frame(&self, name: &str) -> Option<FrameId> {
        self.frames
            .get_or_init(|| index(&self.model.frames))
            .get(name.trim())
            .copied()
    }

    pub fn area(&self, name: &str) -> Option<AreaId> {
        self.areas
            .get_or_init(|| index(&self.model.areas))
            .get(name.trim())
            .copied()
    }

    /// The row of a named table with this name.
    pub fn find(&self, t: TableId, name: &str) -> Option<RowKey> {
        let m = self.model;
        let n = name.trim();
        match t {
            TableId::Joints => self.joint(n).map(RowKey::Joint),
            TableId::Frames => self.frame(n).map(RowKey::Frame),
            TableId::Areas => self.area(n).map(RowKey::Area),
            TableId::MemberSets => m.member_sets.find(n).map(RowKey::MemberSet),
            TableId::Materials => m.materials.find(n).map(RowKey::Material),
            TableId::FrameSections => m.sections.find(n).map(RowKey::Section),
            TableId::ShellSections => m.shell_sections.find(n).map(RowKey::Shell),
            TableId::Patterns => m.patterns.find(n).map(RowKey::Pattern),
            TableId::Cases => m.cases.find(n).map(RowKey::Case),
            TableId::Combos => m.combos.find(n).map(RowKey::Combo),
            _ => None,
        }
    }

    fn joint_or_err(&self, name: &str) -> Result<JointId, String> {
        self.joint(name)
            .ok_or_else(|| format!("there is no joint '{}'", name.trim()))
    }
}

fn names<I: EntityId, T: Named>(a: &Arena<I, T>) -> Vec<String> {
    a.values().map(|v| v.name().to_string()).collect()
}

fn pick<I: EntityId, T: Named>(a: &Arena<I, T>, text: &str) -> Result<I, String> {
    let ids: Vec<I> = a.ids().collect();
    parse_choice(text, &names(a)).map(|k| ids[k])
}

const SHAPES: [&str; 10] = [
    "Rectangle",
    "Circle",
    "Pipe",
    "Tube",
    "I / Wide Flange",
    "Channel",
    "Tee",
    "Angle",
    "Double angle",
    "General",
];
const FRAME_LOAD_TYPES: [&str; 3] = ["Distributed", "Point", "Temperature"];
const AREA_LOAD_TYPES: [&str; 2] = ["Uniform", "Temperature"];
const RELEASE_LABELS: [&str; 6] = ["P", "V2", "V3", "T", "M2", "M3"];

fn labels<T: Copy>(all: &[T], f: impl Fn(T) -> &'static str) -> Vec<String> {
    all.iter().map(|&v| f(v).to_string()).collect()
}

/// The options of a choice column.
pub fn choices(m: &Model, t: TableId, col: usize) -> Vec<String> {
    match (t, col) {
        (TableId::Joints, 10) => std::iter::once("None".to_string())
            .chain(names(&m.diaphragms))
            .collect(),
        (TableId::Frames, 3) => names(&m.sections),
        (TableId::Areas, 2) => names(&m.shell_sections),
        (TableId::Materials, 1) => labels(&MaterialKind::ALL, MaterialKind::label),
        (TableId::FrameSections | TableId::ShellSections, 1) => names(&m.materials),
        (TableId::FrameSections, 2) => SHAPES.map(String::from).to_vec(),
        (TableId::ShellSections, 2) => labels(&ShellKind::ALL, ShellKind::label),
        (TableId::Patterns, 1) => labels(&PatternType::ALL, PatternType::label),
        (TableId::JointLoads | TableId::FrameLoads | TableId::AreaLoads, 0) => names(&m.patterns),
        (TableId::FrameLoads, 2) => FRAME_LOAD_TYPES.map(String::from).to_vec(),
        (TableId::AreaLoads, 2) => AREA_LOAD_TYPES.map(String::from).to_vec(),
        (TableId::FrameLoads | TableId::AreaLoads, 3) => {
            labels(&LoadDirection::ALL, LoadDirection::label)
        }
        (TableId::Combos, 1) => labels(&ComboType::ALL, ComboType::label),
        _ => Vec::new(),
    }
}

// ---- objects ------------------------------------------------------------------

/// The table a row key belongs to.
pub fn table_of(key: RowKey) -> Option<TableId> {
    Some(match key {
        RowKey::Joint(_) => TableId::Joints,
        RowKey::Frame(_) => TableId::Frames,
        RowKey::Area(_) => TableId::Areas,
        RowKey::MemberSet(_) => TableId::MemberSets,
        RowKey::Material(_) => TableId::Materials,
        RowKey::Section(_) => TableId::FrameSections,
        RowKey::Shell(_) => TableId::ShellSections,
        RowKey::Pattern(_) => TableId::Patterns,
        RowKey::JointLoad(_) => TableId::JointLoads,
        RowKey::FrameLoad(_) => TableId::FrameLoads,
        RowKey::AreaLoad(_) => TableId::AreaLoads,
        RowKey::Case(_) => TableId::Cases,
        RowKey::Combo(_) => TableId::Combos,
        RowKey::Result(_) => return None,
    })
}

pub fn get(m: &Model, key: RowKey) -> Option<Obj> {
    Some(match key {
        RowKey::Joint(id) => Obj::Joint(m.joints.get(id)?.clone()),
        RowKey::Frame(id) => Obj::Frame(m.frames.get(id)?.clone()),
        RowKey::Area(id) => Obj::Area(m.areas.get(id)?.clone()),
        RowKey::MemberSet(id) => Obj::MemberSet(m.member_sets.get(id)?.clone()),
        RowKey::Material(id) => Obj::Material(m.materials.get(id)?.clone()),
        RowKey::Section(id) => Obj::Section(m.sections.get(id)?.clone()),
        RowKey::Shell(id) => Obj::Shell(m.shell_sections.get(id)?.clone()),
        RowKey::Pattern(id) => Obj::Pattern(m.patterns.get(id)?.clone()),
        RowKey::JointLoad(k) => Obj::JointLoad(m.joint_loads.get(k)?.clone()),
        RowKey::FrameLoad(k) => Obj::FrameLoad(m.frame_loads.get(k)?.clone()),
        RowKey::AreaLoad(k) => Obj::AreaLoad(m.area_loads.get(k)?.clone()),
        RowKey::Case(id) => Obj::Case(m.cases.get(id)?.clone()),
        RowKey::Combo(id) => Obj::Combo(m.combos.get(id)?.clone()),
        RowKey::Result(_) => return None,
    })
}

/// Writes an edited object back to its row.
pub fn put(m: &mut Model, key: RowKey, obj: Obj) {
    fn set<T>(slot: Option<&mut T>, v: T) {
        if let Some(s) = slot {
            *s = v;
        }
    }
    match (key, obj) {
        (RowKey::Joint(id), Obj::Joint(v)) => set(m.joints.get_mut(id), v),
        (RowKey::Frame(id), Obj::Frame(v)) => set(m.frames.get_mut(id), v),
        (RowKey::Area(id), Obj::Area(v)) => set(m.areas.get_mut(id), v),
        (RowKey::MemberSet(id), Obj::MemberSet(v)) => set(m.member_sets.get_mut(id), v),
        (RowKey::Material(id), Obj::Material(v)) => set(m.materials.get_mut(id), v),
        (RowKey::Section(id), Obj::Section(v)) => set(m.sections.get_mut(id), v),
        (RowKey::Shell(id), Obj::Shell(v)) => set(m.shell_sections.get_mut(id), v),
        (RowKey::Pattern(id), Obj::Pattern(v)) => set(m.patterns.get_mut(id), v),
        (RowKey::JointLoad(k), Obj::JointLoad(v)) => set(m.joint_loads.get_mut(k), v),
        (RowKey::FrameLoad(k), Obj::FrameLoad(v)) => set(m.frame_loads.get_mut(k), v),
        (RowKey::AreaLoad(k), Obj::AreaLoad(v)) => set(m.area_loads.get_mut(k), v),
        (RowKey::Case(id), Obj::Case(v)) => set(m.cases.get_mut(id), v),
        (RowKey::Combo(id), Obj::Combo(v)) => set(m.combos.get_mut(id), v),
        _ => {}
    }
}

/// Adds a new object; returns its row key.
pub fn insert(m: &mut Model, obj: Obj) -> RowKey {
    match obj {
        Obj::Joint(v) => RowKey::Joint(m.joints.insert(v)),
        Obj::Frame(v) => RowKey::Frame(m.frames.insert(v)),
        Obj::Area(v) => RowKey::Area(m.areas.insert(v)),
        Obj::MemberSet(v) => RowKey::MemberSet(m.member_sets.insert(v)),
        Obj::Material(v) => RowKey::Material(m.materials.insert(v)),
        Obj::Section(v) => RowKey::Section(m.sections.insert(v)),
        Obj::Shell(v) => RowKey::Shell(m.shell_sections.insert(v)),
        Obj::Pattern(v) => RowKey::Pattern(m.patterns.insert(v)),
        Obj::JointLoad(v) => {
            m.joint_loads.push(v);
            RowKey::JointLoad(m.joint_loads.len() - 1)
        }
        Obj::FrameLoad(v) => {
            m.frame_loads.push(v);
            RowKey::FrameLoad(m.frame_loads.len() - 1)
        }
        Obj::AreaLoad(v) => {
            m.area_loads.push(v);
            RowKey::AreaLoad(m.area_loads.len() - 1)
        }
        Obj::Case(v) => RowKey::Case(m.cases.insert(v)),
        Obj::Combo(v) => RowKey::Combo(m.combos.insert(v)),
    }
}

/// The joint, frame or area a row is about.
pub fn obj_ref(key: RowKey, obj: &Obj) -> Option<ObjRef> {
    match (key, obj) {
        (RowKey::Joint(id), _) => Some(ObjRef::Joint(id)),
        (RowKey::Frame(id), _) => Some(ObjRef::Frame(id)),
        (RowKey::Area(id), _) => Some(ObjRef::Area(id)),
        (_, Obj::JointLoad(l)) => Some(ObjRef::Joint(l.joint)),
        (_, Obj::FrameLoad(l)) => Some(ObjRef::Frame(l.frame)),
        (_, Obj::AreaLoad(l)) => Some(ObjRef::Area(l.area)),
        _ => None,
    }
}

/// The name of an object (a load is named by pattern and object).
pub fn obj_name(m: &Model, obj: &Obj) -> String {
    match obj {
        Obj::Joint(v) => v.name.clone(),
        Obj::Frame(v) => v.name.clone(),
        Obj::Area(v) => v.name.clone(),
        Obj::MemberSet(v) => v.name.clone(),
        Obj::Material(v) => v.name.clone(),
        Obj::Section(v) => v.name.clone(),
        Obj::Shell(v) => v.name.clone(),
        Obj::Pattern(v) => v.name.clone(),
        Obj::Case(v) => v.name.clone(),
        Obj::Combo(v) => v.name.clone(),
        Obj::JointLoad(l) => format!(
            "{}/{}",
            m.patterns.name_of(l.pattern),
            m.joints.name_of(l.joint)
        ),
        Obj::FrameLoad(l) => format!(
            "{}/{}",
            m.patterns.name_of(l.pattern),
            m.frames.name_of(l.frame)
        ),
        Obj::AreaLoad(l) => format!(
            "{}/{}",
            m.patterns.name_of(l.pattern),
            m.areas.name_of(l.area)
        ),
    }
}

/// Sets the name of a named object.
fn set_name(obj: &mut Obj, name: String) {
    match obj {
        Obj::Joint(v) => v.name = name,
        Obj::Frame(v) => v.name = name,
        Obj::Area(v) => v.name = name,
        Obj::MemberSet(v) => v.name = name,
        Obj::Material(v) => v.name = name,
        Obj::Section(v) => v.name = name,
        Obj::Shell(v) => v.name = name,
        Obj::Pattern(v) => v.name = name,
        Obj::Case(v) => v.name = name,
        Obj::Combo(v) => v.name = name,
        Obj::JointLoad(_) | Obj::FrameLoad(_) | Obj::AreaLoad(_) => {}
    }
}

/// Gives a new object of a named table the name `name` (already checked).
pub fn rename_new(obj: &mut Obj, name: String) {
    set_name(obj, name);
}

// ---- cells ---------------------------------------------------------------------

fn releases_summary(r: &Releases) -> String {
    let end = |e: &[bool; 6]| {
        e.iter()
            .zip(RELEASE_LABELS)
            .filter(|(on, _)| **on)
            .map(|(_, l)| l)
            .collect::<Vec<_>>()
            .join(" ")
    };
    match (r.i.iter().any(|&x| x), r.j.iter().any(|&x| x)) {
        (false, false) => String::new(),
        (true, false) => format!("I: {}", end(&r.i)),
        (false, true) => format!("J: {}", end(&r.j)),
        (true, true) => format!("I: {}; J: {}", end(&r.i), end(&r.j)),
    }
}

/// (depth, width, flange thickness, web thickness) where the shape has them.
fn dims(s: &SectionShape) -> [Option<f64>; 4] {
    match *s {
        SectionShape::Rectangle { depth, width } => [Some(depth), Some(width), None, None],
        SectionShape::Circle { diameter } => [Some(diameter), None, None, None],
        SectionShape::Pipe {
            diameter,
            thickness,
        } => [Some(diameter), None, None, Some(thickness)],
        SectionShape::Tube {
            depth,
            width,
            flange_thickness,
            web_thickness,
        }
        | SectionShape::Angle {
            depth,
            width,
            flange_thickness,
            web_thickness,
        }
        | SectionShape::DoubleAngle {
            depth,
            width,
            flange_thickness,
            web_thickness,
            ..
        } => [
            Some(depth),
            Some(width),
            Some(flange_thickness),
            Some(web_thickness),
        ],
        SectionShape::ISection {
            depth,
            flange_width,
            flange_thickness,
            web_thickness,
        }
        | SectionShape::Channel {
            depth,
            flange_width,
            flange_thickness,
            web_thickness,
        }
        | SectionShape::Tee {
            depth,
            flange_width,
            flange_thickness,
            web_thickness,
        } => [
            Some(depth),
            Some(flange_width),
            Some(flange_thickness),
            Some(web_thickness),
        ],
        SectionShape::General(_) => [None; 4],
    }
}

fn set_dim(s: &mut SectionShape, k: usize, v: f64) -> Result<(), String> {
    let slot: Option<&mut f64> = match (s, k) {
        (SectionShape::Rectangle { depth, .. }, 0) => Some(depth),
        (SectionShape::Rectangle { width, .. }, 1) => Some(width),
        (SectionShape::Circle { diameter }, 0) | (SectionShape::Pipe { diameter, .. }, 0) => {
            Some(diameter)
        }
        (SectionShape::Pipe { thickness, .. }, 3) => Some(thickness),
        (
            SectionShape::Tube { depth, .. }
            | SectionShape::Angle { depth, .. }
            | SectionShape::DoubleAngle { depth, .. }
            | SectionShape::ISection { depth, .. }
            | SectionShape::Channel { depth, .. }
            | SectionShape::Tee { depth, .. },
            0,
        ) => Some(depth),
        (
            SectionShape::Tube { width, .. }
            | SectionShape::Angle { width, .. }
            | SectionShape::DoubleAngle { width, .. },
            1,
        ) => Some(width),
        (
            SectionShape::ISection { flange_width, .. }
            | SectionShape::Channel { flange_width, .. }
            | SectionShape::Tee { flange_width, .. },
            1,
        ) => Some(flange_width),
        (
            SectionShape::Tube {
                flange_thickness, ..
            }
            | SectionShape::Angle {
                flange_thickness, ..
            }
            | SectionShape::DoubleAngle {
                flange_thickness, ..
            }
            | SectionShape::ISection {
                flange_thickness, ..
            }
            | SectionShape::Channel {
                flange_thickness, ..
            }
            | SectionShape::Tee {
                flange_thickness, ..
            },
            2,
        ) => Some(flange_thickness),
        (
            SectionShape::Tube { web_thickness, .. }
            | SectionShape::Angle { web_thickness, .. }
            | SectionShape::DoubleAngle { web_thickness, .. }
            | SectionShape::ISection { web_thickness, .. }
            | SectionShape::Channel { web_thickness, .. }
            | SectionShape::Tee { web_thickness, .. },
            3,
        ) => Some(web_thickness),
        _ => None,
    };
    match slot {
        Some(x) => {
            *x = v;
            Ok(())
        }
        None => Err("this shape has no such dimension".into()),
    }
}

/// The shape `label` with dimensions taken over from `old` where possible.
fn reshape(old: &SectionShape, label: &str) -> SectionShape {
    if old.kind_label() == label {
        return old.clone();
    }
    let (d, b) = old.outline();
    let [_, _, tf, tw] = dims(old);
    let tf = tf.unwrap_or(d / 15.0);
    let tw = tw.unwrap_or(b / 20.0);
    match label {
        "Rectangle" => SectionShape::Rectangle { depth: d, width: b },
        "Circle" => SectionShape::Circle { diameter: d },
        "Pipe" => SectionShape::Pipe {
            diameter: d,
            thickness: tw.min(d / 4.0),
        },
        "Tube" => SectionShape::Tube {
            depth: d,
            width: b,
            flange_thickness: tf,
            web_thickness: tw,
        },
        "Channel" => SectionShape::Channel {
            depth: d,
            flange_width: b,
            flange_thickness: tf,
            web_thickness: tw,
        },
        "Tee" => SectionShape::Tee {
            depth: d,
            flange_width: b,
            flange_thickness: tf,
            web_thickness: tw,
        },
        "Angle" => SectionShape::Angle {
            depth: d,
            width: b,
            flange_thickness: tf,
            web_thickness: tw,
        },
        "Double angle" => SectionShape::DoubleAngle {
            depth: d,
            width: b / 2.0,
            flange_thickness: tf,
            web_thickness: tw,
            separation: 0.01,
        },
        "General" => SectionShape::General(old.properties()),
        _ => SectionShape::ISection {
            depth: d,
            flange_width: b,
            flange_thickness: tf,
            web_thickness: tw,
        },
    }
}

fn frame_load_type(k: &FrameLoadKind) -> &'static str {
    match k {
        FrameLoadKind::Distributed { .. } => FRAME_LOAD_TYPES[0],
        FrameLoadKind::Point { .. } => FRAME_LOAD_TYPES[1],
        FrameLoadKind::Temperature { .. } => FRAME_LOAD_TYPES[2],
    }
}

fn frame_load_quantity(k: &FrameLoadKind) -> Quantity {
    match k {
        FrameLoadKind::Distributed { .. } => Q::ForcePerLength,
        FrameLoadKind::Point { .. } => Q::Force,
        FrameLoadKind::Temperature { .. } => Q::TemperatureChange,
    }
}

fn area_load_quantity(k: &AreaLoadKind) -> Quantity {
    match k {
        AreaLoadKind::Uniform { .. } => Q::Pressure,
        AreaLoadKind::Temperature { .. } => Q::TemperatureChange,
    }
}

fn pattern_factors(m: &Model, loads: &[PatternFactor]) -> String {
    if loads.is_empty() {
        return "no loads".into();
    }
    loads
        .iter()
        .map(|pf| {
            format!(
                "{} {}",
                keystone_io::tables::fmt_num(pf.factor),
                m.patterns.name_of(pf.pattern)
            )
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

const AXES: [&str; 3] = ["X", "Y", "Z"];

/// One-line description of a load case.
pub fn case_details(m: &Model, c: &LoadCase) -> String {
    let n = keystone_io::tables::fmt_num;
    match &c.kind {
        LoadCaseKind::LinearStatic { loads, use_pdelta } => {
            let mut s = pattern_factors(m, loads);
            if *use_pdelta {
                s.push_str("; P-Delta stiffness");
            }
            s
        }
        LoadCaseKind::Modal { modes, use_pdelta } => {
            format!(
                "{modes} modes{}",
                if *use_pdelta {
                    "; P-Delta stiffness"
                } else {
                    ""
                }
            )
        }
        LoadCaseKind::ResponseSpectrum {
            modal_case,
            loads,
            modal_combination,
            directional_combination,
            damping,
        } => {
            let l: Vec<String> = loads
                .iter()
                .map(|l| {
                    format!(
                        "{} {} x {}",
                        AXES.get(l.direction).unwrap_or(&"?"),
                        m.spectra.name_of(l.function),
                        n(l.scale)
                    )
                })
                .collect();
            format!(
                "Modes of {}; {}; {}, {}; damping {}",
                m.cases.name_of(*modal_case),
                l.join(", "),
                modal_combination.label(),
                directional_combination.label(),
                n(*damping)
            )
        }
        LoadCaseKind::LinearTimeHistory {
            method,
            loads,
            steps,
            dt,
        } => {
            format!(
                "{}; {steps} steps of {} s; {} load(s)",
                method.label(),
                n(*dt),
                loads.len()
            )
        }
    }
}

fn combo_items(m: &Model, c: &Combination) -> String {
    c.items
        .iter()
        .map(|it| {
            format!(
                "{}*{}",
                keystone_io::tables::fmt_num(it.factor),
                m.source_name(it.source)
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The cells of a row in display units.
pub fn cells(ctx: &Ctx, obj: &Obj) -> Vec<String> {
    let m = ctx.model;
    let u = &ctx.units;
    let f = |si: f64, q: Quantity| fmt_quantity(si, q, u);
    let n = keystone_io::tables::fmt_num;
    match obj {
        Obj::Joint(j) => {
            let mut c = vec![
                j.name.clone(),
                f(j.position[0], Q::Length),
                f(j.position[1], Q::Length),
                f(j.position[2], Q::Length),
            ];
            c.extend(j.restraint.iter().map(|&r| fmt_bool(r)));
            c.push(
                j.diaphragm
                    .map(|d| m.diaphragms.name_of(d).to_string())
                    .unwrap_or_default(),
            );
            c
        }
        Obj::Frame(fr) => {
            let len = match (m.joints.get(fr.joint_i), m.joints.get(fr.joint_j)) {
                (Some(a), Some(b)) => f(distance(a.position, b.position), Q::Length),
                _ => String::new(),
            };
            vec![
                fr.name.clone(),
                m.joints.name_of(fr.joint_i).to_string(),
                m.joints.name_of(fr.joint_j).to_string(),
                m.sections.name_of(fr.section).to_string(),
                f(fr.angle, Q::Angle),
                releases_summary(&fr.releases),
                f(fr.offsets.i, Q::Length),
                f(fr.offsets.j, Q::Length),
                n(fr.offsets.rigid_factor),
                len,
            ]
        }
        Obj::Area(a) => {
            let joints = a
                .joints
                .iter()
                .map(|&j| m.joints.name_of(j))
                .collect::<Vec<_>>()
                .join(", ");
            let area = if a.joints.iter().all(|&j| m.joints.contains(j)) {
                let pts: Vec<[f64; 3]> = a.joints.iter().map(|&j| m.joints[j].position).collect();
                f(polygon_area(&pts), Q::Area)
            } else {
                String::new()
            };
            vec![
                a.name.clone(),
                joints,
                m.shell_sections.name_of(a.section).to_string(),
                area,
            ]
        }
        Obj::MemberSet(set) => {
            let frames = set.frames.iter().map(|&f| m.frames.name_of(f)).collect::<Vec<_>>().join(", ");
            let (length, continuity) = match keystone_core::member_set::layout(m, &set.frames) {
                Ok(l) => (f(l.length, Q::Length), "OK".to_string()),
                Err(e) => (String::new(), e),
            };
            let sections: BTreeSet<SectionId> = set.frames.iter().filter_map(|&f| m.frames.get(f)).map(|f| f.section).collect();
            let section = match sections.len() {
                0 => String::new(),
                1 => m.sections.name_of(*sections.first().expect("one")).to_string(),
                _ => "varies".into(),
            };
            vec![set.name.clone(), frames, length, section, continuity]
        }
        Obj::Material(x) => vec![
            x.name.clone(),
            x.kind.label().into(),
            f(x.e, Q::Stress),
            n(x.nu),
            f(x.alpha, Q::ThermalCoefficient),
            f(x.unit_weight, Q::UnitWeight),
            f(x.unit_mass, Q::MassDensity),
            f(x.fy, Q::Stress),
            f(x.fu, Q::Stress),
            f(x.fc, Q::Stress),
        ],
        Obj::Section(s) => {
            let p = s.properties();
            let mut c = vec![
                s.name.clone(),
                m.materials.name_of(s.material).to_string(),
                s.shape.kind_label().to_string(),
            ];
            c.extend(
                dims(&s.shape)
                    .iter()
                    .map(|d| d.map(|v| f(v, Q::Length)).unwrap_or_default()),
            );
            c.extend([
                f(p.area, Q::Area),
                f(p.i33, Q::Inertia),
                f(p.i22, Q::Inertia),
            ]);
            c
        }
        Obj::Shell(s) => vec![
            s.name.clone(),
            m.materials.name_of(s.material).to_string(),
            s.kind.label().into(),
            f(s.thickness, Q::Length),
            n(s.membrane_modifier),
            n(s.bending_modifier),
        ],
        Obj::Pattern(p) => vec![p.name.clone(), p.kind.label().into(), n(p.self_weight)],
        Obj::JointLoad(l) => {
            let mut c = vec![
                m.patterns.name_of(l.pattern).to_string(),
                m.joints.name_of(l.joint).to_string(),
            ];
            c.extend(
                l.values
                    .iter()
                    .enumerate()
                    .map(|(k, &v)| f(v, if k < 3 { Q::Force } else { Q::Moment })),
            );
            c
        }
        Obj::FrameLoad(l) => {
            let q = frame_load_quantity(&l.kind);
            let mut c = vec![
                m.patterns.name_of(l.pattern).to_string(),
                m.frames.name_of(l.frame).to_string(),
                frame_load_type(&l.kind).into(),
            ];
            match l.kind {
                FrameLoadKind::Distributed {
                    direction,
                    start,
                    end,
                    value_start,
                    value_end,
                } => c.extend([
                    direction.label().into(),
                    n(start),
                    n(end),
                    f(value_start, q),
                    f(value_end, q),
                ]),
                FrameLoadKind::Point {
                    direction,
                    at,
                    value,
                } => c.extend([
                    direction.label().into(),
                    n(at),
                    String::new(),
                    f(value, q),
                    String::new(),
                ]),
                FrameLoadKind::Temperature { delta } => c.extend([
                    String::new(),
                    String::new(),
                    String::new(),
                    f(delta, q),
                    String::new(),
                ]),
            }
            c.push(q.label(u));
            c
        }
        Obj::AreaLoad(l) => {
            let q = area_load_quantity(&l.kind);
            let mut c = vec![
                m.patterns.name_of(l.pattern).to_string(),
                m.areas.name_of(l.area).to_string(),
            ];
            match l.kind {
                AreaLoadKind::Uniform { direction, value } => c.extend([
                    AREA_LOAD_TYPES[0].into(),
                    direction.label().into(),
                    f(value, q),
                ]),
                AreaLoadKind::Temperature { delta } => {
                    c.extend([AREA_LOAD_TYPES[1].into(), String::new(), f(delta, q)])
                }
            }
            c.push(q.label(u));
            c
        }
        Obj::Case(c) => vec![c.name.clone(), c.type_label().into(), case_details(m, c)],
        Obj::Combo(c) => vec![c.name.clone(), c.kind.label().into(), combo_items(m, c)],
    }
}

/// Every row of an input table.
pub fn build_rows(ctx: &Ctx, t: TableId) -> Vec<Row> {
    let m = ctx.model;
    let row = |key: RowKey, obj: Obj| Row {
        key,
        obj: obj_ref(key, &obj),
        cells: cells(ctx, &obj),
    };
    match t {
        TableId::Joints => m
            .joints
            .iter()
            .map(|(id, v)| row(RowKey::Joint(id), Obj::Joint(v.clone())))
            .collect(),
        TableId::Frames => m
            .frames
            .iter()
            .map(|(id, v)| row(RowKey::Frame(id), Obj::Frame(v.clone())))
            .collect(),
        TableId::Areas => m
            .areas
            .iter()
            .map(|(id, v)| row(RowKey::Area(id), Obj::Area(v.clone())))
            .collect(),
        TableId::MemberSets => m
            .member_sets
            .iter()
            .map(|(id, v)| row(RowKey::MemberSet(id), Obj::MemberSet(v.clone())))
            .collect(),
        TableId::Materials => m
            .materials
            .iter()
            .map(|(id, v)| row(RowKey::Material(id), Obj::Material(v.clone())))
            .collect(),
        TableId::FrameSections => m
            .sections
            .iter()
            .map(|(id, v)| row(RowKey::Section(id), Obj::Section(v.clone())))
            .collect(),
        TableId::ShellSections => m
            .shell_sections
            .iter()
            .map(|(id, v)| row(RowKey::Shell(id), Obj::Shell(v.clone())))
            .collect(),
        TableId::Patterns => m
            .patterns
            .iter()
            .map(|(id, v)| row(RowKey::Pattern(id), Obj::Pattern(v.clone())))
            .collect(),
        TableId::JointLoads => m
            .joint_loads
            .iter()
            .enumerate()
            .map(|(k, v)| row(RowKey::JointLoad(k), Obj::JointLoad(v.clone())))
            .collect(),
        TableId::FrameLoads => m
            .frame_loads
            .iter()
            .enumerate()
            .map(|(k, v)| row(RowKey::FrameLoad(k), Obj::FrameLoad(v.clone())))
            .collect(),
        TableId::AreaLoads => m
            .area_loads
            .iter()
            .enumerate()
            .map(|(k, v)| row(RowKey::AreaLoad(k), Obj::AreaLoad(v.clone())))
            .collect(),
        TableId::Cases => m
            .cases
            .iter()
            .map(|(id, v)| row(RowKey::Case(id), Obj::Case(v.clone())))
            .collect(),
        TableId::Combos => m
            .combos
            .iter()
            .map(|(id, v)| row(RowKey::Combo(id), Obj::Combo(v.clone())))
            .collect(),
        TableId::Result(_) => Vec::new(),
    }
}

// ---- editing --------------------------------------------------------------------

/// "Not applicable" cells accept only an empty text.
fn not_used(text: &str, what: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        Ok(())
    } else {
        Err(format!("not used by {what}"))
    }
}

/// A number in display units ("6", "300 mm") or a formula with the model's
/// named parameters ("span/2 + 0.3"), evaluated in display units. Returns SI.
fn number_or_formula(
    ctx: &Ctx,
    text: &str,
    q: Quantity,
    unit: Option<&str>,
) -> Result<f64, String> {
    let e = match parse_number(text, q, &ctx.units, unit) {
        Ok(v) => return Ok(v),
        Err(e) => e,
    };
    let t = text.trim();
    let formula = t.chars().skip(1).any(|c| "+-*/^()".contains(c)) || t.starts_with('(');
    match crate::expr::eval(t, &ctx.model.parameters) {
        Ok(v) => Ok(ctx.units.from_display(q, v)),
        Err(fe) if formula => Err(fe),
        Err(_) => Err(e),
    }
}

fn rel(text: &str, ctx: &Ctx, unit: Option<&str>) -> Result<f64, String> {
    let v = number_or_formula(ctx, text, Q::Dimensionless, unit)?;
    if (0.0..=1.0).contains(&v) {
        Ok(v)
    } else {
        Err("relative distances run from 0 to 1".into())
    }
}

/// Parses "factor name; factor name; ..." into combination items.
fn parse_combo_items(
    m: &Model,
    this: Option<ComboId>,
    text: &str,
) -> Result<Vec<ComboItem>, String> {
    let mut items = Vec::new();
    for part in text.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        // "1.2*DEAD", "1.2×DEAD", "1.2 DEAD" or just "DEAD".
        let number = |a: &str| a.trim().parse::<f64>().ok();
        let (factor, name) = match part.split_once(['*', '×']) {
            Some((a, b)) if number(a).is_some() => (number(a).unwrap(), b.trim()),
            _ => match part.split_once(char::is_whitespace) {
                Some((a, b)) if number(a).is_some() => (number(a).unwrap(), b.trim()),
                _ => (1.0, part),
            },
        };
        if !factor.is_finite() {
            return Err(format!("'{part}': the factor must be a finite number"));
        }
        let source = if let Some(c) = m.cases.find(name).filter(|&c| m.cases[c].is_combinable()) {
            ResultSource::Case(c)
        } else if let Some(c) = m.combos.find(name) {
            if Some(c) == this || this.is_some_and(|t| combo_reaches(m, c, t)) {
                return Err(format!(
                    "'{name}' would make the combination include itself"
                ));
            }
            ResultSource::Combo(c)
        } else if m.cases.find(name).is_some() {
            return Err(format!("'{name}' is a modal case and cannot be combined"));
        } else {
            return Err(format!("there is no load case or combination '{name}'"));
        };
        items.push(ComboItem { source, factor });
    }
    Ok(items)
}

/// True when combination `from` includes `target`, directly or through others.
fn combo_reaches(m: &Model, from: ComboId, target: ComboId) -> bool {
    let mut stack = vec![from];
    let mut seen = BTreeSet::new();
    while let Some(c) = stack.pop() {
        if c == target {
            return true;
        }
        if !seen.insert(c) {
            continue;
        }
        if let Some(combo) = m.combos.get(c) {
            stack.extend(combo.items.iter().filter_map(|it| match it.source {
                ResultSource::Combo(x) => Some(x),
                ResultSource::Case(_) => None,
            }));
        }
    }
    false
}

/// Sets cell `col` of `obj` from `text` (display units). `key` is the row
/// being edited (`None` for a new row). `unit` is a unit taken from a pasted
/// header, used for numbers that carry none.
pub fn set_cell(
    ctx: &Ctx,
    t: TableId,
    key: Option<RowKey>,
    obj: &mut Obj,
    col: usize,
    text: &str,
    unit: Option<&str>,
) -> Result<(), String> {
    let cols = columns(t);
    let Some(c) = cols.get(col) else {
        return Err("no such column".into());
    };
    let m = ctx.model;
    let number = |q: Quantity| number_or_formula(ctx, text, q, unit);
    let options = || choices(m, t, col);
    match c.kind {
        ColKind::Fixed => return Err(format!("{} is computed and cannot be edited", c.title)),
        ColKind::Name => {
            let name = check_name(text)?;
            if ctx.find(t, &name).is_some_and(|o| Some(o) != key) {
                return Err(format!("the name '{name}' is already used"));
            }
            set_name(obj, name);
            return Ok(());
        }
        _ => {}
    }
    match obj {
        Obj::Joint(j) => match col {
            1..=3 => j.position[col - 1] = number(Q::Length)?,
            4..=9 => j.restraint[col - 4] = parse_bool(text)?,
            10 => {
                let t = text.trim();
                j.diaphragm = if t.is_empty() || t.eq_ignore_ascii_case("none") {
                    None
                } else {
                    Some(pick(&m.diaphragms, t)?)
                };
            }
            _ => {}
        },
        Obj::Frame(fr) => match col {
            1 => fr.joint_i = ctx.joint_or_err(text)?,
            2 => fr.joint_j = ctx.joint_or_err(text)?,
            3 => fr.section = pick(&m.sections, text)?,
            4 => fr.angle = number(Q::Angle)?,
            6 => fr.offsets.i = number(Q::Length)?,
            7 => fr.offsets.j = number(Q::Length)?,
            8 => fr.offsets.rigid_factor = number(Q::Dimensionless)?,
            _ => {}
        },
        Obj::Area(a) => match col {
            1 => {
                let names: Vec<&str> = text
                    .split(|ch: char| ch == ',' || ch == ';' || ch.is_whitespace())
                    .filter(|s| !s.is_empty())
                    .collect();
                a.joints = names
                    .iter()
                    .map(|n| ctx.joint_or_err(n))
                    .collect::<Result<_, _>>()?;
            }
            2 => a.section = pick(&m.shell_sections, text)?,
            _ => {}
        },
        Obj::Material(x) => match col {
            1 => x.kind = MaterialKind::ALL[parse_choice(text, &options())?],
            2 => x.e = number(Q::Stress)?,
            3 => x.nu = number(Q::Dimensionless)?,
            4 => x.alpha = number(Q::ThermalCoefficient)?,
            5 => x.unit_weight = number(Q::UnitWeight)?,
            6 => x.unit_mass = number(Q::MassDensity)?,
            7 => x.fy = number(Q::Stress)?,
            8 => x.fu = number(Q::Stress)?,
            9 => x.fc = number(Q::Stress)?,
            _ => {}
        },
        Obj::Section(s) => match col {
            1 => s.material = pick(&m.materials, text)?,
            2 => s.shape = reshape(&s.shape, SHAPES[parse_choice(text, &options())?]),
            3..=6 => {
                if text.trim().is_empty() && dims(&s.shape)[col - 3].is_none() {
                    return Ok(());
                }
                if matches!(s.shape, SectionShape::General(_)) {
                    return Err("a general section has no dimensions (edit its properties in Define > Frame sections)".into());
                }
                let v = number(Q::Length)?;
                set_dim(&mut s.shape, col - 3, v).map_err(|_| {
                    format!("a {} section has no {}", s.shape.kind_label(), c.title)
                })?;
            }
            _ => {}
        },
        Obj::Shell(s) => match col {
            1 => s.material = pick(&m.materials, text)?,
            2 => s.kind = ShellKind::ALL[parse_choice(text, &options())?],
            3 => s.thickness = number(Q::Length)?,
            4 => s.membrane_modifier = number(Q::Dimensionless)?,
            5 => s.bending_modifier = number(Q::Dimensionless)?,
            _ => {}
        },
        Obj::Pattern(p) => match col {
            1 => p.kind = PatternType::ALL[parse_choice(text, &options())?],
            2 => p.self_weight = number(Q::Dimensionless)?,
            _ => {}
        },
        Obj::JointLoad(l) => match col {
            0 => l.pattern = pick(&m.patterns, text)?,
            1 => l.joint = ctx.joint_or_err(text)?,
            2..=7 => l.values[col - 2] = number(if col < 5 { Q::Force } else { Q::Moment })?,
            _ => {}
        },
        Obj::FrameLoad(l) => match col {
            0 => l.pattern = pick(&m.patterns, text)?,
            1 => {
                l.frame = ctx
                    .frame(text)
                    .ok_or_else(|| format!("there is no frame '{}'", text.trim()))?
            }
            2 => {
                let to = FRAME_LOAD_TYPES[parse_choice(text, &options())?];
                if to != frame_load_type(&l.kind) {
                    let dir = match l.kind {
                        FrameLoadKind::Distributed { direction, .. }
                        | FrameLoadKind::Point { direction, .. } => direction,
                        FrameLoadKind::Temperature { .. } => LoadDirection::Gravity,
                    };
                    l.kind = match to {
                        "Distributed" => FrameLoadKind::uniform(dir, 0.0),
                        "Point" => FrameLoadKind::Point {
                            direction: dir,
                            at: 0.5,
                            value: 0.0,
                        },
                        _ => FrameLoadKind::Temperature { delta: 0.0 },
                    };
                }
            }
            3 => match &mut l.kind {
                FrameLoadKind::Distributed { direction, .. }
                | FrameLoadKind::Point { direction, .. } => {
                    *direction = LoadDirection::ALL[parse_choice(text, &options())?];
                }
                FrameLoadKind::Temperature { .. } => not_used(text, "a temperature load")?,
            },
            4..=7 => {
                let q = frame_load_quantity(&l.kind);
                match (&mut l.kind, col) {
                    (FrameLoadKind::Distributed { start, .. }, 4) => *start = rel(text, ctx, unit)?,
                    (FrameLoadKind::Distributed { end, .. }, 5) => *end = rel(text, ctx, unit)?,
                    (FrameLoadKind::Distributed { value_start, .. }, 6) => {
                        *value_start = number(q)?
                    }
                    (FrameLoadKind::Distributed { value_end, .. }, 7) => *value_end = number(q)?,
                    (FrameLoadKind::Point { at, .. }, 4) => *at = rel(text, ctx, unit)?,
                    (FrameLoadKind::Point { value, .. }, 6) => *value = number(q)?,
                    (FrameLoadKind::Temperature { delta }, 6) => *delta = number(q)?,
                    (k, _) => not_used(
                        text,
                        if matches!(k, FrameLoadKind::Point { .. }) {
                            "a point load"
                        } else {
                            "a temperature load"
                        },
                    )?,
                }
            }
            _ => {}
        },
        Obj::AreaLoad(l) => match col {
            0 => l.pattern = pick(&m.patterns, text)?,
            1 => {
                l.area = ctx
                    .area(text)
                    .ok_or_else(|| format!("there is no area '{}'", text.trim()))?
            }
            2 => {
                let to = parse_choice(text, &options())?;
                l.kind = match (to, &l.kind) {
                    (0, AreaLoadKind::Temperature { .. }) => AreaLoadKind::Uniform {
                        direction: LoadDirection::Gravity,
                        value: 0.0,
                    },
                    (1, AreaLoadKind::Uniform { .. }) => AreaLoadKind::Temperature { delta: 0.0 },
                    (_, k) => k.clone(),
                };
            }
            3 => match &mut l.kind {
                AreaLoadKind::Uniform { direction, .. } => {
                    *direction = LoadDirection::ALL[parse_choice(text, &options())?]
                }
                AreaLoadKind::Temperature { .. } => not_used(text, "a temperature load")?,
            },
            4 => {
                let q = area_load_quantity(&l.kind);
                match &mut l.kind {
                    AreaLoadKind::Uniform { value, .. } => *value = number(q)?,
                    AreaLoadKind::Temperature { delta } => *delta = number(q)?,
                }
            }
            _ => {}
        },
        Obj::MemberSet(set) => {
            if col == 1 {
                set.frames = parse_set_frames(ctx, text)?;
            }
        }
        Obj::Case(_) => {}
        Obj::Combo(cb) => match col {
            1 => cb.kind = ComboType::ALL[parse_choice(text, &options())?],
            2 => {
                let this = match key {
                    Some(RowKey::Combo(id)) => Some(id),
                    _ => None,
                };
                cb.items = parse_combo_items(m, this, text)?;
            }
            _ => {}
        },
    }
    Ok(())
}

/// Frame names of a member set ("3, 4, 5" or "3 4 5"), put in order along
/// the member when they form one chain in another order.
fn parse_set_frames(ctx: &Ctx, text: &str) -> Result<Vec<FrameId>, String> {
    let mut frames = Vec::new();
    for name in text.split([',', ';', ' ', '\t']).filter(|n| !n.trim().is_empty()) {
        frames.push(ctx.frame(name).ok_or_else(|| format!("there is no frame '{}'", name.trim()))?);
    }
    let m = ctx.model;
    if keystone_core::member_set::layout(m, &frames).is_err() {
        let set: BTreeSet<FrameId> = frames.iter().copied().collect();
        if set.len() == frames.len() {
            if let Ok(chain) = keystone_core::member_set::order_chain(m, &set) {
                return Ok(chain);
            }
        }
    }
    Ok(frames)
}

/// Checks an edited or new object as a whole.
pub fn validate(ctx: &Ctx, obj: &Obj) -> Result<(), String> {
    let m = ctx.model;
    match obj {
        Obj::MemberSet(set) => {
            keystone_core::member_set::layout(m, &set.frames)?;
        }
        Obj::Frame(f) => {
            if f.joint_i == f.joint_j {
                return Err("joint I and joint J must be different joints".into());
            }
            if !m.joints.contains(f.joint_i) || !m.joints.contains(f.joint_j) {
                return Err("both end joints must exist".into());
            }
            if !m.sections.contains(f.section) {
                return Err("choose a frame section".into());
            }
            let len = distance(m.joints[f.joint_i].position, m.joints[f.joint_j].position);
            if f.offsets.i < 0.0 || f.offsets.j < 0.0 {
                return Err("end offsets must not be negative".into());
            }
            if !(0.0..=1.0).contains(&f.offsets.rigid_factor) {
                return Err("the rigid factor runs from 0 to 1".into());
            }
            if (f.offsets.i + f.offsets.j) * f.offsets.rigid_factor >= len * 0.999 {
                return Err("the end offsets exceed the member length".into());
            }
        }
        Obj::Area(a) => {
            if !(3..=4).contains(&a.joints.len()) {
                return Err("an area needs 3 or 4 joints".into());
            }
            let distinct: BTreeSet<JointId> = a.joints.iter().copied().collect();
            if distinct.len() != a.joints.len() {
                return Err("the joints of an area must be different".into());
            }
            let pts: Vec<[f64; 3]> = a.joints.iter().map(|&j| m.joints[j].position).collect();
            let tol = m.merge_tolerance();
            if polygon_area(&pts) <= tol * tol {
                return Err("the joints do not enclose an area".into());
            }
            if !m.shell_sections.contains(a.section) {
                return Err("choose a shell section".into());
            }
        }
        Obj::Material(x) => x.validate()?,
        Obj::Section(s) => s.shape.validate()?,
        Obj::Shell(s) => {
            if !(s.thickness > 0.0) {
                return Err("the thickness must be positive".into());
            }
            if s.membrane_modifier < 0.0 || s.bending_modifier < 0.0 {
                return Err("stiffness factors must not be negative".into());
            }
        }
        Obj::FrameLoad(l) => {
            if let FrameLoadKind::Distributed { start, end, .. } = l.kind {
                if start > end {
                    return Err("the start must not lie beyond the end".into());
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// A new object for a table, with default values (named `name` when given).
pub fn new_default(ctx: &Ctx, t: TableId, name: Option<String>) -> Result<Obj, String> {
    let m = ctx.model;
    let first_material = || {
        m.materials
            .first_id()
            .ok_or_else(|| "define a material first".to_string())
    };
    let first_pattern = || {
        m.patterns
            .first_id()
            .ok_or_else(|| "define a load pattern first".to_string())
    };
    let obj = match t {
        TableId::Joints => Obj::Joint(Joint::new(
            name.clone().unwrap_or_else(|| m.joints.next_numeric_name()),
            [0.0; 3],
        )),
        TableId::Frames => {
            let j = m.joints.first_id().ok_or("add joints first")?;
            let section = m
                .sections
                .first_id()
                .ok_or("define a frame section first")?;
            Obj::Frame(Frame {
                name: m.frames.next_numeric_name(),
                joint_i: j,
                joint_j: j,
                section,
                angle: 0.0,
                releases: Releases::NONE,
                offsets: EndOffsets::default(),
                auto_select: None,
            })
        }
        TableId::Areas => {
            let section = m
                .shell_sections
                .first_id()
                .ok_or("define a shell section first")?;
            Obj::Area(Area {
                name: m.areas.next_numeric_name(),
                joints: Vec::new(),
                section,
            })
        }
        TableId::MemberSets => Obj::MemberSet(MemberSet {
            name: (1..)
                .map(|n| format!("MS{n}"))
                .find(|n| m.member_sets.find(n).is_none())
                .expect("a free name"),
            frames: Vec::new(),
        }),
        TableId::Materials => Obj::Material(Material::steel(
            m.materials.unique_name("STEEL"),
            345.0e6,
            450.0e6,
        )),
        TableId::FrameSections => Obj::Section(FrameSection::new(
            m.sections.unique_name("FSEC"),
            first_material()?,
            SectionShape::Rectangle {
                depth: 0.5,
                width: 0.3,
            },
        )),
        TableId::ShellSections => Obj::Shell(ShellSection::new(
            m.shell_sections.unique_name("SHELL"),
            first_material()?,
            ShellKind::Shell,
            0.2,
        )),
        TableId::Patterns => Obj::Pattern(LoadPattern {
            name: m.patterns.unique_name("PATTERN"),
            kind: PatternType::Other,
            self_weight: 0.0,
            notional: None,
        }),
        TableId::JointLoads => Obj::JointLoad(JointLoad {
            pattern: first_pattern()?,
            joint: m.joints.first_id().ok_or("add joints first")?,
            values: [0.0; 6],
        }),
        TableId::FrameLoads => Obj::FrameLoad(FrameLoad {
            pattern: first_pattern()?,
            frame: m.frames.first_id().ok_or("add frames first")?,
            kind: FrameLoadKind::uniform(LoadDirection::Gravity, 0.0),
        }),
        TableId::AreaLoads => Obj::AreaLoad(AreaLoad {
            pattern: first_pattern()?,
            area: m.areas.first_id().ok_or("add areas first")?,
            kind: AreaLoadKind::Uniform {
                direction: LoadDirection::Gravity,
                value: 0.0,
            },
        }),
        TableId::Combos => Obj::Combo(Combination {
            name: m.combos.unique_name("COMB"),
            kind: ComboType::LinearAdd,
            items: Vec::new(),
        }),
        TableId::Cases | TableId::Result(_) => {
            return Err("rows cannot be added to this table".into());
        }
    };
    let mut obj = obj;
    if let Some(n) = name {
        set_name(&mut obj, n);
    }
    Ok(obj)
}

/// Orders 3 or 4 corner joints around their centroid so they form a polygon.
pub fn order_corners(m: &Model, joints: &mut [JointId]) {
    if joints.len() < 3 {
        return;
    }
    let p: Vec<[f64; 3]> = joints.iter().map(|&j| m.joints[j].position).collect();
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let n = p.len() as f64;
    let c = [
        p.iter().map(|x| x[0]).sum::<f64>() / n,
        p.iter().map(|x| x[1]).sum::<f64>() / n,
        p.iter().map(|x| x[2]).sum::<f64>() / n,
    ];
    let u = sub(p[1], p[0]);
    let normal = (2..p.len())
        .map(|k| cross(u, sub(p[k], p[0])))
        .max_by(|a, b| dot(*a, *a).total_cmp(&dot(*b, *b)))
        .unwrap();
    let v = cross(normal, u);
    let mut order: Vec<(f64, JointId)> = joints
        .iter()
        .zip(&p)
        .map(|(&j, &x)| (dot(sub(x, c), v).atan2(dot(sub(x, c), u)), j))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (slot, (_, j)) in joints.iter_mut().zip(order) {
        *slot = j;
    }
}

/// New rows for the "Add row" button: built from the selection where the
/// table needs objects (frames between two selected joints, an area on 3 or 4
/// selected joints, loads on the selected objects).
pub fn rows_to_add(
    ctx: &Ctx,
    t: TableId,
    sel: &crate::state::Selection,
    pattern: Option<PatternId>,
    section: Option<SectionId>,
    shell: Option<ShellSectionId>,
) -> Result<Vec<Obj>, String> {
    let m = ctx.model;
    let pattern = pattern
        .filter(|&p| m.patterns.contains(p))
        .or_else(|| m.patterns.first_id());
    Ok(match t {
        TableId::Frames => {
            let js: Vec<JointId> = sel.joints.iter().copied().collect();
            if js.len() != 2 {
                return Err("select exactly two joints to add a frame between them".into());
            }
            let section = section
                .filter(|&s| m.sections.contains(s))
                .or_else(|| m.sections.first_id())
                .ok_or("define a frame section first")?;
            let mut f = new_default(ctx, t, None)?;
            if let Obj::Frame(fr) = &mut f {
                (fr.joint_i, fr.joint_j, fr.section) = (js[0], js[1], section);
            }
            vec![f]
        }
        TableId::Areas => {
            let mut js: Vec<JointId> = sel.joints.iter().copied().collect();
            if !(3..=4).contains(&js.len()) {
                return Err("select 3 or 4 joints to add an area on them".into());
            }
            order_corners(m, &mut js);
            let mut a = new_default(ctx, t, None)?;
            if let Obj::Area(ar) = &mut a {
                ar.joints = js;
                if let Some(s) = shell.filter(|&s| m.shell_sections.contains(s)) {
                    ar.section = s;
                }
            }
            vec![a]
        }
        TableId::MemberSets => {
            let chain = keystone_core::member_set::order_chain(m, &sel.frames)
                .map_err(|e| format!("select the frames of one continuous member: {e}"))?;
            let mut set = new_default(ctx, t, None)?;
            if let Obj::MemberSet(s) = &mut set {
                s.frames = chain;
            }
            vec![set]
        }
        TableId::JointLoads | TableId::FrameLoads | TableId::AreaLoads => {
            let pattern = pattern.ok_or("define a load pattern first")?;
            let rows: Vec<Obj> = match t {
                TableId::JointLoads => sel
                    .joints
                    .iter()
                    .map(|&joint| {
                        Obj::JointLoad(JointLoad {
                            pattern,
                            joint,
                            values: [0.0; 6],
                        })
                    })
                    .collect(),
                TableId::FrameLoads => sel
                    .frames
                    .iter()
                    .map(|&frame| {
                        Obj::FrameLoad(FrameLoad {
                            pattern,
                            frame,
                            kind: FrameLoadKind::uniform(LoadDirection::Gravity, 0.0),
                        })
                    })
                    .collect(),
                _ => sel
                    .areas
                    .iter()
                    .map(|&area| {
                        Obj::AreaLoad(AreaLoad {
                            pattern,
                            area,
                            kind: AreaLoadKind::Uniform {
                                direction: LoadDirection::Gravity,
                                value: 0.0,
                            },
                        })
                    })
                    .collect(),
            };
            if rows.is_empty() {
                let what = match t {
                    TableId::JointLoads => "joints",
                    TableId::FrameLoads => "frames",
                    _ => "areas",
                };
                return Err(format!("select the {what} to load first"));
            }
            rows
        }
        _ => vec![new_default(ctx, t, None)?],
    })
}

/// Why a row cannot be deleted, if it cannot.
pub fn delete_blocker(m: &Model, key: RowKey) -> Option<&'static str> {
    match key {
        RowKey::Material(id) if m.material_in_use(id) => Some("is used by a section"),
        RowKey::Section(id) if m.section_in_use(id) => Some("is used by frames"),
        RowKey::Shell(id) if m.shell_section_in_use(id) => Some("is used by areas"),
        RowKey::Result(_) => Some("is a result"),
        _ => None,
    }
}

/// Deletes rows with the model's cascading rules (joints take their frames,
/// areas and loads along; patterns their loads; ...).
pub fn delete_rows(m: &mut Model, keys: &[RowKey]) {
    let mut joints = BTreeSet::new();
    let mut frames = BTreeSet::new();
    let mut areas = BTreeSet::new();
    let mut loads: [Vec<usize>; 3] = Default::default();
    for &k in keys {
        match k {
            RowKey::Joint(id) => {
                joints.insert(id);
            }
            RowKey::Frame(id) => {
                frames.insert(id);
            }
            RowKey::Area(id) => {
                areas.insert(id);
            }
            RowKey::JointLoad(i) => loads[0].push(i),
            RowKey::FrameLoad(i) => loads[1].push(i),
            RowKey::AreaLoad(i) => loads[2].push(i),
            _ => {}
        }
    }
    // Loads first: their indices refer to the lists before any cascade.
    fn remove<T: Clone>(v: &mut PVec<T>, idx: &mut [usize]) {
        let drop: BTreeSet<usize> = idx.iter().copied().collect();
        let mut k = 0;
        v.retain(|_| {
            k += 1;
            !drop.contains(&(k - 1))
        });
    }
    let [jl, fl, al] = &mut loads;
    remove(&mut m.joint_loads, jl);
    remove(&mut m.frame_loads, fl);
    remove(&mut m.area_loads, al);
    m.delete_areas(&areas);
    m.delete_frames(&frames);
    m.delete_joints(&joints);
    for &k in keys {
        match k {
            RowKey::Material(id) => {
                m.materials.remove(id);
            }
            RowKey::Section(id) => m.delete_section(id),
            RowKey::Shell(id) => {
                m.shell_sections.remove(id);
            }
            RowKey::Pattern(id) => m.delete_pattern(id),
            RowKey::Case(id) if m.cases.contains(id) => m.delete_case(id),
            RowKey::Combo(id) => m.delete_combo(id),
            RowKey::MemberSet(id) => m.delete_member_set(id),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Model {
        templates::portal_frame_2d(2, 6.0, 1, 3.5)
    }

    #[test]
    fn columns_match_cells() {
        let m = templates::slab_building(1, 6.0, 1, 5.0, 1, 3.5, 1);
        let ctx = Ctx::new(&m);
        for t in Category::ALL.iter().flat_map(|c| c.tables()) {
            for row in build_rows(&ctx, *t) {
                assert_eq!(row.cells.len(), columns(*t).len(), "{t:?}");
            }
            for c in columns(*t) {
                let h = c.header(&ctx.units);
                assert!(
                    h.chars().all(|ch| (ch as u32) < 256 || ch == '…'),
                    "{h:?} is not Latin-1"
                );
            }
        }
    }

    #[test]
    fn joint_cells_round_trip() {
        let m = model();
        let ctx = Ctx::new(&m);
        let (id, j) = m.joints.iter().next().unwrap();
        let key = RowKey::Joint(id);
        let mut obj = get(&m, key).unwrap();
        let before = cells(&ctx, &obj);
        assert_eq!(before[0], j.name);
        set_cell(
            &ctx,
            TableId::Joints,
            Some(key),
            &mut obj,
            1,
            "250 cm",
            None,
        )
        .unwrap();
        set_cell(&ctx, TableId::Joints, Some(key), &mut obj, 4, "no", None).unwrap();
        // Formulas (in display units) are accepted too.
        set_cell(
            &ctx,
            TableId::Joints,
            Some(key),
            &mut obj,
            3,
            "(2 + 1.5) * 2",
            None,
        )
        .unwrap();
        let Obj::Joint(nj) = &obj else { panic!() };
        assert_eq!(nj.position[2], 7.0);
        assert!(set_cell(&ctx, TableId::Joints, Some(key), &mut obj, 3, "2 +", None).is_err());
        let Obj::Joint(nj) = &obj else { panic!() };
        assert_eq!(nj.position[0], 2.5);
        assert!(!nj.restraint[0]);
        // Bad input leaves the object as it was.
        let copy = obj.clone();
        assert!(set_cell(&ctx, TableId::Joints, Some(key), &mut obj, 2, "two", None).is_err());
        assert_eq!(obj, copy);
        // Names stay unique.
        let other = m.joints.values().nth(1).unwrap().name.clone();
        assert!(
            set_cell(&ctx, TableId::Joints, Some(key), &mut obj, 0, &other, None)
                .unwrap_err()
                .contains("already used")
        );
        set_cell(&ctx, TableId::Joints, Some(key), &mut obj, 0, &j.name, None).unwrap();
    }

    #[test]
    fn frame_edits_are_validated() {
        let m = model();
        let ctx = Ctx::new(&m);
        let (id, f) = m.frames.iter().next().unwrap();
        let mut obj = get(&m, RowKey::Frame(id)).unwrap();
        let ji = m.joints.name_of(f.joint_i).to_string();
        set_cell(
            &ctx,
            TableId::Frames,
            Some(RowKey::Frame(id)),
            &mut obj,
            2,
            &ji,
            None,
        )
        .unwrap();
        assert!(validate(&ctx, &obj).unwrap_err().contains("different"));
        assert!(
            set_cell(&ctx, TableId::Frames, None, &mut obj, 3, "NOPE", None)
                .unwrap_err()
                .contains("is not one of")
        );
    }

    #[test]
    fn section_shape_and_dimensions() {
        let m = model();
        let ctx = Ctx::new(&m);
        let id = m.sections.first_id().unwrap();
        let mut obj = get(&m, RowKey::Section(id)).unwrap();
        set_cell(
            &ctx,
            TableId::FrameSections,
            Some(RowKey::Section(id)),
            &mut obj,
            2,
            "rectangle",
            None,
        )
        .unwrap();
        set_cell(
            &ctx,
            TableId::FrameSections,
            Some(RowKey::Section(id)),
            &mut obj,
            3,
            "600 mm",
            None,
        )
        .unwrap();
        let Obj::Section(s) = &obj else { panic!() };
        assert!(
            matches!(s.shape, SectionShape::Rectangle { depth, .. } if (depth - 0.6).abs() < 1e-12)
        );
        assert!(
            set_cell(
                &ctx,
                TableId::FrameSections,
                None,
                &mut obj,
                5,
                "0.02",
                None
            )
            .unwrap_err()
            .contains("has no")
        );
        assert!(set_cell(&ctx, TableId::FrameSections, None, &mut obj, 5, "", None).is_ok());
        set_cell(&ctx, TableId::FrameSections, None, &mut obj, 3, "-1", None).unwrap();
        assert!(validate(&ctx, &obj).is_err());
    }

    #[test]
    fn combination_items() {
        let m = templates::space_frame(1, 6.0, 1, 5.0, 1, 3.5);
        let ctx = Ctx::new(&m);
        let (id, _) = m.combos.iter().next().unwrap();
        let key = RowKey::Combo(id);
        let mut obj = get(&m, key).unwrap();
        let dead = m
            .cases
            .iter()
            .find(|(_, c)| c.is_static())
            .unwrap()
            .1
            .name
            .clone();
        set_cell(
            &ctx,
            TableId::Combos,
            Some(key),
            &mut obj,
            2,
            &format!("1.35 {dead}; 2*{dead}"),
            None,
        )
        .unwrap();
        let Obj::Combo(c) = &obj else { panic!() };
        assert_eq!(c.items.len(), 2);
        assert_eq!(c.items[0].factor, 1.35);
        assert_eq!(cells(&ctx, &obj)[2], format!("1.35*{dead}; 2*{dead}"));
        let own = m.combos[id].name.clone();
        assert!(
            set_cell(
                &ctx,
                TableId::Combos,
                Some(key),
                &mut obj,
                2,
                &format!("1 {own}"),
                None
            )
            .unwrap_err()
            .contains("itself")
        );
        assert!(
            set_cell(
                &ctx,
                TableId::Combos,
                Some(key),
                &mut obj,
                2,
                "1 MODAL",
                None
            )
            .unwrap_err()
            .contains("modal")
        );
    }

    #[test]
    fn frame_load_types() {
        let mut m = model();
        let p = m.patterns.first_id().unwrap();
        let f = m.frames.first_id().unwrap();
        m.add_frame_load(p, f, FrameLoadKind::uniform(LoadDirection::Gravity, 10.0e3));
        let k = m.frame_loads.len() - 1;
        let ctx = Ctx::new(&m);
        let key = RowKey::FrameLoad(k);
        let mut obj = get(&m, key).unwrap();
        assert_eq!(cells(&ctx, &obj)[6], "10");
        assert_eq!(cells(&ctx, &obj)[8], "kN/m");
        set_cell(
            &ctx,
            TableId::FrameLoads,
            Some(key),
            &mut obj,
            2,
            "Point",
            None,
        )
        .unwrap();
        set_cell(
            &ctx,
            TableId::FrameLoads,
            Some(key),
            &mut obj,
            6,
            "25",
            None,
        )
        .unwrap();
        assert!(set_cell(&ctx, TableId::FrameLoads, Some(key), &mut obj, 7, "3", None).is_err());
        let c = cells(&ctx, &obj);
        assert_eq!(
            (c[2].as_str(), c[6].as_str(), c[8].as_str()),
            ("Point", "25", "kN")
        );
    }

    #[test]
    fn delete_cascades() {
        let mut m = model();
        let j = m.joints.iter().find(|(_, j)| !j.is_supported()).unwrap().0;
        let p = m.patterns.first_id().unwrap();
        m.add_joint_load(p, j, [1.0; 6]);
        let frames = m.frames.len();
        delete_rows(&mut m, &[RowKey::Joint(j)]);
        assert!(m.frames.len() < frames);
        assert!(m.joint_loads.iter().all(|l| l.joint != j));
    }

    #[test]
    fn corners_are_ordered() {
        let mut m = Model::new("t");
        let a = m.add_joint([0.0, 0.0, 0.0]);
        let b = m.add_joint([1.0, 0.0, 0.0]);
        let c = m.add_joint([1.0, 1.0, 0.0]);
        let d = m.add_joint([0.0, 1.0, 0.0]);
        let mut js = vec![a, c, b, d];
        order_corners(&m, &mut js);
        let pts: Vec<[f64; 3]> = js.iter().map(|&j| m.joints[j].position).collect();
        assert!((polygon_area(&pts) - 1.0).abs() < 1e-12);
    }
}
