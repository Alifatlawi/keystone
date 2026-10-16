//! Named nodal support types (RFEM's "nodal support" type objects).
//!
//! A [`SupportType`] says, for each of the six degrees of freedom of a joint,
//! whether it is free, fixed or held by a spring, and optionally rotates the
//! joint's local axes (an inclined support). Assigning a type writes those
//! values into the joint's `restraint`, `spring` and `local_axes` (what the
//! analysis uses) and tags the joint with the type, so:
//! * models without types (all older files) analyse and save exactly as
//!   before;
//! * editing a type updates every joint that still carries it;
//! * a joint whose values were later changed by hand keeps its tag but no
//!   longer counts as that type ([`Model::support_type_of`] compares values),
//!   and editing the type leaves it alone.
//!
//! The common types are presets ([`SupportPreset`]); a model gets the
//! preset's type the first time it is assigned, as RFEM does.

use crate::ids::{JointId, Named, SupportTypeId};
use crate::model::{Joint, Model};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One degree of freedom of a support.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum DofSupport {
    Free,
    Fixed,
    /// An elastic support: N/m for translations, N·m/rad for rotations.
    Spring(f64),
}

impl DofSupport {
    pub fn is_fixed(self) -> bool {
        matches!(self, Self::Fixed)
    }

    /// The spring stiffness (0 unless a spring).
    pub fn spring(self) -> f64 {
        match self {
            Self::Spring(k) => k,
            _ => 0.0,
        }
    }

    /// A spring of zero stiffness is free.
    fn normalised(self) -> Self {
        match self {
            Self::Spring(0.0) => Self::Free,
            other => other,
        }
    }
}

/// The common support types, offered as quick buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SupportPreset {
    Fixed,
    Pinned,
    /// Holds UZ only: slides in X and Y.
    Roller,
    /// Holds UY and UZ: slides along X.
    RollerX,
    /// Holds UX and UZ: slides along Y.
    RollerY,
}

impl SupportPreset {
    pub const ALL: [SupportPreset; 5] = [Self::Fixed, Self::Pinned, Self::Roller, Self::RollerX, Self::RollerY];

    /// Name of the type created for this preset.
    pub fn name(self) -> &'static str {
        match self {
            Self::Fixed => "Fixed",
            Self::Pinned => "Pinned",
            Self::Roller => "Roller",
            Self::RollerX => "Roller in X",
            Self::RollerY => "Roller in Y",
        }
    }

    /// What it holds, in a few words (tooltips and the navigator).
    pub fn description(self) -> &'static str {
        match self {
            Self::Fixed => "All six degrees of freedom held",
            Self::Pinned => "Translations held, rotations free",
            Self::Roller => "Only UZ held: slides in X and Y, rotations free",
            Self::RollerX => "UY and UZ held: slides along X, rotations free",
            Self::RollerY => "UX and UZ held: slides along Y, rotations free",
        }
    }

    pub fn restraint(self) -> [bool; 6] {
        match self {
            Self::Fixed => [true; 6],
            Self::Pinned => [true, true, true, false, false, false],
            Self::Roller => [false, false, true, false, false, false],
            Self::RollerX => [false, true, true, false, false, false],
            Self::RollerY => [true, false, true, false, false, false],
        }
    }

    pub fn support_type(self) -> SupportType {
        SupportType::from_values(self.name(), self.restraint(), [0.0; 6], None)
    }

    /// The preset with exactly these restraints and no springs.
    pub fn matching(restraint: [bool; 6], spring: [f64; 6]) -> Option<Self> {
        if spring.iter().any(|&k| k > 0.0) {
            return None;
        }
        Self::ALL.into_iter().find(|p| p.restraint() == restraint)
    }
}

/// A named support type (see the module docs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SupportType {
    pub name: String,
    /// UX, UY, UZ, RX, RY, RZ in the joint's local axes (global unless rotated).
    pub dofs: [DofSupport; 6],
    /// Support axes: the joint local axes angles A, B, C (degrees) given to
    /// every joint of this type (an inclined support). `None` keeps each
    /// joint's own axes (global unless the joint was rotated). Not written
    /// when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axes: Option<[f64; 3]>,
}

impl Named for SupportType {
    fn name(&self) -> &str {
        &self.name
    }
}

/// Zero angles mean global axes.
fn axes_or_global(a: Option<[f64; 3]>) -> Option<[f64; 3]> {
    a.filter(|a| a.iter().any(|&v| v != 0.0))
}

impl SupportType {
    pub fn from_values(name: impl Into<String>, restraint: [bool; 6], spring: [f64; 6], axes: Option<[f64; 3]>) -> Self {
        let dofs = std::array::from_fn(|k| {
            if restraint[k] {
                DofSupport::Fixed
            } else if spring[k] > 0.0 {
                DofSupport::Spring(spring[k])
            } else {
                DofSupport::Free
            }
        });
        Self { name: name.into(), dofs, axes }
    }

    pub fn restraint(&self) -> [bool; 6] {
        self.dofs.map(DofSupport::is_fixed)
    }

    pub fn springs(&self) -> [f64; 6] {
        self.dofs.map(DofSupport::spring)
    }

    /// The preset this type's values equal (no rotated axes, same restraints).
    pub fn preset(&self) -> Option<SupportPreset> {
        if axes_or_global(self.axes).is_some() {
            return None;
        }
        SupportPreset::matching(self.restraint(), self.springs())
    }

    /// Same values (the name aside); a zero spring equals free.
    pub fn same_values(&self, other: &SupportType) -> bool {
        self.dofs.map(DofSupport::normalised) == other.dofs.map(DofSupport::normalised)
            && axes_or_global(self.axes) == axes_or_global(other.axes)
    }

    /// The joint's restraints, springs and (when this type sets them) local
    /// axes are this type's.
    pub fn matches(&self, joint: &Joint) -> bool {
        joint.restraint == self.restraint()
            && joint.spring == self.springs()
            && self.axes.is_none_or(|a| axes_or_global(Some(a)) == axes_or_global(joint.local_axes))
    }

    /// Writes this type's values into `joint` (without tagging it).
    pub fn apply_to(&self, joint: &mut Joint) {
        joint.restraint = self.restraint();
        joint.spring = self.springs();
        if let Some(a) = self.axes {
            joint.local_axes = axes_or_global(Some(a));
        }
    }

    /// Springs finite and not negative, angles finite.
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("the name must not be empty".into());
        }
        for (k, d) in self.dofs.iter().enumerate() {
            if let DofSupport::Spring(v) = d {
                if !(v.is_finite() && *v >= 0.0) {
                    return Err(format!("the spring {} must be zero or positive", crate::model::DOF_LABELS[k]));
                }
            }
        }
        if self.axes.is_some_and(|a| a.iter().any(|v| !v.is_finite())) {
            return Err("the support axes angles must be numbers".into());
        }
        Ok(())
    }

    /// The degrees of freedom held, e.g. "UX UY UZ fixed; RZ spring".
    pub fn summary(&self) -> String {
        let pick = |f: fn(DofSupport) -> bool| -> Vec<&str> {
            (0..6).filter(|&k| f(self.dofs[k].normalised())).map(|k| crate::model::DOF_LABELS[k]).collect()
        };
        let fixed = pick(|d| d.is_fixed());
        let springs = pick(|d| matches!(d, DofSupport::Spring(_)));
        let mut parts = Vec::new();
        if !fixed.is_empty() {
            parts.push(format!("{} fixed", fixed.join(" ")));
        }
        if !springs.is_empty() {
            parts.push(format!("{} spring", springs.join(" ")));
        }
        if parts.is_empty() {
            parts.push("free".into());
        }
        let mut s = parts.join("; ");
        if let Some(a) = axes_or_global(self.axes) {
            s.push_str(&format!("; axes rotated {}°, {}°, {}°", a[0], a[1], a[2]));
        }
        s
    }
}

impl Model {
    /// The support type joint `j` carries, when its values still equal the
    /// type's (see the module docs).
    pub fn support_type_of(&self, j: JointId) -> Option<SupportTypeId> {
        let joint = self.joints.get(j)?;
        let id = joint.support?;
        self.support_types.get(id).filter(|t| t.matches(joint)).map(|_| id)
    }

    /// Gives `joints` the support type `id` (values and tag).
    pub fn assign_support_type(&mut self, joints: impl IntoIterator<Item = JointId>, id: SupportTypeId) {
        let Some(t) = self.support_types.get(id).cloned() else { return };
        for j in joints {
            if let Some(joint) = self.joints.get_mut(j) {
                t.apply_to(joint);
                joint.support = Some(id);
            }
        }
    }

    /// Removes every restraint and spring of `joints` (their local axes stay).
    pub fn clear_supports(&mut self, joints: impl IntoIterator<Item = JointId>) {
        for j in joints {
            if let Some(joint) = self.joints.get_mut(j) {
                joint.restraint = [false; 6];
                joint.spring = [0.0; 6];
                joint.support = None;
            }
        }
    }

    /// The type for `preset`: an existing type with the preset's values
    /// (preferring one with its name), or a new one.
    pub fn preset_support_type(&mut self, preset: SupportPreset) -> SupportTypeId {
        let want = preset.support_type();
        let same: Vec<SupportTypeId> = self.support_types.iter().filter(|(_, t)| t.same_values(&want)).map(|(id, _)| id).collect();
        if let Some(&id) = same.iter().find(|&&id| self.support_types[id].name == want.name).or(same.first()) {
            return id;
        }
        let name = self.support_types.unique_name(preset.name());
        self.support_types.insert(SupportType { name, ..want })
    }

    /// Replaces type `id` by `new` and updates the joints that carry it and
    /// still have its old values. Returns how many joints changed.
    pub fn update_support_type(&mut self, id: SupportTypeId, new: SupportType) -> usize {
        let Some(old) = self.support_types.get(id).cloned() else { return 0 };
        let mut n = 0;
        for joint in self.joints.iter_mut().map(|(_, x)| x) {
            if joint.support == Some(id) && old.matches(joint) {
                new.apply_to(joint);
                n += 1;
            }
        }
        self.support_types[id] = new;
        n
    }

    /// Deletes type `id`. Its joints keep their supports as their own values
    /// (no longer tagged). Returns how many joints carried it.
    pub fn remove_support_type(&mut self, id: SupportTypeId) -> usize {
        let mut n = 0;
        for joint in self.joints.iter_mut().map(|(_, x)| x) {
            if joint.support == Some(id) {
                joint.support = None;
                n += 1;
            }
        }
        self.support_types.remove(id);
        n
    }

    /// Joints per support type (only those whose values match the type).
    pub fn support_type_usage(&self) -> BTreeMap<SupportTypeId, Vec<JointId>> {
        let mut out: BTreeMap<SupportTypeId, Vec<JointId>> = self.support_types.ids().map(|id| (id, Vec::new())).collect();
        for id in self.joints.ids() {
            if let Some(t) = self.support_type_of(id) {
                out.entry(t).or_default().push(id);
            }
        }
        out
    }

    /// Supported joints that carry no (matching) support type: supports from
    /// older files, or edited joint by joint.
    pub fn untyped_supported_joints(&self) -> Vec<JointId> {
        self.joints.iter().filter(|(id, j)| j.is_supported() && self.support_type_of(*id).is_none()).map(|(id, _)| id).collect()
    }

    /// Gives every untyped supported joint a type: an existing type with its
    /// values, a preset's type, or a new user type "Support n". Joints keep
    /// their values exactly (the analysis does not change). Returns (types
    /// created, joints tagged).
    pub fn types_from_existing_supports(&mut self) -> (usize, usize) {
        let joints = self.untyped_supported_joints();
        let before = self.support_types.len();
        for &j in &joints {
            let joint = &self.joints[j];
            // Types made here leave the joint's axes as they are.
            let want = SupportType::from_values("", joint.restraint, joint.spring, None);
            let existing = self.support_types.iter().find(|(_, t)| t.axes.is_none() && t.same_values(&want)).map(|(id, _)| id);
            let id = match existing {
                Some(id) => id,
                None => match want.preset() {
                    Some(p) => self.preset_support_type(p),
                    None => {
                        let name = self.support_types.unique_name("Support 1");
                        self.support_types.insert(SupportType { name, ..want })
                    }
                },
            };
            self.joints[j].support = Some(id);
        }
        (self.support_types.len() - before, joints.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_round_trip_through_values() {
        for p in SupportPreset::ALL {
            let t = p.support_type();
            assert_eq!(t.preset(), Some(p));
            assert_eq!(SupportType::from_values("x", t.restraint(), t.springs(), None).preset(), Some(p));
        }
        let spring = SupportType::from_values("s", [false, false, true, false, false, false], [0.0, 0.0, 0.0, 0.0, 0.0, 5e6], None);
        assert_eq!(spring.preset(), None);
        assert_eq!(spring.summary(), "UZ fixed; RZ spring");
    }

    #[test]
    fn edited_joints_leave_the_type() {
        let mut m = Model::new("t");
        let a = m.add_joint([0.0; 3]);
        let b = m.add_joint([1.0, 0.0, 0.0]);
        let fixed = m.preset_support_type(SupportPreset::Fixed);
        assert_eq!(m.preset_support_type(SupportPreset::Fixed), fixed, "found again, not duplicated");
        m.assign_support_type([a, b], fixed);
        assert_eq!(m.support_type_of(a), Some(fixed));
        // Joint b edited by hand: tagged, but no longer the type.
        m.joints[b].restraint[5] = false;
        assert_eq!(m.support_type_of(b), None);
        assert_eq!(m.untyped_supported_joints(), vec![b]);
        // Editing the type updates a, not b.
        let mut t = m.support_types[fixed].clone();
        t.dofs[3] = DofSupport::Spring(1e7);
        assert_eq!(m.update_support_type(fixed, t), 1);
        assert_eq!(m.joints[a].spring[3], 1e7);
        assert!(!m.joints[a].restraint[3]);
        assert_eq!(m.joints[b].restraint, [true, true, true, true, true, false]);
    }
}
