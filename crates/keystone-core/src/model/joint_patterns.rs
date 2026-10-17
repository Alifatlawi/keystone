//! Joint patterns on the model: assigning values to joints, deleting
//! patterns, and the pattern's value anywhere on a frame or an area (see
//! [`crate::loads::joint_pattern`]).

use super::Model;
use crate::ids::{AreaId, FrameId, JointId, JointPatternId};
use crate::loads::{JointPattern, PatternAssign, PatternFormula, polygon_weights};
use std::collections::{BTreeMap, BTreeSet};

impl Model {
    /// Adds a joint pattern with a unique name.
    pub fn add_joint_pattern(&mut self, name: &str, formula: Option<PatternFormula>) -> JointPatternId {
        let name = self.joint_patterns.unique_name(name);
        self.joint_patterns.insert(JointPattern::new(name, formula))
    }

    /// Gives `joints` values of pattern `id` from `formula` (Assign › Joint
    /// patterns…): the formula's value at each joint replaces its value or
    /// is added to its current value (its own or the pattern formula's);
    /// `Delete` removes the joints' own values so they follow the pattern's
    /// formula again.
    pub fn assign_joint_pattern(&mut self, id: JointPatternId, joints: &BTreeSet<JointId>, formula: PatternFormula, mode: PatternAssign) {
        let positions: Vec<(JointId, [f64; 3])> = joints.iter().filter_map(|&j| self.joints.get(j).map(|x| (j, x.position))).collect();
        let Some(p) = self.joint_patterns.get_mut(id) else { return };
        for (j, pos) in positions {
            match mode {
                PatternAssign::Replace => {
                    p.values.insert(j, formula.value(pos));
                }
                PatternAssign::Add => {
                    let v = p.joint_value(j, pos) + formula.value(pos);
                    p.values.insert(j, v);
                }
                PatternAssign::Delete => {
                    p.values.remove(&j);
                }
            }
        }
    }

    /// The number of loads that use joint pattern `id`.
    pub fn joint_pattern_users(&self, id: JointPatternId) -> usize {
        self.frame_loads.iter().filter(|l| l.joint_pattern == Some(id)).count()
            + self.area_loads.iter().filter(|l| l.joint_pattern == Some(id)).count()
    }

    /// Deletes joint pattern `id` and the loads that use it.
    pub fn delete_joint_pattern(&mut self, id: JointPatternId) {
        self.joint_patterns.remove(id);
        if self.frame_loads.iter().any(|l| l.joint_pattern == Some(id)) {
            self.frame_loads.retain(|l| l.joint_pattern != Some(id));
        }
        if self.area_loads.iter().any(|l| l.joint_pattern == Some(id)) {
            self.area_loads.retain(|l| l.joint_pattern != Some(id));
        }
    }

    /// Deleted joints leave the patterns' joint values.
    pub(crate) fn forget_joint_pattern_values(&mut self, ids: &BTreeSet<JointId>) {
        let touched: Vec<JointPatternId> =
            self.joint_patterns.iter().filter(|(_, p)| p.values.keys().any(|j| ids.contains(j))).map(|(k, _)| k).collect();
        for k in touched {
            self.joint_patterns[k].values.retain(|j, _| !ids.contains(j));
        }
    }

    /// Merged joints: the surviving joint keeps its own value, or takes the
    /// value of a joint merged into it.
    pub(crate) fn joint_patterns_after_merge(&mut self, remap: &BTreeMap<JointId, JointId>) {
        let touched: Vec<JointPatternId> =
            self.joint_patterns.iter().filter(|(_, p)| p.values.keys().any(|j| remap.contains_key(j))).map(|(k, _)| k).collect();
        for k in touched {
            let p = &mut self.joint_patterns[k];
            for (dup, keep) in remap {
                if let Some(v) = p.values.remove(dup) {
                    p.values.entry(*keep).or_insert(v);
                }
            }
        }
    }

    /// The value of pattern `id` at joint `joint` (0 for a missing pattern).
    pub fn joint_pattern_value(&self, id: JointPatternId, joint: JointId) -> f64 {
        match (self.joint_patterns.get(id), self.joints.get(joint)) {
            (Some(p), Some(j)) => p.joint_value(joint, j.position),
            _ => 0.0,
        }
    }

    /// The value of pattern `id` at point `p` of area `area`: the formula
    /// when every corner follows it, otherwise interpolated from the
    /// corners' values (barycentric on triangles, bilinear on
    /// quadrilaterals, mean value coordinates on larger polygons).
    pub fn joint_pattern_on_area(&self, id: JointPatternId, area: AreaId, p: [f64; 3]) -> f64 {
        let (Some(pat), Some(a)) = (self.joint_patterns.get(id), self.areas.get(area)) else { return 0.0 };
        if !a.joints.iter().any(|j| pat.overrides(*j)) {
            return pat.formula_at(p);
        }
        let corners: Vec<[f64; 3]> = a.joints.iter().map(|&j| self.joints[j].position).collect();
        let w = polygon_weights(&corners, p);
        a.joints.iter().zip(w).map(|(&j, w)| w * pat.joint_value(j, self.joints[j].position)).sum()
    }

    /// The value of pattern `id` at point `p` of frame `frame`: the formula
    /// when both end joints follow it, otherwise linear between their values.
    pub fn joint_pattern_on_frame(&self, id: JointPatternId, frame: FrameId, p: [f64; 3]) -> f64 {
        let (Some(pat), Some(f)) = (self.joint_patterns.get(id), self.frames.get(frame)) else { return 0.0 };
        if !pat.overrides(f.joint_i) && !pat.overrides(f.joint_j) {
            return pat.formula_at(p);
        }
        let (a, b) = (self.joints[f.joint_i].position, self.joints[f.joint_j].position);
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let l2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
        let t = if l2 > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1] + (p[2] - a[2]) * d[2]) / l2).clamp(0.0, 1.0) } else { 0.5 };
        let (vi, vj) = (pat.joint_value(f.joint_i, a), pat.joint_value(f.joint_j, b));
        vi + (vj - vi) * t
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loads::{AreaLoad, AreaLoadKind, PatternRestriction, PatternType};

    #[test]
    fn assign_merge_delete() {
        let mut m = Model::new("jp");
        let j: Vec<JointId> = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 0.0, 3.0], [0.0, 0.0, 3.0]].iter().map(|&p| m.add_joint(p)).collect();
        let s = m.shell_sections.insert(crate::properties::ShellSection::new("S", crate::ids::MaterialId(0), crate::properties::ShellKind::Shell, 0.2));
        let a = m.add_area(j.clone(), s);
        let id = m.add_joint_pattern("Water", Some(PatternFormula::hydrostatic(10.0, 2.0)));
        // Formula everywhere: exact at any point, clipped above the level.
        assert!((m.joint_pattern_on_area(id, a, [1.0, 0.0, 0.5]) - 15.0).abs() < 1e-12);
        assert_eq!(m.joint_pattern_on_area(id, a, [1.0, 0.0, 2.5]), 0.0);
        // Joint values: the area interpolates its corners.
        let all: BTreeSet<JointId> = j.iter().copied().collect();
        m.assign_joint_pattern(id, &all, PatternFormula { d: 1.0, ..Default::default() }, PatternAssign::Add);
        assert!((m.joint_pattern_value(id, j[0]) - 21.0).abs() < 1e-12);
        assert!((m.joint_pattern_value(id, j[3]) - 1.0).abs() < 1e-12);
        assert!((m.joint_pattern_on_area(id, a, [2.0, 0.0, 1.5]) - 11.0).abs() < 1e-12);
        let one: BTreeSet<JointId> = [j[0]].into();
        m.assign_joint_pattern(id, &one, PatternFormula { c: 1.0, restriction: PatternRestriction::None, ..Default::default() }, PatternAssign::Replace);
        assert_eq!(m.joint_pattern_value(id, j[0]), 0.0);
        m.assign_joint_pattern(id, &one, PatternFormula::default(), PatternAssign::Delete);
        assert!((m.joint_pattern_value(id, j[0]) - 20.0).abs() < 1e-12);
        // A joint merged into another passes its value on; deleting joints drops theirs.
        let extra = m.add_joint([4.0, 0.0, 0.0]);
        m.joint_patterns[id].values.insert(extra, 7.0);
        m.joint_patterns[id].values.remove(&j[1]);
        crate::edit::merge_joints(&mut m, 1e-6);
        assert_eq!(m.joint_patterns[id].values.get(&j[1]), Some(&7.0));
        m.delete_joints(&[j[1]].into());
        assert!(!m.joint_patterns[id].values.contains_key(&j[1]));
        // Deleting the pattern deletes its loads.
        let pat = m.add_pattern("W", PatternType::Other, 0.0);
        let j2: Vec<JointId> = [[0.0, 1.0, 0.0], [4.0, 1.0, 0.0], [4.0, 1.0, 3.0]].iter().map(|&p| m.add_joint(p)).collect();
        let a2 = m.add_area(j2, s);
        m.area_loads.push(AreaLoad { joint_pattern: Some(id), ..AreaLoad::new(pat, a2, AreaLoadKind::Temperature { delta: 1.0 }) });
        assert_eq!(m.joint_pattern_users(id), 1);
        m.delete_joint_pattern(id);
        assert!(m.area_loads.is_empty() && m.joint_patterns.is_empty());
    }
}
