//! Drawing and changing curved frames (see [`crate::model::curve`]).

use super::*;
use crate::model::{CurveSegments, FrameCurve};

/// Adds a curved frame from `a` to `b` along `curve`, reusing joints at
/// those points. `None` when the points coincide or a frame on the same
/// joints along the same path exists already.
pub fn add_curved_frame(model: &mut Model, a: V3, b: V3, curve: FrameCurve, section: SectionId) -> Option<FrameId> {
    let tol = model.merge_tolerance();
    if distance(a, b) <= tol {
        return None;
    }
    let i = model.joint_at_or_add(a, tol);
    let j = model.joint_at_or_add(b, tol);
    let apex = |m: &Model, f: FrameId| m.frame_arc(f).map(|arc| arc.point(0.5 * arc.angle));
    let new_apex = curve.arc(model.joints[i].position, model.joints[j].position).map(|arc| arc.point(0.5 * arc.angle));
    let same = model.frames.iter().any(|(fid, f)| {
        let ends = (f.joint_i == i && f.joint_j == j) || (f.joint_i == j && f.joint_j == i);
        ends && match (apex(model, fid), new_apex) {
            (Some(p), Some(q)) => distance(p, q) <= tol,
            (None, None) => true,
            _ => false,
        }
    });
    if same {
        return None;
    }
    let f = model.add_frame(i, j, section);
    model.frames[f].curve = Some(curve);
    Some(f)
}

/// Sets the segments of the curved frames among `frames`; returns how many changed.
pub fn set_curve_segments(model: &mut Model, frames: &BTreeSet<FrameId>, segments: CurveSegments) -> usize {
    let mut n = 0;
    for &f in frames {
        if let Some(c) = model.frames.get_mut(f).and_then(|f| f.curve.as_mut()) {
            if c.segments != segments {
                c.segments = segments;
                n += 1;
            }
        }
    }
    n
}

/// Makes the curved frames among `frames` straight; returns how many changed.
pub fn straighten_frames(model: &mut Model, frames: &BTreeSet<FrameId>) -> usize {
    let mut n = 0;
    for &f in frames {
        if let Some(fr) = model.frames.get_mut(f) {
            if fr.curve.take().is_some() {
                n += 1;
            }
        }
    }
    n
}

/// Makes straight frames among `frames` arcs with the rise vector `rise`
/// (re-projected normal to each frame's chord); returns how many changed.
/// Frames along `rise` stay straight.
pub fn curve_frames(model: &mut Model, frames: &BTreeSet<FrameId>, rise: V3, segments: CurveSegments) -> usize {
    let mut n = 0;
    for &f in frames {
        if !model.frames.contains(f) {
            continue;
        }
        let (a, b) = model.frame_endpoints(f);
        let curve = FrameCurve { rise, segments };
        if curve.arc(a, b).is_some() {
            model.frames[f].curve = Some(curve);
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loads::PatternType;
    use crate::properties::material::Material;
    use crate::properties::section::{FrameSection, SectionShape};
    use std::f64::consts::FRAC_PI_2;

    fn model() -> (Model, SectionId) {
        let mut m = Model::new("t");
        let mat = m.materials.insert(Material::steel("S", 345e6, 450e6));
        let fs = m.sections.insert(FrameSection::new("B", mat, SectionShape::Rectangle { depth: 0.5, width: 0.3 }));
        (m, fs)
    }

    fn quarter(m: &mut Model, s: SectionId, segments: CurveSegments) -> FrameId {
        let c = FrameCurve::through([5.0, 0.0, 0.0], [0.0, 5.0, 0.0], [3.0, 4.0, 0.0], segments).unwrap();
        add_curved_frame(m, [5.0, 0.0, 0.0], [0.0, 5.0, 0.0], c, s).unwrap()
    }

    #[test]
    fn a_curved_frame_is_one_object_with_its_segments() {
        let (mut m, s) = model();
        let f = quarter(&mut m, s, CurveSegments::Count(6));
        assert_eq!((m.frames.len(), m.joints.len()), (1, 2));
        assert!(m.frame_is_curved(f));
        let pts = m.frame_points(f);
        assert_eq!(pts.len(), 7);
        let chain = 12.0 * 5.0 * (FRAC_PI_2 / 12.0).sin();
        assert!((m.frame_length(f) - chain).abs() < 1e-12);
        let segs = m.frame_segments(f);
        assert_eq!(segs.len(), 6);
        // Halfway along: the middle segment point at 45°.
        let (p, k) = m.frame_point_at(f, 0.5 * chain);
        assert!(distance(p, [5.0 / 2f64.sqrt(), 5.0 / 2f64.sqrt(), 0.0]) < 1e-12 && k == 2);
        // The same arc again is not added; the straight frame on the same joints is.
        let c = m.frames[f].curve.unwrap();
        assert!(add_curved_frame(&mut m, [5.0, 0.0, 0.0], [0.0, 5.0, 0.0], c, s).is_none());
        assert!(m.add_frame_between([5.0, 0.0, 0.0], [0.0, 5.0, 0.0], s) != f);
        // The model check does not take a chord and an arc on the same joints for duplicates.
        assert!(!crate::check::check(&m, &Default::default()).iter().any(|i| i.kind == crate::check::IssueKind::DuplicateFrames));
        // Joints on the arc are found on it.
        let tol = m.merge_tolerance();
        assert!((m.frame_param_of(f, pts[2], tol).unwrap() - 1.0 / 3.0).abs() < 1e-9);
        assert!(m.frame_param_of(f, [2.5, 2.5, 0.0], tol).is_none());
    }

    #[test]
    fn dividing_and_splitting_keep_the_circle() {
        let (mut m, s) = model();
        let f = quarter(&mut m, s, CurveSegments::Count(9));
        let p = m.add_pattern("D", PatternType::Dead, 0.0);
        m.add_frame_load(p, f, FrameLoadKind::uniform(LoadDirection::Gravity, 2e3));
        let parts = divide_frame(&mut m, f, 3);
        assert_eq!(parts.len(), 3);
        for &g in &parts {
            let arc = m.frame_arc(g).unwrap();
            assert!(distance(arc.centre, [0.0; 3]) < 1e-9 && (arc.radius - 5.0).abs() < 1e-9);
            assert!((arc.angle - FRAC_PI_2 / 3.0).abs() < 1e-9);
            assert_eq!(m.frames[g].curve.unwrap().segments, CurveSegments::Count(3));
        }
        assert_eq!(m.frame_loads.len(), 3);
        // A joint placed on the arc splits it there (split at joint).
        let (mut m, s) = model();
        let f = quarter(&mut m, s, CurveSegments::MaxAngle(10.0));
        let q = [5.0 * (0.3f64).cos(), 5.0 * (0.3f64).sin(), 0.0];
        let j = m.add_joint(q);
        mesh::split_frames_at_joint(&mut m, j);
        assert_eq!(m.frames.len(), 2);
        let first = m.frame_arc(f).unwrap();
        assert!((first.angle - 0.3).abs() < 1e-9);
        assert_eq!(m.frames[f].joint_j, j);
    }

    #[test]
    fn rotating_and_mirroring_copies_carry_the_arc_and_its_axes() {
        let (mut m, s) = model();
        let f = quarter(&mut m, s, CurveSegments::Count(6));
        let sel = Selection { frames: [f].into(), ..Default::default() };
        // Turned 90° about X: the plan arc becomes an arc in the XZ plane,
        // and local 2 (vertical in plan) becomes -Y on every segment.
        let out = replicate_radial(&mut m, &sel, [0.0; 3], Axis::X, 90.0, 1, &ReplicateOptions::default());
        let g = *out.frames.iter().next().unwrap();
        let arc = m.frame_arc(g).unwrap();
        assert!(distance(arc.point(0.5 * arc.angle), [5.0 / 2f64.sqrt(), 0.0, 5.0 / 2f64.sqrt()]) < 1e-9);
        for (a, b, angle) in m.frame_segments(g) {
            let [_, e2, _] = crate::model::axes::frame_axes(a, b, angle).unwrap();
            assert!(distance(e2, [0.0, -1.0, 0.0]) < 1e-9, "{e2:?}");
        }
        // Mirrored in the plane x = 10: still on a circle of radius 5 (about x = 20).
        let out = replicate_mirror(&mut m, &sel, MirrorPlane { point: [10.0, 0.0, 0.0], normal: [1.0, 0.0, 0.0] }, &ReplicateOptions::default());
        let g = *out.frames.iter().next().unwrap();
        let arc = m.frame_arc(g).unwrap();
        assert!(distance(arc.centre, [20.0, 0.0, 0.0]) < 1e-9);
        // A linear copy keeps the curve unchanged.
        let out = replicate_linear(&mut m, &sel, [0.0, 0.0, 3.0], 1, &ReplicateOptions::default());
        let g = *out.frames.iter().next().unwrap();
        assert_eq!(m.frames[g].curve, m.frames[f].curve);
        // Moving one joint keeps it curved.
        let ji = m.frames[f].joint_i;
        m.joints[ji].position = [6.0, 0.0, 0.0];
        assert!(m.frame_is_curved(f));
    }

    #[test]
    fn extruding_a_curved_frame_gives_a_curved_wall_of_panels() {
        let (mut m, s) = model();
        let f = quarter(&mut m, s, CurveSegments::Count(4));
        let ss = m.shell_sections.insert(crate::ShellSection::new("W", m.materials.first_id().unwrap(), crate::ShellKind::Shell, 0.2));
        let areas = extrude_frames_to_areas(&mut m, &[f].into(), [0.0, 0.0, 3.0], 2, ss);
        assert_eq!(areas.len(), 8);
        // Joints at the segment points of the base, of the middle and of the top.
        assert_eq!(m.joints.len(), 15);
        // Trim and join leave curved frames alone; segments and straightening.
        assert_eq!(set_curve_segments(&mut m, &[f].into(), CurveSegments::Count(8)), 1);
        assert_eq!(m.frame_points(f).len(), 9);
        assert_eq!(straighten_frames(&mut m, &[f].into()), 1);
        assert!(!m.frame_is_curved(f));
        assert_eq!(curve_frames(&mut m, &[f].into(), [1.0, 1.0, 0.0], CurveSegments::default()), 1);
        assert!(m.frame_is_curved(f));
    }

    #[test]
    fn files_keep_the_curve_and_straight_frames_are_written_as_before() {
        let (mut m, s) = model();
        let straight = m.add_frame_between([0.0; 3], [1.0, 0.0, 0.0], s);
        let json = serde_json::to_string(&m.frames[straight]).unwrap();
        assert!(!json.contains("curve"));
        let f = quarter(&mut m, s, CurveSegments::Count(6));
        let json = serde_json::to_string(&m.frames[f]).unwrap();
        assert!(json.contains("\"curve\":{\"rise\":") && json.contains("\"count\":6"), "{json}");
        let back: crate::model::Frame = serde_json::from_str(&json).unwrap();
        assert_eq!(back, m.frames[f]);
    }
}
