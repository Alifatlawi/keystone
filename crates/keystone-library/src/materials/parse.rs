//! Reading the material tables of `data/materials/` (format in that folder's
//! README): a `#` header block (`keystone-material-table: 1`, `kind`,
//! `title`, `licence`, …), then a CSV table with the standard, edition and
//! source of every row.

use super::*;
use crate::sections::csv::{self, Header};
use keystone_core::GRAVITY;

/// Format version in the `# keystone-material-table:` line.
pub const FORMAT_VERSION: &str = "1";

/// What a table holds (`# kind:` line).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableKind {
    Grades(GradeKind),
    /// Thickness ranges of structural steel grades, keyed by grade id.
    Thickness,
}

/// One row of a thickness table.
#[derive(Debug, Clone, PartialEq)]
pub struct ThicknessRow {
    pub id: String,
    /// `design` (the design code's table) or `product` (the product standard).
    pub product: bool,
    pub source: String,
    pub range: ThicknessRange,
}

/// A parsed table.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub kind: TableKind,
    pub title: String,
    pub licence: String,
    pub grades: Vec<GradeEntry>,
    pub thickness: Vec<ThicknessRow>,
}

/// Parses one table; any row that cannot be read is an error naming its line.
pub fn parse_table(text: &str) -> Result<Table, String> {
    let (comments, records) = csv::read(text);
    let mut kind = None;
    let mut title = String::new();
    let mut licence = String::new();
    let mut version = None;
    for (line, c) in &comments {
        let Some((k, v)) = c.split_once(':') else { continue };
        let v = v.trim();
        match k.trim().to_ascii_lowercase().as_str() {
            "keystone-material-table" => version = Some(v.to_string()),
            "kind" => {
                kind = Some(match v {
                    "concrete" => TableKind::Grades(GradeKind::Concrete),
                    "rebar" => TableKind::Grades(GradeKind::Rebar),
                    "structural-steel" => TableKind::Grades(GradeKind::StructuralSteel),
                    "thickness" => TableKind::Thickness,
                    _ => return Err(format!("line {line}: unknown table kind '{v}'")),
                })
            }
            "title" => title = v.to_string(),
            "licence" | "license" => licence = v.to_string(),
            _ => {}
        }
    }
    match version.as_deref() {
        Some(FORMAT_VERSION) => {}
        Some(v) => return Err(format!("unsupported material table version '{v}'")),
        None => return Err("not a Keystone material table (no '# keystone-material-table: 1' line)".into()),
    }
    let kind = kind.ok_or("the header does not state the table's kind")?;
    if licence.is_empty() {
        return Err("the header does not state the table's licence".into());
    }
    let Some(((_, head), rows)) = records.split_first() else {
        return Err("the table has no header row".into());
    };
    let h = Header::new(head);
    let mut table = Table { kind, title, licence, grades: Vec::new(), thickness: Vec::new() };
    for (line, row) in rows {
        let r = match kind {
            TableKind::Grades(k) => grade_row(&h, row, k).map(|g| table.grades.push(g)),
            TableKind::Thickness => thickness_row(&h, row).map(|t| table.thickness.push(t)),
        };
        r.map_err(|e| format!("line {line}: {e}"))?;
    }
    Ok(table)
}

fn text(h: &Header, row: &[String], col: &str) -> Result<String, String> {
    let v = h.cell(row, col);
    if v.is_empty() { Err(format!("column '{col}' is empty")) } else { Ok(v.to_string()) }
}

fn req(h: &Header, row: &[String], col: &str) -> Result<f64, String> {
    h.num(row, col)?.ok_or_else(|| format!("column '{col}' is empty"))
}

fn grade_row(h: &Header, row: &[String], kind: GradeKind) -> Result<GradeEntry, String> {
    let id = text(h, row, "id")?;
    let units = RowUnits::parse(h.cell(row, "units")).ok_or_else(|| format!("{id}: units must be MPa, psi or ksi"))?;
    let status = Status::from_code(h.cell(row, "status"))
        .ok_or_else(|| format!("{id}: status must be verified, secondary, derived, as-parent or to-confirm"))?;
    let standard = text(h, row, "standard")?;
    let edition = h.cell(row, "edition").to_string();
    let source = text(h, row, "source")?;
    let grade = text(h, row, "grade")?;
    let name = text(h, row, "name")?;
    let s = units.stress();
    let stress = |col: &str| -> Result<Option<f64>, String> { Ok(h.num(row, col)?.map(|v| v * s)) };
    let permille = |col: &str| -> Result<Option<f64>, String> { Ok(h.num(row, col)?.map(|v| v / 1.0e3)) };
    let e = req(h, row, "e")? * s;
    let nu = req(h, row, "nu")?;
    let alpha = req(h, row, "alpha")? * units.alpha() / 1.0e6;
    let unit_weight = req(h, row, "unit_weight")? * units.weight();
    let unit_mass = req(h, row, "density")? * units.density();
    let standard_edition = if edition.is_empty() { standard.clone() } else { format!("{standard}:{edition}") };
    let mut g = MaterialGrade {
        library_id: id.clone(),
        standard: standard_edition,
        grade: grade.clone(),
        source: source.clone(),
        ..Default::default()
    };
    let mut m = Material {
        name,
        kind: kind.material_kind(),
        e,
        nu,
        alpha,
        unit_weight,
        unit_mass,
        fy: 0.0,
        fu: 0.0,
        fc: 0.0,
        grade: None,
    };
    let mut concrete = ConcreteTable::default();
    match kind {
        GradeKind::Concrete => {
            m.fc = stress("fc")?.unwrap_or(0.0);
            g.fc_cube = stress("fc_cube")?;
            if m.fc <= 0.0 && g.fc_cube.is_none() {
                return Err(format!("{id}: a concrete grade needs fc or fc_cube"));
            }
            g.fctm = stress("fctm")?;
            g.eps_cu = permille("eps_cu")?;
            concrete = ConcreteTable {
                fcm: stress("fcm")?,
                fctk005: stress("fctk005")?,
                fctk095: stress("fctk095")?,
                eps_c1: permille("eps_c1")?,
                eps_cu1: permille("eps_cu1")?,
                eps_c2: permille("eps_c2")?,
                eps_cu2: permille("eps_cu2")?,
                n: h.num(row, "n")?,
                eps_c3: permille("eps_c3")?,
                eps_cu3: permille("eps_cu3")?,
            };
        }
        GradeKind::Rebar => {
            m.fy = req(h, row, "fy")? * s;
            g.k = h.num(row, "k")?;
            m.fu = match stress("fu")? {
                Some(fu) => fu,
                None => g.k.map(|k| k * m.fy).ok_or_else(|| format!("{id}: rebar needs fu or k"))?,
            };
            g.fy_max = stress("fy_max")?;
            g.eps_uk = permille("eps_uk")?;
            g.ductility_class = h.cell(row, "ductility_class").to_string();
        }
        GradeKind::StructuralSteel => {
            m.fy = req(h, row, "fy")? * s;
            m.fu = req(h, row, "fu")? * s;
            g.fy_max = stress("fy_max")?;
        }
    }
    if m.fy > 0.0 && m.fu > 0.0 && m.fu < m.fy {
        return Err(format!("{id}: fu is below fy"));
    }
    m.grade = Some(g);
    m.validate().map_err(|e| format!("{id}: {e}"))?;
    // Weight and mass are entered separately (codes round them separately);
    // they must still describe the same material.
    let ratio = m.unit_weight / (m.unit_mass * GRAVITY);
    if !(0.95..=1.05).contains(&ratio) {
        return Err(format!("{id}: unit weight and density disagree by more than 5 %"));
    }
    Ok(GradeEntry {
        id,
        kind,
        region: text(h, row, "region")?,
        standard,
        edition,
        source,
        grade,
        product: h.cell(row, "product").to_string(),
        units,
        status,
        notes: h.cell(row, "notes").to_string(),
        material: m,
        design_thickness: Vec::new(),
        design_thickness_source: String::new(),
        product_thickness: Vec::new(),
        product_thickness_source: String::new(),
        concrete,
    })
}

fn thickness_row(h: &Header, row: &[String]) -> Result<ThicknessRow, String> {
    let id = text(h, row, "id")?;
    let units = RowUnits::parse(h.cell(row, "units")).ok_or_else(|| format!("{id}: units must be MPa, psi or ksi"))?;
    let product = match h.cell(row, "basis") {
        "design" => false,
        "product" => true,
        b => return Err(format!("{id}: basis must be design or product, not '{b}'")),
    };
    let standard = text(h, row, "standard")?;
    let edition = h.cell(row, "edition");
    let source = text(h, row, "source")?;
    let source = if edition.is_empty() { format!("{standard}, {source}") } else { format!("{standard}:{edition}, {source}") };
    let range = ThicknessRange {
        t_max: req(h, row, "t_max")? * units.thickness(),
        fy: req(h, row, "fy")? * units.stress(),
        fu: req(h, row, "fu")? * units.stress(),
    };
    if !(range.t_max > 0.0 && range.fy > 0.0 && range.fu >= range.fy) {
        return Err(format!("{id}: thickness range needs t_max > 0 and fu ≥ fy > 0"));
    }
    Ok(ThicknessRow { id, product, source, range })
}

/// Parses the tables and joins the thickness ranges to their grades. Ids
/// must be unique, ranges must grow in thickness, and the material's fy and
/// fu must be those of the thinnest design range.
pub(crate) fn build(files: &[(&str, &str)]) -> Result<MaterialLibrary, String> {
    let mut entries: Vec<GradeEntry> = Vec::new();
    let mut thickness = Vec::new();
    for (file, text) in files {
        let t = parse_table(text).map_err(|e| format!("{file}: {e}"))?;
        entries.extend(t.grades);
        thickness.extend(t.thickness);
    }
    for (i, e) in entries.iter().enumerate() {
        if entries[..i].iter().any(|o| o.id == e.id) {
            return Err(format!("duplicate grade id '{}'", e.id));
        }
    }
    for t in thickness {
        let Some(e) = entries.iter_mut().find(|e| e.id == t.id) else {
            return Err(format!("thickness range for unknown grade '{}'", t.id));
        };
        if e.kind != GradeKind::StructuralSteel {
            return Err(format!("thickness range for '{}', which is not structural steel", t.id));
        }
        let (list, src) = if t.product {
            (&mut e.product_thickness, &mut e.product_thickness_source)
        } else {
            (&mut e.design_thickness, &mut e.design_thickness_source)
        };
        if list.last().is_some_and(|l| l.t_max >= t.range.t_max) {
            return Err(format!("{}: thickness ranges must be in increasing order", t.id));
        }
        if src.is_empty() {
            *src = t.source.clone();
        } else if *src != t.source {
            return Err(format!("{}: ranges of one basis must have one source", t.id));
        }
        list.push(t.range);
    }
    for e in &mut entries {
        let (ranges, src) = if !e.design_thickness.is_empty() {
            (&e.design_thickness, &e.design_thickness_source)
        } else {
            (&e.product_thickness, &e.product_thickness_source)
        };
        if let Some(first) = ranges.first() {
            let m = &e.material;
            if (first.fy - m.fy).abs() > 1.0 || (first.fu - m.fu).abs() > 1.0 {
                return Err(format!("{}: fy and fu must be those of the thinnest range", e.id));
            }
            let g = e.material.grade.as_mut().expect("set by grade_row");
            g.thickness = ranges.clone();
            g.thickness_source = src.clone();
        }
    }
    Ok(MaterialLibrary { entries })
}
