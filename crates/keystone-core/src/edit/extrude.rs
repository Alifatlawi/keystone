//! Extruding joints to frames and frames to areas.

use super::*;

/// Sweeps each joint by `delta` `count` times, creating a chain of frames per joint.
pub fn extrude_joints_to_frames(model: &mut Model, joints: &BTreeSet<JointId>, delta: V3, count: usize, section: SectionId) -> Vec<FrameId> {
    let tol = model.merge_tolerance();
    let mut out = Vec::new();
    if norm(delta) <= tol {
        return out;
    }
    for &j in joints {
        let Some(start) = model.joints.get(j).map(|j| j.position) else { continue };
        let mut prev = j;
        for k in 1..=count {
            let next = model.joint_at_or_add(add(start, scale(delta, k as f64)), tol);
            if model.frame_between(prev, next).is_none() {
                out.push(model.add_frame(prev, next, section));
            }
            prev = next;
        }
    }
    out
}

/// Sweeps each frame by `delta` `count` times, creating quads with corners
/// `i, j, j', i'`. The normal (local 3) is therefore (frame direction) × (sweep
/// direction), i.e. the corners run counter-clockwise seen from that side. Frames
/// parallel to the sweep are skipped.
pub fn extrude_frames_to_areas(model: &mut Model, frames: &BTreeSet<FrameId>, delta: V3, count: usize, shell_section: ShellSectionId) -> Vec<AreaId> {
    let tol = model.merge_tolerance();
    let mut out = Vec::new();
    for &f in frames {
        let Some(fr) = model.frames.get(f).cloned() else { continue };
        // A curved frame sweeps each of its segments: a curved wall or slab
        // edge of plane panels, with joints at the segment points.
        let points = model.frame_points(f);
        let last = points.len() - 1;
        for (s, w) in points.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            if polygon_area(&[a, b, add(b, delta), add(a, delta)]) <= tol * tol {
                continue;
            }
            let mut pi = if s == 0 { fr.joint_i } else { model.joint_at_or_add(a, tol) };
            let mut pj = if s + 1 == last { fr.joint_j } else { model.joint_at_or_add(b, tol) };
            for k in 1..=count {
                let step = scale(delta, k as f64);
                let ni = model.joint_at_or_add(add(a, step), tol);
                let nj = model.joint_at_or_add(add(b, step), tol);
                out.push(model.add_area(vec![pi, pj, nj, ni], shell_section));
                (pi, pj) = (ni, nj);
            }
        }
    }
    out
}
