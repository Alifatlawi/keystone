//! Moving objects.

use super::*;

/// Moves every joint that is selected or used by a selected frame/area by `delta`
/// and then merges joints that now coincide. Frames attached to a moved joint but
/// not selected stretch with it. Returns the number of joints merged.
pub fn move_objects(model: &mut Model, sel: &Selection, delta: V3) -> usize {
    for j in sel.all_joints(model) {
        if let Some(j) = model.joints.get_mut(j) {
            j.position = add(j.position, delta);
        }
    }
    let tol = model.merge_tolerance();
    merge_joints(model, tol)
}
