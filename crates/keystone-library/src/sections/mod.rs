//! Steel section tables: entries with nominal dimensions (and, where the
//! source lists them, tabulated properties), loaded from the plain-text
//! Keystone table format (see [`format`]) or converted from an AISC Shapes
//! Database CSV export (see [`aisc`]).
//!
//! An entry becomes a Keystone [`SectionShape`] with its nominal plate
//! dimensions; its properties are computed by Keystone's own section code
//! ([`SectionShape::properties`]). Root fillets and toe radii are not
//! modelled, so computed values differ from tabulated ones by a few per cent
//! (more for the torsion constant J); [`compare`] measures the difference and
//! [`SectionEntry::to_frame_section`] can use the tabulated values instead,
//! as a General section.

pub mod aisc;
pub mod compare;
pub(crate) mod csv;
pub mod format;
pub mod library;
pub mod names;

use keystone_core::units::LengthUnit;
use keystone_core::{FrameSection, MaterialId, SectionProperties, SectionShape};
use std::path::PathBuf;

/// Steel density used to estimate mass per length when a table gives none, kg/m³.
pub const STEEL_DENSITY: f64 = 7850.0;

/// Cross-section family of a table entry (the Keystone shape it converts to).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ShapeKind {
    /// Doubly symmetric I or H section (W, HP, IPE, HEA, …).
    I,
    Channel,
    Tee,
    /// Single angle.
    Angle,
    /// Two angles back to back.
    DoubleAngle,
    /// Rectangular or square hollow section.
    Tube,
    /// Circular hollow section or pipe.
    Pipe,
    /// Solid rectangle (flat or square bar).
    Rectangle,
    /// Solid circle (round bar).
    Circle,
}

impl ShapeKind {
    pub const ALL: [ShapeKind; 9] = [
        Self::I,
        Self::Channel,
        Self::Tee,
        Self::Angle,
        Self::DoubleAngle,
        Self::Tube,
        Self::Pipe,
        Self::Rectangle,
        Self::Circle,
    ];

    /// Code used in the `shape` column of a table.
    pub fn code(self) -> &'static str {
        match self {
            Self::I => "I",
            Self::Channel => "C",
            Self::Tee => "T",
            Self::Angle => "L",
            Self::DoubleAngle => "2L",
            Self::Tube => "RHS",
            Self::Pipe => "CHS",
            Self::Rectangle => "RECT",
            Self::Circle => "ROUND",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::I => "I / H",
            Self::Channel => "Channel",
            Self::Tee => "Tee",
            Self::Angle => "Angle",
            Self::DoubleAngle => "Double angle",
            Self::Tube => "Rectangular hollow",
            Self::Pipe => "Circular hollow / pipe",
            Self::Rectangle => "Flat / square bar",
            Self::Circle => "Round bar",
        }
    }

    /// Parses a `shape` code (case-insensitive; a few common synonyms accepted).
    pub fn from_code(s: &str) -> Option<Self> {
        Some(match s.trim().to_ascii_uppercase().as_str() {
            "I" | "H" | "W" => Self::I,
            "C" | "U" => Self::Channel,
            "T" => Self::Tee,
            "L" => Self::Angle,
            "2L" => Self::DoubleAngle,
            "RHS" | "SHS" | "TUBE" | "HSS-RECT" => Self::Tube,
            "CHS" | "PIPE" | "HSS-ROUND" => Self::Pipe,
            "RECT" | "FLAT" | "SQUARE" => Self::Rectangle,
            "ROUND" | "CIRCLE" => Self::Circle,
            _ => return None,
        })
    }

    /// The family of a Keystone shape (`None` for a General section).
    pub fn of(shape: &SectionShape) -> Option<Self> {
        Some(match shape {
            SectionShape::ISection { .. } => Self::I,
            SectionShape::Channel { .. } => Self::Channel,
            SectionShape::Tee { .. } => Self::Tee,
            SectionShape::Angle { .. } => Self::Angle,
            SectionShape::DoubleAngle { .. } => Self::DoubleAngle,
            SectionShape::Tube { .. } => Self::Tube,
            SectionShape::Pipe { .. } => Self::Pipe,
            SectionShape::Rectangle { .. } => Self::Rectangle,
            SectionShape::Circle { .. } => Self::Circle,
            SectionShape::AsymmetricI { .. }
            | SectionShape::DoubleChannel { .. }
            | SectionShape::General(_)
            | SectionShape::Designed(_) => return None,
        })
    }
}

/// Mass-per-length unit of a table's `mass` column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MassUnit {
    KgPerM,
    LbPerFt,
}

impl MassUnit {
    /// kg/m per unit.
    pub fn to_si(self) -> f64 {
        match self {
            Self::KgPerM => 1.0,
            Self::LbPerFt => 0.453_592_37 / 0.3048,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::KgPerM => "kg/m",
            Self::LbPerFt => "lb/ft",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().replace(' ', "").as_str() {
            "kg/m" => Some(Self::KgPerM),
            "lb/ft" | "plf" => Some(Self::LbPerFt),
            _ => None,
        }
    }
}

/// Section properties as a source tabulates them, in SI (m², m⁴, m³).
/// Axis 3 is the axis perpendicular to the depth (major axis of an I
/// section); single and double angles use geometric axes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Tabulated {
    pub area: Option<f64>,
    pub i33: Option<f64>,
    pub i22: Option<f64>,
    pub torsion: Option<f64>,
    pub s33: Option<f64>,
    pub s22: Option<f64>,
    pub z33: Option<f64>,
    pub z22: Option<f64>,
}

impl Tabulated {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Which properties a section added from the library uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PropertySource {
    /// The shape with its nominal dimensions; Keystone computes the
    /// properties (fillets ignored). Steel design checks need this.
    #[default]
    Dimensions,
    /// A General section with the tabulated properties (computed values fill
    /// in what the table does not list). Design checks that need plate
    /// dimensions cannot run on it.
    Tabulated,
}

/// One section of a table.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionEntry {
    pub name: String,
    /// Product series used for filtering (W, HP, IPE, HEA, HSS, …).
    pub series: String,
    /// Nominal dimensions, SI.
    pub shape: SectionShape,
    /// Tapered flanges (S, C, IPN, UPN, …): `flange_thickness` is the mean
    /// thickness, and minor-axis properties computed with it are high.
    pub sloped_flanges: bool,
    /// Root (fillet) radius when the table gives it, m. Not used in the
    /// computed properties. Always `None` for tubes: their `r` is the outside
    /// corner radius, kept in the shape and used in the properties.
    pub root_radius: Option<f64>,
    /// Tabulated mass per length, kg/m.
    pub mass: Option<f64>,
    pub tabulated: Tabulated,
}

impl SectionEntry {
    pub fn kind(&self) -> ShapeKind {
        ShapeKind::of(&self.shape).unwrap_or(ShapeKind::Rectangle)
    }

    /// Overall depth (along local 2), m.
    pub fn depth(&self) -> f64 {
        self.shape.outline().0
    }

    /// Overall width (along local 3), m.
    pub fn width(&self) -> f64 {
        self.shape.outline().1
    }

    /// Properties computed by Keystone from the nominal dimensions.
    pub fn properties(&self) -> SectionProperties {
        self.shape.properties()
    }

    /// Tabulated mass per length, or the computed area times steel density, kg/m.
    pub fn mass_per_length(&self) -> f64 {
        self.mass
            .unwrap_or_else(|| self.properties().area * STEEL_DENSITY)
    }

    /// A General section with the tabulated properties, falling back to the
    /// computed value for each property the table does not list. `None` when
    /// the table lists neither the area nor I33.
    pub fn tabulated_shape(&self) -> Option<SectionShape> {
        let t = &self.tabulated;
        if t.area.is_none() && t.i33.is_none() {
            return None;
        }
        let c = self.properties();
        Some(SectionShape::General(SectionProperties {
            area: t.area.unwrap_or(c.area),
            torsion: t.torsion.unwrap_or(c.torsion),
            i33: t.i33.unwrap_or(c.i33),
            i22: t.i22.unwrap_or(c.i22),
            as2: c.as2,
            as3: c.as3,
            s33: t.s33.unwrap_or(c.s33),
            s22: t.s22.unwrap_or(c.s22),
            z33: t.z33.unwrap_or(c.z33),
            z22: t.z22.unwrap_or(c.z22),
        }))
    }

    /// A frame section named after the entry. With [`PropertySource::Tabulated`]
    /// and no tabulated values, the dimensioned shape is used.
    pub fn to_frame_section(&self, material: MaterialId, source: PropertySource) -> FrameSection {
        let shape = match source {
            PropertySource::Dimensions => self.shape.clone(),
            PropertySource::Tabulated => {
                self.tabulated_shape().unwrap_or_else(|| self.shape.clone())
            }
        };
        FrameSection::new(self.name.clone(), material, shape)
    }
}

/// Where a table was loaded from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// Embedded in the program (`data/sections/`).
    BuiltIn,
    /// A file in the user's section library folder (or any file loaded by path).
    File(PathBuf),
    /// Converted or parsed in memory, not saved yet.
    Memory,
}

/// A table's header: what it is, where it comes from and on what terms.
#[derive(Debug, Clone, PartialEq)]
pub struct TableMeta {
    /// Short identifier (the file name without extension for user tables).
    pub id: String,
    pub title: String,
    /// Publisher and document.
    pub source: String,
    pub edition: String,
    /// Licence or permission under which the table is used.
    pub licence: String,
    pub url: String,
    pub notes: String,
    /// Unit of every length column; areas, moduli and inertias use its powers.
    pub length_unit: LengthUnit,
    pub mass_unit: MassUnit,
    pub origin: Origin,
}

impl TableMeta {
    /// Metadata with the given identity and SI-millimetre units, other fields empty.
    pub fn new(id: &str, title: &str) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            source: String::new(),
            edition: String::new(),
            licence: String::new(),
            url: String::new(),
            notes: String::new(),
            length_unit: LengthUnit::Mm,
            mass_unit: MassUnit::KgPerM,
            origin: Origin::Memory,
        }
    }

    /// "Title (edition)" for lists.
    pub fn display_name(&self) -> String {
        let t = if self.title.is_empty() {
            &self.id
        } else {
            &self.title
        };
        if self.edition.is_empty() {
            t.clone()
        } else {
            format!("{t} ({})", self.edition)
        }
    }
}

/// A section table: header and entries in file order.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionTable {
    pub meta: TableMeta,
    pub entries: Vec<SectionEntry>,
}

/// Rows a parser or converter could not use: (1-based line number, reason).
pub type Skipped = Vec<(usize, String)>;
