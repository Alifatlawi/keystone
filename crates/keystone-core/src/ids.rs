//! Typed identifiers and the ordered arena that owns model entities.

use crate::pvec::{vector_eq, vector_retain};
use imbl::Vector;
use serde::ser::SerializeStruct;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::OnceLock;

/// An identifier that can key an [`Arena`].
pub trait EntityId: Copy + Ord + fmt::Debug {
    fn from_raw(raw: u32) -> Self;
    fn raw(self) -> u32;
}

macro_rules! define_ids {
    ($($name:ident),* $(,)?) => {$(
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub u32);

        impl EntityId for $name {
            fn from_raw(raw: u32) -> Self {
                Self(raw)
            }
            fn raw(self) -> u32 {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    )*};
}

define_ids!(
    JointId, FrameId, MaterialId, SectionId, PatternId, CaseId, ComboId, SpectrumId, ShellSectionId, AreaId, DiaphragmId,
    TimeFunctionId, SectionListId, MemberSetId, LoadAreaId, GroupId, SelectionRuleId, StoreyId, SectionCutId,
    OpeningId,
    ConstraintId,
    ResultLineId,
    SupportTypeId,
    ReleaseTypeId,
    FrameModifierSetId,
    AreaModifierSetId,
    JointPatternId,
);

/// Entities with a user-visible, unique name.
pub trait Named {
    fn name(&self) -> &str;
}

/// Stable-ID storage. IDs are never reused, so references stay valid across
/// deletions and serialization round-trips.
///
/// Entries live in a persistent vector sorted by id, so cloning an arena is
/// O(1) and an edit copies only the touched leaf: undo snapshots of a large
/// model share nearly all their memory. Ids are handed out in increasing order,
/// which keeps inserts at the end and makes lookups of a gap-free id range a
/// single probe. Serialises as `{"next": n, "items": {id: item, ...}}`.
///
/// The arena also follows the largest purely numeric name, so
/// [`Arena::next_numeric_name`] does not scan every name (see `NumericNames`);
/// that is not serialised and is rebuilt on demand after loading.
#[derive(Clone)]
pub struct Arena<I: EntityId, T> {
    next: u32,
    items: Vector<(I, T)>,
    numeric: NumericNames<I>,
}

impl<I: EntityId, T> Default for Arena<I, T> {
    fn default() -> Self {
        Self { next: 1, items: Vector::new(), numeric: NumericNames::default() }
    }
}

/// The value of a purely numeric name ("12"; also "+12" and "012", as
/// `u64::from_str` reads them).
fn numeric_value(name: &str) -> Option<u64> {
    name.parse::<u64>().ok()
}

/// The largest value of the purely numeric names of an arena and how many
/// items carry it: what [`Arena::next_numeric_name`] needs, kept up to date
/// by the arena's changing operations instead of scanning every name.
///
/// * `max` is empty until first asked for, and emptied again by changes that
///   cannot be followed cheaply (`iter_mut`, `retain`, removing or renaming
///   the last item that carries the largest value); one scan rebuilds it the
///   next time it is needed. `(0, 0)` means no numeric name.
/// * An item handed out by `get_mut` may be renamed through the reference, so
///   the arena remembers it with the value its name had (`touched`) and
///   accounts for its new name at the next operation. `touched` is only set
///   while `max` is known.
#[derive(Clone)]
struct NumericNames<I> {
    max: OnceLock<(u64, usize)>,
    touched: Option<(I, Option<u64>)>,
}

impl<I> Default for NumericNames<I> {
    fn default() -> Self {
        Self { max: OnceLock::new(), touched: None }
    }
}

/// `(max, count)` after an item whose name has the value `added` comes in and
/// one with `removed` goes out; `None` when the largest value must be found
/// again by a scan.
fn numeric_update(state: (u64, usize), added: Option<u64>, removed: Option<u64>) -> Option<(u64, usize)> {
    let (mut max, mut count) = state;
    if let Some(v) = added {
        if v > max || count == 0 {
            (max, count) = (v, 1);
        } else if v == max {
            count += 1;
        }
    }
    if removed.is_some() && removed == Some(max) {
        count = count.saturating_sub(1);
        if count == 0 {
            return None;
        }
    }
    Some((max, count))
}

impl<I: EntityId, T> Arena<I, T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Index of `id` in the sorted storage.
    fn position(&self, id: I) -> Option<usize> {
        let n = self.items.len();
        let (first, last) = (self.items.front()?.0.raw(), self.items.back()?.0.raw());
        let r = id.raw();
        if r < first || r > last {
            return None;
        }
        // Ids are distinct and increasing, so the index of `r` is at most
        // `r - first` and at least `n - 1 - (last - r)`: a window as wide as the
        // number of ids missing from `first..=last`.
        let mut hi = ((r - first) as usize).min(n - 1);
        let mut lo = (n - 1).saturating_sub((last - r) as usize);
        while lo <= hi {
            let mid = lo + (hi - lo) / 2;
            match self.items[mid].0.cmp(&id) {
                std::cmp::Ordering::Equal => return Some(mid),
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid.checked_sub(1)?,
            }
        }
        None
    }

    pub fn get(&self, id: I) -> Option<&T> {
        self.position(id).map(|k| &self.items[k].1)
    }

    pub fn contains(&self, id: I) -> bool {
        self.position(id).is_some()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (I, &T)> + ExactSizeIterator + '_ {
        self.items.iter().map(|(k, v)| (*k, v))
    }

    pub fn ids(&self) -> impl DoubleEndedIterator<Item = I> + ExactSizeIterator + '_ {
        self.items.iter().map(|(k, _)| *k)
    }

    pub fn values(&self) -> impl DoubleEndedIterator<Item = &T> + ExactSizeIterator + '_ {
        self.items.iter().map(|(_, v)| v)
    }

    pub fn first_id(&self) -> Option<I> {
        self.items.front().map(|(k, _)| *k)
    }

    /// True when both share the same storage (a cheap "certainly equal" test).
    pub fn ptr_eq(&self, other: &Self) -> bool {
        self.next == other.next && self.items.ptr_eq(&other.items)
    }
}

/// Changing operations (persistent storage copies touched leaves, so items
/// must be `Clone`; names are followed for [`Arena::next_numeric_name`]).
impl<I: EntityId, T: Clone + Named> Arena<I, T> {
    pub fn insert(&mut self, item: T) -> I {
        self.settle_numeric();
        if let Some(state) = self.numeric.max.get_mut() {
            // Adding never loses the largest value.
            *state = numeric_update(*state, numeric_value(item.name()), None).unwrap_or(*state);
        }
        // A file whose `next` lags behind its ids must not reuse one.
        let after_last = self.items.back().map_or(0, |(id, _)| id.raw() + 1);
        let raw = self.next.max(after_last);
        let id = I::from_raw(raw);
        self.next = raw + 1;
        self.items.push_back((id, item));
        id
    }

    pub fn get_mut(&mut self, id: I) -> Option<&mut T> {
        self.settle_numeric();
        let k = self.position(id)?;
        if self.numeric.max.get().is_some() {
            self.numeric.touched = Some((id, numeric_value(self.items[k].1.name())));
        }
        self.items.get_mut(k).map(|(_, v)| v)
    }

    pub fn remove(&mut self, id: I) -> Option<T> {
        self.settle_numeric();
        let k = self.position(id)?;
        let (_, item) = self.items.remove(k);
        if let Some(state) = self.numeric.max.get_mut() {
            match numeric_update(*state, None, numeric_value(item.name())) {
                Some(s) => *state = s,
                None => self.numeric.max = OnceLock::new(),
            }
        }
        Some(item)
    }

    pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = (I, &mut T)> + ExactSizeIterator + '_ {
        // Any name may change: the largest is found again when next needed.
        self.numeric = NumericNames::default();
        self.items.iter_mut().map(|(k, v)| (*k, v))
    }

    pub fn retain(&mut self, mut keep: impl FnMut(I, &T) -> bool) {
        self.numeric = NumericNames::default();
        vector_retain(&mut self.items, |(k, v)| keep(*k, v));
    }

    /// Accounts for the name of the item last handed out by `get_mut`.
    fn settle_numeric(&mut self) {
        let Some((id, before)) = self.numeric.touched.take() else { return };
        let now = self.get(id).and_then(|v| numeric_value(v.name()));
        if let Some(state) = self.numeric.max.get_mut() {
            match numeric_update(*state, now, before) {
                Some(s) => *state = s,
                None => self.numeric.max = OnceLock::new(),
            }
        }
    }
}

impl<I: EntityId, T: PartialEq> PartialEq for Arena<I, T> {
    fn eq(&self, other: &Self) -> bool {
        self.next == other.next && vector_eq(&self.items, &other.items)
    }
}

impl<I: EntityId, T: fmt::Debug> fmt::Debug for Arena<I, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        struct Items<'a, I: EntityId, T>(&'a Arena<I, T>);
        impl<I: EntityId, T: fmt::Debug> fmt::Debug for Items<'_, I, T> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_map().entries(self.0.iter()).finish()
            }
        }
        f.debug_struct("Arena").field("next", &self.next).field("items", &Items(self)).finish()
    }
}

impl<I: EntityId + Serialize, T: Serialize> Serialize for Arena<I, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        struct Items<'a, I: EntityId, T>(&'a Vector<(I, T)>);
        impl<I: EntityId + Serialize, T: Serialize> Serialize for Items<'_, I, T> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_map(self.0.iter().map(|(k, v)| (k, v)))
            }
        }
        let mut s = serializer.serialize_struct("Arena", 2)?;
        s.serialize_field("next", &self.next)?;
        s.serialize_field("items", &Items(&self.items))?;
        s.end()
    }
}

impl<'de, I: EntityId + Deserialize<'de>, T: Clone + Deserialize<'de>> Deserialize<'de> for Arena<I, T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename = "Arena")]
        struct Repr<I: EntityId, T> {
            next: u32,
            items: BTreeMap<I, T>,
        }
        let Repr { next, items } = Repr::<I, T>::deserialize(deserializer)?;
        Ok(Self { next, items: items.into_iter().collect(), numeric: NumericNames::default() })
    }
}

impl<I: EntityId, T: Named> Arena<I, T> {
    pub fn find(&self, name: &str) -> Option<I> {
        self.iter().find(|(_, v)| v.name() == name).map(|(k, _)| k)
    }

    pub fn name_of(&self, id: I) -> &str {
        self.get(id).map(|v| v.name()).unwrap_or("?")
    }

    /// Returns `base` if unused, otherwise `base`, `base2`, `base3`, ...
    pub fn unique_name(&self, base: &str) -> String {
        if self.find(base).is_none() {
            return base.to_string();
        }
        (2..).map(|n| format!("{base}{n}")).find(|c| self.find(c).is_none()).unwrap()
    }

    /// Next free purely numeric name ("1", "2", ...), as used for joints and
    /// frames: one more than the largest purely numeric name. Constant time
    /// while the arena can follow its names (see `NumericNames`), otherwise
    /// one scan.
    pub fn next_numeric_name(&self) -> String {
        let (max, _) = self.numeric_max();
        (max + 1).to_string()
    }

    /// Largest value of the purely numeric names (0 when there is none) and
    /// how many items carry it.
    fn numeric_max(&self) -> (u64, usize) {
        match self.numeric.touched {
            None => *self.numeric.max.get_or_init(|| self.scan_numeric()),
            // The item may have been renamed since `get_mut`: account for it
            // without storing (the next changing operation stores it).
            Some((id, before)) => {
                let now = self.get(id).and_then(|v| numeric_value(v.name()));
                self.numeric
                    .max
                    .get()
                    .and_then(|&state| numeric_update(state, now, before))
                    .unwrap_or_else(|| self.scan_numeric())
            }
        }
    }

    fn scan_numeric(&self) -> (u64, usize) {
        let mut state = (0, 0);
        for v in self.values().filter_map(|v| numeric_value(v.name())) {
            if v > state.0 || state.1 == 0 {
                state = (v, 1);
            } else if v == state.0 {
                state.1 += 1;
            }
        }
        state
    }
}

impl<I: EntityId, T> std::ops::Index<I> for Arena<I, T> {
    type Output = T;
    fn index(&self, id: I) -> &T {
        self.get(id).unwrap_or_else(|| panic!("no entity with id {id:?}"))
    }
}

impl<I: EntityId, T: Clone + Named> std::ops::IndexMut<I> for Arena<I, T> {
    fn index_mut(&mut self, id: I) -> &mut T {
        self.get_mut(id).unwrap_or_else(|| panic!("no entity with id {id:?}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct Item {
        name: String,
    }

    impl Named for Item {
        fn name(&self) -> &str {
            &self.name
        }
    }

    fn item(name: impl Into<String>) -> Item {
        Item { name: name.into() }
    }

    /// The algorithm before the arena followed its names: scan every name.
    fn reference(a: &Arena<JointId, Item>) -> String {
        let max = a.values().filter_map(|v| v.name().parse::<u64>().ok()).max().unwrap_or(0);
        (max + 1).to_string()
    }

    /// Small deterministic generator (xorshift64*).
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    /// A name of any kind: the next numeric one, a small or large number,
    /// numbers with a sign or leading zeros, or text.
    fn random_name(rng: &mut Rng, a: &Arena<JointId, Item>) -> String {
        match rng.below(10) {
            0..=3 => a.next_numeric_name(),
            4 => rng.below(40).to_string(),
            5 => format!("0{}", rng.below(60)),
            6 => format!("+{}", rng.below(60)),
            7 => format!("B{}", rng.below(60)),
            8 => (1_000 + rng.below(5)).to_string(),
            _ => "-3".into(),
        }
    }

    fn random_id(rng: &mut Rng, a: &Arena<JointId, Item>) -> Option<JointId> {
        // Sometimes an id that was removed or never existed.
        if a.is_empty() || rng.below(12) == 0 {
            return Some(JointId(rng.below(200) as u32));
        }
        a.ids().nth(rng.below(a.len()))
    }

    #[test]
    fn numeric_names_match_a_full_scan_on_random_edits() {
        for seed in 1..=300u64 {
            let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let mut a: Arena<JointId, Item> = Arena::new();
            let mut snapshots: Vec<Arena<JointId, Item>> = Vec::new();
            for step in 0..400 {
                match rng.below(16) {
                    0..=4 => {
                        let n = random_name(&mut rng, &a);
                        a.insert(item(n));
                    }
                    5..=6 => {
                        // Rename through get_mut (or IndexMut), sometimes twice in a row.
                        if let Some(id) = random_id(&mut rng, &a) {
                            let n = random_name(&mut rng, &a);
                            if let Some(v) = a.get_mut(id) {
                                v.name = n;
                            }
                            if rng.below(3) == 0 && a.contains(id) {
                                let n = random_name(&mut rng, &a);
                                a[id].name = n;
                            }
                        }
                    }
                    7 => {
                        // get_mut without a change.
                        if let Some(id) = random_id(&mut rng, &a) {
                            let _ = a.get_mut(id);
                        }
                    }
                    8..=10 => {
                        if let Some(id) = random_id(&mut rng, &a) {
                            a.remove(id);
                        }
                    }
                    11 => {
                        // Remove an item with the largest numeric name.
                        let top = a.iter().filter_map(|(id, v)| Some((v.name.parse::<u64>().ok()?, id))).max();
                        if let Some((_, id)) = top {
                            a.remove(id);
                        }
                    }
                    12 => {
                        let k = rng.below(4);
                        let names: Vec<String> = (0..a.len()).map(|_| random_name(&mut rng, &a)).collect();
                        for ((_, v), n) in a.iter_mut().zip(names) {
                            if n.len() % 4 == k {
                                v.name = n;
                            }
                        }
                    }
                    13 => {
                        let k = rng.below(3) as u32;
                        a.retain(|id, _| id.0 % 3 != k);
                    }
                    14 => {
                        // Undo-style: keep a snapshot, sometimes continue on one.
                        snapshots.push(a.clone());
                        if snapshots.len() > 3 && rng.below(2) == 0 {
                            a = snapshots.remove(rng.below(snapshots.len()));
                        }
                    }
                    _ => {
                        // Save and load: the same bytes, the same next name.
                        let text = serde_json::to_string(&a).unwrap();
                        let b: Arena<JointId, Item> = serde_json::from_str(&text).unwrap();
                        assert_eq!(serde_json::to_string(&b).unwrap(), text);
                        assert_eq!(b.next_numeric_name(), reference(&a), "seed {seed} step {step} after loading");
                        if rng.below(2) == 0 {
                            a = b;
                        }
                    }
                }
                assert_eq!(a.next_numeric_name(), reference(&a), "seed {seed} step {step}");
                for s in &snapshots {
                    assert_eq!(s.next_numeric_name(), reference(s), "seed {seed} step {step} snapshot");
                }
            }
        }
    }

    #[test]
    fn numeric_names_follow_renames_and_deletions() {
        let mut a: Arena<JointId, Item> = Arena::new();
        assert_eq!(a.next_numeric_name(), "1");
        let ids: Vec<JointId> = (0..5)
            .map(|_| {
                let n = a.next_numeric_name();
                a.insert(item(n))
            })
            .collect();
        assert_eq!(a.next_numeric_name(), "6");
        // A user name above the numbering moves it on; renaming it back returns.
        a[ids[1]].name = "100".into();
        assert_eq!(a.next_numeric_name(), "101");
        a[ids[1]].name = "B2".into();
        assert_eq!(a.next_numeric_name(), "6");
        // Deleting the last one frees its number; deleting a middle one does not.
        a.remove(ids[4]);
        assert_eq!(a.next_numeric_name(), "5");
        a.remove(ids[2]);
        assert_eq!(a.next_numeric_name(), "5");
        // Two items with the same largest value: removing one keeps it.
        a.insert(item("004"));
        a.remove(ids[3]);
        assert_eq!(a.next_numeric_name(), "5");
        a.retain(|_, v| v.name != "004");
        assert_eq!(a.next_numeric_name(), "2");
        a.retain(|_, _| false);
        assert_eq!(a.next_numeric_name(), "1");
    }

    #[test]
    fn serialisation_has_no_name_state() {
        let mut a: Arena<JointId, Item> = Arena::new();
        for _ in 0..3 {
            let n = a.next_numeric_name();
            a.insert(item(n));
        }
        let text = serde_json::to_string(&a).unwrap();
        assert_eq!(text, r#"{"next":4,"items":{"1":{"name":"1"},"2":{"name":"2"},"3":{"name":"3"}}}"#);
        let loaded: Arena<JointId, Item> = serde_json::from_str(&text).unwrap();
        assert_eq!(loaded, a);
        assert_eq!(loaded.next_numeric_name(), "4");
    }
}
