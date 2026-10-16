//! The selection, as object ids (every front end selects).

use keystone_core::{AreaId, FrameId, JointId, Model};
use std::collections::BTreeSet;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Selection {
    pub joints: BTreeSet<JointId>,
    pub frames: BTreeSet<FrameId>,
    pub areas: BTreeSet<AreaId>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.joints.is_empty() && self.frames.is_empty() && self.areas.is_empty()
    }

    pub fn clear(&mut self) {
        self.joints.clear();
        self.frames.clear();
        self.areas.clear();
    }

    /// Drops ids that no longer exist in the model.
    pub fn prune(&mut self, model: &Model) {
        self.joints.retain(|&j| model.joints.contains(j));
        self.frames.retain(|&f| model.frames.contains(f));
        self.areas.retain(|&a| model.areas.contains(a));
    }

    /// The selection as the core editing operations take it.
    pub fn to_edit(&self) -> keystone_core::edit::Selection {
        keystone_core::edit::Selection { joints: self.joints.clone(), frames: self.frames.clone(), areas: self.areas.clone() }
    }
}
