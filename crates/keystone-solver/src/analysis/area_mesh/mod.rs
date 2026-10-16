//! Analysis-time meshing of area objects.
//!
//! Areas stay single objects in the model. At analysis time every area whose
//! mesh setting ([`keystone_core::AreaMesh`]) is not "none" is divided into
//! shell elements; results are reported per area object again. The steps:
//!
//! 1. **Features** (per meshed area, in its mean plane): joints used by other
//!    objects (frame ends, other areas' corners, supports, loads) lying on
//!    its edges or inside it; lines lying in it (frames, edges of other
//!    areas and, for the "Auto" method, the grid lines crossing it).
//! 2. **Regions:** lines that cross the area from edge to edge cut it into
//!    regions (cells); lines that end inside it and joints inside it are
//!    kept as constraints of the region containing them.
//! 3. **Edges:** every region edge is split at every point of interest lying
//!    on it (from any area), giving *sub-edges* between two points. A
//!    sub-edge is divided into one number of segments shared by every region
//!    using it, the largest any of them asks for (so neighbouring meshes are
//!    conforming: the same nodes on shared edges).
//! 4. **Balancing:** a convex four-sided region without constraints is
//!    meshed by mapping when its opposite sides have equal numbers of
//!    segments; the smaller side is raised until they do (a region that
//!    cannot be balanced is meshed as a general region). General regions ask
//!    for an even number of segments on each sub-edge (their quadrilateral
//!    mesher needs it).
//! 5. **Meshing:** [`mapped`] for balanced four-sided regions, otherwise
//!    [`unstructured`] (constrained Delaunay triangulation, pairing into
//!    quadrilaterals, splitting into an all-quadrilateral mesh).
//! 6. **Joints:** points of interest that are model joints stay those
//!    joints; all other nodes become generated joints. A generated joint
//!    gets the diaphragm shared by all corners of its area and, with
//!    "restrain edges", the restraints shared by the two corners of its edge.
//! 7. **Edge constraints:** a generated joint lying on an edge of an area
//!    that is not meshed (one element) is tied to that edge: its six
//!    displacements are interpolated linearly between the edge's two
//!    joints (a multi-point constraint in the DOF map), so the meshed
//!    neighbour does not hang free along it.
//!
//! Frames along meshed edges are split at the new joints by the frame
//! meshing ([`super::frame_mesh`]), so beams and slabs are connected.
//! Openings are not modelled yet.

pub(crate) mod cdt;
pub(crate) mod geometry;
mod mapped;
mod unstructured;

use crate::error::AnalysisError;
use crate::results::{AnalysisMesh, MeshNodeId, MeshSummary, MeshedArea, element_quality};
use geometry::*;
use keystone_core::*;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap, HashSet};

/// A node of a region mesh: one of the fixed nodes handed to the mesher, or
/// a node the mesher made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Node {
    Fixed(u32),
    New(u32),
}

/// A generated joint (not in the model).
#[derive(Debug, Clone)]
pub(crate) struct GeneratedJoint {
    pub position: P3,
    /// The area that made it.
    pub area: AreaId,
    pub restraint: [bool; 6],
    pub diaphragm: Option<DiaphragmId>,
}

/// The displacements of `node` are (1 − t)·u(a) + t·u(b) (node indices).
#[derive(Debug, Clone, Copy)]
pub(crate) struct EdgeConstraint {
    pub node: usize,
    pub a: usize,
    pub b: usize,
    pub t: f64,
}

/// A meshed area: elements as node indices of the analysis (model joints
/// 0..n, then generated joints).
#[derive(Debug, Clone)]
pub(crate) struct AreaElements {
    pub elements: Vec<[usize; 4]>,
}

/// The mesh as the analysis uses it.
#[derive(Debug, Clone, Default)]
pub(crate) struct BuiltMesh {
    pub generated: Vec<GeneratedJoint>,
    pub areas: HashMap<AreaId, AreaElements>,
    pub constraints: Vec<EdgeConstraint>,
    pub warnings: Vec<String>,
    /// The mesh for display and results.
    pub public: AnalysisMesh,
}

// ---------------------------------------------------------------------------
// Spatial index of points.

struct PointGrid {
    cell: f64,
    map: HashMap<[i64; 3], Vec<usize>>,
}

impl PointGrid {
    fn new(cell: f64) -> Self {
        Self { cell: cell.max(1e-12), map: HashMap::new() }
    }
    fn key(&self, p: P3) -> [i64; 3] {
        p.map(|c| (c / self.cell).floor() as i64)
    }
    fn insert(&mut self, k: usize, p: P3) {
        let key = self.key(p);
        self.map.entry(key).or_default().push(k);
    }
    /// Every index whose cell overlaps the box (a superset of the points in it).
    fn in_box(&self, lo: P3, hi: P3, mut f: impl FnMut(usize)) {
        let (a, b) = (self.key(lo), self.key(hi));
        let cells = (0..3).map(|i| (b[i] - a[i] + 1).max(1) as f64).product::<f64>();
        if cells > self.map.len() as f64 {
            for v in self.map.values() {
                v.iter().for_each(|&k| f(k));
            }
            return;
        }
        for x in a[0]..=b[0] {
            for y in a[1]..=b[1] {
                for z in a[2]..=b[2] {
                    if let Some(v) = self.map.get(&[x, y, z]) {
                        v.iter().for_each(|&k| f(k));
                    }
                }
            }
        }
    }
}

/// Points of interest shared by all areas, merged within the tolerance.
struct Pool {
    pos: Vec<P3>,
    /// Model joint (node index) at the point, if any.
    joint: Vec<Option<usize>>,
    grid: PointGrid,
    tol: f64,
}

impl Pool {
    fn find(&self, p: P3) -> Option<usize> {
        let t = self.tol;
        let mut best: Option<(f64, usize)> = None;
        self.grid.in_box([p[0] - t, p[1] - t, p[2] - t], [p[0] + t, p[1] + t, p[2] + t], |k| {
            let d = dist3(self.pos[k], p);
            if d <= t && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, k));
            }
        });
        best.map(|(_, k)| k)
    }

    fn add(&mut self, p: P3, joint: Option<usize>, joint_pos: Option<P3>) -> usize {
        if let Some(k) = self.find(p) {
            if self.joint[k].is_none() && joint.is_some() {
                self.joint[k] = joint;
                self.pos[k] = joint_pos.unwrap_or(p);
            }
            return k;
        }
        let k = self.pos.len();
        self.pos.push(joint_pos.unwrap_or(p));
        self.joint.push(joint);
        self.grid.insert(k, p);
        k
    }
}

// ---------------------------------------------------------------------------
// Per-area data.

struct AreaWork {
    id: AreaId,
    mesh: AreaMesh,
    plane: Plane,
    /// Corner pool ids and 2D positions (counter-clockwise).
    corners: Vec<usize>,
    poly: Vec<P2>,
    /// 3D corner positions (for points on edges and warped areas).
    corners3: Vec<P3>,
    warped: bool,
    /// Lines in the area as pool-id polylines.
    lines: Vec<Vec<usize>>,
    /// Required interior points (pool ids).
    interior: Vec<usize>,
}

/// One region (cell) of a meshed area.
#[derive(Debug, Clone)]
struct Region {
    area: usize,
    /// Boundary pool ids, counter-clockwise.
    boundary: Vec<usize>,
    constraints: Vec<Vec<usize>>,
    interior: Vec<usize>,
    /// Indices into `boundary` of the four corners when mapped meshing applies.
    mapped: Option<[usize; 4]>,
}

fn key(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

/// The joints that analysis-time meshing must keep as nodes when they lie on
/// or in a meshed area (like the frame meshing's rule).
fn used_joints(model: &Model, index: &HashMap<JointId, usize>) -> Vec<bool> {
    let mut used = vec![false; index.len()];
    let mut mark = |j: JointId| {
        if let Some(&k) = index.get(&j) {
            used[k] = true;
        }
    };
    for f in model.frames.values() {
        mark(f.joint_i);
        mark(f.joint_j);
    }
    for a in model.areas.values() {
        a.joints.iter().for_each(|&j| mark(j));
    }
    for (id, j) in model.joints.iter() {
        let any = |v: &[f64; 6]| v.iter().any(|&x| x != 0.0);
        if j.restraint.iter().any(|&r| r) || any(&j.spring) || any(&j.mass) || j.diaphragm.is_some() {
            mark(id);
        }
    }
    model.joint_loads.iter().for_each(|l| mark(l.joint));
    model.joint_displacements.iter().for_each(|l| mark(l.joint));
    used
}

/// True when any area of the model is meshed at analysis time.
pub(crate) fn any_meshed(model: &Model) -> bool {
    model.areas.iter().any(|(id, _)| !model.area_mesh(id).method.is_none())
}

/// Builds the analysis mesh. `joint_ids[k]` is node k and `positions[k]` its
/// position (model joints only).
pub(crate) fn build(model: &Model, joint_ids: &[JointId], positions: &[P3]) -> Result<BuiltMesh, AnalysisError> {
    let mut out = BuiltMesh::default();
    let meshed: Vec<(AreaId, AreaMesh)> = model.areas.ids().map(|id| (id, model.area_mesh(id))).filter(|(_, m)| !m.method.is_none()).collect();
    if meshed.is_empty() {
        return Ok(out);
    }
    let tol = model.merge_tolerance();
    let index: HashMap<JointId, usize> = joint_ids.iter().enumerate().map(|(k, &j)| (j, k)).collect();
    let used = used_joints(model, &index);
    let err = |name: &str, msg: String| AnalysisError::InvalidModel(format!("area '{name}': {msg}"));

    // Spatial index of the used joints.
    let (lo, hi) = model.bounds();
    let extent = dist3(lo, hi).max(1e-9);
    let n_used = used.iter().filter(|&&u| u).count().max(1);
    let mut joints_grid = PointGrid::new((extent / (n_used as f64).cbrt()).max(100.0 * tol));
    for (k, p) in positions.iter().enumerate() {
        if used[k] {
            joints_grid.insert(k, *p);
        }
    }
    let mut pool = Pool { pos: Vec::new(), joint: Vec::new(), grid: PointGrid::new((extent / 64.0).max(10.0 * tol)), tol };

    // 1. Features of every meshed area.
    let mut works: Vec<AreaWork> = Vec::with_capacity(meshed.len());
    for &(id, mesh) in &meshed {
        let area = &model.areas[id];
        let corners3: Vec<P3> = area.joints.iter().map(|j| positions[index[j]]).collect();
        let plane = Plane::of_polygon(&corners3).ok_or_else(|| err(&area.name, "it is degenerate".into()))?;
        let mut poly: Vec<P2> = corners3.iter().map(|&p| plane.to2(p)).collect();
        if signed_area(&poly) < 0.0 {
            // Newell's normal makes the polygon counter-clockwise; guard anyway.
            poly.reverse();
        }
        if !is_simple(&poly, tol) {
            return Err(err(&area.name, "its edges cross or touch (not a simple polygon)".into()));
        }
        let size = signed_area(&poly).abs().sqrt();
        let off = corners3.iter().map(|&p| plane.height(p).abs()).fold(0.0, f64::max);
        let warped = off > tol.max(1e-4 * size);
        if warped && area.joints.len() > 4 {
            return Err(err(&area.name, format!("a polygon area must be plane (a corner is {off:.3} m out of plane)")));
        }
        let corners: Vec<usize> = area.joints.iter().map(|j| {
            let k = index[j];
            pool.add(positions[k], Some(k), Some(positions[k]))
        }).collect();
        let mut work = AreaWork { id, mesh, plane, corners, poly, corners3, warped, lines: Vec::new(), interior: Vec::new() };
        if !warped {
            collect_features(model, &mut work, &index, positions, &joints_grid, &mut pool, tol);
        } else {
            out.warnings.push(format!(
                "area '{}' is warped ({:.1}% of its size): meshed by mapping its corners; lines and joints inside it are not followed",
                area.name,
                100.0 * off / size
            ));
        }
        works.push(work);
    }
    // Joints used by others lying on meshed area edges (incl. other areas' corners).
    for w in &works {
        let n = w.corners3.len();
        for k in 0..n {
            let (a, b) = (w.corners3[k], w.corners3[(k + 1) % n]);
            let lo = [a[0].min(b[0]) - tol, a[1].min(b[1]) - tol, a[2].min(b[2]) - tol];
            let hi = [a[0].max(b[0]) + tol, a[1].max(b[1]) + tol, a[2].max(b[2]) + tol];
            let mut hits = Vec::new();
            joints_grid.in_box(lo, hi, |j| {
                if on_segment(positions[j], a, b, tol).is_some() {
                    hits.push(j);
                }
            });
            hits.sort_unstable();
            for j in hits {
                pool.add(positions[j], Some(j), Some(positions[j]));
            }
        }
    }
    let mut pool_grid = PointGrid::new((extent / (pool.pos.len() as f64).cbrt().max(1.0)).max(100.0 * tol));
    for (k, p) in pool.pos.iter().enumerate() {
        pool_grid.insert(k, *p);
    }

    // 2. Regions.
    let mut regions: Vec<Region> = Vec::new();
    for (wi, w) in works.iter().enumerate() {
        let boundary = boundary_loop(w, &pool, &pool_grid, tol);
        let mut cells = cut_regions(wi, w, boundary, &pool, tol);
        regions.append(&mut cells);
    }

    // 3. Sub-edges and the number of segments each asks for.
    let mut count: BTreeMap<(usize, usize), u32> = BTreeMap::new();
    let mut initial: BTreeMap<(usize, usize), u32> = BTreeMap::new();
    for r in &regions {
        let w = &works[r.area];
        for (a, b) in region_edges(r) {
            let wish = wish(w, pool.pos[a], pool.pos[b]);
            let c = count.entry(key(a, b)).or_insert(0);
            *c = (*c).max(wish);
        }
    }
    for (k, v) in &count {
        initial.insert(*k, *v);
    }
    let mut general: Vec<bool> = regions.iter().map(|r| r.mapped.is_none()).collect();

    // 4. Balancing.
    balance(&mut regions, &mut general, &mut count, &initial, &pool);

    // 5. Mesh every region (in parallel); edge nodes are shared by key.
    let meshes: Vec<Result<RegionOut, String>> = regions
        .par_iter()
        .enumerate()
        .map(|(k, r)| mesh_region(r, general[k], &works[r.area], &pool, &count))
        .collect();

    // 6. Joints and elements.
    let nm = joint_ids.len();
    let mut node_of_pool: HashMap<usize, usize> = HashMap::new();
    let mut node_of_edge: HashMap<((usize, usize), u32), usize> = HashMap::new();
    let mut generated: Vec<GeneratedJoint> = Vec::new();
    let mut elements_of: Vec<Vec<[usize; 4]>> = vec![Vec::new(); works.len()];
    let mut methods: Vec<Vec<&'static str>> = vec![Vec::new(); works.len()];
    let mut triangle_regions: HashSet<usize> = HashSet::new();
    for (k, (r, m)) in regions.iter().zip(meshes).enumerate() {
        let w = &works[r.area];
        let m = m.map_err(|e| err(&model.areas[w.id].name, format!("the mesh could not be made ({e})")))?;
        methods[r.area].push(if general[k] { "free" } else { "mapped" });
        let mut new_nodes = Vec::with_capacity(m.new_nodes.len());
        for p in &m.new_nodes {
            generated.push(GeneratedJoint { position: *p, area: w.id, restraint: [false; 6], diaphragm: None });
            new_nodes.push(nm + generated.len() - 1);
        }
        let mut resolve = |f: &FixedRef, generated: &mut Vec<GeneratedJoint>| -> usize {
            match *f {
                FixedRef::Pool(p) => *node_of_pool.entry(p).or_insert_with(|| match pool.joint[p] {
                    Some(j) => j,
                    None => {
                        generated.push(GeneratedJoint { position: pool.pos[p], area: w.id, restraint: [false; 6], diaphragm: None });
                        nm + generated.len() - 1
                    }
                }),
                FixedRef::Edge(key, i) => *node_of_edge.entry((key, i)).or_insert_with(|| {
                    let n = count[&key];
                    generated.push(GeneratedJoint {
                        position: lerp3(pool.pos[key.0], pool.pos[key.1], i as f64 / n as f64),
                        area: w.id,
                        restraint: [false; 6],
                        diaphragm: None,
                    });
                    nm + generated.len() - 1
                }),
            }
        };
        let fixed_nodes: Vec<usize> = m.fixed.iter().map(|f| resolve(f, &mut generated)).collect();
        for e in &m.elements {
            let el = e.map(|n| match n {
                Node::Fixed(i) => fixed_nodes[i as usize],
                Node::New(i) => new_nodes[i as usize],
            });
            if el[3] == el[2] {
                triangle_regions.insert(r.area);
            }
            elements_of[r.area].push(el);
        }
    }

    // Attributes of generated joints: diaphragm of the area, edge restraints.
    let corner_restraint = |w: &AreaWork, k: usize| -> [bool; 6] {
        pool.joint[w.corners[k]].map_or([false; 6], |j| model.joints[joint_ids[j]].restraint)
    };
    for (wi, w) in works.iter().enumerate() {
        let corner_joints: Vec<&Joint> = w.corners.iter().filter_map(|&p| pool.joint[p]).map(|j| &model.joints[joint_ids[j]]).collect();
        let diaphragm = corner_joints.first().and_then(|j| j.diaphragm).filter(|d| corner_joints.iter().all(|j| j.diaphragm == Some(*d)));
        let nodes: HashSet<usize> = elements_of[wi].iter().flatten().copied().filter(|&n| n >= nm).collect();
        for &n in &nodes {
            let g = &mut generated[n - nm];
            if g.diaphragm.is_none() {
                g.diaphragm = diaphragm;
            }
            if w.mesh.restrain_edges {
                let nc = w.corners3.len();
                for k in 0..nc {
                    if on_segment(g.position, w.corners3[k], w.corners3[(k + 1) % nc], tol).is_some() {
                        let (ra, rb) = (corner_restraint(w, k), corner_restraint(w, (k + 1) % nc));
                        for d in 0..6 {
                            g.restraint[d] |= ra[d] && rb[d];
                        }
                    }
                }
            }
        }
        if triangle_regions.contains(&wi) {
            out.warnings.push(format!(
                "area '{}': an edge has an odd number of segments where the free mesher needs an even one; the mesh has some triangles",
                model.areas[w.id].name
            ));
        }
    }

    // 7. Edge constraints: generated joints on edges of unmeshed areas.
    let mut gen_grid = PointGrid::new((extent / (generated.len() as f64).cbrt().max(1.0)).max(100.0 * tol));
    for (k, g) in generated.iter().enumerate() {
        gen_grid.insert(k, g.position);
    }
    let mut constrained: HashSet<usize> = HashSet::new();
    for (aid, area) in model.areas.iter() {
        if !model.area_mesh(aid).method.is_none() || area.joints.iter().any(|j| !index.contains_key(j)) {
            continue;
        }
        let n = area.joints.len();
        for k in 0..n {
            let (ja, jb) = (index[&area.joints[k]], index[&area.joints[(k + 1) % n]]);
            let (a, b) = (positions[ja], positions[jb]);
            let lo = [a[0].min(b[0]) - tol, a[1].min(b[1]) - tol, a[2].min(b[2]) - tol];
            let hi = [a[0].max(b[0]) + tol, a[1].max(b[1]) + tol, a[2].max(b[2]) + tol];
            let mut hits = Vec::new();
            gen_grid.in_box(lo, hi, |g| {
                if let Some(t) = on_segment(generated[g].position, a, b, tol) {
                    hits.push((g, t));
                }
            });
            hits.sort_unstable_by_key(|h| h.0);
            for (g, t) in hits {
                if constrained.insert(g) {
                    out.constraints.push(EdgeConstraint { node: nm + g, a: ja, b: jb, t });
                }
            }
        }
    }

    // Public mesh and quality.
    let mut summary = MeshSummary { areas: works.len(), generated_joints: generated.len(), edge_constraints: out.constraints.len(), ..Default::default() };
    let node_id = |n: usize| if n < nm { MeshNodeId::Joint(joint_ids[n]) } else { MeshNodeId::Generated((n - nm) as u32) };
    let node_pos = |n: usize| if n < nm { positions[n] } else { generated[n - nm].position };
    for (wi, w) in works.iter().enumerate() {
        let els = &elements_of[wi];
        let mut local: HashMap<usize, u32> = HashMap::new();
        let mut order: Vec<usize> = Vec::new();
        for &n in els.iter().flatten() {
            local.entry(n).or_insert_with(|| {
                order.push(n);
                (order.len() - 1) as u32
            });
        }
        let elements: Vec<[u32; 4]> = els.iter().map(|e| e.map(|n| local[&n])).collect();
        let positions_l: Vec<P3> = order.iter().map(|&n| node_pos(n)).collect();
        let quality: Vec<_> = els
            .iter()
            .map(|e| {
                let k = if e[3] == e[2] { 3 } else { 4 };
                element_quality(&e[..k].iter().map(|&n| node_pos(n)).collect::<Vec<_>>())
            })
            .collect();
        for q in &quality {
            summary.bands[q.band() as usize] += 1;
        }
        summary.elements += els.len();
        summary.triangles += els.iter().filter(|e| e[3] == e[2]).count();
        let poor = quality.iter().filter(|q| q.band() >= crate::results::QualityBand::Poor).count();
        if poor > 0 {
            let worst = quality.iter().map(|q| q.aspect).fold(0.0, f64::max);
            out.warnings.push(format!(
                "area '{}': {poor} of {} mesh elements are of poor quality (largest aspect ratio {worst:.1}); see Display > Mesh",
                model.areas[w.id].name,
                els.len()
            ));
        }
        let mut ms = methods[wi].clone();
        ms.sort();
        ms.dedup();
        out.public.areas.insert(
            w.id,
            MeshedArea { nodes: order.iter().map(|&n| node_id(n)).collect(), positions: positions_l, elements, quality, method: ms.join(" + ") },
        );
        out.areas.insert(w.id, AreaElements { elements: els.clone() });
    }
    out.public.generated = generated.iter().map(|g| g.position).collect();
    out.public.summary = summary;
    out.generated = generated;
    Ok(out)
}

/// Weights that share a value at point `p` of area `id` between its corner
/// joints (mean value coordinates in the area's plane).
pub(crate) fn corner_weights(model: &Model, id: AreaId, p: P3) -> Vec<(JointId, f64)> {
    let area = &model.areas[id];
    let pts: Vec<P3> = area.joints.iter().map(|&j| model.joints[j].position).collect();
    let Some(plane) = Plane::of_polygon(&pts) else {
        let w = 1.0 / area.joints.len() as f64;
        return area.joints.iter().map(|&j| (j, w)).collect();
    };
    let poly: Vec<P2> = pts.iter().map(|&q| plane.to2(q)).collect();
    let w = mean_value_weights(plane.to2(p), &poly);
    area.joints.iter().copied().zip(w).collect()
}

/// The relative position of `p` on segment a–b when it lies on it strictly
/// between the ends (within `tol`).
fn on_segment(p: P3, a: P3, b: P3, tol: f64) -> Option<f64> {
    let ab = sub3(b, a);
    let l2 = dot3(ab, ab);
    if l2 <= 0.0 {
        return None;
    }
    let t = dot3(sub3(p, a), ab) / l2;
    let l = l2.sqrt();
    if t * l <= tol || (1.0 - t) * l <= tol {
        return None;
    }
    (dist3(p, lerp3(a, b, t)) <= tol).then_some(t)
}

/// Lines lying in the area and used joints inside it.
#[allow(clippy::too_many_arguments)]
fn collect_features(
    model: &Model,
    w: &mut AreaWork,
    index: &HashMap<JointId, usize>,
    positions: &[P3],
    joints_grid: &PointGrid,
    pool: &mut Pool,
    tol: f64,
) {
    let poly = w.poly.clone();
    let plane = w.plane;
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &w.corners3 {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i] - tol);
            hi[i] = hi[i].max(p[i] + tol);
        }
    }
    let in_box = |p: P3| (0..3).all(|i| p[i] >= lo[i] && p[i] <= hi[i]);
    let in_plane = |p: P3| plane.height(p).abs() <= tol;
    // Segments in 2D (start, end).
    let mut segs: Vec<(P2, P2)> = Vec::new();
    let add_segment = |a: P3, b: P3, segs: &mut Vec<(P2, P2)>| {
        if !in_plane(a) || !in_plane(b) {
            return;
        }
        let (a2, b2) = (plane.to2(a), plane.to2(b));
        let d = sub2(b2, a2);
        let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if len <= tol {
            return;
        }
        for (t0, t1) in clip_line(a2, d, &poly, tol) {
            let (s, e) = (t0.max(0.0), t1.min(1.0));
            if (e - s) * len <= tol {
                continue;
            }
            let m = lerp2(a2, b2, 0.5 * (s + e));
            if boundary_distance(m, &poly) <= tol {
                continue;
            }
            segs.push((lerp2(a2, b2, s), lerp2(a2, b2, e)));
        }
    };
    for f in model.frames.values() {
        let (Some(&i), Some(&j)) = (index.get(&f.joint_i), index.get(&f.joint_j)) else { continue };
        let (a, b) = (positions[i], positions[j]);
        let overlaps = (0..3).all(|k| a[k].min(b[k]) <= hi[k] && a[k].max(b[k]) >= lo[k]);
        if overlaps {
            add_segment(a, b, &mut segs);
        }
    }
    for (aid, other) in model.areas.iter() {
        if aid == w.id {
            continue;
        }
        let n = other.joints.len();
        for k in 0..n {
            let (Some(&i), Some(&j)) = (index.get(&other.joints[k]), index.get(&other.joints[(k + 1) % n])) else { continue };
            let (a, b) = (positions[i], positions[j]);
            if in_box(a) || in_box(b) || (0..3).all(|c| a[c].min(b[c]) <= hi[c] && a[c].max(b[c]) >= lo[c]) {
                add_segment(a, b, &mut segs);
            }
        }
    }
    if let MeshMethod::Auto { .. } = w.mesh.method {
        let g = &model.grid;
        for (axis, values) in [(0usize, &g.x), (1, &g.y), (2, &g.z)] {
            let (c1, c2) = (plane.e1[axis], plane.e2[axis]);
            let l2 = c1 * c1 + c2 * c2;
            if l2 < 1e-6 {
                continue; // the area is parallel to these grid planes
            }
            for &x in values {
                let c = x - plane.origin[axis];
                let p0 = [c * c1 / l2, c * c2 / l2];
                let d = [-c2, c1];
                for (t0, t1) in clip_line(p0, d, &poly, tol) {
                    let m = [p0[0] + d[0] * 0.5 * (t0 + t1), p0[1] + d[1] * 0.5 * (t0 + t1)];
                    if boundary_distance(m, &poly) <= tol {
                        continue;
                    }
                    segs.push(([p0[0] + d[0] * t0, p0[1] + d[1] * t0], [p0[0] + d[0] * t1, p0[1] + d[1] * t1]));
                }
            }
        }
    }
    let segs = merge_collinear(segs, tol);

    // Used joints inside the area (and on the lines).
    let mut inner: Vec<(usize, P2)> = Vec::new();
    joints_grid.in_box(lo, hi, |j| {
        let p = positions[j];
        if !in_plane(p) {
            return;
        }
        let q = plane.to2(p);
        if inside(q, &poly) && boundary_distance(q, &poly) > tol {
            inner.push((j, q));
        }
    });
    inner.sort_unstable_by_key(|x| x.0);

    // Split the lines at their crossings and at joints lying on them.
    let to3 = |q: P2| -> P3 {
        // Points on the boundary are placed on the 3D edge exactly.
        let n = poly.len();
        for k in 0..n {
            let (d, t) = point_segment(q, poly[k], poly[(k + 1) % n]);
            if d <= tol {
                return lerp3(w.corners3[k], w.corners3[(k + 1) % n], t);
            }
        }
        plane.to3(q)
    };
    for (i, &(a, b)) in segs.iter().enumerate() {
        let len = dist2(a, b);
        let mut ts: Vec<(f64, Option<usize>)> = vec![(0.0, None), (1.0, None)];
        for (j, &(c, d)) in segs.iter().enumerate() {
            if i == j {
                continue;
            }
            if let Some((t, u)) = segment_intersection(a, b, c, d) {
                let ulen = dist2(c, d);
                if t * len > tol && (1.0 - t) * len > tol && u * ulen >= -tol && (1.0 - u) * ulen >= -tol {
                    ts.push((t, None));
                }
            }
            for e in [c, d] {
                let (dd, t) = point_segment(e, a, b);
                if dd <= tol && t * len > tol && (1.0 - t) * len > tol {
                    ts.push((t, None));
                }
            }
        }
        for &(j, q) in &inner {
            let (dd, t) = point_segment(q, a, b);
            if dd <= tol && t * len > tol && (1.0 - t) * len > tol {
                ts.push((t, Some(j)));
            }
        }
        ts.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut ids: Vec<usize> = Vec::new();
        for (t, j) in ts {
            let q = lerp2(a, b, t);
            let id = match j {
                Some(j) => pool.add(positions[j], Some(j), Some(positions[j])),
                None => {
                    let p = to3(q);
                    match inner.iter().find(|(_, x)| dist2(*x, q) <= tol) {
                        Some(&(j, _)) => pool.add(positions[j], Some(j), Some(positions[j])),
                        None => pool.add(p, None, None),
                    }
                }
            };
            if ids.last() != Some(&id) {
                ids.push(id);
            }
        }
        if ids.len() >= 2 {
            w.lines.push(ids);
        }
    }
    let on_lines: HashSet<usize> = w.lines.iter().flatten().copied().collect();
    for (j, _) in inner {
        let id = pool.add(positions[j], Some(j), Some(positions[j]));
        if !on_lines.contains(&id) {
            w.interior.push(id);
        }
    }
}

/// Merges collinear overlapping segments.
fn merge_collinear(segs: Vec<(P2, P2)>, tol: f64) -> Vec<(P2, P2)> {
    let mut out: Vec<(P2, P2)> = Vec::new();
    'next: for (a, b) in segs {
        for o in out.iter_mut() {
            let (c, d) = *o;
            if point_segment(a, c, d).0 <= tol && point_segment(b, c, d).0 <= tol {
                continue 'next; // contained
            }
            // Collinear and overlapping: extend.
            let dir = sub2(d, c);
            let l = (dir[0] * dir[0] + dir[1] * dir[1]).sqrt();
            let off = |p: P2| ((p[0] - c[0]) * dir[1] - (p[1] - c[1]) * dir[0]).abs() / l;
            if off(a) <= tol && off(b) <= tol {
                let t = |p: P2| ((p[0] - c[0]) * dir[0] + (p[1] - c[1]) * dir[1]) / (l * l);
                let (ta, tb) = (t(a).min(t(b)), t(a).max(t(b)));
                if tb * l >= -tol && ta * l <= l + tol {
                    let (t0, t1) = (ta.min(0.0), tb.max(1.0));
                    *o = (lerp2(c, d, t0), lerp2(c, d, t1));
                    continue 'next;
                }
            }
        }
        out.push((a, b));
    }
    out
}

/// The area's corners and every pool point lying on its edges, in order.
fn boundary_loop(w: &AreaWork, pool: &Pool, grid: &PointGrid, tol: f64) -> Vec<usize> {
    let n = w.corners.len();
    let mut out = Vec::new();
    for k in 0..n {
        let (a, b) = (w.corners3[k], w.corners3[(k + 1) % n]);
        out.push(w.corners[k]);
        let lo = [a[0].min(b[0]) - tol, a[1].min(b[1]) - tol, a[2].min(b[2]) - tol];
        let hi = [a[0].max(b[0]) + tol, a[1].max(b[1]) + tol, a[2].max(b[2]) + tol];
        let mut on: Vec<(f64, usize)> = Vec::new();
        grid.in_box(lo, hi, |p| {
            if p == w.corners[k] || p == w.corners[(k + 1) % n] {
                return;
            }
            if let Some(t) = on_segment(pool.pos[p], a, b, tol) {
                on.push((t, p));
            }
        });
        on.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        on.dedup_by_key(|x| x.1);
        out.extend(on.into_iter().map(|x| x.1));
    }
    out
}

/// Cuts an area into regions along its lines that cross from boundary to boundary.
fn cut_regions(wi: usize, w: &AreaWork, boundary: Vec<usize>, pool: &Pool, tol: f64) -> Vec<Region> {
    let p2 = |id: usize| w.plane.to2(pool.pos[id]);
    let mut loops: Vec<Vec<usize>> = vec![boundary];
    let mut pending: Vec<Vec<usize>> = w.lines.clone();
    let on_loop = |loops: &Vec<Vec<usize>>, id: usize| loops.iter().any(|l| l.contains(&id));
    loop {
        let mut progress = false;
        // Split pending polylines at vertices now on a loop.
        let mut pieces: Vec<Vec<usize>> = Vec::new();
        for line in pending.drain(..) {
            let mut cur = vec![line[0]];
            for &v in &line[1..] {
                cur.push(v);
                if on_loop(&loops, v) && cur.len() >= 2 {
                    pieces.push(std::mem::replace(&mut cur, vec![v]));
                }
            }
            if cur.len() >= 2 {
                pieces.push(cur);
            }
        }
        for piece in pieces {
            let (s, e) = (piece[0], piece[piece.len() - 1]);
            let mid = lerp2(p2(piece[0]), p2(piece[1]), 0.5);
            let target = loops.iter().position(|l| {
                let poly: Vec<P2> = l.iter().map(|&i| p2(i)).collect();
                l.contains(&s) && l.contains(&e) && inside(mid, &poly) && boundary_distance(mid, &poly) > tol
            });
            match target {
                Some(t) if s != e => {
                    let l = loops.swap_remove(t);
                    let (i0, i1) = (l.iter().position(|&x| x == s).unwrap(), l.iter().position(|&x| x == e).unwrap());
                    let walk = |from: usize, to: usize| -> Vec<usize> {
                        let mut v = Vec::new();
                        let mut i = from;
                        loop {
                            v.push(l[i]);
                            if i == to {
                                break;
                            }
                            i = (i + 1) % l.len();
                        }
                        v
                    };
                    let inner: Vec<usize> = piece[1..piece.len() - 1].to_vec();
                    let mut a = walk(i0, i1);
                    a.extend(inner.iter().rev());
                    let mut b = walk(i1, i0);
                    b.extend(inner.iter());
                    loops.push(a);
                    loops.push(b);
                    progress = true;
                }
                _ => pending.push(piece),
            }
        }
        if !progress {
            break;
        }
    }
    let polys: Vec<Vec<P2>> = loops.iter().map(|l| l.iter().map(|&i| p2(i)).collect()).collect();
    let mut regions: Vec<Region> = loops
        .into_iter()
        .map(|boundary| Region { area: wi, boundary, constraints: Vec::new(), interior: Vec::new(), mapped: None })
        .collect();
    let containing = |q: P2| -> usize { polys.iter().position(|p| inside(q, p)).unwrap_or(0) };
    for piece in pending {
        let mid = lerp2(p2(piece[0]), p2(piece[1]), 0.5);
        regions[containing(mid)].constraints.push(piece);
    }
    for &id in &w.interior {
        regions[containing(p2(id))].interior.push(id);
    }
    // Mapped candidates: four corners, convex, nothing inside.
    for r in regions.iter_mut() {
        if !r.constraints.is_empty() || !r.interior.is_empty() {
            continue;
        }
        let poly: Vec<P2> = r.boundary.iter().map(|&i| p2(i)).collect();
        let angles = interior_angles(&poly);
        let corners: Vec<usize> = (0..poly.len()).filter(|&k| (angles[k] - std::f64::consts::PI).abs() > 10f64.to_radians()).collect();
        if corners.len() == 4 && corners.iter().all(|&k| angles[k] < std::f64::consts::PI) && angles.iter().all(|&a| a < std::f64::consts::PI + 1e-9) {
            r.mapped = Some([corners[0], corners[1], corners[2], corners[3]]);
        }
    }
    regions
}

fn region_edges(r: &Region) -> Vec<(usize, usize)> {
    let n = r.boundary.len();
    let mut v: Vec<(usize, usize)> = (0..n).map(|k| (r.boundary[k], r.boundary[(k + 1) % n])).collect();
    for c in &r.constraints {
        v.extend(c.windows(2).map(|w| (w[0], w[1])));
    }
    v
}

/// The number of segments an area wants on the sub-edge a–b.
fn wish(w: &AreaWork, a: P3, b: P3) -> u32 {
    let len = dist3(a, b);
    match w.mesh.method {
        MeshMethod::None => 1,
        MeshMethod::MaxSize { size } | MeshMethod::Auto { size } => ((len / size) * (1.0 - 1e-9)).ceil().max(1.0) as u32,
        MeshMethod::Divisions { n12, n23 } => {
            let n = w.corners3.len();
            let side_n = |k: usize| if n == 4 && k % 2 == 1 { n23 } else { n12 } as f64;
            // On a side of the area: its share of the side's divisions.
            let mid = lerp3(a, b, 0.5);
            for k in 0..n {
                let (c, d) = (w.corners3[k], w.corners3[(k + 1) % n]);
                let l = dist3(c, d);
                let near = |p: P3| {
                    let t = (dot3(sub3(p, c), sub3(d, c)) / (l * l)).clamp(0.0, 1.0);
                    dist3(p, lerp3(c, d, t)) <= 1e-6 * l
                };
                if near(a) && near(b) && near(mid) {
                    return (side_n(k) * len / l).round().max(1.0) as u32;
                }
            }
            // Inside the area: the finest size of its sides.
            let h = (0..n).map(|k| dist3(w.corners3[k], w.corners3[(k + 1) % n]) / side_n(k)).fold(f64::INFINITY, f64::min);
            ((len / h) * (1.0 - 1e-9)).ceil().max(1.0) as u32
        }
    }
}

/// Sides of a mapped region as lists of boundary edges (pool id pairs).
fn sides(r: &Region, c: [usize; 4]) -> [Vec<(usize, usize)>; 4] {
    let n = r.boundary.len();
    std::array::from_fn(|s| {
        let (from, to) = (c[s], c[(s + 1) % 4]);
        let mut v = Vec::new();
        let mut i = from;
        while i != to {
            v.push((r.boundary[i], r.boundary[(i + 1) % n]));
            i = (i + 1) % n;
        }
        v
    })
}

/// Raises sub-edge counts until mapped regions have equal opposite sides and
/// general regions even counts; regions that cannot be balanced become general.
fn balance(regions: &mut [Region], general: &mut [bool], count: &mut BTreeMap<(usize, usize), u32>, initial: &BTreeMap<(usize, usize), u32>, pool: &Pool) {
    let len = |k: (usize, usize)| dist3(pool.pos[k.0], pool.pos[k.1]);
    // A mapped region is not allowed to raise a sub-edge beyond this; it is
    // meshed as a general region (with a graded mesh) instead.
    let limit = |k: (usize, usize)| 3 * initial[&k] + 4;
    for round in 0..400 {
        let mut changed = false;
        for (ri, r) in regions.iter().enumerate() {
            if general[ri] {
                for (a, b) in region_edges(r) {
                    let c = count.get_mut(&key(a, b)).unwrap();
                    if *c % 2 == 1 {
                        *c += 1;
                        changed = true;
                    }
                }
                continue;
            }
            let s = sides(r, r.mapped.unwrap());
            let total = |side: &Vec<(usize, usize)>, count: &BTreeMap<(usize, usize), u32>| side.iter().map(|&(a, b)| count[&key(a, b)]).sum::<u32>();
            for (x, y) in [(0, 2), (1, 3)] {
                let (tx, ty) = (total(&s[x], count), total(&s[y], count));
                if tx == ty {
                    continue;
                }
                let (small, diff) = if tx < ty { (&s[x], ty - tx) } else { (&s[y], tx - ty) };
                // Add one segment at a time to the sub-edge with the longest segments.
                let mut raised: HashMap<(usize, usize), u32> = HashMap::new();
                for _ in 0..diff {
                    let now = |k: (usize, usize)| count[&k] + raised.get(&k).copied().unwrap_or(0);
                    let &(a, b) = small.iter().max_by(|p, q| (len(key(p.0, p.1)) / now(key(p.0, p.1)) as f64).total_cmp(&(len(key(q.0, q.1)) / now(key(q.0, q.1)) as f64))).unwrap();
                    *raised.entry(key(a, b)).or_insert(0) += 1;
                }
                changed = true;
                if round > 200 || raised.iter().any(|(&k, &n)| count[&k] + n > limit(k)) {
                    general[ri] = true;
                    break;
                }
                for (k, n) in raised {
                    *count.get_mut(&k).unwrap() += n;
                }
            }
        }
        if !changed {
            return;
        }
    }
}

/// A fixed node of a region: a pool point or the i-th node of a sub-edge
/// (counted from the sub-edge's smaller pool id).
#[derive(Debug, Clone, Copy)]
enum FixedRef {
    Pool(usize),
    Edge((usize, usize), u32),
}

struct RegionOut {
    fixed: Vec<FixedRef>,
    new_nodes: Vec<P3>,
    elements: Vec<[Node; 4]>,
}

/// The fixed nodes handed to a region mesher.
struct Fixed<'a> {
    pool: &'a Pool,
    count: &'a BTreeMap<(usize, usize), u32>,
    refs: Vec<FixedRef>,
    pos: Vec<P3>,
    of_pool: HashMap<usize, u32>,
}

impl Fixed<'_> {
    fn pool_point(&mut self, p: usize) -> u32 {
        if let Some(&k) = self.of_pool.get(&p) {
            return k;
        }
        self.refs.push(FixedRef::Pool(p));
        self.pos.push(self.pool.pos[p]);
        let k = (self.refs.len() - 1) as u32;
        self.of_pool.insert(p, k);
        k
    }

    /// The nodes of sub-edge a–b from a (included) to b (excluded).
    fn chain(&mut self, a: usize, b: usize) -> Vec<u32> {
        let k = key(a, b);
        let n = self.count[&k];
        let mut v = vec![self.pool_point(a)];
        for i in 1..n {
            let idx = if a == k.0 { i } else { n - i };
            self.refs.push(FixedRef::Edge(k, idx));
            self.pos.push(lerp3(self.pool.pos[k.0], self.pool.pos[k.1], idx as f64 / n as f64));
            v.push((self.refs.len() - 1) as u32);
        }
        v
    }
}

fn mesh_region(r: &Region, general: bool, w: &AreaWork, pool: &Pool, count: &BTreeMap<(usize, usize), u32>) -> Result<RegionOut, String> {
    let mut fx = Fixed { pool, count, refs: Vec::new(), pos: Vec::new(), of_pool: HashMap::new() };
    let nb = r.boundary.len();
    let boundary: Vec<Vec<u32>> = (0..nb).map(|k| fx.chain(r.boundary[k], r.boundary[(k + 1) % nb])).collect();
    if !general {
        let c = r.mapped.unwrap();
        let sides: [Vec<u32>; 4] = std::array::from_fn(|s| {
            let (from, to) = (c[s], c[(s + 1) % 4]);
            let mut v = Vec::new();
            let mut i = from;
            while i != to {
                v.extend_from_slice(&boundary[i]);
                i = (i + 1) % nb;
            }
            v.push(boundary[to][0]);
            v
        });
        let pos3 = |k: u32| fx.pos[k as usize];
        let (new_nodes, elements) = mapped::mesh(&sides, &pos3, &w.plane)?;
        return Ok(RegionOut { fixed: fx.refs, new_nodes, elements });
    }
    let mut constraints: Vec<Vec<u32>> = Vec::new();
    for c in &r.constraints {
        for seg in c.windows(2) {
            let mut v = fx.chain(seg[0], seg[1]);
            v.push(fx.pool_point(seg[1]));
            constraints.push(v);
        }
    }
    let points: Vec<u32> = r.interior.iter().map(|&p| fx.pool_point(p)).collect();
    let fixed2: Vec<P2> = fx.pos.iter().map(|&p| w.plane.to2(p)).collect();
    let size = match w.mesh.method {
        MeshMethod::MaxSize { size } | MeshMethod::Auto { size } => size,
        _ => {
            // Divisions: the mean segment length of the boundary.
            let n: u32 = (0..nb).map(|k| count[&key(r.boundary[k], r.boundary[(k + 1) % nb])]).sum();
            let perimeter: f64 = (0..nb).map(|k| dist3(pool.pos[r.boundary[k]], pool.pos[r.boundary[(k + 1) % nb]])).sum();
            perimeter / n.max(1) as f64
        }
    };
    let input = unstructured::GeneralInput { fixed: &fixed2, boundary: &boundary, constraints: &constraints, points: &points, size };
    let m = unstructured::mesh(&input)?;
    let new_nodes: Vec<P3> = if w.warped {
        let c2: [P2; 4] = std::array::from_fn(|k| w.plane.to2(w.corners3[k]));
        let c3: [P3; 4] = std::array::from_fn(|k| w.corners3[k]);
        m.nodes.iter().map(|&q| {
            let uv = inverse_bilinear(&c2, q);
            bilinear3(&c3, uv[0], uv[1])
        }).collect()
    } else {
        m.nodes.iter().map(|&q| w.plane.to3(q)).collect()
    };
    Ok(RegionOut { fixed: fx.refs, new_nodes, elements: m.elements })
}

#[cfg(test)]
mod tests;
