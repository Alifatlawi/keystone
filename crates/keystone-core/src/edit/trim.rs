//! Trimming and extending frames to a target frame.

use super::*;

/// What [`trim_extend_frames`] did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrimReport {
    /// Frames whose end moved to the target.
    pub changed: Vec<FrameId>,
    /// Frames left alone, with the reason.
    pub skipped: Vec<(FrameId, String)>,
}

/// Parameters `(s, t)` of the closest points of lines `p + s·d` and
/// `q + t·e`, and their distance; `None` for parallel lines.
fn closest(p: V3, d: V3, q: V3, e: V3) -> Option<(f64, f64, f64)> {
    let w = sub(p, q);
    let (a, b, c) = (dot(d, d), dot(d, e), dot(e, e));
    let (dd, ee) = (dot(d, w), dot(e, w));
    let den = a * c - b * b;
    if den <= 1e-12 * a * c {
        return None;
    }
    let s = (b * ee - c * dd) / den;
    let t = (a * ee - b * dd) / den;
    Some((s, t, distance(add(p, scale(d, s)), add(q, scale(e, t)))))
}

/// Moves one end of each of `frames` to where its line meets the `target`
/// frame: a frame that stops short is extended, one that crosses the target
/// is trimmed, and in both cases the end nearer to the crossing moves. The
/// frame's end is re-attached to a joint at the crossing (an existing one,
/// or a new joint; the target is not split, the analysis connects it there
/// by frame meshing). A joint left without objects or assignments by the
/// move is removed. Frames that do not meet the target's line (within the
/// model's tolerance), are parallel to it, or would meet it outside the
/// target's length are skipped with the reason. Distributed and point
/// loads keep their relative positions on the frame.
pub fn trim_extend_frames(model: &mut Model, frames: &BTreeSet<FrameId>, target: FrameId) -> TrimReport {
    let mut report = TrimReport::default();
    let Some(tf) = model.frames.get(target) else { return report };
    if model.frame_is_curved(target) {
        report.skipped.extend(frames.iter().filter(|&&f| f != target).map(|&f| (f, "the target is curved (trim and extend work on straight lines)".into())));
        return report;
    }
    let (q0, q1) = (model.joints[tf.joint_i].position, model.joints[tf.joint_j].position);
    let tol = model.merge_tolerance();
    let e = sub(q1, q0);
    let target_len = norm(e);
    for &f in frames {
        if f == target {
            continue;
        }
        let Some(fr) = model.frames.get(f) else { continue };
        if fr.curve.is_some() {
            report.skipped.push((f, "it is curved".into()));
            continue;
        }
        let (old_i, old_j) = (fr.joint_i, fr.joint_j);
        let (p0, p1) = (model.joints[old_i].position, model.joints[old_j].position);
        let d = sub(p1, p0);
        let len = norm(d);
        let Some((s, t, gap)) = closest(p0, d, q0, e) else {
            report.skipped.push((f, "it is parallel to the target".into()));
            continue;
        };
        if gap > tol.max(1e-6 * len) {
            report.skipped.push((f, "its line does not meet the target".into()));
            continue;
        }
        if t * target_len < -tol || (t - 1.0) * target_len > tol {
            report.skipped.push((f, "it would meet the target's line beyond the target".into()));
            continue;
        }
        let x = add(p0, scale(d, s));
        let move_i = s < 0.5;
        let keep = if move_i { p1 } else { p0 };
        if distance(x, keep) <= tol {
            report.skipped.push((f, "it would have no length left".into()));
            continue;
        }
        let moving = if move_i { old_i } else { old_j };
        if distance(x, model.joints[moving].position) <= tol {
            continue; // already there
        }
        let nj = model.joint_at_or_add(x, tol);
        let fr = &mut model.frames[f];
        if move_i {
            fr.joint_i = nj;
        } else {
            fr.joint_j = nj;
        }
        report.changed.push(f);
        remove_if_unused(model, moving);
    }
    dissolve_broken_member_sets(model);
    report
}

/// Deletes joint `j` when no object uses it and it carries nothing.
pub(crate) fn remove_if_unused(model: &mut Model, j: JointId) {
    let Some(joint) = model.joints.get(j) else { return };
    let used = joint.is_supported()
        || joint.mass.iter().any(|&m| m != 0.0)
        || model.frames.values().any(|f| f.joint_i == j || f.joint_j == j)
        || model.areas.values().any(|a| a.joints.contains(&j))
        || model.load_areas.values().any(|a| a.joints.contains(&j))
        || model.openings.values().any(|o| o.joints.contains(&j))
        || model.joint_loads.iter().any(|l| l.joint == j)
        || model.joint_displacements.iter().any(|l| l.joint == j);
    if !used {
        model.delete_joints(&BTreeSet::from([j]));
    }
}
