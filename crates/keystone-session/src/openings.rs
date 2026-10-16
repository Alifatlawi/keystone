//! Polygon areas and openings: checking a drawn polygon, adding areas with
//! any number of corners and adding openings (drawn, or a rectangle or
//! circle placed in the selected areas).
//!
//! An area with more than four corners, and an area cut by an opening, must
//! be meshed for the analysis: when such an area has no mesh setting and
//! the model default is "none", these commands give it the automatic mesh
//! ([`auto_mesh`]) in the same undo step.

use crate::commands::{CommandError, CommandResult};
use crate::Session;
use keystone_core::polygon::{P2, PolygonPlane, is_simple, signed_area};
use keystone_core::{AreaId, AreaMesh, MeshMethod, Model, OpeningId, ShellSectionId};
use std::collections::BTreeSet;

/// The shape of an opening placed in an area by [`Session::add_opening_in_areas`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OpeningShape {
    /// Width along the area's first in-plane axis (global X projected on
    /// the area; global Y for walls normal to X) and height along the second.
    Rectangle { width: f64, height: f64 },
    /// A regular polygon with `sides` corners inscribed in the circle.
    Circle { diameter: f64, sides: u32 },
}

impl OpeningShape {
    /// Corners in the area's plane coordinates around `centre`.
    pub fn corners(&self, centre: P2) -> Vec<P2> {
        match *self {
            Self::Rectangle { width, height } => {
                let (w, h) = (width / 2.0, height / 2.0);
                vec![[centre[0] - w, centre[1] - h], [centre[0] + w, centre[1] - h], [centre[0] + w, centre[1] + h], [centre[0] - w, centre[1] + h]]
            }
            Self::Circle { diameter, sides } => {
                let n = sides.max(3);
                (0..n)
                    .map(|k| {
                        let a = std::f64::consts::TAU * k as f64 / n as f64;
                        [centre[0] + 0.5 * diameter * a.cos(), centre[1] + 0.5 * diameter * a.sin()]
                    })
                    .collect()
            }
        }
    }

    fn problem(&self) -> Option<String> {
        let ok = |v: f64| v > 0.0 && v.is_finite();
        match *self {
            Self::Rectangle { width, height } if !ok(width) || !ok(height) => Some("the width and height must be positive".into()),
            Self::Circle { diameter, .. } if !ok(diameter) => Some("the diameter must be positive".into()),
            Self::Circle { sides, .. } if !(3..=256).contains(&sides) => Some("a circle needs 3 to 256 sides".into()),
            _ => None,
        }
    }
}

/// The automatic mesh given to polygon areas and areas with openings: a
/// "nice" element size (1, 2 or 5 × 10ⁿ m) about a sixth of the square root
/// of the area, between 0.1 and 1 m.
pub fn auto_mesh(points: &[[f64; 3]]) -> AreaMesh {
    let a = keystone_core::polygon_area(points);
    let target = (a.sqrt() / 6.0).clamp(0.1, 1.0);
    let p = 10f64.powf(target.log10().floor());
    let size = [5.0, 2.0, 1.0].iter().map(|m| m * p).find(|&s| s <= target * 1.000_001).unwrap_or(p);
    AreaMesh::new(MeshMethod::Auto { size: size.clamp(0.1, 1.0) })
}

/// Why the polygon `points` cannot be an area or an opening (`None` when it
/// can): fewer than 3 distinct corners, not plane within the tolerance, edges
/// crossing or touching, or no area. Concave polygons are allowed.
pub fn polygon_problem(model: &Model, points: &[[f64; 3]]) -> Option<String> {
    let tol = model.merge_tolerance();
    let mut distinct: Vec<[f64; 3]> = Vec::new();
    for p in points {
        if distinct.iter().any(|q| keystone_core::distance(*p, *q) <= tol) {
            return Some("two corners are at the same point".into());
        }
        distinct.push(*p);
    }
    if points.len() < 3 {
        return Some("it needs at least 3 corners".into());
    }
    let Some(plane) = PolygonPlane::of_polygon(points) else {
        // No mean normal: on one line, or a symmetric bow tie.
        let d = |p: [f64; 3], q: [f64; 3]| [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
        let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let a = d(points[0], points[1]);
        let n = points[2..].iter().map(|&p| cross(a, d(points[0], p))).find(|n| n.iter().map(|x| x * x).sum::<f64>().sqrt() > tol * tol);
        return Some(match n {
            Some(n) => {
                let l = n.iter().map(|x| x * x).sum::<f64>().sqrt();
                let plane = PolygonPlane::with_normal(points[0], n.map(|x| x / l));
                let poly: Vec<P2> = points.iter().map(|p| plane.to2(*p)).collect();
                if is_simple(&poly, tol) { "it has no area".into() } else { "its edges cross or touch each other".into() }
            }
            None => "the corners are on one line".into(),
        });
    };
    let size = points.iter().flat_map(|a| points.iter().map(move |b| keystone_core::distance(*a, *b))).fold(0.0, f64::max);
    let off = points.iter().map(|p| plane.height(*p).abs()).fold(0.0, f64::max);
    if off > tol.max(1e-6 * size) {
        return Some(format!("the corners are not in one plane (one is {off:.3} m out of it)"));
    }
    let poly: Vec<P2> = points.iter().map(|p| plane.to2(*p)).collect();
    if !is_simple(&poly, tol) {
        return Some("its edges cross or touch each other".into());
    }
    if signed_area(&poly).abs() <= tol * tol {
        return Some("it has no area".into());
    }
    None
}

impl Session {
    /// Adds an opening with corners at `points` (joints reused or created).
    /// Areas it cuts that are not meshed get the automatic mesh. Returns the
    /// opening and the names of the areas it cuts.
    pub fn add_opening(&mut self, points: &[[f64; 3]]) -> Result<(OpeningId, Vec<String>, Option<crate::Changed>), CommandError> {
        if let Some(p) = polygon_problem(&self.model, points) {
            return Err(CommandError(format!("Opening: {p}")));
        }
        let mut probe = self.model.clone();
        let id = place_opening(&mut probe, points);
        if let Some(e) = overlap_error(&probe, id) {
            return Err(CommandError(format!("Opening: {e}")));
        }
        let cut: Vec<AreaId> = probe.opening_areas(id);
        let names: Vec<String> = cut.iter().map(|&a| probe.areas[a].name.clone()).collect();
        let meshed = unmeshed(&probe, &cut);
        let what = if names.is_empty() {
            "Added opening (it cuts no area yet)".to_string()
        } else {
            format!("Added opening in area(s) {}{}", names.join(", "), meshed_note(&meshed))
        };
        let pts = points.to_vec();
        let changed = self.edit(&what, |m| {
            let id = place_opening(m, &pts);
            for (a, mesh) in unmeshed(m, &m.opening_areas(id)) {
                m.areas[a].mesh = Some(mesh);
            }
        });
        let id = self.model.openings.ids().last().unwrap_or(id);
        Ok((id, names, changed))
    }

    /// Places an opening of `shape` in each of `areas` at its centroid
    /// moved by `offset` along the area's in-plane axes (one undo step).
    pub fn add_opening_in_areas(&mut self, areas: &BTreeSet<AreaId>, shape: OpeningShape, offset: P2) -> CommandResult {
        if areas.is_empty() {
            return Err(CommandError("Add opening: select the areas first".into()));
        }
        if let Some(p) = shape.problem() {
            return Err(CommandError(format!("Add opening: {p}")));
        }
        let mut polygons: Vec<Vec<[f64; 3]>> = Vec::new();
        for &a in areas {
            let Some(area) = self.model.areas.get(a) else { continue };
            let pts = self.model.area_points(a);
            let Some(plane) = PolygonPlane::of_polygon(&pts) else {
                return Err(CommandError(format!("Add opening: area '{}' is degenerate", area.name)));
            };
            let poly: Vec<P2> = pts.iter().map(|p| plane.to2(*p)).collect();
            let (_, c) = keystone_core::polygon::area_centroid(&poly);
            let corners: Vec<[f64; 3]> = shape.corners([c[0] + offset[0], c[1] + offset[1]]).into_iter().map(|q| plane.to3(q)).collect();
            if let Some(p) = polygon_problem(&self.model, &corners) {
                return Err(CommandError(format!("Add opening: {p}")));
            }
            let inside = corners.iter().all(|p| keystone_core::polygon::inside(plane.to2(*p), &poly));
            if !inside {
                return Err(CommandError(format!("Add opening: the opening does not fit inside area '{}'", area.name)));
            }
            polygons.push(corners);
        }
        let mut probe = self.model.clone();
        let mut ids = Vec::new();
        for p in &polygons {
            ids.push(place_opening(&mut probe, p));
        }
        if let Some(e) = ids.iter().find_map(|&id| overlap_error(&probe, id)) {
            return Err(CommandError(format!("Add opening: {e}")));
        }
        let cut: Vec<AreaId> = ids.iter().flat_map(|&id| probe.opening_areas(id)).collect::<BTreeSet<_>>().into_iter().collect();
        let meshed = unmeshed(&probe, &cut);
        let what = format!("Added {} opening(s){}", polygons.len(), meshed_note(&meshed));
        Ok(self.edit(&what, |m| {
            let ids: Vec<OpeningId> = polygons.iter().map(|p| place_opening(m, p)).collect();
            let cut: BTreeSet<AreaId> = ids.iter().flat_map(|&id| m.opening_areas(id)).collect();
            for (a, mesh) in unmeshed(m, &cut.into_iter().collect::<Vec<_>>()) {
                m.areas[a].mesh = Some(mesh);
            }
        }))
    }

    /// Deletes openings (their corner joints stay).
    pub fn delete_openings(&mut self, ids: &BTreeSet<OpeningId>) -> CommandResult {
        if ids.is_empty() {
            return Ok(None);
        }
        let changed = self.edit(&format!("Deleted {} opening(s)", ids.len()), |m| m.delete_openings(ids));
        self.selection.openings.retain(|o| !ids.contains(o));
        Ok(changed)
    }

    /// Adds an area through `points` (joints are reused or created) with the
    /// shell section `section`. Any simple plane polygon is accepted (concave
    /// too); an area with more than four corners gets the automatic mesh
    /// when neither it nor the model default is meshed.
    pub fn add_area(&mut self, points: &[[f64; 3]], section: ShellSectionId) -> CommandResult {
        if let Some(p) = polygon_problem(&self.model, points) {
            return Err(CommandError(format!("Area: {p}")));
        }
        let tol = self.model.merge_tolerance();
        let mesh = (points.len() > 4 && self.model.options.area_mesh.method.is_none()).then(|| auto_mesh(points));
        let what = match mesh {
            Some(m) => format!("Drew area ({} corners, mesh {})", points.len(), m.describe()),
            None => "Drew area".to_string(),
        };
        Ok(self.edit(&what, |m| {
            let joints = points.iter().map(|&p| m.joint_at_or_add(p, tol)).collect();
            let a = m.add_area(joints, section);
            m.areas[a].mesh = mesh;
            // An area drawn under an existing opening is cut by it.
            if !m.area_openings(a).is_empty() && m.area_mesh(a).method.is_none() {
                m.areas[a].mesh = Some(auto_mesh(points));
            }
        }))
    }
}

fn place_opening(m: &mut Model, points: &[[f64; 3]]) -> OpeningId {
    let tol = m.merge_tolerance();
    let joints = points.iter().map(|&p| m.joint_at_or_add(p, tol)).collect();
    m.add_opening(joints)
}

/// The model check's complaint about opening `id` overlapping another one.
fn overlap_error(m: &Model, id: OpeningId) -> Option<String> {
    let name = &m.openings[id].name;
    m.validate().into_iter().map(|i| i.message).find(|e| e.contains(&format!("'{name}'")) && e.contains("overlap"))
}

/// The areas among `areas` that are not meshed, with the mesh they get.
fn unmeshed(m: &Model, areas: &[AreaId]) -> Vec<(AreaId, AreaMesh)> {
    areas.iter().filter(|&&a| m.area_mesh(a).method.is_none()).map(|&a| (a, auto_mesh(&m.area_points(a)))).collect()
}

fn meshed_note(meshed: &[(AreaId, AreaMesh)]) -> String {
    if meshed.is_empty() { String::new() } else { format!("; {} area(s) given the automatic mesh", meshed.len()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::{Material, ShellKind, ShellSection};

    fn session() -> (Session, ShellSectionId) {
        let mut m = Model::new("t");
        let mat = m.materials.insert(Material::concrete("C", 30e6));
        let ss = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, 0.2));
        (Session::new(m), ss)
    }

    #[test]
    fn polygon_areas_and_openings_are_checked_and_meshed() {
        let (mut s, ss) = session();
        // A bow tie and a non-plane polygon are refused.
        assert!(s.add_area(&[[0.0, 0.0, 0.0], [2.0, 2.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]], ss).is_err());
        assert!(s.add_area(&[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.5], [0.0, 2.0, 0.0]], ss).is_err());
        // An L-shape (6 corners) gets the automatic mesh.
        let l = [[0.0, 0.0, 0.0], [6.0, 0.0, 0.0], [6.0, 3.0, 0.0], [3.0, 3.0, 0.0], [3.0, 6.0, 0.0], [0.0, 6.0, 0.0]];
        s.add_area(&l, ss).unwrap();
        let a = s.model.areas.first_id().unwrap();
        assert_eq!(s.model.areas[a].mesh, Some(AreaMesh::new(MeshMethod::Auto { size: 0.5 })));
        // A quadrilateral stays unmeshed; an opening in it meshes it.
        s.add_area(&[[10.0, 0.0, 0.0], [14.0, 0.0, 0.0], [14.0, 3.0, 0.0], [10.0, 3.0, 0.0]], ss).unwrap();
        let q = s.model.areas.ids().last().unwrap();
        assert!(s.model.areas[q].mesh.is_none());
        let sel = BTreeSet::from([q]);
        s.add_opening_in_areas(&sel, OpeningShape::Rectangle { width: 1.0, height: 0.5 }, [0.0, 0.0]).unwrap();
        assert!(s.model.areas[q].mesh.is_some());
        assert!((s.model.area_net(q).unwrap().net() - 11.5).abs() < 1e-12);
        // Too big for the area.
        assert!(s.add_opening_in_areas(&sel, OpeningShape::Circle { diameter: 5.0, sides: 16 }, [0.0, 0.0]).is_err());
        // Overlapping the first opening.
        let e = s.add_opening(&[[11.8, 1.3, 0.0], [12.8, 1.3, 0.0], [12.8, 2.0, 0.0]]).unwrap_err();
        assert!(e.0.contains("overlap"), "{e:?}");
        // A drawn opening across the notch of the L.
        let (o, cut, _) = s.add_opening(&[[2.0, 2.0, 0.0], [4.0, 2.0, 0.0], [4.0, 4.0, 0.0], [2.0, 4.0, 0.0]]).unwrap();
        assert_eq!(cut, vec![s.model.areas[a].name.clone()]);
        assert!((s.model.area_net(a).unwrap().openings - 3.0).abs() < 1e-12);
        s.delete_openings(&BTreeSet::from([o])).unwrap();
        assert_eq!(s.model.openings.len(), 1);
        assert!(s.undo().is_some());
        assert_eq!(s.model.openings.len(), 2);
        assert_eq!(auto_mesh(&l).describe(), "auto, max 0.5 m");
    }
}
