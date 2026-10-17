//! Adding joints to area edges (SAP2000's Edit Areas › Add point to area edge).

use super::*;
use crate::groups::group::ObjectRef;

/// Where a point lies on an area's edge: edge `k` runs from corner `k` to
/// corner `k + 1`.
fn on_edge(points: &[V3], p: V3, tol: f64) -> Option<usize> {
    let n = points.len();
    (0..n).find(|&k| {
        let (a, b) = (points[k], points[(k + 1) % n]);
        let d = sub(b, a);
        let len = norm(d);
        if len <= 2.0 * tol {
            return false;
        }
        let t = dot(sub(p, a), d) / (len * len);
        t * len > tol && (1.0 - t) * len > tol && distance(lerp(a, b, t), p) <= tol
    })
}

/// Makes each of `joints` that lies on an edge of one of `areas` (strictly
/// between its corners) a corner of that area, so the area connects to it.
///
/// An area that is meshed at analysis time (its own mesh or the model
/// default, see `Model::area_mesh`) and a triangle simply gain the joint as
/// a new corner (a meshed area may be any polygon). An unmeshed area has at
/// most four corners, so an unmeshed quadrilateral is split in two: the joint
/// is joined to the nearer of the two opposite corners (the shorter
/// diagonal), giving a triangle and a quadrilateral. Pieces keep the
/// section, modifiers, mesh, loads and groups of the area they came from.
/// Returns the number of joints added to areas.
pub fn add_points_to_area_edges(model: &mut Model, areas: &BTreeSet<AreaId>, joints: &BTreeSet<JointId>) -> usize {
    let tol = model.merge_tolerance();
    let mut work: Vec<AreaId> = areas.iter().copied().filter(|a| model.areas.contains(*a)).collect();
    let mut added = 0;
    let mut k = 0;
    while k < work.len() {
        let id = work[k];
        let corners: Vec<V3> = model.areas[id].joints.iter().map(|&j| model.joints[j].position).collect();
        // Points go on straight edges only (an arc is not split here).
        let hit = joints
            .iter()
            .filter(|j| model.joints.contains(**j) && !model.areas[id].joints.contains(j))
            .find_map(|&j| on_edge(&corners, model.joints[j].position, tol).filter(|&e| model.areas[id].curve(e).is_none()).map(|e| (j, e)));
        let Some((j, edge)) = hit else {
            k += 1;
            continue;
        };
        added += 1;
        let area = model.areas[id].clone();
        let n = area.joints.len();
        if n < 4 || !model.area_mesh(id).method.is_none() || area.is_curved() {
            model.areas[id].joints.insert(edge + 1, j);
            if area.is_curved() {
                // The straight edge k splits into two straight edges.
                model.areas[id].curves.insert(edge + 1, None);
            }
            continue; // look at the same area again
        }
        // Quadrilateral a-b-c-d with the joint p on edge a-b.
        let at = |i: usize| area.joints[(edge + i) % n];
        let (a, b, c, d) = (at(0), at(1), at(2), at(3));
        let p = model.joints[j].position;
        let (pc, pd) = (distance(p, model.joints[c].position), distance(p, model.joints[d].position));
        let (first, second) = if pc <= pd { (vec![j, b, c], vec![a, j, c, d]) } else { (vec![a, j, d], vec![j, b, c, d]) };
        model.areas[id].joints = first;
        let piece = model.add_area(second, area.section);
        model.areas[piece].modifiers = area.modifiers;
        model.areas[piece].springs = area.springs;
        model.areas[piece].mesh = area.mesh;
        let loads: Vec<_> = model.area_loads.iter().filter(|l| l.area == id).cloned().collect();
        for l in loads {
            model.area_loads.push(crate::loads::AreaLoad { area: piece, ..l });
        }
        model.free_loads_follow(id, &[piece]);
        let groups = model.groups_of(ObjectRef::Area(id));
        model.groups_add_areas(&groups, &[piece]);
        work.push(piece);
    }
    added
}
