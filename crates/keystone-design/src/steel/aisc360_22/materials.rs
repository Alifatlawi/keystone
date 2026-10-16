//! AISC 360-22 Table A3.1, the listed structural steel materials (A3.1a), as
//! data: `data/codes/aisc360/2022/listed-materials.toml`, embedded at build
//! time. A material outside the table is permitted when the engineer of
//! record finds it suitable (A3.1b); Keystone only notes which case applies
//! on the 360-22 check sheets, from the ASTM designation in the material name.

use serde::Deserialize;
use std::sync::OnceLock;

const FILE: &str = include_str!("../../../../../data/codes/aisc360/2022/listed-materials.toml");

/// One row of Table A3.1.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListedMaterial {
    /// Product form: "hot-rolled shapes", "HSS", "plates", "bars", "sheet".
    pub product: String,
    /// ASTM designation, e.g. "A992/A992M".
    pub standard: String,
    /// Permissible grades; empty when the table places no restriction.
    pub grades: Vec<String>,
    /// Other limitations; empty when none.
    pub limitations: String,
}

impl ListedMaterial {
    /// The US designation without the SI suffix: "A992".
    pub fn designation(&self) -> &str {
        self.standard.split('/').next().unwrap_or(&self.standard)
    }
}

/// Source and licence of the table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableMeta {
    pub edition: String,
    pub name: String,
    pub source: String,
    pub licence: String,
    pub revision: u32,
    pub date: String,
    #[serde(default)]
    pub notes: String,
}

/// Table A3.1 with its source.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListedMaterials {
    pub table: TableMeta,
    pub material: Vec<ListedMaterial>,
}

/// The embedded Table A3.1.
pub fn table() -> &'static ListedMaterials {
    static TABLE: OnceLock<ListedMaterials> = OnceLock::new();
    TABLE.get_or_init(|| toml::from_str(FILE).expect("data/codes/aisc360/2022/listed-materials.toml is valid"))
}

/// The rows of a designation ("A572", "A572/A572M", "ASTM A572"), one per product form.
pub fn rows_of(designation: &str) -> Vec<&'static ListedMaterial> {
    let d = designation.trim().trim_start_matches("ASTM").trim();
    let d = d.split('/').next().unwrap_or(d).trim();
    table().material.iter().filter(|m| m.designation().eq_ignore_ascii_case(d)).collect()
}

/// The ASTM designation named in a material name, e.g. "A992" in
/// "A992Fy50" or "ASTM A500 Gr. C": an "A" (not inside a word) followed by
/// two to four digits.
pub fn designation_in(name: &str) -> Option<String> {
    let chars: Vec<char> = name.chars().collect();
    for (k, &c) in chars.iter().enumerate() {
        if !c.eq_ignore_ascii_case(&'a') || (k > 0 && chars[k - 1].is_ascii_alphabetic()) {
            continue;
        }
        let digits: String = chars[k + 1..].iter().take_while(|c| c.is_ascii_digit()).collect();
        let next = chars.get(k + 1 + digits.len());
        if (2..=4).contains(&digits.len()) && !next.is_some_and(|c| c.is_ascii_digit()) {
            return Some(format!("A{digits}"));
        }
    }
    None
}

/// The note on a material for an AISC 360-22 check sheet (A3.1).
pub fn table_a3_1_note(material_name: &str) -> String {
    match designation_in(material_name) {
        Some(d) => {
            let rows = rows_of(&d);
            if rows.is_empty() {
                format!(
                    "Material '{material_name}': ASTM {d} is not a listed material of Table A3.1 (AISC 360-22); \
                     it may be used where the engineer of record finds it suitable (A3.1b)."
                )
            } else {
                let forms: Vec<&str> = rows.iter().map(|r| r.product.as_str()).collect();
                format!(
                    "Material '{material_name}': ASTM {} is a listed material of Table A3.1 (A3.1a) for {}, \
                     subject to the grades and limitations listed there.",
                    rows[0].standard,
                    forms.join(", ")
                )
            }
        }
        None => format!(
            "Material '{material_name}': the steel must be a listed material of Table A3.1 (A3.1a) or one \
             the engineer of record finds suitable (A3.1b); the name gives no ASTM designation to check."
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_a3_1_loads_with_every_product_form() {
        let t = table();
        assert_eq!(t.table.edition, "AISC 360-22");
        // 8 shapes, 7 HSS, 9 plates, 4 bars and 2 sheet rows.
        assert_eq!(t.material.len(), 30);
        for form in ["hot-rolled shapes", "HSS", "plates", "bars", "sheet"] {
            assert!(t.material.iter().any(|m| m.product == form), "{form}");
        }
        // A992 for shapes without a grade restriction; A500 HSS in grades B, C and D.
        let a992 = rows_of("A992");
        assert_eq!(a992.len(), 1);
        assert!(a992[0].grades.is_empty());
        assert_eq!(rows_of("ASTM A500/A500M")[0].grades, ["B", "C", "D"]);
        // A572 is listed for shapes, plates and bars, each Type 1, 2 or 3.
        let a572 = rows_of("a572");
        assert_eq!(a572.len(), 3);
        assert!(a572.iter().all(|r| r.limitations == "Type 1, 2, or 3"));
        // A242 and A1085 Grade B are not listed (A242 was deleted from the referenced standards).
        assert!(rows_of("A242").is_empty());
        assert_eq!(rows_of("A1085")[0].grades, ["A"]);
    }

    #[test]
    fn designations_in_material_names() {
        assert_eq!(designation_in("A992Fy50").as_deref(), Some("A992"));
        assert_eq!(designation_in("ASTM A500 Gr. C").as_deref(), Some("A500"));
        assert_eq!(designation_in("a1085").as_deref(), Some("A1085"));
        assert_eq!(designation_in("STEEL"), None);
        assert_eq!(designation_in("S355"), None);
        assert_eq!(designation_in("GRADE A"), None);
        assert!(table_a3_1_note("A992Fy50").contains("is a listed material of Table A3.1 (A3.1a) for hot-rolled shapes"));
        assert!(table_a3_1_note("A242").contains("not a listed material"));
        assert!(table_a3_1_note("STEEL").contains("A3.1b"));
    }
}
