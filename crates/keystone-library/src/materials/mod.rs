//! The material library: concrete strength classes, reinforcing steel and
//! structural steel grades by standard, read from the tables in
//! `data/materials/` (embedded at build time).
//!
//! Each [`GradeEntry`] carries the [`Material`] it adds to a model (SI values
//! with its [`MaterialGrade`] code data), the region and standard it belongs
//! to, the table or clause its values come from, and a [`Status`] saying how
//! sure the values are. The window Define › Materials › Add from library…
//! filters by region, type and standard ([`Query`]); [`changes`] lists the
//! values of a model material that differ from its library entry.
//!
//! The file format is described in `data/materials/README.md`.

mod parse;

use keystone_core::{Material, MaterialGrade, MaterialKind, Model, ThicknessRange};
use std::sync::OnceLock;

pub use parse::parse_table;

/// Built-in tables: (file name, text), embedded from `data/materials/`.
pub const BUILT_IN: &[(&str, &str)] = &[
    ("concrete.csv", include_str!("../../../../data/materials/concrete.csv")),
    ("reinforcing-steel.csv", include_str!("../../../../data/materials/reinforcing-steel.csv")),
    ("structural-steel.csv", include_str!("../../../../data/materials/structural-steel.csv")),
    (
        "structural-steel-thickness.csv",
        include_str!("../../../../data/materials/structural-steel-thickness.csv"),
    ),
];

/// Material type of a library grade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum GradeKind {
    Concrete,
    Rebar,
    StructuralSteel,
}

impl GradeKind {
    pub const ALL: [GradeKind; 3] = [Self::Concrete, Self::Rebar, Self::StructuralSteel];

    pub fn label(self) -> &'static str {
        match self {
            Self::Concrete => "Concrete",
            Self::Rebar => "Reinforcing steel",
            Self::StructuralSteel => "Structural steel",
        }
    }

    /// The model material kind of grades of this type.
    pub fn material_kind(self) -> MaterialKind {
        match self {
            Self::Concrete => MaterialKind::Concrete,
            Self::Rebar => MaterialKind::Rebar,
            Self::StructuralSteel => MaterialKind::Steel,
        }
    }
}

/// How sure the values of a library row are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    /// Each value was read in the cited standard (or a public copy of it).
    Verified,
    /// Checked against published summaries of the standard (producer data,
    /// technical notes), not against the standard's own text.
    Secondary,
    /// The strengths are the grade's nominal values; the other values are
    /// computed by the cited code formula (for example ACI Ec = 4700·√f'c).
    Derived,
    /// The standard is based on another one and is taken to give the same
    /// values (for example SBC 304 as ACI 318); differences were not checked
    /// against the standard itself.
    AsParent,
    /// Taken from secondary sources; to be confirmed from the standard
    /// before it is relied on.
    ToConfirm,
}

impl Status {
    pub fn code(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Secondary => "secondary",
            Self::Derived => "derived",
            Self::AsParent => "as-parent",
            Self::ToConfirm => "to-confirm",
        }
    }

    pub fn from_code(s: &str) -> Option<Self> {
        Some(match s.trim() {
            "verified" => Self::Verified,
            "secondary" => Self::Secondary,
            "derived" => Self::Derived,
            "as-parent" => Self::AsParent,
            "to-confirm" => Self::ToConfirm,
            _ => return None,
        })
    }

    /// A short phrase for the library window.
    pub fn label(self) -> &'static str {
        match self {
            Self::Verified => "values checked against the standard",
            Self::Secondary => "values checked against published summaries of the standard",
            Self::Derived => "strength from the standard, other values from its formulas",
            Self::AsParent => "values as the parent code; differences not yet checked",
            Self::ToConfirm => "to be confirmed from the standard",
        }
    }
}

/// Further tabulated concrete values (EN 1992-1-1 Table 3.1), shown in the
/// library window; SI (Pa, strains as ratios).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ConcreteTable {
    pub fcm: Option<f64>,
    pub fctk005: Option<f64>,
    pub fctk095: Option<f64>,
    pub eps_c1: Option<f64>,
    pub eps_cu1: Option<f64>,
    pub eps_c2: Option<f64>,
    pub eps_cu2: Option<f64>,
    pub n: Option<f64>,
    pub eps_c3: Option<f64>,
    pub eps_cu3: Option<f64>,
}

/// Units of the values of a table row (column `units`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowUnits {
    /// MPa; kN/m³; kg/m³; 10⁻⁶/K; thickness mm.
    Mpa,
    /// psi; lbf/ft³; lb/ft³; 10⁻⁶/°F; thickness in.
    Psi,
    /// ksi; otherwise as `Psi`.
    Ksi,
}

impl RowUnits {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.trim() {
            "MPa" => Self::Mpa,
            "psi" => Self::Psi,
            "ksi" => Self::Ksi,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Mpa => "MPa",
            Self::Psi => "psi",
            Self::Ksi => "ksi",
        }
    }

    /// One stress unit of the row in Pa.
    pub fn stress(self) -> f64 {
        match self {
            Self::Mpa => 1.0e6,
            Self::Psi => PSI,
            Self::Ksi => 1000.0 * PSI,
        }
    }

    /// One unit weight unit in N/m³.
    pub fn weight(self) -> f64 {
        match self {
            Self::Mpa => 1.0e3,
            _ => LBF / FT3,
        }
    }

    /// One density unit in kg/m³.
    pub fn density(self) -> f64 {
        match self {
            Self::Mpa => 1.0,
            _ => LB / FT3,
        }
    }

    /// Degrees of the row per kelvin (the thermal coefficient column is 10⁻⁶ per degree).
    pub fn alpha(self) -> f64 {
        match self {
            Self::Mpa => 1.0,
            _ => 1.8,
        }
    }

    /// One thickness unit in m.
    pub fn thickness(self) -> f64 {
        match self {
            Self::Mpa => 1.0e-3,
            _ => 0.0254,
        }
    }
}

/// psi in Pa (lbf/in²).
pub const PSI: f64 = LBF / (0.0254 * 0.0254);
const LBF: f64 = 4.448_221_615_260_5;
const LB: f64 = 0.453_592_37;
const FT3: f64 = 0.3048 * 0.3048 * 0.3048;

/// One grade of the library.
#[derive(Debug, Clone, PartialEq)]
pub struct GradeEntry {
    /// Unique identifier, e.g. `en1992-c30-37`.
    pub id: String,
    pub kind: GradeKind,
    /// Region or code family the grade is listed under, e.g. "Eurocode", "USA".
    pub region: String,
    /// Standard that defines the grade, e.g. "EN 1992-1-1".
    pub standard: String,
    /// Edition of the standard, e.g. "2004".
    pub edition: String,
    /// Table or clause the values come from.
    pub source: String,
    /// Grade as the standard names it.
    pub grade: String,
    /// Product form (structural steel): "Shapes and plates", "Hollow sections", …
    pub product: String,
    pub units: RowUnits,
    pub status: Status,
    pub notes: String,
    /// The material with its grade data, ready to add to a model (named
    /// `name` of the table).
    pub material: Material,
    /// Structural steel: thickness ranges of the design code (EN 1993-1-1
    /// Table 3.1); the material uses these when present.
    pub design_thickness: Vec<ThicknessRange>,
    pub design_thickness_source: String,
    /// Structural steel: thickness ranges of the product standard.
    pub product_thickness: Vec<ThicknessRange>,
    pub product_thickness_source: String,
    /// Concrete: further tabulated values.
    pub concrete: ConcreteTable,
}

impl GradeEntry {
    /// "EN 1992-1-1:2004".
    pub fn standard_edition(&self) -> String {
        if self.edition.is_empty() { self.standard.clone() } else { format!("{}:{}", self.standard, self.edition) }
    }

    /// The material, with the thickness ranges of the design code (`false`)
    /// or of the product standard (`true`) when the grade has both.
    pub fn to_material(&self, product_ranges: bool) -> Material {
        let mut m = self.material.clone();
        if product_ranges && !self.product_thickness.is_empty() {
            if let Some(g) = &mut m.grade {
                g.thickness = self.product_thickness.clone();
                g.thickness_source = self.product_thickness_source.clone();
            }
        }
        m
    }

    /// Words searched by [`Query::text`].
    fn haystack(&self) -> String {
        format!(
            "{} {} {} {} {} {}",
            self.material.name, self.grade, self.standard, self.edition, self.region, self.product
        )
        .to_lowercase()
    }
}

/// Filters of [`MaterialLibrary::search`]; `None` and empty text match everything.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Query {
    pub region: Option<String>,
    pub kind: Option<GradeKind>,
    pub standard: Option<String>,
    /// Words that must all appear in the name, grade, standard or product.
    pub text: String,
}

/// The built-in material library.
#[derive(Debug, Clone, Default)]
pub struct MaterialLibrary {
    pub entries: Vec<GradeEntry>,
}

impl MaterialLibrary {
    /// The built-in tables, parsed once. A table that does not parse is a
    /// build error caught by the tests, so this panics on one.
    pub fn built_in() -> &'static MaterialLibrary {
        static LIB: OnceLock<MaterialLibrary> = OnceLock::new();
        LIB.get_or_init(|| {
            parse::build(BUILT_IN).unwrap_or_else(|e| panic!("built-in material tables: {e}"))
        })
    }

    pub fn get(&self, id: &str) -> Option<&GradeEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Regions in table order.
    pub fn regions(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for e in &self.entries {
            if !out.contains(&e.region.as_str()) {
                out.push(&e.region);
            }
        }
        out
    }

    /// Standards of a region and type (all when `None`), in table order.
    pub fn standards(&self, region: Option<&str>, kind: Option<GradeKind>) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for e in &self.entries {
            if region.is_some_and(|r| r != e.region) || kind.is_some_and(|k| k != e.kind) {
                continue;
            }
            if !out.contains(&e.standard.as_str()) {
                out.push(&e.standard);
            }
        }
        out
    }

    /// Indices of the entries matching `q`, in table order.
    pub fn search(&self, q: &Query) -> Vec<usize> {
        let words: Vec<String> = q.text.split_whitespace().map(str::to_lowercase).collect();
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                q.region.as_deref().is_none_or(|r| r == e.region)
                    && q.kind.is_none_or(|k| k == e.kind)
                    && q.standard.as_deref().is_none_or(|s| s == e.standard)
                    && (words.is_empty() || {
                        let h = e.haystack();
                        words.iter().all(|w| h.contains(w.as_str()))
                    })
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// The library entry a model material was taken from, if any.
    pub fn entry_of(&self, m: &Material) -> Option<&GradeEntry> {
        let id = &m.grade.as_ref()?.library_id;
        if id.is_empty() { None } else { self.get(id) }
    }
}

/// A value of a model material that differs from its library entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    /// Short label, e.g. "E", "fy".
    pub field: &'static str,
    /// Library value and current value (SI).
    pub library: f64,
    pub current: f64,
}

/// Values of `m` (E, ν, α, weight, mass, fy, fu, fc) that differ from
/// `entry`'s by more than a relative 1e-9. The name is not compared.
pub fn changes(m: &Material, entry: &GradeEntry) -> Vec<Change> {
    let l = &entry.material;
    let pairs: [(&'static str, f64, f64); 8] = [
        ("E", l.e, m.e),
        ("ν", l.nu, m.nu),
        ("α", l.alpha, m.alpha),
        ("γ", l.unit_weight, m.unit_weight),
        ("ρ", l.unit_mass, m.unit_mass),
        ("fy", l.fy, m.fy),
        ("fu", l.fu, m.fu),
        ("f'c", l.fc, m.fc),
    ];
    pairs
        .into_iter()
        .filter(|(_, a, b)| (a - b).abs() > 1.0e-9 * a.abs().max(b.abs()))
        .map(|(field, library, current)| Change { field, library, current })
        .collect()
}

/// Restores the library values of a model material (keeps its name; the
/// thickness ranges chosen when it was added are kept too).
pub fn reset_to_library(m: &mut Material, entry: &GradeEntry) {
    let name = std::mem::take(&mut m.name);
    let thickness = m.grade.as_ref().map(|g| (g.thickness.clone(), g.thickness_source.clone()));
    *m = entry.material.clone();
    m.name = name;
    if let (Some(g), Some((t, s))) = (&mut m.grade, thickness) {
        g.thickness = t;
        g.thickness_source = s;
    }
}

/// Grade data of a material without a library entry (unchanged otherwise).
pub fn grade_label(g: &MaterialGrade) -> String {
    if g.standard.is_empty() { g.grade.clone() } else { format!("{} ({})", g.grade, g.standard) }
}

/// Material sets for new models: the concrete, structural steel and
/// reinforcing steel a template starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StarterSet {
    /// EN 1992 / EN 1993: C30/37, S355, B500B.
    Eurocode,
    /// ACI 318 / AISC 360 in US customary units: f'c 4000 psi, A992, A615 Grade 60.
    UsCustomary,
    /// ACI 318 in SI: f'c 28 MPa, A992, A615M Grade 420.
    UsMetric,
    /// SBC 304 / SBC 306 (ACI/AISC based): f'c 28 MPa, A992, A615M Grade 420.
    Saudi,
}

impl StarterSet {
    pub const ALL: [StarterSet; 4] = [Self::Eurocode, Self::UsCustomary, Self::UsMetric, Self::Saudi];

    pub fn label(self) -> &'static str {
        match self {
            Self::Eurocode => "Eurocode: C30/37, S355, B500B",
            Self::UsCustomary => "US (ACI/AISC): 4000 psi, A992, A615 Gr 60",
            Self::UsMetric => "US metric (ACI/AISC): 28 MPa, A992, A615M Gr 420",
            Self::Saudi => "Saudi (SBC): 28 MPa, A992, A615M Gr 420",
        }
    }

    /// The material set of a project standard: Eurocode grades for the
    /// Eurocodes, US grades in US customary or metric form by the units, the
    /// SBC set for Saudi Arabia; none for Egypt (ECP grades are not in the
    /// library yet: the template keeps its generic materials).
    pub fn for_standards(standards: &keystone_core::ProjectStandards, units: &keystone_core::UnitSystem) -> Option<StarterSet> {
        use keystone_core::Region;
        match standards.region {
            Region::Eurocode => Some(Self::Eurocode),
            Region::Us if units.is_metric() => Some(Self::UsMetric),
            Region::Us => Some(Self::UsCustomary),
            Region::Saudi => Some(Self::Saudi),
            Region::Egypt => None,
        }
    }

    /// Library ids of the concrete, structural steel and rebar.
    pub fn ids(self) -> [&'static str; 3] {
        match self {
            Self::Eurocode => ["en1992-c30-37", "en10025-2-s355", "en1992-b500b"],
            Self::UsCustomary => ["aci318-fc4000psi", "astm-a992", "astm-a615-gr60"],
            Self::UsMetric => ["aci318-fc28mpa", "astm-a992", "astm-a615m-gr420"],
            Self::Saudi => ["sbc304-fc28mpa", "astm-a992", "astm-a615m-gr420"],
        }
    }
}

/// Gives a template model the grades of `set`: the template's steel and
/// concrete materials (the first of each kind) take the library values and
/// names in place, so every section keeps its material; a reinforcing steel
/// is added. Ids missing from the library are skipped.
pub fn apply_starter_set(model: &mut Model, set: StarterSet) {
    let lib = MaterialLibrary::built_in();
    let [conc, steel, rebar] = set.ids().map(|id| lib.get(id));
    for (entry, kind) in [(conc, MaterialKind::Concrete), (steel, MaterialKind::Steel)] {
        let Some(entry) = entry else { continue };
        let id = model.materials.iter().find(|(_, m)| m.kind == kind).map(|(id, _)| id);
        let mut m = entry.to_material(false);
        match id {
            Some(id) => {
                if model.materials.find(&m.name).is_some_and(|other| other != id) {
                    m.name = fresh_name(model, &m.name);
                }
                model.materials[id] = m;
            }
            None => {
                m.name = fresh_name(model, &m.name);
                model.materials.insert(m);
            }
        }
    }
    if let Some(entry) = rebar {
        if !model.materials.iter().any(|(_, m)| m.kind == MaterialKind::Rebar) {
            let mut m = entry.to_material(false);
            m.name = fresh_name(model, &m.name);
            model.materials.insert(m);
        }
    }
}

/// `base` when no material of the model has that name, else "base (2)", "base (3)", …
/// (grade names often end in a digit, so a number is not appended directly).
pub fn fresh_name(model: &Model, base: &str) -> String {
    if model.materials.find(base).is_none() {
        return base.to_string();
    }
    (2..).map(|n| format!("{base} ({n})")).find(|c| model.materials.find(c).is_none()).expect("unbounded")
}
