//! Typed identifiers and the ordered arena that owns model entities.

use serde::{Deserialize, Serialize};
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
    TimeFunctionId,
);

/// Entities with a user-visible, unique name.
pub trait Named {
    fn name(&self) -> &str;
}

/// Stable-ID storage. IDs are never reused, so references stay valid across
/// deletions and serialization round-trips.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Arena<I: EntityId, T> {
    next: u32,
    items: BTreeMap<I, T>,
}

impl<I: EntityId, T> Default for Arena<I, T> {
    fn default() -> Self {
        Self { next: 1, items: BTreeMap::new() }
    }
}

impl<I: EntityId, T> Arena<I, T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, item: T) -> I {
        let id = I::from_raw(self.next);
        self.next += 1;
        self.items.insert(id, item);
        id
    }

    pub fn get(&self, id: I) -> Option<&T> {
        self.items.get(&id)
    }

    pub fn get_mut(&mut self, id: I) -> Option<&mut T> {
        self.items.get_mut(&id)
    }

    pub fn remove(&mut self, id: I) -> Option<T> {
        self.items.remove(&id)
    }

    pub fn contains(&self, id: I) -> bool {
        self.items.contains_key(&id)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (I, &T)> + '_ {
        self.items.iter().map(|(k, v)| (*k, v))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (I, &mut T)> + '_ {
        self.items.iter_mut().map(|(k, v)| (*k, v))
    }

    pub fn ids(&self) -> impl Iterator<Item = I> + '_ {
        self.items.keys().copied()
    }

    pub fn values(&self) -> impl Iterator<Item = &T> + '_ {
        self.items.values()
    }

    pub fn retain(&mut self, mut keep: impl FnMut(I, &T) -> bool) {
        self.items.retain(|k, v| keep(*k, v));
    }

    pub fn first_id(&self) -> Option<I> {
        self.items.keys().next().copied()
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
        self.items.get(&id).unwrap_or_else(|| panic!("no entity with id {id:?}"))
    }
}

impl<I: EntityId, T> std::ops::IndexMut<I> for Arena<I, T> {
    fn index_mut(&mut self, id: I) -> &mut T {
        self.items.get_mut(&id).unwrap_or_else(|| panic!("no entity with id {id:?}"))
    }
}
