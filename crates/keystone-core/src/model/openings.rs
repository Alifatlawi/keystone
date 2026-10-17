//! Openings: holes cut out of the area objects they overlap.
//!
//! An [`Opening`] is a closed, plane polygon of joints (like RFEM's
//! openings, which are closed chains of lines). It is an object of its own,
//! not a property of one area: it subtracts from every area that lies in its
//! plane and overlaps it, so one opening may cut several neighbouring areas
//! (a stair well across a beam line) and areas keep their corners when
//! openings are added, moved or removed. Which areas an opening cuts is
//! derived from the geometry every time ([`Model::opening_areas`]).
//!
//! The analysis-time mesher treats openings as holes (their edges are
//! constrained, no element lies inside), so area loads, self weight and mass
//! of the elements leave the openings out, and frames along an opening's
//! edges connect to the slab through the shared mesh nodes. An area cut by an
//! opening must therefore be meshed (the model check reports it otherwise).
//! Floor load areas overlapping an opening distribute only the remaining
//! area (with a warning).

use crate::polygon::{P2, PolygonPlane, is_simple, overlap_moments, signed_area};
use crate::ids::*;
use crate::model::Model;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// An opening: corners in order around its perimeter (at least three, in
/// one plane).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Opening {
    pub name: String,
    pub joints: Vec<JointId>,
}

impl Named for Opening {
    fn name(&self) -> &str {
        &self.name
    }
}

/// The area of an area object without its openings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NetArea {
    /// Area of the polygon of corners, m².
    pub gross: f64,
    /// The part covered by openings, m².
    pub openings: f64,
    /// Centroid of what remains (of the polygon when nothing remains).
    pub centroid: [f64; 3],
}

impl NetArea {
    pub fn net(&self) -> f64 {
        (self.gross - self.openings).max(0.0)
    }
}

/// Size tolerance for planes: the merge tolerance or a millionth of the size.
fn plane_tolerance(tol: f64, pts: &[[f64; 3]]) -> f64 {
    let mut size: f64 = 0.0;
    for p in pts {
        for q in pts {
            size = size.max(crate::model::distance(*p, *q));
        }
    }
    tol.max(1e-6 * size)
}

impl Model {
    /// Adds an opening (no check of its geometry; see [`Model::validate`]).
    pub fn add_opening(&mut self, joints: Vec<JointId>) -> OpeningId {
        let name = self.openings.next_numeric_name();
        self.openings.insert(Opening { name, joints })
    }

    /// Deletes openings (their joints stay) and takes them out of their groups.
    pub fn delete_openings(&mut self, ids: &BTreeSet<OpeningId>) {
        if ids.is_empty() {
            return;
        }
        for id in ids {
            self.openings.remove(*id);
        }
        self.drop_opening_loads(ids);
        self.prune_groups();
    }

    /// Corner positions of opening `id` (`None` when a joint is missing).
    pub fn opening_points(&self, id: OpeningId) -> Option<Vec<[f64; 3]>> {
        self.openings.get(id)?.joints.iter().map(|&j| self.joints.get(j).map(|x| x.position)).collect()
    }

    /// The openings cutting area `id` with their overlap with it (m²): the
    /// openings whose corners all lie in the area's plane and which overlap
    /// its polygon.
    pub fn area_openings(&self, id: AreaId) -> Vec<(OpeningId, f64)> {
        if self.openings.is_empty() {
            return Vec::new();
        }
        let Some(area) = self.areas.get(id) else { return Vec::new() };
        if area.joints.iter().any(|&j| !self.joints.contains(j)) {
            return Vec::new();
        }
        self.openings_in_polygon(&self.area_outline(id))
    }

    /// The openings lying in the plane of the polygon `pts` and overlapping
    /// it, with the overlap (m²).
    pub fn openings_in_polygon(&self, pts: &[[f64; 3]]) -> Vec<(OpeningId, f64)> {
        let Some(plane) = PolygonPlane::of_polygon(pts) else { return Vec::new() };
        let tol = self.merge_tolerance();
        let ptol = plane_tolerance(tol, pts);
        let poly: Vec<P2> = pts.iter().map(|&p| plane.to2(p)).collect();
        let (lo, hi) = bounds2(&poly);
        let mut out = Vec::new();
        for (oid, _) in self.openings.iter() {
            let Some(op) = self.opening_points(oid) else { continue };
            if op.len() < 3 || op.iter().any(|&p| plane.height(p).abs() > ptol) {
                continue;
            }
            let o2: Vec<P2> = op.iter().map(|&p| plane.to2(p)).collect();
            let (olo, ohi) = bounds2(&o2);
            if olo[0] > hi[0] + tol || olo[1] > hi[1] + tol || ohi[0] < lo[0] - tol || ohi[1] < lo[1] - tol {
                continue;
            }
            let (a, _, _) = overlap_moments(&poly, &o2, tol);
            if a > 1e-9 * signed_area(&o2).abs().min(signed_area(&poly).abs()) && a > tol * tol {
                out.push((oid, a));
            }
        }
        out
    }

    /// The areas opening `id` cuts.
    pub fn opening_areas(&self, id: OpeningId) -> Vec<AreaId> {
        let Some(op) = self.opening_points(id) else { return Vec::new() };
        if op.len() < 3 {
            return Vec::new();
        }
        let tol = self.merge_tolerance();
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in &op {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k] - tol);
                hi[k] = hi[k].max(p[k] + tol);
            }
        }
        self.areas
            .iter()
            .filter(|(_, a)| {
                // Quick rejection by bounding boxes.
                let pts: Vec<[f64; 3]> = a.joints.iter().filter_map(|&j| self.joints.get(j)).map(|j| j.position).collect();
                (0..3).all(|k| pts.iter().any(|p| p[k] >= lo[k]) && pts.iter().any(|p| p[k] <= hi[k]))
            })
            .map(|(aid, _)| aid)
            .filter(|&aid| self.area_openings(aid).iter().any(|(o, _)| *o == id))
            .collect()
    }

    /// Gross and net area of area `id` and the centroid of the net area
    /// (openings overlapping one another are not allowed by the model check,
    /// so their overlaps simply add up).
    pub fn area_net(&self, id: AreaId) -> Option<NetArea> {
        let area = self.areas.get(id)?;
        let mut pts: Vec<[f64; 3]> = area.joints.iter().map(|&j| self.joints.get(j).map(|x| x.position)).collect::<Option<_>>()?;
        if area.is_curved() {
            pts = self.area_outline(id);
        }
        let plane = PolygonPlane::of_polygon(&pts)?;
        let poly: Vec<P2> = pts.iter().map(|&p| plane.to2(p)).collect();
        let (g, c) = crate::polygon::area_centroid(&poly);
        let gross = g.abs();
        let (mut sx, mut sy) = (c[0] * gross, c[1] * gross);
        let mut openings = 0.0;
        if !self.openings.is_empty() {
            let tol = self.merge_tolerance();
            for (oid, _) in self.area_openings(id) {
                let Some(op) = self.opening_points(oid) else { continue };
                let o2: Vec<P2> = op.iter().map(|&p| plane.to2(p)).collect();
                let (a, mx, my) = overlap_moments(&poly, &o2, tol);
                openings += a;
                sx -= mx;
                sy -= my;
            }
        }
        let net = gross - openings;
        let centroid = if net > 1e-12 * gross { plane.to3([sx / net, sy / net]) } else { plane.to3(c) };
        Some(NetArea { gross, openings, centroid })
    }

    /// The area of area `id` as displayed: the polygon's area, less the
    /// openings that cut it.
    pub fn area_size(&self, id: AreaId) -> f64 {
        if !self.openings.is_empty() || self.areas.get(id).is_some_and(|a| a.is_curved()) {
            if let Some(net) = self.area_net(id).filter(|n| n.openings > 0.0) {
                return net.net();
            }
        }
        crate::model::polygon_area(&self.area_outline(id))
    }

    /// Gives every unmeshed area that an opening cuts the automatic mesh
    /// ([`auto_mesh`]); an area with an opening must be meshed. Returns how
    /// many areas were given a mesh.
    pub fn mesh_cut_areas(&mut self) -> usize {
        if self.openings.is_empty() {
            return 0;
        }
        let todo: Vec<AreaId> =
            self.areas.ids().filter(|&a| self.area_mesh(a).method.is_none() && !self.area_openings(a).is_empty()).collect();
        for &a in &todo {
            let mesh = auto_mesh(&self.area_points(a));
            self.areas[a].mesh = Some(mesh);
        }
        todo.len()
    }

    /// The other openings that opening `id` overlaps (in its plane, by more
    /// than the tolerance): the model check refuses such pairs.
    pub fn opening_overlaps(&self, id: OpeningId) -> Vec<OpeningId> {
        let Some(a) = self.opening_points(id).filter(|p| p.len() >= 3) else { return Vec::new() };
        let Some(pa) = PolygonPlane::of_polygon(&a) else { return Vec::new() };
        let tol = self.merge_tolerance();
        let ptol = plane_tolerance(tol, &a);
        let a2: Vec<P2> = a.iter().map(|&p| pa.to2(p)).collect();
        let (lo, hi) = bounds2(&a2);
        let mut out = Vec::new();
        for (ob, _) in self.openings.iter().filter(|(ob, _)| *ob != id) {
            let Some(b) = self.opening_points(ob).filter(|p| p.len() >= 3) else { continue };
            if b.iter().any(|&p| pa.height(p).abs() > ptol) {
                continue;
            }
            let b2: Vec<P2> = b.iter().map(|&p| pa.to2(p)).collect();
            let (blo, bhi) = bounds2(&b2);
            if blo[0] > hi[0] || blo[1] > hi[1] || bhi[0] < lo[0] || bhi[1] < lo[1] {
                continue;
            }
            let (ov, _, _) = overlap_moments(&a2, &b2, tol);
            if ov > tol * tol && ov > 1e-9 * signed_area(&a2).abs().min(signed_area(&b2).abs()) {
                out.push(ob);
            }
        }
        out
    }

    /// Problems with the openings (for [`Model::validate`]).
    pub(crate) fn opening_problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let tol = self.merge_tolerance();
        let mut planes: Vec<(OpeningId, PolygonPlane, Vec<[f64; 3]>)> = Vec::new();
        for (oid, o) in self.openings.iter() {
            let n = &o.name;
            let distinct: BTreeSet<JointId> = o.joints.iter().copied().collect();
            if distinct.len() < 3 || distinct.len() != o.joints.len() {
                out.push(format!("opening '{n}' needs at least three different corner joints"));
                continue;
            }
            let Some(pts) = self.opening_points(oid) else {
                out.push(format!("opening '{n}' references a missing joint"));
                continue;
            };
            let Some(plane) = PolygonPlane::of_polygon(&pts) else {
                out.push(format!("opening '{n}' is degenerate (zero area)"));
                continue;
            };
            let ptol = plane_tolerance(tol, &pts);
            let off = pts.iter().map(|&p| plane.height(p).abs()).fold(0.0, f64::max);
            if off > ptol {
                out.push(format!("opening '{n}' is not plane (a corner is {off:.3} m out of its plane)"));
                continue;
            }
            let poly: Vec<P2> = pts.iter().map(|&p| plane.to2(p)).collect();
            if !is_simple(&poly, tol) {
                out.push(format!("opening '{n}': its edges cross or touch (not a simple polygon)"));
                continue;
            }
            planes.push((oid, plane, pts));
        }
        // Areas cut by openings must be meshed and must keep some area.
        for (aid, a) in self.areas.iter() {
            let cuts = self.area_openings(aid);
            if cuts.is_empty() {
                continue;
            }
            let names = cuts.iter().map(|(o, _)| self.openings[*o].name.as_str()).collect::<Vec<_>>().join(", ");
            if self.area_mesh(aid).method.is_none() {
                out.push(format!("area '{}' is cut by opening(s) {names}: it must be meshed (Assign > Area mesh)", a.name));
            }
            if let Some(net) = self.area_net(aid) {
                if net.net() <= 1e-6 * net.gross {
                    out.push(format!("area '{}' is covered completely by opening(s) {names}", a.name));
                }
            }
        }
        // Openings may not overlap one another.
        for (i, (oa, pa, a)) in planes.iter().enumerate() {
            for (ob, _, b) in &planes[i + 1..] {
                let ptol = plane_tolerance(tol, a);
                if b.iter().any(|&p| pa.height(p).abs() > ptol) {
                    continue;
                }
                let a2: Vec<P2> = a.iter().map(|&p| pa.to2(p)).collect();
                let b2: Vec<P2> = b.iter().map(|&p| pa.to2(p)).collect();
                let (lo, hi) = bounds2(&a2);
                let (blo, bhi) = bounds2(&b2);
                if blo[0] > hi[0] || blo[1] > hi[1] || bhi[0] < lo[0] || bhi[1] < lo[1] {
                    continue;
                }
                let (ov, _, _) = overlap_moments(&a2, &b2, tol);
                if ov > tol * tol && ov > 1e-9 * signed_area(&a2).abs().min(signed_area(&b2).abs()) {
                    out.push(format!(
                        "openings '{}' and '{}' overlap: join them into one opening",
                        self.openings[*oa].name, self.openings[*ob].name
                    ));
                }
            }
        }
        out
    }

    /// Warnings about openings: openings that cut no area.
    pub(crate) fn opening_warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        let cut: BTreeSet<OpeningId> = self.areas.ids().flat_map(|a| self.area_openings(a).into_iter().map(|x| x.0)).collect();
        for (oid, o) in self.openings.iter() {
            if !cut.contains(&oid) && self.opening_points(oid).is_some_and(|p| p.len() >= 3) {
                out.push(format!("opening '{}' does not cut any area (it lies outside every area or not in their plane)", o.name));
            }
        }
        out
    }
}

/// The automatic mesh given to polygon areas and areas with openings: a
/// "nice" element size (1, 2 or 5 × 10ⁿ m) about a sixth of the square root
/// of the area, between 0.1 and 1 m.
pub fn auto_mesh(points: &[[f64; 3]]) -> crate::model::AreaMesh {
    let a = crate::model::polygon_area(points);
    let target = (a.sqrt() / 6.0).clamp(0.1, 1.0);
    let p = 10f64.powf(target.log10().floor());
    let size = [5.0, 2.0, 1.0].iter().map(|m| m * p).find(|&s| s <= target * 1.000_001).unwrap_or(p);
    crate::model::AreaMesh::new(crate::model::MeshMethod::Auto { size: size.clamp(0.1, 1.0) })
}

fn bounds2(p: &[P2]) -> (P2, P2) {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for q in p {
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AreaMesh, Material, MeshMethod, Severity, ShellKind, ShellSection};

    fn slab() -> (Model, AreaId) {
        let mut m = Model::new("t");
        let mat = m.materials.insert(Material::concrete("C", 30e6));
        let ss = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, 0.2));
        let js = [[0.0, 0.0, 3.0], [6.0, 0.0, 3.0], [6.0, 4.0, 3.0], [0.0, 4.0, 3.0]].iter().map(|&p| m.add_joint(p)).collect();
        let a = m.add_area(js, ss);
        (m, a)
    }

    fn add_rect(m: &mut Model, x0: f64, y0: f64, x1: f64, y1: f64, z: f64) -> OpeningId {
        let js = [[x0, y0, z], [x1, y0, z], [x1, y1, z], [x0, y1, z]].iter().map(|&p| m.add_joint(p)).collect();
        m.add_opening(js)
    }

    #[test]
    fn openings_cut_the_areas_they_overlap_and_reduce_their_area() {
        let (mut m, a) = slab();
        let o = add_rect(&mut m, 2.0, 1.0, 3.0, 3.0, 3.0);
        assert_eq!(m.area_openings(a).len(), 1);
        assert_eq!(m.opening_areas(o), vec![a]);
        let net = m.area_net(a).unwrap();
        assert!((net.gross - 24.0).abs() < 1e-12 && (net.openings - 2.0).abs() < 1e-12 && (net.net() - 22.0).abs() < 1e-12);
        // Centroid of the remaining area: (24·3 − 2·2.5) / 22 in x, 2 in y.
        assert!((net.centroid[0] - (72.0 - 5.0) / 22.0).abs() < 1e-12 && (net.centroid[1] - 2.0).abs() < 1e-12);
        // Not in the plane: does not cut.
        let far = add_rect(&mut m, 2.0, 1.0, 3.0, 3.0, 6.0);
        assert!(m.opening_areas(far).is_empty());
        let errors = |m: &Model| m.validate().into_iter().filter(|i| i.severity == Severity::Error).map(|i| i.message).collect::<Vec<_>>();
        let e = errors(&m);
        assert!(e.iter().any(|x| x.contains("must be meshed")), "{e:?}");
        m.areas[a].mesh = Some(AreaMesh::new(MeshMethod::MaxSize { size: 0.5 }));
        assert!(errors(&m).is_empty(), "{:?}", errors(&m));
        assert!(m.validate().iter().any(|i| i.severity == Severity::Warning && i.message.contains("does not cut any area")));
        // Overlapping openings are an error.
        add_rect(&mut m, 2.5, 2.0, 4.0, 3.5, 3.0);
        assert!(errors(&m).iter().any(|x| x.contains("overlap")));
        // Files without openings do not mention them; with them they round-trip.
        let back: Model = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(back, m);
        let (plain, _) = slab();
        assert!(!serde_json::to_string(&plain).unwrap().contains("openings"));
    }

    #[test]
    fn an_opening_across_two_areas_cuts_both() {
        let (mut m, a) = slab();
        let ss = m.areas[a].section;
        let js = [[6.0, 0.0, 3.0], [10.0, 0.0, 3.0], [10.0, 4.0, 3.0], [6.0, 4.0, 3.0]].iter().map(|&p| m.joint_at_or_add(p, 1e-6)).collect();
        let b = m.add_area(js, ss);
        let o = add_rect(&mut m, 5.0, 1.0, 7.0, 2.0, 3.0);
        assert_eq!(m.opening_areas(o), vec![a, b]);
        assert!((m.area_net(a).unwrap().openings - 1.0).abs() < 1e-12);
        assert!((m.area_net(b).unwrap().openings - 1.0).abs() < 1e-12);
        // Deleting a corner joint deletes the opening.
        let j = m.openings[o].joints[0];
        m.delete_joints(&BTreeSet::from([j]));
        assert!(m.openings.is_empty());
    }
}
