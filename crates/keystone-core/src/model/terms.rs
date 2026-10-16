//! The name table of the two naming conventions of the app: SAP2000 (local
//! axes 1, 2, 3; joints, frames, areas; P, V2, V3, T, M2, M3; I33, I22) and
//! RFEM 6 / Eurocode (local axes x, y, z; nodes, members, surfaces; N, Vy,
//! Vz, MT, My, Mz; Iy, Iz). The project's [`AxisNaming`] chooses one; every
//! label of the user interface that depends on it is looked up here, so the
//! two conventions are defined in one place.
//!
//! Names only: values, signs, files, CSV exports and the command line keep
//! the SAP2000 names and conventions of the program's data model. The
//! member axes map as SAP local 3 (major-axis bending, M3 about it) = EN y,
//! SAP local 2 (minor-axis bending) = EN z; joint and area local axes map
//! 1, 2, 3 = x, y, z (the area normal is local 3 = z in both programs).

use super::standards::AxisNaming;

/// What a name names: the same SAP name can mean different things (the
/// local 2 axis of a member is EN z, of a joint or area EN y).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TermKind {
    /// Member internal forces (end forces, diagrams, releases).
    Force,
    /// Section properties.
    Section,
    /// Displacements, restraints and springs in joint (or area) local axes.
    LocalDof,
    /// Displacements, restraints and springs in global axes.
    GlobalDof,
    /// Forces and moments on a joint in its local axes.
    LocalLoad,
    /// Local axes of a frame (member).
    MemberAxis,
    /// Local axes of a joint or an area.
    LocalAxis,
    /// Bending axes of a section ("3-3" major, "2-2" minor).
    BendingAxis,
    /// Planes of the member local axes.
    MemberPlane,
    /// Object and property names (frame ↔ member, area ↔ surface …).
    Object,
}

impl TermKind {
    pub const ALL: [TermKind; 10] = [
        Self::Force,
        Self::Section,
        Self::LocalDof,
        Self::GlobalDof,
        Self::LocalLoad,
        Self::MemberAxis,
        Self::LocalAxis,
        Self::BendingAxis,
        Self::MemberPlane,
        Self::Object,
    ];
}

/// One entry: the SAP2000 name and the RFEM 6 / Eurocode name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Term {
    pub kind: TermKind,
    pub sap: &'static str,
    pub en: &'static str,
}

const fn t(kind: TermKind, sap: &'static str, en: &'static str) -> Term {
    Term { kind, sap, en }
}

use TermKind as K;

/// The name table. Within each kind every SAP name and every EN name occurs
/// once, so names convert both ways ([`AxisNaming::term`], [`sap_name`]).
pub const TERMS: &[Term] = &[
    // Member internal forces (RFEM: N, Vy, Vz, MT, My, Mz).
    t(K::Force, "P", "N"),
    t(K::Force, "V2", "Vz"),
    t(K::Force, "V3", "Vy"),
    t(K::Force, "T", "MT"),
    t(K::Force, "M2", "Mz"),
    t(K::Force, "M3", "My"),
    // Section properties (EN 1993-1-1 notation).
    t(K::Section, "A", "A"),
    t(K::Section, "As2", "Az"),
    t(K::Section, "As3", "Ay"),
    t(K::Section, "I33", "Iy"),
    t(K::Section, "I22", "Iz"),
    t(K::Section, "J", "It"),
    t(K::Section, "Cw", "Iw"),
    t(K::Section, "S33", "Wel,y"),
    t(K::Section, "S22", "Wel,z"),
    t(K::Section, "Z33", "Wpl,y"),
    t(K::Section, "Z22", "Wpl,z"),
    t(K::Section, "r33", "iy"),
    t(K::Section, "r22", "iz"),
    // Section Designer: product of inertia and principal-axis values
    // (RFEM: Iyz; u, v the principal axes, u nearer y).
    t(K::Section, "I23", "Iyz"),
    t(K::Section, "I33'", "Iu"),
    t(K::Section, "I22'", "Iv"),
    t(K::Section, "S33'", "Wel,u"),
    t(K::Section, "S22'", "Wel,v"),
    t(K::Section, "Z33'", "Wpl,u"),
    t(K::Section, "Z22'", "Wpl,v"),
    // Degrees of freedom in joint local axes.
    t(K::LocalDof, "U1", "ux"),
    t(K::LocalDof, "U2", "uy"),
    t(K::LocalDof, "U3", "uz"),
    t(K::LocalDof, "R1", "φx"),
    t(K::LocalDof, "R2", "φy"),
    t(K::LocalDof, "R3", "φz"),
    // Degrees of freedom in global axes (RFEM: capital axis subscripts).
    t(K::GlobalDof, "UX", "uX"),
    t(K::GlobalDof, "UY", "uY"),
    t(K::GlobalDof, "UZ", "uZ"),
    t(K::GlobalDof, "RX", "φX"),
    t(K::GlobalDof, "RY", "φY"),
    t(K::GlobalDof, "RZ", "φZ"),
    // Joint loads in joint local axes (RFEM nodal loads Px … Mz).
    t(K::LocalLoad, "F1", "Px"),
    t(K::LocalLoad, "F2", "Py"),
    t(K::LocalLoad, "F3", "Pz"),
    t(K::LocalLoad, "M1", "Mx"),
    t(K::LocalLoad, "M2", "My"),
    t(K::LocalLoad, "M3", "Mz"),
    // Member local axes: 1 along the member, 3 the major (y), 2 the minor (z).
    t(K::MemberAxis, "1", "x"),
    t(K::MemberAxis, "2", "z"),
    t(K::MemberAxis, "3", "y"),
    // Joint and area local axes: 3 is the area normal (z).
    t(K::LocalAxis, "1", "x"),
    t(K::LocalAxis, "2", "y"),
    t(K::LocalAxis, "3", "z"),
    t(K::BendingAxis, "3-3", "y-y"),
    t(K::BendingAxis, "2-2", "z-z"),
    t(K::MemberPlane, "1-2", "x-z"),
    t(K::MemberPlane, "1-3", "x-y"),
    // Objects (RFEM 6 names).
    t(K::Object, "Joint", "Node"),
    t(K::Object, "Joints", "Nodes"),
    t(K::Object, "joint", "node"),
    t(K::Object, "joints", "nodes"),
    t(K::Object, "Frame", "Member"),
    t(K::Object, "Frames", "Members"),
    t(K::Object, "frame", "member"),
    t(K::Object, "frames", "members"),
    t(K::Object, "Area", "Surface"),
    t(K::Object, "Areas", "Surfaces"),
    t(K::Object, "area", "surface"),
    t(K::Object, "areas", "surfaces"),
    t(K::Object, "Restraints", "Nodal supports"),
    t(K::Object, "End releases", "Member hinges"),
    t(K::Object, "Release type", "Member hinge"),
    t(K::Object, "Frame section", "Section"),
    t(K::Object, "Frame sections", "Sections"),
    t(K::Object, "Shell section", "Thickness"),
    t(K::Object, "Shell sections", "Thicknesses"),
    t(K::Object, "Output case", "Load case / combination"),
];

/// The SAP2000 name of an EN name of the given kind (`None` when the table
/// has no such EN name).
pub fn sap_name(kind: TermKind, en: &str) -> Option<&'static str> {
    TERMS.iter().find(|t| t.kind == kind && t.en == en).map(|t| t.sap)
}

impl AxisNaming {
    /// The name of a quantity or object of `kind` in this naming, given its
    /// SAP2000 name; names without an entry are returned unchanged.
    pub fn term(self, kind: TermKind, sap: &'static str) -> &'static str {
        match self {
            Self::Sap => sap,
            Self::Eurocode => TERMS.iter().find(|t| t.kind == kind && t.sap == sap).map_or(sap, |t| t.en),
        }
    }

    /// The name of a member force or section property (the first entry of
    /// that SAP name, in table order: forces before joint loads), given its
    /// SAP2000 name; names without an entry are returned unchanged.
    pub fn name(self, sap: &'static str) -> &'static str {
        match self {
            Self::Sap => sap,
            Self::Eurocode => TERMS.iter().find(|t| t.sap == sap).map_or(sap, |t| t.en),
        }
    }

    /// The six member force names (P, V2, V3, T, M2, M3 order).
    pub fn forces(self) -> [&'static str; 6] {
        ["P", "V2", "V3", "T", "M2", "M3"].map(|s| self.term(TermKind::Force, s))
    }

    /// The six joint-local degrees of freedom (U1 … R3 order).
    pub fn local_dofs(self) -> [&'static str; 6] {
        ["U1", "U2", "U3", "R1", "R2", "R3"].map(|s| self.term(TermKind::LocalDof, s))
    }

    /// The six global degrees of freedom (UX … RZ order).
    pub fn global_dofs(self) -> [&'static str; 6] {
        ["UX", "UY", "UZ", "RX", "RY", "RZ"].map(|s| self.term(TermKind::GlobalDof, s))
    }

    /// The six joint load components in joint local axes (F1 … M3 order).
    pub fn local_loads(self) -> [&'static str; 6] {
        ["F1", "F2", "F3", "M1", "M2", "M3"].map(|s| self.term(TermKind::LocalLoad, s))
    }

    /// Name of member local axis `k` (1, 2 or 3).
    pub fn member_axis(self, k: usize) -> &'static str {
        self.term(TermKind::MemberAxis, ["1", "2", "3"][k.clamp(1, 3) - 1])
    }

    /// Name of joint or area local axis `k` (1, 2 or 3).
    pub fn local_axis(self, k: usize) -> &'static str {
        self.term(TermKind::LocalAxis, ["1", "2", "3"][k.clamp(1, 3) - 1])
    }

    /// An object or property name ("Frame" → "Member").
    pub fn object(self, sap: &'static str) -> &'static str {
        self.term(TermKind::Object, sap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_converts_both_ways() {
        for kind in TermKind::ALL {
            let terms: Vec<&Term> = TERMS.iter().filter(|t| t.kind == kind).collect();
            assert!(!terms.is_empty(), "{kind:?} has entries");
            for t in &terms {
                assert_eq!(AxisNaming::Eurocode.term(kind, t.sap), t.en);
                assert_eq!(AxisNaming::Sap.term(kind, t.sap), t.sap);
                assert_eq!(sap_name(kind, t.en), Some(t.sap), "{kind:?} {} ← {}", t.sap, t.en);
            }
            let mut sap: Vec<&str> = terms.iter().map(|t| t.sap).collect();
            let mut en: Vec<&str> = terms.iter().map(|t| t.en).collect();
            sap.sort();
            sap.dedup();
            en.sort();
            en.dedup();
            assert_eq!(sap.len(), terms.len(), "{kind:?}: a SAP name occurs twice");
            assert_eq!(en.len(), terms.len(), "{kind:?}: an EN name occurs twice");
        }
    }

    #[test]
    fn components_in_order() {
        assert_eq!(AxisNaming::Eurocode.forces(), ["N", "Vz", "Vy", "MT", "Mz", "My"]);
        assert_eq!(AxisNaming::Sap.forces(), ["P", "V2", "V3", "T", "M2", "M3"]);
        assert_eq!(AxisNaming::Eurocode.local_dofs(), ["ux", "uy", "uz", "φx", "φy", "φz"]);
        assert_eq!(AxisNaming::Sap.local_dofs(), ["U1", "U2", "U3", "R1", "R2", "R3"]);
        assert_eq!(AxisNaming::Eurocode.global_dofs(), ["uX", "uY", "uZ", "φX", "φY", "φZ"]);
        assert_eq!(AxisNaming::Sap.global_dofs(), ["UX", "UY", "UZ", "RX", "RY", "RZ"]);
        assert_eq!(AxisNaming::Eurocode.local_loads(), ["Px", "Py", "Pz", "Mx", "My", "Mz"]);
        assert_eq!(AxisNaming::Sap.local_loads(), ["F1", "F2", "F3", "M1", "M2", "M3"]);
        assert_eq!([1, 2, 3].map(|k| AxisNaming::Eurocode.member_axis(k)), ["x", "z", "y"]);
        assert_eq!([1, 2, 3].map(|k| AxisNaming::Eurocode.local_axis(k)), ["x", "y", "z"]);
        assert_eq!([1, 2, 3].map(|k| AxisNaming::Sap.member_axis(k)), ["1", "2", "3"]);
        // Forces come before the joint loads that share their SAP names.
        assert_eq!(AxisNaming::Eurocode.name("M2"), "Mz");
        assert_eq!(AxisNaming::Eurocode.object("Frame"), "Member");
        assert_eq!(AxisNaming::Sap.object("Frame"), "Frame");
    }

    #[test]
    fn force_names_match_the_solver_order() {
        // keystone_solver::FORCE_LABELS is P, V2, V3, T, M2, M3.
        assert_eq!(AxisNaming::Sap.forces(), ["P", "V2", "V3", "T", "M2", "M3"]);
        assert_eq!(AxisNaming::Sap.global_dofs(), crate::DOF_LABELS);
    }
}
