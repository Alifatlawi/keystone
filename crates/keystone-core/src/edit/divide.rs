//! Dividing frames.

use super::*;

/// Divides a frame into `parts` equal pieces (loads redistributed by
/// [`mesh::split_frame`]). Returns the pieces ordered from joint i to joint j; the
/// first is the original frame id.
pub fn divide_frame(model: &mut Model, frame: FrameId, parts: usize) -> Vec<FrameId> {
    let parts = parts.max(1);
    let (a, b) = model.frame_endpoints(frame);
    let tol = model.merge_tolerance();
    let mut out = vec![frame];
    let mut current = frame;
    let arc = model.frame_arc(frame);
    for k in 1..parts {
        let r = k as f64 / parts as f64;
        let p = match &arc {
            Some(arc) => arc.point(arc.angle * r),
            None => lerp(a, b, r),
        };
        let j = model.joint_at_or_add(p, tol);
        let t = 1.0 / (parts - k + 1) as f64;
        current = mesh::split_frame(model, current, j, t);
        out.push(current);
    }
    out
}

/// Splits the selected frames where they cross each other and where they pass
/// through existing joints (within the merge tolerance). Crossings are only
/// detected between selected frames; existing joints anywhere in the model split
/// the frames they lie on. Returns the newly created frames.
pub fn divide_frames_at_intersections(model: &mut Model, frames: &BTreeSet<FrameId>) -> Vec<FrameId> {
    let tol = model.merge_tolerance();
    let ids: Vec<FrameId> = frames.iter().copied().filter(|f| model.frames.contains(*f)).collect();
    // frame -> list of (t, joint)
    let mut cuts: BTreeMap<FrameId, Vec<(f64, JointId)>> = BTreeMap::new();
    let interior = |t: f64, len: f64| t * len > tol && (1.0 - t) * len > tol;
    // Existing joints lying on a frame.
    for &f in &ids {
        for (jid, j) in model.joints.iter() {
            if let Some(t) = model.frame_param_of(f, j.position, tol) {
                cuts.entry(f).or_default().push((t, jid));
            }
        }
    }
    // Crossings between selected straight frames (curved frames are split
    // only at joints lying on them).
    for (n, &f) in ids.iter().enumerate() {
        if model.frame_is_curved(f) {
            continue;
        }
        for &g in &ids[n + 1..] {
            if model.frame_is_curved(g) {
                continue;
            }
            let (p0, p1) = model.frame_endpoints(f);
            let (q0, q1) = model.frame_endpoints(g);
            let (d1, d2, r) = (sub(p1, p0), sub(q1, q0), sub(p0, q0));
            let (a, b, c, d, e) = (dot(d1, d1), dot(d1, d2), dot(d2, d2), dot(d1, r), dot(d2, r));
            let den = a * c - b * b;
            if den <= 1e-12 * a * c {
                continue; // parallel
            }
            let s = ((b * e - c * d) / den).clamp(0.0, 1.0);
            let u = ((a * e - b * d) / den).clamp(0.0, 1.0);
            let (cp, cq) = (lerp(p0, p1, s), lerp(q0, q1, u));
            if distance(cp, cq) > tol {
                continue;
            }
            let j = model.joint_at_or_add(lerp(cp, cq, 0.5), tol);
            for (frame, t) in [(f, s), (g, u)] {
                let (a, b) = model.frame_endpoints(frame);
                if interior(t, distance(a, b)) {
                    cuts.entry(frame).or_default().push((t, j));
                }
            }
        }
    }
    let mut created = Vec::new();
    for (f, mut list) in cuts {
        list.sort_by(|x, y| x.0.total_cmp(&y.0));
        list.dedup_by_key(|c| c.1);
        let mut current = f;
        let mut last_t = 0.0;
        for (t, j) in list {
            let rel = (t - last_t) / (1.0 - last_t);
            current = mesh::split_frame(model, current, j, rel);
            created.push(current);
            last_t = t;
        }
    }
    created
}
