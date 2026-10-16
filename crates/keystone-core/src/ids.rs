//! Typed identifiers and the ordered arena that owns model entities.

use crate::pvec::{vector_eq, vector_retain};
use imbl::Vector;
use serde::ser::SerializeStruct;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::fmt;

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
    TimeFunctionId, SectionListId, MemberSetId, LoadAreaId, GroupId, SelectionRuleId,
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
#[derive(Clone)]
pub struct Arena<I: EntityId, T> {
    next: u32,
    items: Vector<(I, T)>,
}

impl<I: EntityId, T> Default for Arena<I, T> {
    fn default() -> Self {
        Self { next: 1, items: Vector::new() }
    }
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

/// Changing operations (persistent storage copies touched leaves, so items must be `Clone`).
impl<I: EntityId, T: Clone> Arena<I, T> {
    pub fn insert(&mut self, item: T) -> I {
        // A file whose `next` lags behind its ids must not reuse one.
        let after_last = self.items.back().map_or(0, |(id, _)| id.raw() + 1);
        let raw = self.next.max(after_last);
        let id = I::from_raw(raw);
        self.next = raw + 1;
        self.items.push_back((id, item));
        id
    }

    pub fn get_mut(&mut self, id: I) -> Option<&mut T> {
        let k = self.position(id)?;
        self.items.get_mut(k).map(|(_, v)| v)
    }

    pub fn remove(&mut self, id: I) -> Option<T> {
        let k = self.position(id)?;
        Some(self.items.remove(k).1)
    }

    pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = (I, &mut T)> + ExactSizeIterator + '_ {
        self.items.iter_mut().map(|(k, v)| (*k, v))
    }

    pub fn retain(&mut self, mut keep: impl FnMut(I, &T) -> bool) {
        vector_retain(&mut self.items, |(k, v)| keep(*k, v));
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
        Ok(Self { next, items: items.into_iter().collect() })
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

    /// Next free purely numeric name ("1", "2", ...), as used for joints and frames.
    pub fn next_numeric_name(&self) -> String {
        let max = self.values().filter_map(|v| v.name().parse::<u64>().ok()).max().unwrap_or(0);
        (max + 1).to_string()
    }
}

impl<I: EntityId, T> std::ops::Index<I> for Arena<I, T> {
    type Output = T;
    fn index(&self, id: I) -> &T {
        self.get(id).unwrap_or_else(|| panic!("no entity with id {id:?}"))
    }
}

impl<I: EntityId, T: Clone> std::ops::IndexMut<I> for Arena<I, T> {
    fn index_mut(&mut self, id: I) -> &mut T {
        self.get_mut(id).unwrap_or_else(|| panic!("no entity with id {id:?}"))
    }
}
