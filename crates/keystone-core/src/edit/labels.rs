//! Changing labels: renaming joints, frames or areas by a pattern.

use super::*;

/// In what order the new numbers are handed out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LabelOrder {
    /// The order the objects were created in (their ids).
    #[default]
    Creation,
    /// By position (the joint, or the centre of the frame or area): X first,
    /// then Y, then Z, with positions within the model tolerance counted equal.
    Coordinates,
}

/// A renaming scheme: `prefix` followed by numbers from `start` in steps of
/// `step` ("B" from 101: B101, B102, …).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelPattern {
    pub prefix: String,
    pub start: u64,
    pub step: u64,
    pub order: LabelOrder,
}

impl Default for LabelPattern {
    fn default() -> Self {
        Self { prefix: String::new(), start: 1, step: 1, order: LabelOrder::Creation }
    }
}

/// The new names of `ids` (in the pattern's order) as (id, name) pairs.
fn plan<I: Copy + Ord>(ids: &[I], centre: impl Fn(I) -> V3, tol: f64, pattern: &LabelPattern) -> Vec<(I, String)> {
    let mut order: Vec<I> = ids.to_vec();
    order.sort();
    if pattern.order == LabelOrder::Coordinates {
        let key = |i: I| centre(i).map(|c| (c / tol.max(1e-12)).round() as i64);
        order.sort_by_key(|&i| key(i));
    }
    order
        .into_iter()
        .enumerate()
        .map(|(k, i)| (i, format!("{}{}", pattern.prefix, pattern.start + k as u64 * pattern.step.max(1))))
        .collect()
}

/// Renames `joints` by `pattern`. Refused (nothing renamed) when a new name
/// would clash with a joint that is not renamed. Returns how many joints got
/// a new name.
pub fn relabel_joints(model: &mut Model, joints: &BTreeSet<JointId>, pattern: &LabelPattern) -> Result<usize, String> {
    let tol = model.merge_tolerance();
    let list: Vec<JointId> = joints.iter().copied().filter(|&j| model.joints.contains(j)).collect();
    let names = plan(&list, |j| model.joints[j].position, tol, pattern);
    rename(&mut model.joints, names)
}

/// Renames `frames` by `pattern` (positions: frame midpoints); see [`relabel_joints`].
pub fn relabel_frames(model: &mut Model, frames: &BTreeSet<FrameId>, pattern: &LabelPattern) -> Result<usize, String> {
    let tol = model.merge_tolerance();
    let list: Vec<FrameId> = frames.iter().copied().filter(|&f| model.frames.contains(f)).collect();
    let names = plan(
        &list,
        |f| {
            let (a, b) = model.frame_endpoints(f);
            lerp(a, b, 0.5)
        },
        tol,
        pattern,
    );
    rename(&mut model.frames, names)
}

/// Renames `areas` by `pattern` (positions: corner averages); see [`relabel_joints`].
pub fn relabel_areas(model: &mut Model, areas: &BTreeSet<AreaId>, pattern: &LabelPattern) -> Result<usize, String> {
    let tol = model.merge_tolerance();
    let list: Vec<AreaId> = areas.iter().copied().filter(|&a| model.areas.contains(a)).collect();
    let names = plan(
        &list,
        |a| {
            let pts = model.area_points(a);
            let n = pts.len().max(1) as f64;
            pts.iter().fold([0.0; 3], |s, p| add(s, scale(*p, 1.0 / n)))
        },
        tol,
        pattern,
    );
    rename(&mut model.areas, names)
}

fn rename<I: EntityId, T: Named + Renamable + Clone>(arena: &mut Arena<I, T>, names: Vec<(I, String)>) -> Result<usize, String> {
    let renamed: BTreeSet<I> = names.iter().map(|(i, _)| *i).collect();
    let mut seen = BTreeSet::new();
    for (_, n) in &names {
        if n.trim().is_empty() {
            return Err("the new labels would be empty".into());
        }
        if !seen.insert(n.as_str()) {
            return Err(format!("the label {n} would be used twice"));
        }
    }
    let others: BTreeSet<&str> = arena.iter().filter(|(i, _)| !renamed.contains(i)).map(|(_, v)| v.name()).collect();
    if let Some((_, n)) = names.iter().find(|(_, n)| others.contains(n.as_str())) {
        return Err(format!("the label {n} is already used by an object that is not renamed"));
    }
    let mut changed = 0;
    for (i, n) in names {
        if let Some(item) = arena.get_mut(i) {
            if item.name() != n {
                item.set_name(n);
                changed += 1;
            }
        }
    }
    Ok(changed)
}

/// Objects whose label the relabel functions can change.
pub trait Renamable {
    fn set_name(&mut self, name: String);
}

impl Renamable for crate::model::Joint {
    fn set_name(&mut self, name: String) {
        self.name = name;
    }
}

impl Renamable for crate::model::Frame {
    fn set_name(&mut self, name: String) {
        self.name = name;
    }
}

impl Renamable for crate::model::Area {
    fn set_name(&mut self, name: String) {
        self.name = name;
    }
}
