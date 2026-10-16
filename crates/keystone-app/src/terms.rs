//! Labels that follow the project's naming convention (Define › Project
//! standards… › Axis naming): SAP2000 names (joints, frames, areas; local
//! 1, 2, 3; P, V2, V3, T, M2, M3; I33, I22) or RFEM 6 / Eurocode names
//! (nodes, members, surfaces; local x, y, z; N, Vy, Vz, MT, My, Mz; Iy, Iz).
//! The names themselves are one table, `keystone_core::terms::TERMS`; this
//! module picks the project's convention and composes the labels windows,
//! panels and tables show. Labels are read from the model every frame, so
//! changing the convention in Project standards renames them at once.
//!
//! Only on-screen texts change: files, CSV exports, copied table text, the
//! command line and every value and sign stay as they are.

use crate::tables::schema::{ResultTable, TableId};
use keystone_core::{AxisNaming, LoadDirection, Model, TermKind};

/// The project's naming (SAP names when the model has no standards).
pub fn naming(model: &Model) -> AxisNaming {
    model.standards.as_ref().map_or(AxisNaming::Sap, |s| s.axis_naming)
}

/// The six member force names (solver order P, V2, V3, T, M2, M3).
pub fn forces(model: &Model) -> [&'static str; 6] {
    naming(model).forces()
}

/// The six global degrees of freedom (UX … RZ).
pub fn global_dofs(model: &Model) -> [&'static str; 6] {
    naming(model).global_dofs()
}

/// The six degrees of freedom in joint local axes (U1 … R3).
pub fn local_dofs(model: &Model) -> [&'static str; 6] {
    naming(model).local_dofs()
}

/// The six joint load components in joint local axes (F1 … M3).
pub fn local_loads(model: &Model) -> [&'static str; 6] {
    naming(model).local_loads()
}

/// A section property ("I33" → "Iy").
pub fn section(model: &Model, sap: &'static str) -> &'static str {
    naming(model).term(TermKind::Section, sap)
}

/// An object or property name ("Frame" → "Member", "joints" → "nodes").
pub fn object(model: &Model, sap: &'static str) -> &'static str {
    naming(model).object(sap)
}

/// A load direction for a frame ("Local 2" → "Local z").
pub fn frame_direction(naming: AxisNaming, d: LoadDirection) -> String {
    direction(d, |k| naming.member_axis(k))
}

/// A load direction for an area or joint ("Local 2" → "Local y").
pub fn area_direction(naming: AxisNaming, d: LoadDirection) -> String {
    direction(d, |k| naming.local_axis(k))
}

fn direction(d: LoadDirection, axis: impl Fn(usize) -> &'static str) -> String {
    match d {
        LoadDirection::Local1 => format!("Local {}", axis(1)),
        LoadDirection::Local2 => format!("Local {}", axis(2)),
        LoadDirection::Local3 => format!("Local {}", axis(3)),
        _ => d.label().to_string(),
    }
}

/// A sentence with member force names ("M2 and M3 released at both ends")
/// in the project's naming: whole words only, so "Pinned" or "M30" stay.
pub fn force_text(naming: AxisNaming, text: &str) -> String {
    if naming == AxisNaming::Sap {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        let w = std::mem::take(word);
        match keystone_core::terms::TERMS.iter().find(|t| t.kind == TermKind::Force && t.sap == w) {
            Some(t) => out.push_str(t.en),
            None => out.push_str(&w),
        }
    };
    for c in text.chars() {
        if c.is_alphanumeric() {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// Which names the columns of a table use (`None`: none to translate).
pub fn table_terms(t: TableId) -> Option<TermKind> {
    match t {
        TableId::Joints => Some(TermKind::GlobalDof),
        TableId::FrameSections => Some(TermKind::Section),
        TableId::Result(ResultTable::FrameForces) => Some(TermKind::Force),
        TableId::Result(ResultTable::JointDisplacements | ResultTable::JointTimeHistories) => Some(TermKind::LocalDof),
        TableId::Result(ResultTable::JointReactions | ResultTable::SectionCuts) => Some(TermKind::LocalLoad),
        _ => None,
    }
}

/// A column header as shown on screen: its name ("M3" in "M3 (kN·m)")
/// in the project's naming, the unit unchanged. Copies and exports keep the
/// header as built.
pub fn header(naming: AxisNaming, kind: Option<TermKind>, h: &str) -> String {
    let Some(kind) = kind.filter(|_| naming != AxisNaming::Sap) else { return h.to_string() };
    let (name, rest) = h.split_once(' ').map_or((h, ""), |(a, b)| (a, b));
    match keystone_core::terms::TERMS.iter().find(|t| t.kind == kind && t.sap == name) {
        Some(t) if rest.is_empty() => t.en.to_string(),
        Some(t) => format!("{} {rest}", t.en),
        None => h.to_string(),
    }
}

/// The SAP name of a pasted column title given in EN names ("Iy" → "I33").
pub fn sap_title(kind: Option<TermKind>, title: &str) -> Option<&'static str> {
    keystone_core::sap_name(kind?, title.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(naming: AxisNaming) -> Model {
        let mut m = Model::new("t");
        let mut s = keystone_core::ProjectStandards::for_region(keystone_core::Region::Eurocode);
        s.axis_naming = naming;
        m.standards = Some(s);
        m
    }

    #[test]
    fn labels_follow_the_projects_naming() {
        let en = model(AxisNaming::Eurocode);
        let sap = model(AxisNaming::Sap);
        assert_eq!(forces(&en), ["N", "Vz", "Vy", "MT", "Mz", "My"]);
        assert_eq!(forces(&sap), ["P", "V2", "V3", "T", "M2", "M3"]);
        assert_eq!(forces(&Model::new("no standards")), forces(&sap), "SAP names without standards");
        assert_eq!(section(&en, "I33"), "Iy");
        assert_eq!(object(&en, "Frames"), "Members");
        assert_eq!(object(&sap, "Frames"), "Frames");
        assert_eq!(frame_direction(AxisNaming::Eurocode, LoadDirection::Local2), "Local z");
        assert_eq!(area_direction(AxisNaming::Eurocode, LoadDirection::Local2), "Local y");
        assert_eq!(frame_direction(AxisNaming::Sap, LoadDirection::Local2), "Local 2");
        assert_eq!(frame_direction(AxisNaming::Eurocode, LoadDirection::GlobalZ), "Global Z");
    }

    #[test]
    fn table_headers_keep_their_units() {
        let k = table_terms(TableId::Result(ResultTable::FrameForces));
        assert_eq!(header(AxisNaming::Eurocode, k, "M3 (kN·m)"), "My (kN·m)");
        assert_eq!(header(AxisNaming::Eurocode, k, "Station (m)"), "Station (m)");
        assert_eq!(header(AxisNaming::Sap, k, "M3 (kN·m)"), "M3 (kN·m)");
        let s = table_terms(TableId::FrameSections);
        assert_eq!(header(AxisNaming::Eurocode, s, "I33 (cm^4)"), "Iy (cm^4)");
        assert_eq!(header(AxisNaming::Eurocode, table_terms(TableId::Joints), "UX"), "uX");
        // Reactions are joint forces, not member forces.
        let r = table_terms(TableId::Result(ResultTable::JointReactions));
        assert_eq!(header(AxisNaming::Eurocode, r, "M2 (kN·m)"), "My (kN·m)");
        assert_eq!(header(AxisNaming::Eurocode, None, "M2 (kN·m)"), "M2 (kN·m)");
        assert_eq!(sap_title(s, "Iy"), Some("I33"));
    }

    #[test]
    fn sentences_rename_whole_words() {
        let en = AxisNaming::Eurocode;
        assert_eq!(force_text(en, "M2 and M3 at both ends and torsion T at end i"), "Mz and My at both ends and torsion MT at end i");
        assert_eq!(force_text(en, "Pinned (P, V2) M30"), "Pinned (N, Vz) M30");
        assert_eq!(force_text(AxisNaming::Sap, "M3 released"), "M3 released");
    }
}
