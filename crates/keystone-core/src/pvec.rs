//! A persistent vector with a `Vec`-like API.
//!
//! [`PVec`] wraps an RRB tree ([`imbl::Vector`]): cloning is O(1) and a change
//! copies only the touched leaf and the path to it, so undo snapshots of large
//! models share almost all of their memory. It serialises exactly like `Vec`.

use imbl::Vector;
use imbl::shared_ptr::DefaultSharedPtr as Ptr;
use imbl::vector;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// Element-wise equality that skips leaves the two vectors share, so comparing
/// a vector with an edited copy of itself costs O(leaves + changed leaves).
pub(crate) fn vector_eq<A: PartialEq>(a: &Vector<A>, b: &Vector<A>) -> bool {
    if a.len() != b.len() {
        return false;
    }
    if a.ptr_eq(b) {
        return true;
    }
    let (mut la, mut lb) = (a.leaves(), b.leaves());
    let mut offset = 0;
    loop {
        match (la.next(), lb.next()) {
            (Some(x), Some(y)) if x.len() == y.len() => {
                if !std::ptr::eq(x, y) && x != y {
                    return false;
                }
                offset += x.len();
            }
            (None, None) => return true,
            // Leaf boundaries differ (after an insertion or removal): compare the
            // rest element by element.
            _ => return a.iter().skip(offset).eq(b.iter().skip(offset)),
        }
    }
}

/// Removes the elements for which `keep` returns false. Leaves before the first
/// removed element stay shared, and nothing is copied when nothing is removed.
pub(crate) fn vector_retain<A: Clone>(v: &mut Vector<A>, mut keep: impl FnMut(&A) -> bool) {
    let Some(first) = v.iter().position(|x| !keep(x)) else {
        return;
    };
    let rest = v.split_off(first);
    v.extend(rest.into_iter().skip(1).filter(|x| keep(x)));
}

/// A persistent, structurally shared vector (see the module documentation).
#[derive(Clone)]
pub struct PVec<T: Clone>(Vector<T>);

impl<T: Clone> PVec<T> {
    pub fn new() -> Self {
        Self(Vector::new())
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn push(&mut self, value: T) {
        self.0.push_back(value);
    }

    pub fn pop(&mut self) -> Option<T> {
        self.0.pop_back()
    }

    pub fn insert(&mut self, index: usize, value: T) {
        self.0.insert(index, value);
    }

    pub fn remove(&mut self, index: usize) -> T {
        self.0.remove(index)
    }

    pub fn get(&self, index: usize) -> Option<&T> {
        self.0.get(index)
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        self.0.get_mut(index)
    }

    pub fn first(&self) -> Option<&T> {
        self.0.front()
    }

    pub fn last(&self) -> Option<&T> {
        self.0.back()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn truncate(&mut self, len: usize) {
        self.0.truncate(len);
    }

    pub fn swap(&mut self, a: usize, b: usize) {
        self.0.swap(a, b);
    }

    pub fn iter(&self) -> vector::Iter<'_, T, Ptr> {
        self.0.iter()
    }

    pub fn iter_mut(&mut self) -> vector::IterMut<'_, T, Ptr> {
        self.0.iter_mut()
    }

    /// Keeps the elements for which `keep` returns true (like `Vec::retain`).
    pub fn retain(&mut self, keep: impl FnMut(&T) -> bool) {
        vector_retain(&mut self.0, keep);
    }

    pub fn contains(&self, value: &T) -> bool
    where
        T: PartialEq,
    {
        self.0.iter().any(|x| x == value)
    }

    pub fn to_vec(&self) -> Vec<T> {
        self.0.iter().cloned().collect()
    }

    /// True when both share the same storage (a cheap "certainly equal" test).
    pub fn ptr_eq(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
    }
}

impl<T: Clone> Default for PVec<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone + fmt::Debug> fmt::Debug for PVec<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.0.iter()).finish()
    }
}

impl<T: Clone + PartialEq> PartialEq for PVec<T> {
    fn eq(&self, other: &Self) -> bool {
        vector_eq(&self.0, &other.0)
    }
}

impl<T: Clone + PartialEq> PartialEq<Vec<T>> for PVec<T> {
    fn eq(&self, other: &Vec<T>) -> bool {
        self.len() == other.len() && self.0.iter().eq(other.iter())
    }
}

impl<T: Clone> std::ops::Index<usize> for PVec<T> {
    type Output = T;
    fn index(&self, index: usize) -> &T {
        &self.0[index]
    }
}

impl<T: Clone> std::ops::IndexMut<usize> for PVec<T> {
    fn index_mut(&mut self, index: usize) -> &mut T {
        &mut self.0[index]
    }
}

impl<T: Clone> Extend<T> for PVec<T> {
    fn extend<It: IntoIterator<Item = T>>(&mut self, iter: It) {
        self.0.extend(iter);
    }
}

impl<'a, T: Clone + 'a> Extend<&'a T> for PVec<T> {
    fn extend<It: IntoIterator<Item = &'a T>>(&mut self, iter: It) {
        self.0.extend(iter.into_iter().cloned());
    }
}

impl<T: Clone> FromIterator<T> for PVec<T> {
    fn from_iter<It: IntoIterator<Item = T>>(iter: It) -> Self {
        Self(iter.into_iter().collect())
    }
}

impl<T: Clone> From<Vec<T>> for PVec<T> {
    fn from(v: Vec<T>) -> Self {
        Self(Vector::from(v))
    }
}

impl<T: Clone> From<PVec<T>> for Vec<T> {
    fn from(v: PVec<T>) -> Self {
        v.0.into_iter().collect()
    }
}

impl<T: Clone> IntoIterator for PVec<T> {
    type Item = T;
    type IntoIter = vector::ConsumingIter<T, Ptr>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a, T: Clone> IntoIterator for &'a PVec<T> {
    type Item = &'a T;
    type IntoIter = vector::Iter<'a, T, Ptr>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a, T: Clone> IntoIterator for &'a mut PVec<T> {
    type Item = &'a mut T;
    type IntoIter = vector::IterMut<'a, T, Ptr>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl<T: Clone + Serialize> Serialize for PVec<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter())
    }
}

impl<'de, T: Clone + Deserialize<'de>> Deserialize<'de> for PVec<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::<T>::deserialize(deserializer).map(Self::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn behaves_like_vec() {
        let mut v: PVec<u32> = (0..1000).collect();
        let snapshot = v.clone();
        v[500] = 7;
        v.push(1000);
        v.retain(|x| x % 3 != 0);
        let mut expected: Vec<u32> = (0..1000).collect();
        expected[500] = 7;
        expected.push(1000);
        expected.retain(|x| x % 3 != 0);
        assert_eq!(v, expected);
        assert_eq!(snapshot, (0..1000).collect::<Vec<_>>());
        assert_eq!(v.iter().count(), expected.len());
        for x in &mut v {
            *x += 1;
        }
        assert_eq!(v[0], expected[0] + 1);
    }

    #[test]
    fn equality_ignores_storage_layout() {
        let a: PVec<u32> = (0..5000).collect();
        let mut b = a.clone();
        assert!(a.ptr_eq(&b));
        b[4000] += 1;
        assert!(!a.ptr_eq(&b) && a != b);
        b[4000] -= 1;
        assert_eq!(a, b);
        let mut c = a.clone();
        c.remove(10);
        c.insert(10, 10);
        assert_eq!(a, c);
        c.insert(10, 10);
        assert_ne!(a, c);
    }

    #[test]
    fn retain_without_removal_keeps_sharing() {
        let a: PVec<u32> = (0..5000).collect();
        let mut b = a.clone();
        b.retain(|_| true);
        assert!(a.ptr_eq(&b));
    }

    #[test]
    fn serialises_like_vec() {
        let v: PVec<u32> = vec![1, 2, 3].into();
        assert_eq!(serde_json::to_string(&v).unwrap(), "[1,2,3]");
        let back: PVec<u32> = serde_json::from_str("[1,2,3]").unwrap();
        assert_eq!(back, v);
    }
}
