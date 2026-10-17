//! Model-editing mesh operations: dividing areas and splitting frames at joints.

use crate::ids::*;
use crate::loads::{FrameLoad, FrameLoadKind, FrameStrain};
use crate::model::{EndOffsets, Model, Releases};
use std::collections::BTreeSet;

fn lerp(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Divides a 4-joint area into `nx` × `ny` areas by bilinear interpolation of its
/// corners, copying its loads. Returns the new areas (the original is kept
/// unchanged for triangles or 1 × 1 divisions).
///
/// Frames lying along the area edges are left whole: the analysis connects them
/// to the new edge joints by splitting them internally (see
/// `AnalysisOptions::auto_mesh_frames`), so each beam stays one member in the
/// model. Use [`divide_area_with`] to split them into separate objects instead.
pub fn divide_area(model: &mut Model, id: AreaId, nx: usize, ny: usize) -> Vec<AreaId> {
    divide_area_with(model, id, nx, ny, false)
}

/// [`divide_area`], optionally also splitting the frames that pass through the
/// new joints into separate frame objects (`split_frames`).
pub fn divide_area_with(model: &mut Model, id: AreaId, nx: usize, ny: usize, split_frames: bool) -> Vec<AreaId> {
    let (nx, ny) = (nx.max(1), ny.max(1));
    let area = model.areas[id].clone();
    // Areas with curved edges are divided by the analysis-time mesh only.
    if area.joints.len() != 4 || (nx == 1 && ny == 1) || area.is_curved() {
        return vec![id];
    }
    let corners: Vec<[f64; 3]> = area.joints.iter().map(|&j| model.joints[j].position).collect();
    let tol = model.merge_tolerance();
    let point = |i: usize, j: usize| {
        let (u, v) = (i as f64 / nx as f64, j as f64 / ny as f64);
        let bottom = lerp(corners[0], corners[1], u);
        let top = lerp(corners[3], corners[2], u);
        lerp(bottom, top, v)
    };
    let mut grid = vec![vec![JointId(0); ny + 1]; nx + 1];
    let mut new_joints = BTreeSet::new();
    for (i, column) in grid.iter_mut().enumerate() {
        for (j, slot) in column.iter_mut().enumerate() {
            let p = point(i, j);
            let existing = model.joint_at(p, tol);
            *slot = existing.unwrap_or_else(|| {
                let jid = model.add_joint(p);
                new_joints.insert(jid);
                jid
            });
        }
    }
    let loads: Vec<_> = model.area_loads.iter().filter(|l| l.area == id).cloned().collect();
    let edges = model.area_edge_segments(id);
    let groups = model.groups_of(crate::groups::group::ObjectRef::Area(id));
    // Free loads listing the area list its pieces instead.
    let free = model.free_loads.clone();
    model.delete_areas(&BTreeSet::from([id]));
    let mut out = Vec::with_capacity(nx * ny);
    for i in 0..nx {
        for j in 0..ny {
            let joints = vec![grid[i][j], grid[i + 1][j], grid[i + 1][j + 1], grid[i][j + 1]];
            let a = model.add_area(joints, area.section);
            model.areas[a].modifiers = area.modifiers;
            model.areas[a].springs = area.springs;
            model.areas[a].mesh = area.mesh;
            for l in &loads {
                model.area_loads.push(crate::loads::AreaLoad { area: a, ..l.clone() });
            }
            out.push(a);
        }
    }
    model.inherit_area_edges(&edges, &out);
    model.groups_add_areas(&groups, &out);
    model.free_loads = free;
    model.free_loads_follow(id, &out);
    for l in model.free_loads.iter_mut() {
        l.areas.retain(|&a| a != id);
    }
    if split_frames {
        for j in new_joints {
            split_frames_at_joint(model, j);
        }
    }
    out
}

/// Splits every frame that passes through joint `j` (strictly between its ends).
pub fn split_frames_at_joint(model: &mut Model, j: JointId) {
    let p = model.joints[j].position;
    let tol = model.merge_tolerance();
    let hits: Vec<(FrameId, f64)> = model.frames.ids().filter_map(|fid| model.frame_param_of(fid, p, tol).map(|t| (fid, t))).collect();
    for (fid, t) in hits {
        split_frame(model, fid, j, t);
    }
}

/// Splits frame `fid` at joint `j`, located at relative distance `t` from joint i.
/// Loads are redistributed onto the two pieces.
pub fn split_frame(model: &mut Model, fid: FrameId, j: JointId, t: f64) -> FrameId {
    let original = model.frames[fid].clone();
    let len = model.frame_length(fid);
    // A curved frame: both pieces keep the circle, split at the joint's angle.
    let curves = original.curve.as_ref().and_then(|c| {
        let (a, b) = model.frame_endpoints(fid);
        let arc = c.arc(a, b)?;
        c.split(a, b, arc.angle_of(model.joints[j].position))
    });
    {
        let f = &mut model.frames[fid];
        f.joint_j = j;
        f.releases = Releases::NONE;
        f.releases.set_end_from(false, &original.releases);
        // The pieces have one end of the type each: they are no longer that type.
        f.release_type = None;
        f.offsets = EndOffsets { i: original.offsets.i, j: 0.0, rigid_factor: original.offsets.rigid_factor };
        // Joint offsets vary linearly along the member, so both pieces keep
        // the centroid line where it was.
        f.insertion.offset_j = lerp(original.insertion.offset_i, original.insertion.offset_j, t);
        f.curve = curves.map(|c| c.0);
    }
    let second = model.add_frame(j, original.joint_j, original.section);
    model.member_sets_after_split(fid, second, original.joint_i, original.joint_j);
    model.groups_after_split(fid, second);
    {
        let f = &mut model.frames[second];
        f.angle = original.angle;
        f.releases = Releases::NONE;
        f.releases.set_end_from(true, &original.releases);
        f.offsets = EndOffsets { i: 0.0, j: original.offsets.j, rigid_factor: original.offsets.rigid_factor };
        f.insertion = original.insertion;
        f.insertion.offset_i = lerp(original.insertion.offset_i, original.insertion.offset_j, t);
        f.modifiers = original.modifiers;
        f.axes_reference = original.axes_reference;
        f.line_spring = original.line_spring;
        f.curve = curves.map(|c| c.1);
    }
    // Absolute distances are worked on as fractions of the original length
    // and turned back into lengths on each piece afterwards.
    for l in model.frame_loads.iter_mut().filter(|l| l.frame == fid && l.absolute) {
        l.kind.scale_distances(1.0 / len.max(f64::MIN_POSITIVE));
    }
    let mut moved: Vec<(FrameLoad, FrameLoadKind)> = Vec::new();
    for l in model.frame_loads.iter_mut().filter(|l| l.frame == fid) {
        let template = l.clone();
        match &mut l.kind {
            FrameLoadKind::Distributed { direction, start, end, value_start, value_end } => {
                let (s, e, ws, we) = (*start, *end, *value_start, *value_end);
                let w_at = |x: f64| if e > s { ws + (we - ws) * (x - s) / (e - s) } else { ws };
                // Part on the second piece, if any.
                if e > t {
                    let a = s.max(t);
                    moved.push((
                        template,
                        FrameLoadKind::Distributed {
                            direction: *direction,
                            start: (a - t) / (1.0 - t),
                            end: (e - t) / (1.0 - t),
                            value_start: w_at(a),
                            value_end: we,
                        },
                    ));
                }
                // Part on the first piece.
                if s < t {
                    let b = e.min(t);
                    *value_end = w_at(b);
                    *start = s / t;
                    *end = b / t;
                } else {
                    *end = -1.0; // marker: nothing left on the first piece
                }
            }
            FrameLoadKind::Point { at, .. } | FrameLoadKind::PointMoment { at, .. } => {
                if *at > t {
                    let mut kind = template.kind.clone();
                    kind.scale_distances(0.0);
                    if let FrameLoadKind::Point { at: x, .. } | FrameLoadKind::PointMoment { at: x, .. } = &mut kind {
                        *x = (*at - t) / (1.0 - t);
                    }
                    moved.push((template, kind));
                    *at = -1.0; // marker: moved to the second piece
                } else {
                    *at /= t;
                }
            }
            // A change of length is shared by the pieces' lengths.
            FrameLoadKind::Strain { strain: FrameStrain::Elongation, value } => {
                let kind = FrameLoadKind::Strain { strain: FrameStrain::Elongation, value: *value * (1.0 - t) };
                *value *= t;
                moved.push((template, kind));
            }
            FrameLoadKind::Temperature { .. } | FrameLoadKind::TemperatureGradient { .. } | FrameLoadKind::Strain { .. } => {
                let kind = template.kind.clone();
                moved.push((template, kind));
            }
        }
    }
    model.frame_loads.retain(|l| {
        !(l.frame == fid
            && matches!(l.kind, FrameLoadKind::Distributed { end, .. } | FrameLoadKind::Point { at: end, .. } | FrameLoadKind::PointMoment { at: end, .. } if end < 0.0))
    });
    // Generated loads keep their mark on both pieces, and every load its options.
    for (template, kind) in moved {
        model.frame_loads.push(FrameLoad { frame: second, kind, ..template });
    }
    for l in model.frame_loads.iter_mut().filter(|l| l.absolute) {
        if l.frame == fid {
            l.kind.scale_distances(len * t);
        } else if l.frame == second {
            l.kind.scale_distances(len * (1.0 - t));
        }
    }
    second
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loads::{LoadDirection, PatternType};
    use crate::properties::material::Material;
    use crate::properties::section::{FrameSection, SectionShape};
    use crate::{AreaLoadKind, ShellKind, ShellSection};

    /// A 4 m × 3 m slab panel with an edge beam and loads on both.
    fn panel() -> (Model, AreaId, FrameId) {
        let mut m = Model::new("t");
        let mat = m.materials.insert(Material::concrete("C", 30e6));
        let ss = m.shell_sections.insert(ShellSection::new("SLAB", mat, ShellKind::Shell, 0.2));
        let fs = m.sections.insert(FrameSection::new("B", mat, SectionShape::Rectangle { depth: 0.5, width: 0.3 }));
        let js: Vec<JointId> = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 3.0, 0.0], [0.0, 3.0, 0.0]].iter().map(|&p| m.add_joint(p)).collect();
        let a = m.add_area(js.clone(), ss);
        let beam = m.add_frame(js[0], js[1], fs);
        let p = m.add_pattern("D", PatternType::Dead, 0.0);
        m.add_area_load(p, a, AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: 5e3 });
        m.add_frame_load(p, beam, FrameLoadKind::uniform(LoadDirection::Gravity, 2e3));
        (m, a, beam)
    }

    #[test]
    fn divide_area_keeps_edge_beam_whole() {
        let (mut m, a, beam) = panel();
        let parts = divide_area(&mut m, a, 4, 3);
        assert_eq!(parts.len(), 12);
        assert_eq!(m.joints.len(), 5 * 4);
        assert_eq!(m.area_loads.len(), 12);
        // The beam stays one object with its load; the analysis connects it.
        assert_eq!(m.frames.len(), 1);
        assert!((m.frame_length(beam) - 4.0).abs() < 1e-12);
        assert_eq!(m.frame_loads.len(), 1);
        assert!(m.validate().iter().all(|i| i.severity != crate::model::Severity::Error));
    }

    #[test]
    fn divide_area_and_split_edge_beam() {
        let (mut m, a, _) = panel();
        let parts = divide_area_with(&mut m, a, 4, 3, true);
        assert_eq!(parts.len(), 12);
        assert_eq!(m.joints.len(), 5 * 4);
        assert_eq!(m.area_loads.len(), 12);
        // The edge beam is split at the 3 new joints along its length.
        assert_eq!(m.frames.len(), 4);
        let total_length: f64 = m.frames.ids().map(|f| m.frame_length(f)).sum();
        assert!((total_length - 4.0).abs() < 1e-9);
        // Each piece carries the full uniform load.
        assert_eq!(m.frame_loads.len(), 4);
        assert!(m.validate().iter().all(|i| i.severity != crate::model::Severity::Error));
    }

    #[test]
    fn split_redistributes_partial_loads() {
        let mut m = Model::new("t");
        let mat = m.materials.insert(Material::steel("S", 345e6, 450e6));
        let fs = m.sections.insert(FrameSection::new("B", mat, SectionShape::Rectangle { depth: 0.5, width: 0.3 }));
        let f = m.add_frame_between([0.0; 3], [10.0, 0.0, 0.0], fs);
        let p = m.add_pattern("L", PatternType::Live, 0.0);
        m.add_frame_load(p, f, FrameLoadKind::Distributed { direction: LoadDirection::Gravity, start: 0.2, end: 0.8, value_start: 0.0, value_end: 6.0 });
        m.add_frame_load(p, f, FrameLoadKind::Point { direction: LoadDirection::Gravity, at: 0.7, value: 1.0 });
        let j = m.add_joint([5.0, 0.0, 0.0]);
        split_frames_at_joint(&mut m, j);
        assert_eq!(m.frames.len(), 2);
        // Total distributed load (area of the trapezoid) is preserved: 0.5 · 6 m · 6 = 18.
        let total: f64 = m
            .frame_loads
            .iter()
            .filter_map(|l| match l.kind {
                FrameLoadKind::Distributed { start, end, value_start, value_end, .. } => {
                    Some(0.5 * (value_start + value_end) * (end - start) * m.frame_length(l.frame))
                }
                _ => None,
            })
            .sum();
        assert!((total - 18.0).abs() < 1e-9, "{total}");
        let point = m.frame_loads.iter().find(|l| matches!(l.kind, FrameLoadKind::Point { .. })).unwrap();
        assert_ne!(point.frame, f);
        assert!(matches!(point.kind, FrameLoadKind::Point { at, .. } if (at - 0.4).abs() < 1e-12));
    }

    /// Absolute loads stay where they were (in metres on each piece), keep
    /// their options, and joining the pieces again restores them.
    #[test]
    fn split_and_join_keep_absolute_loads_in_place() {
        let mut m = Model::new("t");
        let mat = m.materials.insert(Material::steel("S", 345e6, 450e6));
        let fs = m.sections.insert(FrameSection::new("B", mat, SectionShape::Rectangle { depth: 0.5, width: 0.3 }));
        let f = m.add_frame_between([0.0; 3], [10.0, 0.0, 0.0], fs);
        let p = m.add_pattern("L", PatternType::Live, 0.0);
        let abs = |kind| FrameLoad { absolute: true, projected: true, ..FrameLoad::new(p, f, kind) };
        m.frame_loads.push(abs(FrameLoadKind::PointMoment { direction: LoadDirection::Local3, at: 7.0, value: 3.0 }));
        m.frame_loads.push(abs(FrameLoadKind::Distributed { direction: LoadDirection::Gravity, start: 2.0, end: 8.0, value_start: 1.0, value_end: 1.0 }));
        let j = m.add_joint([4.0, 0.0, 0.0]);
        split_frames_at_joint(&mut m, j);
        let second = m.frames.ids().find(|&id| id != f).unwrap();
        assert!(m.frame_loads.iter().all(|l| l.absolute && l.projected));
        let moment = m.frame_loads.iter().find(|l| matches!(l.kind, FrameLoadKind::PointMoment { .. })).unwrap();
        assert_eq!(moment.frame, second);
        assert!(matches!(moment.kind, FrameLoadKind::PointMoment { at, .. } if (at - 3.0).abs() < 1e-12), "{:?}", moment.kind);
        let first_part = m.frame_loads.iter().find(|l| l.frame == f && matches!(l.kind, FrameLoadKind::Distributed { .. })).unwrap();
        assert!(matches!(first_part.kind, FrameLoadKind::Distributed { start, end, .. } if (start - 2.0).abs() < 1e-12 && (end - 4.0).abs() < 1e-12));
        let second_part = m.frame_loads.iter().find(|l| l.frame == second && matches!(l.kind, FrameLoadKind::Distributed { .. })).unwrap();
        assert!(matches!(second_part.kind, FrameLoadKind::Distributed { start, end, .. } if start.abs() < 1e-12 && (end - 4.0).abs() < 1e-12));
        // Joining merges the distributed parts back into one absolute load.
        let removed = crate::edit::join_collinear_frames(&mut m, &BTreeSet::from([f, second]));
        assert_eq!(removed, 1);
        assert_eq!(m.frame_loads.len(), 2, "{:?}", m.frame_loads);
        assert!(m.frame_loads.iter().all(|l| l.absolute && l.projected && l.frame == f));
        assert!(m.frame_loads.iter().any(|l| matches!(l.kind, FrameLoadKind::Distributed { start, end, .. } if (start - 2.0).abs() < 1e-9 && (end - 8.0).abs() < 1e-9)));
        assert!(m.frame_loads.iter().any(|l| matches!(l.kind, FrameLoadKind::PointMoment { at, .. } if (at - 7.0).abs() < 1e-9)));
    }
}
