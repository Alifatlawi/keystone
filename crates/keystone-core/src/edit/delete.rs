//! Deleting objects.

use super::*;

/// Deletes the selected frames, areas and joints (and anything attached to joints).
pub fn delete_objects(model: &mut Model, sel: &Selection) {
    model.delete_frames(&sel.frames);
    model.delete_areas(&sel.areas);
    model.delete_joints(&sel.joints);
}
