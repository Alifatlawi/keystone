//! Columns of the input tables and the options of their choice columns.

use super::*;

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
    text("Constraints"),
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
    choice("Cardinal point"),
    choice("Joint offsets in"),
    num("Offset I X/1", Q::Length),
    num("Offset I Y/2", Q::Length),
    num("Offset I Z/3", Q::Length),
    num("Offset J X/1", Q::Length),
    num("Offset J Y/2", Q::Length),
    num("Offset J Z/3", Q::Length),
    flag("Transform stiffness"),
];
const AREA_COLS: &[Col] = &[
    name(),
    text("Joints"),
    choice("Shell section"),
    fixed("Area", Some(Q::Area)),
];
const OPENING_COLS: &[Col] = &[
    name(),
    text("Joints"),
    fixed("Shape", None),
    fixed("Area", Some(Q::Area)),
    fixed("Cuts areas", None),
];
const MEMBER_SET_COLS: &[Col] = &[
    name(),
    text("Frames"),
    fixed("Length", Some(Q::Length)),
    fixed("Section", None),
    fixed("Continuity", None),
];
const GROUP_COLS: &[Col] = &[
    name(),
    text("Colour"),
    text("Joints"),
    text("Frames"),
    text("Areas"),
    text("Floor load areas"),
    text("Member sets"),
    text("Openings"),
    fixed("Objects", None),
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
    num("Corner radius", Q::Length),
    fixed("Area", Some(Q::Area)),
    fixed("I33", Some(Q::Inertia)),
    fixed("I22", Some(Q::Inertia)),
    fixed("Along the member", None),
];
const SHELL_COLS: &[Col] = &[
    name(),
    choice("Material"),
    choice("Type"),
    num("Thickness", Q::Length),
    num("Membrane factor", Q::Dimensionless),
    num("Bending factor", Q::Dimensionless),
    fixed("Slab", None),
    fixed("Depth", Some(Q::Length)),
    fixed("Self-weight", Some(Q::Pressure)),
];
const PATTERN_COLS: &[Col] = &[
    name(),
    choice("Type"),
    num("Self-weight factor", Q::Dimensionless),
];
/// The first choices of the joint loads' Axes column (index 1: joint local
/// axes, the values are then F1 … M3); the user coordinate systems follow.
pub const JOINT_LOAD_AXES: [&str; 2] = ["Global", "Joint local"];
const JOINT_LOAD_COLS: &[Col] = &[
    choice("Pattern"),
    text("Joint"),
    num("FX", Q::Force),
    num("FY", Q::Force),
    num("FZ", Q::Force),
    num("MX", Q::Moment),
    num("MY", Q::Moment),
    num("MZ", Q::Moment),
    choice("Axes"),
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
    fixed("Options", None),
];
const AREA_LOAD_COLS: &[Col] = &[
    choice("Pattern"),
    text("Area"),
    choice("Type"),
    choice("Direction"),
    value("Value"),
    fixed("Unit", None),
    fixed("Options", None),
];
const LOAD_AREA_COLS: &[Col] = &[
    name(),
    text("Joints"),
    choice("Distribution"),
    num("Span angle", Q::Angle),
    Col { title: "Loads", kind: ColKind::Text, q: Some(Q::Pressure) },
    fixed("Area", Some(Q::Area)),
];

const FREE_LOAD_COLS: &[Col] = &[
    choice("Pattern"),
    fixed("Type", None),
    fixed("Plane", None),
    fixed("Position", None),
    value("Value 1"),
    value("Value 2"),
    choice("Direction"),
    num("Rotation", Q::Angle),
    fixed("Acts on", None),
    fixed("Unit", None),
    text("Comment"),
];
const CASE_COLS: &[Col] = &[name(), fixed("Type", None), fixed("Details", None)];
const COMBO_COLS: &[Col] = &[name(), choice("Type"), text("Items")];
const STOREY_COLS: &[Col] = &[name(), num("Elevation", Q::Length), num("Height", Q::Length), choice("Diaphragm")];
const SECTION_CUT_COLS: &[Col] = &[
    name(),
    choice("Type"),
    choice("Group"),
    flag("Reversed"),
    num("Point X", Q::Length),
    num("Point Y", Q::Length),
    num("Point Z", Q::Length),
    num("Normal X", Q::Dimensionless),
    num("Normal Y", Q::Dimensionless),
    num("Normal Z", Q::Dimensionless),
];
const AREA_EDGE_COLS: &[Col] = &[
    fixed("Area", None),
    fixed("Edge", None),
    fixed("Line support", None),
    fixed("Support axes", None),
    fixed("Line hinge", None),
];
const GENERATED_COLS: &[Col] = &[
    fixed("Loads", None),
    fixed("Code", None),
    fixed("Directions", None),
    fixed("Base", Some(Q::Length)),
    fixed("Patterns", None),
    fixed("Cases", None),
];

/// Columns of an input table (result tables take theirs from the result builders).
pub fn columns(t: TableId) -> &'static [Col] {
    match t {
        TableId::Joints => JOINT_COLS,
        TableId::Frames => FRAME_COLS,
        TableId::Areas => AREA_COLS,
        TableId::AreaEdges => AREA_EDGE_COLS,
        TableId::MemberSets => MEMBER_SET_COLS,
        TableId::Openings => OPENING_COLS,
        TableId::Groups => GROUP_COLS,
        TableId::Materials => MATERIAL_COLS,
        TableId::FrameSections => SECTION_COLS,
        TableId::ShellSections => SHELL_COLS,
        TableId::Patterns => PATTERN_COLS,
        TableId::JointLoads => JOINT_LOAD_COLS,
        TableId::FrameLoads => FRAME_LOAD_COLS,
        TableId::AreaLoads => AREA_LOAD_COLS,
        TableId::LoadAreas => LOAD_AREA_COLS,
        TableId::FreeLoads => FREE_LOAD_COLS,
        TableId::Cases => CASE_COLS,
        TableId::Combos => COMBO_COLS,
        TableId::Storeys => STOREY_COLS,
        TableId::SectionCuts => SECTION_CUT_COLS,
        TableId::GeneratedLoads => GENERATED_COLS,
        TableId::Result(_) => &[],
    }
}

fn names<I: EntityId, T: Named>(a: &Arena<I, T>) -> Vec<String> {
    a.values().map(|v| v.name().to_string()).collect()
}

pub(crate) fn pick<I: EntityId, T: Named>(a: &Arena<I, T>, text: &str) -> Result<I, String> {
    let ids: Vec<I> = a.ids().collect();
    parse_choice(text, &names(a)).map(|k| ids[k])
}

pub(crate) const SHAPES: [&str; 10] = [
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
pub(crate) const FRAME_LOAD_TYPES: [&str; 8] =
    ["Distributed", "Point", "Temperature", "Point moment", "Temperature gradient", "Axial strain", "Axial displacement", "Curvature strain"];
pub(crate) const AREA_LOAD_TYPES: [&str; 12] = [
    "Uniform",
    "Temperature",
    "Linear",
    "Hydrostatic",
    "Temperature gradient",
    "Strain e11",
    "Strain e22",
    "Shear strain g12",
    "Curvature k11",
    "Curvature k22",
    "Twist k12",
    "Profile in Z",
];
pub(crate) const CUT_TYPES: [&str; 2] = ["Group", "Plane"];
pub(crate) const LOAD_AREA_DISTRIBUTIONS: [&str; 3] = ["Two-way", "One-way", "Tributary"];

/// The axes of the insertion point's joint offsets (frames table).
pub(crate) const OFFSET_AXES: [&str; 2] = ["Global", "Local"];

/// A cardinal point as the frames table shows it: "10 Centroid".
pub(crate) fn cardinal_label(c: CardinalPoint) -> String {
    format!("{} {}", c.number(), c.label())
}

/// A cardinal point from its number (1–11), its label or both ("8", "Top
/// centre", "8 Top centre").
pub(crate) fn parse_cardinal(text: &str) -> Result<CardinalPoint, String> {
    let t = text.trim();
    let first = t.split_whitespace().next().unwrap_or("");
    if let Some(c) = first.parse::<u8>().ok().and_then(CardinalPoint::from_number) {
        return Ok(c);
    }
    CardinalPoint::ALL
        .iter()
        .copied()
        .find(|c| c.label().eq_ignore_ascii_case(t) || c.label().replace("centre", "center").eq_ignore_ascii_case(t))
        .ok_or_else(|| format!("'{t}' is not a cardinal point: give 1–11 (10 centroid, 11 shear centre) or a name such as Top centre"))
}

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
        (TableId::Frames, 10) => CardinalPoint::ALL.iter().map(|c| cardinal_label(*c)).collect(),
        (TableId::Frames, 11) => OFFSET_AXES.map(String::from).to_vec(),
        (TableId::Areas, 2) => names(&m.shell_sections),
        (TableId::Materials, 1) => labels(&MaterialKind::ALL, MaterialKind::label),
        (TableId::FrameSections | TableId::ShellSections, 1) => names(&m.materials),
        (TableId::FrameSections, 2) => SHAPES.map(String::from).to_vec(),
        (TableId::ShellSections, 2) => labels(&ShellKind::ALL, ShellKind::label),
        (TableId::Patterns, 1) => labels(&PatternType::ALL, PatternType::label),
        (TableId::JointLoads | TableId::FrameLoads | TableId::AreaLoads | TableId::FreeLoads, 0) => names(&m.patterns),
        (TableId::FreeLoads, 6) => labels(&LoadDirection::ALL, LoadDirection::label),
        // Global, joint local, then the user systems (grid and coordinate systems).
        (TableId::JointLoads, 8) => JOINT_LOAD_AXES.iter().map(|s| s.to_string()).chain(m.grid.load_system_names().into_iter().skip(1)).collect(),
        (TableId::FrameLoads, 2) => FRAME_LOAD_TYPES.map(String::from).to_vec(),
        (TableId::AreaLoads, 2) => AREA_LOAD_TYPES.map(String::from).to_vec(),
        (TableId::FrameLoads | TableId::AreaLoads, 3) => {
            labels(&LoadDirection::ALL, LoadDirection::label)
        }
        (TableId::Combos, 1) => labels(&ComboType::ALL, ComboType::label),
        (TableId::LoadAreas, 2) => LOAD_AREA_DISTRIBUTIONS.map(String::from).to_vec(),
        (TableId::Storeys, 3) => std::iter::once("None".to_string()).chain(names(&m.diaphragms)).collect(),
        (TableId::SectionCuts, 1) => CUT_TYPES.map(String::from).to_vec(),
        (TableId::SectionCuts, 2) => names(&m.groups),
        _ => Vec::new(),
    }
}
