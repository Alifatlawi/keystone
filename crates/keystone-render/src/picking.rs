//! CPU picking for the 3D view: a bounding-volume hierarchy over frames and
//! areas for ray picks (nearest hit, so nearer objects occlude farther ones)
//! and window/crossing box selection on projected points. Joints are picked
//! elsewhere.

use crate::Ray;
use crate::screen::{Pos2, Rect, Region, point_in_polygon};
use glam::DVec3;
use keystone_core::{AreaId, FrameId, Model, SectionId};
use std::collections::HashMap;
use keystone_solver::elements::frame::local_axes;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectRef {
    Frame(FrameId),
    Area(AreaId),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PickMode {
    /// Frames are boxes of their section bounds; areas are slabs of their thickness.
    Solid,
    /// Frames are capsules and areas their mid-surface; `radius` is the pick
    /// tolerance in world units (pixels divided by pixels-per-metre).
    Wire { radius: f64 },
}

/// A frame for picking: segment `a → b` with local axes and section bounds.
#[derive(Debug, Clone, PartialEq)]
pub struct FramePrim {
    pub id: FrameId,
    pub a: DVec3,
    pub b: DVec3,
    /// Local axes 1, 2, 3.
    pub axes: [DVec3; 3],
    /// Section bounds `[y, z]` (local 2, 3) relative to the centroid.
    pub lo: [f64; 2],
    pub hi: [f64; 2],
}

impl FramePrim {
    pub fn new(id: FrameId, a: DVec3, b: DVec3, angle_deg: f64, bounds: ([f64; 2], [f64; 2])) -> Option<Self> {
        let r = local_axes(a.to_array(), b.to_array(), angle_deg)?;
        let row = |k: usize| DVec3::new(r[(k, 0)], r[(k, 1)], r[(k, 2)]);
        Some(Self { id, a, b, axes: [row(0), row(1), row(2)], lo: bounds.0, hi: bounds.1 })
    }

    fn corners(&self) -> impl Iterator<Item = DVec3> + '_ {
        let len = (self.b - self.a).length();
        (0..8).map(move |k| {
            let x = if k & 1 == 0 { 0.0 } else { len };
            let y = if k & 2 == 0 { self.lo[0] } else { self.hi[0] };
            let z = if k & 4 == 0 { self.lo[1] } else { self.hi[1] };
            self.a + self.axes[0] * x + self.axes[1] * y + self.axes[2] * z
        })
    }
}

/// An area for picking: its corners and a thickness centred on them.
/// `faces` are the triangles of a polygon area or an area with openings
/// (empty: the corners fanned, for triangles and quadrilaterals).
#[derive(Debug, Clone, PartialEq)]
pub struct AreaPrim {
    pub id: AreaId,
    pub corners: Vec<DVec3>,
    pub thickness: f64,
    pub faces: Vec<[DVec3; 3]>,
}

impl AreaPrim {
    fn normal(&self) -> DVec3 {
        let p = &self.corners;
        let n = if p.len() == 4 { (p[2] - p[0]).cross(p[3] - p[1]) } else { (p[1] - p[0]).cross(p[2] - p[0]) };
        n.normalize_or_zero()
    }

    /// Triangles of the face shifted by `offset`.
    fn face(&self, offset: DVec3) -> Vec<[DVec3; 3]> {
        if !self.faces.is_empty() {
            return self.faces.iter().map(|t| t.map(|v| v + offset)).collect();
        }
        let p = &self.corners;
        (1..p.len().saturating_sub(1)).map(move |k| [p[0] + offset, p[k] + offset, p[k + 1] + offset]).collect()
    }

    /// Triangles of the slab surface (`half` = half thickness; 0 = mid-surface only).
    fn triangles(&self, half: f64) -> Vec<[DVec3; 3]> {
        let h = self.normal() * half;
        if half == 0.0 {
            return self.face(DVec3::ZERO);
        }
        let mut t: Vec<[DVec3; 3]> = self.face(h);
        t.extend(self.face(-h));
        let p = &self.corners;
        for k in 0..p.len() {
            let (a, b) = (p[k], p[(k + 1) % p.len()]);
            t.push([a - h, b - h, b + h]);
            t.push([a - h, b + h, a + h]);
        }
        t
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Aabb {
    lo: DVec3,
    hi: DVec3,
}

impl Aabb {
    const EMPTY: Self = Self { lo: DVec3::INFINITY, hi: DVec3::NEG_INFINITY };

    fn of(points: impl IntoIterator<Item = DVec3>) -> Self {
        points.into_iter().fold(Self::EMPTY, |b, p| Self { lo: b.lo.min(p), hi: b.hi.max(p) })
    }

    fn union(self, o: Self) -> Self {
        Self { lo: self.lo.min(o.lo), hi: self.hi.max(o.hi) }
    }

    fn center(&self) -> DVec3 {
        (self.lo + self.hi) / 2.0
    }

    /// Entry distance of the ray into the box grown by `pad`, if it reaches it.
    fn hit(&self, ray: &Ray, pad: f64) -> Option<f64> {
        let (lo, hi) = (self.lo - DVec3::splat(pad), self.hi + DVec3::splat(pad));
        slab_interval(ray.origin.to_array(), ray.dir.to_array(), lo.to_array(), hi.to_array())
    }
}

/// Ray parameter interval inside an axis-aligned box, entry clamped to 0.
fn slab_interval(o: [f64; 3], d: [f64; 3], lo: [f64; 3], hi: [f64; 3]) -> Option<f64> {
    let (mut t0, mut t1) = (0.0f64, f64::INFINITY);
    for k in 0..3 {
        if d[k].abs() < 1e-300 {
            if o[k] < lo[k] || o[k] > hi[k] {
                return None;
            }
            continue;
        }
        let inv = 1.0 / d[k];
        let (mut a, mut b) = ((lo[k] - o[k]) * inv, (hi[k] - o[k]) * inv);
        if a > b {
            std::mem::swap(&mut a, &mut b);
        }
        t0 = t0.max(a);
        t1 = t1.min(b);
        if t0 > t1 {
            return None;
        }
    }
    Some(t0)
}

/// Two-sided ray/triangle intersection (Möller–Trumbore).
fn ray_triangle(ray: &Ray, [a, b, c]: [DVec3; 3]) -> Option<f64> {
    let (e1, e2) = (b - a, c - a);
    let p = ray.dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-14 * e1.length_squared().max(e2.length_squared()) {
        return None;
    }
    let inv = 1.0 / det;
    let s = ray.origin - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = ray.dir.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t >= 0.0).then_some(t)
}

/// Ray parameter of the closest approach to segment `a → b` and the distance there.
fn ray_segment(ray: &Ray, a: DVec3, b: DVec3) -> (f64, f64) {
    let v = b - a;
    let c = v.length_squared();
    let w0 = ray.origin - a;
    let seg_param = |t: f64| if c > 0.0 { ((w0 + ray.dir * t).dot(v) / c).clamp(0.0, 1.0) } else { 0.0 };
    let ray_param = |s: f64| (a + v * s - ray.origin).dot(ray.dir).max(0.0);
    // Unconstrained solution, then alternate projections onto the constraints.
    let bv = ray.dir.dot(v);
    let denom = c - bv * bv;
    let mut s = if denom > 1e-12 * c.max(1e-300) { ((ray.dir.dot(w0) * bv - v.dot(w0)) / denom).clamp(0.0, 1.0) } else { 0.0 };
    let mut t = ray_param(s);
    for _ in 0..2 {
        s = seg_param(t);
        t = ray_param(s);
    }
    (t, (ray.at(t) - (a + v * s)).length())
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Prim {
    Frame(u32),
    Area(u32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Node {
    bounds: Aabb,
    /// Leaf: `prims[start..start + count]`; inner (count = 0): children `start`, `start + 1`.
    start: u32,
    count: u32,
}

const LEAF_SIZE: usize = 4;

/// Frames and areas with a median-split AABB hierarchy.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PickScene {
    frames: Vec<FramePrim>,
    areas: Vec<AreaPrim>,
    prims: Vec<Prim>,
    nodes: Vec<Node>,
}

impl PickScene {
    pub fn new(frames: Vec<FramePrim>, areas: Vec<AreaPrim>) -> Self {
        let mut items: Vec<(Aabb, Prim)> = Vec::with_capacity(frames.len() + areas.len());
        for (k, f) in frames.iter().enumerate() {
            items.push((Aabb::of(f.corners()), Prim::Frame(k as u32)));
        }
        for (k, a) in areas.iter().enumerate() {
            let h = a.normal() * (a.thickness / 2.0);
            items.push((Aabb::of(a.corners.iter().flat_map(|&p| [p + h, p - h])), Prim::Area(k as u32)));
        }
        let mut scene = Self { frames, areas, prims: Vec::with_capacity(items.len()), nodes: Vec::new() };
        if !items.is_empty() {
            scene.nodes.push(Node { bounds: Aabb::EMPTY, start: 0, count: 0 });
            scene.build(0, &mut items);
        }
        scene
    }

    /// Picking geometry of a model (frames as section-bound boxes, areas as slabs).
    pub fn from_model(model: &Model) -> Self {
        Self::from_model_where(model, |_| true)
    }

    /// Like [`PickScene::from_model`] but only with the objects `keep` accepts
    /// (for plan and elevation views).
    pub fn from_model_where(model: &Model, keep: impl Fn(ObjectRef) -> bool) -> Self {
        let pos = |j| model.joints.get(j).map(|jt: &keystone_core::Joint| DVec3::from_array(jt.position));
        let bounds: HashMap<SectionId, ([f64; 2], [f64; 2])> =
            model.sections.iter().map(|(id, s)| (id, section_bounds(s))).collect();
        let mut frames = Vec::new();
        for (id, f) in model.frames.iter().filter(|(id, _)| keep(ObjectRef::Frame(*id))) {
            let (Some(a), Some(b), Some(&bounds)) = (pos(f.joint_i), pos(f.joint_j), bounds.get(&f.section)) else { continue };
            if f.curve.is_some() && model.frame_is_curved(id) {
                // A curved frame: one primitive per segment, in order along it.
                for (a, b, angle) in model.frame_segments(id) {
                    frames.extend(FramePrim::new(id, DVec3::from_array(a), DVec3::from_array(b), angle, bounds));
                }
                continue;
            }
            frames.extend(if f.insertion.is_eccentric() || f.axes_reference.is_some() {
                let (a, b, angle) = model.frame_drawn_line(id);
                FramePrim::new(id, DVec3::from_array(a), DVec3::from_array(b), angle, bounds)
            } else {
                FramePrim::new(id, a, b, f.angle, bounds)
            });
        }
        let areas = model
            .areas
            .iter()
            .filter(|(id, _)| keep(ObjectRef::Area(*id)))
            .filter_map(|(id, a)| {
                let thickness = model.shell_sections.get(a.section).map_or(0.0, |s| s.thickness);
                let corners = a.joints.iter().map(|&j| pos(j)).collect::<Option<Vec<_>>>()?;
                let faces = if corners.len() > 4 || (!model.openings.is_empty() && !model.area_openings(id).is_empty()) {
                    crate::mesh_builder::area_triangles(model, id).into_iter().map(|t| t.map(DVec3::from_array)).collect()
                } else {
                    Vec::new()
                };
                (corners.len() >= 3).then_some(AreaPrim { id, corners, thickness, faces })
            })
            .collect();
        Self::new(frames, areas)
    }

    pub fn is_empty(&self) -> bool {
        self.prims.is_empty()
    }

    fn build(&mut self, node: usize, items: &mut [(Aabb, Prim)]) {
        let bounds = items.iter().fold(Aabb::EMPTY, |b, (bb, _)| b.union(*bb));
        if items.len() <= LEAF_SIZE {
            self.nodes[node] = Node { bounds, start: self.prims.len() as u32, count: items.len() as u32 };
            self.prims.extend(items.iter().map(|(_, p)| *p));
            return;
        }
        let centers = Aabb::of(items.iter().map(|(b, _)| b.center()));
        let ext = centers.hi - centers.lo;
        let axis = if ext.x >= ext.y && ext.x >= ext.z { 0 } else if ext.y >= ext.z { 1 } else { 2 };
        let mid = items.len() / 2;
        items.select_nth_unstable_by(mid, |a, b| a.0.center()[axis].total_cmp(&b.0.center()[axis]));
        let left = self.nodes.len();
        self.nodes.push(Node { bounds: Aabb::EMPTY, start: 0, count: 0 });
        self.nodes.push(Node { bounds: Aabb::EMPTY, start: 0, count: 0 });
        self.nodes[node] = Node { bounds, start: left as u32, count: 0 };
        let (l, r) = items.split_at_mut(mid);
        self.build(left, l);
        self.build(left + 1, r);
    }

    fn hit_prim(&self, prim: Prim, ray: &Ray, mode: PickMode) -> Option<(ObjectRef, f64)> {
        match prim {
            Prim::Frame(k) => {
                let f = &self.frames[k as usize];
                let t = match mode {
                    PickMode::Solid => {
                        let w = ray.origin - f.a;
                        let local = |v: DVec3| [v.dot(f.axes[0]), v.dot(f.axes[1]), v.dot(f.axes[2])];
                        let len = (f.b - f.a).length();
                        slab_interval(local(w), local(ray.dir), [0.0, f.lo[0], f.lo[1]], [len, f.hi[0], f.hi[1]])?
                    }
                    PickMode::Wire { radius } => {
                        let (t, d) = ray_segment(ray, f.a, f.b);
                        if d > radius {
                            return None;
                        }
                        t
                    }
                };
                Some((ObjectRef::Frame(f.id), t))
            }
            Prim::Area(k) => {
                let a = &self.areas[k as usize];
                let half = if mode == PickMode::Solid { a.thickness / 2.0 } else { 0.0 };
                let t = a.triangles(half).into_iter().filter_map(|tri| ray_triangle(ray, tri)).min_by(f64::total_cmp)?;
                Some((ObjectRef::Area(a.id), t))
            }
        }
    }

    /// Nearest object hit by the ray (unit `dir`), with its distance along the ray.
    pub fn ray_pick(&self, ray: &Ray, mode: PickMode) -> Option<(ObjectRef, f64)> {
        self.ray_pick_where(ray, mode, |_| true)
    }

    /// Nearest hit among the objects `accept` allows (others neither hit nor occlude).
    pub fn ray_pick_where(&self, ray: &Ray, mode: PickMode, accept: impl Fn(ObjectRef) -> bool) -> Option<(ObjectRef, f64)> {
        let pad = match mode {
            PickMode::Solid => 0.0,
            PickMode::Wire { radius } => radius,
        };
        let mut best: Option<(ObjectRef, f64)> = None;
        let mut stack = if self.nodes.is_empty() { vec![] } else { vec![0usize] };
        while let Some(n) = stack.pop() {
            let node = self.nodes[n];
            let Some(entry) = node.bounds.hit(ray, pad) else { continue };
            if best.is_some_and(|(_, t)| entry > t) {
                continue;
            }
            if node.count == 0 {
                stack.push(node.start as usize);
                stack.push(node.start as usize + 1);
                continue;
            }
            for &prim in &self.prims[node.start as usize..(node.start + node.count) as usize] {
                if let Some(hit) = self.hit_prim(prim, ray, mode) {
                    if accept(hit.0) && best.is_none_or(|(_, t)| hit.1 < t) {
                        best = Some(hit);
                    }
                }
            }
        }
        best
    }

    /// Objects selected by a screen rectangle. Window (`crossing = false`):
    /// every point of the object projects inside. Crossing: any projected edge
    /// touches the rectangle (or the rectangle lies inside a projected area).
    /// `project` returns `None` for points that cannot be drawn (behind the eye).
    pub fn box_select(&self, rect: Rect, project: impl Fn(DVec3) -> Option<Pos2>, crossing: bool) -> Vec<ObjectRef> {
        self.region_select(&Region::Rect(rect), project, crossing)
    }

    /// Objects selected by a screen region (box, lasso or polygon), with the
    /// same window / crossing rules as [`PickScene::box_select`].
    pub fn region_select(&self, region: &Region, project: impl Fn(DVec3) -> Option<Pos2>, crossing: bool) -> Vec<ObjectRef> {
        let test = |points: &[DVec3], closed: bool| region_hit(region, &points.iter().map(|&p| project(p)).collect::<Vec<_>>(), closed, crossing);
        // A frame drawn as several segments (curved) is tested as the chain of them.
        let mut out: Vec<ObjectRef> = Vec::new();
        let mut k = 0;
        while k < self.frames.len() {
            let id = self.frames[k].id;
            let mut chain = vec![self.frames[k].a];
            while k < self.frames.len() && self.frames[k].id == id {
                chain.push(self.frames[k].b);
                k += 1;
            }
            if test(&chain, false) {
                out.push(ObjectRef::Frame(id));
            }
        }
        out.extend(self.areas.iter().filter(|a| test(&a.corners, true)).map(|a| ObjectRef::Area(a.id)));
        out
    }
}

/// Whether an object drawn through the screen points `s` (`None`: not
/// drawable) is selected by `region`: window, every point inside; crossing,
/// also any edge touching the region, or (`closed` outlines) the region lying
/// inside the outline.
pub fn region_hit(region: &Region, s: &[Option<Pos2>], closed: bool, crossing: bool) -> bool {
    if s.is_empty() {
        return false;
    }
    let n = s.len();
    let edges = if closed { n } else { n - 1 };
    // Inside: every point, and (for a lasso or polygon, which need not be
    // convex) no edge leaving the outline between them.
    let all_inside = s.iter().all(|p| p.is_some_and(|p| region.contains(p)))
        && (n == 1
            || !(0..edges).any(|k| match (s[k], s[(k + 1) % n]) {
                (Some(a), Some(b)) => region.crosses_outline(a, b),
                _ => false,
            }));
    if !crossing || all_inside {
        return all_inside;
    }
    let touches = n > 1
        && (0..edges).any(|k| match (s[k], s[(k + 1) % n]) {
            (Some(a), Some(b)) => region.touches_segment(a, b),
            _ => false,
        });
    touches
        || (closed
            && s.iter().all(Option::is_some)
            && region.sample().is_some_and(|c| point_in_polygon(c, &s.iter().flatten().copied().collect::<Vec<_>>())))
}

/// Bounds of a section's drawn outline (a tapered section: of all its shapes).
fn section_bounds(s: &keystone_core::FrameSection) -> ([f64; 2], [f64; 2]) {
    s.shapes().into_iter().map(|sh| sh.profile().bounds()).fold(
        ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
        |(lo, hi), (a, b)| ([lo[0].min(a[0]), lo[1].min(a[1])], [hi[0].max(b[0]), hi[1].max(b[1])]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::pos2;

    const BOUNDS: ([f64; 2], [f64; 2]) = ([-0.2, -0.1], [0.2, 0.1]);

    fn frame(id: u32, a: [f64; 3], b: [f64; 3]) -> FramePrim {
        FramePrim::new(FrameId(id), DVec3::from_array(a), DVec3::from_array(b), 0.0, BOUNDS).unwrap()
    }

    fn slab(id: u32, z: f64, half: f64) -> AreaPrim {
        let c = [[-half, -half], [half, -half], [half, half], [-half, half]];
        AreaPrim { id: AreaId(id), corners: c.iter().map(|p| DVec3::new(p[0], p[1], z)).collect(), thickness: 0.2, faces: Vec::new() }
    }

    fn down(x: f64, y: f64) -> Ray {
        Ray { origin: DVec3::new(x, y, 10.0), dir: DVec3::NEG_Z }
    }

    #[test]
    fn nearest_hit_wins() {
        let scene = PickScene::new(vec![frame(1, [-5.0, 0.0, -2.0], [5.0, 0.0, -2.0]), frame(2, [-5.0, 0.0, 0.0], [5.0, 0.0, 0.0])], vec![]);
        let (obj, t) = scene.ray_pick(&down(1.0, 0.0), PickMode::Solid).unwrap();
        assert_eq!(obj, ObjectRef::Frame(FrameId(2)));
        // Horizontal beam: local 2 is +Z, so the top face is at z = 0.2.
        assert!((t - 9.8).abs() < 1e-9, "t = {t}");
        let up = Ray { origin: DVec3::new(1.0, 0.0, -10.0), dir: DVec3::Z };
        assert_eq!(scene.ray_pick(&up, PickMode::Solid).unwrap().0, ObjectRef::Frame(FrameId(1)));
        // Solid width is ±0.1 along Y: a ray at y = 0.15 misses.
        assert!(scene.ray_pick(&down(1.0, 0.15), PickMode::Solid).is_none());
        assert!(scene.ray_pick(&down(1.0, 0.15), PickMode::Wire { radius: 0.2 }).is_some());
        assert!(scene.ray_pick(&down(1.0, 0.15), PickMode::Wire { radius: 0.1 }).is_none());
        assert!(scene.ray_pick(&down(6.0, 0.0), PickMode::Solid).is_none());
    }

    #[test]
    fn slab_occludes_frame_below() {
        let scene = PickScene::new(vec![frame(1, [-5.0, 0.0, 0.0], [5.0, 0.0, 0.0])], vec![slab(7, 1.0, 3.0)]);
        let (obj, t) = scene.ray_pick(&down(0.0, 0.0), PickMode::Solid).unwrap();
        assert_eq!(obj, ObjectRef::Area(AreaId(7)));
        assert!((t - 8.9).abs() < 1e-9, "top face of the slab: t = {t}");
        let (obj, t) = scene.ray_pick(&down(0.0, 0.0), PickMode::Wire { radius: 0.05 }).unwrap();
        assert_eq!(obj, ObjectRef::Area(AreaId(7)));
        assert!((t - 9.0).abs() < 1e-9, "mid-surface in wire mode: t = {t}");
        // Outside the slab the frame is visible again.
        assert_eq!(scene.ray_pick(&down(4.0, 0.0), PickMode::Solid).unwrap().0, ObjectRef::Frame(FrameId(1)));
        // A horizontal ray at slab level hits its side face.
        let side = Ray { origin: DVec3::new(10.0, 0.0, 1.05), dir: DVec3::NEG_X };
        let (obj, t) = scene.ray_pick(&side, PickMode::Solid).unwrap();
        assert_eq!(obj, ObjectRef::Area(AreaId(7)));
        assert!((t - 7.0).abs() < 1e-9);
    }

    #[test]
    fn rotated_section_bounds_are_respected() {
        // Angle 90°: depth (local 2) turns horizontal, so the box is ±0.2 wide in Y.
        let f = FramePrim::new(FrameId(3), DVec3::ZERO, DVec3::new(5.0, 0.0, 0.0), 90.0, BOUNDS).unwrap();
        let scene = PickScene::new(vec![f], vec![]);
        assert!(scene.ray_pick(&down(1.0, 0.15), PickMode::Solid).is_some());
        let (_, t) = scene.ray_pick(&down(1.0, 0.0), PickMode::Solid).unwrap();
        assert!((t - 9.9).abs() < 1e-9);
    }

    #[test]
    fn bvh_matches_brute_force() {
        let mut frames = Vec::new();
        let mut id = 0;
        for i in 0..8 {
            for j in 0..8 {
                for k in 0..3 {
                    id += 1;
                    let (x, y, z) = (i as f64 * 3.0, j as f64 * 3.0, k as f64 * 3.0);
                    frames.push(frame(id, [x, y, z], [x + 3.0, y, z]));
                    id += 1;
                    frames.push(frame(id, [x, y, z], [x, y, z + 3.0]));
                }
            }
        }
        let areas: Vec<AreaPrim> = (0..4).map(|k| AreaPrim { id: AreaId(k), ..slab(k, 3.0 * k as f64 + 1.5, 4.0) }).collect();
        let scene = PickScene::new(frames, areas);
        let mut seed = 99u64;
        let mut rnd = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut hits = 0;
        for _ in 0..400 {
            let origin = DVec3::new(rnd() * 40.0 - 8.0, rnd() * 40.0 - 8.0, 20.0 + rnd() * 5.0);
            let toward = DVec3::new(rnd() * 24.0, rnd() * 24.0, rnd() * 6.0);
            let ray = Ray { origin, dir: (toward - origin).normalize() };
            for mode in [PickMode::Solid, PickMode::Wire { radius: 0.3 }] {
                let fast = scene.ray_pick(&ray, mode);
                let brute = scene
                    .prims
                    .iter()
                    .filter_map(|&p| scene.hit_prim(p, &ray, mode))
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                assert_eq!(fast.map(|h| h.1), brute.map(|h| h.1), "{mode:?}");
                hits += fast.is_some() as usize;
            }
        }
        assert!(hits > 200, "too few hits ({hits}) to be a meaningful test");
    }

    #[test]
    fn box_window_and_crossing() {
        let scene = PickScene::new(
            vec![frame(1, [0.0, 0.0, 0.0], [10.0, 0.0, 0.0]), frame(2, [0.0, 5.0, 0.0], [2.0, 5.0, 0.0])],
            vec![AreaPrim {
                id: AreaId(1),
                corners: vec![DVec3::new(0.0, 10.0, 0.0), DVec3::new(10.0, 10.0, 0.0), DVec3::new(10.0, 20.0, 0.0)],
                thickness: 0.1,
                faces: Vec::new(),
            }],
        );
        // Plan view, 10 px per metre, y up.
        let project = |p: DVec3| Some(pos2((p.x * 10.0) as f32, (-p.y * 10.0) as f32));
        let r = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
        // Frame 2 (0..20 px at y = −50) fully inside, frame 1 (0..100 px at y = 0) only partly.
        let b = r(-10.0, -60.0, 50.0, 10.0);
        assert_eq!(scene.box_select(b, project, false), vec![ObjectRef::Frame(FrameId(2))]);
        assert_eq!(scene.box_select(b, project, true), vec![ObjectRef::Frame(FrameId(1)), ObjectRef::Frame(FrameId(2))]);
        // Everything inside the window.
        let all = r(-100.0, -300.0, 200.0, 100.0);
        assert_eq!(scene.box_select(all, project, false).len(), 3);
        // A small box inside the triangle crosses it without touching an edge.
        let inner = r(70.0, -130.0, 80.0, -120.0);
        assert_eq!(scene.box_select(inner, project, true), vec![ObjectRef::Area(AreaId(1))]);
        assert!(scene.box_select(inner, project, false).is_empty());
        // A segment crossing the box with both ends outside counts for crossing only.
        let mid = r(40.0, -10.0, 60.0, 10.0);
        assert_eq!(scene.box_select(mid, project, true), vec![ObjectRef::Frame(FrameId(1))]);
        assert!(scene.box_select(mid, project, false).is_empty());
        // Points that cannot be projected never satisfy a window.
        assert!(scene.box_select(all, |_| None, false).is_empty());
    }

    #[test]
    fn lasso_and_polygon_window_and_crossing() {
        // Plan, 10 px per metre, y up: frame 1 along y = 0 from x 0 to 10 m,
        // frame 2 at y = 5 m from x 0 to 2 m, a triangle area above them.
        let scene = PickScene::new(
            vec![frame(1, [0.0, 0.0, 0.0], [10.0, 0.0, 0.0]), frame(2, [0.0, 5.0, 0.0], [2.0, 5.0, 0.0])],
            vec![AreaPrim {
                id: AreaId(1),
                corners: vec![DVec3::new(0.0, 10.0, 0.0), DVec3::new(10.0, 10.0, 0.0), DVec3::new(10.0, 20.0, 0.0)],
                thickness: 0.1,
                faces: Vec::new(),
            }],
        );
        let project = |p: DVec3| Some(pos2((p.x * 10.0) as f32, (-p.y * 10.0) as f32));
        let poly = |pts: &[(f32, f32)]| Region::Polygon(pts.iter().map(|&(x, y)| pos2(x, y)).collect());
        // An L-shaped lasso around frame 2 and the left part of frame 1: a
        // window takes frame 2 only, a crossing frame 1 too.
        let l = poly(&[(-10.0, -60.0), (30.0, -60.0), (30.0, -20.0), (60.0, -20.0), (60.0, 10.0), (-10.0, 10.0)]);
        assert_eq!(scene.region_select(&l, project, false), vec![ObjectRef::Frame(FrameId(2))]);
        assert_eq!(scene.region_select(&l, project, true), vec![ObjectRef::Frame(FrameId(1)), ObjectRef::Frame(FrameId(2))]);
        // A U around both ends of frame 2 (projected 0..20 px at y = −50)
        // whose notch the frame passes through: not inside, only crossing.
        let u = poly(&[(-10.0, -70.0), (5.0, -70.0), (5.0, -40.0), (15.0, -40.0), (15.0, -70.0), (30.0, -70.0), (30.0, -30.0), (-10.0, -30.0)]);
        assert!(scene.region_select(&u, project, false).is_empty());
        assert_eq!(scene.region_select(&u, project, true), vec![ObjectRef::Frame(FrameId(2))]);
        // A small polygon inside the triangle: crossing only.
        let inner = poly(&[(70.0, -130.0), (80.0, -130.0), (75.0, -120.0)]);
        assert_eq!(scene.region_select(&inner, project, true), vec![ObjectRef::Area(AreaId(1))]);
        assert!(scene.region_select(&inner, project, false).is_empty());
        // A polygon around the whole triangle (and nothing else) windows it.
        let around = poly(&[(-20.0, -90.0), (120.0, -90.0), (120.0, -230.0)]);
        assert_eq!(scene.region_select(&around, project, false), vec![ObjectRef::Area(AreaId(1))]);
        // Single projected points (joints) with region_hit.
        assert!(region_hit(&l, &[Some(pos2(0.0, 0.0))], false, false));
        assert!(!region_hit(&l, &[Some(pos2(50.0, -50.0))], false, true));
    }

    #[test]
    fn filters_restrict_hits_and_occlusion() {
        let scene = PickScene::new(vec![frame(1, [-5.0, 0.0, 0.0], [5.0, 0.0, 0.0])], vec![slab(7, 1.0, 3.0)]);
        let frames_only = |o: ObjectRef| matches!(o, ObjectRef::Frame(_));
        // The slab above no longer hides the frame when only frames are accepted.
        let (obj, _) = scene.ray_pick_where(&down(0.0, 0.0), PickMode::Solid, frames_only).unwrap();
        assert_eq!(obj, ObjectRef::Frame(FrameId(1)));
        assert!(scene.ray_pick_where(&down(0.0, 0.0), PickMode::Solid, |_| false).is_none());
    }

    #[test]
    fn from_model_where_skips_rejected_objects() {
        use keystone_core::{FrameSection, Material, SectionShape};
        let mut m = Model::new("pick");
        let mat = m.materials.insert(Material::steel("S", 355e6, 510e6));
        let sec = m.sections.insert(FrameSection::new("R", mat, SectionShape::Rectangle { depth: 0.6, width: 0.3 }));
        let low = m.add_frame_between([0.0, 0.0, 0.0], [6.0, 0.0, 0.0], sec);
        let high = m.add_frame_between([0.0, 0.0, 3.0], [6.0, 0.0, 3.0], sec);
        let scene = PickScene::from_model_where(&m, |o| o != ObjectRef::Frame(high));
        assert_eq!(scene.ray_pick(&down(3.0, 0.0), PickMode::Solid).unwrap().0, ObjectRef::Frame(low));
        assert!(!scene.is_empty());
        assert!(PickScene::from_model_where(&m, |_| false).is_empty());
    }

    #[test]
    fn curved_frames_are_picked_along_their_arc() {
        use keystone_core::{CurveSegments, FrameCurve, FrameSection, Material, SectionShape};
        let mut m = Model::new("pick");
        let mat = m.materials.insert(Material::steel("S", 355e6, 510e6));
        let sec = m.sections.insert(FrameSection::new("R", mat, SectionShape::Rectangle { depth: 0.4, width: 0.3 }));
        // A half circle in plan from (0, 0) to (6, 0) bulging to y = 3.
        let c = FrameCurve::through([0.0; 3], [6.0, 0.0, 0.0], [3.0, 3.0, 0.0], CurveSegments::Count(12)).unwrap();
        let f = keystone_core::edit::add_curved_frame(&mut m, [0.0; 3], [6.0, 0.0, 0.0], c, sec).unwrap();
        let scene = PickScene::from_model(&m);
        assert_eq!(scene.ray_pick(&down(3.0, 3.0), PickMode::Solid).map(|h| h.0), Some(ObjectRef::Frame(f)));
        // Not on its chord.
        assert!(scene.ray_pick(&down(3.0, 0.0), PickMode::Solid).is_none());
        // A window around the whole arc selects it once; one around its chord does not.
        let at = |p: DVec3| Some(pos2(p.x as f32 * 10.0, -p.y as f32 * 10.0));
        let all = Rect::from_min_max(pos2(-10.0, -40.0), pos2(70.0, 10.0));
        assert_eq!(scene.box_select(all, at, false), vec![ObjectRef::Frame(f)]);
        let chord = Rect::from_min_max(pos2(-10.0, -5.0), pos2(70.0, 5.0));
        assert!(scene.box_select(chord, at, false).is_empty());
        assert_eq!(scene.box_select(chord, at, true), vec![ObjectRef::Frame(f)]);
    }

    #[test]
    fn from_model_uses_section_bounds() {
        use keystone_core::{FrameSection, Material, SectionShape};
        let mut m = Model::new("pick");
        let mat = m.materials.insert(Material::steel("S", 355e6, 510e6));
        let sec = m.sections.insert(FrameSection::new("R", mat, SectionShape::Rectangle { depth: 0.6, width: 0.3 }));
        let f = m.add_frame_between([0.0, 0.0, 0.0], [6.0, 0.0, 0.0], sec);
        let scene = PickScene::from_model(&m);
        let (obj, t) = scene.ray_pick(&down(3.0, 0.0), PickMode::Solid).unwrap();
        assert_eq!(obj, ObjectRef::Frame(f));
        assert!((t - 9.7).abs() < 1e-9);
    }
}

