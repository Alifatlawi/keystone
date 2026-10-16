//! Member and mesh quality: short frames, area shape.

use super::*;

pub(super) fn short_frames(model: &Model, tol: f64, opts: &CheckOptions, out: &mut Vec<ModelIssue>) {
    let (lo, hi) = model.bounds();
    let limit = distance(lo, hi) * opts.short_frame_ratio;
    for (id, f) in model.frames.iter() {
        let (Some(a), Some(b)) = (model.joints.get(f.joint_i), model.joints.get(f.joint_j)) else { continue };
        let len = distance(a.position, b.position);
        if len > tol && len < limit {
            let msg = format!(
                "Frame {} is very short ({:.4} m, less than {} of the model size)",
                fname(model, id),
                len,
                opts.short_frame_ratio
            );
            push(out, Severity::Warning, IssueKind::ShortFrame, msg, vec![ObjectRef::Frame(id)], None);
        }
    }
}

pub(super) fn area_points(model: &Model, a: &Area) -> Option<Vec<V3>> {
    a.joints.iter().map(|&j| model.joints.get(j).map(|j| j.position)).collect()
}

pub(super) fn area_quality(model: &Model, tol: f64, opts: &CheckOptions, out: &mut Vec<ModelIssue>) {
    for (id, a) in model.areas.iter() {
        let Some(p) = area_points(model, a) else { continue };
        let n = p.len();
        if !(3..=4).contains(&n) {
            continue;
        }
        let edges: Vec<f64> = (0..n).map(|k| distance(p[k], p[(k + 1) % n])).collect();
        if edges.iter().any(|&e| e <= tol) {
            continue; // degenerate; reported by the definition check
        }
        let obj = vec![ObjectRef::Area(id)];
        let name = aname(model, id);
        let mut nrm = [0.0; 3];
        for k in 0..n {
            let c = cross(p[k], p[(k + 1) % n]);
            nrm = [nrm[0] + c[0], nrm[1] + c[1], nrm[2] + c[2]];
        }
        let area2 = norm(nrm);
        if area2 <= tol * tol {
            continue;
        }
        let nrm = [nrm[0] / area2, nrm[1] / area2, nrm[2] / area2];
        let aspect;
        if n == 4 {
            let (x, y) = ((edges[0] + edges[2]) / 2.0, (edges[1] + edges[3]) / 2.0);
            aspect = x.max(y) / x.min(y);
            // Warping: distance between the two diagonals relative to their length.
            let (d1, d2) = (sub(p[2], p[0]), sub(p[3], p[1]));
            let nd = cross(d1, d2);
            if norm(nd) > 0.0 {
                let off = dot(sub(p[1], p[0]), nd).abs() / norm(nd);
                let ratio = off / ((norm(d1) + norm(d2)) / 2.0);
                if ratio > opts.warp_ratio {
                    let msg = format!("Area {name} is warped: its corners are {:.1}% of the diagonal out of plane", ratio * 100.0);
                    push(out, Severity::Warning, IssueKind::WarpedArea, msg, obj.clone(), None);
                }
            }
            let mut min_a = f64::INFINITY;
            let mut max_a = 0.0f64;
            for k in 0..4 {
                let v = sub(p[(k + 1) % 4], p[k]);
                let u = sub(p[(k + 3) % 4], p[k]);
                let mut ang = dot(nrm, cross(v, u)).atan2(dot(v, u)).to_degrees();
                if ang < 0.0 {
                    ang += 360.0;
                }
                min_a = min_a.min(ang);
                max_a = max_a.max(ang);
            }
            if max_a >= 180.0 - 1e-6 {
                let msg = format!("Area {name} is not convex (an interior angle is {max_a:.0} degrees)");
                push(out, Severity::Error, IssueKind::DistortedArea, msg, obj.clone(), None);
            } else if min_a < opts.min_quad_angle || max_a > opts.max_quad_angle {
                let msg = format!("Area {name} is highly distorted (interior angles from {min_a:.0} to {max_a:.0} degrees)");
                push(out, Severity::Warning, IssueKind::DistortedArea, msg, obj.clone(), None);
            }
        } else {
            let perimeter: f64 = edges.iter().sum();
            let longest = edges.iter().cloned().fold(0.0, f64::max);
            aspect = longest * perimeter / (2.0 * 3f64.sqrt() * area2);
            let min_a = (0..3)
                .map(|k| {
                    let v = sub(p[(k + 1) % 3], p[k]);
                    let u = sub(p[(k + 2) % 3], p[k]);
                    norm(cross(v, u)).atan2(dot(v, u)).to_degrees()
                })
                .fold(f64::INFINITY, f64::min);
            if min_a < opts.min_tri_angle {
                let msg = format!("Triangular area {name} is a sliver (smallest angle {min_a:.0} degrees)");
                push(out, Severity::Warning, IssueKind::DistortedArea, msg, obj.clone(), None);
            }
        }
        if aspect > opts.max_aspect {
            let msg = format!("Area {name} has a poor aspect ratio of {aspect:.1} (limit {})", opts.max_aspect);
            push(out, Severity::Warning, IssueKind::PoorAspectRatio, msg, obj, None);
        }
    }
}
