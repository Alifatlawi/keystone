//! Member loads on a list of frames (RFEM: one member load assigned to a
//! list of members, shown once in the tables).
//!
//! Each frame keeps its own [`FrameLoad`], so the analysis, divide, join,
//! replicate and the review need nothing new; the copies entered together
//! share a list number ([`FrameLoad::list`]). A table entry ([`FrameLoadEntry`])
//! is one load, or the loads of one list with the same contents (pattern,
//! kind and options). Files written before lists load as single loads.

use super::FrameLoad;
use crate::ids::{FrameId, PatternId};
use crate::model::Model;
use std::collections::{BTreeSet, HashMap};

/// One row of the frame load table: a load, or a load on a list of frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameLoadEntry {
    /// The list number (`None`: a single load).
    pub list: Option<u32>,
    /// Indices into `Model::frame_loads`, in order (the first one shows the values).
    pub members: Vec<usize>,
}

impl FrameLoadEntry {
    pub fn first(&self) -> usize {
        self.members[0]
    }
}

fn same_contents(a: &FrameLoad, b: &FrameLoad) -> bool {
    a.same_contents(b)
}

impl FrameLoad {
    /// True when the two loads are copies of each other (possibly on
    /// different frames): pattern, kind and options equal.
    pub fn same_contents(&self, other: &FrameLoad) -> bool {
        self.pattern == other.pattern
            && self.kind == other.kind
            && self.absolute == other.absolute
            && self.projected == other.projected
            && self.joint_pattern == other.joint_pattern
            && self.generated == other.generated
    }
}

/// "1-4, 7, 9": frame names, numeric runs shortened.
pub fn frame_list_text(model: &Model, frames: &[FrameId]) -> String {
    let mut names: Vec<&str> = frames.iter().filter_map(|&f| model.frames.get(f).map(|x| x.name.as_str())).collect();
    let all_numeric = names.iter().all(|n| n.parse::<u64>().is_ok());
    if !all_numeric {
        return names.join(", ");
    }
    let mut nums: Vec<u64> = names.drain(..).map(|n| n.parse().unwrap()).collect();
    nums.sort_unstable();
    nums.dedup();
    let mut parts = Vec::new();
    let mut i = 0;
    while i < nums.len() {
        let mut j = i;
        while j + 1 < nums.len() && nums[j + 1] == nums[j] + 1 {
            j += 1;
        }
        parts.push(if j > i + 1 { format!("{}-{}", nums[i], nums[j]) } else if j == i + 1 { format!("{}, {}", nums[i], nums[j]) } else { nums[i].to_string() });
        i = j + 1;
    }
    parts.join(", ")
}

impl Model {
    /// A list number not used by any frame load.
    pub fn next_frame_load_list(&self) -> u32 {
        self.frame_loads.iter().filter_map(|l| l.list).max().map_or(1, |m| m + 1)
    }

    /// The frame loads as the tables show them: single loads, and the loads
    /// of each list with the same contents as one entry (in the order of
    /// their first load).
    pub fn frame_load_entries(&self) -> Vec<FrameLoadEntry> {
        let mut out: Vec<FrameLoadEntry> = Vec::new();
        let mut by_list: HashMap<u32, Vec<usize>> = HashMap::new();
        for (k, l) in self.frame_loads.iter().enumerate() {
            let Some(list) = l.list else {
                out.push(FrameLoadEntry { list: None, members: vec![k] });
                continue;
            };
            let candidates = by_list.entry(list).or_default();
            match candidates.iter().find(|&&e| same_contents(&self.frame_loads[out[e].first()], l)) {
                Some(&e) => out[e].members.push(k),
                None => {
                    candidates.push(out.len());
                    out.push(FrameLoadEntry { list: Some(list), members: vec![k] });
                }
            }
        }
        out
    }

    /// The entry that frame load `index` belongs to.
    pub fn frame_load_entry_of(&self, index: usize) -> Option<FrameLoadEntry> {
        let l = self.frame_loads.get(index)?;
        if l.list.is_none() {
            return Some(FrameLoadEntry { list: None, members: vec![index] });
        }
        let members: Vec<usize> = self
            .frame_loads
            .iter()
            .enumerate()
            .filter(|(_, m)| m.list == l.list && same_contents(m, l))
            .map(|(k, _)| k)
            .collect();
        Some(FrameLoadEntry { list: l.list, members })
    }

    /// The frames of an entry, in load order.
    pub fn entry_frames(&self, entry: &FrameLoadEntry) -> Vec<FrameId> {
        entry.members.iter().filter_map(|&k| self.frame_loads.get(k).map(|l| l.frame)).collect()
    }

    /// Frame loads on `frames` as one load per entry of `loads` on the list
    /// of frames (when there are several frames; one frame gets a single
    /// load). Replace and Delete act as in [`Model::assign_frame_loads`].
    pub fn assign_frame_loads_listed(&mut self, frames: &BTreeSet<FrameId>, pattern: PatternId, loads: &[FrameLoad], mode: super::AssignMode) {
        if frames.len() < 2 || mode == super::AssignMode::Delete {
            self.assign_frame_loads(frames, pattern, loads, mode);
            return;
        }
        let mut listed = Vec::with_capacity(loads.len());
        let mut next = self.next_frame_load_list();
        for l in loads {
            listed.push(FrameLoad { list: Some(next), ..l.clone() });
            next += 1;
        }
        // Each load of `loads` goes on every frame with its own list number.
        self.assign_frame_loads(frames, pattern, &listed, mode);
    }

    /// Changes every load of an entry the same way.
    pub fn edit_frame_load_entry(&mut self, entry: &FrameLoadEntry, mut edit: impl FnMut(&mut FrameLoad)) {
        for &k in &entry.members {
            if let Some(l) = self.frame_loads.get_mut(k) {
                edit(l);
            }
        }
    }

    /// Deletes the loads of an entry.
    pub fn delete_frame_load_entry(&mut self, entry: &FrameLoadEntry) {
        let doomed: BTreeSet<usize> = entry.members.iter().copied().collect();
        let mut k = 0;
        self.frame_loads.retain(|_| {
            k += 1;
            !doomed.contains(&(k - 1))
        });
    }

    /// Sets the frames of an entry: frames no longer listed lose their copy,
    /// new frames get one (a copy of the first load; distances of an
    /// absolute load are kept in metres). A single load becomes a list when
    /// it is given more frames.
    pub fn set_frame_load_entry_frames(&mut self, entry: &FrameLoadEntry, frames: &[FrameId]) {
        let Some(&first) = entry.members.first() else { return };
        let Some(template) = self.frame_loads.get(first).cloned() else { return };
        let wanted: BTreeSet<FrameId> = frames.iter().copied().filter(|&f| self.frames.contains(f)).collect();
        if wanted.is_empty() {
            self.delete_frame_load_entry(entry);
            return;
        }
        let list = match template.list {
            Some(l) => Some(l),
            None if wanted.len() > 1 => Some(self.next_frame_load_list()),
            None => None,
        };
        let have: BTreeSet<FrameId> = self.entry_frames(entry).into_iter().collect();
        let drop: BTreeSet<usize> = entry.members.iter().copied().filter(|&k| !wanted.contains(&self.frame_loads[k].frame)).collect();
        for &k in &entry.members {
            if !drop.contains(&k) {
                self.frame_loads[k].list = list;
            }
        }
        for &f in wanted.difference(&have) {
            self.frame_loads.push(FrameLoad { frame: f, list, ..template.clone() });
        }
        if !drop.is_empty() {
            let mut k = 0;
            self.frame_loads.retain(|_| {
                k += 1;
                !drop.contains(&(k - 1))
            });
        }
    }

    /// Turns the loads of a list entry into single loads (one per frame).
    pub fn split_frame_load_entry(&mut self, entry: &FrameLoadEntry) {
        self.edit_frame_load_entry(entry, |l| l.list = None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loads::{AssignMode, FrameLoadKind, LoadDirection, PatternType};

    #[test]
    fn list_entries_edit_and_frames() {
        let mut m = crate::templates::continuous_beam(&[5.0, 5.0, 5.0, 5.0]);
        let p = m.add_pattern("Q", PatternType::Live, 0.0);
        let frames: Vec<FrameId> = m.frames.ids().collect();
        let all: BTreeSet<FrameId> = frames.iter().copied().collect();
        let before = m.frame_loads.len();
        let load = FrameLoad::new(p, frames[0], FrameLoadKind::uniform(LoadDirection::Gravity, 2.0e3));
        m.assign_frame_loads_listed(&all, p, &[load.clone()], AssignMode::Add);
        assert_eq!(m.frame_loads.len(), before + frames.len());
        let entries = m.frame_load_entries();
        let listed: Vec<&FrameLoadEntry> = entries.iter().filter(|e| e.list.is_some()).collect();
        assert_eq!(listed.len(), 1);
        let e = listed[0].clone();
        assert_eq!(m.entry_frames(&e), frames);
        assert_eq!(frame_list_text(&m, &frames), "1-4");
        // Editing the entry edits every copy.
        m.edit_frame_load_entry(&e, |l| l.kind = FrameLoadKind::uniform(LoadDirection::Gravity, 3.0e3));
        assert!(e.members.iter().all(|&k| m.frame_loads[k].kind == FrameLoadKind::uniform(LoadDirection::Gravity, 3.0e3)));
        // Fewer frames: copies removed; the entry follows.
        m.set_frame_load_entry_frames(&e, &frames[1..3]);
        let e2 = m.frame_load_entries().into_iter().find(|x| x.list.is_some()).unwrap();
        assert_eq!(m.entry_frames(&e2), frames[1..3].to_vec());
        // Dividing a frame: its pieces keep the list number, the entry grows.
        crate::edit::divide_frame(&mut m, frames[1], 2);
        let e3 = m.frame_load_entries().into_iter().find(|x| x.list.is_some()).unwrap();
        assert_eq!(e3.members.len(), 3);
        // Split into single loads, then delete one entry.
        m.split_frame_load_entry(&e3);
        assert!(m.frame_load_entries().iter().all(|x| x.list.is_none()));
        let one = m.frame_load_entries().pop().unwrap();
        let n = m.frame_loads.len();
        m.delete_frame_load_entry(&one);
        assert_eq!(m.frame_loads.len(), n - 1);
        // A single load given two frames becomes a list.
        let single = m.frame_load_entries().pop().unwrap();
        m.set_frame_load_entry_frames(&single, &[frames[0], frames[3]]);
        assert!(m.frame_load_entries().iter().any(|x| x.list.is_some() && x.members.len() == 2));
    }
}
