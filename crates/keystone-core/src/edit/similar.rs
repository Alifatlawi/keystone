//! Corresponding objects on other floors (ETABS "similar stories" for
//! selecting and assigning).
//!
//! An object corresponds to another on a different storey when it is of the
//! same kind and lies at the same plan position, at the same relative height
//! within its storey (a storey of another height is stretched, as when
//! drawing on similar floors): a joint at the mapped position, a frame
//! between the joints at its mapped ends, an area or floor load area on the
//! joints at its mapped corners. Objects that lie in no storey (the base,
//! above the roof) have no counterparts.

use super::replicate::Xform;
use super::*;
use crate::groups::ObjectSet;
use crate::model::Storey;
use crate::model::storeys::similar_group;

/// Joints by position (cells a few tolerances wide), for many lookups.
struct JointIndex {
    cell: f64,
    tol: f64,
    cells: std::collections::HashMap<[i64; 3], Vec<(JointId, [f64; 3])>>,
}

impl JointIndex {
    fn new(model: &Model, tol: f64) -> Self {
        let cell = (tol * 4.0).max(1e-9);
        let mut cells: std::collections::HashMap<[i64; 3], Vec<(JointId, [f64; 3])>> = std::collections::HashMap::new();
        for (id, j) in model.joints.iter() {
            cells.entry(Self::key(cell, j.position)).or_default().push((id, j.position));
        }
        Self { cell, tol, cells }
    }

    fn key(cell: f64, p: [f64; 3]) -> [i64; 3] {
        p.map(|v| (v / cell).floor() as i64)
    }

    /// The nearest joint within the tolerance of `p`.
    fn at(&self, p: [f64; 3]) -> Option<JointId> {
        let k = Self::key(self.cell, p);
        let mut best: Option<(f64, JointId)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(list) = self.cells.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) else { continue };
                    for &(id, q) in list {
                        let d = distance(p, q);
                        if d <= self.tol && best.is_none_or(|(b, _)| d < b) {
                            best = Some((d, id));
                        }
                    }
                }
            }
        }
        best.map(|(_, id)| id)
    }
}

/// The storeys (indices from the bottom) that `scope` adds to storey `k`.
fn targets(storeys: &[Storey], k: usize, scope: FloorScope) -> Vec<usize> {
    match scope {
        FloorScope::One => Vec::new(),
        FloorScope::Similar => similar_group(storeys, k),
        FloorScope::All => (0..storeys.len()).filter(|&t| t != k).collect(),
    }
}

/// The objects on the other storeys of `scope` that correspond to `objects`
/// (see the module notes), without the objects themselves. Member sets are
/// not matched. Empty for [`FloorScope::One`] or a model without storeys.
pub fn corresponding_objects(model: &Model, objects: &ObjectSet, scope: FloorScope) -> ObjectSet {
    let mut out = ObjectSet::default();
    if scope == FloorScope::One || model.storeys.is_empty() || objects.is_empty() {
        return out;
    }
    let levels = model.floor_levels();
    let storeys: Vec<Storey> = model.storeys_bottom_up().into_iter().map(|(_, s)| s.clone()).collect();
    let tol = level_tol(model);
    let index = JointIndex::new(model, model.merge_tolerance().max(1e-6));
    let pos = |j: JointId| model.joints.get(j).map(|j| j.position);
    // For each target storey, the joints at the mapped positions of `points`
    // (`None` when one of them has no joint there).
    let mapped = |points: &[[f64; 3]]| -> Vec<Vec<JointId>> {
        let zs: Vec<f64> = points.iter().map(|p| p[2]).collect();
        let Some(k) = storey_of_points(&levels, &zs, tol) else { return Vec::new() };
        let src = (levels[k], levels[k + 1]);
        targets(&storeys, k, scope)
            .into_iter()
            .filter_map(|t| {
                let xf = Xform::storey(src, (levels[t], levels[t + 1]));
                points.iter().map(|&p| index.at(xf.point(p))).collect::<Option<Vec<JointId>>>()
            })
            .collect()
    };
    for &j in &objects.joints {
        let Some(p) = pos(j) else { continue };
        out.joints.extend(mapped(&[p]).into_iter().map(|v| v[0]));
    }
    if !objects.frames.is_empty() {
        let mut by_ends: BTreeMap<(JointId, JointId), FrameId> = BTreeMap::new();
        for (id, f) in model.frames.iter() {
            by_ends.entry((f.joint_i.min(f.joint_j), f.joint_i.max(f.joint_j))).or_insert(id);
        }
        for &f in &objects.frames {
            let Some(fr) = model.frames.get(f) else { continue };
            let (Some(a), Some(b)) = (pos(fr.joint_i), pos(fr.joint_j)) else { continue };
            for v in mapped(&[a, b]) {
                if let Some(&g) = by_ends.get(&(v[0].min(v[1]), v[0].max(v[1]))) {
                    out.frames.insert(g);
                }
            }
        }
    }
    let key = |joints: &[JointId]| -> Vec<JointId> {
        let mut k = joints.to_vec();
        k.sort();
        k
    };
    if !objects.areas.is_empty() {
        let by_joints: BTreeMap<Vec<JointId>, AreaId> = model.areas.iter().map(|(id, a)| (key(&a.joints), id)).collect();
        for &a in &objects.areas {
            let Some(ar) = model.areas.get(a) else { continue };
            let Some(pts) = ar.joints.iter().map(|&j| pos(j)).collect::<Option<Vec<_>>>() else { continue };
            for v in mapped(&pts) {
                if let Some(&b) = by_joints.get(&key(&v)) {
                    out.areas.insert(b);
                }
            }
        }
    }
    if !objects.load_areas.is_empty() {
        let by_joints: BTreeMap<Vec<JointId>, LoadAreaId> = model.load_areas.iter().map(|(id, a)| (key(&a.joints), id)).collect();
        for &a in &objects.load_areas {
            let Some(la) = model.load_areas.get(a) else { continue };
            let Some(pts) = la.joints.iter().map(|&j| pos(j)).collect::<Option<Vec<_>>>() else { continue };
            for v in mapped(&pts) {
                if let Some(&b) = by_joints.get(&key(&v)) {
                    out.load_areas.insert(b);
                }
            }
        }
    }
    out.subtract(objects);
    out
}

/// `objects` with their counterparts on the storeys of `scope`.
pub fn with_corresponding(model: &Model, objects: &ObjectSet, scope: FloorScope) -> ObjectSet {
    let mut all = objects.clone();
    all.extend(&corresponding_objects(model, objects, scope));
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::storeys::{self, StoreySource};
    use crate::templates;

    /// Four storeys of 3.5 m on a 6 × 5 m bay; storeys 3 and 4 are similar to storey 2.
    fn building() -> Model {
        let mut m = templates::space_frame(1, 6.0, 1, 5.0, 4, 3.5);
        let mut st = storeys::generate(&m, &StoreySource::GridZ, None).unwrap().storeys;
        let master = st[1].name.clone();
        st[2].similar_to = Some(master.clone());
        st[3].similar_to = Some(master);
        m.set_storeys(st);
        m
    }

    fn frame_at(m: &Model, a: [f64; 3], b: [f64; 3]) -> FrameId {
        let tol = 1e-6;
        m.frame_between(m.joint_at(a, tol).unwrap(), m.joint_at(b, tol).unwrap()).unwrap()
    }

    fn frames(ids: &[FrameId]) -> ObjectSet {
        ObjectSet { frames: ids.iter().copied().collect(), ..Default::default() }
    }

    #[test]
    fn beams_columns_and_joints_on_similar_and_all_floors() {
        let m = building();
        let beam = |z: f64| frame_at(&m, [0.0, 0.0, z], [6.0, 0.0, z]);
        // A beam of the floor of storey 2 (z = 7).
        let got = corresponding_objects(&m, &frames(&[beam(7.0)]), FloorScope::Similar);
        assert_eq!(got.frames, [beam(10.5), beam(14.0)].into(), "the floors of storeys 3 and 4");
        let got = corresponding_objects(&m, &frames(&[beam(7.0)]), FloorScope::All);
        assert_eq!(got.frames, [beam(3.5), beam(10.5), beam(14.0)].into());
        assert!(corresponding_objects(&m, &frames(&[beam(7.0)]), FloorScope::One).is_empty());
        // Storey 1 is similar to nothing.
        assert!(corresponding_objects(&m, &frames(&[beam(3.5)]), FloorScope::Similar).is_empty());
        // A column of storey 3 (7 → 10.5): the columns of storeys 2 and 4, same corner.
        let col = |z0: f64| frame_at(&m, [6.0, 5.0, z0], [6.0, 5.0, z0 + 3.5]);
        let got = corresponding_objects(&m, &frames(&[col(7.0)]), FloorScope::Similar);
        assert_eq!(got.frames, [col(3.5), col(10.5)].into());
        assert!(got.joints.is_empty() && got.areas.is_empty());
        // A floor joint; the base joints belong to no storey.
        let j = |z: f64| m.joint_at([6.0, 0.0, z], 1e-6).unwrap();
        let got = corresponding_objects(&m, &ObjectSet { joints: [j(10.5)].into(), ..Default::default() }, FloorScope::Similar);
        assert_eq!(got.joints, [j(7.0), j(14.0)].into());
        assert!(corresponding_objects(&m, &ObjectSet { joints: [j(0.0)].into(), ..Default::default() }, FloorScope::All).is_empty());
        // with_corresponding keeps the originals.
        let all = with_corresponding(&m, &frames(&[beam(7.0)]), FloorScope::Similar);
        assert_eq!(all.frames.len(), 3);
    }

    #[test]
    fn same_kind_at_the_same_plan_position_only() {
        let mut m = building();
        let section = m.frames.values().next().unwrap().section;
        // A secondary beam on storey 3's floor only: no counterparts.
        let sb = m.add_frame_between([3.0, 0.0, 10.5], [3.0, 5.0, 10.5], section);
        assert!(corresponding_objects(&m, &frames(&[sb]), FloorScope::All).is_empty());
        // Drawn on storey 4 too, but shifted: still no counterpart.
        m.add_frame_between([3.5, 0.0, 14.0], [3.5, 5.0, 14.0], section);
        assert!(corresponding_objects(&m, &frames(&[sb]), FloorScope::Similar).is_empty());
        // Slabs: an area corresponds to the area on the mapped corners.
        let mat = m.materials.ids().next().unwrap();
        let shell = m.shell_sections.insert(crate::ShellSection::new("SLAB", mat, crate::ShellKind::Shell, 0.2));
        let slab = |m: &mut Model, z: f64| {
            let js: Vec<JointId> = [[0.0, 0.0], [6.0, 0.0], [6.0, 5.0], [0.0, 5.0]].iter().map(|p| m.joint_at([p[0], p[1], z], 1e-6).unwrap()).collect();
            m.add_area(js, shell)
        };
        let a7 = slab(&mut m, 7.0);
        let a14 = slab(&mut m, 14.0);
        let got = corresponding_objects(&m, &ObjectSet { areas: [a7].into(), ..Default::default() }, FloorScope::Similar);
        assert_eq!(got.areas, [a14].into(), "storey 3 has no slab");
        // A joint inside a storey keeps its relative height.
        let inner: Vec<JointId> = [5.25, 8.75, 12.25].iter().map(|&z| m.add_joint([0.0, 2.0, z])).collect();
        let got = corresponding_objects(&m, &ObjectSet { joints: [inner[1]].into(), ..Default::default() }, FloorScope::Similar);
        assert_eq!(got.joints, [inner[0], inner[2]].into());
    }
}
