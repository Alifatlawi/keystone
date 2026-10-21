//! View management of the model windows: partial views (a visibility mask of
//! hidden objects), clipping (up to three axis-aligned planes and a section
//! box) and saved views.
//!
//! Each model window has its own [`Visibility`] and [`ClipState`]; like the
//! view plane and camera they are checked out into [`State`] for the active
//! window (`state.visibility`, `state.clip`). The GPU view hides instances
//! flagged hidden and discards fragments outside the clip region; the painter
//! overlays, labels, picking and box selection use the same tests through
//! [`ViewFilter`].
//!
//! Saved views live in `state.saved_views`; with the guide lines and the work
//! plane they are saved in the model file's workspace section ([`file`]) and
//! restored when the model is opened.

use crate::viewport::camera::{Camera, Ray};
use crate::state::{DisplayMode, DisplayOptions, ResultView, Selection, State, ViewPlane, next_revision};
use glam::DVec3;
use keystone_core::{AreaId, FrameId, JointId, Model, ResultSource};
use std::collections::BTreeSet;

pub mod angles;
pub(crate) mod file;
pub(crate) mod ui;

/// Slack of the clip tests (metres), so objects lying on a clip plane stay visible.
pub const CLIP_EPS: f64 = 1e-6;

// ---- visibility ---------------------------------------------------------------------

/// Objects hidden in one model window. Empty: everything is shown.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Visibility {
    joints: BTreeSet<JointId>,
    frames: BTreeSet<FrameId>,
    areas: BTreeSet<AreaId>,
    /// New with every change (cache key); 0 for the initial, empty mask.
    rev: u64,
}

/// Objects of a model chosen by a "show only" command.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ObjectSet {
    pub joints: BTreeSet<JointId>,
    pub frames: BTreeSet<FrameId>,
    pub areas: BTreeSet<AreaId>,
}

impl ObjectSet {
    pub fn is_empty(&self) -> bool {
        self.joints.is_empty() && self.frames.is_empty() && self.areas.is_empty()
    }

    fn from_selection(sel: &Selection) -> Self {
        Self { joints: sel.joints.clone(), frames: sel.frames.clone(), areas: sel.areas.clone() }
    }

    /// The joints, frames (member sets as their frames) and areas of a group
    /// or rule result (floor load areas have no partial view).
    pub fn from_objects(model: &Model, o: &keystone_core::groups::ObjectSet) -> Self {
        Self { joints: o.joints.clone(), frames: o.frames_with_sets(model), areas: o.areas.clone() }
    }
}

impl Visibility {
    /// Identifies the contents (equal revisions mean equal masks).
    pub fn rev(&self) -> u64 {
        self.rev
    }

    pub fn is_empty(&self) -> bool {
        self.joints.is_empty() && self.frames.is_empty() && self.areas.is_empty()
    }

    /// Number of hidden joints, frames and areas.
    pub fn hidden_counts(&self) -> (usize, usize, usize) {
        (self.joints.len(), self.frames.len(), self.areas.len())
    }

    pub fn joint_visible(&self, id: JointId) -> bool {
        !self.joints.contains(&id)
    }

    pub fn frame_visible(&self, id: FrameId) -> bool {
        !self.frames.contains(&id)
    }

    /// The hidden frames and areas, for the renderer.
    pub fn mask(&self) -> keystone_render::VisibilityMask<'_> {
        keystone_render::VisibilityMask { hidden_frames: &self.frames, hidden_areas: &self.areas, rev: self.rev }
    }

    pub fn area_visible(&self, id: AreaId) -> bool {
        !self.areas.contains(&id)
    }

    fn touch(&mut self) {
        self.rev = next_revision();
    }

    /// Shows every object.
    pub fn show_all(&mut self) {
        if !self.is_empty() {
            self.joints.clear();
            self.frames.clear();
            self.areas.clear();
            self.touch();
        }
    }

    /// Shows only `keep`: its frames and areas, its joints and the joints those
    /// frames and areas connect.
    pub fn show_only(&mut self, model: &Model, keep: &ObjectSet) {
        let mut joints = keep.joints.clone();
        for &f in &keep.frames {
            if let Some(fr) = model.frames.get(f) {
                joints.extend([fr.joint_i, fr.joint_j]);
            }
        }
        for &a in &keep.areas {
            if let Some(ar) = model.areas.get(a) {
                joints.extend(ar.joints.iter().copied());
            }
        }
        self.joints = model.joints.ids().filter(|j| !joints.contains(j)).collect();
        self.frames = model.frames.ids().filter(|f| !keep.frames.contains(f)).collect();
        self.areas = model.areas.ids().filter(|a| !keep.areas.contains(a)).collect();
        self.touch();
    }

    /// Also hides the frames and areas outside `keep` (the window's hidden
    /// objects stay hidden), with `key` as the revision: the GPU view of an
    /// elevation along a rotated grid line, whose plane is not one the
    /// renderer filters by.
    pub fn hiding_outside(&self, model: &Model, keep: &ObjectSet, key: u64) -> Self {
        let mut v = self.clone();
        v.frames.extend(model.frames.ids().filter(|f| !keep.frames.contains(f)));
        v.areas.extend(model.areas.ids().filter(|a| !keep.areas.contains(a)));
        v.rev = key;
        v
    }

    /// Shows only the selected objects.
    pub fn show_only_selection(&mut self, model: &Model, sel: &Selection) {
        self.show_only(model, &ObjectSet::from_selection(sel));
    }

    /// Hides the selected objects, and joints left without a visible frame or area.
    pub fn hide_selection(&mut self, model: &Model, sel: &Selection) {
        self.hide(model, &ObjectSet::from_selection(sel));
    }

    /// Shows `set` again (with the joints of its frames and areas), keeping
    /// the other hidden objects hidden.
    pub fn reveal(&mut self, model: &Model, set: &ObjectSet) {
        if self.is_empty() {
            return;
        }
        let mut joints = set.joints.clone();
        for f in set.frames.iter().filter_map(|&f| model.frames.get(f)) {
            joints.extend([f.joint_i, f.joint_j]);
        }
        for a in set.areas.iter().filter_map(|&a| model.areas.get(a)) {
            joints.extend(a.joints.iter().copied());
        }
        self.joints.retain(|j| !joints.contains(j));
        self.frames.retain(|f| !set.frames.contains(f));
        self.areas.retain(|a| !set.areas.contains(a));
        self.touch();
    }

    /// Hides `set`, and joints left without a visible frame or area.
    pub fn hide(&mut self, model: &Model, sel: &ObjectSet) {
        self.frames.extend(sel.frames.iter().copied());
        self.areas.extend(sel.areas.iter().copied());
        self.joints.extend(sel.joints.iter().copied());
        let mut connected: BTreeSet<JointId> = BTreeSet::new();
        let mut shown: BTreeSet<JointId> = BTreeSet::new();
        for (id, f) in model.frames.iter() {
            connected.extend([f.joint_i, f.joint_j]);
            if self.frame_visible(id) {
                shown.extend([f.joint_i, f.joint_j]);
            }
        }
        for (id, a) in model.areas.iter() {
            connected.extend(a.joints.iter().copied());
            if self.area_visible(id) {
                shown.extend(a.joints.iter().copied());
            }
        }
        self.joints.extend(connected.difference(&shown).copied());
        self.touch();
    }
}

/// Points of a frame or area.
fn object_points(model: &Model, o: Obj) -> Vec<[f64; 3]> {
    match o {
        Obj::Frame(f) => {
            let (a, b) = model.frame_endpoints(f);
            vec![a, b]
        }
        Obj::Area(a) => model.area_points(a),
    }
}

#[derive(Clone, Copy)]
enum Obj {
    Frame(FrameId),
    Area(AreaId),
}

/// Objects all of whose points satisfy `inside`.
fn objects_where(model: &Model, inside: impl Fn([f64; 3]) -> bool) -> ObjectSet {
    let all = |o| object_points(model, o).iter().all(|p| inside(*p));
    ObjectSet {
        joints: model.joints.iter().filter(|(_, j)| inside(j.position)).map(|(id, _)| id).collect(),
        frames: model.frames.ids().filter(|&f| all(Obj::Frame(f))).collect(),
        areas: model.areas.ids().filter(|&a| all(Obj::Area(a))).collect(),
    }
}

/// The storeys "Show only storey" offers, as (name, bottom, top): the base
/// level first, then the model's storeys (Define › Storeys…) or, without
/// them, one storey per Z grid line.
pub fn storey_ranges(model: &Model) -> Vec<(String, f64, f64)> {
    let storeys = model.storeys_bottom_up();
    if let (Some(base), false) = (model.storey_base(), storeys.is_empty()) {
        let mut v = vec![("Base".to_string(), base, base)];
        v.extend(storeys.into_iter().map(|(_, s)| (s.name.clone(), s.bottom(), s.elevation)));
        return v;
    }
    let z = &model.grid.z;
    (0..z.len()).map(|k| if k == 0 { ("Base".to_string(), z[0], z[0]) } else { (format!("Storey {k}"), z[k - 1], z[k]) }).collect()
}

/// Storey `k` of [`storey_ranges`]: the floor at its top with the columns and
/// walls below it down to its bottom (entry 0 is the base level only).
pub fn storey_objects(model: &Model, k: usize) -> ObjectSet {
    let tol = model.merge_tolerance();
    let Some((_, bottom, top)) = storey_ranges(model).get(k).cloned() else { return ObjectSet::default() };
    let mut set = objects_where(model, |p| p[2] >= bottom - tol && p[2] <= top + tol);
    // Keep only objects that reach the storey's level (not the floor below).
    let reaches_top = |pts: Vec<[f64; 3]>| pts.iter().any(|p| (p[2] - top).abs() <= tol);
    set.frames.retain(|&f| reaches_top(object_points(model, Obj::Frame(f))));
    set.areas.retain(|&a| reaches_top(object_points(model, Obj::Area(a))));
    set.joints.retain(|&j| (model.joints[j].position[2] - top).abs() <= tol);
    set
}

/// Objects lying in the plane of a plan or elevation view.
pub fn plane_objects(model: &Model, view: ViewPlane) -> ObjectSet {
    let tol = model.merge_tolerance();
    match view.plane(&model.grid) {
        None => ObjectSet::default(),
        Some(_) => objects_where(model, |p| view.contains(&model.grid, p, tol)),
    }
}

/// Menu text of storey `k`, e.g. "Storey 2  (Z = 3.5 .. 7 m)".
pub fn storey_label(model: &Model, k: usize) -> String {
    let u = model.display_units;
    let f = |v: f64| crate::util::fmt_num(u.to_display(keystone_core::Quantity::Length, v));
    let len = u.length.label();
    let Some((name, bottom, top)) = storey_ranges(model).get(k).cloned() else { return String::new() };
    if k == 0 {
        format!("{name}  (Z = {} {len})", f(top))
    } else {
        format!("{name}  (Z = {} .. {} {len})", f(bottom), f(top))
    }
}

// ---- clipping -----------------------------------------------------------------------

/// An axis-aligned clip plane: keeps `p[axis] <= value` (or `>=` with `keep_above`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipPlane {
    pub enabled: bool,
    /// 0 = X, 1 = Y, 2 = Z.
    pub axis: usize,
    pub value: f64,
    pub keep_above: bool,
}

impl Default for ClipPlane {
    fn default() -> Self {
        Self { enabled: false, axis: 2, value: 0.0, keep_above: false }
    }
}

/// A section box: only what lies inside `min..max` is shown.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SectionBox {
    pub enabled: bool,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl SectionBox {
    /// The box around `points` grown by `pad` on every side; `None` without points.
    pub fn around(points: impl IntoIterator<Item = [f64; 3]>, pad: f64) -> Option<Self> {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        let mut any = false;
        for p in points {
            any = true;
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        any.then(|| Self { enabled: true, min: lo.map(|v| v - pad), max: hi.map(|v| v + pad) })
    }

    pub fn contains(&self, p: [f64; 3]) -> bool {
        (0..3).all(|k| p[k] >= self.min[k] - CLIP_EPS && p[k] <= self.max[k] + CLIP_EPS)
    }

    /// The twelve edges of the box.
    pub fn edges(&self) -> Vec<([f64; 3], [f64; 3])> {
        let c = |i: usize| {
            [
                if i & 1 == 0 { self.min[0] } else { self.max[0] },
                if i & 2 == 0 { self.min[1] } else { self.max[1] },
                if i & 4 == 0 { self.min[2] } else { self.max[2] },
            ]
        };
        let mut out = Vec::with_capacity(12);
        for i in 0..8usize {
            for bit in [1, 2, 4] {
                if i & bit == 0 {
                    out.push((c(i), c(i | bit)));
                }
            }
        }
        out
    }
}

/// A half-space `sign * p[axis] <= limit`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HalfSpace {
    pub axis: usize,
    pub sign: f64,
    pub limit: f64,
}

impl HalfSpace {
    /// Signed distance outside the half-space (negative or zero inside).
    fn excess(&self, p: [f64; 3]) -> f64 {
        self.sign * p[self.axis] - self.limit
    }
}

/// Clipping of one model window.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ClipState {
    pub planes: [ClipPlane; 3],
    pub section_box: SectionBox,
}

impl ClipState {
    pub fn is_active(&self) -> bool {
        self.section_box.enabled || self.planes.iter().any(|p| p.enabled)
    }

    /// The region as half-spaces (empty when nothing clips).
    pub fn half_spaces(&self) -> Vec<HalfSpace> {
        let mut out = Vec::new();
        for p in self.planes.iter().filter(|p| p.enabled) {
            let sign = if p.keep_above { -1.0 } else { 1.0 };
            out.push(HalfSpace { axis: p.axis.min(2), sign, limit: sign * p.value });
        }
        if self.section_box.enabled {
            for k in 0..3 {
                out.push(HalfSpace { axis: k, sign: 1.0, limit: self.section_box.max[k] });
                out.push(HalfSpace { axis: k, sign: -1.0, limit: -self.section_box.min[k] });
            }
        }
        out
    }

    /// True when `p` is inside the clip region.
    pub fn contains(&self, p: [f64; 3]) -> bool {
        self.half_spaces().iter().all(|h| h.excess(p) <= CLIP_EPS)
    }

    /// The part of segment `a`-`b` inside the region (Liang-Barsky).
    pub fn clip_segment(&self, a: [f64; 3], b: [f64; 3]) -> Option<([f64; 3], [f64; 3])> {
        let (t0, t1) = self.segment_interval(a, b, 0.0, 1.0)?;
        let at = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
        Some((at(t0), at(t1)))
    }

    /// Parameter interval of `a + t (b - a)`, `t` in `t0..t1`, inside the region.
    fn segment_interval(&self, a: [f64; 3], b: [f64; 3], mut t0: f64, mut t1: f64) -> Option<(f64, f64)> {
        for h in self.half_spaces() {
            let fa = h.excess(a) - CLIP_EPS;
            let d = h.sign * (b[h.axis] - a[h.axis]);
            if d.abs() < 1e-300 {
                if fa > 0.0 {
                    return None;
                }
                continue;
            }
            // fa + t d <= 0
            let t = -fa / d;
            if d > 0.0 {
                t1 = t1.min(t);
            } else {
                t0 = t0.max(t);
            }
            if t0 > t1 {
                return None;
            }
        }
        Some((t0, t1))
    }

    /// True when some part of the segment is inside the region.
    pub fn segment_visible(&self, a: [f64; 3], b: [f64; 3]) -> bool {
        self.clip_segment(a, b).is_some()
    }

    /// The part of a planar polygon inside the region (Sutherland-Hodgman); empty if none.
    pub fn clip_polygon(&self, pts: &[[f64; 3]]) -> Vec<[f64; 3]> {
        let mut poly = pts.to_vec();
        for h in self.half_spaces() {
            if poly.is_empty() {
                break;
            }
            let mut out = Vec::with_capacity(poly.len() + 2);
            for k in 0..poly.len() {
                let (p, q) = (poly[k], poly[(k + 1) % poly.len()]);
                let (fp, fq) = (h.excess(p) - CLIP_EPS, h.excess(q) - CLIP_EPS);
                if fp <= 0.0 {
                    out.push(p);
                }
                if (fp <= 0.0) != (fq <= 0.0) {
                    let t = fp / (fp - fq);
                    out.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t]);
                }
            }
            poly = out;
        }
        poly
    }

    /// True when some part of the polygon is inside the region.
    pub fn polygon_visible(&self, pts: &[[f64; 3]]) -> bool {
        !self.is_active() || !self.clip_polygon(pts).is_empty()
    }

    /// Interval of the ray parameter (`t >= 0`) inside the region; `(0, inf)` without clipping.
    pub fn ray_interval(&self, ray: &Ray) -> Option<(f64, f64)> {
        let a = ray.origin.to_array();
        let b = (ray.origin + ray.dir).to_array();
        self.segment_interval(a, b, 0.0, f64::INFINITY)
    }

    /// The ray moved to where it enters the region, and the length it stays inside.
    pub fn clip_ray(&self, ray: &Ray) -> Option<(Ray, f64)> {
        let (t0, t1) = self.ray_interval(ray)?;
        Some((Ray { origin: ray.at(t0), dir: ray.dir }, t1 - t0))
    }

    /// Cache key of the region.
    pub fn key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for p in &self.planes {
            (p.enabled, p.axis, p.value.to_bits(), p.keep_above).hash(&mut h);
        }
        let b = &self.section_box;
        (b.enabled, b.min.map(f64::to_bits), b.max.map(f64::to_bits)).hash(&mut h);
        h.finish()
    }

    /// Uniforms of the GPU view relative to `origin`: three planes (`xyz` normal,
    /// `w` limit; zero normal when unused), the box minimum (`w` = 1 when on)
    /// and maximum (`w` = 1 when anything clips).
    pub fn gpu_uniforms(&self, origin: DVec3) -> ([[f32; 4]; 3], [f32; 4], [f32; 4]) {
        let mut planes = [[0.0, 0.0, 0.0, 1.0]; 3];
        for (slot, p) in planes.iter_mut().zip(self.planes.iter()) {
            if p.enabled {
                let axis = p.axis.min(2);
                let sign = if p.keep_above { -1.0 } else { 1.0 };
                let mut n = [0.0f32; 4];
                n[axis] = sign as f32;
                n[3] = (sign * (p.value - origin[axis]) + CLIP_EPS) as f32;
                *slot = n;
            }
        }
        let b = &self.section_box;
        let o = origin.to_array();
        let lo = [(b.min[0] - o[0] - CLIP_EPS) as f32, (b.min[1] - o[1] - CLIP_EPS) as f32, (b.min[2] - o[2] - CLIP_EPS) as f32, b.enabled as u8 as f32];
        let hi = [(b.max[0] - o[0] + CLIP_EPS) as f32, (b.max[1] - o[1] + CLIP_EPS) as f32, (b.max[2] - o[2] + CLIP_EPS) as f32, self.is_active() as u8 as f32];
        (planes, lo, hi)
    }
}

/// Visibility and clipping of the window being drawn, for overlays and picking.
#[derive(Clone, Copy)]
pub struct ViewFilter<'a> {
    pub visibility: &'a Visibility,
    pub clip: ClipState,
}

impl<'a> ViewFilter<'a> {
    pub fn of(state: &'a State) -> Self {
        Self { visibility: &state.visibility, clip: state.clip }
    }

    pub fn joint(&self, id: JointId, p: [f64; 3]) -> bool {
        self.visibility.joint_visible(id) && self.clip.contains(p)
    }

    pub fn frame(&self, id: FrameId, a: [f64; 3], b: [f64; 3]) -> bool {
        self.visibility.frame_visible(id) && self.clip.segment_visible(a, b)
    }

    pub fn area(&self, id: AreaId, pts: &[[f64; 3]]) -> bool {
        self.visibility.area_visible(id) && self.clip.polygon_visible(pts)
    }

    /// Joint `id` of `model` (missing joints are not shown).
    pub fn model_joint(&self, model: &Model, id: JointId) -> bool {
        model.joints.get(id).is_some_and(|j| self.joint(id, j.position))
    }

    /// Cache key of what the filter lets through.
    pub fn key(&self) -> (u64, u64) {
        (self.visibility.rev(), self.clip.key())
    }
}

// ---- saved views --------------------------------------------------------------------

/// A named view: what a model window shows and how.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedView {
    pub name: String,
    pub view_plane: ViewPlane,
    pub camera: Camera,
    pub display_mode: DisplayMode,
    pub display: DisplayOptions,
    pub visibility: Visibility,
    pub clip: ClipState,
    pub result_view: ResultView,
}

impl State {
    /// Saves the active window's view as `name` (replacing a view of that name).
    /// Returns its index in `saved_views`.
    pub fn save_view(&mut self, name: &str) -> usize {
        let name = name.trim();
        let name = if name.is_empty() { self.next_view_name() } else { name.to_string() };
        let view = SavedView {
            name,
            view_plane: self.view,
            camera: self.camera,
            display_mode: self.display_mode,
            display: self.display.clone(),
            visibility: self.visibility.clone(),
            clip: self.clip,
            result_view: self.result_view,
        };
        self.status = format!("Saved view \"{}\"", view.name);
        match self.saved_views.iter().position(|v| v.name == view.name) {
            Some(k) => {
                self.saved_views[k] = view;
                k
            }
            None => {
                self.saved_views.push(view);
                self.saved_views.len() - 1
            }
        }
    }

    /// A free name "View n".
    pub fn next_view_name(&self) -> String {
        (1..).map(|k| format!("View {k}")).find(|n| !self.saved_views.iter().any(|v| &v.name == n)).expect("a free name")
    }

    /// Restores saved view `k` into the active window. Results are shown only if
    /// the saved result view still matches the current results.
    pub fn restore_view(&mut self, k: usize) -> bool {
        let Some(v) = self.saved_views.get(k).cloned() else { return false };
        self.view = v.view_plane;
        self.camera = v.camera;
        self.display_mode = v.display_mode;
        self.display = v.display;
        if let Some(p) = self.display.loads {
            if !self.model.patterns.contains(p) {
                self.display.loads = None;
            }
        }
        self.visibility = v.visibility;
        self.clip = v.clip;
        if self.result_view_available(v.result_view) {
            self.result_view = v.result_view;
        }
        self.fit_requested = false;
        if self.view != ViewPlane::ThreeD {
            self.flying = false;
        }
        self.status = format!("Restored view \"{}\"", v.name);
        true
    }

    /// True when `rv` can be shown with the current results.
    fn result_view_available(&self, rv: ResultView) -> bool {
        let Some(res) = &self.results else { return rv == ResultView::None };
        let source = |src: ResultSource| res.envelope(src).is_some();
        match rv {
            ResultView::None => true,
            ResultView::Deformed(s) | ResultView::Forces(s, _) | ResultView::Reactions(s) | ResultView::AreaForces(s, _) => source(s),
            ResultView::Mode(case, k) => res.modal(case).is_some_and(|m| k < m.modes.len()),
        }
    }

    /// Drops selected objects the active window does not show (hidden or clipped away).
    pub fn retain_shown_selection(&mut self) {
        let filter = ViewFilter { visibility: &self.visibility, clip: self.clip };
        let m = &self.model;
        let joints: BTreeSet<JointId> = self.selection.joints.iter().copied().filter(|&j| filter.model_joint(m, j)).collect();
        let frames: BTreeSet<FrameId> = self
            .selection
            .frames
            .iter()
            .copied()
            .filter(|&f| {
                let (a, b) = m.frame_endpoints(f);
                filter.frame(f, a, b)
            })
            .collect();
        let areas: BTreeSet<AreaId> = self.selection.areas.iter().copied().filter(|&a| filter.area(a, &m.area_points(a))).collect();
        self.selection.joints = joints;
        self.selection.frames = frames;
        self.selection.areas = areas;
    }

    /// Points of the selected objects (for a section box around them).
    pub fn selection_points(&self) -> Vec<[f64; 3]> {
        let m = &self.model;
        let mut pts: Vec<[f64; 3]> = self.selection.joints.iter().filter_map(|&j| m.joints.get(j).map(|j| j.position)).collect();
        for &f in &self.selection.frames {
            if m.frames.contains(f) {
                let (a, b) = m.frame_endpoints(f);
                pts.extend([a, b]);
            }
        }
        for &a in &self.selection.areas {
            if m.areas.contains(a) {
                pts.extend(m.area_points(a));
            }
        }
        pts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::templates;

    fn plane(axis: usize, value: f64, keep_above: bool) -> ClipPlane {
        ClipPlane { enabled: true, axis, value, keep_above }
    }

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-9)
    }

    #[test]
    fn inactive_clip_keeps_everything() {
        let c = ClipState::default();
        assert!(!c.is_active());
        assert!(c.contains([1e6, -1e6, 3.0]));
        assert_eq!(c.clip_segment([0.0; 3], [1.0; 3]), Some(([0.0; 3], [1.0; 3])));
        let ray = Ray { origin: DVec3::ZERO, dir: DVec3::X };
        assert_eq!(c.ray_interval(&ray), Some((0.0, f64::INFINITY)));
        // A disabled plane does not clip.
        let off = ClipState { planes: [ClipPlane { enabled: false, ..plane(2, 0.0, false) }; 3], ..Default::default() };
        assert!(off.contains([0.0, 0.0, 5.0]));
    }

    #[test]
    fn plane_keeps_one_side() {
        let below = ClipState { planes: [plane(2, 3.5, false), ClipPlane::default(), ClipPlane::default()], ..Default::default() };
        assert!(below.contains([0.0, 0.0, 3.5]), "points on the plane stay");
        assert!(below.contains([0.0, 0.0, 0.0]));
        assert!(!below.contains([0.0, 0.0, 3.6]));
        let above = ClipState { planes: [plane(0, 2.0, true), ClipPlane::default(), ClipPlane::default()], ..Default::default() };
        assert!(above.contains([2.5, 0.0, 0.0]));
        assert!(!above.contains([1.5, 0.0, 0.0]));
        // A column crossing the plane is cut at it.
        let (a, b) = below.clip_segment([1.0, 1.0, 0.0], [1.0, 1.0, 7.0]).unwrap();
        assert!(close(a, [1.0, 1.0, 0.0]));
        assert!((b[2] - 3.5).abs() < 1e-5);
        // A beam above it is gone; one lying on it stays.
        assert!(!below.segment_visible([0.0, 0.0, 7.0], [6.0, 0.0, 7.0]));
        assert!(below.segment_visible([0.0, 0.0, 3.5], [6.0, 0.0, 3.5]));
    }

    #[test]
    fn section_box_math() {
        let b = SectionBox::around([[1.0, 2.0, 3.0], [4.0, -1.0, 3.0], [2.0, 0.0, 6.0]], 0.5).unwrap();
        assert_eq!(b.min, [0.5, -1.5, 2.5]);
        assert_eq!(b.max, [4.5, 2.5, 6.5]);
        assert!(b.enabled);
        assert!(SectionBox::around(std::iter::empty(), 1.0).is_none());
        assert_eq!(b.edges().len(), 12);
        for (p, q) in b.edges() {
            // Every edge runs along one axis, the full box length.
            let diff: Vec<usize> = (0..3).filter(|&k| p[k] != q[k]).collect();
            assert_eq!(diff.len(), 1);
            let k = diff[0];
            assert!((q[k] - p[k] - (b.max[k] - b.min[k])).abs() < 1e-12);
        }
        let c = ClipState { section_box: b, ..Default::default() };
        assert_eq!(c.half_spaces().len(), 6);
        assert!(c.contains([2.0, 0.0, 4.0]));
        assert!(!c.contains([5.0, 0.0, 4.0]));
        // A diagonal through the box is cut on two faces.
        let (p, q) = c.clip_segment([-10.0, 0.0, 4.0], [10.0, 0.0, 4.0]).unwrap();
        assert!((p[0] - 0.5).abs() < 1e-5 && (q[0] - 4.5).abs() < 1e-5);
        // Entirely outside.
        assert!(c.clip_segment([10.0, 10.0, 10.0], [20.0, 10.0, 10.0]).is_none());
        // Planes and the box combine.
        let both = ClipState { planes: [plane(2, 3.0, true), ClipPlane::default(), ClipPlane::default()], section_box: b };
        assert!(!both.contains([2.0, 0.0, 2.8]));
        assert!(both.contains([2.0, 0.0, 3.2]));
    }

    #[test]
    fn polygons_are_clipped_to_the_region() {
        let c = ClipState { planes: [plane(0, 1.0, false), ClipPlane::default(), ClipPlane::default()], ..Default::default() };
        let square = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0], [0.0, 2.0, 0.0]];
        let cut = c.clip_polygon(&square);
        assert_eq!(cut.len(), 4);
        assert!(cut.iter().all(|p| p[0] <= 1.0 + 1e-5));
        let area: f64 = (0..cut.len()).map(|k| {
            let (p, q) = (cut[k], cut[(k + 1) % cut.len()]);
            p[0] * q[1] - q[0] * p[1]
        }).sum::<f64>() / 2.0;
        assert!((area - 2.0).abs() < 1e-4, "area {area}");
        assert!(c.polygon_visible(&square));
        let far = square.map(|p| [p[0] + 5.0, p[1], p[2]]);
        assert!(!c.polygon_visible(&far));
        assert!(c.clip_polygon(&far).is_empty());
    }

    #[test]
    fn rays_start_where_they_enter_the_region() {
        let b = SectionBox { enabled: true, min: [0.0, 0.0, 0.0], max: [10.0, 10.0, 3.0] };
        let c = ClipState { section_box: b, ..Default::default() };
        let ray = Ray { origin: DVec3::new(5.0, 5.0, 20.0), dir: DVec3::NEG_Z };
        let (t0, t1) = c.ray_interval(&ray).unwrap();
        assert!((t0 - 17.0).abs() < 1e-5 && (t1 - 20.0).abs() < 1e-5);
        let (moved, len) = c.clip_ray(&ray).unwrap();
        assert!((moved.origin.z - 3.0).abs() < 1e-5);
        assert!((len - 3.0).abs() < 1e-5);
        let miss = Ray { origin: DVec3::new(50.0, 5.0, 20.0), dir: DVec3::NEG_Z };
        assert!(c.ray_interval(&miss).is_none());
        // Starting inside: the interval starts at zero.
        let inside = Ray { origin: DVec3::new(5.0, 5.0, 1.0), dir: DVec3::X };
        assert_eq!(c.ray_interval(&inside).unwrap().0, 0.0);
    }

    #[test]
    fn gpu_uniforms_are_origin_relative() {
        let mut c = ClipState::default();
        let (planes, lo, hi) = c.gpu_uniforms(DVec3::new(1.0, 2.0, 3.0));
        assert!(planes.iter().all(|p| p[..3] == [0.0, 0.0, 0.0] && p[3] > 0.0));
        assert_eq!((lo[3], hi[3]), (0.0, 0.0));
        c.planes[1] = plane(2, 7.0, true);
        c.section_box = SectionBox { enabled: true, min: [0.0; 3], max: [4.0, 5.0, 6.0] };
        let (planes, lo, hi) = c.gpu_uniforms(DVec3::new(1.0, 2.0, 3.0));
        assert_eq!(planes[1][..3], [0.0, 0.0, -1.0]);
        // -z <= -(7 - 3)  <=>  z_rel >= 4.
        assert!((planes[1][3] + 4.0).abs() < 1e-5);
        assert!((lo[0] + 1.0).abs() < 1e-5 && (hi[2] - 3.0).abs() < 1e-5);
        assert_eq!((lo[3], hi[3]), (1.0, 1.0));
        assert_ne!(c.key(), ClipState::default().key());
    }

    fn building() -> Model {
        templates::space_frame(2, 6.0, 1, 5.0, 3, 3.5)
    }

    #[test]
    fn show_only_and_hide_selection() {
        let m = building();
        let mut v = Visibility::default();
        assert!(v.is_empty() && v.rev() == 0);
        let f = m.frames.ids().next().unwrap();
        let fr = &m.frames[f];
        let sel = Selection { frames: [f].into_iter().collect(), ..Default::default() };
        v.show_only_selection(&m, &sel);
        assert!(v.frame_visible(f));
        assert_eq!(v.hidden_counts().1, m.frames.len() - 1);
        assert!(v.joint_visible(fr.joint_i) && v.joint_visible(fr.joint_j));
        assert_eq!(v.hidden_counts().0, m.joints.len() - 2);
        let rev = v.rev();
        assert_ne!(rev, 0);
        v.show_all();
        assert!(v.is_empty() && v.rev() != rev);

        // Hiding an upper column keeps its joints (beams use them); hiding a base
        // column hides its support joint, which nothing else uses.
        let col = m.frames.ids().find(|&id| {
            let (a, b) = m.frame_endpoints(id);
            a[2] != b[2] && a[2].min(b[2]) > 0.0
        });
        let sel = Selection { frames: col.into_iter().collect(), ..Default::default() };
        v.hide_selection(&m, &sel);
        assert!(!v.frame_visible(col.unwrap()));
        assert_eq!(v.hidden_counts(), (0, 1, 0));
        let base = m.frames.ids().find(|&id| m.frame_endpoints(id).0[2] == 0.0).unwrap();
        v.hide_selection(&m, &Selection { frames: [base].into_iter().collect(), ..Default::default() });
        assert_eq!(v.hidden_counts(), (1, 2, 0));
        // Hiding every frame hides every joint as well.
        let all = Selection { frames: m.frames.ids().collect(), ..Default::default() };
        v.hide_selection(&m, &all);
        assert_eq!(v.hidden_counts(), (m.joints.len(), m.frames.len(), 0));
    }

    #[test]
    fn storeys_and_planes() {
        let m = building();
        // 3 bays in X (2), 2 lines in Y, levels 0, 3.5, 7, 10.5.
        let s1 = storey_objects(&m, 1);
        let cols = 3 * 2;
        let beams_x = 2 * 2;
        let beams_y = 3;
        assert_eq!(s1.frames.len(), cols + beams_x + beams_y);
        for &f in &s1.frames {
            let (a, b) = m.frame_endpoints(f);
            assert!(a[2].max(b[2]) == 3.5 && a[2].min(b[2]) >= 0.0);
        }
        assert_eq!(s1.joints.len(), 6);
        let base = storey_objects(&m, 0);
        assert!(base.frames.is_empty() && base.joints.len() == 6);
        assert!(storey_objects(&m, 9).is_empty());
        assert_eq!(storey_label(&m, 2), "Storey 2  (Z = 3.5 .. 7 m)");
        let plan = plane_objects(&m, ViewPlane::Plan(3));
        assert_eq!(plan.frames.len(), beams_x + beams_y);
        assert!(plane_objects(&m, ViewPlane::ThreeD).is_empty());
    }

    #[test]
    fn view_filter_combines_mask_and_clip() {
        let m = building();
        let mut s = State::new(m);
        let f = s.model.frames.ids().next().unwrap();
        let (a, b) = s.model.frame_endpoints(f);
        assert!(ViewFilter::of(&s).frame(f, a, b));
        s.clip.planes[0] = plane(2, -1.0, false);
        assert!(!ViewFilter::of(&s).frame(f, a, b));
        s.clip = ClipState::default();
        let sel = Selection { frames: [f].into_iter().collect(), ..Default::default() };
        let mut vis = s.visibility.clone();
        vis.hide_selection(&s.model, &sel);
        s.visibility = vis;
        assert!(!ViewFilter::of(&s).frame(f, a, b));
        // Selecting everything keeps only what is shown.
        s.selection.frames = s.model.frames.ids().collect();
        s.retain_shown_selection();
        assert_eq!(s.selection.frames.len(), s.model.frames.len() - 1);
    }

    #[test]
    fn saved_views_round_trip() {
        let mut s = State::new(building());
        s.view = ViewPlane::Plan(2);
        s.camera.scale = 77.0;
        s.display.joint_labels = true;
        s.clip.planes[0] = plane(2, 5.0, false);
        let sel = Selection { frames: s.model.frames.ids().take(3).collect(), ..Default::default() };
        let mut vis = Visibility::default();
        vis.show_only_selection(&s.model, &sel);
        s.visibility = vis.clone();
        let k = s.save_view("");
        assert_eq!(s.saved_views[k].name, "View 1");
        assert_eq!(s.next_view_name(), "View 2");
        // Same name replaces.
        assert_eq!(s.save_view("View 1"), 0);
        assert_eq!(s.saved_views.len(), 1);
        s.view = ViewPlane::ThreeD;
        s.camera = Camera::default();
        s.display.joint_labels = false;
        s.clip = ClipState::default();
        s.visibility = Visibility::default();
        assert!(s.restore_view(0));
        assert_eq!(s.view, ViewPlane::Plan(2));
        assert_eq!(s.camera.scale, 77.0);
        assert!(s.display.joint_labels);
        assert!(s.clip.planes[0].enabled);
        assert_eq!(s.visibility, vis);
        assert!(!s.restore_view(5));
        // Without results a saved result view is not restored.
        s.saved_views[0].result_view = ResultView::Reactions(ResultSource::Case(keystone_core::CaseId(0)));
        s.restore_view(0);
        assert_eq!(s.result_view, ResultView::None);
    }
}
