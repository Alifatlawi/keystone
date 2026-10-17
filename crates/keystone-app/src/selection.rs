//! Selection in the workbench beyond single clicks: the floor scope applied to
//! selecting and assigning (ETABS "one / similar / all stories"), the group
//! brush (Assign › To group by clicking), colour by group, find by label and
//! select in a plane through three picked points.
//!
//! The geometry of box, lasso and polygon selection is in
//! `viewport::region_select`; the screen tests in `keystone_render::screen`.

use crate::state::State;
use keystone_core::edit::{FloorScope, corresponding_objects};
use keystone_core::groups::{Condition, ObjectKind, ObjectRef, ObjectSet, SelectionRule};
use keystone_core::{GroupId, Model};
use keystone_render::mesh_builder::{ColorOverride, group_override};
use keystone_session::{SelectMode, Selection};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::Arc;

/// What Select › Find by label… finds in the analysis mesh (RFEM: find FE
/// elements and FE nodes via number).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshFind {
    /// A mesh element by its number (1, 2, … over the meshed areas).
    Element,
    /// A joint the mesher made, by its number ("~12" or "12").
    Node,
}

impl MeshFind {
    pub const ALL: [MeshFind; 2] = [MeshFind::Element, MeshFind::Node];

    pub fn label(self) -> &'static str {
        match self {
            MeshFind::Element => "FE element (analysis mesh)",
            MeshFind::Node => "FE node (generated joint ~n)",
        }
    }
}

/// A mesh element or generated joint found by number, marked in the model
/// windows until the next click.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshMarker {
    /// "FE element 12 (area A3)", "~5 (area A3)".
    pub label: String,
    /// Where the arrow points: the element's centre or the node.
    pub point: [f64; 3],
    /// The element's corners (empty for a node).
    pub outline: Vec<[f64; 3]>,
}

/// A selection polygon being clicked in a model window (Select › Polygon).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PolygonDraft {
    /// The window it is drawn in.
    pub window: u32,
    /// Its corners in screen points.
    pub points: Vec<eframe::egui::Pos2>,
    /// Enter was pressed: the window closes the polygon and selects.
    pub close: bool,
}

/// The last assign targets (see [`State::assign_targets`]).
#[derive(Default)]
pub struct AssignCache(RefCell<Option<(u64, Selection)>>);

impl std::fmt::Debug for AssignCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AssignCache")
    }
}

/// The cached colours of "colour by group" (model revision and the groups left out).
#[derive(Default)]
pub struct GroupColourCache(RefCell<Option<(u64, Arc<ColorOverride>)>>);

impl std::fmt::Debug for GroupColourCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GroupColourCache")
    }
}

/// The groups coloured when colouring by group (all but the unticked ones).
pub fn coloured_groups(state: &State) -> BTreeSet<GroupId> {
    state.model.groups.ids().filter(|g| !state.display.uncoloured_groups.contains(g)).collect()
}

/// Frame and area colours while the model is coloured by group (`None` in
/// the other colour modes).
pub fn group_colours(state: &State) -> Option<Arc<ColorOverride>> {
    if state.display.color_mode != keystone_render::ColorMode::Group {
        return None;
    }
    let shown = coloured_groups(state);
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        state.model_rev.hash(&mut h);
        shown.hash(&mut h);
        h.finish()
    };
    let mut cache = state.group_colours.0.borrow_mut();
    if let Some((k, c)) = cache.as_ref() {
        if *k == key {
            return Some(c.clone());
        }
    }
    let c = Arc::new(group_override(&state.model, Some(&shown), key));
    *cache = Some((key, c.clone()));
    Some(c)
}

/// Number of objects of each kind in `objects`, for messages: "3 frames".
fn count(objects: &ObjectSet) -> String {
    objects.summary()
}

impl State {
    // ---- floor scope ---------------------------------------------------------------

    /// The objects on the other floors of the floor scope that correspond to
    /// `objects` (nothing for "this floor only" or without storeys).
    pub fn on_other_floors(&self, objects: &ObjectSet) -> ObjectSet {
        if self.floor_scope == FloorScope::One {
            return ObjectSet::default();
        }
        corresponding_objects(&self.model, objects, self.floor_scope)
    }

    /// The objects an assign command acts on: the selection with its
    /// counterparts on the floors of the floor scope (cached per model
    /// revision, scope and selection, as assign windows ask every frame).
    pub fn assign_targets(&self) -> Selection {
        let mut sel = self.selection.clone();
        if self.floor_scope == FloorScope::One || self.model.storeys.is_empty() || sel.is_empty() {
            return sel;
        }
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (self.model_rev, self.floor_scope as u8, &sel.joints, &sel.frames, &sel.areas, &sel.load_areas).hash(&mut h);
            h.finish()
        };
        if let Some((k, s)) = self.assign_cache.0.borrow().as_ref() {
            if *k == key {
                return s.clone();
            }
        }
        let more = self.on_other_floors(&sel.objects());
        sel.joints.extend(more.joints);
        sel.frames.extend(more.frames);
        sel.areas.extend(more.areas);
        sel.load_areas.extend(more.load_areas);
        *self.assign_cache.0.borrow_mut() = Some((key, sel.clone()));
        sel
    }

    /// Selects `objects` (and their counterparts on the floors of the floor
    /// scope): replacing the selection, adding to it or removing from it.
    /// Says in the status line how many counterparts came along.
    pub fn select_region_objects(&mut self, objects: &ObjectSet, openings: &BTreeSet<keystone_core::OpeningId>, mode: SelectMode) {
        let more = self.on_other_floors(objects);
        if mode == SelectMode::Replace {
            self.selection.clear();
        }
        let mode = if mode == SelectMode::Replace { SelectMode::Add } else { mode };
        let mut all = objects.clone();
        all.extend(&more);
        self.session.select_objects(&all, mode);
        match mode {
            SelectMode::Remove => self.selection.openings.retain(|o| !openings.contains(o)),
            _ => self.selection.openings.extend(openings.iter().copied()),
        }
        if !more.is_empty() {
            let verb = if mode == SelectMode::Remove { "Deselected" } else { "Selected" };
            let floors = if self.floor_scope == FloorScope::Similar { "similar floors" } else { "other floors" };
            self.status = format!("{verb} {} and {} on the {floors}", count(objects), count(&more));
        }
    }

    /// A click on object `o`: with `toggle` it changes only that object
    /// (and its counterparts on other floors), else it becomes the selection.
    pub fn click_select(&mut self, o: ObjectRef, toggle: bool) {
        let mut one = ObjectSet::default();
        one.insert(o);
        let was = self.selection.objects().contains(o);
        let mode = match (toggle, was) {
            (false, _) => SelectMode::Replace,
            (true, false) => SelectMode::Add,
            (true, true) => SelectMode::Remove,
        };
        self.select_region_objects(&one, &BTreeSet::new(), mode);
    }

    // ---- group brush -----------------------------------------------------------------

    /// Starts (or ends, with `None`) assigning to group `g` by clicking.
    pub fn set_group_brush(&mut self, g: Option<GroupId>) {
        self.group_brush = g.filter(|&g| self.model.groups.contains(g));
        self.status = match self.group_brush {
            Some(g) => format!(
                "Group brush {}: click objects or drag around them to add them to the group, Shift removes, Esc ends",
                self.model.groups.name_of(g)
            ),
            None => "Group brush ended".into(),
        };
    }

    /// The group brush applied to `objects` (and their counterparts on the
    /// floors of the floor scope): adds them to the brush's group, or removes
    /// them. One undo step.
    pub fn brush(&mut self, objects: &ObjectSet, remove: bool) {
        let Some(g) = self.group_brush.filter(|&g| self.model.groups.contains(g)) else {
            self.group_brush = None;
            return;
        };
        if objects.is_empty() {
            return;
        }
        let mut all = objects.clone();
        all.extend(&self.on_other_floors(objects));
        let r = if remove { self.session.remove_from_group(g, &all) } else { self.session.add_to_group(g, &all) };
        self.apply(r);
    }

    // ---- find, plane --------------------------------------------------------------------

    /// Selects the objects labelled `text` (see [`find_objects`]), zooms to
    /// them and marks them with an arrow. Returns how many were found.
    pub fn find_and_show(&mut self, kind: Option<ObjectKind>, text: &str) -> usize {
        let found = find_objects(&self.model, kind, text);
        self.find_mesh = None;
        if found.is_empty() {
            self.find_marker.clear();
            self.status = match kind {
                Some(k) => format!("No {} is labelled {}", k.label().to_lowercase().trim_end_matches('s'), text.trim()),
                None => format!("No object is labelled {}", text.trim()),
            };
            return 0;
        }
        self.selection.clear();
        self.session.select_objects(&found, SelectMode::Replace);
        self.find_marker = found.iter().collect();
        // A plan or elevation that does not show the objects gives way to 3D.
        let tol = self.model.merge_tolerance();
        let pts = found_points(&self.model, &found);
        if !pts.iter().all(|p| self.view.contains(&self.model.grid, *p, tol)) {
            self.view = crate::state::ViewPlane::ThreeD;
            if let Some((yaw, pitch)) = self.view.camera_angles(&self.model.grid) {
                self.camera.set_view(yaw, pitch);
            }
        }
        let sel = self.selection.clone();
        crate::panels::navigator::zoom_to(self, &sel);
        let n = found.len();
        self.status = format!("Found {}: {}", text.trim(), count(&found));
        n
    }

    /// Finds analysis mesh element or generated joint number `text` (the
    /// mesh of the results, or made from the model): selects its area,
    /// zooms to it and marks it until the next click. False when there is
    /// no such element or node.
    pub fn find_mesh_object(&mut self, kind: MeshFind, text: &str) -> bool {
        let want = text.trim();
        let number = want.trim_start_matches('~').parse::<usize>().ok().filter(|&n| n > 0);
        self.find_marker.clear();
        self.find_mesh = None;
        let mesh = match &self.results {
            Some(r) => Ok(Arc::new(r.mesh.clone())),
            None => keystone_solver::analysis_mesh(&self.model).map(Arc::new).map_err(|e| e.to_string()),
        };
        let mesh = match mesh {
            Ok(m) => m,
            Err(e) => {
                self.status = format!("The analysis mesh could not be made: {e}");
                return false;
            }
        };
        if mesh.is_empty() {
            self.status = "No area is meshed, so there are no FE elements or nodes (Assign › Area mesh…)".into();
            return false;
        }
        let Some(n) = number else {
            self.status = format!("Type the number of the {} (e.g. 12)", if kind == MeshFind::Element { "element" } else { "node" });
            return false;
        };
        let found = match kind {
            MeshFind::Element => mesh.element_by_number(n).map(|(area, e)| {
                let pts = mesh.areas[&area].element_points(e);
                let k = pts.len() as f64;
                let c = pts.iter().fold([0.0; 3], |a, p| [a[0] + p[0] / k, a[1] + p[1] / k, a[2] + p[2] / k]);
                let name = self.model.areas.get(area).map_or_else(String::new, |a| a.name.clone());
                (area, MeshMarker { label: format!("FE element {n} (area {name})"), point: c, outline: pts })
            }),
            MeshFind::Node => mesh.generated.get(n - 1).and_then(|&p| {
                let area = mesh.area_of_generated((n - 1) as u32)?;
                let name = self.model.areas.get(area).map_or_else(String::new, |a| a.name.clone());
                Some((area, MeshMarker { label: format!("~{n} (area {name})"), point: p, outline: Vec::new() }))
            }),
        };
        let Some((area, marker)) = found else {
            self.status = match kind {
                MeshFind::Element => format!("There is no FE element {n}: the mesh has {} elements", mesh.element_count()),
                MeshFind::Node => format!("There is no FE node ~{n}: the mesh made {} joints", mesh.generated.len()),
            };
            return false;
        };
        self.selection.clear();
        self.session.selection.areas.insert(area);
        let tol = self.model.merge_tolerance();
        if !self.view.contains(&self.model.grid, marker.point, tol) {
            self.view = crate::state::ViewPlane::ThreeD;
            if let Some((yaw, pitch)) = self.view.camera_angles(&self.model.grid) {
                self.camera.set_view(yaw, pitch);
            }
        }
        let sel = self.selection.clone();
        crate::panels::navigator::zoom_to(self, &sel);
        self.status = format!("Found {}", marker.label);
        self.find_mesh = Some(marker);
        true
    }

    /// Selects the objects lying in the plane through `points` (Select › In
    /// plane by three points). False when the points are on one line.
    pub fn select_in_plane(&mut self, points: [[f64; 3]; 3], mode: SelectMode) -> bool {
        let Some(rule) = plane_rule(&self.model, points) else {
            self.status = "The three points are on one line: pick points that span a plane".into();
            return false;
        };
        let objects = self.session.evaluate_rule(&rule);
        let n = objects.len();
        if mode == SelectMode::Replace {
            self.selection.clear();
        }
        self.session.select_objects(&objects, if mode == SelectMode::Replace { SelectMode::Add } else { mode });
        self.status = format!("In plane through 3 points: {}", if n == 0 { "nothing".into() } else { count(&objects) });
        true
    }
}

impl State {
    /// Selects the objects lying in the plane of the polygon `corners` and
    /// wholly within it (Select › In plane by a polygon boundary). False
    /// when the corners span no plane.
    pub fn select_in_plane_polygon(&mut self, corners: &[[f64; 3]], mode: SelectMode) -> bool {
        let Some(objects) = in_plane_polygon(&self.session, corners) else {
            self.status = "The corners span no plane: pick at least three corners around an area".into();
            return false;
        };
        let n = objects.len();
        if mode == SelectMode::Replace {
            self.selection.clear();
        }
        self.session.select_objects(&objects, if mode == SelectMode::Replace { SelectMode::Add } else { mode });
        self.status = format!("In plane by a polygon boundary: {}", if n == 0 { "nothing".into() } else { count(&objects) });
        true
    }
}

/// The objects in the plane of `corners` (within [`plane_tolerance`]) whose
/// points all lie within the polygon or on its boundary. `None` when the
/// corners span no plane.
pub fn in_plane_polygon(session: &keystone_session::Session, corners: &[[f64; 3]]) -> Option<ObjectSet> {
    use keystone_core::polygon::{PolygonPlane, boundary_distance, inside};
    let m = &session.model;
    let plane = PolygonPlane::of_polygon(corners)?;
    let poly: Vec<[f64; 2]> = corners.iter().map(|&p| plane.to2(p)).collect();
    if keystone_core::polygon::signed_area(&poly).abs() <= 1e-12 {
        return None;
    }
    let tol = plane_tolerance(m);
    let rule = SelectionRule::one(&ObjectKind::ALL, Condition::InPlane { point: plane.origin, normal: plane.n, tolerance: tol });
    let mut objects = session.evaluate_rule(&rule);
    let within = |p: [f64; 3]| {
        let q = plane.to2(p);
        inside(q, &poly) || boundary_distance(q, &poly) <= tol
    };
    let all_within = |o: ObjectRef| {
        let mut set = ObjectSet::default();
        set.insert(o);
        found_points(m, &set).into_iter().all(within)
    };
    let keep: Vec<ObjectRef> = objects.iter().filter(|&o| all_within(o)).collect();
    objects = ObjectSet::default();
    for o in keep {
        objects.insert(o);
    }
    Some(objects)
}

/// The points that locate `objects` (joints, frame ends, area corners).
pub fn found_points(m: &Model, objects: &ObjectSet) -> Vec<[f64; 3]> {
    let mut pts: Vec<[f64; 3]> = objects.joints.iter().filter_map(|&j| m.joints.get(j)).map(|j| j.position).collect();
    for &f in objects.frames.iter().filter(|&&f| m.frames.contains(f)) {
        let (a, b) = m.frame_endpoints(f);
        pts.extend([a, b]);
    }
    for &a in objects.areas.iter().filter(|&&a| m.areas.contains(a)) {
        pts.extend(m.area_points(a));
    }
    for a in objects.load_areas.iter().filter_map(|&a| m.load_areas.get(a)) {
        pts.extend(a.joints.iter().filter_map(|&j| m.joints.get(j)).map(|j| j.position));
    }
    pts
}

/// The point an arrow marks on object `o` (joint, frame middle, area or
/// floor load area centre).
pub fn marker_point(m: &Model, o: ObjectRef) -> Option<[f64; 3]> {
    let centre = |pts: Vec<[f64; 3]>| {
        (!pts.is_empty()).then(|| {
            let n = pts.len() as f64;
            let s = pts.iter().fold([0.0; 3], |a, p| [a[0] + p[0], a[1] + p[1], a[2] + p[2]]);
            [s[0] / n, s[1] / n, s[2] / n]
        })
    };
    match o {
        ObjectRef::Joint(j) => m.joints.get(j).map(|j| j.position),
        ObjectRef::Frame(f) => m.frames.contains(f).then(|| {
            if m.frame_is_curved(f) {
                return m.frame_point_at(f, 0.5 * m.frame_length(f)).0;
            }
            let (a, b) = m.frame_endpoints(f);
            [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0]
        }),
        ObjectRef::Area(a) => m.areas.contains(a).then(|| m.area_points(a)).and_then(centre),
        ObjectRef::LoadArea(a) => {
            let la = m.load_areas.get(a)?;
            centre(la.joints.iter().filter_map(|&j| m.joints.get(j)).map(|j| j.position).collect())
        }
        ObjectRef::MemberSet(_) => None,
        ObjectRef::Opening(o) => m.opening_points(o).and_then(centre),
    }
}

/// The objects labelled `text` (ignoring case and surrounding blanks; a
/// number also finds "0012" as 12), of kind `kind` or of every kind. RFEM
/// "find via number", SAP2000 labels.
pub fn find_objects(m: &Model, kind: Option<ObjectKind>, text: &str) -> ObjectSet {
    let want = text.trim();
    let mut out = ObjectSet::default();
    if want.is_empty() {
        return out;
    }
    let number = want.parse::<u64>().ok();
    let hit = |name: &str| {
        let name = name.trim();
        name.eq_ignore_ascii_case(want) || number.is_some_and(|n| name.parse::<u64>().ok() == Some(n))
    };
    let of = |k: ObjectKind| kind.is_none_or(|w| w == k);
    if of(ObjectKind::Joint) {
        out.joints = m.joints.iter().filter(|(_, j)| hit(&j.name)).map(|(id, _)| id).collect();
    }
    if of(ObjectKind::Frame) {
        out.frames = m.frames.iter().filter(|(_, f)| hit(&f.name)).map(|(id, _)| id).collect();
    }
    if of(ObjectKind::Area) {
        out.areas = m.areas.iter().filter(|(_, a)| hit(&a.name)).map(|(id, _)| id).collect();
    }
    if of(ObjectKind::LoadArea) {
        out.load_areas = m.load_areas.iter().filter(|(_, a)| hit(&a.name)).map(|(id, _)| id).collect();
    }
    out
}

/// Tolerance of "in plane by three points": the joint merge tolerance, at
/// least 1 mm (picked points snap to joints and grid points exactly).
pub fn plane_tolerance(m: &Model) -> f64 {
    m.merge_tolerance().max(1e-3)
}

/// The rule "every point within the tolerance of the plane through `p`"
/// for every object kind (`None` when the points are on one line).
pub fn plane_rule(m: &Model, p: [[f64; 3]; 3]) -> Option<SelectionRule> {
    let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
    let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    let scale = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt() * (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if !(len > 1e-9 * scale.max(1e-12)) {
        return None;
    }
    let normal = [n[0] / len, n[1] / len, n[2] / len];
    Some(SelectionRule::one(&ObjectKind::ALL, Condition::InPlane { point: p[0], normal, tolerance: plane_tolerance(m) }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::templates;

    #[test]
    fn find_by_label_and_number() {
        let mut m = templates::portal_frame_2d(2, 6.0, 2, 3.5);
        let j = m.joints.first_id().unwrap();
        let f = m.frames.first_id().unwrap();
        m.joints[j].name = "12".into();
        m.frames[f].name = "B12".into();
        let f2 = m.frames.ids().nth(1).unwrap();
        m.frames[f2].name = "0012".into();
        // Every kind: joint 12 and frame 0012 (a number), not B12.
        let got = find_objects(&m, None, " 12 ");
        assert_eq!(got.joints, [j].into());
        assert_eq!(got.frames, [f2].into());
        // One kind; a label ignoring case.
        assert_eq!(find_objects(&m, Some(ObjectKind::Frame), "b12").frames, [f].into());
        assert!(find_objects(&m, Some(ObjectKind::Joint), "b12").is_empty());
        assert!(find_objects(&m, None, "").is_empty());
        assert!(find_objects(&m, None, "nope").is_empty());
        // The marker sits at the frame's middle.
        let (a, b) = m.frame_endpoints(f);
        let mid = marker_point(&m, ObjectRef::Frame(f)).unwrap();
        assert!((mid[2] - (a[2] + b[2]) / 2.0).abs() < 1e-12);
    }

    #[test]
    fn plane_through_three_points() {
        // A 2 × 2 bay portal in the XZ plane at y = 0, plus a frame out of it.
        let mut m = templates::portal_frame_2d(2, 6.0, 2, 3.5);
        let all = m.joints.len() + m.frames.len();
        let section = m.frames.values().next().unwrap().section;
        let out = m.add_frame_between([0.0, 0.0, 3.5], [0.0, 4.0, 3.5], section);
        // Through three points of the frame's plane (not joints).
        let rule = plane_rule(&m, [[1.0, 0.0, 0.0], [5.0, 0.0, 2.0], [2.0, 0.0, 7.0]]).unwrap();
        let got = rule.evaluate(&m, &Default::default());
        assert_eq!(got.joints.len() + got.frames.len(), all);
        assert!(!got.frames.contains(&out));
        // The horizontal plane at 3.5: the beams of the first floor and the frame out of the plane.
        let rule = plane_rule(&m, [[0.0, 0.0, 3.5], [6.0, 0.0, 3.5], [0.0, 4.0, 3.5]]).unwrap();
        let got = rule.evaluate(&m, &Default::default());
        assert!(got.frames.contains(&out));
        assert!(got.frames.iter().all(|&f| {
            let (a, b) = m.frame_endpoints(f);
            (a[2] - 3.5).abs() < 1e-9 && (b[2] - 3.5).abs() < 1e-9
        }));
        // Collinear points give no plane.
        assert!(plane_rule(&m, [[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]).is_none());
    }
}
