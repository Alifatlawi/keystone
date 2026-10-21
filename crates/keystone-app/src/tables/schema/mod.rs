//! The input tables' schema (columns, rows, cell conversion) lives in
//! `keystone_io::tables::input`, so the CLI, the session's table import and
//! export use the same tables as the editor. This module re-exports it and
//! adds what needs the desktop's selection.

pub use keystone_io::tables::input::*;

use crate::state::Selection;
use std::collections::BTreeSet;

/// Selecting the object a row is about, in the desktop's selection.
pub trait ObjRefSelection {
    fn is_selected(&self, sel: &Selection) -> bool;
    fn set_selected(&self, sel: &mut Selection, on: bool);
}

impl ObjRefSelection for ObjRef {
    fn is_selected(&self, sel: &Selection) -> bool {
        match *self {
            Self::Joint(j) => sel.joints.contains(&j),
            Self::Frame(f) => sel.frames.contains(&f),
            Self::Area(a) => sel.areas.contains(&a),
            Self::Opening(o) => sel.openings.contains(&o),
        }
    }

    fn set_selected(&self, sel: &mut Selection, on: bool) {
        fn set<T: Ord>(s: &mut BTreeSet<T>, v: T, on: bool) {
            if on {
                s.insert(v);
            } else {
                s.remove(&v);
            }
        }
        match *self {
            Self::Joint(j) => set(&mut sel.joints, j, on),
            Self::Frame(f) => set(&mut sel.frames, f, on),
            Self::Area(a) => set(&mut sel.areas, a, on),
            Self::Opening(o) => set(&mut sel.openings, o, on),
        }
    }
}
