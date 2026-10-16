//! Member sets (design groups): several frame objects that form one continuous
//! physical member, e.g. a beam split at the joints where secondary beams frame
//! in, or a column running through two storeys.
//!
//! The analysis is not affected: frames stay separate objects. Design treats a
//! set as one member (unbraced lengths, moment diagrams and demands over the
//! whole set) and reports the same ratio for every frame of it.
//!
//! A valid set lists at least two frames in order along the member; each frame
//! shares a joint with the next one and continues it in a nearly straight line
//! (within [`MAX_KINK_DEGREES`]). Frames may run in either direction.

use crate::ids::*;
use crate::model::{Model, distance};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Largest angle between consecutive frames of a set, degrees.
pub const MAX_KINK_DEGREES: f64 = 1.0;

/// A named, ordered list of frames designed as one member.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MemberSet {
    pub name: String,
    /// Frames in order along the member, from one end to the other.
    pub frames: Vec<FrameId>,
}

impl Named for MemberSet {
    fn name(&self) -> &str {
        &self.name
    }
}

/// One frame of a laid-out set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SetPiece {
    pub frame: FrameId,
    /// The frame runs from joint j to joint i along the set.
    pub reversed: bool,
    /// Distance of the piece's first point (in set direction) from the set start, m.
    pub start: f64,
    pub length: f64,
}

/// A set laid out along its length.
#[derive(Debug, Clone, PartialEq)]
pub struct SetLayout {
    pub pieces: Vec<SetPiece>,
    /// Total length, m.
    pub length: f64,
    /// First and last joint of the member.
    pub start_joint: JointId,
    pub end_joint: JointId,
}

impl SetLayout {
    /// The joints at the start of each piece after the first (the inner joints).
    pub fn inner_joints(&self, model: &Model) -> Vec<JointId> {
        self.pieces[1..]
            .iter()
            .map(|p| {
                let f = &model.frames[p.frame];
                if p.reversed { f.joint_j } else { f.joint_i }
            })
            .collect()
    }
}

fn unit(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if n > 0.0 { [d[0] / n, d[1] / n, d[2] / n] } else { [0.0; 3] }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn min_cos() -> f64 {
    MAX_KINK_DEGREES.to_radians().cos()
}

/// Lays out `frames`, in the given order, as one continuous member, or says
/// why they do not form one.
pub fn layout(model: &Model, frames: &[FrameId]) -> Result<SetLayout, String> {
    if frames.len() < 2 {
        return Err("a member set needs at least two frames".into());
    }
    let mut seen = BTreeSet::new();
    for &f in frames {
        if !model.frames.contains(f) {
            return Err("a frame of the set no longer exists".into());
        }
        if !seen.insert(f) {
            return Err(format!("frame {} is listed twice", model.frames[f].name));
        }
    }
    let name = |f: FrameId| model.frames[f].name.as_str();
    let (f0, f1) = (&model.frames[frames[0]], &model.frames[frames[1]]);
    let touches = |j: JointId, f: &crate::model::Frame| f.joint_i == j || f.joint_j == j;
    let first_reversed = if touches(f0.joint_j, f1) {
        false
    } else if touches(f0.joint_i, f1) {
        true
    } else {
        return Err(format!("frames {} and {} do not share a joint", name(frames[0]), name(frames[1])));
    };
    let start_joint = if first_reversed { f0.joint_j } else { f0.joint_i };
    let mut end = start_joint;
    let mut visited = BTreeSet::from([start_joint]);
    let mut pieces = Vec::with_capacity(frames.len());
    let mut pos = 0.0;
    let mut prev_dir: Option<[f64; 3]> = None;
    for (k, &id) in frames.iter().enumerate() {
        let f = &model.frames[id];
        let reversed = if f.joint_i == end {
            false
        } else if f.joint_j == end {
            true
        } else {
            return Err(format!("frames {} and {} do not share a joint", name(frames[k - 1]), name(id)));
        };
        let (a, b) = if reversed { (f.joint_j, f.joint_i) } else { (f.joint_i, f.joint_j) };
        let (pa, pb) = (model.joints[a].position, model.joints[b].position);
        let length = distance(pa, pb);
        if length <= model.merge_tolerance() {
            return Err(format!("frame {} has zero length", name(id)));
        }
        let dir = unit(pa, pb);
        if let Some(p) = prev_dir {
            let c = dot(p, dir);
            if c < min_cos() {
                let angle = c.clamp(-1.0, 1.0).acos().to_degrees();
                return Err(format!(
                    "frames {} and {} are not in line (they meet at {angle:.1} degrees)",
                    name(frames[k - 1]),
                    name(id)
                ));
            }
        }
        if !visited.insert(b) {
            return Err(format!("the frames close on themselves at frame {}", name(id)));
        }
        pieces.push(SetPiece { frame: id, reversed, start: pos, length });
        pos += length;
        prev_dir = Some(dir);
        end = b;
    }
    Ok(SetLayout { pieces, length: pos, start_joint, end_joint: end })
}

/// Orders an unordered collection of frames into a chain along the member
/// (for creating a set from a selection). The chain runs in the direction most
/// of its length is drawn in.
pub fn order_chain(model: &Model, frames: &BTreeSet<FrameId>) -> Result<Vec<FrameId>, String> {
    let ids: Vec<FrameId> = frames.iter().copied().filter(|&f| model.frames.contains(f)).collect();
    if ids.len() < 2 {
        return Err("select at least two frames".into());
    }
    let mut at: BTreeMap<JointId, Vec<FrameId>> = BTreeMap::new();
    for &f in &ids {
        let fr = &model.frames[f];
        at.entry(fr.joint_i).or_default().push(f);
        at.entry(fr.joint_j).or_default().push(f);
    }
    if let Some((j, _)) = at.iter().find(|(_, v)| v.len() > 2) {
        return Err(format!("more than two of the frames meet at joint {}", model.joints.name_of(*j)));
    }
    let ends: Vec<JointId> = at.iter().filter(|(_, v)| v.len() == 1).map(|(j, _)| *j).collect();
    if ends.len() != 2 {
        return Err("the frames do not form one open chain".into());
    }
    let mut chain = Vec::with_capacity(ids.len());
    let mut joint = ends[0];
    let mut prev: Option<FrameId> = None;
    while let Some(&f) = at[&joint].iter().find(|&&f| Some(f) != prev) {
        chain.push(f);
        let fr = &model.frames[f];
        joint = if fr.joint_i == joint { fr.joint_j } else { fr.joint_i };
        prev = Some(f);
        if chain.len() > ids.len() {
            break;
        }
    }
    if chain.len() != ids.len() {
        return Err("the frames are not all connected in one chain".into());
    }
    // Follow the drawing direction of most of the length.
    let lay = layout(model, &chain)?;
    let forward: f64 = lay.pieces.iter().map(|p| if p.reversed { -p.length } else { p.length }).sum();
    if forward < 0.0 {
        chain.reverse();
    }
    layout(model, &chain)?;
    Ok(chain)
}

/// True when frames `a` and `b` continue each other straight through joint `j`
/// with the same section and rotation and without a moment release there.
fn continues(model: &Model, a: FrameId, b: FrameId, j: JointId) -> bool {
    let (fa, fb) = (&model.frames[a], &model.frames[b]);
    if fa.section != fb.section || (fa.angle - fb.angle).abs() > 1e-9 {
        return false;
    }
    let released = |f: &crate::model::Frame| {
        let end = if f.joint_i == j { &f.releases.i } else { &f.releases.j };
        end[4] || end[5]
    };
    if released(fa) || released(fb) {
        return false;
    }
    let away = |f: &crate::model::Frame| {
        let other = if f.joint_i == j { f.joint_j } else { f.joint_i };
        unit(model.joints[j].position, model.joints[other].position)
    };
    dot(away(fa), away(fb)) <= -min_cos()
}

/// True when a member running through joint `j` (frames `a` and `b`) is held
/// there, so a chain must end: the joint is supported, or for a horizontal
/// member a column or brace (a frame that is not horizontal) frames in, or for
/// a column or brace any other frame frames in.
fn held_at(model: &Model, all_at: &BTreeMap<JointId, Vec<FrameId>>, a: FrameId, b: FrameId, j: JointId) -> bool {
    if model.joints[j].is_supported() {
        return true;
    }
    let horizontal = |f: FrameId| {
        let (p, q) = model.frame_endpoints(f);
        unit(p, q)[2].abs() < 0.1
    };
    let pair_horizontal = horizontal(a);
    all_at.get(&j).into_iter().flatten().filter(|&&f| f != a && f != b).any(|&f| !pair_horizontal || !horizontal(f))
}

/// Chains of two or more frames (taken from `frames`) that continue each other
/// in a straight line through their shared joints, with the same section and
/// rotation and no moment release at the shared joints, as a beam split where
/// secondary beams frame in or a column split between floors without beams.
/// A chain ends at supported joints, where a column or brace meets a
/// horizontal member, where anything meets a column or brace, and where three
/// or more of the frames continue in line. Each chain is ordered along the
/// member, in the direction most of its length is drawn in.
pub fn collinear_chains(model: &Model, frames: &BTreeSet<FrameId>) -> Vec<Vec<FrameId>> {
    let mut all_at: BTreeMap<JointId, Vec<FrameId>> = BTreeMap::new();
    for (id, fr) in model.frames.iter() {
        all_at.entry(fr.joint_i).or_default().push(id);
        all_at.entry(fr.joint_j).or_default().push(id);
    }
    let ids: Vec<FrameId> = frames.iter().copied().filter(|&f| model.frames.contains(f)).collect();
    let mut at: BTreeMap<JointId, Vec<FrameId>> = BTreeMap::new();
    for &f in &ids {
        let fr = &model.frames[f];
        if fr.joint_i != fr.joint_j {
            at.entry(fr.joint_i).or_default().push(f);
            at.entry(fr.joint_j).or_default().push(f);
        }
    }
    // Links through each joint: pairs that continue each other, kept only when
    // each frame of the pair has exactly one partner there.
    let mut links: BTreeMap<FrameId, Vec<FrameId>> = BTreeMap::new();
    for (&j, list) in &at {
        let mut pairs = Vec::new();
        for (k, &a) in list.iter().enumerate() {
            for &b in &list[k + 1..] {
                if continues(model, a, b, j) && !held_at(model, &all_at, a, b, j) {
                    pairs.push((a, b));
                }
            }
        }
        for &(a, b) in &pairs {
            let partners = |x: FrameId| pairs.iter().filter(|p| p.0 == x || p.1 == x).count();
            if partners(a) == 1 && partners(b) == 1 {
                links.entry(a).or_default().push(b);
                links.entry(b).or_default().push(a);
            }
        }
    }
    let mut done: BTreeSet<FrameId> = BTreeSet::new();
    let mut out = Vec::new();
    for &f in &ids {
        if done.contains(&f) || !links.contains_key(&f) || links[&f].len() != 1 {
            continue;
        }
        // `f` ends a chain: walk it.
        let mut chain = vec![f];
        let mut prev = f;
        let mut cur = links[&f][0];
        loop {
            if chain.contains(&cur) {
                break;
            }
            chain.push(cur);
            match links[&cur].iter().find(|&&n| n != prev) {
                Some(&n) => {
                    prev = cur;
                    cur = n;
                }
                None => break,
            }
        }
        done.extend(chain.iter().copied());
        let set: BTreeSet<FrameId> = chain.iter().copied().collect();
        if let Ok(ordered) = order_chain(model, &set) {
            out.push(ordered);
        }
    }
    out
}

/// A set name "MS1", "MS2", ... not used yet.
fn next_name(model: &Model) -> String {
    (1..).map(|n| format!("MS{n}")).find(|n| model.member_sets.find(n).is_none()).expect("a free name")
}

/// Takes `frames` out of every set; sets left with fewer than two frames are
/// removed.
fn release_frames(model: &mut Model, frames: &BTreeSet<FrameId>) {
    model.prune_member_sets(frames);
}

/// Creates a member set from `frames` (in any order; they must form one
/// continuous, straight chain). Frames that were in other sets leave them.
/// `name` defaults to the next free "MS<n>".
pub fn create_member_set(model: &mut Model, frames: &BTreeSet<FrameId>, name: Option<&str>) -> Result<MemberSetId, String> {
    let chain = order_chain(model, frames)?;
    let name = match name.map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) if model.member_sets.find(n).is_some() => return Err(format!("a member set named {n} already exists")),
        Some(n) => n.to_string(),
        None => next_name(model),
    };
    release_frames(model, &chain.iter().copied().collect());
    Ok(model.member_sets.insert(MemberSet { name, frames: chain }))
}

/// Creates a set for every chain of collinear frames (see [`collinear_chains`])
/// among `frames` that are not in a set yet. Returns the new sets.
pub fn generate_member_sets(model: &mut Model, frames: &BTreeSet<FrameId>) -> Vec<MemberSetId> {
    let taken = model.member_set_index();
    let free: BTreeSet<FrameId> = frames.iter().copied().filter(|f| !taken.contains_key(f)).collect();
    collinear_chains(model, &free)
        .into_iter()
        .map(|frames| {
            let name = next_name(model);
            model.member_sets.insert(MemberSet { name, frames })
        })
        .collect()
}

/// Removes every set that contains one of `frames`. Returns how many were removed.
pub fn dissolve_member_sets(model: &mut Model, frames: &BTreeSet<FrameId>) -> usize {
    let ids: Vec<MemberSetId> =
        model.member_sets.iter().filter(|(_, s)| s.frames.iter().any(|f| frames.contains(f))).map(|(id, _)| id).collect();
    for &id in &ids {
        model.groups_dissolve_set(id);
        model.member_sets.remove(id);
    }
    ids.len()
}

impl Model {
    /// The set a frame belongs to (the first one, if several list it).
    pub fn member_set_of(&self, frame: FrameId) -> Option<MemberSetId> {
        self.member_sets.iter().find(|(_, s)| s.frames.contains(&frame)).map(|(id, _)| id)
    }

    /// Frame → set for every frame in a set (the first set wins for frames listed twice).
    pub fn member_set_index(&self) -> BTreeMap<FrameId, MemberSetId> {
        let mut out = BTreeMap::new();
        for (id, s) in self.member_sets.iter() {
            for &f in &s.frames {
                out.entry(f).or_insert(id);
            }
        }
        out
    }

    /// The layout of a set, or why its frames do not form one member.
    pub fn member_set_layout(&self, id: MemberSetId) -> Result<SetLayout, String> {
        let s = self.member_sets.get(id).ok_or("the member set does not exist")?;
        layout(self, &s.frames)
    }

    /// Deletes a member set; groups that held it get its frames instead.
    pub fn delete_member_set(&mut self, id: MemberSetId) {
        self.groups_dissolve_set(id);
        self.member_sets.remove(id);
    }

    /// Removes deleted frames from the sets; sets left with fewer than two
    /// frames are removed.
    pub(crate) fn prune_member_sets(&mut self, deleted: &BTreeSet<FrameId>) {
        let touched: Vec<MemberSetId> =
            self.member_sets.iter().filter(|(_, s)| s.frames.iter().any(|f| deleted.contains(f))).map(|(id, _)| id).collect();
        for id in touched {
            let s = &mut self.member_sets[id];
            s.frames.retain(|f| !deleted.contains(f));
            if s.frames.len() < 2 {
                self.groups_dissolve_set(id);
                self.member_sets.remove(id);
            }
        }
    }

    /// Keeps sets continuous when frame `first` was split at its old joint j
    /// side into `first` and `second` (see [`crate::edit::mesh::split_frame`]).
    pub(crate) fn member_sets_after_split(&mut self, first: FrameId, second: FrameId, old_i: JointId, old_j: JointId) {
        let touched: Vec<MemberSetId> =
            self.member_sets.iter().filter(|(_, s)| s.frames.contains(&first)).map(|(id, _)| id).collect();
        for id in touched {
            let frames = &self.member_sets[id].frames;
            let k = frames.iter().position(|&f| f == first).expect("listed");
            let touches = |f: FrameId, j: JointId| self.frames.get(f).is_some_and(|x| x.joint_i == j || x.joint_j == j);
            // The set runs from old joint i to old joint j through this frame
            // unless its neighbours say otherwise.
            let forward = if k + 1 < frames.len() {
                touches(frames[k + 1], old_j)
            } else if k > 0 {
                touches(frames[k - 1], old_i)
            } else {
                true
            };
            let at = if forward { k + 1 } else { k };
            self.member_sets[id].frames.insert(at, second);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates;

    /// A 9 m beam drawn as three frames (the middle one reversed) plus a cross beam.
    fn split_beam() -> (Model, Vec<FrameId>) {
        let mut m = templates::portal_frame_2d(1, 9.0, 1, 3.0);
        let sec = m.sections.find("BEAM").unwrap();
        let a = m.add_frame_between([0.0, 0.0, 6.0], [3.0, 0.0, 6.0], sec);
        let b = m.add_frame_between([6.0, 0.0, 6.0], [3.0, 0.0, 6.0], sec);
        let c = m.add_frame_between([6.0, 0.0, 6.0], [9.0, 0.0, 6.0], sec);
        m.add_frame_between([3.0, 0.0, 6.0], [3.0, 4.0, 6.0], sec);
        (m, vec![a, b, c])
    }

    #[test]
    fn layout_follows_the_chain_in_either_direction() {
        let (m, f) = split_beam();
        let l = layout(&m, &f).unwrap();
        assert!((l.length - 9.0).abs() < 1e-12);
        assert_eq!(l.pieces.iter().map(|p| p.reversed).collect::<Vec<_>>(), [false, true, false]);
        assert_eq!(l.pieces.iter().map(|p| p.start).collect::<Vec<_>>(), [0.0, 3.0, 6.0]);
        assert_eq!(l.inner_joints(&m).len(), 2);
        let back: Vec<FrameId> = f.iter().rev().copied().collect();
        let r = layout(&m, &back).unwrap();
        assert_eq!(r.start_joint, l.end_joint);
        assert!(layout(&m, &[f[0], f[2]]).unwrap_err().contains("do not share a joint"));
        assert!(layout(&m, &[f[0]]).is_err());
        assert!(layout(&m, &[f[0], f[1], f[0]]).unwrap_err().contains("twice"));
    }

    #[test]
    fn kinks_are_rejected() {
        let mut m = templates::portal_frame_2d(1, 9.0, 1, 3.0);
        let sec = m.sections.find("BEAM").unwrap();
        let a = m.add_frame_between([0.0, 0.0, 6.0], [3.0, 0.0, 6.0], sec);
        let b = m.add_frame_between([3.0, 0.0, 6.0], [6.0, 0.0, 6.3], sec);
        let e = layout(&m, &[a, b]).unwrap_err();
        assert!(e.contains("not in line"), "{e}");
        // A slight misalignment (0.5 degrees) is accepted.
        let c = m.add_frame_between([3.0, 0.0, 6.0], [6.0, 0.0, 6.0 + 3.0 * 0.5f64.to_radians().tan()], sec);
        assert!(layout(&m, &[a, c]).is_ok());
    }

    #[test]
    fn chains_are_found_and_ordered() {
        let (m, f) = split_beam();
        let all: BTreeSet<FrameId> = m.frames.ids().collect();
        let chains = collinear_chains(&m, &all);
        // The split beam; the portal's own members are single frames.
        assert!(chains.contains(&f), "{chains:?}");
        assert!(chains.iter().all(|c| c.len() >= 2));
        let sel: BTreeSet<FrameId> = f.iter().copied().collect();
        assert_eq!(order_chain(&m, &sel).unwrap(), f);
        // A moment release at an inner joint ends the chain there.
        let mut released = m.clone();
        released.frames[f[1]].releases.j[5] = true;
        let chains = collinear_chains(&released, &sel);
        assert_eq!(chains, vec![vec![f[1], f[2]]]);
    }

    #[test]
    fn chains_end_at_columns_floors_and_supports() {
        // Two bays, two storeys: beams do not continue across columns and
        // columns do not continue through floors.
        let mut m = templates::portal_frame_2d(2, 6.0, 2, 3.0);
        let all: BTreeSet<FrameId> = m.frames.ids().collect();
        assert!(collinear_chains(&m, &all).is_empty());
        // A beam split where a secondary beam frames in is one member; a
        // column split at mid-storey with nothing framing in is one member.
        let beam = m.frames.ids().find(|&f| {
            let (a, b) = m.frame_endpoints(f);
            a[2] == 6.0 && b[2] == 6.0 && a[0].min(b[0]) == 0.0
        }).unwrap();
        let col = m.frames.ids().find(|&f| {
            let (a, b) = m.frame_endpoints(f);
            a[0] == 0.0 && b[0] == 0.0 && a[2].min(b[2]) == 0.0
        }).unwrap();
        let beam_parts = crate::edit::divide_frame(&mut m, beam, 2);
        let mid = m.frames[beam_parts[0]].joint_j;
        let p = m.joints[mid].position;
        let sec = m.frames[beam].section;
        m.add_frame_between(p, [p[0], 4.0, p[2]], sec);
        let col_parts = crate::edit::divide_frame(&mut m, col, 2);
        let all: BTreeSet<FrameId> = m.frames.ids().collect();
        let chains = collinear_chains(&m, &all);
        assert_eq!(chains.len(), 2, "{chains:?}");
        assert!(chains.contains(&beam_parts));
        assert!(chains.contains(&col_parts));
        // A support at the split joint ends the column chain.
        let j = m.frames[col_parts[0]].joint_j;
        m.joints[j].restraint = crate::model::restraint::PINNED;
        assert_eq!(collinear_chains(&m, &all), vec![beam_parts]);
    }

    #[test]
    fn deleting_and_splitting_frames_keeps_sets_consistent() {
        let (mut m, f) = split_beam();
        let id = m.member_sets.insert(MemberSet { name: "B1".into(), frames: f.clone() });
        assert_eq!(m.member_set_of(f[1]), Some(id));
        // Dividing the reversed middle frame inserts the new piece in chain order.
        let parts = crate::edit::divide_frame(&mut m, f[1], 2);
        assert_eq!(parts.len(), 2);
        let l = m.member_set_layout(id).expect("still continuous");
        assert_eq!(l.pieces.len(), 4);
        assert!((l.length - 9.0).abs() < 1e-9);
        let parts = crate::edit::divide_frame(&mut m, f[2], 3);
        assert_eq!(m.member_set_layout(id).unwrap().pieces.len(), 6);
        // Deleting frames removes them; a set left with one frame goes away.
        m.delete_frames(&parts[1..].iter().copied().collect());
        assert_eq!(m.member_sets[id].frames.len(), 4);
        let keep = m.member_sets[id].frames[0];
        let rest: BTreeSet<FrameId> = m.member_sets[id].frames[1..].iter().copied().collect();
        m.delete_frames(&rest);
        assert!(!m.member_sets.contains(id));
        assert!(m.frames.contains(keep));
    }

    #[test]
    fn joining_frames_keeps_the_set_continuous() {
        let mut m = templates::portal_frame_2d(1, 9.0, 1, 3.0);
        let sec = m.sections.find("BEAM").unwrap();
        let a = m.add_frame_between([0.0, 0.0, 6.0], [3.0, 0.0, 6.0], sec);
        let b = m.add_frame_between([3.0, 0.0, 6.0], [6.0, 0.0, 6.0], sec);
        let c = m.add_frame_between([6.0, 0.0, 6.0], [9.0, 0.0, 6.0], sec);
        let id = m.member_sets.insert(MemberSet { name: "B1".into(), frames: vec![a, b, c] });
        crate::edit::join_collinear_frames(&mut m, &[a, b].into());
        let l = m.member_set_layout(id).unwrap();
        assert_eq!(l.pieces.len(), 2);
        assert!((l.length - 9.0).abs() < 1e-9);
    }

    #[test]
    fn create_generate_and_dissolve() {
        let (mut m, f) = split_beam();
        let sel: BTreeSet<FrameId> = f.iter().copied().collect();
        let id = create_member_set(&mut m, &sel, None).unwrap();
        assert_eq!(m.member_sets[id].name, "MS1");
        assert_eq!(m.member_sets[id].frames, f);
        assert!(create_member_set(&mut m, &sel, Some("MS1")).unwrap_err().contains("already exists"));
        // A new set over part of the frames takes them out of the old one.
        let two = create_member_set(&mut m, &[f[1], f[2]].into(), Some("B2")).unwrap();
        assert!(!m.member_sets.contains(id), "one frame left: the old set goes");
        assert_eq!(m.member_set_of(f[2]), Some(two));
        assert_eq!(dissolve_member_sets(&mut m, &[f[1]].into()), 1);
        assert!(m.member_sets.is_empty());
        // Generation skips frames already in sets.
        let all: BTreeSet<FrameId> = m.frames.ids().collect();
        let new = generate_member_sets(&mut m, &all);
        assert!(new.iter().any(|&s| m.member_sets[s].frames == f));
        assert!(generate_member_sets(&mut m, &all).is_empty());
        // Every generated set is reported clean by the model check.
        let issues = crate::check::check(&m, &Default::default());
        assert!(!issues.iter().any(|i| i.kind == crate::check::IssueKind::MemberSet), "{issues:?}");
    }

    #[test]
    fn model_check_reports_broken_sets() {
        let (mut m, f) = split_beam();
        let id = m.member_sets.insert(MemberSet { name: "BAD".into(), frames: vec![f[0], f[2]] });
        let issues = crate::check::check(&m, &Default::default());
        let issue = issues.iter().find(|i| i.kind == crate::check::IssueKind::MemberSet).expect("reported");
        assert!(issue.message.contains("BAD") && issue.message.contains("do not share a joint"), "{}", issue.message);
        assert_eq!(issue.objects.len(), 2);
        issue.fix.as_ref().unwrap().apply(&mut m);
        assert!(!m.member_sets.contains(id));
        // Different sections: designed frame by frame.
        let other = m.sections.find("COL").unwrap();
        let id = m.member_sets.insert(MemberSet { name: "MIXED".into(), frames: f.clone() });
        m.frames[f[1]].section = other;
        let issues = crate::check::check(&m, &Default::default());
        assert!(issues.iter().any(|i| i.kind == crate::check::IssueKind::MemberSet && i.message.contains("different sections")));
        m.frames[f[1]].section = m.frames[f[0]].section;
        // A frame in two sets.
        m.member_sets.insert(MemberSet { name: "TWICE".into(), frames: vec![f[1], f[2]] });
        let issues = crate::check::check(&m, &Default::default());
        assert!(issues.iter().any(|i| i.message.contains("is in member sets MIXED and TWICE")), "{issues:?}");
        let _ = id;
    }
}
